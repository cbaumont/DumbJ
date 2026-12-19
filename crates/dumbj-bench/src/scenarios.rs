use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dumbj_index::{Index, IndexedFile, ProjectIndexer, SearchHit, SearchScope};
use dumbj_syntax::{FileFacts, Language, SyntaxTree};
use dumbj_text::encoding::TextEncoding;
use dumbj_text::{Buffer, ByteOffset, ByteRange, LineIndex};

use crate::BenchError;
use crate::corpus::{self, Names, Project};

/// The lines an editor highlights around what it shows: a screen plus the editor's margin
/// of 60 lines on each side.
pub const HIGHLIGHTED_LINES: usize = 180;
/// As many results as Search Everywhere asks for.
pub const SEARCH_LIMIT: usize = 80;

fn lines(buffer: &Buffer, first: usize, count: usize) -> ByteRange {
    let last = buffer.line_count().saturating_sub(1);
    buffer.line_start(LineIndex(first.min(last)))
        ..buffer.line_end(LineIndex((first + count).min(last)))
}

#[derive(Debug)]
pub struct Opened {
    pub buffer: Buffer,
    pub tree: SyntaxTree,
    pub folds: usize,
    pub spans: usize,
}

/// What opening a file does before its first frame: decode, build the rope, parse, find
/// the folds and highlight the first screen.
pub fn open(bytes: &[u8]) -> Result<Opened, BenchError> {
    let decoded = TextEncoding::decode(bytes, None);
    let buffer = Buffer::new(&decoded.text);
    let tree =
        dumbj_syntax::parse(Language::Java, &buffer, || false)?.ok_or(BenchError::Cancelled)?;
    let folds = tree.folds().len();
    let spans = tree
        .highlights(&buffer, lines(&buffer, 0, HIGHLIGHTED_LINES))?
        .len();
    Ok(Opened {
        buffer,
        tree,
        folds,
        spans,
    })
}

/// Typing into the middle of a file. A keystroke does on the UI thread what the editor
/// does: edit the rope, shift the tree and highlight the lines around the caret. The
/// reparse runs in the background in the editor, so it is timed on its own.
#[derive(Debug)]
pub struct Typing {
    buffer: Buffer,
    tree: SyntaxTree,
    caret: ByteOffset,
}

impl Typing {
    pub fn new(text: &str) -> Result<Self, BenchError> {
        let buffer = Buffer::new(text);
        let tree =
            dumbj_syntax::parse(Language::Java, &buffer, || false)?.ok_or(BenchError::Cancelled)?;
        let middle = buffer.line_count() / 2;
        let line = (middle..buffer.line_count())
            .find(|&line| {
                buffer
                    .line(LineIndex(line))
                    .trim_start()
                    .starts_with("return result;")
            })
            .unwrap_or(middle);
        let caret = buffer.line_end(LineIndex(line));
        Ok(Self {
            buffer,
            tree,
            caret,
        })
    }

    pub fn keystroke(&mut self) -> Result<usize, BenchError> {
        let edit = self.buffer.replace(self.caret..self.caret, "x")?;
        self.tree.edit(&edit, &self.buffer);
        self.caret = edit.new_end;
        let line = self.buffer.point_at(self.caret).line.get();
        let range = lines(
            &self.buffer,
            line.saturating_sub(HIGHLIGHTED_LINES / 2),
            HIGHLIGHTED_LINES,
        );
        Ok(self.tree.highlights(&self.buffer, range)?.len())
    }

    pub fn reparse(&mut self) -> Result<(), BenchError> {
        self.tree = dumbj_syntax::reparse(&self.tree, &self.buffer, || false)?
            .ok_or(BenchError::Cancelled)?;
        Ok(())
    }
}

/// An index of `files` files as a large repository has them: three in five are Java
/// classes with a dozen symbols each, the rest resources and build files. Built in memory
/// from a few parsed classes renamed, so that it takes seconds rather than minutes.
pub fn search_index(files: usize) -> Result<Index, BenchError> {
    const TEMPLATES: u64 = 32;
    const OTHER: [&str; 6] = ["json", "yaml", "xml", "properties", "md", "sql"];
    let templates = (0..TEMPLATES)
        .map(|seed| {
            let text = corpus::java_file_of_lines(80, seed);
            let buffer = Buffer::new(&text);
            let tree = dumbj_syntax::parse(Language::Java, &buffer, || false)?
                .ok_or(BenchError::Cancelled)?;
            Ok(tree.facts(&buffer))
        })
        .collect::<Result<Vec<FileFacts>, BenchError>>()?;
    let mut names = Names::new(11);
    let mut indexed = Vec::with_capacity(files);
    for index in 0..files {
        let module = format!("services/{}-{}", names.word().to_lowercase(), index % 40);
        let package = format!(
            "com/example/{}/{}",
            names.word().to_lowercase(),
            names.word().to_lowercase()
        );
        let (relative, language, facts) = if index % 5 < 3 {
            let mut facts = templates[index % templates.len()].clone();
            let name = format!("{}{index}", names.type_name());
            if let Some(class) = facts.symbols.first_mut() {
                class.name.clone_from(&name);
            }
            facts.package = Some(package.replace('/', "."));
            (
                format!("{module}/src/main/java/{package}/{name}.java"),
                Some(Language::Java),
                facts,
            )
        } else {
            let extension = OTHER[index % OTHER.len()];
            (
                format!(
                    "{module}/src/main/resources/{package}/{}-{index}.{extension}",
                    names.word().to_lowercase()
                ),
                None,
                FileFacts::default(),
            )
        };
        indexed.push(IndexedFile {
            path: PathBuf::from("/repo").join(&relative),
            relative,
            language,
            facts,
        });
    }
    Ok(Index::new(indexed))
}

pub fn search(index: &Index, query: &str) -> Vec<SearchHit> {
    dumbj_index::search(index, query, SearchScope::All, SEARCH_LIMIT, || false).unwrap_or_default()
}

/// A project on disk, indexed once, in which one file at a time is changed and re-indexed
/// as the file watcher does it.
#[derive(Debug)]
pub struct Reindex {
    pub project: Project,
    indexer: ProjectIndexer,
    edits: usize,
}

impl Reindex {
    pub fn new(project: Project) -> Result<(Self, Arc<Index>), BenchError> {
        let mut indexer = ProjectIndexer::new(project.root().to_path_buf(), None);
        let index = indexer
            .index(&AtomicBool::new(false), |_| {})
            .ok_or(BenchError::Cancelled)?;
        Ok((
            Self {
                project,
                indexer,
                edits: 0,
            },
            index,
        ))
    }

    pub fn change_one_file(&mut self) -> Result<Arc<Index>, BenchError> {
        let path = self
            .project
            .files
            .get(self.edits % self.project.files.len().max(1))
            .cloned()
            .ok_or(BenchError::Cancelled)?;
        self.edits += 1;
        let mut text = std::fs::read_to_string(&path)?;
        text = text.replacen(
            "public class ",
            &format!("public class Edited{}", self.edits),
            1,
        );
        std::fs::write(&path, text)?;
        self.indexer.update(&[path]).ok_or(BenchError::Cancelled)
    }
}
