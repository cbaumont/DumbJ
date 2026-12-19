use std::sync::LazyLock;

use dumbj_bench::corpus;
use dumbj_bench::scenarios::{self, Typing};
use dumbj_index::Index;

fn main() {
    divan::main();
}

static FILE_10K: LazyLock<String> = LazyLock::new(|| corpus::java_file_of_lines(10_000, 1));
static INDEX_200K: LazyLock<Option<Index>> =
    LazyLock::new(|| scenarios::search_index(200_000).ok());

#[divan::bench]
fn open_10k_lines() -> Option<scenarios::Opened> {
    scenarios::open(FILE_10K.as_bytes()).ok()
}

#[divan::bench]
fn keystroke_10k_lines(bencher: divan::Bencher<'_, '_>) {
    let Ok(mut typing) = Typing::new(&FILE_10K) else {
        return;
    };
    bencher.bench_local(|| typing.keystroke().ok());
}

#[divan::bench(args = ["OrderService", "ordsvc", "pgc", "tok"])]
fn search_200k_files(bencher: divan::Bencher<'_, '_>, query: &str) {
    let Some(index) = INDEX_200K.as_ref() else {
        return;
    };
    bencher.bench(|| scenarios::search(index, query));
}
