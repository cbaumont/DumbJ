use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use dumbj_actions::{Action, MouseStroke};
use dumbj_index::{
    Decision, Index, IndexStore, ProjectIndexer, Resolution, Target, cache_path, warm_hierarchy,
};
use dumbj_settings::UiRole;
use dumbj_text::ByteOffset;
use gpui::{
    Context, IntoElement, MouseButton, ScrollStrategy, Task, UniformListScrollHandle, Window, div,
    prelude::*, px, uniform_list,
};

use super::Workspace;
use super::popup::{list_height, popup_box, popup_layer};
use crate::cancel::CancelFlag;
use crate::theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Location {
    pub(super) path: PathBuf,
    pub(super) offset: ByteOffset,
}

#[derive(Debug, Default)]
pub(super) struct NavigationHistory {
    entries: Vec<Location>,
    current: usize,
}

const MAX_HISTORY: usize = 200;

impl NavigationHistory {
    pub(super) fn record_jump(&mut self, from: Location, to: Location) {
        self.entries.truncate(self.current + 1);
        if self.entries.last() != Some(&from) {
            self.entries.push(from);
        }
        self.entries.push(to);
        let excess = self.entries.len().saturating_sub(MAX_HISTORY);
        self.entries.drain(..excess);
        self.current = self.entries.len() - 1;
    }

    pub(super) fn can_go_back(&self) -> bool {
        self.current > 0
    }

    pub(super) fn can_go_forward(&self) -> bool {
        self.current + 1 < self.entries.len()
    }

    pub(super) fn back(&mut self) -> Option<Location> {
        self.current = self.current.checked_sub(1)?;
        self.entries.get(self.current).cloned()
    }

    pub(super) fn forward(&mut self) -> Option<Location> {
        let next = self.entries.get(self.current + 1)?.clone();
        self.current += 1;
        Some(next)
    }
}

const CHOOSER_ROW_HEIGHT: f32 = 26.;

pub(super) struct ChooserItem {
    pub(super) label: String,
    pub(super) detail: String,
    pub(super) location: Location,
    /// A one-based line to jump to instead of `location.offset`, for places that are
    /// remembered by line.
    pub(super) line: Option<usize>,
    pub(super) key: Option<char>,
}

impl ChooserItem {
    pub(super) fn new(label: String, detail: String, location: Location) -> Self {
        Self {
            label,
            detail,
            location,
            line: None,
            key: None,
        }
    }

    pub(super) fn at_line(
        label: String,
        detail: String,
        path: PathBuf,
        line: usize,
        key: Option<char>,
    ) -> Self {
        Self {
            label,
            detail,
            location: Location {
                path,
                offset: ByteOffset::ZERO,
            },
            line: Some(line),
            key,
        }
    }
}

pub(super) struct Chooser {
    title: String,
    items: Vec<ChooserItem>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// How reliable the items are, shown next to the title; `None` for exact lists.
    badge: Option<&'static str>,
}

impl Chooser {
    pub(super) fn new(title: String, items: Vec<ChooserItem>) -> Self {
        Self {
            title,
            items,
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            badge: Some("best guess"),
        }
    }

    pub(super) fn smart(title: String, items: Vec<ChooserItem>) -> Self {
        Self {
            badge: Some("exact"),
            ..Self::new(title, items)
        }
    }

    pub(super) fn exact(title: String, items: Vec<ChooserItem>) -> Self {
        Self {
            badge: None,
            ..Self::new(title, items)
        }
    }

    pub(super) fn item_for_key(&self, key: char) -> Option<usize> {
        let key = key.to_ascii_uppercase();
        self.items.iter().position(|item| item.key == Some(key))
    }
}

pub(super) struct Indexing {
    done: Arc<AtomicUsize>,
    _cancel: CancelFlag,
    _task: Task<()>,
}

type SharedIndexer = Arc<Mutex<Option<ProjectIndexer>>>;

#[derive(Default)]
pub(super) struct IndexUpkeep {
    indexer: Option<(PathBuf, SharedIndexer)>,
    pub(super) saved: Vec<PathBuf>,
    pub(super) whole_project: bool,
    pub(super) timer: Option<Task<()>>,
}

