use std::path::{Path, PathBuf};

use dumbj_text::disk::LineEnding;
use globset::GlobBuilder;

const FILE_NAME: &str = ".editorconfig";
const MAX_RANGE: i64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndentStyle {
    Space,
    Tab,
}

/// The `.editorconfig` properties DumbJ applies to one file. `None` means unset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorConfig {
    pub indent_style: Option<IndentStyle>,
    pub indent_size: Option<usize>,
    pub tab_width: Option<usize>,
    pub end_of_line: Option<LineEnding>,
    pub charset: Option<String>,
    pub trim_trailing_whitespace: Option<bool>,
    pub insert_final_newline: Option<bool>,
}

#[derive(Debug, Default)]
struct Properties {
    values: Vec<(String, String)>,
}

impl Properties {
    fn set(&mut self, key: String, value: String) {
        self.values.retain(|(existing, _)| *existing != key);
        self.values.push((key, value));
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, value)| value.as_str())
            .filter(|value| *value != "unset")
    }
}

struct Section {
    pattern: String,
    properties: Vec<(String, String)>,
}

struct ConfigFile {
    root: bool,
    sections: Vec<Section>,
}

fn parse(text: &str) -> ConfigFile {
    let mut file = ConfigFile {
        root: false,
        sections: Vec::new(),
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(pattern) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            file.sections.push(Section {
                pattern: pattern.to_owned(),
                properties: Vec::new(),
            });
            continue;
        }
        let Some((key, value)) = line.split_once(['=', ':']) else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_owned();
        match file.sections.last_mut() {
            Some(section) => section.properties.push((key, value)),
            None if key == "root" => file.root = value.eq_ignore_ascii_case("true"),
            None => {}
        }
    }
    file
}

