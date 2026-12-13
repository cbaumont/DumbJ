use std::path::{Path, PathBuf};

use dumbj_settings::{
    OpenTab, ProjectState, RecentLocation, RecentProjects, state_base, state_dir,
};
use dumbj_text::ByteOffset;
use gpui::{AppContext, Context, Window};

use super::{ToolWindowState, Workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StateSave {
    Idle,
    Running,
    RunningStale,
}

#[derive(Default)]
pub(super) struct SessionMemory {
    /// Set while the last session's tabs reopen, which must not be recorded as visits.
    restoring: bool,
    /// Most recent first, for Open Recent.
    pub(super) recent_projects: Vec<PathBuf>,
    /// The tool window that last had the focus, which Hide Active Tool Window hides from
    /// anywhere else.
    pub(super) last_tool_window: Option<super::FocusArea>,
}

/// Library sources and files of a commit open from virtual paths; they are not the
/// project's files.
pub(super) fn is_project_file(path: &Path) -> bool {
    path.is_absolute()
        && dumbj_jars::split_virtual_path(path).is_none()
        && dumbj_vcs::split_revision_path(path).is_none()
}

fn forget_missing_files(state: &mut ProjectState) {
    state.recent_files.retain(|path| path.exists());
    state.recent_locations.retain(|place| place.path.exists());
    state.bookmarks.retain(|bookmark| bookmark.path.exists());
    state.retain_open_tabs(Path::exists);
}

impl Workspace {
    pub(super) fn load_project_state(
        &mut self,
        root: PathBuf,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.state = ProjectState::default();
        self.editing.set(false);
        self.state_dir = None;
        cx.spawn_in(window, async move |this, cx| {
            let loaded = cx
                .background_spawn(async move {
                    let dir = state_dir(&root)?;
                    let mut state = ProjectState::load(&dir).unwrap_or_else(|error| {
                        tracing::warn!(%error, "ignoring the unreadable project state");
                        ProjectState::default()
                    });
                    forget_missing_files(&mut state);
                    Some((dir, state))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some((dir, loaded)) = loaded else { return };
                this.state_dir = Some(dir);
                this.merge_loaded_state(loaded, window, cx);
            });
        })
        .detach();
    }

    /// Reads the recent projects for Open Recent, first putting `opened` at their head.
    pub(super) fn load_recent_projects(opened: Option<PathBuf>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let roots = cx
                .background_spawn(async move {
                    let base = state_base()?;
                    let recent = match &opened {
                        Some(root) => RecentProjects::remember(&base, root),
                        None => RecentProjects::load(&base),
                    };
                    let mut roots = recent
                        .inspect_err(|error| tracing::warn!(%error, "recent projects"))
                        .ok()?
                        .roots;
                    roots.retain(|root| root.is_dir());
                    Some(roots)
                })
                .await;
            let _ = this.update(cx, |this, _| {
                this.memory.recent_projects = roots.unwrap_or_default();
            });
        })
        .detach();
    }

    /// Puts the loaded state under what was recorded while it was loading (the files
    /// given on the command line open before the read finishes).
    fn merge_loaded_state(
        &mut self,
        loaded: ProjectState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let early = std::mem::replace(&mut self.state, loaded);
        for path in early.recent_files.iter().rev() {
            self.state.record_file(path);
        }
        for place in early.recent_locations.into_iter().rev() {
            self.state.record_location(place);
        }
        for bookmark in early.bookmarks {
            if self
                .state
                .bookmark_at(&bookmark.path, bookmark.line)
                .is_none()
            {
                self.state.bookmarks.push(bookmark);
            }
        }
        self.editing.set(self.state.editing);
        if self.tabs.is_empty() {
            self.restore_session(window, cx);
        } else {
            self.remember_session(cx);
        }
        self.refresh_bookmark_marks(cx);
        self.save_project_state(cx);
        self.smart_state_loaded(cx);
    }

    /// Writes the state in the background, one save at a time so that an older snapshot
    /// can never overwrite a newer one.
    pub(super) fn save_project_state(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.state_dir.clone() else {
            return;
        };
        if self.state_save != StateSave::Idle {
            self.state_save = StateSave::RunningStale;
            return;
        }
        self.state_save = StateSave::Running;
        let state = self.state.clone();
        cx.spawn(async move |this, cx| {
            cx.background_spawn(async move {
                if let Err(error) = state.save(&dir) {
                    tracing::warn!(%error, "cannot save the project state");
                }
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                let changed = this.state_save == StateSave::RunningStale;
                this.state_save = StateSave::Idle;
                if changed {
                    this.save_project_state(cx);
                }
            });
        })
        .detach();
    }

    /// Reopens the tabs of the last session. Opening them must not count as the user
    /// visiting the files, so the recent lists are put back afterwards.
    fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = self.state.open_tabs.clone();
        let active = self.state.active_tab;
        let recent_files = self.state.recent_files.clone();
        let recent_locations = self.state.recent_locations.clone();
        if self.state.left_hidden {
            self.project_window = ToolWindowState::Hidden;
        }
        self.memory.restoring = true;
        for tab in &tabs {
            self.open_file(tab.path.clone(), window, cx);
            if let Some(editor) = self.active_editor() {
                editor.update(cx, |editor, cx| {
                    editor.go_to_offset(ByteOffset(tab.offset), cx);
                });
            }
        }
        if let Some(active) = active.filter(|_| !tabs.is_empty()) {
            self.activate_tab(active, window, cx);
        }
        self.memory.restoring = false;
        self.state.recent_files = recent_files;
        self.state.recent_locations = recent_locations;
    }

    fn capture_session(&mut self, cx: &gpui::App) -> bool {
        if self.project.is_none() || self.memory.restoring {
            return false;
        }
        let mut tabs = Vec::new();
        let mut active = None;
        for (index, tab) in self.tabs.iter().enumerate() {
            if !tab.shows_working_file() || !is_project_file(&tab.path) {
                continue;
            }
            if self.active == Some(index) {
                active = Some(tabs.len());
            }
            tabs.push(OpenTab {
                path: tab.path.clone(),
                offset: tab.editor.read(cx).session_offset().get(),
            });
        }
        let active = active.or_else(|| tabs.len().checked_sub(1));
        let left_hidden = self.project_window == ToolWindowState::Hidden;
        self.state.set_session(tabs, active, left_hidden)
    }

    /// Notes the open tabs and carets in the project state when they changed.
    pub(super) fn remember_session(&mut self, cx: &mut Context<Self>) {
        if self.capture_session(cx) {
            self.save_project_state(cx);
        }
    }

    /// For quit and window close, when there is no later moment to finish a save.
    pub(super) fn save_session_blocking(&mut self, cx: &gpui::App) {
        self.capture_session(cx);
        if let Some(dir) = &self.state_dir
            && let Err(error) = self.state.save(dir)
        {
            tracing::warn!(%error, "cannot save the project state");
        }
    }

    pub(super) fn record_recent_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.project.is_none() || !is_project_file(path) {
            return;
        }
        self.state.record_file(path);
        self.save_project_state(cx);
    }

    pub(super) fn record_current_location(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else { return };
        if self.project.is_none() || !is_project_file(&tab.path) || self.in_revision() {
            return;
        }
        let editor = tab.editor.read(cx);
        let Some(text) = editor.caret_line_text() else {
            return;
        };
        let (line, column) = editor.caret_line_column();
        let place = RecentLocation {
            path: tab.path.clone(),
            line,
            column,
            offset: editor.caret_offset().get(),
            text,
        };
        self.state.record_location(place);
        self.save_project_state(cx);
    }
}
