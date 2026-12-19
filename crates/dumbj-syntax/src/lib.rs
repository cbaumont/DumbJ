mod document;
mod highlight;
mod java;
mod kotlin;
mod language;
mod movement;
mod reference;
mod structure;

use std::ops::ControlFlow;
use std::sync::OnceLock;

use dumbj_text::{Buffer, ByteOffset, Edit, LineIndex};
use thiserror::Error;
use tree_sitter::{ParseOptions, Parser, Tree};

pub use highlight::{HighlightKind, HighlightSpan};
pub use language::Language;
pub use movement::StatementMove;
pub use reference::{
    Argument, Call, LambdaCall, LocalDefinition, Qualifier, Reference, ReferenceRole,
};
pub use structure::{FileFacts, Import, Parameter, Platform, Symbol, SymbolKind};

#[derive(Debug, Error)]
pub enum SyntaxError {
    #[error("the {} grammar is incompatible with this tree-sitter version: {message}", language.name())]
    Grammar { language: Language, message: String },
    #[error("the {} highlight query is invalid: {message}", language.name())]
    Query { language: Language, message: String },
}

#[derive(Debug, Clone)]
pub struct SyntaxTree {
    language: Language,
    tree: Tree,
    buffer_version: u64,
    parsed_version: u64,
}

impl SyntaxTree {
    #[must_use]
    pub fn language(&self) -> Language {
        self.language
    }

    #[must_use]
    pub fn buffer_version(&self) -> u64 {
        self.buffer_version
    }

    #[must_use]
    pub fn is_parsed_from(&self, buffer: &Buffer) -> bool {
        self.parsed_version == buffer.version() && self.buffer_version == buffer.version()
    }

    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.tree.root_node().has_error()
    }

    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }
}

/// `cancelled` is polled regularly; when it returns `true` parsing stops and `Ok(None)` is
/// returned. Source with syntax errors still yields a tree.
pub fn parse(
    language: Language,
    buffer: &Buffer,
    cancelled: impl Fn() -> bool,
) -> Result<Option<SyntaxTree>, SyntaxError> {
    parse_with(language, buffer, None, cancelled)
}

/// Parses `buffer` again, reusing the parts of `old` that no edit touched. Every edit made
/// to the buffer since `old` was parsed must have been passed to [`SyntaxTree::edit`].
pub fn reparse(
    old: &SyntaxTree,
    buffer: &Buffer,
    cancelled: impl Fn() -> bool,
) -> Result<Option<SyntaxTree>, SyntaxError> {
    parse_with(old.language, buffer, Some(&old.tree), cancelled)
}

