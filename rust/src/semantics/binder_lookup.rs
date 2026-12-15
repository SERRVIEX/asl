//! C#'s two `OwnerOfMember` are `owner_of_member` (the binder's types) and `owner_of_member_in`
//! (any type system, static).

use std::collections::{HashSet, VecDeque};

use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{note, Binder};
use crate::semantics::builtins::Builtins;
use crate::semantics::compilation::Compilation;
use crate::semantics::bound_tree::BoundExpression;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::source::Span;
use crate::syntax::node::Modifier;

/// Finding members, deciding who may name them, and reading them through a receiver.
impl Binder {
    /// Every member of this name reachable on a type.
    ///
    /// * `type` - The receiver's type.
    /// * `name` - The member's name.
    ///
    /// Returns the candidates, most derived first.
    ///
    /// A method already found on a more derived type **hides** the one it overrides. Both are in
    /// the chain and both have the same signature, so without that every call to an overridden method
    /// would be ambiguous between the override and the thing it overrode — which is not a choice, it
    /// is the same method twice. A base member of a *different* signature is still a candidate:
    /// an overload set spans the chain, and a derived method that does not match must not hide a base
    /// one that does.
    ///
    /// The four members of the root are reachable from everything, including the types with no base
    /// to inherit them through — a struct is a value, an enum is a number, and `any` itself is a
    /// primitive. Looked at last, so a type declaring its own `ToString` wins.
    pub fn lookup_members(&self, r#type: Option<&ASLType>, name: &str) -> Vec<Symbol> {
        let mut found = Vec::new();
        self.collect(r#type, name, &mut found);

        if found.is_empty() {
            if let Some(r#type) = r#type {
                if !r#type.is_void() && !r#type.is_error() {
                    self.add_root(name, &mut found);
                }
            }
        }

        found
    }

    /// Finds an operator a type declares.
    ///
    /// * `type` - The type.
    /// * `op` - Which operator.
    /// * `arity` - How many operands.
    ///
    /// Returns the operator, or null.
    pub fn find_operator(r#type: Option<&ASLType>, op: TokenKind, arity: usize) -> Option<MethodSymbol> {
        let aggregate = r#type?.as_aggregate()?;
        let members = aggregate.definition().members();
        for member in &members {
            if let Some(candidate) = member.as_method() {
                if candidate.kind() == SymbolKind::Operator
                    && !candidate.is_compound_operator()
                    && candidate.operator() == op
                    && candidate.parameters().len() == arity
                {
                    return Some(candidate.clone());
                }
            }
        }

        None
    }

