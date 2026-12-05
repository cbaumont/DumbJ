use dumbj_settings::{Rgba, Theme, UiRole};
use dumbj_syntax::HighlightKind;
use gpui::{App, Global, Hsla, InteractiveElement, Styled};

pub(crate) struct ActiveTheme(pub(crate) Theme);

impl Global for ActiveTheme {}

fn to_hsla(color: Rgba) -> Hsla {
    gpui::rgba(color.to_u32()).into()
}

pub(crate) fn ui(cx: &App, role: UiRole) -> Hsla {
    to_hsla(cx.global::<ActiveTheme>().0.ui(role))
}

pub(crate) fn syntax(cx: &App, kind: HighlightKind) -> Hsla {
    to_hsla(cx.global::<ActiveTheme>().0.syntax(kind))
}

pub(crate) fn list_row<E: Styled + InteractiveElement>(
    row: E,
    selected: bool,
    focused: bool,
    cx: &App,
) -> E {
    match (selected, focused) {
        (true, true) => row.bg(ui(cx, UiRole::Selected)),
        (true, false) => row.bg(ui(cx, UiRole::SelectedInactive)),
        (false, _) => row.hover(|style| style.bg(ui(cx, UiRole::Hover))),
    }
}
