use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use dumbj_bench::BenchError;
use dumbj_bench::corpus;
use dumbj_bench::scenarios::{self, Reindex, Typing};
use dumbj_index::ProjectIndexer;

/// About a million lines.
const PROJECT_FILES: usize = 5000;
const PROJECT_FILE_LINES: usize = 200;

const QUERIES: [&str; 8] = [
    "OrderService",
    "ordsvc",
    "PaymentGatewayClient",
    "pgc",
    "invoice",
    "CustomerAddressRepositoryImpl.java",
    "stock rep",
    "tok",
];

#[derive(Debug)]
struct Row {
    name: &'static str,
    statistic: &'static str,
    measured: Measured,
    budget: Option<Measured>,
    detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
enum Measured {
    Time(Duration),
    Megabytes(f64),
}

impl std::fmt::Display for Measured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Time(time) if *time >= Duration::from_secs(1) => {
                write!(f, "{:.2} s", time.as_secs_f64())
            }
            Self::Time(time) => write!(f, "{:.2} ms", time.as_secs_f64() * 1000.0),
            Self::Megabytes(size) => write!(f, "{size:.0} MB"),
        }
    }
}

impl Row {
    fn over_budget(&self) -> bool {
        self.budget.is_some_and(|budget| self.measured > budget)
    }
}

fn ms(millis: u64) -> Measured {
    Measured::Time(Duration::from_millis(millis))
}

fn timed<T>(work: impl FnOnce() -> T) -> (Duration, T) {
    let started = Instant::now();
    let value = work();
    (started.elapsed(), value)
}

fn sorted_samples(
    warmups: usize,
    samples: usize,
    mut work: impl FnMut() -> Result<(), BenchError>,
) -> Result<Vec<Duration>, BenchError> {
    for _ in 0..warmups {
        work()?;
    }
    let mut times = Vec::with_capacity(samples);
    for _ in 0..samples {
        let (time, result) = timed(&mut work);
        result?;
        times.push(time);
    }
    times.sort_unstable();
    Ok(times)
}

fn percentile(sorted: &[Duration], percent: usize) -> Measured {
    let at = (sorted.len() * percent / 100).min(sorted.len().saturating_sub(1));
    Measured::Time(sorted.get(at).copied().unwrap_or_default())
}

fn open_file() -> Result<Row, BenchError> {
    let text = corpus::java_file_of_lines(10_000, 1);
    let times = sorted_samples(3, 30, || {
        std::hint::black_box(scenarios::open(text.as_bytes())?);
        Ok(())
    })?;
    Ok(Row {
        name: "Open a 10k-line file",
        statistic: "median",
        measured: percentile(&times, 50),
        budget: Some(ms(50)),
        detail: format!(
            "{} lines; decode, parse, folds, first screen highlighted",
            text.lines().count()
        ),
    })
}

fn typing() -> Result<[Row; 2], BenchError> {
    let text = corpus::java_file_of_lines(10_000, 2);
    let mut typing = Typing::new(&text)?;
    let mut keystrokes = Vec::new();
    let mut reparses = Vec::new();
    for count in 0..1000 {
        let (time, spans) = timed(|| typing.keystroke());
        std::hint::black_box(spans?);
        keystrokes.push(time);
        if count % 20 == 19 {
            let (time, result) = timed(|| typing.reparse());
            result?;
            reparses.push(time);
        }
    }
    keystrokes.sort_unstable();
    reparses.sort_unstable();
    Ok([
        Row {
            name: "Keystroke in a 10k-line file",
            statistic: "p99",
            measured: percentile(&keystrokes, 99),
            budget: Some(ms(16)),
            detail:
                "UI-thread work: edit, shift the tree, highlight around the caret; not the frame"
                    .to_owned(),
        },
        Row {
            name: "Reparse after typing",
            statistic: "median",
            measured: percentile(&reparses, 50),
            budget: None,
            detail: "background; colours catch up after it".to_owned(),
        },
    ])
}

fn search_everywhere() -> Result<[Row; 2], BenchError> {
    let (built, index) = timed(|| scenarios::search_index(200_000));
    let index = index?;
    let mut times = Vec::new();
    for _ in 0..5 {
        for query in QUERIES {
            let (time, hits) = timed(|| scenarios::search(&index, query));
            std::hint::black_box(hits);
            times.push(time);
        }
    }
    times.sort_unstable();
    Ok([
        Row {
            name: "Search Everywhere, 200k files",
            statistic: "p95",
            measured: percentile(&times, 95),
            budget: Some(ms(100)),
            detail: format!(
                "{} files, {} symbols; {} queries, All tab",
                index.file_count(),
                index.symbol_count(),
                QUERIES.len()
            ),
        },
        Row {
            name: "Build the 200k-file index in memory",
            statistic: "once",
            measured: Measured::Time(built),
            budget: None,
            detail: "set-up for the search above, not a budget".to_owned(),
        },
    ])
}