    /// A type's indexer for these indices: of several (`self[index: int]` and `self[name: string]`), the one whose
    /// parameters are the indices' own types, else the first they convert to, else the first of their number
    /// (converting the indices then says why they do not fit).
    pub fn find_indexer(&self, r#type: Option<&ASLType>, indices: &[BoundExpression]) -> Option<MethodSymbol> {
        let owner = r#type?;
        let aggregate = owner.as_aggregate()?;
        let members = aggregate.definition().members();
        let mut fitting: Option<MethodSymbol> = None;
        let mut counted: Option<MethodSymbol> = None;
        for member in &members {
            let Some(candidate) = member.as_method() else { continue };
            if candidate.kind() != SymbolKind::Operator
                || candidate.is_compound_operator()
                || candidate.operator() != TokenKind::LeftBracket
                || candidate.parameters().len() != indices.len()
            {
                continue;
            }

            if counted.is_none() {
                counted = Some(candidate.clone());
            }
            let mut exact = true;
            let mut fits = true;
            for (i, parameter) in candidate.parameters().iter().enumerate() {
                let wanted = self.substituted(&parameter.r#type(), Some(owner));
                exact &= indices[i].r#type() == wanted;
                fits &= self.fits_implicitly(&indices[i], &wanted);
            }

            if exact {
                return Some(candidate.clone());
            }
            if fits && fitting.is_none() {
                fitting = Some(candidate.clone());
            }
        }

        fitting.or(counted)
    }

    /// The setter beside an indexer: its parameters the indexer's, then the value (none when only another indexer sets).
    pub fn find_indexer_setter(r#type: Option<&ASLType>, indexer: &MethodSymbol) -> Option<MethodSymbol> {
        let aggregate = r#type?.as_aggregate()?;
        let members = aggregate.definition().members();
        let wanted = indexer.parameters();
        for member in &members {
            let Some(candidate) = member.as_method() else { continue };
            if !candidate.is_indexer_set() || candidate.parameters().len() != wanted.len() + 1 {
                continue;
            }

            let given = candidate.parameters();
            if wanted.iter().enumerate().all(|(i, p)| given[i].r#type() == p.r#type()) {
                return Some(candidate.clone());
            }
        }

        None
    }

    /// Whether the code being bound may name a member.
    ///
    /// * `member` - The member.
    ///
    /// Returns whether it is in reach.
    ///
    /// `private` reaches across a nesting boundary, which is what lets a nested helper touch the
    /// state of the type that declares it. A modifier the compiler does not check is a comment.
    pub fn is_accessible(&self, member: Option<&Symbol>) -> bool {
        let Some(member) = member else {
            return true;
        };

        let modifiers = member.modifiers();
        if modifiers.has_flag(Modifier::Public) {
            return true;
        }

        // Not a member of a type — a local, a parameter, a top-level type. Nothing to be private to.
        let Some(owner) = Self::owner_of(member) else {
            return true;
        };

        // A module's own function or field: private to the module, internal to its family
        if Compilation::is_loose_holder(&owner) {
            let theirs = Self::module_of(&Symbol::Type(owner.clone())).map(|m| m.qualified_name()).unwrap_or_default();
            let ours = match &self.r#type {
                None => String::new(),
                Some(r#type) => Self::module_of(&Symbol::Type(r#type.clone())).map(|m| m.qualified_name()).unwrap_or_default(),
            };
            if modifiers.has_flag(Modifier::Internal) {
                return Self::root(&theirs) == Self::root(&ours);
            }

            return theirs == ours;
        }

        if modifiers.has_flag(Modifier::Private) {
            return Self::within_type(self.r#type.as_ref(), &owner);
        }

        if modifiers.has_flag(Modifier::Protected) {
            return Self::within_type(self.r#type.as_ref(), &owner) || Self::derives_from_type(self.r#type.as_ref(), &owner);
        }

        if modifiers.has_flag(Modifier::Internal) {
            return match &self.r#type {
                Some(r#type) => Self::module_of(&Symbol::Type(r#type.clone())) == Self::module_of(&Symbol::Type(owner.clone())),
                None => false,
            };
        }

        // No access modifier at all: a generated member, which the language never names.
        true
    }

    /// Reports when a member is out of reach.
    ///
    /// * `member` - The member.
    /// * `span` - Where it was named.
    ///
    /// Returns whether the access was allowed.
    pub fn check_accessible(&self, member: Option<&Symbol>, span: Span) -> bool {
        let Some(member) = member else {
            return true;
        };
        if self.is_accessible(Some(member)) {
            return true;
        }

        let modifiers = member.modifiers();
        let access = if modifiers.has_flag(Modifier::Private) {
            "private"
        } else if modifiers.has_flag(Modifier::Protected) {
            "protected"
        } else {
            "internal"
        };

        if let Some(holder) = Self::owner_of(member) {
            if Compilation::is_loose_holder(&holder) {
                let module = Self::module_of(&Symbol::Type(holder.clone())).map(|m| m.qualified_name()).unwrap_or_default();
                self.report(DiagId::Inaccessible, span, format!("'{}' is {} in module '{}'", member.name(), access, module)).push(note(
                    if access == "private" {
                        "only that module's files can name it; make it 'public' to import it"
                    } else {
                        "only its module's family can name it; make it 'public' to import it"
                    },
                ));
                return false;
            }
        }

        let owner = Self::owner_of(member).map(|o| o.name().to_string()).unwrap_or_default();
        self.report(DiagId::Inaccessible, span, format!("'{}' is {} in '{}'", member.name(), access, owner))
            .push(note("only code inside that type can name it"));
        false
    }

    /// A member's declared type as seen through a particular receiver.
    ///
    /// * `member_type` - What the member was declared as.
    /// * `receiver` - The receiver's type.
    ///
    /// Returns `T` become `int` when the receiver is `Box<int>`.
    pub fn substituted(&self, member_type: &ASLType, receiver: Option<&ASLType>) -> ASLType {
        match receiver.and_then(|r| r.as_aggregate()) {
            Some(aggregate) if !aggregate.type_arguments().is_empty() => self.types.substitute(member_type, aggregate.type_arguments()),
            _ => member_type.clone(),
        }
    }

    /// The form a member's declaring type takes when reached through a receiver.
    ///
    /// * `member` - The member.
    /// * `receiver` - What it was reached through.
    ///
    /// Returns the declaring type, with the receiver's arguments carried down to it.
    ///
    /// Walking to a base loses the arguments unless they are carried at each step, and a member typed
    /// `T` then means nothing: that `T` belongs to the base's parameter list, and only the
    /// derived type knows what was put there.
    pub fn owner_of_member(&self, member: &Symbol, receiver: Option<&ASLType>) -> Option<ASLType> {
        Self::owner_of_member_in(member, receiver, &self.types)
    }

    pub(crate) fn owner_of_member_in(member: &Symbol, receiver: Option<&ASLType>, types: &TypeSystem) -> Option<ASLType> {
        let Some(declaring) = member.container().and_then(|c| c.as_type().cloned()) else {
            return receiver.cloned();
        };
        if let Some(owner) = receiver.and_then(|r| r.as_aggregate()) {
            if owner.definition() == declaring {
                return receiver.cloned();
            }
        }

        // A cyclic base is reported and left in place, so the visited set is what makes this
        // terminate rather than hang. The breadth of a hierarchy is small enough for a list.
        let mut pending: VecDeque<Option<ASLType>> = VecDeque::new();
        let mut seen: HashSet<TypeSymbol> = HashSet::new();
        pending.push_back(receiver.cloned());

        let mut constrained: HashSet<TypeParameterSymbol> = HashSet::new();
        while let Some(next) = pending.pop_front() {
            let Some(next) = next else {
                continue;
            };

            // A type parameter's members are its constraints': `T extends IEquatable<T>` has `equals(other: T)`
            if let Some(parameter) = next.as_type_parameter() {
                let parameter = parameter.symbol();
                if constrained.insert(parameter.clone()) {
                    if let Some(base_constraint) = parameter.base_constraint() {
                        pending.push_back(Some(base_constraint));
                    }

                    for face in parameter.interface_constraints() {
                        pending.push_back(Some(face));
                    }

                    continue;
                }
            }

            let Some(aggregate) = next.as_aggregate() else {
                continue;
            };

            let definition = aggregate.definition();
            if definition == declaring {
                return Some(aggregate.into());
            }

            if !seen.insert(definition.clone()) {
                continue;
            }

            if let Some(base_type) = definition.base_type() {
                pending.push_back(Some(types.substitute(&base_type, aggregate.type_arguments())));
            }

            for implemented in definition.interfaces() {
                pending.push_back(Some(types.substitute(&implemented, aggregate.type_arguments())));
            }
        }

        receiver.cloned()
    }

    // A module's first segment: Game for Game.Shop
    pub(crate) fn root(module: &str) -> &str {
        match module.find('.') {
            None => module,
            Some(dot) => &module[..dot],
        }
    }

    /// A base or interface written in terms of the arguments a type was given.
    pub(crate) fn through(&self, declared: &ASLType, aggregate: &AggregateType) -> ASLType {
        if aggregate.type_arguments().is_empty() {
            declared.clone()
        } else {
            self.types.substitute(declared, aggregate.type_arguments())
        }
    }

    pub(crate) fn owner_of(member: &Symbol) -> Option<TypeSymbol> {
        member.container().and_then(|c| c.as_type().cloned())
    }

    pub(crate) fn within_type(inner: Option<&TypeSymbol>, outer: &TypeSymbol) -> bool {
        let mut current: Option<Symbol> = inner.map(|t| Symbol::Type(t.clone()));
        while let Some(Symbol::Type(r#type)) = current {
            if r#type == *outer {
                return true;
            }
            current = r#type.container();
        }

        false
    }

    pub(crate) fn derives_from_type(derived: Option<&TypeSymbol>, base_type: &TypeSymbol) -> bool {
        let mut current = derived.cloned();
        while let Some(r#type) = current {
            if r#type == *base_type {
                return true;
            }
            current = r#type.base_symbol();
        }

        false
    }

    pub(crate) fn module_of(symbol: &Symbol) -> Option<Symbol> {
        let mut current = Some(symbol.clone());
        while let Some(symbol) = current {
            if let Symbol::Module(_) = symbol {
                return Some(symbol);
            }
            current = symbol.container();
        }

        None
    }

    pub(crate) fn declared(r#type: &TypeSymbol, name: &str) -> Vec<Symbol> {
        r#type.members().into_iter().filter(|m| m.name() == name).collect()
    }

    pub(crate) fn add_root(&self, name: &str, into: &mut Vec<Symbol>) {
        let root = self.compilation.built_in_types().get(Builtins::ROOT_NAME).cloned();
        if let Some(root) = root {
            into.extend(Self::declared(&root, name));
        }
    }

    pub(crate) fn collect(&self, r#type: Option<&ASLType>, name: &str, found: &mut Vec<Symbol>) {
        let Some(r#type) = r#type else {
            return;
        };

        // A constrained type parameter carries its constraints' members. `T implements IShaped`
        // says every T has `Sides()`, and a body that could not call it would make the constraint
        // decorative — the whole point of writing one is to use what it promises.
        if let Some(parameter) = r#type.as_type_parameter() {
            let symbol = parameter.symbol();
            if let Some(constraint) = symbol.base_constraint() {
                self.collect(Some(&constraint), name, found);
            }

            for implemented in symbol.interface_constraints() {
                self.collect(Some(&implemented), name, found);
            }

            return;
        }

        // `string` is the keyword; `String` is the class its members live on. One type either way, so a
        // member is found whichever spelling was written.
        if r#type.kind() == TypeKind::String {
            let definition = self.compilation.built_in_types().get(Builtins::STRING_NAME).cloned();
            if let Some(definition) = definition {
                found.extend(Self::declared(&definition, name));
            }

            return;
        }

        let mut current = r#type.as_aggregate();
        while let Some(aggregate) = current {
            let definition = aggregate.definition();

            for member in Self::declared(&definition, name) {
                if !Self::hidden(&member, found) {
                    found.push(member);
                }
            }

            self.collect_interfaces(&aggregate, name, found);
            current = definition.base_type().and_then(|base_type| self.through(&base_type, &aggregate).as_aggregate());
        }
    }

