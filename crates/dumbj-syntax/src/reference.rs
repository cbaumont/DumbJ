use std::collections::HashMap;

use dumbj_text::{Buffer, ByteOffset, ByteRange};
use tree_sitter::Node;

use crate::structure::{Source, range_of};
use crate::{Language, SyntaxTree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReferenceRole {
    Type,
    Call,
    Member,
    Value,
    Declaration,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Qualifier {
    This,
    Super,
    Name(String),
    Path(String),
    Call(Box<Call>),
    Member(Box<Qualifier>, String),
    Typed(String),
    Lambda,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Call {
    pub receiver: Option<Qualifier>,
    pub name: String,
    pub arguments: Vec<Argument>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LambdaCall {
    pub callee: String,
    pub receiver: Option<Qualifier>,
    pub first_argument: Option<Qualifier>,
    pub has_parameters: bool,
    pub first_parameter: Option<ByteRange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Argument {
    pub name: Option<String>,
    pub value: Qualifier,
    /// A Kotlin lambda written after the parentheses; it goes to the last parameter.
    pub trailing: bool,
}

impl Qualifier {
    pub(crate) fn member(receiver: Self, name: String) -> Self {
        match receiver {
            Self::Name(first) => Self::Path(format!("{first}.{name}")),
            Self::Path(path) => Self::Path(format!("{path}.{name}")),
            Self::Other | Self::Lambda => Self::Other,
            other => Self::Member(Box::new(other), name),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub name: String,
    pub range: ByteRange,
    pub role: ReferenceRole,
    pub qualifier: Option<Qualifier>,
    pub arguments: Option<Vec<Argument>>,
    pub in_import: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDefinition {
    pub name_range: ByteRange,
    pub type_name: Option<String>,
    pub type_argument: Option<String>,
    pub initialiser: Option<Qualifier>,
}

impl LocalDefinition {
    fn of(binder: &Binder<'_>) -> Self {
        Self {
            name_range: range_of(binder.name),
            type_name: binder.type_name.clone(),
            type_argument: binder.type_argument.clone(),
            initialiser: binder.initialiser.clone(),
        }
    }
}

pub(crate) struct Binder<'t> {
    pub(crate) name: Node<'t>,
    pub(crate) type_name: Option<String>,
    pub(crate) type_argument: Option<String>,
    pub(crate) initialiser: Option<Qualifier>,
}

impl<'t> Binder<'t> {
    pub(crate) fn new(name: Node<'t>, type_name: Option<String>) -> Self {
        Self {
            name,
            type_name,
            type_argument: None,
            initialiser: None,
        }
    }
}

pub(crate) fn qualifier_from_text(text: &str) -> Qualifier {
    let is_identifier = |part: &str| {
        let mut chars = part.chars();
        chars
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
            && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
    };
    match text {
        "this" => Qualifier::This,
        "super" => Qualifier::Super,
        _ if is_identifier(text) => Qualifier::Name(text.to_owned()),
        _ if text.split('.').all(is_identifier) => Qualifier::Path(text.to_owned()),
        _ => Qualifier::Other,
    }
}

fn is_identifier_kind(kind: &str) -> bool {
    matches!(kind, "identifier" | "type_identifier" | "simple_identifier")
}

impl SyntaxTree {
    /// The identifier node at `offset`, also trying the character just before it so a
    /// caret at the end of a word still counts.
    fn identifier_node(&self, offset: ByteOffset) -> Option<Node<'_>> {
        let root = self.tree().root_node();
        let at = |position: usize| {
            root.named_descendant_for_byte_range(position, position)
                .filter(|node| is_identifier_kind(node.kind()))
        };
        at(offset.get()).or_else(|| at(offset.get().checked_sub(1)?))
    }

    fn classify(&self, source: &Source<'_>, node: Node<'_>) -> Reference {
        let (role, qualifier, in_import) = match self.language() {
            Language::Java => crate::java::classify(source, node),
            Language::Kotlin => crate::kotlin::classify(source, node),
            Language::Yaml
            | Language::Xml
            | Language::Properties
            | Language::Json
            | Language::Toml
            | Language::Groovy
            | Language::Markdown
            | Language::Shell
            | Language::Dockerfile
            | Language::Sql => (ReferenceRole::Value, None, false),
        };
        let arguments = match (role, self.language()) {
            (ReferenceRole::Call, Language::Java) => crate::java::call_arguments(source, node),
            (ReferenceRole::Call, Language::Kotlin) => crate::kotlin::call_arguments(source, node),
            _ => None,
        };
        Reference {
            name: source.text(node),
            range: range_of(node),
            role,
            qualifier,
            arguments,
            in_import,
        }
    }

    /// `buffer` must hold the text this tree was parsed from.
    #[must_use]
    pub fn reference_at(&self, buffer: &Buffer, offset: ByteOffset) -> Option<Reference> {
        let node = self.identifier_node(offset)?;
        Some(self.classify(&Source { buffer }, node))
    }

    #[must_use]
    pub fn enclosing_lambdas(&self, buffer: &Buffer, offset: ByteOffset) -> Vec<LambdaCall> {
        if self.language() != Language::Kotlin {
            return Vec::new();
        }
        self.identifier_node(offset)
            .or_else(|| {
                self.tree()
                    .root_node()
                    .descendant_for_byte_range(offset.get(), offset.get())
            })
            .map_or_else(Vec::new, |node| {
                crate::kotlin::enclosing_lambdas(&Source { buffer }, node)
            })
    }

    #[must_use]
    pub fn extension_receiver_at(&self, buffer: &Buffer, offset: ByteOffset) -> Option<String> {
        if self.language() != Language::Kotlin {
            return None;
        }
        let node = self.identifier_node(offset)?;
        crate::kotlin::extension_receiver(&Source { buffer }, node)
    }

    #[must_use]
    pub fn references_named(&self, buffer: &Buffer, name: &str) -> Vec<Reference> {
        let source = Source { buffer };
        let mut found = Vec::new();
        let mut cursor = self.tree().walk();
        // Pre-order walk without recursion: files can be deeply nested.
        loop {
            let node = cursor.node();
            if is_identifier_kind(node.kind())
                && node.byte_range().len() == name.len()
                && source.text(node) == name
            {
                found.push(self.classify(&source, node));
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return found;
                }
            }
        }
    }

    #[must_use]
    pub fn is_write(&self, offset: ByteOffset) -> bool {
        let Some(mut node) = self.identifier_node(offset) else {
            return false;
        };
        while let Some(parent) = node.parent() {
            match parent.kind() {
                "field_access"
                | "navigation_expression"
                | "navigation_suffix"
                | "directly_assignable_expression" => node = parent,
                "assignment_expression" | "assignment" => {
                    return parent.child(0).is_some_and(|left| left.id() == node.id());
                }
                "update_expression" => return true,
                "postfix_expression" | "prefix_expression" => {
                    let mut cursor = parent.walk();
                    return parent
                        .children(&mut cursor)
                        .any(|child| matches!(child.kind(), "++" | "--"));
                }
                _ => return false,
            }
        }
        false
    }

    /// Returns `None` when the name is not declared locally, which means it has to be
    /// looked up among fields, types and imports instead.
    #[must_use]
    pub fn resolve_local(
        &self,
        buffer: &Buffer,
        offset: ByteOffset,
        name: &str,
        role: ReferenceRole,
    ) -> Option<LocalDefinition> {
        let start = self.identifier_node(offset)?;
        self.find_local(buffer, start, name, role, None, LocalDefinition::of)
    }

    /// The node that names the local declaration `identifier` refers to, for many lookups
    /// in one tree: `scopes` keeps the binders of each scope it walks through, so a long
    /// class body is read once rather than once per identifier.
    pub(crate) fn local_declaration<'t>(
        &'t self,
        buffer: &Buffer,
        identifier: Node<'t>,
        name: &str,
        role: ReferenceRole,
        scopes: &mut LocalScopes<'t>,
    ) -> Option<Node<'t>> {
        self.find_local(buffer, identifier, name, role, Some(scopes), |binder| {
            binder.name
        })
    }

    pub(crate) fn reference_of(&self, buffer: &Buffer, identifier: Node<'_>) -> Reference {
        self.classify(&Source { buffer }, identifier)
    }

    fn find_local<'t, T>(
        &'t self,
        buffer: &Buffer,
        start: Node<'t>,
        name: &str,
        role: ReferenceRole,
        mut scopes: Option<&mut LocalScopes<'t>>,
        found: impl Fn(&Binder<'t>) -> T,
    ) -> Option<T> {
        let source = Source { buffer };
        let reference_start = start.start_byte();
        let want_type = role == ReferenceRole::Type;
        let mut inner = start;
        let parent = |node: Node<'t>, scopes: &Option<&mut LocalScopes<'t>>| match scopes {
            Some(scopes) => scopes.parent(node),
            None => node.parent(),
        };
        while let Some(scope) = parent(inner, &scopes) {
            let best = if let Some(scopes) = scopes.as_deref_mut() {
                scopes
                    .binders(self, &source, scope, want_type)
                    .get(name)
                    .and_then(|binders| {
                        binders.iter().rev().find(|(child_start, binder)| {
                            *child_start < inner.start_byte()
                                && binder.name.start_byte() < reference_start
                        })
                    })
                    .map(|(_, binder)| found(binder))
            } else {
                {
                    let mut cursor = scope.walk();
                    let mut best: Option<Binder<'_>> = None;
                    for child in scope.children(&mut cursor) {
                        if child.start_byte() >= inner.start_byte() {
                            break;
                        }
                        for binder in self.binders(&source, scope, child, want_type) {
                            if binder.name.start_byte() < reference_start
                                && source.text(binder.name) == name
                            {
                                best = Some(binder);
                            }
                        }
                    }
                    best.as_ref().map(&found)
                }
            };
            if best.is_some() {
                return best;
            }
            inner = scope;
        }
        None
    }

    fn binders<'t>(
        &self,
        source: &Source<'_>,
        scope: Node<'t>,
        child: Node<'t>,
        want_type: bool,
    ) -> Vec<Binder<'t>> {
        match self.language() {
            Language::Java => crate::java::binders(source, scope, child, want_type),
            Language::Kotlin => crate::kotlin::binders(source, scope, child, want_type),
            Language::Yaml
            | Language::Xml
            | Language::Properties
            | Language::Json
            | Language::Toml
            | Language::Groovy
            | Language::Markdown
            | Language::Shell
            | Language::Dockerfile
            | Language::Sql => Vec::new(),
        }
    }
}

/// The binders of each child of a scope, by name, with the start of the child that binds
/// them, in source order.
type ScopeBinders<'t> = HashMap<String, Vec<(usize, Binder<'t>)>>;

