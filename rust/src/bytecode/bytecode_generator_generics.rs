use std::collections::{HashMap, HashSet};

use super::bytecode_generator::BytecodeGenerator;
use crate::semantics::binder::Binder;
use crate::semantics::r#type::{ASLType, ASLTypeData};
use crate::semantics::symbol::{
    AggregateKind, FieldSymbol, MethodSymbol, Symbol, TypeParameterSymbol, TypeSymbol,
};
use crate::syntax::node::Modifier;

/// A body still to lower, and what its parameters stand for.
///
/// * `instantiated`: The method being made.
/// * `generic`: The one whose body it runs.
/// * `substitution`: What each parameter turns into.
#[derive(Clone)]
pub(crate) struct PendingInstantiation {
    pub(crate) instantiated: MethodSymbol,
    pub(crate) generic: MethodSymbol,
    pub(crate) substitution: HashMap<TypeParameterSymbol, ASLType>,
}

impl PendingInstantiation {
    pub(crate) fn new(
        instantiated: MethodSymbol,
        generic: MethodSymbol,
        substitution: HashMap<TypeParameterSymbol, ASLType>,
    ) -> PendingInstantiation {
        PendingInstantiation { instantiated, generic, substitution }
    }
}

/// Monomorphisation: one function and one type per set of arguments anything asked for.
///
/// A generic body is generated **once per instantiation**. `Box<int>.Get` and
/// `Box<string>.Get` are two functions from one bound body, and the substitution is what
/// tells them apart — without it a `T` generates as an untyped pointer and every type-directed
/// operation inside a generic is wrong: a struct read as a reference, a narrow field written eight
/// bytes wide, an array of values traced as an array of addresses.
///
/// The type is instantiated too, not only its methods. An object records what it was made from, and
/// one `Map` for every set of arguments means its layout is read from what the generic said
/// rather than from what the object holds.
impl<'a> BytecodeGenerator<'a> {
    /// Lowers every instantiation some call site asked for.
    ///
    /// A worklist rather than a loop over a fixed list, because generating one instantiation may ask
    /// for another — `Box<Box<int>>` does, and so does anything that returns a
    /// collection of itself.
    pub fn generate_instantiations(&mut self) {
        let mut i = 0;
        while i < self.pending.len() {
            let pending = self.pending[i].clone();
            i += 1;
            let Some(body) = self.compilation.body_of(&pending.generic) else {
                continue;
            };

            *self.substitution.borrow_mut() = pending.substitution;
            self.generate_body(&pending.instantiated, &body);
            self.substitution.borrow_mut().clear();
        }

        self.pending.clear();
    }

