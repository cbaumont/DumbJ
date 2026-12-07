use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use dumbj_actions::builtin::{self, Platform};
use dumbj_actions::{Bindings, KeymapFile};
use dumbj_settings::{KEYMAPS_DIR, SETTINGS_FILE, Settings, Theme, ThemeChoice, ThemeError};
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
    bindings: Bindings,
    problems: Vec<String>,
    stamp: Stamp,
}

pub(crate) struct Config {
    themes: Themes,
    pub(crate) platform: Platform,
    settings: Settings,
    pub(crate) bindings: Bindings,
    /// What is wrong with the files, for the status bar.
    pub(crate) problems: Vec<String>,
    stamp: Stamp,
}

impl Global for Config {}

fn keymap_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(KEYMAPS_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "xml"))
        .collect();
    files.sort();
    files
}

fn stamp_of(dir: &Path) -> Stamp {
    std::iter::once(dir.join(SETTINGS_FILE))
        .chain(keymap_files(dir))
        .map(|path| {
            let stamp = std::fs::metadata(&path)
                .ok()
                .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
            (path, stamp)
        })
        .collect()
}

fn read_keymaps(dir: &Path, problems: &mut Vec<String>) -> Vec<KeymapFile> {
    let mut keymaps = Vec::new();
    for path in keymap_files(dir) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let parsed = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|xml| KeymapFile::parse(&xml).map_err(|error| error.to_string()));
        match parsed {
            Ok(keymap) => {
                problems.extend(
                    keymap
                        .warnings()
                        .iter()
                        .map(|warning| format!("{KEYMAPS_DIR}/{name}: {warning}")),
                );
                keymaps.push(keymap);
            }
            Err(error) => problems.push(format!("{KEYMAPS_DIR}/{name}: {error}")),
        }
    }
    keymaps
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

/// Reads files, so call it off the UI thread once a window is open. A keymap that cannot
/// be used keeps `previous`'s bindings.
pub(crate) fn load(dir: Option<&Path>, platform: Platform, previous: Previous) -> Loaded {
    let Some(dir) = dir else {
        return Loaded {
            settings: previous.settings,
            bindings: previous.bindings,
            problems: Vec::new(),
            stamp: Vec::new(),
        };
    };
    let stamp = stamp_of(dir);
    let (settings, mut problems) = read_settings(&dir.join(SETTINGS_FILE), previous.settings);
    let keymaps = read_keymaps(dir, &mut problems);
    let bindings = builtin::bindings_for(platform, settings.keymap.as_deref(), &keymaps)
        .unwrap_or_else(|error| {
            problems.push(error.to_string());
            previous.bindings
        });
    Loaded {
        settings,
        bindings,
        problems,
        stamp,
    }
}

pub(crate) struct Previous {
    pub(crate) settings: Settings,
    pub(crate) bindings: Bindings,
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
        config.bindings = loaded.bindings;
        config.problems = loaded.problems;
        config.stamp = loaded.stamp;
    });
    apply_theme(cx);
}

pub(crate) fn install(themes: Themes, platform: Platform, loaded: Loaded, cx: &mut App) {
    let theme = themes
        .pick(loaded.settings.theme, cx.window_appearance())
        .clone();
    cx.set_global(ActiveTheme(theme));
    cx.set_global(Config {
        themes,
        platform,
        settings: loaded.settings,
        bindings: loaded.bindings,
        problems: loaded.problems,
        stamp: loaded.stamp,
    });
}

/// Polls the files' stamps: two `stat` calls a second cost less than a watcher dependency.
pub(crate) fn watch(dir: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            let (known, platform, previous) = cx.update(|cx| {
                let config = cx.global::<Config>();
                let previous = Previous {
                    settings: config.settings.clone(),
                    bindings: config.bindings.clone(),
                };
                (config.stamp.clone(), config.platform, previous)
            });
            let dir = dir.clone();
            let loaded = cx
                .background_spawn(async move {
                    (stamp_of(&dir) != known).then(|| load(Some(&dir), platform, previous))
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
            keymap: None,
        };
        assert_eq!(
            read_settings(&path, latte.clone()),
            (Settings::default(), Vec::new())
        );
        std::fs::write(&path, "theme = ").unwrap();
        let (settings, problems) = read_settings(&path, latte.clone());
        assert_eq!(settings, latte);
        assert_eq!(problems.len(), 1);
        let before = stamp_of(&dir);
        std::fs::write(&path, "theme = \"catppuccin-mocha\"").unwrap();
        assert_ne!(stamp_of(&dir), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn shortcut(bindings: &Bindings, action: dumbj_actions::Action) -> Vec<String> {
        bindings
            .shortcuts(action)
            .iter()
            .filter_map(|shortcut| shortcut.display(dumbj_actions::ShortcutStyle::Linux))
            .collect()
    }

    #[test]
    fn a_keymap_file_is_chosen_by_name_and_a_bad_choice_keeps_the_bindings() {
        use dumbj_actions::Action;
        let dir = std::env::temp_dir().join(format!("dumbj-keymaps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(KEYMAPS_DIR)).unwrap();
        let previous = || Previous {
            settings: Settings::default(),
            bindings: builtin::default_bindings(Platform::Linux).unwrap(),
        };
        std::fs::write(
            dir.join(KEYMAPS_DIR).join("mine.xml"),
            r#"<keymap version="1" name="Mine" parent="macOS For All">
                 <action id="GotoFile"><keyboard-shortcut first-keystroke="control P"/></action>
               </keymap>"#,
        )
        .unwrap();
        std::fs::write(dir.join(KEYMAPS_DIR).join("broken.xml"), "<keymap").unwrap();
        std::fs::write(dir.join(SETTINGS_FILE), "keymap = \"Mine\"").unwrap();
        let loaded = load(Some(&dir), Platform::Linux, previous());
        assert_eq!(shortcut(&loaded.bindings, Action::GotoFile), ["Ctrl+P"]);
        assert_eq!(loaded.problems.len(), 1, "{:?}", loaded.problems);
        assert!(loaded.problems[0].starts_with("keymaps/broken.xml: "));
        assert_eq!(loaded.stamp.len(), 3);

        std::fs::write(dir.join(SETTINGS_FILE), "keymap = \"Nope\"").unwrap();
        let loaded = load(Some(&dir), Platform::Linux, previous());
        assert_eq!(
            shortcut(&loaded.bindings, Action::GotoFile),
            ["Ctrl+Shift+O"]
        );
        assert_eq!(loaded.problems.len(), 2, "{:?}", loaded.problems);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
