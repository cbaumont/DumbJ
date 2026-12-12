use dumbj_actions::Action;
use gpui::{App, Context, Window};

use super::{FocusArea, ToolWindowState, Workspace};
use crate::editor::EditorView;

impl Workspace {
    /// Whether a control action, or one the popup of a change takes, can run; `None` for
    /// every other action.
    pub(super) fn control_enabled(
        &self,
        action: Action,
        popup_open: bool,
        window: &Window,
        cx: &App,
    ) -> Option<bool> {
        if self.change_peek_takes(action) {
            return Some(true);
        }
        let conflict = || {
            let editor = self.active_tab().map(|tab| tab.editor.read(cx));
            editor.is_some_and(EditorView::has_conflict)
        };
        Some(match action {
            Action::FindToggleCase | Action::FindToggleWords | Action::FindToggleRegex => {
                self.find_in_files.is_some()
            }
            Action::DiffToggleIgnoreWhitespace => self.active_diff().is_some() && !popup_open,
            Action::ReloadFromDisk | Action::KeepLocalChanges => !popup_open && conflict(),
            Action::HideActiveToolWindow => {
                !popup_open
                    && matches!(
                        self.focus_area(window, cx),
                        FocusArea::FindWindow
                            | FocusArea::HierarchyWindow
                            | FocusArea::Git
                            | FocusArea::Tree
                    )
            }
            _ => return None,
        })
    }

    /// Hides the tool window that has the focus and gives the focus back to the editor.
    fn hide_active_tool_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = match self.focus_area(window, cx) {
            FocusArea::FindWindow => self.find_window.as_mut().map(|w| &mut w.state),
            FocusArea::HierarchyWindow => self.hierarchy_window.as_mut().map(|w| &mut w.state),
            FocusArea::Git => self.git_window.as_mut().map(|w| &mut w.state),
            FocusArea::Tree => Some(&mut self.project_window),
            _ => None,
        };
        if let Some(state) = state {
            *state = ToolWindowState::Hidden;
            self.focus_fallback(window, cx);
            cx.notify();
        }
    }

    pub(super) fn control_action(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Action::HideActiveToolWindow => self.hide_active_tool_window(window, cx),
            Action::FindToggleCase => self.toggle_find_option(|t| t.match_case = !t.match_case, cx),
            Action::FindToggleWords => {
                self.toggle_find_option(|t| t.whole_word = !t.whole_word, cx);
            }
            Action::FindToggleRegex => self.toggle_find_option(|t| t.regex = !t.regex, cx),
            Action::DiffToggleIgnoreWhitespace => {
                if let Some(left) = self.active_diff().map(|diff| diff.left().entity_id()) {
                    self.toggle_ignore_whitespace(left, cx);
                }
            }
            Action::ReloadFromDisk | Action::KeepLocalChanges => {
                let Some(editor) = self.active_tab().map(|tab| tab.editor.clone()) else {
                    return;
                };
                editor.update(cx, |editor, cx| {
                    if action == Action::ReloadFromDisk {
                        editor.reload_from_disk(cx);
                    } else {
                        editor.keep_local_changes(cx);
                    }
                });
            }
            _ => {}
        }
        cx.notify();
    }
}