/// Expands `{n..m}` into the list of numbers it stands for, which globset cannot read.
fn expand_ranges(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let range = after.find('}').and_then(|close| {
            let (low, high) = after[..close].split_once("..")?;
            let (low, high): (i64, i64) = (low.parse().ok()?, high.parse().ok()?);
            let (low, high) = (low.min(high), low.max(high));
            (high - low <= MAX_RANGE).then(|| {
                let numbers: Vec<String> = (low..=high).map(|n| n.to_string()).collect();
                (format!("{{{}}}", numbers.join(",")), close)
            })
        });
        if let Some((expanded, close)) = range {
            out.push_str(&expanded);
            rest = &after[close + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// `.editorconfig`'s `**` matches across directories anywhere in a pattern, while globset
/// reads it so only as a whole path component.
fn whole_components(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 4);
    let mut parts = pattern.split("**").peekable();
    while let Some(part) = parts.next() {
        out.push_str(part);
        if parts.peek().is_none() {
            break;
        }
        if !(out.is_empty() || out.ends_with('/')) {
            out.push_str("*/");
        }
        out.push_str("**");
        if parts
            .peek()
            .is_some_and(|next| !next.is_empty() && !next.starts_with('/'))
        {
            out.push_str("/*");
        }
    }
    out
}

fn section_matches(pattern: &str, relative: &str) -> bool {
    let pattern = whole_components(&expand_ranges(pattern));
    let anchored = if let Some(stripped) = pattern.strip_prefix('/') {
        stripped.to_owned()
    } else if pattern.contains('/') {
        pattern
    } else {
        format!("**/{pattern}")
    };
    GlobBuilder::new(&anchored)
        .literal_separator(true)
        .backslash_escape(true)
        .build()
        .is_ok_and(|glob| glob.compile_matcher().is_match(relative))
}

fn config_files(path: &Path) -> Vec<(PathBuf, ConfigFile)> {
    let mut found = Vec::new();
    let mut dir = path.parent();
    while let Some(current) = dir {
        if let Ok(text) = std::fs::read_to_string(current.join(FILE_NAME)) {
            let file = parse(&text);
            let root = file.root;
            found.push((current.to_path_buf(), file));
            if root {
                break;
            }
        }
        dir = current.parent();
    }
    found.reverse();
    found
}

fn relative_path(path: &Path, dir: &Path) -> Option<String> {
    let relative = path.strip_prefix(dir).ok()?;
    let parts: Vec<_> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

/// The properties for `path` from the `.editorconfig` files in its directory and above,
/// up to the one marked `root = true`. Unreadable files count as absent.
#[must_use]
pub fn for_file(path: &Path) -> EditorConfig {
    let mut properties = Properties::default();
    for (dir, file) in config_files(path) {
        let Some(relative) = relative_path(path, &dir) else {
            continue;
        };
        for section in &file.sections {
            if section_matches(&section.pattern, &relative) {
                for (key, value) in &section.properties {
                    properties.set(key.clone(), value.clone());
                }
            }
        }
    }
    resolve(&properties)
}

fn resolve(properties: &Properties) -> EditorConfig {
    let lower = |key: &str| properties.get(key).map(str::to_ascii_lowercase);
    let number = |key: &str| {
        properties
            .get(key)
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|n| (1..=32).contains(n))
    };
    let boolean = |key: &str| match lower(key).as_deref() {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    };
    let indent_style = match lower("indent_style").as_deref() {
        Some("tab") => Some(IndentStyle::Tab),
        Some("space") => Some(IndentStyle::Space),
        _ => None,
    };
    let tab_width = number("tab_width");
    let indent_is_tab = lower("indent_size").as_deref() == Some("tab")
        || (indent_style == Some(IndentStyle::Tab) && properties.get("indent_size").is_none());
    let indent_size = if indent_is_tab {
        tab_width
    } else {
        number("indent_size")
    };
    EditorConfig {
        indent_style,
        indent_size,
        tab_width: tab_width.or(indent_size),
        end_of_line: match lower("end_of_line").as_deref() {
            Some("lf") => Some(LineEnding::Lf),
            Some("crlf") => Some(LineEnding::CrLf),
            _ => None,
        },
        charset: lower("charset"),
        trim_trailing_whitespace: boolean("trim_trailing_whitespace"),
        insert_final_newline: boolean("insert_final_newline"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("dumbj-editorconfig-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, relative: &str, text: &str) -> PathBuf {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn globs_follow_the_editorconfig_rules() {
        let cases = [
            ("*", "a.java", true),
            ("*", "src/a.java", true),
            ("*.java", "src/main/A.java", true),
            ("*.java", "A.kt", false),
            ("*.{kt,kts}", "build.gradle.kts", true),
            ("src/*.java", "src/A.java", true),
            ("src/*.java", "src/x/A.java", false),
            ("/src/*.java", "src/A.java", true),
            ("src/**.java", "src/x/A.java", true),
            ("src/**.java", "src/A.java", true),
            ("a**/b", "ax/y/b", true),
            ("src/**/*.java", "src/x/y/A.java", true),
            ("Makefile", "sub/Makefile", true),
            ("file{1..3}.txt", "file2.txt", true),
            ("file{1..3}.txt", "file4.txt", false),
            ("[!a]*.md", "b.md", true),
            ("[!a]*.md", "a.md", false),
        ];
        for (pattern, path, expected) in cases {
            assert_eq!(
                section_matches(pattern, path),
                expected,
                "{pattern} on {path}"
            );
        }
    }

    #[test]
    fn nearer_files_and_later_sections_win_up_to_the_root() {
        let dir = TempDir::new("layers");
        dir.write(".editorconfig", "[*]\nindent_style = tab\n");
        dir.write(
            "project/.editorconfig",
            "root = true\n\n[*]\nindent_style = space\nindent_size = 4\nend_of_line = lf\n\
             insert_final_newline = true\n\n[*.kt]\nindent_size = 2\n",
        );
        let file = dir.write(
            "project/src/.editorconfig",
            "# comment\n[*.kt]\nend_of_line = CRLF\ntrim_trailing_whitespace = true\ncharset = latin1\n",
        );
        let kotlin = for_file(&file.with_file_name("A.kt"));
        assert_eq!(
            kotlin,
            EditorConfig {
                indent_style: Some(IndentStyle::Space),
                indent_size: Some(2),
                tab_width: Some(2),
                end_of_line: Some(LineEnding::CrLf),
                charset: Some("latin1".to_owned()),
                trim_trailing_whitespace: Some(true),
                insert_final_newline: Some(true),
            }
        );
        let java = for_file(&file.with_file_name("A.java"));
        assert_eq!(java.indent_size, Some(4));
        assert_eq!(java.end_of_line, Some(LineEnding::Lf));
        assert_eq!(java.trim_trailing_whitespace, None);
    }

    #[test]
    fn tabs_and_unset() {
        let dir = TempDir::new("tabs");
        let file = dir.write(
            ".editorconfig",
            "root = true\n[*]\nindent_style = tab\ntab_width = 8\ninsert_final_newline = true\n\
             [*.go]\ninsert_final_newline = unset\n",
        );
        let text = for_file(&file.with_file_name("a.txt"));
        assert_eq!(text.indent_style, Some(IndentStyle::Tab));
        assert_eq!(
            text.indent_size,
            Some(8),
            "indent_size defaults to tab_width"
        );
        assert_eq!(
            for_file(&file.with_file_name("a.go")).insert_final_newline,
            None
        );
        assert_eq!(for_file(Path::new("/")), EditorConfig::default());
    }
}
