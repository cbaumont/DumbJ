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
            Action::ReplaceAll => self.replace_open && self.find_open && self.active.is_some(),
            Action::DiffToggleIgnoreWhitespace => self.active_diff().is_some() && !popup_open,
            Action::ReloadFromDisk | Action::KeepLocalChanges => !popup_open && conflict(),
            Action::HideActiveToolWindow => {
                !popup_open && self.tool_window_to_hide(window, cx).is_some()
            }
            _ => return None,
        })
    }

    pub(super) fn note_tool_window_focus(&mut self, window: &Window, cx: &App) {
        let area = self.focus_area(window, cx);
        if is_tool_window(area) {
            self.memory.last_tool_window = Some(area);
        }
    }

    fn tool_window_state(&self, area: FocusArea) -> Option<ToolWindowState> {
        match area {
            FocusArea::FindWindow => self.find_window.as_ref().map(|w| w.state),
            FocusArea::HierarchyWindow => self.hierarchy_window.as_ref().map(|w| w.state),
            FocusArea::Git => self.git_window.as_ref().map(|w| w.state),
            FocusArea::Tree => Some(self.project_window),
            _ => None,
        }
    }

    /// The focused tool window, else the one last focused, else the first one shown.
    fn tool_window_to_hide(&self, window: &Window, cx: &App) -> Option<FocusArea> {
        let focused = self.focus_area(window, cx);
        let shown = |area: &FocusArea| {
            self.tool_window_state(*area)
                .is_some_and(ToolWindowState::is_visible)
        };
        [focused]
            .into_iter()
            .chain(self.memory.last_tool_window)
            .chain(TOOL_WINDOWS)
            .filter(|area| is_tool_window(*area))
            .find(shown)
    }

    fn hide_active_tool_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.tool_window_to_hide(window, cx) else {
            return;
        };
        let state = match area {
            FocusArea::FindWindow => self.find_window.as_mut().map(|w| &mut w.state),
            FocusArea::HierarchyWindow => self.hierarchy_window.as_mut().map(|w| &mut w.state),
            FocusArea::Git => self.git_window.as_mut().map(|w| &mut w.state),
            FocusArea::Tree => Some(&mut self.project_window),
            _ => None,
        };
        if let Some(state) = state {
            *state = ToolWindowState::Hidden;
            if area == self.focus_area(window, cx) {
                self.focus_fallback(window, cx);
            }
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
            Action::ReplaceAll => self.replace_all(cx),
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

const TOOL_WINDOWS: [FocusArea; 4] = [
    FocusArea::FindWindow,
    FocusArea::HierarchyWindow,
    FocusArea::Git,
    FocusArea::Tree,
];

fn is_tool_window(area: FocusArea) -> bool {
    TOOL_WINDOWS.contains(&area)
}
