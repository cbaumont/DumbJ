use dumbj_actions::Action;
use gpui::{Context, IntoElement, ParentElement, Styled, Window, div, px, svg};

use super::Workspace;
use dumbj_settings::UiRole;

use crate::text_input::TextInput;
use crate::theme;

impl Workspace {
    /// Opens the find bar with its replace row. A selection becomes the text to find, and
    /// then the replacement is what gets typed next.
    pub(super) fn open_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor() else {
            return;
        };
        let seeded = editor.read(cx).selection_for_search().is_some();
        self.open_find(window, cx);
        self.replace_open = true;
        if seeded {
            self.focus_replace(window, cx);
        }
        cx.notify();
    }

    pub(super) fn focus_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_input.update(cx, TextInput::select_all);
        let handle = self.replace_input.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    }

    pub(super) fn focus_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.find.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    }

    pub(super) fn replace_current(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor() else {
            return;
        };
        let replacement = self.replace_input.read(cx).text().to_owned();
        editor.update(cx, |editor, cx| editor.replace_current(&replacement, cx));
        cx.notify();
    }

    pub(super) fn replace_all(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor() else {
            return;
        };
        let replacement = self.replace_input.read(cx).text().to_owned();
        let count = editor.update(cx, |editor, cx| editor.replace_all(&replacement, cx));
        self.status_message = Some(match count {
            0 => "Nothing replaced".to_owned(),
            1 => "1 occurrence replaced".to_owned(),
            count => format!("{count} occurrences replaced"),
        });
        cx.notify();
    }

    pub(super) fn render_replace_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let field = div()
            .w(px(320.))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .py(px(3.))
            .rounded(px(4.))
            .bg(theme::ui(cx, UiRole::InputBackground))
            .text_color(theme::ui(cx, UiRole::Text))
            .child(
                svg()
                    .path("icons/pencil.svg")
                    .size(px(13.))
                    .flex_none()
                    .text_color(theme::ui(cx, UiRole::TextFaint)),
            )
            .child(self.replace_input.clone());
        let hint = |action: Action, label: &str| {
            let shortcut = self.shortcut(action).unwrap_or_default();
            div().flex().gap(px(4.)).child(label.to_owned()).child(
                div()
                    .text_color(theme::ui(cx, UiRole::TextFaint))
                    .child(shortcut),
            )
        };
        div()
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(10.))
            .bg(theme::ui(cx, UiRole::PanelBackground))
            .border_b_1()
            .border_color(theme::ui(cx, UiRole::Border))
            .text_color(theme::ui(cx, UiRole::TextMuted))
            .child(field)
            .child(hint(Action::Enter, "Replace"))
            .child(hint(Action::ReplaceAll, "Replace All"))
    }
}
