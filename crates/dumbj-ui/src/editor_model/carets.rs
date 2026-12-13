use dumbj_text::{ByteOffset, ByteRange, Carets, Edit, LineIndex};

use super::{EditorModel, Motion, shifted};

/// A caret with its selection and the column vertical moves aim for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Cursor {
    pub(crate) anchor: ByteOffset,
    pub(crate) caret: ByteOffset,
    pub(super) goal: Option<usize>,
}

impl Cursor {
    pub(crate) fn range(&self) -> ByteRange {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn shift(&mut self, edit: &Edit) {
        let removed = edit.old_end.get() - edit.start.get();
        let inserted = edit.new_end.get() - edit.start.get();
        self.anchor = shifted(self.anchor, edit.start, removed, inserted);
        self.caret = shifted(self.caret, edit.start, removed, inserted);
    }

    fn carets(self) -> Carets {
        Carets {
            anchor: self.anchor,
            caret: self.caret,
        }
    }
}

/// Sorts cursors and merges those that overlap or sit at one place; a merged cursor is
/// primary if either part was.
fn merged(mut cursors: Vec<(Cursor, bool)>) -> Vec<(Cursor, bool)> {
    cursors.sort_by_key(|(cursor, _)| (cursor.range().start, cursor.range().end));
    let mut out: Vec<(Cursor, bool)> = Vec::with_capacity(cursors.len());
    for (cursor, primary) in cursors {
        if let Some((last, last_primary)) = out.last_mut() {
            let (a, b) = (last.range(), cursor.range());
            let touches = b.start < a.end || a == b || (b.start == a.end && b.is_empty());
            if touches {
                let union = a.start.min(b.start)..a.end.max(b.end);
                let backward = last.caret < last.anchor;
                *last = Cursor {
                    anchor: if backward { union.end } else { union.start },
                    caret: if backward { union.start } else { union.end },
                    goal: if primary { cursor.goal } else { last.goal },
                };
                *last_primary |= primary;
                continue;
            }
        }
        out.push((cursor, primary));
    }
    out
}

impl EditorModel {
    pub(crate) fn caret_count(&self) -> usize {
        self.others.len() + 1
    }

    pub(super) fn primary_cursor(&self) -> Cursor {
        Cursor {
            anchor: self.anchor,
            caret: self.caret,
            goal: self.goal_column,
        }
    }

    fn load_cursor(&mut self, cursor: Cursor) {
        self.anchor = self.buffer.clamp(cursor.anchor);
        self.caret = self.buffer.clamp(cursor.caret);
        self.goal_column = cursor.goal;
    }

    /// Every caret in text order, the primary one included.
    pub(crate) fn cursors(&self) -> Vec<Cursor> {
        let mut all = self.others.clone();
        all.push(self.primary_cursor());
        all.sort_by_key(|cursor| cursor.range().start);
        all
    }

    /// The carets as undo stores them, the primary one first.
    pub(super) fn caret_set(&self) -> Vec<Carets> {
        std::iter::once(self.primary_cursor())
            .chain(self.others.iter().copied())
            .map(Cursor::carets)
            .collect()
    }

    pub(super) fn restore_set(&mut self, carets: &[Carets]) {
        let cursor = |carets: &Carets| Cursor {
            anchor: carets.anchor,
            caret: carets.caret,
            goal: None,
        };
        let cursors = carets
            .iter()
            .enumerate()
            .map(|(index, carets)| (cursor(carets), index == 0))
            .collect();
        self.set_cursors(cursors);
        self.folds
            .reveal(self.buffer.point_at(self.caret).line.get());
    }

    fn take_cursors(&mut self) -> Vec<(Cursor, bool)> {
        let mut all: Vec<(Cursor, bool)> = self.others.drain(..).map(|c| (c, false)).collect();
        all.push((self.primary_cursor(), true));
        all.sort_by_key(|(cursor, _)| cursor.range().start);
        all
    }

    pub(super) fn set_cursors(&mut self, cursors: Vec<(Cursor, bool)>) {
        let clamp = |offset| self.buffer.clamp(offset);
        let cursors = cursors
            .into_iter()
            .map(|(cursor, primary)| {
                let cursor = Cursor {
                    anchor: clamp(cursor.anchor),
                    caret: clamp(cursor.caret),
                    ..cursor
                };
                (cursor, primary)
            })
            .collect();
        let mut cursors = merged(cursors);
        let primary = cursors
            .iter()
            .position(|(_, primary)| *primary)
            .unwrap_or(cursors.len().saturating_sub(1));
        if primary < cursors.len() {
            let (cursor, _) = cursors.remove(primary);
            self.load_cursor(cursor);
        }
        self.others = cursors.into_iter().map(|(cursor, _)| cursor).collect();
    }

