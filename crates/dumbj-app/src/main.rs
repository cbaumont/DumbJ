//! Usage: `dumbj [PATH]...`. A folder is opened as the project and files are opened in
//! tabs; with only files, the first file's folder becomes the project; with no path, the
//! last project is reopened.
//! Set `DUMBJ_LOG` to a `tracing` filter (for example `debug` or `dumbj_ui=trace`) for
//! more log output on stderr. Benchmarks run on the first file opened, log their result
//! and exit: `DUMBJ_SCROLL_BENCHMARK=1` scrolls through it, `DUMBJ_STARTUP_BENCHMARK=1`
//! times the start until it is painted, and `DUMBJ_TYPING_BENCHMARK=1` types into it, so
//! use a copy (`scripts/benchmark-app.sh` does).

use std::path::PathBuf;

use anyhow::Context as _;
use tracing_subscriber::EnvFilter;

fn init_logging() {
    let filter = EnvFilter::try_from_env("DUMBJ_LOG")
        .unwrap_or_else(|_| EnvFilter::new("warn,dumbj_ui=info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
}

fn main() -> anyhow::Result<()> {
    let started = std::time::Instant::now();
    init_logging();
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    for path in &paths {
        anyhow::ensure!(path.exists(), "{} does not exist", path.display());
    }
    let wanted = |name: &str| std::env::var_os(name).is_some();
    let benchmark = if wanted("DUMBJ_SCROLL_BENCHMARK") {
        Some(dumbj_ui::Benchmark::Scroll)
    } else if wanted("DUMBJ_STARTUP_BENCHMARK") {
        Some(dumbj_ui::Benchmark::Startup { started })
    } else if wanted("DUMBJ_TYPING_BENCHMARK") {
        Some(dumbj_ui::Benchmark::Typing)
    } else {
        None
    };
    dumbj_ui::run(dumbj_ui::RunOptions { paths, benchmark }).context("DumbJ could not start")
}
