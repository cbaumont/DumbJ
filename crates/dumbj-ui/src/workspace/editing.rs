use std::time::Duration;

use dumbj_actions::Action;
use dumbj_settings::UiRole;
use gpui::{Context, Entity, IntoElement, Window, div, prelude::*, px, svg};

use super::Workspace;
use super::navigation::IndexJob;
use crate::editor::{EditorEvent, EditorView};
use crate::theme;
use crate::tooltip::Tooltip;

/// Saves that follow each other closely (a tab switch that saves two files) refresh the
/// index once.
const INDEX_REFRESH_DELAY: Duration = Duration::from_millis(300);

impl Workspace {
    pub(super) fn on_editor_event(
        &mut self,
        editor: &Entity<EditorView>,
        event: &EditorEvent,
        cx: &mut Context<Self>,
    ) {
        self.schedule_smart_sync(cx);
        match event {
            EditorEvent::Edited(changes) => {
                let Some(path) = self
                    .tabs
                    .iter()
                    .find(|tab| tab.editor == *editor)
                    .map(|tab| tab.path.clone())
                else {
                    return;
                };
                let mut moved = false;
                for change in changes {
                    moved |=
                        self.state
                            .shift_lines(&path, change.start, change.old_end, change.new_end);
                }
                if moved {
                    self.refresh_bookmark_marks(cx);
                    self.save_project_state(cx);
                }
            }
            EditorEvent::StatusChanged => cx.notify(),
            EditorEvent::EditingOff => {
                self.status_message = Some(match self.shortcut(Action::ToggleEditing) {
                    Some(shortcut) => format!("Editing is off; press {shortcut} to turn it on"),
                    None => "Editing is off; click Read-only to turn it on".to_owned(),
                });
                cx.notify();
            }
            EditorEvent::ChangeMarkClicked => self.show_change(cx),
            EditorEvent::SaveRefused(message) => {
                self.status_message = Some(message.clone());
                cx.notify();
            }
            EditorEvent::Synced => {
                self.upkeep.saved.push(editor.read(cx).path().to_path_buf());
                self.schedule_index_refresh(cx);
                self.refresh_repository(cx);
            }
        }
    }

    fn schedule_index_refresh(&mut self, cx: &mut Context<Self>) {
        self.upkeep.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(INDEX_REFRESH_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                let saved = std::mem::take(&mut this.upkeep.saved);
                let whole_project = std::mem::take(&mut this.upkeep.whole_project);
                let Some(root) = this.project.as_ref().map(|project| project.root.clone()) else {
                    return;
                };
                if whole_project || !saved.is_empty() {
                    this.refresh_find_results(cx);
                }
                if whole_project || this.index.is_none() {
                    this.run_indexer(root, IndexJob::Project, cx);
                } else if !saved.is_empty() {
                    this.run_indexer(root, IndexJob::Files(saved), cx);
                }
            });
        }));
    }

    pub(super) fn toggle_editing(&mut self, cx: &mut Context<Self>) {
        let on = !self.state.editing;
        if !on {
            self.save_all(cx);
        }
        self.state.editing = on;
        self.editing.set(on);
        self.save_project_state(cx);
        let state = if on { "on" } else { "off" };
        self.status_message = Some(format!("Editing is {state} for this project"));
        cx.notify();
    }

    pub(super) fn render_editing_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.state.editing;
        let (icon, label, role, title) = if on {
            (
                "icons/pencil.svg",
                "Editing",
                UiRole::Warning,
                "Turn editing off",
            )
        } else {
            (
                "icons/lock.svg",
                "Read-only",
                UiRole::Text,
                "Turn editing on",
            )
        };
        div()
            .id("editing-toggle")
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(20.))
            .px(px(8.))
            .rounded(px(4.))
            .border_1()
            .border_color(theme::ui(cx, if on { role } else { UiRole::Border }))
            .text_color(theme::ui(cx, role))
            .cursor_pointer()
            .hover(|style| style.bg(theme::ui(cx, UiRole::Hover)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_editing(cx);
                this.focus_fallback(window, cx);
            }))
            .tooltip(Tooltip::view(title, self.shortcut(Action::ToggleEditing)))
            .child(
                svg()
                    .path(icon)
                    .size(px(12.))
                    .text_color(theme::ui(cx, role)),
            )
            .child(label)
    }

    pub(super) fn save_all(&mut self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            tab.editor.update(cx, EditorView::save);
        }
    }

    pub(super) fn save_all_blocking(&mut self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            tab.editor.update(cx, EditorView::save_blocking);
        }
    }

    pub(super) fn on_window_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            for tab in &self.tabs {
                tab.editor.update(cx, EditorView::check_disk);
            }
            if self.project.is_some() && self.index.is_some() {
                self.upkeep.whole_project = true;
                self.schedule_index_refresh(cx);
            }
            self.refresh_repository(cx);
        } else {
            self.save_all(cx);
            self.remember_session(cx);
        }
    }

    pub(super) fn render_conflict_bar(
        editor: &Entity<EditorView>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px(px(8.))
                .py(px(2.))
                .rounded(px(4.))
                .bg(theme::ui(cx, UiRole::InputBackground))
                .text_color(theme::ui(cx, UiRole::Text))
                .hover(|style| style.bg(theme::ui(cx, UiRole::Selected)))
                .child(label)
        };
        let (reload, keep) = (editor.clone(), editor.clone());
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(6.))
            .border_b_1()
            .border_color(theme::ui(cx, UiRole::Border))
            .text_size(px(12.))
            .text_color(theme::ui(cx, UiRole::Warning))
            .child("This file changed on disk and has unsaved edits here.")
            .child(
                button("conflict-reload", "Reload from disk").on_click(move |_, _, cx| {
                    reload.update(cx, EditorView::reload_from_disk);
                }),
            )
            .child(
                button("conflict-keep", "Keep my edits").on_click(move |_, _, cx| {
                    keep.update(cx, EditorView::keep_local_changes);
                }),
            )
    }
}
