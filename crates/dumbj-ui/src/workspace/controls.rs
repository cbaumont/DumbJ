use dumbj_actions::Action;
use gpui::{App, Context};

use super::Workspace;
use crate::editor::EditorView;

impl Workspace {
    /// Whether a control action, or one the popup of a change takes, can run; `None` for
    /// every other action.
    pub(super) fn control_enabled(
        &self,
        action: Action,
        popup_open: bool,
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
            _ => return None,
        })
    }

    pub(super) fn control_action(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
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