/// Also remembers the parents its owner saw while walking down the tree, because
/// [`Node::parent`] searches down from the root, which is slow in a long class body.
#[derive(Default)]
pub(crate) struct LocalScopes<'t> {
    scopes: HashMap<(usize, bool), ScopeBinders<'t>>,
    parents: HashMap<usize, Node<'t>>,
}

impl<'t> LocalScopes<'t> {
    pub(crate) fn remember_parent(&mut self, child: Node<'t>, parent: Node<'t>) {
        self.parents.insert(child.id(), parent);
    }

    pub(crate) fn parent(&self, node: Node<'t>) -> Option<Node<'t>> {
        self.parents
            .get(&node.id())
            .copied()
            .or_else(|| node.parent())
    }

    fn binders(
        &mut self,
        tree: &SyntaxTree,
        source: &Source<'_>,
        scope: Node<'t>,
        want_type: bool,
    ) -> &ScopeBinders<'t> {
        self.scopes
            .entry((scope.id(), want_type))
            .or_insert_with(|| {
                let mut names = ScopeBinders::new();
                let mut cursor = scope.walk();
                for child in scope.children(&mut cursor) {
                    for binder in tree.binders(source, scope, child, want_type) {
                        names
                            .entry(source.text(binder.name))
                            .or_default()
                            .push((child.start_byte(), binder));
                    }
                }
                names
            })
    }
}
