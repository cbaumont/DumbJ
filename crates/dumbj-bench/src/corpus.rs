use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::BenchError;

const WORDS: [&str; 48] = [
    "Account",
    "Address",
    "Audit",
    "Batch",
    "Billing",
    "Cache",
    "Catalog",
    "Client",
    "Config",
    "Customer",
    "Delivery",
    "Document",
    "Event",
    "Export",
    "Feature",
    "Gateway",
    "Handler",
    "Http",
    "Import",
    "Invoice",
    "Job",
    "Ledger",
    "Mapper",
    "Message",
    "Metric",
    "Order",
    "Payment",
    "Policy",
    "Price",
    "Product",
    "Profile",
    "Queue",
    "Rate",
    "Report",
    "Request",
    "Response",
    "Route",
    "Schedule",
    "Session",
    "Shipment",
    "Stock",
    "Store",
    "Tax",
    "Tenant",
    "Token",
    "User",
    "Vendor",
    "Warehouse",
];

const ROLES: [&str; 8] = [
    "Service",
    "Repository",
    "Controller",
    "Factory",
    "Validator",
    "Builder",
    "Client",
    "Impl",
];

/// Deterministic names, so every run measures the same text.
#[derive(Debug, Clone)]
pub struct Names {
    state: u64,
}

impl Names {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
        }
    }

    fn next(&mut self) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        usize::try_from(self.state % 1_000_003).unwrap_or_default()
    }

    pub fn word(&mut self) -> &'static str {
        WORDS[self.next() % WORDS.len()]
    }

    pub fn type_name(&mut self) -> String {
        let role = ROLES[self.next() % ROLES.len()];
        format!("{}{}{role}", self.word(), self.word())
    }

    fn lower(&mut self) -> String {
        let word = self.word();
        let mut chars = word.chars();
        chars.next().map_or_else(String::new, |first| {
            first.to_lowercase().chain(chars).collect()
        })
    }
}

/// A Java class of about `12 * methods + 20` lines, in the style of ordinary service code.
pub fn java_class(package: &str, name: &str, methods: usize, names: &mut Names) -> String {
    let mut text = format!("package {package};\n\n");
    for _ in 0..6 {
        let _ = writeln!(text, "import {package}.{};", names.type_name());
    }
    let _ = writeln!(text, "import java.util.List;\nimport java.util.Map;\n");
    let _ = writeln!(text, "/**\n * Handles {} requests.\n */", names.lower());
    let _ = writeln!(text, "public class {name} extends Base{} {{", names.word());
    let fields: Vec<(String, String)> =
        (0..4).map(|_| (names.type_name(), names.lower())).collect();
    for (kind, field) in &fields {
        let _ = writeln!(text, "    private final {kind} {field};");
    }
    text.push('\n');
    for index in 0..methods {
        let kind = names.type_name();
        let parameter = names.lower();
        let (_, field) = &fields[index % fields.len()];
        let method = format!("{}{}{index}", names.lower(), names.word());
        let _ = write!(
            text,
            "    /** Returns the {parameter} for {method}. */
    public {kind} {method}({kind} {parameter}, int count) {{
        if (count <= 0) {{
            return null;
        }}
        {kind} result = this.{field}.find({parameter});
        for (int i = 0; i < count; i++) {{
            result = result.with(\"{}\" + i);
        }}
        log.debug(\"{method} {{}}\", result);
        return result;
    }}

",
            names.word()
        );
    }
    text.push_str("}\n");
    text
}

/// A class of `lines` lines or a little more.
pub fn java_file_of_lines(lines: usize, seed: u64) -> String {
    let mut names = Names::new(seed);
    let name = names.type_name();
    java_class(
        "com.example.app",
        &name,
        lines.saturating_sub(20) / 12 + 1,
        &mut names,
    )
}

#[derive(Debug)]
pub struct Project {
    pub dir: tempfile::TempDir,
    pub files: Vec<PathBuf>,
    pub lines: usize,
}

impl Project {
    pub fn root(&self) -> &Path {
        self.dir.path()
    }
}

/// Writes a multi-module Java project of `files` classes with about `lines_per_file` lines
/// each into a new temporary directory.
pub fn java_project(files: usize, lines_per_file: usize) -> Result<Project, BenchError> {
    let dir = tempfile::Builder::new().prefix("dumbj-bench-").tempdir()?;
    let (paths, lines) = write_java_project(dir.path(), files, lines_per_file)?;
    Ok(Project {
        dir,
        files: paths,
        lines,
    })
}

/// Writes the project of [`java_project`] under `root`, returning its files and lines.
pub fn write_java_project(
    root: &Path,
    files: usize,
    lines_per_file: usize,
) -> Result<(Vec<PathBuf>, usize), BenchError> {
    let mut names = Names::new(7);
    let mut paths = Vec::with_capacity(files);
    let mut lines = 0;
    for index in 0..files {
        let module = format!("module-{}", index % 12);
        let package = format!("com.example.{}.{}", names.lower(), names.lower());
        let dir = root
            .join(&module)
            .join("src/main/java")
            .join(package.replace('.', "/"));
        std::fs::create_dir_all(&dir)?;
        let name = format!("{}{index}", names.type_name());
        let text = java_class(
            &package,
            &name,
            lines_per_file.saturating_sub(20) / 12 + 1,
            &mut names,
        );
        lines += text.lines().count();
        let path = dir.join(format!("{name}.java"));
        std::fs::write(&path, text)?;
        paths.push(path);
    }
    Ok((paths, lines))
}
