use thiserror::Error;

use crate::bindings::{ActionIdMap, ActionMapError, Bindings};
use crate::keymap::{KeymapError, KeymapFile, KeymapLibrary};
use crate::keystroke::ShortcutStyle;

const IDEA_DEFAULT_XML: &str = include_str!("../../../keymaps/idea-default.xml");
const IDEA_MACOS_XML: &str = include_str!("../../../keymaps/idea-macos.xml");
const IDEA_XWIN_XML: &str = include_str!("../../../keymaps/idea-xwin.xml");
const IDEA_GNOME_XML: &str = include_str!("../../../keymaps/idea-gnome.xml");
const MACOS_FOR_ALL_XML: &str = include_str!("../../../keymaps/macos-for-all.xml");
const DUMBJ_LINUX_XML: &str = include_str!("../../../keymaps/dumbj-linux.xml");
const DUMBJ_DEFAULT_XML: &str = include_str!("../../../keymaps/dumbj-default.xml");
const DUMBJ_MACOS_XML: &str = include_str!("../../../keymaps/dumbj-macos.xml");
const ACTION_ID_MAP_TOML: &str = include_str!("../../../keymaps/action-id-map.toml");

pub const DUMBJ_LINUX: &str = "DumbJ";
pub const DUMBJ_MACOS: &str = "DumbJ macOS";
pub const DUMBJ_DEFAULT: &str = "DumbJ Default";

/// The IntelliJ keymaps a user can choose or build on, each with the DumbJ keymap that
/// adds DumbJ's own actions to it.
pub const BASE_KEYMAPS: [(&str, &str); 5] = [
    ("macOS For All", DUMBJ_LINUX),
    ("Mac OS X 10.5+", DUMBJ_MACOS),
    ("Default for XWin", DUMBJ_DEFAULT),
    ("Default for GNOME", DUMBJ_DEFAULT),
    ("$default", DUMBJ_DEFAULT),
];

#[derive(Debug, Error)]
pub enum BuiltinError {
    #[error(transparent)]
    Keymap(#[from] KeymapError),
    #[error(transparent)]
    ActionMap(#[from] ActionMapError),
    #[error("keymap \"{name}\" is not one of {known}")]
    UnknownChoice { name: String, known: String },
    #[error("a keymap file cannot take the built-in name \"{0}\"")]
    NameTaken(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    MacOs,
}

impl Platform {
    /// Anything that is not macOS counts as Linux.
    #[must_use]
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    #[must_use]
    pub fn default_keymap(self) -> &'static str {
        match self {
            Self::Linux => DUMBJ_LINUX,
            Self::MacOs => DUMBJ_MACOS,
        }
    }

    #[must_use]
    pub fn shortcut_style(self) -> ShortcutStyle {
        match self {
            Self::Linux => ShortcutStyle::Linux,
            Self::MacOs => ShortcutStyle::MacOs,
        }
    }
}

pub fn library() -> Result<KeymapLibrary, KeymapError> {
    let mut library = KeymapLibrary::new();
    for xml in [
        IDEA_DEFAULT_XML,
        IDEA_MACOS_XML,
        IDEA_XWIN_XML,
        IDEA_GNOME_XML,
        MACOS_FOR_ALL_XML,
        DUMBJ_LINUX_XML,
        DUMBJ_DEFAULT_XML,
        DUMBJ_MACOS_XML,
    ] {
        library.add_xml(xml)?;
    }
    Ok(library)
}

pub fn action_id_map() -> Result<ActionIdMap, ActionMapError> {
    ActionIdMap::parse(ACTION_ID_MAP_TOML)
}

pub fn default_bindings(platform: Platform) -> Result<Bindings, BuiltinError> {
    let keymap = library()?.resolve(platform.default_keymap())?;
    Ok(Bindings::new(&keymap, &action_id_map()?))
}

/// Puts DumbJ's keymap for `base` into `library`, on top of `base`, and returns its name.
fn add_layer(library: &mut KeymapLibrary, base: &str) -> Option<String> {
    let (_, layer) = BASE_KEYMAPS.iter().find(|(known, _)| *known == base)?;
    let file = library.get(layer)?;
    if file.parent() == Some(base) {
        return Some((*layer).to_owned());
    }
    let name = format!("{layer} ({base})");
    let rebased = file.rebased(&name, base);
    library.add(rebased);
    Some(name)
}

/// The bindings of `choice`: a base keymap, one of DumbJ's own, or one of `user` by its
/// name; `None` is the platform's default. A user keymap that inherits from a base keymap,
/// as one exported from IDEA does, inherits DumbJ's actions for that base too.
pub fn bindings_for(
    platform: Platform,
    choice: Option<&str>,
    user: &[KeymapFile],
) -> Result<Bindings, BuiltinError> {
    let mut library = library()?;
    for file in user {
        if library.get(file.name()).is_some() {
            return Err(BuiltinError::NameTaken(file.name().to_owned()));
        }
        library.add(file.clone());
    }
    let choice = choice.unwrap_or_else(|| platform.default_keymap());
    let Some(file) = library.get(choice) else {
        let known = BASE_KEYMAPS
            .iter()
            .map(|(base, _)| *base)
            .chain(user.iter().map(KeymapFile::name))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(BuiltinError::UnknownChoice {
            name: choice.to_owned(),
            known,
        });
    };
    let parent = file.parent().map(str::to_owned);
    let name = if let Some(layer) = add_layer(&mut library, choice) {
        layer
    } else {
        let layer = parent.and_then(|parent| add_layer(&mut library, &parent));
        if let (Some(layer), Some(file)) = (layer, library.get(choice)) {
            let rebased = file.rebased(choice, &layer);
            library.add(rebased);
        }
        choice.to_owned()
    };
    let keymap = library.resolve(&name)?;
    Ok(Bindings::new(&keymap, &action_id_map()?))
}