fn parse_with(
    language: Language,
    buffer: &Buffer,
    old: Option<&Tree>,
    cancelled: impl Fn() -> bool,
) -> Result<Option<SyntaxTree>, SyntaxError> {
    let mut parser = Parser::new();
    parser
        .set_language(&language.grammar())
        .map_err(|error| SyntaxError::Grammar {
            language,
            message: error.to_string(),
        })?;
    let mut progress = |_: &tree_sitter::ParseState| {
        if cancelled() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let options = ParseOptions::new().progress_callback(&mut progress);
    let tree = parser.parse_with_options(
        &mut |offset, _| buffer.chunk_at(ByteOffset(offset)).as_bytes(),
        old,
        Some(options),
    );
    Ok(tree.map(|tree| SyntaxTree {
        language,
        tree,
        buffer_version: buffer.version(),
        parsed_version: buffer.version(),
    }))
}

impl SyntaxTree {
    /// Shifts the tree's positions to follow `edit`, which produced `buffer`, so that it
    /// stays aligned with the text until [`reparse`] replaces it. The shifted tree is
    /// approximate around the edit.
    pub fn edit(&mut self, edit: &Edit, buffer: &Buffer) {
        self.buffer_version = buffer.version();
        let point = |point: dumbj_text::Point| tree_sitter::Point {
            row: point.line.get(),
            column: point.column,
        };
        self.tree.edit(&tree_sitter::InputEdit {
            start_byte: edit.start.get(),
            old_end_byte: edit.old_end.get(),
            new_end_byte: edit.new_end.get(),
            start_position: point(edit.start_point),
            old_end_position: point(edit.old_end_point),
            new_end_position: point(edit.new_end_point),
        });
    }
}

impl SyntaxTree {
    #[must_use]
    pub fn enclosing_range(&self, range: dumbj_text::ByteRange) -> Option<dumbj_text::ByteRange> {
        let mut node = self
            .tree()
            .root_node()
            .descendant_for_byte_range(range.start.get(), range.end.get())?;
        loop {
            let found = ByteOffset(node.start_byte())..ByteOffset(node.end_byte());
            if found.start <= range.start && range.end <= found.end && found != range {
                return Some(found);
            }
            node = node.parent()?;
        }
    }
}

impl SyntaxTree {
    /// The block comment containing `offset` or ending just before it.
    #[must_use]
    pub fn block_comment_at(
        &self,
        buffer: &Buffer,
        offset: ByteOffset,
    ) -> Option<dumbj_text::ByteRange> {
        let (open, close) = self.language.block_comment()?;
        let at = offset.get();
        [Some(at), at.checked_sub(1)]
            .into_iter()
            .flatten()
            .find_map(|start| {
                let mut node = self
                    .tree()
                    .root_node()
                    .descendant_for_byte_range(start, start)?;
                loop {
                    let kind = node.kind().to_ascii_lowercase();
                    if kind.contains("comment") || kind == "marginalia" {
                        let range = ByteOffset(node.start_byte())..ByteOffset(node.end_byte());
                        let text = buffer.text(range.clone()).ok()?;
                        let wraps = text.len() >= open.len() + close.len()
                            && text.starts_with(open)
                            && text.ends_with(close);
                        return wraps.then_some(range);
                    }
                    node = node.parent()?;
                }
            })
    }
}

const BRACKETS: [(&str, &str); 4] = [("(", ")"), ("[", "]"), ("{", "}"), ("<", ">")];

impl SyntaxTree {
    /// The bracket just after `offset`, or else just before it, with its partner: the two
    /// one-byte ranges in text order. Brackets are tokens of the grammar, so one inside a
    /// string or a comment has no partner, and neither has a comparison's `<`.
    #[must_use]
    pub fn matching_brackets(&self, offset: ByteOffset) -> Option<[dumbj_text::ByteRange; 2]> {
        let at = offset.get();
        [Some(at), at.checked_sub(1)]
            .into_iter()
            .flatten()
            .find_map(|start| self.bracket_pair_at(start))
    }

    fn bracket_pair_at(&self, start: usize) -> Option<[dumbj_text::ByteRange; 2]> {
        let node = self
            .tree()
            .root_node()
            .descendant_for_byte_range(start, start + 1)?;
        if node.is_named() || node.child_count() > 0 || node.start_byte() != start {
            return None;
        }
        let kind = node.kind();
        let (open, close) = BRACKETS
            .iter()
            .find(|(open, close)| kind == *open || kind == *close)?;
        let opening = kind == *open;
        let parent = node.parent()?;
        let mut cursor = parent.walk();
        let siblings: Vec<_> = parent.children(&mut cursor).collect();
        let position = siblings
            .iter()
            .position(|sibling| sibling.id() == node.id())?;
        let mut depth = 0_usize;
        let partner = if opening {
            siblings[position + 1..].iter().find(|sibling| {
                if sibling.kind() == *open {
                    depth += 1;
                } else if sibling.kind() == *close {
                    if depth == 0 {
                        return true;
                    }
                    depth -= 1;
                }
                false
            })
        } else {
            siblings[..position].iter().rev().find(|sibling| {
                if sibling.kind() == *close {
                    depth += 1;
                } else if sibling.kind() == *open {
                    if depth == 0 {
                        return true;
                    }
                    depth -= 1;
                }
                false
            })
        }?;
        let range = |node: &tree_sitter::Node<'_>| {
            ByteOffset(node.start_byte())..ByteOffset(node.end_byte())
        };
        Some(if opening {
            [range(&node), range(partner)]
        } else {
            [range(partner), range(&node)]
        })
    }
}

fn is_scope(language: Language, kind: &str) -> bool {
    match language {
        Language::Java => matches!(
            kind,
            "class_declaration"
                | "interface_declaration"
                | "enum_declaration"
                | "record_declaration"
                | "annotation_type_declaration"
                | "method_declaration"
                | "constructor_declaration"
                | "compact_constructor_declaration"
                | "static_initializer"
                | "if_statement"
                | "for_statement"
                | "enhanced_for_statement"
                | "while_statement"
                | "do_statement"
                | "try_statement"
                | "try_with_resources_statement"
                | "switch_expression"
                | "synchronized_statement"
        ),
        Language::Kotlin => matches!(
            kind,
            "class_declaration"
                | "object_declaration"
                | "companion_object"
                | "function_declaration"
                | "secondary_constructor"
                | "anonymous_initializer"
                | "if_expression"
                | "for_statement"
                | "while_statement"
                | "do_while_statement"
                | "when_expression"
                | "try_expression"
                | "lambda_literal"
        ),
        _ => false,
    }
}

