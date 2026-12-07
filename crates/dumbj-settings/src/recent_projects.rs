//! The projects opened on this machine, most recent first, in
//! `$XDG_STATE_HOME/dumbj/recent-projects.toml`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project_state::StateError;

pub const MAX_RECENT_PROJECTS: usize = 30;

const FILE: &str = "recent-projects.toml";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProjects {
    #[serde(default)]
    pub roots: Vec<PathBuf>,
}

impl RecentProjects {
    /// Reads the list in `base`; a missing file is an empty list.
    pub fn load(base: &Path) -> Result<Self, StateError> {
        match std::fs::read_to_string(base.join(FILE)) {
            Ok(text) => Ok(toml::from_str(&text)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn save(&self, base: &Path) -> Result<(), StateError> {
        std::fs::create_dir_all(base)?;
        dumbj_text::disk::write_atomic(&base.join(FILE), toml::to_string(self)?.as_bytes())?;
        Ok(())
    }

    pub fn record(&mut self, root: &Path) {
        self.roots.retain(|recent| recent != root);
        self.roots.insert(0, root.to_path_buf());
        self.roots.truncate(MAX_RECENT_PROJECTS);
    }

    /// Puts `root` first in the list stored in `base` and returns the list. An unreadable
    /// list is started again.
    pub fn remember(base: &Path, root: &Path) -> Result<Self, StateError> {
        let mut recent = Self::load(base).unwrap_or_default();
        recent.record(root);
        recent.save(base)?;
        Ok(recent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_are_most_recent_first_without_duplicates() {
        let base = std::env::temp_dir().join(format!("dumbj-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(
            RecentProjects::load(&base).unwrap(),
            RecentProjects::default()
        );
        for root in ["/a", "/b", "/a"] {
            RecentProjects::remember(&base, Path::new(root)).unwrap();
        }
        let recent = RecentProjects::load(&base).unwrap();
        assert_eq!(recent.roots, [PathBuf::from("/a"), PathBuf::from("/b")]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_list_is_capped() {
        let mut recent = RecentProjects::default();
        for index in 0..MAX_RECENT_PROJECTS + 5 {
            recent.record(Path::new(&format!("/p{index}")));
        }
        assert_eq!(recent.roots.len(), MAX_RECENT_PROJECTS);
        assert_eq!(recent.roots[0], PathBuf::from("/p34"));
    }
}
