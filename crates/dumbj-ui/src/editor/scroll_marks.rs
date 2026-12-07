use std::collections::HashSet;
use std::sync::Arc;

use dumbj_settings::UiRole;
use dumbj_vcs::diff::HunkKind;

use super::EditorView;
use super::changes::ChangeMark;

const MIN_HEIGHT: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lane {
    /// Changed lines, as a thin strip at the left of the track.
    Changes,
    /// Problems, comments, search matches and usages.
    Marks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Mark {
    pub(super) line: usize,
    pub(super) lines: usize,
    pub(super) role: UiRole,
    pub(super) lane: Lane,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placed {
    pub(super) top: f32,
    pub(super) height: f32,
    pub(super) role: UiRole,
    pub(super) lane: Lane,
}

/// What the marks were built from: the buffer version and the identity of each source.
pub(super) type MarksKey = (u64, [usize; 5]);

/// Places `marks` on a track `height` tall for a file of `line_count` lines. Where marks
/// of the `Marks` lane fall on the same spot the earlier one is kept, so list the
/// important ones first.
#[expect(
    clippy::cast_precision_loss,
    reason = "line counts are far below 2^24 times the track height"
)]
pub(super) fn place(marks: &[Mark], line_count: usize, height: f32) -> Vec<Placed> {
    let per_line = height / line_count.max(1) as f32;
    let mut taken = HashSet::new();
    marks
        .iter()
        .filter_map(|mark| {
            let top = (mark.line as f32 * per_line)
                .min(height - MIN_HEIGHT)
                .max(0.);
            let mark_height = (mark.lines as f32 * per_line).max(MIN_HEIGHT);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a track is a few thousand pixels at most"
            )]
            let spot = (top / MIN_HEIGHT) as i32;
            (mark.lane == Lane::Changes || taken.insert(spot)).then_some(Placed {
                top,
                height: mark_height.min(height - top),
                role: mark.role,
                lane: mark.lane,
            })
        })
        .collect()
}

impl EditorView {
    fn marks_key(&self) -> MarksKey {
        (
            self.model.buffer().version(),
            [
                Arc::as_ptr(&self.problems) as usize,
                Arc::as_ptr(&self.search.matches) as usize,
                Arc::as_ptr(&self.usages) as usize,
                Arc::as_ptr(self.hunks()) as usize,
                self.blocks.len(),
            ],
        )
    }

    /// The marks of the whole file, rebuilt only when one of their sources changed.
    pub(super) fn scroll_marks(&mut self) -> Arc<Vec<Mark>> {
        let key = self.marks_key();
        if let Some((_, marks)) = self
            .scroll_marks
            .as_ref()
            .filter(|(built, _)| *built == key)
        {
            return marks.clone();
        }
        let buffer = self.model.buffer();
        let line_of = |offset| buffer.point_at(offset).line.get();
        let mark = |line, role| Mark {
            line,
            lines: 1,
            role,
            lane: Lane::Marks,
        };
        let mut marks = Vec::new();
        for role in [UiRole::Error, UiRole::Warning, UiRole::Info] {
            let found = self.problems.iter().filter(|problem| problem.role == role);
            marks.extend(found.map(|problem| mark(line_of(problem.range.start), role)));
        }
        marks.extend(
            self.blocks
                .iter()
                .map(|block| mark(block.line, UiRole::Accent)),
        );
        let matches = self.search.matches.iter();
        marks.extend(
            matches.map(|found| mark(line_of(found.start), UiRole::EditorSearchMatchCurrent)),
        );
        marks.extend(self.usages.iter().map(|usage| {
            let role = if usage.write {
                UiRole::EditorUsageWrite
            } else {
                UiRole::EditorUsageRead
            };
            mark(line_of(usage.range.start), role)
        }));
        marks.extend(self.hunks().iter().map(|hunk| {
            let kind = match hunk.kind {
                HunkKind::Added => ChangeMark::Added,
                HunkKind::Modified => ChangeMark::Modified,
                HunkKind::Deleted => ChangeMark::DeletedAbove,
            };
            Mark {
                line: hunk.new.start,
                lines: hunk.new.len(),
                role: kind.role(),
                lane: Lane::Changes,
            }
        }));
        let marks = Arc::new(marks);
        self.scroll_marks = Some((key, marks.clone()));
        marks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(at: usize, span: usize, role: UiRole, lane: Lane) -> Mark {
        Mark {
            line: at,
            lines: span,
            role,
            lane,
        }
    }

    #[test]
    fn marks_sit_at_their_share_of_the_track() {
        let marks = [
            mark(0, 1, UiRole::Error, Lane::Marks),
            mark(500, 1, UiRole::Warning, Lane::Marks),
            mark(999, 1, UiRole::Info, Lane::Marks),
            mark(250, 500, UiRole::Success, Lane::Changes),
        ];
        let placed = place(&marks, 1000, 400.);
        let spans: Vec<(f32, f32)> = placed.iter().map(|mark| (mark.top, mark.height)).collect();
        assert_eq!(spans, [(0., 2.), (200., 2.), (398., 2.), (100., 200.)]);
    }

    #[test]
    fn the_first_mark_keeps_a_spot_and_changes_never_give_way() {
        let marks = [
            mark(10, 1, UiRole::Error, Lane::Marks),
            mark(11, 1, UiRole::EditorUsageRead, Lane::Marks),
            mark(10, 1, UiRole::Success, Lane::Changes),
            mark(600, 1, UiRole::EditorUsageRead, Lane::Marks),
        ];
        let roles: Vec<UiRole> = place(&marks, 10_000, 400.)
            .iter()
            .map(|mark| mark.role)
            .collect();
        assert_eq!(
            roles,
            [UiRole::Error, UiRole::Success, UiRole::EditorUsageRead]
        );
    }

    #[test]
    fn a_short_file_spreads_over_the_track_and_an_empty_one_is_safe() {
        let placed = place(&[mark(1, 1, UiRole::Error, Lane::Marks)], 4, 400.);
        assert_eq!((placed[0].top, placed[0].height), (100., 100.));
        assert_eq!(place(&[], 0, 400.), []);
        assert_eq!(
            place(&[mark(0, 1, UiRole::Error, Lane::Marks)], 0, 0.).len(),
            1
        );
    }
}
