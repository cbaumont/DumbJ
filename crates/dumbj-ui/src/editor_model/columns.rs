use dumbj_text::LineIndex;

use super::{Cursor, EditorModel, Motion};

/// A rectangular selection in character columns, and the primary cursor it last made:
/// once the carets change any other way the block no longer applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Block {
    anchor: (usize, usize),
    caret: (usize, usize),
    made: Cursor,
}

impl EditorModel {
    pub(crate) fn column_mode(&self) -> bool {
        self.column_mode
    }

    pub(crate) fn toggle_column_mode(&mut self) {
        self.column_mode = !self.column_mode;
        self.block = None;
    }

    fn line_chars(&self, line: usize) -> usize {
        self.buffer.line(LineIndex(line)).chars().count()
    }

    fn current_block(&self) -> Option<Block> {
        let primary = self.primary_cursor();
        match self.block {
            Some(block) if block.made == primary => Some(block),
            _ if !self.others.is_empty() => None,
            _ => {
                let at = |offset| {
                    let point = self.buffer.point_at(offset);
                    (point.line.get(), self.buffer.char_column(point))
                };
                Some(Block {
                    anchor: at(primary.anchor),
                    caret: at(primary.caret),
                    made: primary,
                })
            }
        }
    }

    /// Grows or shrinks the rectangle by moving its caret corner; every line it spans gets
    /// a cursor, clamped to the line's end. Carets made some other way are not a rectangle,
    /// so they extend one by one instead and this returns false.
    pub(super) fn extend_block(&mut self, motion: Motion) -> bool {
        let Some(mut block) = self.current_block() else {
            return false;
        };
        let (line, column) = block.caret;
        let last = self.buffer.line_count() - 1;
        let column_of =
            |model: &Self, offset| model.buffer.char_column(model.buffer.point_at(offset));
        block.caret = match motion {
            Motion::Left => (line, column.saturating_sub(1)),
            Motion::Right => {
                let (top, bottom) = (line.min(block.anchor.0), line.max(block.anchor.0));
                let widest = (top..=bottom)
                    .map(|line| self.line_chars(line))
                    .max()
                    .unwrap_or(0);
                (line, (column + 1).min(widest.max(column)))
            }
            Motion::Up => (line.saturating_sub(1), column),
            Motion::Down => ((line + 1).min(last), column),
            Motion::PageUp(lines) => (line.saturating_sub(lines), column),
            Motion::PageDown(lines) => ((line + lines).min(last), column),
            Motion::LineStart => (line, 0),
            Motion::LineEnd => (line, self.line_chars(line)),
            Motion::TextStart => (0, column),
            Motion::TextEnd => (last, column),
            Motion::WordLeft => (line, column_of(self, self.word_left())),
            Motion::WordRight => (line, column_of(self, self.word_right())),
        };
        self.make_block(block);
        true
    }

    fn make_block(&mut self, mut block: Block) {
        let (top, bottom) = (
            block.anchor.0.min(block.caret.0),
            block.anchor.0.max(block.caret.0),
        );
        let cursors = (top..=bottom)
            .map(|line| {
                let cursor = Cursor {
                    anchor: self.offset_at_char_column(LineIndex(line), block.anchor.1),
                    caret: self.offset_at_char_column(LineIndex(line), block.caret.1),
                    goal: Some(block.caret.1),
                };
                (cursor, line == block.caret.0)
            })
            .collect();
        self.history.seal();
        self.word_occurrences = false;
        self.set_cursors(cursors);
        block.made = self.primary_cursor();
        self.block = Some(block);
    }
}

#[cfg(test)]
mod tests {
    use dumbj_text::{Buffer, ByteOffset};

    use super::*;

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

    fn column_model(text: &str, at: usize) -> EditorModel {
        let mut model = EditorModel::new(Buffer::new(text));
        model.move_to(ByteOffset(at), false);
        model.toggle_column_mode();
        model
    }

    #[test]
    fn shift_arrows_select_a_rectangle() {
        let mut model = column_model("abcd\nef\nghij\n", 1);
        model.apply_motion(Motion::Down, true);
        model.apply_motion(Motion::Down, true);
        assert_eq!(show(&model), "a|bcd\ne|f\ng|hij\n");
        model.apply_motion(Motion::Right, true);
        model.apply_motion(Motion::Right, true);
        assert_eq!(show(&model), "a[bc]d\ne[f]\ng[hi]j\n");
        model.apply_motion(Motion::Up, true);
        assert_eq!(show(&model), "a[bc]d\ne[f]\nghij\n");
    }

    #[test]
    fn typing_replaces_every_row_and_ends_the_block() {
        let mut model = column_model("abcd\nefgh\n", 1);
        model.apply_motion(Motion::Down, true);
        model.apply_motion(Motion::Right, true);
        model.each_caret(|model| model.insert("X"));
        assert_eq!(show(&model), "aX|cd\neX|gh\n");
        model.apply_motion(Motion::Right, true);
        assert_eq!(show(&model), "aX[c]d\neX[g]h\n");
    }

    #[test]
    fn without_column_mode_shift_arrows_select_text() {
        let mut model = column_model("abcd\nefgh\n", 1);
        model.toggle_column_mode();
        model.apply_motion(Motion::Down, true);
        assert_eq!(show(&model), "a[bcd\ne]fgh\n");
    }
}
