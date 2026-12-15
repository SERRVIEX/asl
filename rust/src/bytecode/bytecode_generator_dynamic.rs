use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::bytecode_generator::BytecodeGenerator;
use crate::semantics::binder::Binder;
use crate::semantics::bound_tree::{BoundBlock, BoundDelegateCreation, BoundLiteral, BoundReturn, BoundStatement};
use crate::semantics::builtins::Builtins;
use crate::semantics::net_map::NetSet;
use crate::semantics::compilation::{Compilation, ParsedFile};
use crate::semantics::r#type::{ASLType, AggregateType};
use crate::semantics::symbol::{
    AggregateKind, MethodSymbol, ParameterSymbol, Symbol, SymbolKind, TypeParameterSymbol, TypeSymbol,
};
use crate::syntax::node::{Modifier, ParameterMode};

// A name looked up through `$get$`/`$set$`, without them
fn bare_name(name: &str) -> &str {
    if name.starts_with("$get$") || name.starts_with("$set$") {
        &name[5..]
    } else {
        name
    }
}

/// Entries between boxed dynamic calls and ordinary typed frames.
impl<'a> BytecodeGenerator<'a> {
    pub(crate) fn dynamic_group(&mut self, creation: &BoundDelegateCreation) -> MethodSymbol {
        let named = creation.method();
        let group = MethodSymbol::new(SymbolKind::Method, format!("$group${}", self.dynamic_groups.len()));
        group.set_container(named.container());
        group.set_modifiers(Modifier(named.modifiers().0 & !Modifier::Extern.0));
        group.set_return_type(self.types.any());

        let mut methods: Vec<(MethodSymbol, ASLType)> = Vec::new();
        for method in creation.candidates() {
            let owner: ASLType = match creation.receiver() {
                Some(receiver) => receiver.r#type(),
                None => match method.container() {
                    Some(Symbol::Type(r#type)) => self.types.self_type(&r#type).into(),
                    _ => self.types.any(),
                },
            };
            let concrete = self.concrete(&owner);
            methods.push((method, concrete));
        }

        self.dynamic_groups.insert(group.clone(), methods);

        let null = BoundLiteral::new();
        null.set_type(self.types.any());
        null.set_is_null(true);
        let returned = BoundReturn::new();
        returned.set_value(Some(null.into()));
        let body = BoundBlock::new();
        body.set_statements(vec![BoundStatement::from(returned)]);
        self.extern_value_bodies.insert(group.clone(), body);
        group
    }

    fn dynamic_binder(&self, method: &MethodSymbol) -> Binder {
        let in_file = |source: &Compilation| -> Option<ParsedFile> {
            let wanted = method.file()?;
            source.files().iter().find(|f| Rc::ptr_eq(&f.file(), &wanted)).cloned()
        };

        let mut source = self.compilation.clone();
        while in_file(&source).is_none() {
            let Some(library) = source.library() else {
                break;
            };

            source = library;
        }

        let file = in_file(&source).unwrap_or_else(|| self.compilation.files()[0].clone());
        Binder::new(
            self.compilation.clone(),
            file,
            method.container().and_then(|c| c.as_type().cloned()),
            Some(method.clone()),
        )
    }

    pub(crate) fn dynamic_entry(&mut self, method: &MethodSymbol, owner: &ASLType) -> MethodSymbol {
        let key = (method.clone(), owner.clone());
        let receiver = owner.clone();
        if let Some(known) = self.dynamic_entries.get(&key) {
            return known.clone();
        }

        let mut owner = owner.clone();
        if !method.is_instantiation() {
            if let Some(declared) = owner.as_aggregate() {
                let container = method.container();
                let mut at: Option<AggregateType> = Some(declared);
                while let Some(level) = at {
                    if matches!(&container, Some(Symbol::Type(c)) if *c == level.definition()) {
                        owner = level.into();
                        break;
                    }

                    at = level
                        .definition()
                        .base_type()
                        .and_then(|parent| self.types.substitute(&parent, level.type_arguments()).as_aggregate());
                }
            }
        }

        let mut substitution: HashMap<TypeParameterSymbol, ASLType> = HashMap::new();
        if method.is_instantiation() {
            let instantiations = self.compilation.instantiations();
            for (instantiated, _, made) in instantiations.methods.borrow().values() {
                if instantiated == method {
                    for (parameter, argument) in made {
                        substitution.insert(parameter.clone(), argument.clone());
                    }

                    break;
                }
            }
        } else if let Some(aggregate) = owner.as_aggregate() {
            let parameters = aggregate.definition().type_parameters();
            let arguments = aggregate.type_arguments();
            let mut i = 0;
            while i < parameters.len() && i < arguments.len() {
                substitution.insert(parameters[i].clone(), arguments[i].clone());
                i += 1;
            }
        }

        for parameter in method.type_parameters() {
            substitution.entry(parameter).or_insert_with(|| self.types.any());
        }

        let owner = self.types.substitute_method(&owner, &substitution);
        let entry = MethodSymbol::new(SymbolKind::Method, format!("$dynamic${}", self.dynamic_entries.len()));
        entry.set_container(method.container());
        entry.set_modifiers(Modifier::Internal | Modifier::Static);
        entry.set_return_type(self.types.any());
        entry.set_file(method.file());

        let any = self.types.any();
        let receiver_parameter = ParameterSymbol::new("receiver", any.clone(), 0);
        receiver_parameter.set_container(Some(Symbol::Method(entry.clone())));
        let arguments_parameter = ParameterSymbol::new("arguments", self.types.array(&any, 1).into(), 1);
        arguments_parameter.set_container(Some(Symbol::Method(entry.clone())));
        entry.set_parameters(vec![receiver_parameter, arguments_parameter]);
        self.dynamic_entries.insert(key, entry.clone());

        let parameters: Vec<ParameterSymbol> = method
            .parameters()
            .iter()
            .map(|p| {
                let made = ParameterSymbol::new(
                    p.name().to_string(),
                    self.types.substitute_method(&p.r#type(), &substitution),
                    p.ordinal(),
                );
                made.set_default_value(p.default_value());
                made.set_is_varargs(p.is_varargs());
                made
            })
            .collect();
        self.module.dynamic_parameters.insert(entry.clone(), parameters);

        let receiver_type = self.types.substitute_method(&receiver, &substitution);
        let body = self.dynamic_binder(method).dynamic_entry(method, &owner, &receiver_type, &entry, &substitution);
        self.extern_value_bodies.insert(entry.clone(), body);
        entry
    }

    pub(crate) fn dynamic_delegate(&mut self, r#type: &ASLType) -> MethodSymbol {
        if let Some(known) = self.dynamic_delegates.get(r#type) {
            return known.clone();
        }

        let aggregate = r#type.as_aggregate().expect("a delegate type");
        let invoke: MethodSymbol = aggregate
            .definition()
            .members_ref()
            .iter()
            .filter_map(|m| m.as_method().cloned())
            .find(|m| m.name() == "invoke")
            .expect("a delegate's invoke");
        let entry = MethodSymbol::new(SymbolKind::Method, format!("$invoke${}", self.dynamic_delegates.len()));
        entry.set_container(self.compilation.built_in_types().get(Builtins::ROOT_NAME).cloned().map(Symbol::Type));
        entry.set_modifiers(Modifier::Internal);
        entry.set_return_type(self.types.substitute(&invoke.return_type(), aggregate.type_arguments()));

        let parameters: Vec<ParameterSymbol> = invoke
            .parameters()
            .iter()
            .map(|p| {
                let made = ParameterSymbol::new(
                    p.name().to_string(),
                    self.types.substitute(&p.r#type(), aggregate.type_arguments()),
                    p.ordinal(),
                );
                made.set_container(Some(Symbol::Method(entry.clone())));
                made.set_default_value(p.default_value());
                made.set_is_varargs(p.is_varargs());
                made
            })
            .collect();
        entry.set_parameters(parameters);
        self.dynamic_delegates.insert(r#type.clone(), entry.clone());
        self.module.dynamic_delegates.insert(entry.clone());
        let body = self.dynamic_binder(&entry).dynamic_delegate(&entry);
        self.extern_value_bodies.insert(entry.clone(), body);
        entry
    }

    fn member_names(&mut self, r#type: &TypeSymbol) -> Rc<NetSet<String>> {
        if let Some(names) = self.member_names.get(r#type) {
            return names.clone();
        }

        let mut names: NetSet<String> = NetSet::new();
        let mut pending: Vec<TypeSymbol> = Vec::new();
        let mut seen: HashSet<TypeSymbol> = HashSet::new();
        pending.push(r#type.clone());
        while let Some(at) = pending.pop() {
            if !seen.insert(at.clone()) {
                continue;
            }

            for member in at.members_ref().iter() {
                names.insert(member.name().to_string());
            }

            if let Some(from) = at.instantiated_from() {
                pending.push(from);
            }

            if let Some(base_type) = at.base_type().and_then(|b| b.as_aggregate()) {
                pending.push(base_type.definition());
            }

            if let Some(base_symbol) = at.base_symbol() {
                pending.push(base_symbol);
            }

            for implemented in at.interfaces() {
                if let Some(face) = implemented.as_aggregate() {
                    pending.push(face.definition());
                }
            }
        }

        let names = Rc::new(names);
        self.member_names.insert(r#type.clone(), names.clone());
        names
    }

    // What C#'s iterator `DynamicMethods` yields, made in one go
    pub(crate) fn dynamic_methods(&mut self) -> Vec<MethodSymbol> {
        let mut yielded: Vec<MethodSymbol> = Vec::new();
        if self.dynamic_names.is_empty() && !self.dynamic_indices {
            return yielded;
        }

        // The types a name may be looked up on: every one with a body or declared, the built-ins, the instantiations
        // this program made or reused (not every one the shared library holds), and those the instructions name. Each pass adds only the new ones (the functions' instructions read once).
        let known = self.dynamic_types.len();
        let mut seen_now: Vec<TypeSymbol> = Vec::new();
        for method in self.compilation.bodies().keys() {
            if let Some(Symbol::Type(owner)) = method.container() {
                seen_now.push(owner);
            }
        }

        for module in self.compilation.modules().values() {
            seen_now.extend(module.types());
        }

        // In the table's order (the C# dictionary's): what is looked up first is made first
        for builtin in Builtins::table() {
            if let Some(r#type) = self.compilation.built_in_types().get(builtin.name) {
                seen_now.push(r#type.clone());
            }
        }
        seen_now.extend(self.instantiated_here.borrow().iter().cloned());
        while self.dynamic_functions_read < self.module.functions.len() {
            let function = self.module.functions[self.dynamic_functions_read].clone();
            for block in function.borrow().blocks.iter() {
                for instruction in block.borrow().instructions.iter() {
                    if let Some(aggregate) = instruction.declared_type.as_ref().and_then(|t| t.as_aggregate()) {
                        seen_now.push(aggregate.definition());
                    }
                }
            }

            self.dynamic_functions_read += 1;
        }

        for r#type in seen_now {
            if self.dynamic_type_set.insert(r#type.clone()) {
                self.dynamic_types.push(r#type);
            }
        }

        // The names not yet looked up on the types already seen; every name on a type seen now; the index names on
        // every type once indexing appears
        let mut new_names: Vec<String> = Vec::new();
        for name in &self.dynamic_names {
            if self.dynamic_names_done_set.insert(name.clone()) {
                new_names.push(name.clone());
            }
        }

        let indices_now = self.dynamic_indices && !self.dynamic_indices_done;
        self.dynamic_indices_done |= self.dynamic_indices;
        self.dynamic_names_done.extend(new_names.iter().cloned());

        let mut at = 0;
        while at < self.dynamic_types.len() {
            let r#type = self.dynamic_types[at].clone();
            let fresh = at >= known;
            at += 1;
            if !fresh && new_names.is_empty() && !indices_now {
                continue;
            }

            if !r#type.type_parameters().is_empty() && r#type.instantiated_from().is_none() {
                continue;
            }

            let owner: ASLType = if r#type.name() == Builtins::STRING_NAME && r#type.is_built_in() {
                self.types.string()
            } else if r#type.name() == Builtins::ROOT_NAME && r#type.is_built_in() {
                self.types.any()
            } else {
                match r#type.constructed_self() {
                    Some(constructed) => constructed.into(),
                    None => self.types.aggregate(&r#type, &[]).into(),
                }
            };

            // Only the names a lookup on this type can find: a member of that name on it, its bases or its interfaces
            // (the root's own are left out of every other type below). The rest would find nothing.
            let members = self.member_names(&r#type);
            let mut names: Vec<String> = Vec::new();
            if fresh {
                for member in members.iter() {
                    if self.dynamic_names_done_set.contains(member) {
                        names.push(member.clone());
                    }

                    let get = format!("$get${}", member);
                    if self.dynamic_names_done_set.contains(&get) {
                        names.push(get);
                    }

                    let set = format!("$set${}", member);
                    if self.dynamic_names_done_set.contains(&set) {
                        names.push(set);
                    }
                }
            } else {
                for name in &new_names {
                    if members.contains(bare_name(name)) {
                        names.push(name.clone());
                    }
                }
            }

            if self.dynamic_indices && (fresh || indices_now) {
                names.push("operator[]".to_string());
                names.push("operator[]=".to_string());
                let declaring = r#type.instantiated_from().unwrap_or_else(|| r#type.clone());
                for member in declaring.members_ref().iter() {
                    if let Some(m) = member.as_method() {
                        if m.is_property_get() || m.is_property_set() {
                            names.push(format!("{}{}", if m.is_property_get() { "$get$" } else { "$set$" }, m.name()));
                        }
                    }
                }
            }

            for name in names {
                if !self.dynamic_lookups.insert((r#type.clone(), name.clone())) {
                    continue;
                }

                let looking = MethodSymbol::new(SymbolKind::Method, name.clone());
                looking.set_container(Some(Symbol::Type(r#type.clone())));
                looking.set_file(r#type.file());
                let binder = self.dynamic_binder(&looking);
                let found: Vec<MethodSymbol> = binder
                    .lookup_members(Some(&owner), bare_name(&name))
                    .iter()
                    .filter_map(|s| s.as_method().cloned())
                    .collect();
                for method in found {
                    if method.is_static()
                        || method.is_instantiation()
                        || (method.kind() != SymbolKind::Method && !method.is_indexer())
                        || method.parameters_ref().iter().any(|p| p.mode() != ParameterMode::Value)
                        || ((method.modifiers() & Modifier::Abstract) != Modifier::None
                            && r#type.aggregate_kind() != AggregateKind::Delegate)
                    {
                        continue;
                    }

                    let wrong_accessor = if name.starts_with("$get$") {
                        !method.is_property_get()
                    } else if name.starts_with("$set$") {
                        !method.is_property_set()
                    } else {
                        method.is_property_get() || method.is_property_set()
                    };
                    if wrong_accessor {
                        continue;
                    }

                    if matches!(method.container(), Some(Symbol::Type(c)) if c.is_built_in() && c.name() == Builtins::ROOT_NAME)
                        && r#type.name() != Builtins::ROOT_NAME
                    {
                        continue;
                    }

                    let entry = self.dynamic_entry(&method, &owner);
                    let entries = self.module.dynamic_methods.get_or_insert_with((r#type.clone(), name.clone()), Vec::new);
                    if !entries.contains(&entry) {
                        entries.push(entry.clone());
                    }

                    yielded.push(entry);
                }
            }
        }

        // An array held in an any is asked for what a typed one is (`data.items.map(f)` is System.Arrays's map), a Type
        // for what reflection gives one (`x.getType().getFields()` is System.Types's getFields)
        yielded.extend(self.library_entries("Arrays", "$array$", |first| first.as_array().is_some(), false));
        yielded.extend(self.library_entries(
            "Types",
            "$type$",
            |first| first.as_aggregate().is_some_and(|a| a.definition().is_built_in() && a.definition().name() == Builtins::TYPE_HANDLE_NAME),
            true,
        ));
        yielded
    }

    // The entries of a System class's public statics that take the value they are asked of first (`items.map(f)` is
    // Arrays.map(items, f)), by the names called on an any; kept in the module's types table or its arrays one
    fn library_entries(&mut self, holder: &str, prefix: &str, takes_first: impl Fn(&ASLType) -> bool, types: bool) -> Vec<MethodSymbol> {
        let mut yielded = Vec::new();
        let library: Option<TypeSymbol> =
            self.compilation.modules().get(Builtins::SYSTEM_MODULE).and_then(|system| system.types().into_iter().find(|t| t.name() == holder));
        let Some(library) = library else {
            return yielded;
        };

        let names: Vec<String> = self.dynamic_names.iter().cloned().collect();
        for name in names {
            if !self.dynamic_lookups.insert((library.clone(), format!("{prefix}{name}"))) {
                continue;
            }

            let found: Vec<MethodSymbol> = library.lookup(&name).iter().filter_map(|s| s.as_method().cloned()).collect();
            for method in found {
                let parameters = method.parameters();
                if !method.is_static()
                    || (method.modifiers() & Modifier::Public) == Modifier::None
                    || parameters.is_empty()
                    || !takes_first(&parameters[0].r#type())
                    || parameters.iter().any(|p| p.mode() != ParameterMode::Value)
                {
                    continue;
                }

                let holder_type: ASLType = self.types.aggregate(&library, &[]).into();
                let entry = self.dynamic_entry(&method, &holder_type);
                let into = if types { &mut self.module.dynamic_type_methods } else { &mut self.module.dynamic_array_methods };
                let entries = into.get_or_insert_with(name.clone(), Vec::new);
                if !entries.contains(&entry) {
                    entries.push(entry.clone());
                }

                yielded.push(entry);
            }
        }

        yielded
    }

    /// What a call of the program's reaches by name (not reflection's own calls inside System: compiled from source,
    /// those would make every method of the library reachable).
    pub(crate) fn reached_by_name(called: &MethodSymbol, caller: Option<&MethodSymbol>) -> ByName {
        if Self::is_reflection(caller.and_then(|c| c.container()).as_ref()) || !Self::is_reflection(called.container().as_ref()) {
            return ByName::NONE;
        }

        let owner = called.container().map(|c| c.name().to_string()).unwrap_or_default();
        match (owner.as_str(), called.name()) {
            ("MethodInfo", "invoke") => ByName::METHODS | ByName::STATICS,
            ("Types", "invoke") => ByName::METHODS,
            ("Types", "invokeStatic" | "staticValue" | "setStaticValue") => ByName::STATICS,
            ("FieldInfo" | "PropertyInfo", "getValue" | "setValue") => ByName::STATICS,
            ("Types", "createInstance" | "getClasses" | "getImplementations" | "created" | "classesMade") => ByName::CLASSES,
            _ => ByName::NONE,
        }
    }

    // One of System's reflection classes
    fn is_reflection(symbol: Option<&Symbol>) -> bool {
        match symbol {
            Some(Symbol::Type(r#type)) => {
                matches!(r#type.name(), "Types" | "FieldInfo" | "PropertyInfo" | "MethodInfo")
                    && matches!(r#type.container(), Some(Symbol::Module(module)) if module.name() == Builtins::SYSTEM_MODULE)
            }
            _ => false,
        }
    }

    /// Every class's `$create`: what reflection makes the program's classes with.
    pub(crate) fn creators_by_name(&self) -> Vec<MethodSymbol> {
        self.compilation.bodies().keys().filter(|method| method.name() == Binder::CREATE_FUNCTION && method.is_static()).cloned().collect()
    }

    /// Every public static method and property accessor of the program's types: what reflection may call by name.
    pub(crate) fn statics_by_name(&self) -> Vec<MethodSymbol> {
        self.compilation
            .bodies()
            .keys()
            .filter(|method| {
                method.kind() == SymbolKind::Method
                    && method.is_static()
                    && method.type_parameters().is_empty()
                    && matches!(method.container(), Some(Symbol::Type(owner)) if owner.type_parameters().is_empty())
                    && (method.modifiers() & Modifier::Public) != Modifier::None
                    && !method.name().starts_with('$')
            })
            .cloned()
            .collect()
    }

    /// Every public method of the program's types, callable by its name as a call on an any is.
    pub(crate) fn invokable_by_name(&mut self) {
        if self.invoked_by_name {
            return;
        }

        self.invoked_by_name = true;
        let names: Vec<String> = self
            .compilation
            .bodies()
            .keys()
            .filter(|method| {
                method.kind() == SymbolKind::Method
                    && !method.is_static()
                    && !method.is_property_get()
                    && !method.is_property_set()
                    && (method.modifiers() & Modifier::Public) != Modifier::None
                    && !method.name().starts_with('$')
            })
            .map(|method| method.name().to_string())
            .collect();
        for name in names {
            self.dynamic_names.insert(name);
        }
    }
}

/// What a program reaches by name through reflection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ByName(u8);

impl ByName {
    pub(crate) const NONE: ByName = ByName(0);
    /// Its public instance methods, called on an object (MethodInfo.invoke).
    pub(crate) const METHODS: ByName = ByName(1);
    /// Its public statics: methods invoked, fields and properties read and written.
    pub(crate) const STATICS: ByName = ByName(2);
    /// Its classes, made (Types.createInstance) or listed (Types.getClasses).
    pub(crate) const CLASSES: ByName = ByName(4);

    pub(crate) fn has(self, flag: ByName) -> bool {
        self.0 & flag.0 != 0
    }
}

impl std::ops::BitOr for ByName {
    type Output = ByName;

    fn bitor(self, other: ByName) -> ByName {
        ByName(self.0 | other.0)
    }
}