fn reindex(project: corpus::Project) -> Result<[Row; 2], BenchError> {
    let files = project.files.len();
    let lines = project.lines;
    let (initial, reindex) = timed(|| Reindex::new(project));
    let (mut reindex, _) = reindex?;
    let times = sorted_samples(1, 10, || {
        std::hint::black_box(reindex.change_one_file()?);
        Ok(())
    })?;
    Ok([
        Row {
            name: "Initial index, 1M LOC",
            statistic: "once",
            measured: Measured::Time(initial),
            budget: None,
            detail: format!("{files} files, {lines} lines, no cache; in the background"),
        },
        Row {
            name: "Re-index one changed file, 1M LOC",
            statistic: "median",
            measured: percentile(&times, 50),
            budget: Some(ms(1000)),
            detail: "parse the file and rebuild the index snapshot".to_owned(),
        },
    ])
}

/// Indexing runs in a process of its own, so that the peak counts the index and nothing
/// the other scenarios left behind.
fn memory(root: &Path) -> Result<Row, BenchError> {
    let output = Command::new(std::env::current_exe()?)
        .arg("memory")
        .arg(root)
        .output()?;
    let kib = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<f64>()
        .ok();
    if kib.is_none() && cfg!(target_os = "linux") {
        return Err(std::io::Error::other("the memory run reported nothing").into());
    }
    Ok(Row {
        name: "Peak memory, 1M LOC indexed",
        statistic: "peak RSS",
        measured: Measured::Megabytes(kib.unwrap_or(f64::NAN) / 1024.0),
        budget: Some(Measured::Megabytes(500.0)),
        detail: if kib.is_some() {
            "the index alone, without the UI or language servers".to_owned()
        } else {
            "not measured on this platform".to_owned()
        },
    })
}

fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.trim().trim_end_matches("kB").trim().parse().ok())
}

fn index_and_report_memory(root: PathBuf) -> Result<ExitCode, BenchError> {
    let mut indexer = ProjectIndexer::new(root, None);
    let index = indexer.index(&AtomicBool::new(false), |_| {});
    std::hint::black_box(&index);
    if let Some(kib) = peak_rss_kib() {
        writeln!(std::io::stdout(), "{kib}")?;
    }
    Ok(ExitCode::SUCCESS)
}

fn report(rows: &[Row]) -> String {
    let mut table = String::from(
        "| Scenario | Statistic | Measured | Budget | Result | Notes |\n|---|---|---|---|---|---|\n",
    );
    for row in rows {
        let (budget, result) = match row.budget {
            Some(budget) if row.over_budget() => (budget.to_string(), "**over**"),
            Some(budget) => (budget.to_string(), "ok"),
            None => ("—".to_owned(), ""),
        };
        let _ = writeln!(
            table,
            "| {} | {} | {} | {budget} | {result} | {} |",
            row.name, row.statistic, row.measured, row.detail
        );
    }
    table
}

fn run() -> Result<ExitCode, BenchError> {
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(arg) if arg == "memory" => {
            let root = args
                .next()
                .map(PathBuf::from)
                .ok_or(BenchError::Cancelled)?;
            return index_and_report_memory(root);
        }
        Some(arg) if arg == "java-project" => {
            let root = args
                .next()
                .map(PathBuf::from)
                .ok_or(BenchError::Cancelled)?;
            corpus::write_java_project(&root, PROJECT_FILES, PROJECT_FILE_LINES)?;
            return Ok(ExitCode::SUCCESS);
        }
        Some(arg) if arg == "java-file" => {
            let path = args
                .next()
                .map(PathBuf::from)
                .ok_or(BenchError::Cancelled)?;
            std::fs::write(path, corpus::java_file_of_lines(10_000, 1))?;
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    let mut rows = vec![open_file()?];
    rows.extend(typing()?);
    rows.extend(search_everywhere()?);
    let project = corpus::java_project(PROJECT_FILES, PROJECT_FILE_LINES)?;
    rows.push(memory(project.root())?);
    rows.extend(reindex(project)?);
    let table = report(&rows);
    writeln!(std::io::stdout(), "{table}")?;
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)?;
        writeln!(file, "## Performance budgets\n\n{table}")?;
    }
    Ok(if rows.iter().any(Row::over_budget) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "budgets: {error}");
            ExitCode::FAILURE
        }
    }
}