impl SyntaxTree {
    /// The first lines of the declarations and blocks that enclose `offset` and start on
    /// an earlier line, outermost first. A header starts after its annotations.
    #[must_use]
    pub fn sticky_scopes(&self, buffer: &Buffer, offset: ByteOffset) -> Vec<dumbj_text::LineIndex> {
        let line = buffer.point_at(offset).line;
        let Some(start) = self
            .tree()
            .root_node()
            .descendant_for_byte_range(offset.get(), offset.get())
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut node = Some(start);
        while let Some(current) = node {
            if is_scope(self.language(), current.kind()) && current.end_byte() > offset.get() {
                let mut cursor = current.walk();
                let header = current
                    .children(&mut cursor)
                    .find(|child| {
                        !matches!(
                            child.kind(),
                            "modifiers" | "annotation" | "marker_annotation"
                        )
                    })
                    .unwrap_or(current);
                let header_line = buffer.point_at(ByteOffset(header.start_byte())).line;
                if header_line < line && found.last() != Some(&header_line) {
                    found.push(header_line);
                }
            }
            node = current.parent();
        }
        found.reverse();
        found
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FoldKind {
    Code,
    Comment,
    Imports,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fold {
    /// Where the declaration that owns the region starts: Collapse anywhere from here
    /// folds it.
    pub header: dumbj_text::LineIndex,
    pub start: dumbj_text::LineIndex,
    pub end: dumbj_text::LineIndex,
    pub kind: FoldKind,
}

fn fold_kind(language: Language, kind: &str) -> Option<FoldKind> {
    match (language, kind) {
        (_, "block_comment" | "multiline_comment") => Some(FoldKind::Comment),
        (
            Language::Java,
            "class_body"
            | "interface_body"
            | "enum_body"
            | "annotation_type_body"
            | "block"
            | "constructor_body"
            | "switch_block"
            | "array_initializer",
        )
        | (
            Language::Kotlin,
            "class_body"
            | "enum_class_body"
            | "function_body"
            | "control_structure_body"
            | "lambda_literal"
            | "when_expression"
            | "annotated_lambda",
        ) => Some(FoldKind::Code),
        _ => None,
    }
}

/// What each node kind of `language` folds as, by kind id, with the import kinds as
/// [`FoldKind::Imports`]. Comparing ids rather than kind names keeps the walk over every
/// node of a large file fast.
fn fold_kinds(language: Language) -> &'static [Option<FoldKind>] {
    static KINDS: [OnceLock<Vec<Option<FoldKind>>>; Language::ALL.len()] =
        [const { OnceLock::new() }; Language::ALL.len()];
    KINDS[language as usize].get_or_init(|| {
        let grammar = language.grammar();
        (0..grammar.node_kind_count())
            .map(|id| {
                let kind = u16::try_from(id)
                    .ok()
                    .and_then(|id| grammar.node_kind_for_id(id))
                    .unwrap_or_default();
                if matches!(kind, "import_declaration" | "import_header") {
                    Some(FoldKind::Imports)
                } else {
                    fold_kind(language, kind)
                }
            })
            .collect()
    })
}

impl SyntaxTree {
    #[must_use]
    pub fn folds(&self) -> Vec<Fold> {
        let language = self.language();
        let kinds = fold_kinds(language);
        let mut found = Vec::new();
        let mut imports: Option<(LineIndex, LineIndex)> = None;
        let mut cursor = self.tree().root_node().walk();
        // Node::parent searches down from the root, which is slow in a long class body.
        let mut parents = Vec::new();
        loop {
            let node = cursor.node();
            let lines = || {
                let (start, end) = (node.start_position(), node.end_position());
                // The line of the node's last byte: one that ends with a line break ends
                // on the line before.
                let last = if end.column == 0 && node.end_byte() > node.start_byte() {
                    end.row.saturating_sub(1)
                } else {
                    end.row
                };
                (LineIndex(start.row), LineIndex(last))
            };
            let fold = kinds.get(usize::from(node.kind_id())).copied().flatten();
            if fold == Some(FoldKind::Imports) {
                let (start, end) = lines();
                imports = Some(imports.map_or((start, end), |(first, _)| (first, end)));
            } else if let Some(kind) = fold
                && let (start, end) = lines()
                && end > start
            {
                let owner = parents
                    .last()
                    .filter(|parent: &&tree_sitter::Node<'_>| is_scope(language, parent.kind()))
                    .map_or(start, |parent| LineIndex(parent.start_position().row));
                found.push(Fold {
                    header: owner.min(start),
                    start,
                    end,
                    kind,
                });
            }
            if cursor.goto_first_child() {
                parents.push(node);
                continue;
            }
            while !cursor.goto_next_sibling() {
                parents.pop();
                if !cursor.goto_parent() {
                    if let Some((start, end)) = imports.filter(|(start, end)| end > start) {
                        found.push(Fold {
                            header: start,
                            start,
                            end,
                            kind: FoldKind::Imports,
                        });
                    }
                    return found;
                }
            }
        }
    }
}
