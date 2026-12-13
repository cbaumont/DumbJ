use std::ops::RangeInclusive;

use dumbj_text::{Buffer, ByteOffset, LineIndex};
use tree_sitter::Node;

use crate::{Language, SyntaxTree};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatementMove {
    /// The language has no statement structure; move lines instead.
    Lines,
    /// Nothing to swap with in that direction, or the neighbour shares a line.
    None,
    /// Swap two blocks of whole lines, `first` above `second`.
    Swap {
        first: RangeInclusive<usize>,
        second: RangeInclusive<usize>,
    },
}

fn is_container(language: Language, kind: &str) -> bool {
    match language {
        Language::Java => matches!(
            kind,
            "program"
                | "class_body"
                | "interface_body"
                | "enum_body_declarations"
                | "annotation_type_body"
                | "block"
                | "constructor_body"
                | "switch_block"
                | "switch_block_statement_group"
        ),
        Language::Kotlin => matches!(
            kind,
            "source_file" | "class_body" | "enum_class_body" | "statements"
        ),
        _ => false,
    }
}

fn is_comment(kind: &str) -> bool {
    matches!(
        kind,
        "line_comment" | "block_comment" | "comment" | "multiline_comment"
    )
}

fn is_fixed(kind: &str) -> bool {
    matches!(
        kind,
        "package_declaration"
            | "import_declaration"
            | "package_header"
            | "import_list"
            | "import_header"
            | "file_annotation"
            | "shebang_line"
            | "switch_label"
    )
}

#[derive(Debug, Clone)]
struct Unit {
    lines: RangeInclusive<usize>,
    fixed: bool,
}

impl SyntaxTree {
    /// What Move Statement Up or Down does with the selected `lines`: the statements or
    /// members covering them, with the comments above them, swap with the neighbouring one.
    /// A tree that was only shifted by edits since it was parsed gives `None`.
    #[must_use]
    pub fn statement_move(
        &self,
        buffer: &Buffer,
        lines: RangeInclusive<usize>,
        down: bool,
    ) -> StatementMove {
        if !matches!(self.language, Language::Java | Language::Kotlin) {
            return StatementMove::Lines;
        }
        if !self.is_parsed_from(buffer) {
            return StatementMove::None;
        }
        let (first, last) = (*lines.start(), *lines.end());
        let line_text = buffer.line(LineIndex(first));
        let indent = line_text.len() - line_text.trim_start().len();
        let start = buffer.line_start(LineIndex(first)).get() + indent;
        let end = buffer.line_end(LineIndex(last)).get().max(start);
        let Some(mut node) = self
            .tree()
            .root_node()
            .descendant_for_byte_range(start, end)
        else {
            return StatementMove::None;
        };
        loop {
            if is_container(self.language, node.kind())
                && let Some(found) = swap_in(node, buffer, first, last, down)
            {
                return found;
            }
            match node.parent() {
                Some(parent) => node = parent,
                None => return StatementMove::None,
            }
        }
    }
}

fn line_of(buffer: &Buffer, byte: usize) -> usize {
    buffer.point_at(ByteOffset(byte)).line.get()
}

fn units(container: Node<'_>, buffer: &Buffer) -> Vec<Unit> {
    let mut cursor = container.walk();
    let mut units: Vec<Unit> = Vec::new();
    let mut comments: Option<usize> = None;
    for child in container.named_children(&mut cursor) {
        let start = line_of(buffer, child.start_byte());
        let end = line_of(
            buffer,
            child.end_byte().saturating_sub(1).max(child.start_byte()),
        );
        if is_comment(child.kind()) {
            if let Some(last) = units.last_mut()
                && *last.lines.end() == start
                && comments.is_none()
            {
                last.lines = *last.lines.start()..=end;
                continue;
            }
            comments.get_or_insert(start);
            continue;
        }
        let first = comments.take().unwrap_or(start);
        let fixed = is_fixed(child.kind());
        match units.last_mut() {
            Some(last) if *last.lines.end() >= first => {
                last.lines = *last.lines.start()..=end.max(*last.lines.end());
                last.fixed |= fixed;
            }
            _ => units.push(Unit {
                lines: first..=end,
                fixed,
            }),
        }
    }
    if let Some(start) = comments {
        let end = units
            .last()
            .map_or(start, |unit| *unit.lines.end())
            .max(start);
        units.push(Unit {
            lines: start..=end,
            fixed: true,
        });
    }
    units
}

