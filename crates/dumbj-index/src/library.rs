//! Choosing among top-level declarations of library sources, which the index does not
//! hold: the jars are searched by the caller, and only the signatures are compared here.

use dumbj_syntax::{Parameter, Platform, Symbol, SymbolKind};

use crate::resolve::{Fit, scalar_group, simple_name};

/// A function or property that a Kotlin library may declare at the top level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFunction {
    pub name: String,
    /// Packages in Kotlin's scope order (explicit imports, the file's package, wildcard
    /// imports, default imports); the first group declaring a fitting one wins.
    pub scopes: Vec<Vec<String>>,
    /// `None` when the reference is not called.
    pub call: Option<Vec<LibraryArgument>>,
    /// The value before the dot, which an extension must accept; `None` without one.
    pub receiver: Option<ArgumentKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryArgument {
    pub name: Option<String>,
    pub trailing: bool,
    pub kind: ArgumentKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgumentKind {
    Unknown,
    Lambda,
    /// A type the project does not declare, such as `String` for a literal.
    Library(String),
    /// A type the project declares, which no library parameter can name exactly.
    Project,
}

/// What a `String`, number or `Boolean` converts to besides its own type.
const SCALAR_SUPERTYPES: &[&str] = &[
    "Any",
    "Comparable",
    "CharSequence",
    "Number",
    "Serializable",
    "Object",
];

/// `T` or `R` in the standard library's generic signatures.
fn is_type_parameter(simple: &str) -> bool {
    let mut chars = simple.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase()) && chars.all(|c| c.is_ascii_digit())
}

fn type_fit(argument: &ArgumentKind, parameter: &Parameter) -> Fit {
    parameter
        .type_name
        .as_deref()
        .map_or(Fit::Maybe, |written| written_fit(argument, written))
}

fn written_fit(argument: &ArgumentKind, written: &str) -> Fit {
    let simple = simple_name(written);
    if is_type_parameter(simple) {
        return Fit::Maybe;
    }
    let unless = |ruled_out: bool| if ruled_out { Fit::No } else { Fit::Maybe };
    match argument {
        ArgumentKind::Unknown => Fit::Maybe,
        ArgumentKind::Lambda | ArgumentKind::Project => unless(scalar_group(simple).is_some()),
        ArgumentKind::Library(name) if simple_name(name) == simple => Fit::Exact,
        ArgumentKind::Library(name) => {
            match (scalar_group(simple_name(name)), scalar_group(simple)) {
                (Some(argument), Some(parameter)) => unless(argument != parameter),
                (Some(_), None) => unless(!SCALAR_SUPERTYPES.contains(&simple)),
                _ => Fit::Maybe,
            }
        }
    }
}

fn call_fit(arguments: &[LibraryArgument], parameters: &[Parameter]) -> Fit {
    let mut bound = vec![false; parameters.len()];
    let mut next_positional = Some(0);
    let mut fit = Fit::Exact;
    for argument in arguments {
        let slot = if argument.trailing {
            parameters.len().checked_sub(1)
        } else if let Some(name) = &argument.name {
            next_positional = None;
            parameters.iter().position(|p| p.name == *name)
        } else if let Some(slot) = next_positional {
            if parameters.get(slot).is_some_and(|p| !p.variadic) {
                next_positional = Some(slot + 1);
            }
            Some(slot).filter(|slot| *slot < parameters.len())
        } else {
            return Fit::Maybe;
        };
        let Some((parameter, is_bound)) =
            slot.and_then(|slot| parameters.get(slot).zip(bound.get_mut(slot)))
        else {
            return Fit::No;
        };
        *is_bound = true;
        fit = fit.min(type_fit(&argument.kind, parameter));
        if fit == Fit::No {
            return Fit::No;
        }
    }
    let missing = parameters
        .iter()
        .zip(&bound)
        .any(|(parameter, bound)| !bound && !parameter.optional && !parameter.variadic);
    if missing { Fit::No } else { fit }
}

/// Parameters typed `Any` or a type parameter take anything; they come first among
/// overloads that cannot be told apart.
fn specific_parameters(symbol: &Symbol) -> usize {
    symbol.parameters.as_ref().map_or(0, |parameters| {
        parameters
            .iter()
            .filter(|parameter| {
                parameter
                    .type_name
                    .as_deref()
                    .is_some_and(|written| simple_name(written) != "Any")
            })
            .count()
    })
}

