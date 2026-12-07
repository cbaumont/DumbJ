use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use dumbj_settings::{SETTINGS_FILE, Settings, Theme, ThemeChoice, ThemeError};
use gpui::{App, AppContext as _, BorrowAppContext as _, Global, WindowAppearance};

use crate::theme::ActiveTheme;

const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Modification time and size of each file the configuration is read from; `None` for a
/// missing one.
type Stamp = Vec<(PathBuf, Option<(SystemTime, u64)>)>;

pub(crate) struct Themes {
    mocha: Theme,
    latte: Theme,
}

impl Themes {
    pub(crate) fn load() -> Result<Self, ThemeError> {
        Ok(Self {
            mocha: Theme::catppuccin_mocha()?,
            latte: Theme::catppuccin_latte()?,
        })
    }

    fn pick(&self, choice: ThemeChoice, appearance: WindowAppearance) -> &Theme {
        let light = match choice {
            ThemeChoice::Mocha => false,
            ThemeChoice::Latte => true,
            ThemeChoice::System => matches!(
                appearance,
                WindowAppearance::Light | WindowAppearance::VibrantLight
            ),
        };
        if light { &self.latte } else { &self.mocha }
    }
}

pub(crate) struct Loaded {
    settings: Settings,
    problems: Vec<String>,
    stamp: Stamp,
}

pub(crate) struct Config {
    themes: Themes,
    settings: Settings,
    /// What is wrong with the files, for the status bar.
    pub(crate) problems: Vec<String>,
    stamp: Stamp,
}

impl Global for Config {}

fn stamp_of(dir: &Path) -> Stamp {
    let path = dir.join(SETTINGS_FILE);
    let stamp = std::fs::metadata(&path)
        .ok()
        .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
    vec![(path, stamp)]
}

/// A missing file is the defaults; a file that cannot be parsed keeps `previous`.
fn read_settings(path: &Path, previous: Settings) -> (Settings, Vec<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Settings::default(), Vec::new());
        }
        Err(error) => return (previous, vec![format!("{SETTINGS_FILE}: {error}")]),
    };
    match Settings::parse(&text) {
        Ok((settings, problems)) => (
            settings,
            problems
                .into_iter()
                .map(|problem| format!("{SETTINGS_FILE}: {problem}"))
                .collect(),
        ),
        Err(error) => (previous, vec![format!("{SETTINGS_FILE}: {error}")]),
    }
}

/// Reads files, so call it off the UI thread once a window is open.
pub(crate) fn load(dir: Option<&Path>, previous: Settings) -> Loaded {
    let Some(dir) = dir else {
        return Loaded {
            settings: Settings::default(),
            problems: Vec::new(),
            stamp: Vec::new(),
        };
    };
    let stamp = stamp_of(dir);
    let (settings, problems) = read_settings(&dir.join(SETTINGS_FILE), previous);
    Loaded {
        settings,
        problems,
        stamp,
    }
}

pub(crate) fn apply_theme(cx: &mut App) {
    let config = cx.global::<Config>();
    let theme = config
        .themes
        .pick(config.settings.theme, cx.window_appearance())
        .clone();
    cx.set_global(ActiveTheme(theme));
    cx.refresh_windows();
}

fn apply(loaded: Loaded, cx: &mut App) {
    for problem in &loaded.problems {
        tracing::warn!(%problem, "settings");
    }
    cx.update_global::<Config, _>(|config, _| {
        config.settings = loaded.settings;
        config.problems = loaded.problems;
        config.stamp = loaded.stamp;
    });
    apply_theme(cx);
}

pub(crate) fn install(themes: Themes, loaded: Loaded, cx: &mut App) {
    cx.set_global(Config {
        themes,
        settings: Settings::default(),
        problems: Vec::new(),
        stamp: Vec::new(),
    });
    apply(loaded, cx);
}

/// Polls the files' stamps: two `stat` calls a second cost less than a watcher dependency.
pub(crate) fn watch(dir: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            let (known, previous) = cx.update(|cx| {
                let config = cx.global::<Config>();
                (config.stamp.clone(), config.settings)
            });
            let dir = dir.clone();
            let loaded = cx
                .background_spawn(async move {
                    (stamp_of(&dir) != known).then(|| load(Some(&dir), previous))
                })
                .await;
            if let Some(loaded) = loaded {
                cx.update(|cx| apply(loaded, cx));
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_choice_follows_the_desktop() {
        let themes = Themes::load().unwrap();
        let name = |choice, appearance| themes.pick(choice, appearance).name().to_owned();
        let (dark, light) = (WindowAppearance::Dark, WindowAppearance::Light);
        assert_eq!(name(ThemeChoice::System, dark), themes.mocha.name());
        assert_eq!(name(ThemeChoice::System, light), themes.latte.name());
        assert_eq!(name(ThemeChoice::Latte, dark), themes.latte.name());
        assert_eq!(name(ThemeChoice::Mocha, light), themes.mocha.name());
    }

    #[test]
    fn a_broken_file_keeps_the_previous_settings_and_a_missing_one_resets_them() {
        let dir = std::env::temp_dir().join(format!("dumbj-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(SETTINGS_FILE);
        let latte = Settings {
            theme: ThemeChoice::Latte,
        };
        assert_eq!(
            read_settings(&path, latte),
            (Settings::default(), Vec::new())
        );
        std::fs::write(&path, "theme = ").unwrap();
        let (settings, problems) = read_settings(&path, latte);
        assert_eq!(settings, latte);
        assert_eq!(problems.len(), 1);
        let before = stamp_of(&dir);
        std::fs::write(&path, "theme = \"catppuccin-mocha\"").unwrap();
        assert_ne!(stamp_of(&dir), before);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
