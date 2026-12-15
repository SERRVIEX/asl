//! Which method of a type a virtual or interface method runs as: the same name and signature, or a generic interface's
//! method written with the arguments the type gave it (`same(string, string)` writes `ICmp<T>.same(T, T)` in a class
//! that implements `ICmp<string>`).

use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{AggregateKind, MethodSymbol, Symbol, TypeSymbol};

const MAX_DEPTH: i32 = 16;

/// Whether a method of a type writes a declared one.
///
/// * `candidate` - The type's method (its definition's, for a generic type).
/// * `declared` - The virtual or interface method (its definition).
/// * `owner` - The type the candidate is declared in (its definition).
///
/// Returns whether a call to the declared method runs the candidate on the owner's objects.
pub fn writes(candidate: &MethodSymbol, declared: &MethodSymbol, owner: &TypeSymbol) -> bool {
    if candidate.signature() == declared.signature() {
        return true;
    }

    let declared_parameters = declared.parameters();
    let candidate_parameters = candidate.parameters();
    if candidate.is_static() || candidate_parameters.len() != declared_parameters.len() || candidate.name() != declared.name() {
        return false;
    }

    let Some(Symbol::Type(face)) = declared.container() else {
        return false;
    };

    if face.aggregate_kind() != AggregateKind::Interface {
        return false;
    }

    let Some(arguments) = interface_arguments(owner, &face, 0) else {
        return false;
    };

    declared_parameters
        .iter()
        .zip(candidate_parameters.iter())
        .all(|(wanted, written)| argument_for(&wanted.r#type(), &arguments).to_string() == written.r#type().to_string())
}

// The arguments a type gives an interface it implements (directly, or through the interfaces it names), in the type's
// own terms; None when it does not implement it
fn interface_arguments(r#type: &TypeSymbol, face: &TypeSymbol, depth: i32) -> Option<Vec<ASLType>> {
    if depth > MAX_DEPTH {
        return None;
    }

    for named in r#type.interfaces() {
        let Some(aggregate) = named.as_aggregate() else {
            continue;
        };

        if aggregate.definition() == *face {
            return Some(aggregate.type_arguments().to_vec());
        }

        if let Some(inner) = interface_arguments(&aggregate.definition(), face, depth + 1) {
            return Some(inner.iter().map(|argument| argument_for(argument, aggregate.type_arguments())).collect());
        }
    }

    None
}

// A type parameter of an interface read as the argument it was given (any other type as it is)
fn argument_for(r#type: &ASLType, arguments: &[ASLType]) -> ASLType {
    if let Some(parameter) = r#type.as_type_parameter() {
        let symbol = parameter.symbol();
        let ordinal = symbol.ordinal();
        if !matches!(symbol.container(), Some(Symbol::Method(_))) && ordinal >= 0 && (ordinal as usize) < arguments.len() {
            return arguments[ordinal as usize].clone();
        }
    }

    r#type.clone()
}
