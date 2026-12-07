use std::sync::Arc;

use gpui::Context;

use super::EditorView;

pub(super) const ANNOTATION_CHARS: usize = 26;

impl EditorView {
    /// `labels` and `commits` have one entry per line of the file at HEAD.
    pub(crate) fn set_annotations(
        &mut self,
        labels: Option<Arc<Vec<String>>>,
        commits: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.annotation_commits = Arc::new(commits);
        self.annotation_width = labels.as_ref().map_or(0, |labels| {
            let longest = labels.iter().map(|label| label.chars().count()).max();
            longest.unwrap_or(0).min(ANNOTATION_CHARS) + 2
        });
        self.annotations = labels;
        cx.notify();
    }

    pub(crate) fn is_annotated(&self) -> bool {
        self.annotations.is_some()
    }

    /// The commit that last changed the caret's line; `None` for a line edited since HEAD.
    pub(crate) fn annotated_commit_at_caret(&self) -> Option<String> {
        let line = self.head_line(self.model.caret_point().line.get())?;
        self.annotation_commits.get(line).cloned()
    }

    pub(super) fn annotation(&self, line: usize) -> Option<&str> {
        let labels = self.annotations.as_ref()?;
        let label = labels.get(self.head_line(line)?)?;
        Some(label.as_str())
    }
}