    /// The type this generator sees, with its type parameters replaced.
    pub(crate) fn concrete(&self, r#type: &ASLType) -> ASLType {
        let substitution = self.substitution.borrow();
        if substitution.is_empty() {
            r#type.clone()
        } else {
            self.types.substitute_method(r#type, &substitution)
        }
    }

    /// The closed form of a constructed generic, made the first time it is asked for.
    pub(crate) fn instantiated_type(&self, r#type: Option<&ASLType>) -> Option<TypeSymbol> {
        let error = self.types.error();
        let aggregate = self.concrete(r#type.unwrap_or(&error)).as_aggregate()?;

        let definition = aggregate.definition();
        if aggregate.type_arguments().is_empty() || definition.is_built_in() {
            return Some(definition);
        }

        let mut arguments: Vec<ASLType> = Vec::with_capacity(aggregate.type_arguments().len());
        let mut name = definition.name().to_string();

        for argument in aggregate.type_arguments() {
            let concrete = self.concrete(argument);
            name.push('<');
            name.push_str(&concrete.to_string());
            name.push('>');
            arguments.push(concrete);
        }

        // A generic struct among them is laid out with this one, so its type is made too
        for argument in &arguments {
            if argument.as_aggregate().is_some_and(|a| a.is_generic_instance() && a.definition().aggregate_kind() == AggregateKind::Struct) {
                self.instantiated_type(Some(argument));
            }
        }

        let key = format!("{}|{}", definition.qualified_name(), name);
        let instantiations = self.compilation.instantiations();

        // The very same arguments: another live script's `Point` is written alike and is another type
        if let Some(existing) = instantiations.types.borrow().get(&key) {
            let had = existing.type_arguments();
            if existing.instantiated_from().is_some_and(|from| from == definition)
                && had.len() == arguments.len()
                && had.iter().zip(&arguments).all(|(a, b)| same_type(a, b))
            {
                let existing = existing.clone();
                if self.instantiated_here_set.borrow_mut().insert(existing.clone()) {
                    self.instantiated_here.borrow_mut().push(existing.clone());
                }

                return Some(existing);
            }
        }

        let instantiated = TypeSymbol::new(name, definition.aggregate_kind());
        instantiated.set_container(definition.container());
        instantiated.set_modifiers(definition.modifiers());
        instantiated.set_span(definition.span());
        instantiated.set_file(definition.file());
        instantiated.set_instantiated_from(Some(definition.clone()));
        instantiated.set_is_shape(definition.is_shape());
        instantiated.set_type_arguments(arguments.clone());
        instantiated.set_type_parameters(definition.type_parameters());
        let constructed = self.types.aggregate(&definition, &arguments);
        constructed.set_constructed(&instantiated);
        instantiated.set_constructed_self(Some(constructed));

        // Recorded before the members are shared, because sharing them can reach back here — a field
        // typed as the type that declares it does exactly that.
        instantiations.types.borrow_mut().insert(key, instantiated.clone());
        if self.instantiated_here_set.borrow_mut().insert(instantiated.clone()) {
            self.instantiated_here.borrow_mut().push(instantiated.clone());
        }

        let members: Vec<Symbol> = definition.members_ref().clone();
        for member in members {
            // Not the storage a static has for other arguments (made later, it joins the generic's members): which of
            // those the generic holds depends on what the process compiled before, and the type is the same whatever
            // that was
            if let Symbol::Field(field) = &member {
                if instantiations.statics.borrow().values().any(|s| s == field) {
                    continue;
                }
            }

            instantiated.share_member(member);
        }

        // The base and the interfaces with the arguments put in, so the chain a layout and a type
        // test walk is the concrete one.
        if let Some(base_type) = definition.base_type() {
            instantiated.set_base_type(Some(self.types.substitute(&base_type, &arguments)));
        }

        instantiated
            .set_interfaces(definition.interfaces().iter().map(|i| self.types.substitute(i, &arguments)).collect());

        // Declared in the module, so anything walking a module's types finds it. Its name has angle
        // brackets in it, which no source name does, so nothing can reach it by accident.
        // (Not a library's module shared by every script: that one stays as the library declared it.)
        if let Some(Symbol::Module(module)) = definition.container() {
            let shared = self
                .compilation
                .library()
                .and_then(|library| library.modules().get(module.name()).cloned())
                .is_some_and(|shared| shared == module);
            if !shared {
                module.declare(&instantiated);
            }
        }

        Some(instantiated)
    }

    /// Makes the members of a constructed generic that dispatch can reach by name.
    ///
    /// Up the chain too: a derived type inherits its base's bodies, and a call through the base names
    /// one of those. Each step carries the arguments with it, and each level's methods are
    /// instantiated against *that* level's constructed type, because that is the name a call
    /// through it will look for.
    ///
    /// Only the signatures reached by dispatch sites are instantiated, with the method's own type
    /// arguments from each site. Root methods used by text, equality and ordering are always reachable.
    /// New types and new dispatch sites both revisit the worklist, regardless of which was found first.
    pub(crate) fn instantiate_members(&mut self, r#type: Option<&ASLType>) {
        let Some(r#type) = r#type.filter(|t| t.as_aggregate().is_some()) else {
            return;
        };

        self.dispatch_types.insert(r#type.clone());
        self.instantiate_dispatches(r#type);
    }

    fn instantiate_dispatches(&mut self, r#type: &ASLType) {
        let mut seen: HashSet<TypeSymbol> = HashSet::new();
        let mut current: Option<ASLType> = Some(r#type.clone());
        while let Some(level) = current.as_ref().and_then(|c| c.as_aggregate()) {
            let definition = level.definition();
            if definition.is_built_in() || !seen.insert(definition.clone()) {
                return;
            }

            let level_type: ASLType = level.clone().into();
            let methods: Vec<MethodSymbol> =
                definition.members_ref().iter().filter_map(|m| m.as_method().cloned()).collect();
            for method in methods {
                if method.is_instantiation() || (method.modifiers() & (Modifier::Abstract | Modifier::Extern)) != Modifier::None {
                    continue;
                }

                if method.type_parameters().is_empty()
                    && matches!(method.name(), "toString" | "equals" | "getHashCode" | "compareTo")
                {
                    self.instantiated(Some(&method), Some(&level_type), &[]);
                }

                let dispatches: Vec<(MethodSymbol, Vec<Vec<ASLType>>)> =
                    self.generic_dispatches.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                for (declared, all) in dispatches {
                    if method.name() != declared.name()
                        || !crate::semantics::implementations::writes(&method, &declared, &definition)
                        || method.type_parameters().len() != declared.type_parameters().len()
                    {
                        continue;
                    }

                    for arguments in all {
                        self.instantiated(Some(&method), Some(&level_type), &arguments);
                    }
                }
            }

            current = definition.base_type().map(|parent| self.types.substitute(&parent, level.type_arguments()));
        }
    }

    pub(crate) fn generic_dispatch(&mut self, method: &MethodSymbol, arguments: &[ASLType]) {
        let concrete: Vec<ASLType> = arguments.iter().map(|a| self.concrete(a)).collect();
        let known = self.generic_dispatches.get_or_insert_with(method.clone(), Vec::new);
        if known.contains(&concrete) {
            return;
        }

        known.push(concrete);
        let types: Vec<ASLType> = self.dispatch_types.iter().cloned().collect();
        for r#type in types {
            self.instantiate_dispatches(&r#type);
        }
    }

    /// The instantiated form of a method called on a receiver.
    ///
    /// * `method`: The method the call named.
    /// * `receiver`: What it was called through, or the static owner.
    /// * `method_arguments`: What the call site wrote for the method's own parameters.
    ///
    /// Returns the instantiation, or the method itself when there is nothing to specialise.
    pub(crate) fn instantiated(
        &mut self,
        method: Option<&MethodSymbol>,
        receiver: Option<&ASLType>,
        method_arguments: &[ASLType],
    ) -> Option<MethodSymbol> {
        let mut method = method?.clone();

        // Never instantiate an instantiation. The key below is built from the method's NAME, and an
        // instantiation's name already carries its arguments — so asking again produces a key that
        // has never been seen, which makes a fresh method, which is asked again. That loop allocates
        // one method per round and never ends.
        while let Some(generic) = method.instantiated_from() {
            method = generic;
        }

        // Dispatch needs no body for an abstract declaration, but a generic method's call site keeps
        // its method arguments so the receiver's implementation is instantiated with those too.
        let modifiers = method.modifiers();
        let in_interface =
            matches!(method.container(), Some(Symbol::Type(owner)) if owner.aggregate_kind() == AggregateKind::Interface);
        if (modifiers & Modifier::Extern) != Modifier::None
            || (((modifiers & Modifier::Abstract) != Modifier::None || in_interface) && method_arguments.is_empty())
        {
            return Some(method);
        }

        // What this call's parameters stand for: the receiver's, then the method's own. Collected in
        // DECLARATION order, because the key is built from them and one that depended on hash order
        // would name the same instantiation differently from one run to the next.
        let mut ordered: Vec<(TypeParameterSymbol, ASLType)> = Vec::new();

        let error = self.types.error();
        let concrete_receiver = self.concrete(receiver.unwrap_or(&error));
        let receiver: Option<ASLType> =
            Binder::owner_of_member_in(&Symbol::Method(method.clone()), Some(&concrete_receiver), &self.types);
        if let Some(aggregate) = receiver.as_ref().and_then(|r| r.as_aggregate()) {
            let definition = aggregate.definition();
            let parameters = definition.type_parameters();
            for (parameter, argument) in parameters.iter().zip(aggregate.type_arguments()) {
                ordered.push((parameter.clone(), self.concrete(argument)));
            }
        }

        for (parameter, argument) in method.type_parameters().iter().zip(method_arguments) {
            if !argument.is_error() {
                ordered.push((parameter.clone(), self.concrete(argument)));
            }
        }

        if ordered.is_empty() {
            return Some(method);
        }

        let mut suffix = method.name().to_string();
        for (_, argument) in &ordered {
            suffix.push('<');
            suffix.push_str(&argument.to_string());
            suffix.push('>');
        }

        // The arity is part of the key. A property's get and set share a name, and so do an indexer's
        // — so keying by name alone makes the setter reuse the getter's instantiation and call it
        // with one argument too many.
        // And so are the parameter types: `Sum(Func<T, int>)` and `Sum(Func<T, long>)` share both
        let key = format!(
            "{}|{}|{}|{}{}",
            method.qualified_name(),
            suffix,
            method.parameters_ref().len(),
            method.signature(),
            if method.is_property_set() || method.is_indexer_set() { "=" } else { "" }
        );

        // Only this very generic's: a script's own generic (its module's) has the same name as another live script's
        // of the same module, and that one's instantiation has no body here
        let mut substitution: HashMap<TypeParameterSymbol, ASLType> = HashMap::new();
        for (parameter, argument) in &ordered {
            substitution.insert(parameter.clone(), argument.clone());
        }

        let instantiations = self.compilation.instantiations();
        let made = instantiations.methods.borrow().get(&key).cloned();
        if let Some((made_instantiated, made_generic, made_substitution)) = made {
            if made_generic == method
                && substitution.iter().all(|(parameter, argument)| made_substitution.get(parameter).is_some_and(|had| same_type(had, argument)))
            {
                if self.compilation.body_of(&made_generic).is_some() && self.queued_here.insert(made_instantiated.clone()) {
                    self.pending.push(PendingInstantiation::new(made_instantiated.clone(), made_generic, made_substitution));
                }

                return Some(made_instantiated);
            }
        }

        let instantiated = MethodSymbol::new(method.kind(), suffix);
        instantiated.set_container(method.container());
        instantiated.set_modifiers(method.modifiers());
        instantiated.set_span(method.span());
        instantiated.set_file(method.file());
        instantiated.set_attributes(method.attributes());
        instantiated.set_intrinsic(method.intrinsic());
        instantiated.set_is_instantiation(true);
        instantiated.set_instantiated_from(Some(method.clone()));
        instantiated.set_type_arguments(method_arguments.iter().map(|a| self.concrete(a)).collect());
        instantiated.set_is_property_get(method.is_property_get());
        instantiated.set_is_property_set(method.is_property_set());
        instantiated.set_is_indexer(method.is_indexer());
        instantiated.set_is_indexer_set(method.is_indexer_set());
        instantiated.set_is_compound_operator(method.is_compound_operator());
        instantiated.set_operator(method.operator());

        // The generic's OWN parameter and return symbols, not copies. The bound body names those
        // symbols, so a clone would leave every reference to a parameter pointing at something
        // nothing fills. The types still come out concrete, because the generator substitutes
        // whenever it asks for a bytecode type.
        instantiated.set_return_type(method.return_type());
        instantiated.set_parameters(method.parameters());
        instantiated.set_type_parameters(method.type_parameters());
        instantiated.set_body(method.body());

        instantiations
            .methods
            .borrow_mut()
            .insert(key, (instantiated.clone(), method.clone(), substitution.clone()));

        if let Some(Symbol::Type(_)) = method.container() {
            // To the type at THESE arguments, which is where a dispatch on an object of that type
            // looks. Not to the generic itself: its members are what every script compiled over the
            // same library binds against, and an instantiation one script made would be an overload
            // the next one's calls find ambiguous.
            if let Some(closed) = self.instantiated_type(receiver.as_ref()) {
                if closed.instantiated_from().is_some() {
                    closed.share_member(Symbol::Method(instantiated.clone()));
                }
            }
        }

        if self.compilation.body_of(&method).is_some() && self.queued_here.insert(instantiated.clone()) {
            self.pending.push(PendingInstantiation::new(instantiated.clone(), method, substitution));
        }

        Some(instantiated)
    }

    /// The storage one static field has for one closed type.
    ///
    /// A static belongs to a **closed** type: `Counter<int>` and
    /// `Counter<string>` are two types and count two things, so the storage is per
    /// instantiation exactly as the bodies are. Sharing one slot makes every `Counter` the same
    /// counter.
    pub(crate) fn instantiated_field(&mut self, field: Option<&FieldSymbol>, receiver: Option<&ASLType>) -> Option<FieldSymbol> {
        let field = field?;
        let owner = match field.container() {
            Some(Symbol::Type(owner)) if field.is_static() && !owner.type_parameters().is_empty() => owner,
            _ => return Some(field.clone()),
        };

        let mut arguments: Vec<ASLType> = Vec::new();
        let error = self.types.error();
        if let Some(aggregate) = self.concrete(receiver.unwrap_or(&error)).as_aggregate() {
            for argument in aggregate.type_arguments() {
                arguments.push(self.concrete(argument));
            }
        }

        // Written from inside the type's own body, where the receiver is the open type: the arguments
        // are whatever this instantiation is being generated for.
        let owner_parameters = owner.type_parameters();
        if arguments.len() != owner_parameters.len() {
            arguments.clear();
            let substitution = self.substitution.borrow();
            for parameter in &owner_parameters {
                let Some(argument) = substitution.get(parameter) else {
                    return Some(field.clone());
                };

                arguments.push(argument.clone());
            }
        }

        // The generic's static initialiser, made for these arguments and run when the module starts: a static of
        // `Box<string>` holds what its declaration says, not its zero
        if let Some(initializer) = self.compilation.static_initializer_for(&owner) {
            let closed: ASLType = self.types.aggregate(&owner, &arguments).into();
            if let Some(made) = self.instantiated(Some(&initializer), Some(&closed), &[]) {
                if !self.module.generic_static_initializers.contains(&made) {
                    self.module.generic_static_initializers.push(made);
                }
            }
        }

        let mut suffix = field.name().to_string();
        for argument in &arguments {
            suffix.push('<');
            suffix.push_str(&argument.to_string());
            suffix.push('>');
        }

        let key = format!("{}|{}", field.qualified_name(), suffix);
        let instantiations = self.compilation.instantiations();
        if let Some(existing) = instantiations.statics.borrow().get(&key) {
            return Some(existing.clone());
        }

        let instantiated = FieldSymbol::new(suffix, self.concrete(&field.r#type()));
        instantiated.set_container(Some(Symbol::Type(owner.clone())));
        instantiated.set_modifiers(field.modifiers());
        instantiated.set_span(field.span());
        instantiated.set_file(field.file());

        owner.members_mut().push(Symbol::Field(instantiated.clone()));
        instantiations.statics.borrow_mut().insert(key, instantiated.clone());
        Some(instantiated)
    }
}

/// Whether two types are the same type: written alike and made of the very same declarations (two scripts' own
/// `Point`s are written alike and are two types; an array or nullable type may be made twice and is one).
fn same_type(a: &ASLType, b: &ASLType) -> bool {
    if a == b {
        return true;
    }

    match (a.data(), b.data()) {
        (ASLTypeData::Aggregate { definition: x, type_arguments: xa, .. }, ASLTypeData::Aggregate { definition: y, type_arguments: ya, .. }) => {
            x == y && same_types(xa, ya)
        }
        // Open (a whole library's bodies generated as written): a parameter is the one of its name
        (ASLTypeData::TypeParameter { symbol: x }, ASLTypeData::TypeParameter { symbol: y }) => x.name() == y.name(),
        (ASLTypeData::Array { element: x, items: xi, rank: xr }, ASLTypeData::Array { element: y, items: yi, rank: yr }) => {
            xr == yr
                && same_type(x, y)
                && match (xi, yi) {
                    (None, None) => true,
                    (Some(xi), Some(yi)) => same_types(xi, yi),
                    _ => false,
                }
        }
        (ASLTypeData::Nullable { element: x }, ASLTypeData::Nullable { element: y }) => same_type(x, y),
        (ASLTypeData::Literal { base: xb, text: xt, .. }, ASLTypeData::Literal { base: yb, text: yt, .. }) => xt == yt && same_type(xb, yb),
        (ASLTypeData::Union { members: x, .. }, ASLTypeData::Union { members: y, .. }) => same_types(x, y),
        (ASLTypeData::Record { key: xk, value: xv }, ASLTypeData::Record { key: yk, value: yv }) => same_type(xk, yk) && same_type(xv, yv),
        (ASLTypeData::Primitive { .. }, ASLTypeData::Primitive { .. }) => a.to_string() == b.to_string(),
        _ => false,
    }
}

fn same_types(a: &[ASLType], b: &[ASLType]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_type(x, y))
}