    /// Every interface in reach, not only the ones named directly.
    ///
    /// `IReadOnlyList<T> extends IReadOnlyCollection<T> extends Iterable<T>`
    /// means a list has `GetIterator`, and stopping at the first level says it does not.
    pub(crate) fn collect_interfaces(&self, aggregate: &AggregateType, name: &str, found: &mut Vec<Symbol>) {
        let mut pending: Vec<ASLType> = Vec::new();
        let mut seen: HashSet<TypeSymbol> = HashSet::new();

        for implemented in aggregate.definition().interfaces() {
            pending.push(self.through(&implemented, aggregate));
        }

        while let Some(next) = pending.pop() {
            let Some(level) = next.as_aggregate() else {
                continue;
            };
            if !seen.insert(level.definition()) {
                continue;
            }

            for member in Self::declared(&level.definition(), name) {
                if !Self::hidden(&member, found) {
                    found.push(member);
                }
            }

            for base_interface in level.definition().interfaces() {
                pending.push(self.through(&base_interface, &level));
            }
        }
    }

    pub(crate) fn hidden(member: &Symbol, found: &[Symbol]) -> bool {
        let Some(method) = member.as_method() else {
            // A field of the same name shadows rather than overloads, so the first one found — the
            // most derived — is the only one.
            return !found.is_empty();
        };

        for existing in found {
            if let Some(other) = existing.as_method() {
                if other.kind() == method.kind() && other.signature() == method.signature() {
                    return true;
                }
            }
        }

        false
    }
}