impl LibraryFunction {
    /// The declarations among `candidates` (all named `self.name`, from one scope) that
    /// this reference may mean, best first. Empty when none can be it.
    pub fn select<T>(&self, candidates: Vec<T>, symbol: impl Fn(&T) -> &Symbol) -> Vec<T> {
        let mut kept: Vec<T> = candidates
            .into_iter()
            .filter(|candidate| {
                self.call.is_none() || symbol(candidate).kind == SymbolKind::Function
            })
            .collect();
        let receiver_fit = |candidate: &T| match (&self.receiver, &symbol(candidate).receiver) {
            (None, None) => Fit::Exact,
            (Some(receiver), Some(written)) => written_fit(receiver, written),
            (Some(_), None) => Fit::No,
            (None, Some(_)) => Fit::Maybe,
        };
        kept.retain(|candidate| receiver_fit(candidate) != Fit::No);
        let best = kept.iter().map(&receiver_fit).max();
        kept.retain(|candidate| Some(receiver_fit(candidate)) == best);
        let expect = |candidate: &T| symbol(candidate).platform == Some(Platform::Expect);
        if kept.iter().any(|candidate| !expect(candidate)) {
            kept.retain(|candidate| !expect(candidate));
        }
        let Some(arguments) = &self.call else {
            return kept;
        };
        let mut fits: Vec<(T, Fit)> = kept
            .into_iter()
            .map(|candidate| {
                let fit = symbol(&candidate)
                    .parameters
                    .as_deref()
                    .map_or(Fit::Maybe, |parameters| call_fit(arguments, parameters));
                (candidate, fit)
            })
            .filter(|(_, fit)| *fit != Fit::No)
            .collect();
        let exact: Vec<&Option<Vec<Parameter>>> = fits
            .iter()
            .filter(|(_, fit)| *fit == Fit::Exact)
            .map(|(candidate, _)| &symbol(candidate).parameters)
            .collect();
        let one_signature = exact.windows(2).all(|pair| pair[0] == pair[1]);
        if !arguments.is_empty() && !exact.is_empty() && one_signature {
            fits.retain(|(_, fit)| *fit == Fit::Exact);
        }
        fits.sort_by_key(|(candidate, fit)| {
            (
                std::cmp::Reverse(*fit),
                specific_parameters(symbol(candidate)),
            )
        });
        fits.into_iter().map(|(candidate, _)| candidate).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dumbj_text::ByteOffset;

    fn function(parameters: &[(&str, Option<&str>)]) -> Symbol {
        Symbol {
            name: "println".to_owned(),
            kind: SymbolKind::Function,
            range: ByteOffset(0)..ByteOffset(0),
            name_range: ByteOffset(0)..ByteOffset(0),
            parent: None,
            supertypes: Vec::new(),
            receiver: None,
            type_name: None,
            type_argument: None,
            parameters: Some(
                parameters
                    .iter()
                    .map(|(name, type_name)| Parameter {
                        name: (*name).to_owned(),
                        type_name: type_name.map(str::to_owned),
                        optional: false,
                        variadic: false,
                    })
                    .collect(),
            ),
            platform: None,
            jvm_name: None,
        }
    }

    fn println_overloads() -> Vec<Symbol> {
        let mut common = function(&[("message", Some("Any"))]);
        common.platform = Some(Platform::Expect);
        let mut actual = function(&[("message", Some("Any"))]);
        actual.platform = Some(Platform::Actual);
        let mut overloads = vec![common, actual, function(&[])];
        for scalar in ["Int", "Long", "Char", "Boolean", "Double", "CharArray"] {
            overloads.push(function(&[("message", Some(scalar))]));
        }
        overloads
    }

    fn call(kinds: &[ArgumentKind]) -> LibraryFunction {
        LibraryFunction {
            name: "println".to_owned(),
            scopes: Vec::new(),
            receiver: None,
            call: Some(
                kinds
                    .iter()
                    .map(|kind| LibraryArgument {
                        name: None,
                        trailing: false,
                        kind: kind.clone(),
                    })
                    .collect(),
            ),
        }
    }

    fn chosen(function: &LibraryFunction) -> Vec<String> {
        function
            .select(println_overloads(), |symbol| symbol)
            .into_iter()
            .map(|symbol| {
                let parameters = symbol.parameters.unwrap_or_default();
                let types: Vec<String> = parameters
                    .into_iter()
                    .map(|parameter| parameter.type_name.unwrap_or_default())
                    .collect();
                format!("({})", types.join(", "))
            })
            .collect()
    }

    #[test]
    fn literals_pick_their_overload() {
        let string = ArgumentKind::Library("String".to_owned());
        assert_eq!(
            chosen(&call(&[string])),
            ["(Any)"],
            "String converts only to Any here"
        );
        assert_eq!(
            chosen(&call(&[ArgumentKind::Library("Int".to_owned())])),
            ["(Int)"]
        );
        assert_eq!(chosen(&call(&[])), ["()"]);
    }

    #[test]
    fn unknown_arguments_offer_the_general_overload_first() {
        let found = chosen(&call(&[ArgumentKind::Unknown]));
        assert_eq!(found.first().map(String::as_str), Some("(Any)"));
        assert_eq!(
            found.len(),
            7,
            "the expect declaration is left out: {found:?}"
        );
        let project = chosen(&call(&[ArgumentKind::Project]));
        assert_eq!(project, ["(Any)", "(CharArray)"]);
    }

    #[test]
    fn a_receiver_picks_extensions_and_prefers_its_own_type() {
        let extension = |receiver: Option<&str>| Symbol {
            receiver: receiver.map(str::to_owned),
            ..function(&[])
        };
        let candidates = || {
            [None, Some("T"), Some("String"), Some("Int")]
                .map(extension)
                .to_vec()
        };
        let on = |receiver: ArgumentKind| {
            let function = LibraryFunction {
                receiver: Some(receiver),
                ..call(&[])
            };
            function
                .select(candidates(), |symbol| symbol)
                .into_iter()
                .map(|symbol| symbol.receiver.unwrap_or_default())
                .collect::<Vec<_>>()
        };
        assert_eq!(on(ArgumentKind::Library("String".to_owned())), ["String"]);
        assert_eq!(
            on(ArgumentKind::Library("Boolean".to_owned())),
            ["T"],
            "a scalar is no other scalar, but fits a type parameter"
        );
        assert_eq!(on(ArgumentKind::Project), ["T"]);
        assert_eq!(on(ArgumentKind::Unknown), ["T", "String", "Int"]);
        let plain = call(&[]).select(candidates(), |symbol| symbol);
        assert_eq!(plain.len(), 1, "without a receiver, extensions give way");
    }

    #[test]
    fn references_that_are_not_calls_keep_every_kind() {
        let reference = LibraryFunction {
            call: None,
            ..call(&[])
        };
        assert_eq!(chosen(&reference).len(), 8);
    }
}