fn swap_in(
    container: Node<'_>,
    buffer: &Buffer,
    first: usize,
    last: usize,
    down: bool,
) -> Option<StatementMove> {
    let units = units(container, buffer);
    let touched: Vec<usize> = units
        .iter()
        .enumerate()
        .filter(|(_, unit)| *unit.lines.start() <= last && first <= *unit.lines.end())
        .map(|(index, _)| index)
        .collect();
    let (&low, &high) = (touched.first()?, touched.last()?);
    let block = *units[low].lines.start()..=*units[high].lines.end();
    if *block.start() > first || *block.end() < last {
        return None;
    }
    if units[low..=high].iter().any(|unit| unit.fixed) {
        return Some(StatementMove::None);
    }
    let neighbour = if down {
        units.get(high + 1)
    } else {
        low.checked_sub(1).and_then(|index| units.get(index))
    };
    let Some(neighbour) = neighbour.filter(|unit| !unit.fixed) else {
        return Some(StatementMove::None);
    };
    let (upper, lower) = if down {
        (block, neighbour.lines.clone())
    } else {
        (neighbour.lines.clone(), block)
    };
    if upper.end() >= lower.start() {
        return Some(StatementMove::None);
    }
    Some(StatementMove::Swap {
        first: upper,
        second: lower,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(language: Language, text: &str, lines: RangeInclusive<usize>, down: bool) -> String {
        let buffer = Buffer::new(text);
        let tree = crate::parse(language, &buffer, || false).unwrap().unwrap();
        match tree.statement_move(&buffer, lines, down) {
            StatementMove::Lines => "lines".to_owned(),
            StatementMove::None => "none".to_owned(),
            StatementMove::Swap { first, second } => format!("{first:?} {second:?}"),
        }
    }

    const JAVA: &str = "\
package a;
class A {
  int x;

  /** Doc. */
  @Override
  void f() {
    a();
    if (x) {
      b();
    }
    c(); // trailing
    d(); e();
  }
}
";

    #[test]
    fn java_statements_and_members_swap_with_their_neighbours() {
        let java = |lines, down| moved(Language::Java, JAVA, lines, down);
        assert_eq!(java(7..=7, true), "7..=7 8..=10", "a() past the whole if");
        assert_eq!(java(8..=8, false), "7..=7 8..=10", "the if from its header");
        assert_eq!(
            java(10..=10, true),
            "8..=10 11..=11",
            "the if from its brace"
        );
        assert_eq!(
            java(11..=11, true),
            "11..=11 12..=12",
            "d() and e() share a line"
        );
        assert_eq!(
            java(12..=12, true),
            "none",
            "the last statement of the block"
        );
        assert_eq!(java(9..=9, true), "none", "b() alone in its block");
        assert_eq!(
            java(2..=2, true),
            "2..=2 4..=13",
            "field past the method with its doc"
        );
        assert_eq!(
            java(4..=4, false),
            "2..=2 4..=13",
            "the doc comment moves the method"
        );
        assert_eq!(
            java(7..=8, true),
            "7..=10 11..=11",
            "a selection moves whole statements"
        );
        assert_eq!(java(1..=1, false), "none", "the package stays");
    }

    #[test]
    fn kotlin_statements_and_members_swap() {
        let kotlin = "class A {\n    val x = 1\n    // c\n    fun f() {\n        a()\n        b()\n    }\n}\nfun g() = 1\n";
        let kotlin = |lines, down| moved(Language::Kotlin, kotlin, lines, down);
        assert_eq!(kotlin(4..=4, true), "4..=4 5..=5");
        assert_eq!(
            kotlin(1..=1, true),
            "1..=1 2..=6",
            "the comment travels with f"
        );
        assert_eq!(kotlin(0..=0, true), "0..=7 8..=8", "top-level declarations");
    }

    #[test]
    fn a_shifted_tree_moves_nothing() {
        let mut buffer = Buffer::new("class A {\n  int x;\n  int y;\n}\n");
        let mut tree = crate::parse(Language::Java, &buffer, || false)
            .unwrap()
            .unwrap();
        let start = ByteOffset(0);
        let edit = buffer.replace(start..start, "\n").unwrap();
        tree.edit(&edit, &buffer);
        assert_eq!(
            tree.statement_move(&buffer, 2..=2, true),
            StatementMove::None
        );
    }

    #[test]
    fn other_languages_move_lines() {
        assert_eq!(moved(Language::Yaml, "a: 1\nb: 2\n", 0..=0, true), "lines");
    }
}
