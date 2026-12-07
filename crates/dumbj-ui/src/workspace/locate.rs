use dumbj_actions::Action;
use dumbj_index::Decision;
use gpui::{ClipboardItem, Context, Window};

use super::state::is_project_file;
use super::{LeftTool, ToolWindowState, Workspace};

impl Workspace {
    pub(super) fn locate_action(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Action::SelectIn => self.select_in_project(window, cx),
            Action::CopyReference => {
                if let Some(text) = self.reference_at_caret(cx) {
                    self.copy_with_notice(text, cx);
                }
            }
            _ => {
                if let Some(tab) = self.active_tab() {
                    self.copy_with_notice(tab.path.display().to_string(), cx);
                }
            }
        }
    }

    fn copy_with_notice(&mut self, text: String, cx: &mut Context<Self>) {
        self.status_message = Some(format!("Copied {text}"));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.notify();
    }

    fn select_in_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(project), Some(tab)) = (self.project.as_ref(), self.active_tab()) else {
            return;
        };
        if !is_project_file(&tab.path) || !tab.path.starts_with(&project.root) {
            self.status_message = Some("This file is not in the project folder".to_owned());
            cx.notify();
            return;
        }
        let path = tab.path.clone();
        project.tree.update(cx, |tree, cx| tree.reveal(&path, cx));
        let focus = project.tree.read(cx).focus_handle().clone();
        self.left_tool = LeftTool::Project;
        self.project_window = ToolWindowState::Visible;
        window.focus(&focus, cx);
        cx.notify();
    }

    /// The qualified name of the symbol at the caret when the dumb index is sure of it,
    /// else the file and line.
    fn reference_at_caret(&self, cx: &Context<Self>) -> Option<String> {
        let editor = self.active_editor()?.read(cx);
        let symbol = self.active_index(cx).and_then(|index| {
            let resolution = editor.resolve_at_caret(&index)?;
            let [target] = resolution.targets.as_slice() else {
                return None;
            };
            let sure = resolution.decision == Decision::Jump;
            target
                .symbol
                .filter(|_| sure)
                .map(|id| index.reference_text(id))
        });
        symbol.or_else(|| {
            let path = editor.path();
            let root = self.project.as_ref().map(|project| project.root.as_path());
            let shown = root
                .and_then(|root| path.strip_prefix(root).ok())
                .unwrap_or(path);
            Some(format!(
                "{}:{}",
                shown.display(),
                editor.caret_line_column().0
            ))
        })
    }
}
