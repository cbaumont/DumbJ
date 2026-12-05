use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dumbj_vcs::{FileStatus, Repository};
use gpui::{AppContext, Context, Entity};

use super::state::is_project_file;
use super::{Head, Workspace};
use crate::editor::EditorView;

impl Workspace {
    pub(super) fn refresh_repository(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.project.as_ref().map(|project| project.root.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move {
                    let repository = Repository::discover(&root)
                        .inspect_err(|error| tracing::warn!(%error, "cannot open the repository"))
                        .ok()
                        .flatten()?;
                    let head = Head {
                        branch: repository.branch().ok().flatten(),
                        commit: repository.head_id().ok().flatten(),
                    };
                    let statuses: HashMap<PathBuf, FileStatus> = repository
                        .statuses(&AtomicBool::new(false))
                        .inspect_err(|error| tracing::warn!(%error, "cannot read the git status"))
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(path, status)| (repository.workdir().join(path), status))
                        .collect();
                    Some((repository, head, statuses))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let (repository, head, statuses) = match found {
                    Some((repository, head, statuses)) => (Some(repository), head, statuses),
                    None => (None, Head::default(), HashMap::new()),
                };
                let head_moved = this.head.commit != head.commit || this.repository.is_none();
                this.repository = repository;
                this.head = head;
                if let Some(project) = &this.project {
                    project.tree.update(cx, |tree, cx| {
                        tree.set_statuses(statuses, cx);
                        tree.reload(cx);
                    });
                }
                for (editor, path) in this.working_editors() {
                    if head_moved {
                        this.refresh_base_text(&editor, &path, cx);
                    }
                    if editor.read(cx).is_annotated() {
                        this.load_annotations(&editor, path, cx);
                    }
                }
                this.refresh_review(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn refresh_base_text(
        &self,
        editor: &Entity<EditorView>,
        path: &Path,
        cx: &mut Context<Self>,
    ) {
        let Some(repository) = self.repository.clone().filter(|_| is_project_file(path)) else {
            editor.update(cx, |editor, cx| editor.set_base_text(None, cx));
            return;
        };
        let (editor, path) = (editor.downgrade(), path.to_path_buf());
        cx.spawn(async move |_, cx| {
            let base = cx
                .background_spawn(async move {
                    repository
                        .head_text(&path)
                        .inspect_err(|error| tracing::warn!(%error, "cannot read the HEAD text"))
                        .ok()
                        .flatten()
                        .map(Arc::new)
                })
                .await;
            let _ = editor.update(cx, |editor, cx| editor.set_base_text(base, cx));
        })
        .detach();
    }
}