    /// Adds a caret, which becomes the primary one.
    pub(crate) fn add_cursor(&mut self, anchor: ByteOffset, caret: ByteOffset) {
        self.history.seal();
        let mut cursors = self.take_cursors();
        for (_, primary) in &mut cursors {
            *primary = false;
        }
        cursors.push((
            Cursor {
                anchor,
                caret,
                goal: None,
            },
            true,
        ));
        self.set_cursors(cursors);
        self.folds
            .reveal(self.buffer.point_at(self.caret).line.get());
    }

    /// Restores `before`, the carets as they were before a click moved the caret to
    /// `clicked`, with a caret added at `clicked`, or removed if one was there.
    pub(crate) fn toggle_cursor(&mut self, clicked: ByteOffset, before: Vec<Cursor>) -> bool {
        if before.is_empty() {
            return false;
        }
        let had = before.iter().any(|cursor| cursor.caret == clicked);
        if had && before.len() == 1 {
            return false;
        }
        let mut cursors: Vec<(Cursor, bool)> = before
            .into_iter()
            .filter(|cursor| cursor.caret != clicked)
            .map(|cursor| (cursor, false))
            .collect();
        if !had {
            let cursor = Cursor {
                anchor: clicked,
                caret: clicked,
                goal: None,
            };
            cursors.push((cursor, true));
        } else if let Some((_, primary)) = cursors.last_mut() {
            *primary = true;
        }
        self.others.clear();
        self.set_cursors(cursors);
        true
    }

    /// Removes the primary caret; the one added before it becomes primary.
    pub(crate) fn remove_primary_cursor(&mut self) -> bool {
        let Some(previous) = self.others.pop() else {
            return false;
        };
        self.load_cursor(previous);
        true
    }

    pub(crate) fn collapse_cursors(&mut self) -> bool {
        let had = !self.others.is_empty();
        self.others.clear();
        had
    }

    /// Runs `op` at every caret, from the last in the text to the first, as one undo step.
    pub(crate) fn each_caret(&mut self, mut op: impl FnMut(&mut Self) -> Vec<Edit>) -> Vec<Edit> {
        if self.others.is_empty() {
            return op(self);
        }
        let since = self.history.latest_step();
        let before = self.caret_set();
        let cursors = self.take_cursors();
        self.history.seal();
        self.history.begin_group();
        let mut done: Vec<(Cursor, bool)> = Vec::with_capacity(cursors.len());
        let mut edits = Vec::new();
        for (cursor, primary) in cursors.into_iter().rev() {
            self.load_cursor(cursor);
            let applied = op(self);
            for edit in &applied {
                for (later, _) in &mut done {
                    later.shift(edit);
                }
            }
            done.push((self.primary_cursor(), primary));
            edits.extend(applied);
        }
        self.history.end_group();
        self.set_cursors(done);
        let after = self.caret_set();
        self.history.set_step_carets(since, before, after);
        edits
    }

    /// Like [`each_caret`](Self::each_caret), once per line holding a caret, for actions
    /// that work on whole lines.
    pub(crate) fn each_caret_line(&mut self, op: impl FnMut(&mut Self) -> Vec<Edit>) -> Vec<Edit> {
        let mut seen = std::collections::BTreeSet::new();
        let mut cursors = self.take_cursors();
        cursors.retain(|(cursor, primary)| {
            let line = self.buffer.point_at(cursor.caret).line.get();
            seen.insert(line) || *primary
        });
        self.set_cursors(cursors);
        self.each_caret(op)
    }

    /// Moves every caret.
    pub(crate) fn apply_motion(&mut self, motion: Motion, extend: bool) {
        if extend && self.column_mode && self.extend_block(motion) {
            return;
        }
        if self.others.is_empty() {
            self.apply_motion_one(motion, extend);
            return;
        }
        let cursors = self.take_cursors();
        let moved = cursors
            .into_iter()
            .map(|(cursor, primary)| {
                self.load_cursor(cursor);
                self.apply_motion_one(motion, extend);
                (self.primary_cursor(), primary)
            })
            .collect();
        self.set_cursors(moved);
    }

    /// The selected text of every caret, in text order, one per line as IDEA copies it.
    pub(crate) fn selected_texts(&self) -> Vec<String> {
        self.cursors()
            .iter()
            .map(|cursor| self.buffer.text(cursor.range()).unwrap_or_default())
            .collect()
    }

