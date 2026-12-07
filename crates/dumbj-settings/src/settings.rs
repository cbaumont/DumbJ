use std::path::PathBuf;

use thiserror::Error;

pub const SETTINGS_FILE: &str = "settings.toml";
pub const KEYMAPS_DIR: &str = "keymaps";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("{0}")]
    Syntax(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    /// Dark or light with the desktop.
    #[default]
    System,
    Mocha,
    Latte,
}

impl ThemeChoice {
    const NAMES: [(&'static str, Self); 3] = [
        ("system", Self::System),
        ("catppuccin-mocha", Self::Mocha),
        ("catppuccin-latte", Self::Latte),
    ];

    fn parse(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, choice)| *choice)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// An IntelliJ keymap DumbJ ships or a file in the `keymaps` folder, by its `name`
    /// attribute. `None` is the platform's default.
    pub keymap: Option<String>,
}

impl Settings {
    /// A setting that is unknown or has a bad value keeps its default and is reported in
    /// the second field, so one typo does not undo the rest of the file.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), SettingsError> {
        let table: toml::Table = text
            .parse()
            .map_err(|error: toml::de::Error| SettingsError::Syntax(error.message().to_owned()))?;
        let mut settings = Self::default();
        let mut problems = Vec::new();
        for (key, value) in &table {
            match (key.as_str(), value.as_str()) {
                ("theme", Some(name)) => {
                    if let Some(choice) = ThemeChoice::parse(name) {
                        settings.theme = choice;
                    } else {
                        let known: Vec<&str> =
                            ThemeChoice::NAMES.iter().map(|(name, _)| *name).collect();
                        problems.push(format!(
                            "theme \"{name}\" is not one of {}",
                            known.join(", ")
                        ));
                    }
                }
                ("keymap", Some(name)) => settings.keymap = Some(name.to_owned()),
                ("theme" | "keymap", None) => problems.push(format!("{key} must be a string")),
                _ => problems.push(format!("unknown setting {key}")),
            }
        }
        Ok((settings, problems))
    }
}

/// `$XDG_CONFIG_HOME/dumbj`, or `~/Library/Application Support/dumbj` on macOS. `None`
/// when the environment names no home.
#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home()?.join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| home().map(|home| home.join(".config")))?
    };
    Some(base.join("dumbj"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_is_the_defaults() {
        assert_eq!(Settings::parse(""), Ok((Settings::default(), Vec::new())));
        assert_eq!(Settings::default().theme, ThemeChoice::System);
    }

    #[test]
    fn theme_and_keymap_are_read() {
        let (settings, problems) =
            Settings::parse("theme = \"catppuccin-latte\"\nkeymap = \"Default for GNOME\"\n")
                .unwrap_or_default();
        assert_eq!(settings.theme, ThemeChoice::Latte);
        assert_eq!(settings.keymap.as_deref(), Some("Default for GNOME"));
        assert_eq!(problems, [] as [String; 0]);
    }

    #[test]
    fn a_bad_setting_is_reported_and_the_rest_still_applies() {
        let (settings, problems) =
            Settings::parse("theme = \"solarized\"\nfont = 3\ntheme2 = 1\n").unwrap_or_default();
        assert_eq!(settings.theme, ThemeChoice::System);
        assert_eq!(
            problems,
            [
                "unknown setting font",
                "theme \"solarized\" is not one of system, catppuccin-mocha, catppuccin-latte",
                "unknown setting theme2",
            ]
        );
    }

    #[test]
    fn a_wrong_type_is_reported() {
        let (_, problems) = Settings::parse("theme = 4").unwrap_or_default();
        assert_eq!(problems, ["theme must be a string"]);
    }

    #[test]
    fn broken_toml_is_an_error() {
        assert!(matches!(
            Settings::parse("theme = "),
            Err(SettingsError::Syntax(_))
        ));
    }
}
