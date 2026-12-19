use crate::fuzzy::{FuzzyMatcher, fuzzy_match};
use crate::index::{FileId, Index, IndexedFile, SymbolId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchScope {
    All,
    Classes,
    Files,
    Symbols,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HitTarget {
    File(FileId),
    Symbol(SymbolId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub target: HitTarget,
    pub score: i32,
    /// Byte offsets of the matched characters in the hit's name, for highlighting.
    pub positions: Vec<usize>,
}

/// In the combined list classes come before files, and files before other symbols, when
/// they match equally well.
const CLASS_BOOST: i32 = 10;
const FILE_BOOST: i32 = 5;
const CANCEL_INTERVAL: usize = 1024;

fn file_name(relative: &str) -> &str {
    relative.rsplit('/').next().unwrap_or(relative)
}

/// The best `limit` matches of `query` in `scope`, best first. An empty query matches
/// nothing. `cancelled` is polled regularly; when it returns `true` the search stops and
/// returns `None`.
pub fn search(
    index: &Index,
    query: &str,
    scope: SearchScope,
    limit: usize,
    cancelled: impl Fn() -> bool + Sync,
) -> Option<Vec<SearchHit>> {
    if query.trim().is_empty() {
        return Some(Vec::new());
    }
    let files: Vec<(FileId, &IndexedFile)> = index.files().collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_THREADS));
    let part = files.len().div_ceil(threads).max(PART_MIN_FILES);
    let parts: Vec<Option<Vec<Hit<'_>>>> = std::thread::scope(|threads| {
        let running: Vec<_> = files
            .chunks(part)
            .map(|files| threads.spawn(|| search_files(files, query, scope, limit, &cancelled)))
            .collect();
        running
            .into_iter()
            .map(|thread| thread.join().ok().flatten())
            .collect()
    });
    let mut hits = Vec::new();
    for part in parts {
        hits.extend(part?);
    }
    Some(best(hits, limit).into_iter().map(|(hit, _)| hit).collect())
}

type Hit<'a> = (SearchHit, &'a str);

/// Searches are split by files over a few threads, and each part keeps only its best
/// `limit` hits, of which the best overall are a subset.
const MAX_THREADS: usize = 8;
const PART_MIN_FILES: usize = 4096;

fn search_files<'a>(
    files: &[(FileId, &'a IndexedFile)],
    query: &str,
    scope: SearchScope,
    limit: usize,
    cancelled: &(impl Fn() -> bool + Sync),
) -> Option<Vec<Hit<'a>>> {
    let mut matcher = FuzzyMatcher::new(query);
    let mut hits: Vec<Hit<'a>> = Vec::new();
    let mut seen = 0_usize;
    let mut poll = || {
        seen += 1;
        seen.is_multiple_of(CANCEL_INTERVAL) && cancelled()
    };
    // A query with a slash is matched against the whole relative path.
    let by_path = query.contains('/');
    for &(id, file) in files {
        if matches!(scope, SearchScope::All | SearchScope::Files) {
            if poll() {
                return None;
            }
            let name = if by_path {
                file.relative.as_str()
            } else {
                file_name(&file.relative)
            };
            if let Some(found) = matcher.matches(name) {
                let hit = SearchHit {
                    target: HitTarget::File(id),
                    score: found.score + FILE_BOOST,
                    positions: found.positions,
                };
                hits.push((hit, name));
            }
        }
        if scope == SearchScope::Files {
            continue;
        }
        for (position, symbol) in file.facts.symbols.iter().enumerate() {
            if poll() {
                return None;
            }
            if symbol.kind.is_document() {
                continue;
            }
            let is_type = symbol.kind.is_type();
            if scope == SearchScope::Classes && !is_type {
                continue;
            }
            let Ok(index) = u32::try_from(position) else {
                continue;
            };
            if let Some(found) = matcher.matches(&symbol.name) {
                let boost = if is_type { CLASS_BOOST } else { 0 };
                let hit = SearchHit {
                    target: HitTarget::Symbol(SymbolId { file: id, index }),
                    score: found.score + boost,
                    positions: found.positions,
                };
                hits.push((hit, symbol.name.as_str()));
            }
        }
        if hits.len() > limit.saturating_mul(4).max(1024) {
            hits = best(hits, limit);
        }
    }
    Some(best(hits, limit))
}

/// Better score first, then by name, then files before their own symbols in source
/// order. No two hits compare equal, so the order does not depend on how they were found.
fn order(a: &Hit<'_>, b: &Hit<'_>) -> std::cmp::Ordering {
    let ((a, a_name), (b, b_name)) = (a, b);
    b.score
        .cmp(&a.score)
        .then_with(|| a_name.cmp(b_name))
        .then_with(|| {
            let key = |target: &HitTarget| match target {
                HitTarget::File(id) => (*id, 0),
                HitTarget::Symbol(id) => (id.file, id.index + 1),
            };
            key(&a.target).cmp(&key(&b.target))
        })
}

fn best(mut hits: Vec<Hit<'_>>, limit: usize) -> Vec<Hit<'_>> {
    if hits.len() > limit && limit > 0 {
        hits.select_nth_unstable_by(limit - 1, order);
    }
    hits.truncate(limit);
    hits.sort_unstable_by(order);
    hits
}

/// The declarations of one file for the File Structure popup: in source order when `query`
/// is empty, otherwise the matching ones, best first.
#[must_use]
pub fn file_structure(index: &Index, file: FileId, query: &str) -> Vec<SearchHit> {
    let Some(indexed) = index.file(file) else {
        return Vec::new();
    };
    let filtering = !query.trim().is_empty();
    let mut hits: Vec<SearchHit> = indexed
        .facts
        .symbols
        .iter()
        .enumerate()
        .filter_map(|(position, symbol)| {
            let found = fuzzy_match(query, &symbol.name)?;
            let id = SymbolId {
                file,
                index: u32::try_from(position).ok()?,
            };
            Some(SearchHit {
                target: HitTarget::Symbol(id),
                score: found.score,
                positions: found.positions,
            })
        })
        .collect();
    if filtering {
        // A stable sort keeps source order among equally good matches.
        hits.sort_by_key(|hit| std::cmp::Reverse(hit.score));
    }
    hits
}
