//! A compiled program (its compilation and bytecode) to a file's tables.
//!
//! Everything the code names is numbered in the order it is first named, so the same program always makes the same
//! bytes: a symbol of the library (or of the language's built-ins) becomes an import, named so another runtime finds
//! its own; everything else becomes a definition, written out whole. Then the program's own modules and their types
//! (a host may make one by name), the static initialisers, and the tables a dynamic call reads.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use super::file::*;
use super::ordinal;
use super::verifier::ASLXVerifier;
use crate::bytecode::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeModule, BytecodeOperand, OperandKind};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::lexing::token_kind::TokenKind;
use crate::semantics::compilation::Compilation;
use crate::semantics::r#type::{ASLType, ASLTypeData, LiteralValue};
use crate::semantics::symbol::{MethodSymbol, ModuleSymbol, Symbol, SymbolKind, TypeSymbol};
use crate::source::SourceFile;
use crate::syntax::declarations::AttributeSyntax;
use crate::syntax::expressions::Expression;
use crate::syntax::node::{Modifier, TypeSyntax};

pub(crate) struct ASLXBuilder<'a> {
    compilation: Compilation,
    library: Option<Compilation>,
    module: &'a BytecodeModule,
    strip: bool,

    imports: HashMap<Symbol, i32>,
    import_order: Vec<Symbol>,
    definitions: HashMap<Symbol, i32>,
    definition_order: Vec<Symbol>,
    is_import: HashMap<Symbol, bool>,
    types: HashMap<ASLType, i32>,
    type_order: Vec<ASLType>,
    pending: VecDeque<Symbol>,
    file_numbers: HashMap<String, i32>,
    library_files: Vec<String>,
    own: HashSet<String>,
    files: Vec<String>,
    api_files: Vec<String>,
}

