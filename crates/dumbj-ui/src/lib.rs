mod assets;
mod cancel;
mod config;
mod editor;
mod editor_model;
mod file_tree;
mod keys;
mod line_edit;
mod text_input;
mod theme;
mod tooltip;
mod tree_model;
mod workspace;

use std::path::PathBuf;

use dumbj_actions::builtin::{self, BuiltinError, Platform};
use dumbj_settings::{Settings, ThemeError, config_dir};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UiError {
    #[error("the built-in theme is invalid: {0}")]
    Theme(#[from] ThemeError),
    #[error("the built-in keymap is invalid: {0}")]
    Keymap(#[from] BuiltinError),
}

#[derive(Debug, Default)]
pub struct RunOptions {
    pub paths: Vec<PathBuf>,
    pub scroll_benchmark: bool,
}

pub fn run(options: RunOptions) -> Result<(), UiError> {
    let themes = config::Themes::load()?;
    let platform = Platform::current();
    let config_dir = config_dir();
    let defaults = config::Previous {
        settings: Settings::default(),
        bindings: builtin::default_bindings(platform)?,
    };
    let loaded = config::load(config_dir.as_deref(), platform, defaults);
    let RunOptions {
        paths,
        scroll_benchmark,
    } = options;
    let (folder, files) = workspace::resolve_cli_paths(&paths);

    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx| {
            if let Err(error) = cx.text_system().add_fonts(assets::fonts()) {
                tracing::error!(%error, "cannot load the bundled fonts");
            }
            config::install(themes, platform, loaded, cx);
            if let Some(dir) = config_dir {
                config::watch(dir, cx);
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let open = workspace::OpenOptions {
                folder,
                files,
                scroll_benchmark,
            };
            workspace::open_window(cx, open);
            cx.activate(true);
        });
    Ok(())
}