    /// Pastes at every caret: one line of `text` each when the line count matches the caret
    /// count, else the whole text at each.
    pub(crate) fn paste_at_carets(&mut self, text: &str) -> Vec<Edit> {
        let count = self.caret_count();
        let normalized = text.replace("\r\n", "\n");
        let lines: Vec<&str> = normalized.trim_end_matches('\n').split('\n').collect();
        if count == 1 || lines.len() != count {
            return self.each_caret(|model| model.paste(text));
        }
        let mut pieces = lines.into_iter().rev();
        self.each_caret(|model| match pieces.next() {
            Some(piece) => model.paste(piece),
            None => Vec::new(),
        })
    }

    /// Adds a caret on the line above or below the topmost or bottommost one, at the
    /// primary caret's column.
    pub(crate) fn clone_caret(&mut self, above: bool) -> bool {
        let cursors = self.cursors();
        let edge = if above {
            cursors.first()
        } else {
            cursors.last()
        };
        let Some(edge) = edge.copied() else {
            return false;
        };
        let line = self.buffer.point_at(edge.caret).line.get();
        let target = if above {
            line.checked_sub(1)
        } else {
            Some(line + 1).filter(|next| *next < self.buffer.line_count())
        };
        let Some(target) = target else {
            return false;
        };
        let point = self.caret_point();
        let column = *self
            .goal_column
            .get_or_insert_with(|| self.buffer.char_column(point));
        let offset = self.offset_at_char_column(LineIndex(target), column);
        let goal = self.goal_column;
        self.add_cursor(offset, offset);
        self.goal_column = goal;
        true
    }

    /// Selects the word at the caret, or adds a selection at the next occurrence of the
    /// primary selection after it, wrapping at the end. Starting from the caret's word
    /// limits the matches to whole words.
    pub(crate) fn select_next_occurrence(&mut self) -> bool {
        if !self.has_selection() {
            let found = self.select_word_at(self.caret);
            self.word_occurrences = found;
            return found;
        }
        let whole_words = self.word_occurrences;
        let needle = self.selected_text();
        let taken: Vec<ByteRange> = self.cursors().iter().map(Cursor::range).collect();
        let found = self
            .occurrences(&needle, whole_words)
            .into_iter()
            .filter(|range| !taken.contains(range))
            .min_by_key(|range| (range.start < self.selection().end, range.start));
        let Some(found) = found else {
            return false;
        };
        self.add_cursor(found.start, found.end);
        true
    }

    pub(crate) fn select_all_occurrences(&mut self) -> bool {
        if !self.has_selection() && !self.select_next_occurrence() {
            return false;
        }
        let whole_words = self.word_occurrences;
        let needle = self.selected_text();
        let primary = self.selection();
        let mut cursors: Vec<(Cursor, bool)> = self
            .occurrences(&needle, whole_words)
            .into_iter()
            .map(|range| {
                let cursor = Cursor {
                    anchor: range.start,
                    caret: range.end,
                    goal: None,
                };
                (cursor, range == primary)
            })
            .collect();
        if cursors.is_empty() {
            return false;
        }
        cursors.retain(|(cursor, primary)| *primary || cursor.range() != self.selection());
        self.others.clear();
        self.set_cursors(cursors);
        true
    }

    fn occurrences(&self, needle: &str, whole_words: bool) -> Vec<ByteRange> {
        let options = dumbj_text::search::SearchOptions {
            case_sensitive: true,
        };
        dumbj_text::search::find_all(&self.buffer, needle, options, || false)
            .into_iter()
            .filter(|range| !whole_words || self.is_whole_word(range))
            .collect()
    }