impl<'a> ASLXBuilder<'a> {
    pub fn new(compilation: &Compilation, module: &'a BytecodeModule, files: &[String], api_files: &[String], strip: bool) -> ASLXBuilder<'a> {
        let mut file_numbers = HashMap::new();
        for (i, file) in files.iter().enumerate() {
            file_numbers.entry(file.clone()).or_insert(i as i32 + 1);
        }

        for (i, file) in api_files.iter().enumerate() {
            file_numbers.entry(file.clone()).or_insert((files.len() + i) as i32 + 1);
        }

        ASLXBuilder {
            compilation: compilation.clone(),
            library: compilation.library(),
            module,
            strip,
            imports: HashMap::new(),
            import_order: Vec::new(),
            definitions: HashMap::new(),
            definition_order: Vec::new(),
            is_import: HashMap::new(),
            types: HashMap::new(),
            type_order: Vec::new(),
            pending: VecDeque::new(),
            file_numbers,
            library_files: Vec::new(),
            own: files.iter().cloned().collect(),
            files: files.to_vec(),
            api_files: api_files.to_vec(),
        }
    }

    /// The file's tables.
    pub fn build(mut self, source_hash: [u8; 32]) -> ASLXFile {
        let module = self.module;
        let functions: Vec<std::cell::Ref<'_, BytecodeFunction>> = module.functions.iter().map(|f| f.borrow()).collect();

        // Everything the code names, in its order
        for function in &functions {
            self.sym(function.symbol().map(Symbol::from));
            self.bc(&function.return_type);
            for parameter in &function.parameter_types {
                self.bc(parameter);
            }

            for block in &function.blocks {
                let block = block.borrow();
                for ip in &block.instructions {
                    self.bc(&ip.r#type);
                    self.bc(&ip.second_type);
                    if let Some(declared) = &ip.declared_type {
                        self.r#type(Some(declared));
                    }

                    self.sym(ip.symbol.clone());
                    for operand in &ip.operands {
                        if operand.kind() == OperandKind::Symbol {
                            self.sym(operand.symbol());
                        }
                    }
                }
            }
        }

        self.drain();

        // The program's own modules and every type they declare, whether or not code names it (a host makes one by name)
        let mut modules: Vec<ModuleSymbol> = self.compilation.modules().values().cloned().collect();
        modules.sort_by(|a, b| ordinal(a.name(), b.name()));
        for own_module in &modules {
            if self.is_import(&Symbol::Module(own_module.clone())) {
                continue;
            }

            for r#type in own_module.types() {
                if r#type.file().is_some_and(|file| self.own.contains(file.name())) {
                    self.sym(Some(Symbol::Type(r#type)));
                }
            }
        }

        self.drain();

        let function_symbols: HashSet<MethodSymbol> = functions.iter().filter_map(|f| f.symbol().cloned()).collect();
        let statics: Vec<MethodSymbol> =
            self.compilation.static_initializers().into_iter().filter(|m| function_symbols.contains(m)).collect();
        for method in &statics {
            self.sym(Some(Symbol::Method(method.clone())));
        }

        for method in &module.generic_static_initializers {
            self.sym(Some(Symbol::Method(method.clone())));
        }

        // The dynamic tables, in an order of their own (their dictionaries' is not one): by name
        let mut bases: Vec<&TypeSymbol> = module.constructed_bases.iter().collect();
        bases.sort_by_cached_key(|t| Canonical(canonical(&Symbol::Type((*t).clone()))));
        for r#type in bases {
            self.sym(Some(Symbol::Type(r#type.clone())));
        }

        let mut delegates: Vec<&MethodSymbol> = module.dynamic_delegates.iter().collect();
        delegates.sort_by_cached_key(|m| Canonical(canonical(&Symbol::Method((*m).clone()))));
        for method in delegates {
            self.sym(Some(Symbol::Method(method.clone())));
        }

        let mut parameters: Vec<_> = module.dynamic_parameters.iter().collect();
        parameters.sort_by_cached_key(|e| Canonical(canonical(&Symbol::Method(e.0.clone()))));
        for (method, list) in parameters {
            self.sym(Some(Symbol::Method(method.clone())));
            for parameter in list {
                self.sym(Some(Symbol::Parameter(parameter.clone())));
            }
        }

        let mut dynamic_functions: Vec<_> = module.dynamic_functions.iter().collect();
        dynamic_functions.sort_by_cached_key(|e| Canonical(canonical(&Symbol::Method(e.0.clone()))));
        for (method, list) in dynamic_functions {
            self.sym(Some(Symbol::Method(method.clone())));
            for overload in list {
                self.sym(Some(Symbol::Method(overload.clone())));
            }
        }

        let mut dynamic_methods: Vec<_> = module.dynamic_methods.iter().collect();
        dynamic_methods.sort_by_cached_key(|e| Canonical(canonical(&Symbol::Type(e.0 .0.clone())) + "|" + &e.0 .1));
        for ((r#type, _), list) in dynamic_methods {
            self.sym(Some(Symbol::Type(r#type.clone())));
            for overload in list {
                self.sym(Some(Symbol::Method(overload.clone())));
            }
        }

        let mut array_methods: Vec<_> = module.dynamic_array_methods.iter().collect();
        array_methods.sort_by(|a, b| ordinal(a.0, b.0));
        for (_, list) in array_methods {
            for overload in list {
                self.sym(Some(Symbol::Method(overload.clone())));
            }
        }

        let mut type_methods: Vec<_> = module.dynamic_type_methods.iter().collect();
        type_methods.sort_by(|a, b| ordinal(a.0, b.0));
        for (_, list) in type_methods {
            for overload in list {
                self.sym(Some(Symbol::Method(overload.clone())));
            }
        }

        self.drain();

        let mut file = ASLXFile {
            flags: (if self.strip { ASLXFormat::FLAG_STRIPPED } else { ASLXFormat::FLAG_DEBUG })
                | (if self.library.is_none() { ASLXFormat::FLAG_NO_STANDARD_LIBRARY } else { 0 }),
            source_hash,
            module_name: module.name().to_string(),
            files: self.files.clone(),
            api_files: self.api_files.clone(),
            ..Default::default()
        };

        for t in self.type_order.clone() {
            let made = self.type_ref(&t);
            file.types.push(made);
        }

        for symbol in self.import_order.clone() {
            let made = self.import(&symbol);
            file.imports.push(made);
        }

        for symbol in self.definition_order.clone() {
            let made = self.definition(&symbol);
            file.definitions.push(made);
        }

        // The natives: every extern method of the symbol space, in its order
        let count = self.import_order.len() + self.definition_order.len();
        for i in 0..count {
            let symbol =
                if i < self.import_order.len() { &self.import_order[i] } else { &self.definition_order[i - self.import_order.len()] };
            if let Symbol::Method(method) = symbol {
                if (method.modifiers() & Modifier::Extern) != Modifier::None {
                    file.natives.push(ASLXNative {
                        symbol: i as i32,
                        name: method.qualified_name(),
                        signature: native_signature(method),
                    });
                }
            }
        }

        for function in &functions {
            let made = self.function(function);
            file.functions.push(made);
        }

        if !self.strip {
            let mut debug = Vec::with_capacity(functions.len());
            for function in &functions {
                debug.push(self.debug(function));
            }

            file.debug = Some(debug);
        }

        for (index, function) in functions.iter().enumerate() {
            let Some(symbol) = function.symbol() else { continue };
            let Some(source) = symbol.file() else { continue };
            if !self.own.contains(source.name()) {
                continue;
            }

            if symbol.is_script_body() {
                file.exports.push(ASLXExport { function: index as i32, kind: ASLXExport::SCRIPT_BODY, name: function.name().to_string() });
            } else if !symbol.is_instantiation()
                && ((symbol.modifiers() & Modifier::Public) != Modifier::None
                    || matches!(symbol.container(), Some(Symbol::Type(holder)) if Compilation::is_loose_holder(&holder)))
            {
                file.exports.push(ASLXExport { function: index as i32, kind: ASLXExport::PUBLIC, name: function.name().to_string() });
            }
        }

        file.static_initializers = statics.iter().map(|m| self.index(&Symbol::Method(m.clone()))).collect();
        file.generic_static_initializers =
            module.generic_static_initializers.iter().map(|m| self.index(&Symbol::Method(m.clone()))).collect();

        file.constructed_bases = sorted(module.constructed_bases.iter().map(|t| self.index(&Symbol::Type(t.clone()))).collect());
        file.dynamic_delegates = sorted(module.dynamic_delegates.iter().map(|m| self.index(&Symbol::Method(m.clone()))).collect());
        let mut dynamic_parameters: Vec<(i32, Vec<i32>)> = module
            .dynamic_parameters
            .iter()
            .map(|(m, ps)| {
                (self.index(&Symbol::Method(m.clone())), ps.iter().map(|p| self.index(&Symbol::Parameter(p.clone()))).collect())
            })
            .collect();
        dynamic_parameters.sort_by_key(|e| e.0);
        file.dynamic_parameters = dynamic_parameters;
        let mut dynamic_functions: Vec<(i32, Vec<i32>)> = module
            .dynamic_functions
            .iter()
            .map(|(m, os)| (self.index(&Symbol::Method(m.clone())), os.iter().map(|o| self.index(&Symbol::Method(o.clone()))).collect()))
            .collect();
        dynamic_functions.sort_by_key(|e| e.0);
        file.dynamic_functions = dynamic_functions;
        let mut dynamic_methods: Vec<(i32, String, Vec<i32>)> = module
            .dynamic_methods
            .iter()
            .map(|((t, name), os)| {
                (
                    self.index(&Symbol::Type(t.clone())),
                    name.clone(),
                    os.iter().map(|o| self.index(&Symbol::Method(o.clone()))).collect(),
                )
            })
            .collect();
        dynamic_methods.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| ordinal(&a.1, &b.1)));
        file.dynamic_methods = dynamic_methods;
        let mut array_methods: Vec<(String, Vec<i32>)> = module
            .dynamic_array_methods
            .iter()
            .map(|(name, os)| (name.clone(), os.iter().map(|o| self.index(&Symbol::Method(o.clone()))).collect()))
            .collect();
        array_methods.sort_by(|a, b| ordinal(&a.0, &b.0));
        file.dynamic_array_methods = array_methods;
        let mut type_methods: Vec<(String, Vec<i32>)> = module
            .dynamic_type_methods
            .iter()
            .map(|(name, os)| (name.clone(), os.iter().map(|o| self.index(&Symbol::Method(o.clone()))).collect()))
            .collect();
        type_methods.sort_by(|a, b| ordinal(&a.0, &b.0));
        file.dynamic_type_methods = type_methods;
        file.static_sites = module.static_site_count();
        file.library_files = self.library_files.clone();
        file.budget = ASLXVerifier::budget_of(&file);
        file
    }

    fn index(&self, symbol: &Symbol) -> i32 {
        if let Some(import) = self.imports.get(symbol) {
            return *import;
        }

        match self.definitions.get(symbol) {
            Some(definition) => self.import_order.len() as i32 + *definition,
            None => panic!("{} was never numbered", symbol),
        }
    }

    fn type_index(&self, r#type: &ASLType) -> i32 {
        match self.types.get(r#type) {
            Some(index) => *index,
            None => panic!("the type {} was never numbered", r#type),
        }
    }

    fn optional_type(&self, r#type: Option<&ASLType>) -> i32 {
        r#type.map(|t| self.type_index(t)).unwrap_or(-1)
    }

    fn drain(&mut self) {
        while let Some(symbol) = self.pending.pop_front() {
            self.references(&symbol);
        }
    }

    // A symbol the file names: an import (its parents first, so a parent's number is always lower) or a definition,
    // whose own references are followed later
    fn sym(&mut self, symbol: Option<Symbol>) {
        let Some(symbol) = symbol else { return };
        if self.imports.contains_key(&symbol) || self.definitions.contains_key(&symbol) {
            return;
        }

        if let Symbol::Local(local) = &symbol {
            panic!("the bytecode names a local, {}, which a file cannot hold", local.name());
        }

        if self.is_import(&symbol) {
            self.sym(import_parent(&symbol));
            if self.imports.contains_key(&symbol) {
                return;
            }

            self.imports.insert(symbol.clone(), self.import_order.len() as i32);
            self.import_order.push(symbol);
            return;
        }

        self.definitions.insert(symbol.clone(), self.definition_order.len() as i32);
        self.definition_order.push(symbol.clone());
        self.pending.push_back(symbol);
    }

    fn bc(&mut self, r#type: &BytecodeType) {
        if let Some(aggregate) = &r#type.aggregate {
            self.sym(Some(Symbol::Type(aggregate.clone())));
        }
    }

    fn r#type(&mut self, r#type: Option<&ASLType>) {
        let Some(t) = r#type else { return };
        if self.types.contains_key(t) {
            return;
        }

        match t.data() {
            ASLTypeData::Aggregate { definition, type_arguments, .. } => {
                self.sym(Some(Symbol::Type(definition.clone())));
                for argument in type_arguments {
                    self.r#type(Some(argument));
                }
            }
            ASLTypeData::TypeParameter { symbol } => self.sym(Some(Symbol::TypeParameter(symbol.clone()))),
            ASLTypeData::Array { element, items, .. } => match items {
                Some(items) => {
                    for item in items {
                        self.r#type(Some(item));
                    }
                }
                None => self.r#type(Some(element)),
            },
            ASLTypeData::Nullable { element } => self.r#type(Some(element)),
            ASLTypeData::Literal { base, .. } => self.r#type(Some(base)),
            ASLTypeData::Union { members, .. } => {
                for member in members {
                    self.r#type(Some(member));
                }
            }
            ASLTypeData::Record { key, value } => {
                self.r#type(Some(key));
                self.r#type(Some(value));
            }
            ASLTypeData::Primitive { .. } => {}
        }

        if self.types.contains_key(t) {
            return;
        }

        self.types.insert(t.clone(), self.type_order.len() as i32);
        self.type_order.push(t.clone());
    }

    // What a definition names besides itself, in the order its record is written
    fn references(&mut self, symbol: &Symbol) {
        self.sym(symbol.container());
        match symbol {
            Symbol::Type(r#type) => {
                self.sym(r#type.instantiated_from().map(Symbol::Type));
                for argument in r#type.type_arguments() {
                    self.r#type(Some(&argument));
                }

                for parameter in r#type.type_parameters() {
                    self.sym(Some(Symbol::TypeParameter(parameter)));
                }

                let constructed: Option<ASLType> = r#type.constructed_self().map(|c| c.as_type().clone());
                self.r#type(constructed.as_ref());
                self.r#type(r#type.base_type().as_ref());
                for face in r#type.interfaces() {
                    self.r#type(Some(&face));
                }

                self.r#type(r#type.backing_type().as_ref());
                let instantiated = r#type.instantiated_from().is_some();
                let members: Vec<Symbol> = r#type.members_ref().clone();
                for member in members {
                    if instantiated && is_artifact(&member) {
                        continue;
                    }

                    self.sym(Some(member));
                }
            }
            Symbol::TypeParameter(parameter) => {
                self.r#type(parameter.base_constraint().as_ref());
                for face in parameter.interface_constraints() {
                    self.r#type(Some(&face));
                }
            }
            Symbol::Field(field) => self.r#type(Some(&field.r#type())),
            Symbol::Parameter(parameter) => {
                self.r#type(Some(&parameter.r#type()));
                self.r#type(parameter.group_props().as_ref());
            }
            Symbol::Method(method) => {
                self.sym(method.instantiated_from().map(Symbol::Method));
                for argument in method.type_arguments() {
                    self.r#type(Some(&argument));
                }

                for parameter in method.type_parameters() {
                    self.sym(Some(Symbol::TypeParameter(parameter)));
                }

                for parameter in method.parameters() {
                    self.sym(Some(Symbol::Parameter(parameter)));
                }

                self.r#type(Some(&method.return_type()));
            }
            _ => {}
        }
    }

    // Whether the library declares this very symbol under its name (with no library: whether it is a built-in's)
    fn is_import(&mut self, symbol: &Symbol) -> bool {
        if let Some(known) = self.is_import.get(symbol) {
            return *known;
        }

        self.is_import.insert(symbol.clone(), false);
        let import = match symbol {
            Symbol::Module(module) => match &self.library {
                Some(library) => library.modules().get(module.name()).is_some_and(|shared| shared == module),
                None => false,
            },
            Symbol::Type(r#type) => {
                r#type.instantiated_from().is_none()
                    && match r#type.container() {
                        Some(Symbol::Module(module)) => {
                            let imported =
                                if self.library.is_some() { self.is_import(&Symbol::Module(module.clone())) } else { r#type.is_built_in() };
                            imported && module.find(r#type.name(), r#type.own_arity()).is_some_and(|found| &found == r#type)
                        }
                        Some(Symbol::Type(owner)) => {
                            self.is_import(&Symbol::Type(owner.clone()))
                                && nested_type(&owner, r#type.name(), r#type.own_arity()).is_some_and(|found| &found == r#type)
                        }
                        _ => false,
                    }
            }
            Symbol::Field(field) => {
                !is_artifact(symbol)
                    && match field.container() {
                        Some(Symbol::Type(owner)) => {
                            self.is_import(&Symbol::Type(owner.clone()))
                                && owner
                                    .members_ref()
                                    .iter()
                                    .filter_map(|m| m.as_field())
                                    .find(|f| f.name() == field.name())
                                    .is_some_and(|f| f == field)
                        }
                        _ => false,
                    }
            }
            Symbol::EnumMember(member) => match member.container() {
                Some(Symbol::Type(owner)) => {
                    self.is_import(&Symbol::Type(owner.clone()))
                        && owner
                            .members_ref()
                            .iter()
                            .filter_map(|m| m.as_enum_member())
                            .find(|f| f.name() == member.name())
                            .is_some_and(|f| f == member)
                }
                _ => false,
            },
            Symbol::Method(method) => {
                !method.is_instantiation()
                    && match method.container() {
                        Some(Symbol::Type(owner)) => {
                            self.is_import(&Symbol::Type(owner.clone())) && method_matches_of(&owner, method).contains(method)
                        }
                        _ => false,
                    }
            }
            Symbol::Parameter(parameter) => match parameter.container() {
                Some(Symbol::Method(method)) => {
                    let ordinal = parameter.ordinal();
                    self.is_import(&Symbol::Method(method.clone()))
                        && ordinal >= 0
                        && method.parameters_ref().get(ordinal as usize).is_some_and(|p| p == parameter)
                }
                _ => false,
            },
            Symbol::TypeParameter(parameter) => {
                let ordinal = parameter.ordinal();
                match parameter.container() {
                    Some(Symbol::Type(owner)) => {
                        self.is_import(&Symbol::Type(owner.clone()))
                            && ordinal >= 0
                            && owner.type_parameters().get(ordinal as usize).is_some_and(|p| p == parameter)
                    }
                    Some(Symbol::Method(owner)) => {
                        self.is_import(&Symbol::Method(owner.clone()))
                            && ordinal >= 0
                            && owner.type_parameters().get(ordinal as usize).is_some_and(|p| p == parameter)
                    }
                    _ => false,
                }
            }
            Symbol::Local(_) => false,
        };

        self.is_import.insert(symbol.clone(), import);
        import
    }

    fn import(&mut self, symbol: &Symbol) -> ASLXImport {
        match symbol {
            Symbol::Module(module) => ASLXImport { name: module.name().to_string(), ..ASLXImport::new(ASLXImport::MODULE) },
            Symbol::Type(r#type) => match r#type.container() {
                Some(Symbol::Module(module)) => ASLXImport {
                    module_path: module.name().to_string(),
                    name: r#type.name().to_string(),
                    arity: r#type.own_arity(),
                    ..ASLXImport::new(ASLXImport::TYPE)
                },
                container => ASLXImport {
                    parent: self.index(&container.expect("a nested type is in a type")),
                    name: r#type.name().to_string(),
                    arity: r#type.own_arity(),
                    ..ASLXImport::new(ASLXImport::NESTED_TYPE)
                },
            },
            Symbol::Field(field) => ASLXImport {
                parent: self.index(&field.container().expect("a field is in a type")),
                name: field.name().to_string(),
                ..ASLXImport::new(ASLXImport::FIELD)
            },
            Symbol::EnumMember(member) => ASLXImport {
                parent: self.index(&member.container().expect("an enum member is in a type")),
                name: member.name().to_string(),
                ..ASLXImport::new(ASLXImport::ENUM_MEMBER)
            },
            Symbol::Method(method) => {
                let container = method.container().expect("a method is in a type");
                let owner = container.as_type().expect("a method is in a type").clone();
                ASLXImport {
                    parent: self.index(&container),
                    symbol_kind: method.kind() as u8,
                    name: method.name().to_string(),
                    signature: method.signature(),
                    flags: setter(method),
                    nth: method_matches_of(&owner, method).iter().position(|m| m == method).map(|p| p as i32).unwrap_or(-1),
                    ..ASLXImport::new(ASLXImport::METHOD)
                }
            }
            Symbol::Parameter(parameter) => ASLXImport {
                parent: self.index(&parameter.container().expect("a parameter is in a method")),
                arity: parameter.ordinal(),
                ..ASLXImport::new(ASLXImport::PARAMETER)
            },
            Symbol::TypeParameter(parameter) => ASLXImport {
                parent: self.index(&parameter.container().expect("a type parameter is in a type or method")),
                arity: parameter.ordinal(),
                ..ASLXImport::new(ASLXImport::TYPE_PARAMETER)
            },
            Symbol::Local(_) => panic!("{} cannot be imported", symbol),
        }
    }

    fn file_number(&mut self, file: Option<&Rc<SourceFile>>) -> i32 {
        let Some(file) = file else { return 0 };
        if let Some(number) = self.file_numbers.get(file.name()) {
            return *number;
        }

        if self.strip {
            return 0;
        }

        self.library_files.push(file.name().to_string());
        let number = (self.files.len() + self.api_files.len() + self.library_files.len()) as i32;
        self.file_numbers.insert(file.name().to_string(), number);
        number
    }

    fn definition(&mut self, symbol: &Symbol) -> ASLXDefinition {
        let container = symbol.container().map(|c| self.index(&c)).unwrap_or(-1);
        let file = self.file_number(symbol.file().as_ref());
        let mut d = ASLXDefinition {
            name: symbol.name().to_string(),
            container,
            modifiers: symbol.modifiers().0 as i32,
            file,
            ..Default::default()
        };
        match symbol {
            Symbol::Module(_) => d.kind = ASLXDefinition::MODULE_KIND,
            Symbol::Type(r#type) => {
                d.kind = ASLXDefinition::TYPE_KIND;
                d.aggregate_kind = r#type.aggregate_kind() as u8;
                d.own_arity = r#type.own_arity();
                d.inherited_type_parameters = r#type.inherited_type_parameters();
                d.type_flags = (if r#type.is_shape() { 1 } else { 0 }) | (if r#type.is_flags() { 2 } else { 0 });
                d.instantiated_from = r#type.instantiated_from().map(|f| self.index(&Symbol::Type(f))).unwrap_or(-1);
                d.type_arguments = r#type.type_arguments().iter().map(|t| self.type_index(t)).collect();
                d.type_parameters = r#type.type_parameters().into_iter().map(|p| self.index(&Symbol::TypeParameter(p))).collect();
                let constructed: Option<ASLType> = r#type.constructed_self().map(|c| c.as_type().clone());
                d.constructed_self = self.optional_type(constructed.as_ref());
                d.base_type = self.optional_type(r#type.base_type().as_ref());
                d.interfaces = r#type.interfaces().iter().map(|t| self.type_index(t)).collect();
                d.backing_type = self.optional_type(r#type.backing_type().as_ref());
                let instantiated = r#type.instantiated_from().is_some();
                let members: Vec<Symbol> = r#type.members_ref().clone();
                d.members = members
                    .iter()
                    .filter(|m| !instantiated || !is_artifact(m) || self.definitions.contains_key(*m) || self.imports.contains_key(*m))
                    .map(|m| self.index(m))
                    .collect();
                d.attributes = r#type.attributes().iter().map(|a| attribute_name(a)).filter(|n| !n.is_empty()).collect();
            }
            Symbol::TypeParameter(parameter) => {
                d.kind = ASLXDefinition::TYPE_PARAMETER_KIND;
                d.ordinal = parameter.ordinal();
                d.base_constraint = self.optional_type(parameter.base_constraint().as_ref());
                d.interface_constraints = parameter.interface_constraints().iter().map(|t| self.type_index(t)).collect();
            }
            Symbol::Field(field) => {
                d.kind = ASLXDefinition::FIELD_KIND;
                d.r#type = self.type_index(&field.r#type());
                d.field_flags = (if field.is_optional() { 1 } else { 0 }) | (if is_artifact(symbol) { 2 } else { 0 });
                d.slot_index = field.slot_index() as i64;
            }
            Symbol::EnumMember(member) => {
                d.kind = ASLXDefinition::ENUM_MEMBER_KIND;
                d.value = member.value();
            }
            Symbol::Parameter(parameter) => {
                d.kind = ASLXDefinition::PARAMETER_KIND;
                d.r#type = self.type_index(&parameter.r#type());
                d.ordinal = parameter.ordinal();
                d.mode = parameter.mode() as u8;
                d.parameter_flags = (if parameter.is_varargs() { 1 } else { 0 })
                    | (if parameter.is_named() { 2 } else { 0 })
                    | (if parameter.is_props_rest() { 4 } else { 0 });
                d.group = parameter.group();
                d.group_label = parameter.group_label();
                d.local_name = parameter.local_name();
                d.group_props = self.optional_type(parameter.group_props().as_ref());
                let (kind, literal, text) = default_of(parameter.default_value().as_ref());
                d.default_kind = kind;
                d.default_literal = literal;
                d.default_text = text;
            }
            Symbol::Method(method) => {
                d.kind = ASLXDefinition::METHOD_KIND;
                d.symbol_kind = method.kind() as u8;
                d.intrinsic = method.intrinsic() as i32;
                d.method_flags = (if method.is_script_body() { 1 } else { 0 })
                    | (if method.is_instantiation() { 2 } else { 0 })
                    | (if method.is_indexer() { 4 } else { 0 })
                    | (if method.is_indexer_set() { 8 } else { 0 })
                    | (if method.is_compound_operator() { 16 } else { 0 })
                    | (if method.is_implicit_conversion() { 32 } else { 0 })
                    | (if method.is_property_get() { 64 } else { 0 })
                    | (if method.is_property_set() { 128 } else { 0 });
                d.instantiated_from = method.instantiated_from().map(|g| self.index(&Symbol::Method(g))).unwrap_or(-1);
                d.type_arguments = method.type_arguments().iter().map(|t| self.type_index(t)).collect();
                d.operator = method.operator() as i32;
                d.type_parameters = method.type_parameters().into_iter().map(|p| self.index(&Symbol::TypeParameter(p))).collect();
                d.parameters = method.parameters().into_iter().map(|p| self.index(&Symbol::Parameter(p))).collect();
                d.return_type = self.type_index(&method.return_type());
                d.method_index = method.method_index() as i64;
            }
            Symbol::Local(_) => panic!("{} cannot be defined in a file", symbol),
        }

        d
    }

    fn type_ref(&mut self, t: &ASLType) -> ASLXTypeRef {
        match t.data() {
            ASLTypeData::Aggregate { definition, type_arguments, .. } => ASLXTypeRef {
                symbol: self.index(&Symbol::Type(definition.clone())),
                types: type_arguments.iter().map(|a| self.type_index(a)).collect(),
                ..ASLXTypeRef::new(ASLXTypeRef::AGGREGATE)
            },
            ASLTypeData::TypeParameter { symbol } => {
                ASLXTypeRef { symbol: self.index(&Symbol::TypeParameter(symbol.clone())), ..ASLXTypeRef::new(ASLXTypeRef::PARAMETER) }
            }
            ASLTypeData::Array { items: Some(items), .. } => {
                ASLXTypeRef { types: items.iter().map(|i| self.type_index(i)).collect(), ..ASLXTypeRef::new(ASLXTypeRef::TUPLE) }
            }
            ASLTypeData::Array { element, rank, .. } => {
                ASLXTypeRef { element: self.type_index(element), rank: *rank, ..ASLXTypeRef::new(ASLXTypeRef::ARRAY) }
            }
            ASLTypeData::Nullable { element } => ASLXTypeRef { element: self.type_index(element), ..ASLXTypeRef::new(ASLXTypeRef::NULLABLE) },
            ASLTypeData::Literal { base, value, text } => {
                let mut made = ASLXTypeRef { element: self.type_index(base), text: text.clone(), ..ASLXTypeRef::new(ASLXTypeRef::LITERAL) };
                match value {
                    LiteralValue::String(text) => {
                        made.literal_kind = 0;
                        made.literal_string = text.clone();
                    }
                    LiteralValue::Long(integer) => {
                        made.literal_kind = 1;
                        made.literal_integer = *integer;
                    }
                    LiteralValue::Double(real) => {
                        made.literal_kind = 2;
                        made.literal_real = *real;
                    }
                    LiteralValue::Bool(flag) => {
                        made.literal_kind = 3;
                        made.literal_bool = *flag;
                    }
                }

                made
            }
            ASLTypeData::Union { members, .. } => {
                ASLXTypeRef { types: members.iter().map(|m| self.type_index(m)).collect(), ..ASLXTypeRef::new(ASLXTypeRef::UNION) }
            }
            ASLTypeData::Record { key, value } => ASLXTypeRef {
                element: self.type_index(key),
                second: self.type_index(value),
                ..ASLXTypeRef::new(ASLXTypeRef::RECORD)
            },
            ASLTypeData::Primitive { kind, .. } => {
                if ASLType::ptr_eq(t, &self.compilation.types().object()) {
                    ASLXTypeRef::new(ASLXTypeRef::OBJECT)
                } else {
                    ASLXTypeRef::new(*kind as u8)
                }
            }
        }
    }

    fn bc_ref(&self, r#type: &BytecodeType) -> ASLXBytecodeType {
        ASLXBytecodeType {
            kind: r#type.kind as u8,
            aggregate: r#type.aggregate.as_ref().map(|a| self.index(&Symbol::Type(a.clone()))).unwrap_or(-1),
        }
    }

    fn function(&self, function: &BytecodeFunction) -> ASLXFunction {
        let mut made = ASLXFunction {
            symbol: function.symbol().map(|s| self.index(&Symbol::Method(s.clone()))).unwrap_or(-1),
            name: function.name().to_string(),
            return_type: self.bc_ref(&function.return_type),
            parameter_types: function.parameter_types.iter().map(|p| self.bc_ref(p)).collect(),
            register_count: function.register_count(),
            blocks: Vec::with_capacity(function.blocks.len()),
        };
        for block in &function.blocks {
            let block = block.borrow();
            made.blocks.push(block.instructions.iter().map(|ip| self.instruction(ip)).collect());
        }

        made
    }

    fn instruction(&self, ip: &BytecodeInstruction) -> ASLXInstruction {
        let mut made = ASLXInstruction { op: ip.op as u8, r#type: self.bc_ref(&ip.r#type), ..Default::default() };
        let mut flags = 0u8;
        if ip.has_result() {
            flags |= ASLXInstruction::HAS_RESULT;
            made.result = ip.result;
            if ip.result_is_slot {
                flags |= ASLXInstruction::RESULT_IS_SLOT;
                made.result_slot_width = ip.result_slot_width;
                if ip.result_slot_is_float {
                    flags |= ASLXInstruction::RESULT_SLOT_IS_FLOAT;
                }
            }
        }

        if ip.dispatches {
            flags |= ASLXInstruction::DISPATCHES;
        }

        if let Some(unwind) = &ip.unwind {
            flags |= ASLXInstruction::HAS_UNWIND;
            made.unwind = unwind.borrow().index;
        }

        if let Some(declared) = &ip.declared_type {
            flags |= ASLXInstruction::HAS_DECLARED_TYPE;
            made.declared_type = self.type_index(declared);
        }

        if let Some(symbol) = &ip.symbol {
            flags |= ASLXInstruction::HAS_SYMBOL;
            made.symbol = self.index(symbol);
        }

        made.operands = ip.operands.iter().map(|o| self.operand(o)).collect();

        let mut extras = 0u8;
        if ip.int_constant != 0 {
            extras |= ASLXInstruction::EXTRA_INTEGER;
            made.integer = ip.int_constant;
        }

        if ip.float_constant.to_bits() != 0 {
            extras |= ASLXInstruction::EXTRA_REAL;
            made.real = ip.float_constant;
        }

        if !ip.text_constant.is_empty() {
            extras |= ASLXInstruction::EXTRA_TEXT;
            made.text = ip.text_constant.clone();
        }

        // The member an `any` is asked for, by name
        if let Some(member) = ip.site_target.as_ref().and_then(|t| t.downcast_ref::<String>()) {
            extras |= ASLXInstruction::EXTRA_MEMBER;
            made.member = member.clone();
        }

        if ip.second_type.kind != BytecodeTypeKind::Void || ip.second_type.aggregate.is_some() {
            extras |= ASLXInstruction::EXTRA_SECOND_TYPE;
            made.second_type = self.bc_ref(&ip.second_type);
        }

        if !ip.case_values.is_empty() || !ip.case_targets.is_empty() {
            extras |= ASLXInstruction::EXTRA_CASES;
            made.case_values = ip.case_values.clone();
            made.case_blocks = ip.case_targets.iter().map(|t| t.borrow().index).collect();
        }

        if extras != 0 {
            flags |= ASLXInstruction::HAS_EXTRAS;
            made.extras = extras;
        }

        made.flags = flags;
        made
    }

    fn operand(&self, operand: &BytecodeOperand) -> ASLXOperand {
        match operand.kind() {
            OperandKind::None => ASLXOperand { kind: ASLXOperand::NONE, ..Default::default() },
            OperandKind::Register => ASLXOperand { kind: ASLXOperand::REGISTER, index: operand.index(), ..Default::default() },
            OperandKind::Parameter => ASLXOperand { kind: ASLXOperand::PARAMETER, index: operand.index(), ..Default::default() },
            OperandKind::Block => ASLXOperand {
                kind: ASLXOperand::BLOCK,
                index: operand.block().expect("a block operand names a block").borrow().index,
                ..Default::default()
            },
            OperandKind::Symbol => ASLXOperand {
                kind: ASLXOperand::SYMBOL,
                index: self.index(&operand.symbol().expect("a symbol operand names a symbol")),
                ..Default::default()
            },
            OperandKind::Slot => ASLXOperand {
                kind: ASLXOperand::SLOT,
                index: operand.index(),
                width: operand.width() as u8,
                is_float: operand.is_float(),
                ..Default::default()
            },
            OperandKind::Immediate => ASLXOperand { kind: ASLXOperand::INTEGER, constant: operand.constant(), ..Default::default() },
            OperandKind::ImmediateReal => ASLXOperand { kind: ASLXOperand::REAL, constant: operand.constant(), ..Default::default() },
        }
    }

    fn debug(&mut self, function: &BytecodeFunction) -> ASLXFunctionDebug {
        let source = function.symbol().and_then(|s| s.file());
        let mut debug = ASLXFunctionDebug {
            file: self.file_number(source.as_ref()),
            parameter_names: function.parameter_names.clone(),
            block_names: function.blocks.iter().map(|b| b.borrow().name().to_string()).collect(),
            ..Default::default()
        };
        let Some(source) = source else { return debug };
        if source.text().is_empty() {
            return debug;
        }

        let mut at = 0;
        let (mut last_line, mut last_column) = (-1, -1);
        for block in &function.blocks {
            for ip in &block.borrow().instructions {
                if !ip.span.is_empty() {
                    let position = source.position_of(ip.span.start);
                    if position.line != last_line || position.column != last_column {
                        debug.instructions.push(at);
                        debug.lines.push(position.line);
                        debug.columns.push(position.column);
                        last_line = position.line;
                        last_column = position.column;
                    }
                }

                at += 1;
            }
        }

        debug
    }
}

// A sort key compared as the C#'s ordinal string comparison
#[derive(PartialEq, Eq)]
struct Canonical(String);

impl PartialOrd for Canonical {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Canonical {
    fn cmp(&self, other: &Self) -> Ordering {
        ordinal(&self.0, &other.0)
    }
}

fn sorted(mut values: Vec<i32>) -> Vec<i32> {
    values.sort_unstable();
    values
}

fn canonical(symbol: &Symbol) -> String {
    let mut text = format!("{}|{}", symbol.qualified_name(), symbol.kind());
    if let Symbol::Method(method) = symbol {
        text.push('|');
        text.push_str(&method.signature());
        if method.is_property_set() || method.is_indexer_set() {
            text.push('=');
        }
    }

    text
}

/// A native's signature: its qualified name, parameter types and return type.
pub(crate) fn native_signature(method: &MethodSymbol) -> String {
    let parameters: Vec<String> = method.parameters_ref().iter().map(|p| p.r#type().to_string()).collect();
    format!("{}({}): {}", method.qualified_name(), parameters.join(", "), method.return_type())
}

// An instantiation made for some set of arguments, which a closed type gains as programs use it: listed only when
// this program's code named it
fn is_artifact(member: &Symbol) -> bool {
    match member {
        Symbol::Method(method) => method.is_instantiation(),
        Symbol::Field(field) => field.name().contains('<'),
        _ => false,
    }
}

/// A nested type of a type, by name and own arity.
pub(crate) fn nested_type(owner: &TypeSymbol, name: &str, arity: i32) -> Option<TypeSymbol> {
    owner.members_ref().iter().filter_map(|m| m.as_type()).find(|t| t.name() == name && t.own_arity() == arity).cloned()
}

/// The methods of a type an import of this one could mean: alike in kind, name, signature and setter-ness.
pub(crate) fn method_matches_of(owner: &TypeSymbol, method: &MethodSymbol) -> Vec<MethodSymbol> {
    method_matches(owner, method.kind(), method.name(), &method.signature(), setter(method))
}

/// The methods of a type alike in kind, name, signature and setter-ness.
pub(crate) fn method_matches(owner: &TypeSymbol, kind: SymbolKind, name: &str, signature: &str, setter_flags: u8) -> Vec<MethodSymbol> {
    owner
        .members_ref()
        .iter()
        .filter_map(|m| m.as_method())
        .filter(|m| !m.is_instantiation() && m.kind() == kind && m.name() == name && setter(m) == setter_flags && m.signature() == signature)
        .cloned()
        .collect()
}

/// Whether a method is a property's setter (1) or an indexer's (2).
pub(crate) fn setter(method: &MethodSymbol) -> u8 {
    (if method.is_property_set() { 1 } else { 0 }) | (if method.is_indexer_set() { 2 } else { 0 })
}

fn import_parent(symbol: &Symbol) -> Option<Symbol> {
    match symbol {
        Symbol::Module(_) => None,
        Symbol::Type(r#type) if matches!(r#type.container(), Some(Symbol::Module(_))) => None,
        _ => symbol.container(),
    }
}

fn attribute_name(attribute: &AttributeSyntax) -> String {
    match &attribute.r#type {
        Some(TypeSyntax::NamedTypeSyntax(named)) if !named.segments.is_empty() => named.segments.last().unwrap().name.clone(),
        _ => String::new(),
    }
}

// A parameter's default as the host can give it: a literal (or a negated one), or only that there is one
fn default_of(value: Option<&Expression>) -> (u8, u8, String) {
    fn literal_of(kind: TokenKind) -> u8 {
        match kind {
            TokenKind::IntLiteral => 1,
            TokenKind::FloatLiteral => 2,
            TokenKind::DoubleLiteral => 3,
            TokenKind::StringLiteral => 4,
            TokenKind::CharLiteral => 5,
            TokenKind::True => 6,
            TokenKind::False => 7,
            TokenKind::Null => 8,
            _ => 0,
        }
    }

    match value {
        None => (0, 0, String::new()),
        Some(Expression::LiteralExpression(literal)) if literal_of(literal.literal) > 0 => {
            (1, literal_of(literal.literal), literal.text.clone())
        }
        Some(Expression::UnaryExpression(unary)) if unary.operator == TokenKind::Minus => match &unary.operand {
            Some(Expression::LiteralExpression(literal)) if literal_of(literal.literal) > 0 => {
                (2, literal_of(literal.literal), literal.text.clone())
            }
            _ => (3, 0, String::new()),
        },
        Some(_) => (3, 0, String::new()),
    }
}