pub(super) enum IndexJob {
    Project,
    Files(Vec<PathBuf>),
}

fn open_indexer(root: PathBuf) -> ProjectIndexer {
    let store = cache_path(&root)
        .ok_or_else(|| "no cache directory".to_owned())
        .and_then(|path| IndexStore::open(&path).map_err(|error| error.to_string()))
        .inspect_err(|reason| {
            tracing::warn!(%reason, "index cache unavailable; indexing without it");
        })
        .ok();
    ProjectIndexer::new(root, store)
}

impl Workspace {
    pub(super) fn step_in_editor(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor() else {
            return;
        };
        editor.update(cx, |editor, cx| match action {
            Action::FindNext | Action::FindPrevious => {
                editor.find_next(action == Action::FindNext, cx);
            }
            Action::NextMethod | Action::PreviousMethod => {
                editor.go_to_method(action == Action::NextMethod, cx);
            }
            _ => {}
        });
    }

    pub(super) fn start_indexing(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.run_indexer(root, IndexJob::Project, cx);
    }

    pub(super) fn run_indexer(&mut self, root: PathBuf, job: IndexJob, cx: &mut Context<Self>) {
        let indexer = match &self.upkeep.indexer {
            Some((at, indexer)) if *at == root => indexer.clone(),
            _ => {
                let indexer = SharedIndexer::default();
                self.upkeep.indexer = Some((root.clone(), indexer.clone()));
                indexer
            }
        };
        let done = Arc::new(AtomicUsize::new(0));
        let cancel = CancelFlag::default();
        let (progress, cancelled) = (done.clone(), cancel.shared());
        let task = cx.spawn(async move |this, cx| {
            let started = std::time::Instant::now();
            let index = cx
                .background_spawn(async move {
                    let report = |count| progress.store(count, Ordering::Relaxed);
                    let mut indexer = indexer.lock().unwrap_or_else(PoisonError::into_inner);
                    let indexer = indexer.get_or_insert_with(|| open_indexer(root));
                    let index = match job {
                        IndexJob::Project => indexer.index(&cancelled, report),
                        IndexJob::Files(paths) => indexer.update(&paths),
                    };
                    if let Some(index) = &index {
                        warm_hierarchy(index);
                    }
                    index
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(index) = index {
                    tracing::info!(
                        files = index.file_count(),
                        symbols = index.symbol_count(),
                        elapsed = ?started.elapsed(),
                        "project indexed"
                    );
                    this.index = Some(index);
                    this.sync_watched_files(cx);
                    for (editor, path) in this.working_editors() {
                        this.refresh_gutter_icons(&editor, &path, cx);
                    }
                    this.index_revision_editors(cx);
                    this.build_head_index(cx);
                }
                this.indexing = None;
                cx.notify();
            });
        });
        self.indexing = Some(Indexing {
            done,
            _cancel: cancel,
            _task: task,
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let running = this.update(cx, |this, cx| {
                    cx.notify();
                    this.indexing.is_some()
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn index_status(&self) -> Option<String> {
        match (&self.indexing, &self.index) {
            (Some(indexing), _) => Some(format!(
                "Indexing… {} files",
                indexing.done.load(Ordering::Relaxed)
            )),
            (None, Some(_)) => Some(self.smart_label()),
            (None, None) => None,
        }
    }

    pub(super) fn current_location(&self, cx: &Context<Self>) -> Option<Location> {
        let tab = self.active_tab().filter(|_| !self.in_revision())?;
        Some(Location {
            path: tab.path.clone(),
            offset: tab.editor.read(cx).caret_offset(),
        })
    }

    fn show_location(&mut self, location: Location, window: &mut Window, cx: &mut Context<Self>) {
        self.open_file(location.path, window, cx);
        if let Some(editor) = self.active_editor() {
            editor.update(cx, |editor, cx| editor.go_to_offset(location.offset, cx));
        }
    }

    pub(super) fn navigate_to(
        &mut self,
        to: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.record_current_location(cx);
        if let Some(from) = self.current_location(cx) {
            self.history.record_jump(from, to.clone());
        }
        self.smart.last_jump = Some(to.clone());
        self.show_location(to, window, cx);
    }

    pub(super) fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_current_location(cx);
        if let Some(location) = self.history.back() {
            self.show_location(location, window, cx);
        }
    }

    pub(super) fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_current_location(cx);
        if let Some(location) = self.history.forward() {
            self.show_location(location, window, cx);
        }
    }

    fn chooser_item(index: &Index, target: &Target) -> ChooserItem {
        let file = index
            .file_by_path(&target.path)
            .and_then(|id| index.file(id));
        let label = target
            .symbol
            .map_or_else(String::new, |id| index.qualified_name(id));
        let detail = super::package_and_file(
            file.and_then(|file| file.facts.package.clone()),
            Some(&target.path),
        );
        let location = Location {
            path: target.path.clone(),
            offset: target.range.start,
        };
        ChooserItem::new(label, detail, location)
    }

    pub(super) fn goto_declaration_with(
        &mut self,
        smart: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(index), Some(editor)) = (self.active_index(cx), self.active_editor()) else {
            return;
        };
        let resolution = editor.read(cx).resolve_at_caret(&index);
        let Some(Resolution {
            reference,
            targets,
            decision,
        }) = resolution
        else {
            return;
        };
        if reference.role == dumbj_syntax::ReferenceRole::Declaration {
            // On a declaration there is nowhere to go, so show where it is used (as IDEA does).
            self.find_usages(true, cx);
            return;
        }
        if smart && self.smart_goto(dumbj_lsp::GotoKind::Definition, window, cx) {
            return;
        }
        match (decision, targets.first()) {
            (Decision::Jump, Some(target)) => {
                let to = Location {
                    path: target.path.clone(),
                    offset: target.range.start,
                };
                self.navigate_to(to, window, cx);
            }
            (Decision::Choose, Some(_)) => {
                let items = targets
                    .iter()
                    .map(|target| Self::chooser_item(&index, target))
                    .collect();
                let title = format!("Declarations of {}", reference.name);
                self.chooser = Some(Chooser::new(title, items));
                // The chooser has no text field; keys reach it through the window.
                let focus = self.focus.clone();
                window.focus(&focus, cx);
            }
            _ => {
                let editor = editor.read(cx);
                let library = editor.library_targets_at_caret(&index);
                let function = editor.library_function_at_caret(&index);
                self.goto_library(reference.name, library, function, window, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn on_editor_mouse(
        &mut self,
        stroke: MouseStroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let enabled = self.enabled_actions(window, cx);
        if let Some(action) = self
            .dispatcher
            .mouse_down(stroke, |action| enabled.contains(&action))
        {
            self.perform(action, window, cx);
        }
    }

    fn close_chooser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chooser = None;
        self.focus_fallback(window, cx);
        cx.notify();
    }

    pub(super) fn accept_chooser(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let item = self
            .chooser
            .take()
            .and_then(|chooser| chooser.items.into_iter().nth(index));
        match item {
            Some(ChooserItem {
                location,
                line: Some(line),
                ..
            }) => self.navigate_to_line(location.path, line, window, cx),
            Some(item) => self.navigate_to(item.location, window, cx),
            None => self.focus_fallback(window, cx),
        }
        cx.notify();
    }

    pub(super) fn chooser_action(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chooser) = self.chooser.as_mut() else {
            return;
        };
        let last = chooser.items.len().saturating_sub(1);
        match action {
            Action::MoveUp => chooser.selected = chooser.selected.saturating_sub(1),
            Action::MoveDown => chooser.selected = (chooser.selected + 1).min(last),
            Action::MoveTextStart => chooser.selected = 0,
            Action::MoveTextEnd => chooser.selected = last,
            Action::MovePageUp => chooser.selected = chooser.selected.saturating_sub(10),
            Action::MovePageDown => chooser.selected = (chooser.selected + 10).min(last),
            Action::Enter => {
                let selected = chooser.selected;
                self.accept_chooser(selected, window, cx);
            }
            Action::Escape => self.close_chooser(window, cx),
            _ => {}
        }
        if let Some(chooser) = self.chooser.as_ref() {
            chooser
                .scroll
                .scroll_to_item(chooser.selected, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn render_chooser_row(
        chooser: &Chooser,
        index: usize,
        item: &ChooserItem,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let selected = index == chooser.selected;
        div()
            .id(("chooser-row", index))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.))
            .px(px(10.))
            .w_full()
            .h(px(CHOOSER_ROW_HEIGHT))
            .rounded(px(4.))
            .when(selected, |row| row.bg(theme::ui(cx, UiRole::Selected)))
            .when(!selected, |row| {
                row.hover(|style| style.bg(theme::ui(cx, UiRole::Hover)))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.accept_chooser(index, window, cx);
                }),
            )
            .child(div().flex_none().child(item.label.clone()))
            .child(
                div()
                    .truncate()
                    .text_color(theme::ui(cx, UiRole::TextFaint))
                    .child(item.detail.clone()),
            )
    }

    pub(super) fn render_chooser(chooser: &Chooser, cx: &mut Context<Self>) -> impl IntoElement {
        let count = chooser.items.len();
        let list_height = list_height(CHOOSER_ROW_HEIGHT, count, 14);
        let rows = uniform_list(
            "chooser-rows",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                let Some(chooser) = this.chooser.as_ref() else {
                    return Vec::new();
                };
                range
                    .filter_map(|index| Some((index, chooser.items.get(index)?)))
                    .map(|(index, item)| {
                        Self::render_chooser_row(chooser, index, item, cx).into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&chooser.scroll)
        .h(list_height);
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(10.))
            .pb(px(6.))
            .text_color(theme::ui(cx, UiRole::TextMuted))
            .child(chooser.title.clone())
            .children(chooser.badge.map(|badge| {
                div()
                    .px(px(6.))
                    .rounded(px(4.))
                    .bg(theme::ui(cx, UiRole::InputBackground))
                    .text_color(theme::ui(cx, UiRole::Warning))
                    .text_size(px(11.))
                    .child(badge)
            }));
        let popup = popup_box(cx)
            .w(px(720.))
            .flex()
            .flex_col()
            .p(px(8.))
            .child(header)
            .child(rows);
        popup_layer("chooser-layer", 140., Workspace::close_chooser, popup, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str, offset: usize) -> Location {
        Location {
            path: PathBuf::from(path),
            offset: ByteOffset(offset),
        }
    }

    #[test]
    fn back_and_forward_walk_the_jumps() {
        let mut history = NavigationHistory::default();
        assert!(!history.can_go_back() && !history.can_go_forward());
        assert_eq!(history.back(), None);
        history.record_jump(at("a", 1), at("b", 2));
        history.record_jump(at("b", 2), at("c", 3));
        assert!(history.can_go_back());
        assert_eq!(history.back(), Some(at("b", 2)));
        assert_eq!(history.back(), Some(at("a", 1)));
        assert_eq!(history.back(), None);
        assert!(history.can_go_forward());
        assert_eq!(history.forward(), Some(at("b", 2)));
        assert_eq!(history.forward(), Some(at("c", 3)));
        assert_eq!(history.forward(), None);
    }

    #[test]
    fn a_jump_after_moving_the_caret_keeps_both_places() {
        let mut history = NavigationHistory::default();
        history.record_jump(at("a", 1), at("b", 2));
        history.record_jump(at("b", 50), at("c", 3));
        assert_eq!(history.back(), Some(at("b", 50)));
        assert_eq!(history.back(), Some(at("b", 2)));
        assert_eq!(history.back(), Some(at("a", 1)));
    }

    #[test]
    fn a_new_jump_drops_the_forward_entries() {
        let mut history = NavigationHistory::default();
        history.record_jump(at("a", 1), at("b", 2));
        history.record_jump(at("b", 2), at("c", 3));
        assert_eq!(history.back(), Some(at("b", 2)));
        history.record_jump(at("b", 2), at("d", 4));
        assert!(!history.can_go_forward());
        assert_eq!(history.back(), Some(at("b", 2)));
        assert_eq!(history.forward(), Some(at("d", 4)));
    }

    #[test]
    fn the_history_is_bounded() {
        let mut history = NavigationHistory::default();
        for step in 0..500 {
            history.record_jump(at("f", step), at("f", step + 1));
        }
        let mut steps = 0;
        while history.back().is_some() {
            steps += 1;
        }
        assert_eq!(steps, MAX_HISTORY - 1);
    }
}