    fn is_whole_word(&self, range: &ByteRange) -> bool {
        self.buffer.word_range_at(range.start).as_ref() == Some(range)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{marked, render};
    use super::*;

    fn with_carets(text: &str) -> EditorModel {
        let plain: String = text.chars().filter(|c| *c != '|').collect();
        let mut model = EditorModel::new(dumbj_text::Buffer::new(&plain));
        let offsets: Vec<usize> = text
            .match_indices('|')
            .enumerate()
            .map(|(index, (at, _))| at - index)
            .collect();
        for (index, at) in offsets.into_iter().enumerate() {
            if index == 0 {
                model.move_to(ByteOffset(at), false);
            } else {
                model.add_cursor(ByteOffset(at), ByteOffset(at));
            }
        }
        model
    }

    fn show(model: &EditorModel) -> String {
        let mut text = model.buffer().to_string();
        for cursor in model.cursors().iter().rev() {
            let range = cursor.range();
            if range.is_empty() {
                text.insert(range.start.get(), '|');
            } else {
                text.insert(range.end.get(), ']');
                text.insert(range.start.get(), '[');
            }
        }
        text
    }

    #[test]
    fn typing_and_deleting_happen_at_every_caret() {
        let mut model = with_carets("a|b\nc|d\ne|");
        model.each_caret(|m| m.insert("x"));
        assert_eq!(show(&model), "ax|b\ncx|d\nex|");
        model.each_caret(|m| m.backspace(&[]));
        model.each_caret(|m| m.backspace(&[]));
        assert_eq!(show(&model), "|b\n|d\n|");
        model.undo();
        assert_eq!(show(&model), "a|b\nc|d\ne|", "one step per keystroke");
        model.undo();
        model.undo();
        assert_eq!(show(&model), "a|b\nc|d\ne|", "every caret comes back");
        model.redo();
        assert_eq!(show(&model), "ax|b\ncx|d\nex|");
    }

    #[test]
    fn carets_that_meet_merge() {
        let mut model = with_carets("ab|c|d");
        model.each_caret(|m| m.backspace(&[]));
        assert_eq!(
            show(&model),
            "a|d",
            "the second backspace lands on the first caret"
        );
        assert_eq!(model.caret_count(), 1);
        let mut moving = with_carets("|a|b");
        moving.apply_motion(Motion::LineStart, false);
        assert_eq!(moving.caret_count(), 1);
    }

    #[test]
    fn motions_move_every_caret() {
        let mut model = with_carets("ab|c\nde|f");
        model.apply_motion(Motion::WordLeft, true);
        assert_eq!(show(&model), "[ab]c\n[de]f");
        model.apply_motion(Motion::Down, false);
        assert_eq!(
            show(&model),
            "abc\n|def|",
            "the last line's caret goes to its end"
        );
        model.apply_motion(Motion::TextEnd, false);
        assert_eq!(model.caret_count(), 1, "both land at the end");
    }

    #[test]
    fn line_actions_run_once_per_line() {
        let mut model = with_carets("a|a|\nb\nc|");
        model.each_caret_line(EditorModel::delete_line);
        assert_eq!(model.buffer().to_string(), "b");
        let mut comment = with_carets("|a\n|b\nc");
        comment.each_caret_line(|m| m.toggle_line_comment("//"));
        assert_eq!(comment.buffer().to_string(), "// a\n// b\nc");
    }

    #[test]
    fn paste_splits_lines_over_carets() {
        let mut model = with_carets("|\n|\n|");
        model.paste_at_carets("one\ntwo\nthree\n");
        assert_eq!(show(&model), "one|\ntwo|\nthree|");
        let mut whole = with_carets("|-|");
        whole.paste_at_carets("x\ny\nz");
        assert_eq!(show(&whole), "x\ny\nz|-x\ny\nz|");
        assert_eq!(whole.selected_texts(), ["", ""]);
    }

    #[test]
    fn occurrences_are_added_one_by_one_or_all_at_once() {
        let mut model = marked("foo |foo food foo");
        assert!(model.select_next_occurrence());
        assert_eq!(render(&model), "foo [foo] food foo", "first the word");
        assert!(model.select_next_occurrence());
        assert_eq!(show(&model), "foo [foo] food [foo]", "skips food");
        assert!(model.select_next_occurrence());
        assert_eq!(show(&model), "[foo] [foo] food [foo]", "wraps around");
        assert!(!model.select_next_occurrence(), "all taken");
        assert!(model.remove_primary_cursor());
        assert_eq!(show(&model), "foo [foo] food [foo]");
        let mut text = marked("[foo] food");
        assert!(text.select_next_occurrence());
        assert_eq!(
            show(&text),
            "[foo] [foo]d",
            "a selection matches inside words"
        );
        let mut all = marked("a.|b a.b ab");
        assert!(all.select_all_occurrences());
        assert_eq!(show(&all), "a.[b] a.[b] ab");
    }

    #[test]
    fn a_click_adds_or_removes_a_caret() {
        let mut model = with_carets("|ab|cd");
        let before = model.cursors();
        model.move_to(ByteOffset(4), false);
        assert!(model.toggle_cursor(ByteOffset(4), before));
        assert_eq!(show(&model), "|ab|cd|");
        let before = model.cursors();
        model.move_to(ByteOffset(2), false);
        assert!(model.toggle_cursor(ByteOffset(2), before));
        assert_eq!(show(&model), "|abcd|");
    }

    #[test]
    fn clone_caret_keeps_the_column() {
        let mut model = marked("abcd\nx\nabcd|\nabcd");
        assert!(model.clone_caret(true));
        assert!(model.clone_caret(true));
        assert_eq!(show(&model), "abcd|\nx|\nabcd|\nabcd");
        assert!(!model.clone_caret(true), "nothing above the first line");
        assert!(model.clone_caret(false));
        assert_eq!(show(&model), "abcd|\nx|\nabcd|\nabcd|");
        assert!(model.collapse_cursors());
        assert_eq!(model.caret_count(), 1);
    }
}
