use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dumbj_index::Index;
use dumbj_index::{LibraryFunction, LibraryTarget};
use dumbj_jars::{
    ClassSource, JarIndex, TopLevel, default_roots, discover, discover_jdk, locate, named_by_build,
    read_virtual,
};
use dumbj_syntax::{Language, Symbol};
use gpui::{AppContext, Context, Window};

use super::Workspace;
use super::navigation::{Chooser, ChooserItem, Location};

struct Found {
    source: ClassSource,
    location: Location,
    /// The signature, for overloads of a top-level function.
    label: Option<String>,
}

/// The declarations from the one jar version the build files name, if they name one.
fn pinned(declared: Vec<TopLevel>, build: &str) -> Vec<TopLevel> {
    let jars: std::collections::HashSet<&Path> = declared
        .iter()
        .map(|top| &top.source.jar)
        .filter(|jar| named_by_build(jar, build))
        .map(|jar| jar.path.as_path())
        .collect();
    let mut jars = jars.into_iter();
    let (Some(only), None) = (jars.next().map(Path::to_path_buf), jars.next()) else {
        return declared;
    };
    declared
        .into_iter()
        .filter(|top| top.source.jar.path == only)
        .collect()
}

fn signature(symbol: &Symbol) -> String {
    let parameters = symbol.parameters.as_deref().map(|parameters| {
        parameters
            .iter()
            .map(|parameter| match &parameter.type_name {
                Some(type_name) => format!("{}: {type_name}", parameter.name),
                None => parameter.name.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    });
    match parameters {
        Some(parameters) => format!("{}({parameters})", symbol.name),
        None => symbol.name.clone(),
    }
}

fn open_in_library(source: &ClassSource, target: &LibraryTarget) -> Option<Found> {
    let path = source.virtual_path();
    let language = Language::from_path(&path)?;
    let text = read_virtual(&path).ok()?;
    let class = target.class.rsplit('.').next().unwrap_or(&target.class);
    let offset = locate(&text, language, class, target.member.as_deref());
    Some(Found {
        source: source.clone(),
        location: Location { path, offset },
        label: None,
    })
}

const BUILD_FILES: &[&str] = &[
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "libs.versions.toml",
    "gradle.properties",
    "pom.xml",
];

fn build_text(index: &Index) -> String {
    index
        .files()
        .filter(|(_, file)| {
            file.path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| BUILD_FILES.contains(&name))
        })
        .filter_map(|(_, file)| index.read(&file.path))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Workspace {
    pub(super) fn start_jar_indexing(&mut self, cx: &mut Context<Self>) {
        if self.jars.is_some() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let started = std::time::Instant::now();
            let jars = cx
                .background_spawn(async move {
                    let cancelled = AtomicBool::new(false);
                    let mut jars = discover(&default_roots(), &cancelled)?;
                    jars.extend(discover_jdk());
                    JarIndex::build(jars, &cancelled)
                })
                .await;
            let _ = this.update(cx, |this, _| {
                if let Some(jars) = jars {
                    tracing::info!(
                        jars = jars.jar_count(),
                        elapsed = ?started.elapsed(),
                        "library sources indexed"
                    );
                    this.jars = Some(Arc::new(jars));
                }
            });
        })
        .detach();
    }

    pub(super) fn goto_library(
        &mut self,
        name: String,
        targets: Vec<LibraryTarget>,
        function: Option<LibraryFunction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(jars) = self.jars.clone() else {
            self.status_message = Some(format!(
                "Cannot find declaration of {name}; library sources are still being indexed"
            ));
            cx.notify();
            return;
        };
        let targets_named_a_class = !targets.is_empty();
        let Some((target, sources)) = targets.into_iter().find_map(|target| {
            let sources = jars.find(&target.class);
            (!sources.is_empty()).then_some((target, sources))
        }) else {
            if let Some(function) = function {
                self.goto_library_function(name, function, jars, window, cx);
                return;
            }
            self.status_message = Some(if targets_named_a_class {
                format!("No sources available for {name}")
            } else {
                format!("Cannot find declaration of {name}")
            });
            cx.notify();
            return;
        };
        let handle = window.window_handle();
        let index = self.active_index(cx);
        cx.spawn(async move |this, cx| {
            let found: Vec<Found> = cx
                .background_spawn(async move {
                    let build = index.as_deref().map_or_else(String::new, build_text);
                    let pinned: Vec<&ClassSource> = sources
                        .iter()
                        .filter(|source| named_by_build(&source.jar, &build))
                        .collect();
                    let chosen: Vec<&ClassSource> = if pinned.len() == 1 {
                        pinned
                    } else {
                        sources.iter().collect()
                    };
                    chosen
                        .into_iter()
                        .filter_map(|source| open_in_library(source, &target))
                        .collect()
                })
                .await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.show_library(&name, found, window, cx));
            });
        })
        .detach();
    }

    fn goto_library_function(
        &mut self,
        name: String,
        function: LibraryFunction,
        jars: Arc<JarIndex>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = window.window_handle();
        let index = self.active_index(cx);
        cx.spawn(async move |this, cx| {
            let found: Vec<Found> = cx
                .background_spawn(async move {
                    let build = index.as_deref().map_or_else(String::new, build_text);
                    function
                        .scopes
                        .iter()
                        .map(|packages| {
                            let declared = packages
                                .iter()
                                .flat_map(|package| jars.top_level(package, &function.name))
                                .collect();
                            function.select(pinned(declared, &build), |top| &top.symbol)
                        })
                        .find(|chosen| !chosen.is_empty())
                        .unwrap_or_default()
                        .into_iter()
                        .map(|top| Found {
                            location: Location {
                                path: top.source.virtual_path(),
                                offset: top.symbol.name_range.start,
                            },
                            label: Some(signature(&top.symbol)),
                            source: top.source,
                        })
                        .collect()
                })
                .await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if found.is_empty() {
                        this.status_message = Some(format!("Cannot find declaration of {name}"));
                        cx.notify();
                    } else {
                        this.show_library(&name, found, window, cx);
                    }
                });
            });
        })
        .detach();
    }

    fn show_library(
        &mut self,
        name: &str,
        found: Vec<Found>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match found.as_slice() {
            [] => self.status_message = Some(format!("Cannot read the sources of {name}")),
            [only] => self.navigate_to(only.location.clone(), window, cx),
            _ => {
                let items = found
                    .into_iter()
                    .map(|found| {
                        let jar = &found.source.jar;
                        let version = format!("{} {}", jar.artifact, jar.version);
                        match found.label {
                            Some(label) => ChooserItem::new(
                                label,
                                format!("{version} · {}", found.source.entry),
                                found.location,
                            ),
                            None => ChooserItem::new(
                                version,
                                found.source.entry.clone(),
                                found.location,
                            ),
                        }
                    })
                    .collect();
                self.chooser = Some(Chooser::new(format!("Sources of {name}"), items));
                let focus = self.focus.clone();
                window.focus(&focus, cx);
            }
        }
        cx.notify();
    }
}
