use dumbj_settings::UiRole;
use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};

use crate::theme;

pub(crate) struct Tooltip {
    title: SharedString,
    shortcut: Option<SharedString>,
}

impl Tooltip {
    pub(crate) fn view(
        title: impl Into<SharedString>,
        shortcut: Option<String>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let (title, shortcut) = (title.into(), shortcut.map(SharedString::from));
        move |_, cx| {
            let (title, shortcut) = (title.clone(), shortcut.clone());
            cx.new(|_| Self { title, shortcut }).into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .gap(px(8.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(4.))
            .bg(theme::ui(cx, UiRole::PopupBackground))
            .border_1()
            .border_color(theme::ui(cx, UiRole::PopupBorder))
            .shadow_md()
            .text_size(px(12.))
            .text_color(theme::ui(cx, UiRole::Text))
            .child(self.title.clone())
            .children(self.shortcut.clone().map(|shortcut| {
                div()
                    .text_color(theme::ui(cx, UiRole::TextMuted))
                    .child(shortcut)
            }))
    }
}
