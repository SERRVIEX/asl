//! A verified file's tables to symbols and bytecode, against this runtime's library
//! and a host.
//!
//! Each import is found in the library by name (a method by signature), and refused when it is not there or its
//! signature changed; each definition is made anew (a closed generic of the library's taken from the process when
//! one alike is there). The natives the file needs are checked against what the host provides, and everything the
//! program's own code names against what the host refuses.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::builder::{method_matches, native_signature, nested_type};
use super::codec::{ASLXException, ASLXResult};
use super::compact_metadata::ASLXCompactMetadata;
use super::file::*;
use super::host::ASLXHost;
use super::verifier::INTRINSIC_COUNT;
use crate::bytecode::bytecode_instruction::{BytecodeInstruction, BytecodeModule, BytecodeOperand, OperandKind};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::op::{Op, Ops};
use crate::lexing::token_kind::TokenKind;
use crate::scripting::standard_library::StandardLibrary;
use crate::semantics::builtins::Intrinsic;
use crate::semantics::compilation::Compilation;
use crate::semantics::r#type::{ASLType, LiteralValue, TypeKind, TypeSystem};
use crate::semantics::symbol::{
    AggregateKind, EnumMemberSymbol, FieldSymbol, MethodSymbol, ModuleSymbol, ParameterSymbol, Symbol, SymbolKind, TypeParameterSymbol,
    TypeSymbol,
};
use crate::source::{SourceFile, Span};
use crate::syntax::declarations::AttributeSyntax;
use crate::syntax::expressions::{Expression, LiteralExpression, NameExpression, UnaryExpression};
use crate::syntax::node::{Modifier, NameSegment, NamedTypeSyntax, ParameterMode, TypeSyntax};

/// What linking makes: the compilation (its symbols), the bytecode, and the program's own file names.
pub struct ASLXLinked {
    pub compilation: Compilation,
    pub module: BytecodeModule,
    pub files: Vec<String>,
}

pub(crate) struct ASLXLinker<'a> {
    file: Rc<ASLXFile>,
    metadata: Option<Rc<ASLXCompactMetadata>>,
    host: Option<&'a ASLXHost>,
    compilation: Compilation,
    library: Option<Compilation>,
    types: TypeSystem,
    symbols: Vec<Option<Symbol>>,
    type_objects: Vec<Option<ASLType>>,
    making: Vec<u8>,
    reused: Vec<bool>,
    problems: Vec<String>,
    source_files: HashMap<String, Rc<SourceFile>>,
    imports: usize,
    made: Option<HashSet<Symbol>>,
}

const PRIMITIVES: [TypeKind; 12] = [
    TypeKind::Error,
    TypeKind::Void,
    TypeKind::Bool,
    TypeKind::Byte,
    TypeKind::Int,
    TypeKind::Long,
    TypeKind::Float,
    TypeKind::Double,
    TypeKind::Char,
    TypeKind::String,
    TypeKind::Any,
    TypeKind::Null,
];

const BYTECODE_KINDS: [BytecodeTypeKind; 9] = [
    BytecodeTypeKind::Void,
    BytecodeTypeKind::I1,
    BytecodeTypeKind::I8,
    BytecodeTypeKind::I32,
    BytecodeTypeKind::I64,
    BytecodeTypeKind::F32,
    BytecodeTypeKind::F64,
    BytecodeTypeKind::Ptr,
    BytecodeTypeKind::Struct,
];

// A definition: the file's own, or one the catalog decoded for the moment (neither borrows the linker)
enum DefinitionRecord {
    InFile(Rc<ASLXFile>, usize),
    Decoded(Box<ASLXDefinition>),
}

impl std::ops::Deref for DefinitionRecord {
    type Target = ASLXDefinition;

    fn deref(&self) -> &ASLXDefinition {
        match self {
            DefinitionRecord::InFile(file, j) => &file.definitions[*j],
            DefinitionRecord::Decoded(d) => d,
        }
    }
}

// A type record, the same way
enum TypeRecord {
    InFile(Rc<ASLXFile>, usize),
    Decoded(Box<ASLXTypeRef>),
}

impl std::ops::Deref for TypeRecord {
    type Target = ASLXTypeRef;

    fn deref(&self) -> &ASLXTypeRef {
        match self {
            TypeRecord::InFile(file, i) => &file.types[*i],
            TypeRecord::Decoded(t) => t,
        }
    }
}

fn aggregate_kind(kind: u8) -> AggregateKind {
    match kind {
        0 => AggregateKind::Class,
        1 => AggregateKind::Struct,
        2 => AggregateKind::Interface,
        3 => AggregateKind::Enum,
        _ => AggregateKind::Delegate,
    }
}

fn symbol_kind(kind: u8) -> SymbolKind {
    match kind {
        5 => SymbolKind::Constructor,
        6 => SymbolKind::Operator,
        7 => SymbolKind::Conversion,
        // 4, and nothing else in a verified file
        _ => SymbolKind::Method,
    }
}

fn intrinsic(value: i32) -> Intrinsic {
    if !(0..INTRINSIC_COUNT).contains(&value) {
        return Intrinsic::None;
    }

    // Intrinsic is a fieldless #[repr(u8)] enum numbered from 0, and the value is one of its numbers
    unsafe { std::mem::transmute::<u8, Intrinsic>(value as u8) }
}

impl<'a> ASLXLinker<'a> {
    fn new(file: Rc<ASLXFile>, host: Option<&'a ASLXHost>, metadata: Option<Rc<ASLXCompactMetadata>>) -> ASLXLinker<'a> {
        let no_library = file.flags & ASLXFormat::FLAG_NO_STANDARD_LIBRARY != 0;
        let library = if no_library { None } else { Some(StandardLibrary::runtime()) };
        let compilation = match &library {
            Some(library) => Compilation::with_library(library.clone()),
            None => Compilation::new(),
        };
        let types = compilation.types();
        let (definitions, type_count) = match &metadata {
            Some(metadata) => (metadata.definition_count(), metadata.type_count()),
            None => (file.definitions.len(), file.types.len()),
        };
        let count = file.imports.len() + definitions;
        let imports = file.imports.len();
        ASLXLinker {
            file,
            metadata,
            host,
            compilation,
            library,
            types,
            symbols: vec![None; count],
            type_objects: vec![None; type_count],
            making: vec![0; count],
            reused: vec![false; count],
            problems: Vec::new(),
            source_files: HashMap::new(),
            imports,
            made: None,
        }
    }

    /// The file's symbols and bytecode (the file verified already).
    pub fn link(file: Rc<ASLXFile>, host: Option<&'a ASLXHost>) -> ASLXResult<ASLXLinked> {
        ASLXLinker::new(file, host, None).run()
    }

    fn definition_count(&self) -> usize {
        self.symbols.len() - self.imports
    }

    fn definition(&self, j: usize) -> DefinitionRecord {
        match &self.metadata {
            Some(metadata) => DefinitionRecord::Decoded(Box::new(metadata.definition(j))),
            None => DefinitionRecord::InFile(self.file.clone(), j),
        }
    }

    fn type_record(&self, index: usize) -> TypeRecord {
        match &self.metadata {
            Some(metadata) => TypeRecord::Decoded(Box::new(metadata.r#type(index))),
            None => TypeRecord::InFile(self.file.clone(), index),
        }
    }

    /// The library's own compilation, made from the catalog.
    pub(crate) fn catalog_compilation(&self) -> &Compilation {
        &self.compilation
    }

    /// A linker the metadata catalog keeps for its whole life: its imports resolved and its modules made. Only
    /// whole batches are ever handed out, so whatever uses one sees its members in order, its signatures and layouts.
    pub(crate) fn create_catalog(metadata: Rc<ASLXCompactMetadata>, modules: &[usize]) -> ASLXResult<ASLXLinker<'static>> {
        let mut linker = ASLXLinker::new(metadata.file().clone(), None, Some(metadata));
        linker.resolve_imports();
        if !linker.problems.is_empty() {
            return Err(ASLXException::new(linker.problems.clone()));
        }

        let mut made = Vec::new();
        for &index in modules {
            let Symbol::Module(module) = linker.sym(index)? else {
                return Err(ASLXException::one(format!("symbol {} is not a module", index)));
            };
            linker.fill(index - linker.imports)?;
            if let Some(builtins) = linker.compilation.module_named(module.name()) {
                for r#type in builtins.types() {
                    module.declare(&r#type);
                }
            }

            made.push(module);
        }

        linker.compilation.adopt_image(made, Vec::new(), Vec::new());
        Ok(linker)
    }

    /// Makes a batch of the catalog's symbols and types, fills them, and declares the types in their modules.
    pub(crate) fn materialize_catalog(&mut self, symbols: &[usize], types: &[usize]) -> ASLXResult<()> {
        for &index in symbols {
            self.sym(index)?;
        }

        for &index in types {
            self.type_of(index)?;
        }

        for &index in symbols {
            self.fill(index - self.imports)?;
        }

        for &index in symbols {
            if let Some(Symbol::Type(r#type)) = &self.symbols[index] {
                if let Some(Symbol::Module(module)) = r#type.container() {
                    module.declare(r#type);
                }
            }
        }

        Ok(())
    }

    /// A catalog symbol made already.
    pub(crate) fn catalog_symbol(&self, index: usize) -> Option<Symbol> {
        self.symbols[index].clone()
    }

    /// Whether a file is one this catalog made (the very one: a file of the same name is not).
    pub(crate) fn owns_catalog_file(&self, file: &Rc<SourceFile>) -> bool {
        self.source_files.get(file.name()).is_some_and(|own| Rc::ptr_eq(own, file))
    }

    fn run(&mut self) -> ASLXResult<ASLXLinked> {
        self.resolve_imports();
        if !self.problems.is_empty() {
            return Err(ASLXException::new(self.problems.clone()));
        }

        for i in self.imports..self.symbols.len() {
            self.sym(i)?;
        }

        for i in 0..self.type_objects.len() {
            self.type_of(i)?;
        }

        for j in 0..self.definition_count() {
            if !self.reused[self.imports + j] {
                self.fill(j)?;
            }
        }

        for j in 0..self.definition_count() {
            if self.reused[self.imports + j] {
                self.complete(j)?;
            }
        }

        self.check_natives();
        self.check_signatures();
        let mut module = self.module()?;
        self.check_policy(&module);
        self.check_calls(&module);
        self.check_addresses(&module);
        if !self.problems.is_empty() {
            return Err(ASLXException::new(self.problems.clone()));
        }

        // The program's modules: each starts with the library's types of its name, then its own are declared
        let mut modules: Vec<ModuleSymbol> = Vec::new();
        for j in 0..self.definition_count() {
            let Some(Symbol::Module(own)) = &self.symbols[self.imports + j] else { continue };
            let shared = match &self.library {
                Some(library) => library.modules().get(own.name()).cloned(),
                None => self.compilation.modules().get(own.name()).cloned(),
            };
            if let Some(shared) = shared {
                for r#type in shared.types() {
                    own.declare(&r#type);
                }
            }

            modules.push(own.clone());
        }

        let mut own_types: Vec<TypeSymbol> = Vec::new();
        for j in 0..self.definition_count() {
            if self.reused[self.imports + j] {
                continue;
            }

            let Some(Symbol::Type(r#type)) = self.symbols[self.imports + j].clone() else { continue };
            if let Some(Symbol::Module(module0)) = r#type.container() {
                if self.is_definition(&Symbol::Module(module0.clone())) {
                    module0.declare(&r#type);
                }
            }

            if r#type.instantiated_from().is_none() {
                own_types.push(r#type);
            }
        }

        let mut statics = Vec::new();
        let file = self.file.clone();
        for s in &file.static_initializers {
            statics.push(self.method_at(*s)?);
        }

        self.compilation.adopt_image(modules, statics, own_types);
        for initializer in &file.generic_static_initializers {
            let method = self.method_at(*initializer)?;
            module.generic_static_initializers.push(method);
        }

        self.dynamic(&mut module)?;
        Ok(ASLXLinked { compilation: self.compilation.clone(), module, files: self.file.files.clone() })
    }

    // Whether the program made this symbol (rather than finding it in the library or the process)
    fn is_definition(&mut self, symbol: &Symbol) -> bool {
        if self.made.is_none() {
            let mut made = HashSet::new();
            for j in 0..self.definition_count() {
                if !self.reused[self.imports + j] {
                    if let Some(symbol) = &self.symbols[self.imports + j] {
                        made.insert(symbol.clone());
                    }
                }
            }

            self.made = Some(made);
        }

        self.made.as_ref().is_some_and(|made| made.contains(symbol))
    }

    // ---- imports -------------------------------------------------------------------------------------------------

    fn path(&self, index: i32) -> String {
        if index < 0 || index as usize >= self.imports {
            return "?".to_string();
        }

        let import = &self.file.imports[index as usize];
        match import.kind {
            ASLXImport::MODULE => import.name.clone(),
            ASLXImport::TYPE => {
                if import.module_path.is_empty() {
                    import.name.clone()
                } else {
                    format!("{}.{}", import.module_path, import.name)
                }
            }
            ASLXImport::METHOD => format!("{}.{}", self.path(import.parent), import.signature),
            ASLXImport::PARAMETER => format!("{} parameter {}", self.path(import.parent), import.arity),
            ASLXImport::TYPE_PARAMETER => format!("{} type parameter {}", self.path(import.parent), import.arity),
            _ => format!("{}.{}", self.path(import.parent), import.name),
        }
    }

    fn resolve_imports(&mut self) {
        for i in 0..self.imports {
            let import = &self.file.imports[i];
            let parent: Option<Symbol> = if import.parent >= 0 { self.symbols[import.parent as usize].clone() } else { None };
            let found: Option<Symbol> = match import.kind {
                ASLXImport::MODULE => {
                    self.library.as_ref().and_then(|library| library.modules().get(import.name.as_str()).cloned()).map(Symbol::Module)
                }
                ASLXImport::TYPE => self.type_in(&import.module_path, &import.name, import.arity).map(Symbol::Type),
                ASLXImport::NESTED_TYPE => match &parent {
                    Some(Symbol::Type(owner)) => nested_type(owner, &import.name, import.arity).map(Symbol::Type),
                    _ => None,
                },
                ASLXImport::FIELD => match &parent {
                    Some(Symbol::Type(owner)) => {
                        owner.members_ref().iter().filter_map(|m| m.as_field()).find(|f| f.name() == import.name).cloned().map(Symbol::Field)
                    }
                    _ => None,
                },
                ASLXImport::ENUM_MEMBER => match &parent {
                    Some(Symbol::Type(owner)) => owner
                        .members_ref()
                        .iter()
                        .filter_map(|m| m.as_enum_member())
                        .find(|f| f.name() == import.name)
                        .cloned()
                        .map(Symbol::EnumMember),
                    _ => None,
                },
                ASLXImport::METHOD => match &parent {
                    Some(Symbol::Type(owner)) => {
                        let matches =
                            method_matches(owner, symbol_kind(import.symbol_kind), &import.name, &import.signature, import.flags);
                        matches.get(import.nth as usize).cloned().map(Symbol::Method)
                    }
                    _ => None,
                },
                ASLXImport::PARAMETER => match &parent {
                    Some(Symbol::Method(method)) => method.parameters_ref().get(import.arity as usize).cloned().map(Symbol::Parameter),
                    _ => None,
                },
                ASLXImport::TYPE_PARAMETER => match &parent {
                    Some(Symbol::Type(owner)) => owner.type_parameters().get(import.arity as usize).cloned().map(Symbol::TypeParameter),
                    Some(Symbol::Method(owner)) => {
                        owner.type_parameters().get(import.arity as usize).cloned().map(Symbol::TypeParameter)
                    }
                    _ => None,
                },
                _ => None,
            };

            match found {
                Some(found) => {
                    self.symbols[i] = Some(found);
                    self.making[i] = 2;
                }
                None => {
                    if parent.is_some() || import.parent < 0 {
                        let path = self.path(i as i32);
                        self.problems.push(format!("needs {} — not in this runtime's library", path));
                    }
                }
            }
        }
    }

    fn type_in(&self, module_name: &str, name: &str, arity: i32) -> Option<TypeSymbol> {
        let r#type = self.compilation.find_type_in(module_name, name, arity)?;
        if r#type.name() != name || r#type.own_arity() != arity {
            return None;
        }

        if self.library.is_none() && !r#type.is_built_in() {
            None
        } else {
            Some(r#type)
        }
    }

    // ---- definitions ---------------------------------------------------------------------------------------------

    fn sym(&mut self, index: usize) -> ASLXResult<Symbol> {
        if let Some(made) = &self.symbols[index] {
            return Ok(made.clone());
        }

        if index < self.imports {
            return Err(ASLXException::one(format!("needs {} — not in this runtime's library", self.path(index as i32))));
        }

        if self.making[index] == 1 {
            return Err(ASLXException::one(format!(
                "definition {} ({}) is made of itself",
                index,
                self.definition(index - self.imports).name
            )));
        }

        self.making[index] = 1;
        let d = self.definition(index - self.imports);
        let d = &*d;
        let symbol = match d.kind {
            ASLXDefinition::MODULE_KIND => Symbol::Module(ModuleSymbol::new(d.name.clone())),
            ASLXDefinition::TYPE_KIND => self.type_definition(index, d)?,
            ASLXDefinition::TYPE_PARAMETER_KIND => Symbol::TypeParameter(TypeParameterSymbol::new(d.name.clone(), d.ordinal)),
            ASLXDefinition::FIELD_KIND => self.field_definition(index, d)?,
            ASLXDefinition::ENUM_MEMBER_KIND => Symbol::EnumMember(EnumMemberSymbol::new(d.name.clone(), d.value)),
            ASLXDefinition::PARAMETER_KIND => Symbol::Parameter(ParameterSymbol::new(d.name.clone(), self.types.error(), d.ordinal)),
            ASLXDefinition::METHOD_KIND => self.method_definition(index, d)?,
            kind => return Err(ASLXException::one(format!("definition {} has kind {}", index, kind))),
        };
        self.symbols[index] = Some(symbol.clone());
        self.making[index] = 2;
        Ok(symbol)
    }

    fn sym_at(&mut self, index: i32) -> ASLXResult<Symbol> {
        if index < 0 || index as usize >= self.symbols.len() {
            return Err(ASLXException::one(format!("symbol {} does not exist", index)));
        }

        self.sym(index as usize)
    }

    fn type_at(&mut self, index: i32) -> ASLXResult<TypeSymbol> {
        match self.sym_at(index)? {
            Symbol::Type(r#type) => Ok(r#type),
            _ => Err(ASLXException::one(format!("symbol {} is not a type", index))),
        }
    }

    fn method_at(&mut self, index: i32) -> ASLXResult<MethodSymbol> {
        match self.sym_at(index)? {
            Symbol::Method(method) => Ok(method),
            _ => Err(ASLXException::one(format!("symbol {} is not a method", index))),
        }
    }

    fn type_parameter_at(&mut self, index: i32) -> ASLXResult<TypeParameterSymbol> {
        match self.sym_at(index)? {
            Symbol::TypeParameter(parameter) => Ok(parameter),
            _ => Err(ASLXException::one(format!("symbol {} is not a type parameter", index))),
        }
    }

    fn parameter_at(&mut self, index: i32) -> ASLXResult<ParameterSymbol> {
        match self.sym_at(index)? {
            Symbol::Parameter(parameter) => Ok(parameter),
            _ => Err(ASLXException::one(format!("symbol {} is not a parameter", index))),
        }
    }

    // A closed generic of the library's, made for arguments of the library's only, is the process's: taken when one
    // alike is there (the same generic, the very same arguments), made and kept for the next program when not
    fn type_definition(&mut self, index: usize, d: &ASLXDefinition) -> ASLXResult<Symbol> {
        if d.instantiated_from >= 0 && self.library.is_some() && (d.instantiated_from as usize) < self.imports {
            let generic = self.type_at(d.instantiated_from)?;
            let mut arguments = Vec::with_capacity(d.type_arguments.len());
            for a in &d.type_arguments {
                arguments.push(self.type_of_at(*a)?);
            }

            let key = format!("{}|{}", generic.qualified_name(), d.name);
            let instantiations = self.compilation.instantiations();
            let existing = instantiations.types.borrow().get(&key).cloned();
            if let Some(existing) = existing {
                let same_generic = existing.instantiated_from().is_some_and(|from| from == generic);
                let existing_arguments = existing.type_arguments();
                if same_generic
                    && existing_arguments.len() == arguments.len()
                    && existing_arguments.iter().zip(&arguments).all(|(a, b)| ASLType::ptr_eq(a, b))
                {
                    self.reused[index] = true;
                    return Ok(Symbol::Type(existing));
                }
            }

            let made = TypeSymbol::new(d.name.clone(), aggregate_kind(d.aggregate_kind));
            instantiations.types_mut().insert(key, made.clone());
            return Ok(Symbol::Type(made));
        }

        let r#type = TypeSymbol::new(d.name.clone(), aggregate_kind(d.aggregate_kind));
        if d.instantiated_from >= 0 {
            let generic = self.type_at(d.instantiated_from)?;
            let key = format!("{}|{}", generic.qualified_name(), d.name);
            self.compilation.instantiations().types_mut().insert(key, r#type.clone());
        }

        Ok(Symbol::Type(r#type))
    }

    fn field_definition(&mut self, index: usize, d: &ASLXDefinition) -> ASLXResult<Symbol> {
        if d.field_flags & 2 != 0 && d.container >= 0 {
            let owner = self.type_at(d.container)?;
            let stem = match d.name.find('<') {
                Some(bracket) => &d.name[..bracket],
                None => &d.name,
            };
            let key = format!("{}.{}|{}", owner.qualified_name(), stem, d.name);
            let r#type = self.type_of_at(d.r#type)?;
            let instantiations = self.compilation.instantiations();
            if self.library.is_some() && (d.container as usize) < self.imports {
                let existing = instantiations.statics.borrow().get(&key).cloned();
                if let Some(existing) = existing {
                    if existing.container().is_some_and(|c| c == Symbol::Type(owner.clone())) && ASLType::ptr_eq(&existing.r#type(), &r#type) {
                        self.reused[index] = true;
                        return Ok(Symbol::Field(existing));
                    }
                }
            }

            let made = FieldSymbol::new(d.name.clone(), r#type);
            instantiations.statics_mut().insert(key, made.clone());
            return Ok(Symbol::Field(made));
        }

        Ok(Symbol::Field(FieldSymbol::new(d.name.clone(), self.types.error())))
    }

    fn method_definition(&mut self, index: usize, d: &ASLXDefinition) -> ASLXResult<Symbol> {
        let instantiation = d.method_flags & 2 != 0;
        if instantiation && d.instantiated_from >= 0 {
            let generic = self.method_at(d.instantiated_from)?;
            let key = format!(
                "{}|{}|{}|{}{}",
                generic.qualified_name(),
                d.name,
                generic.parameters_ref().len(),
                generic.signature(),
                if d.method_flags & (8 | 128) != 0 { "=" } else { "" }
            );
            let mut arguments = Vec::with_capacity(d.type_arguments.len());
            for a in &d.type_arguments {
                arguments.push(self.type_of_at(*a)?);
            }

            let instantiations = self.compilation.instantiations();
            if self.library.is_some() && (d.instantiated_from as usize) < self.imports {
                let existing = instantiations.methods.borrow().get(&key).cloned();
                if let Some((instantiated, made_generic, _)) = existing {
                    let had = instantiated.type_arguments();
                    if made_generic == generic
                        && had.len() == arguments.len()
                        && had.iter().zip(&arguments).all(|(a, b)| ASLType::ptr_eq(a, b))
                    {
                        self.reused[index] = true;
                        return Ok(Symbol::Method(instantiated));
                    }
                }
            }

            let made = MethodSymbol::new(symbol_kind(d.symbol_kind), d.name.clone());
            made.set_intrinsic(intrinsic(d.intrinsic));
            instantiations.methods_mut().insert(key, (made.clone(), generic, HashMap::new()));
            return Ok(Symbol::Method(made));
        }

        let made = MethodSymbol::new(symbol_kind(d.symbol_kind), d.name.clone());
        made.set_intrinsic(intrinsic(d.intrinsic));
        Ok(Symbol::Method(made))
    }

    fn file_of(&mut self, number: i32) -> Option<Rc<SourceFile>> {
        let name = self.file.file_name(number)?.to_string();
        Some(self.source_files.entry(name.clone()).or_insert_with(|| Rc::new(SourceFile::new(name, ""))).clone())
    }

    fn optional_type(&mut self, index: i32) -> ASLXResult<Option<ASLType>> {
        if index < 0 {
            Ok(None)
        } else {
            Ok(Some(self.type_of_at(index)?))
        }
    }

    fn type_of_at(&mut self, index: i32) -> ASLXResult<ASLType> {
        if index < 0 || index as usize >= self.type_objects.len() {
            return Err(ASLXException::one(format!("type {} does not exist", index)));
        }

        self.type_of(index as usize)
    }

    fn type_of(&mut self, index: usize) -> ASLXResult<ASLType> {
        if let Some(made) = &self.type_objects[index] {
            return Ok(made.clone());
        }

        let t = self.type_record(index);
        let t = &*t;
        let made: ASLType = match t.tag {
            ASLXTypeRef::OBJECT => self.types.object(),
            tag if tag < ASLXTypeRef::OBJECT => self.types.primitive_of(PRIMITIVES[tag as usize]),
            ASLXTypeRef::AGGREGATE => {
                let definition = self.type_at(t.symbol)?;
                let mut arguments = Vec::with_capacity(t.types.len());
                for a in &t.types {
                    arguments.push(self.type_of_at(*a)?);
                }

                self.types.aggregate(&definition, &arguments).into()
            }
            ASLXTypeRef::PARAMETER => {
                let parameter = self.type_parameter_at(t.symbol)?;
                self.types.parameter(&parameter).into()
            }
            ASLXTypeRef::ARRAY => {
                let element = self.type_of_at(t.element)?;
                self.types.array(&element, t.rank).into()
            }
            ASLXTypeRef::TUPLE => {
                let mut items = Vec::with_capacity(t.types.len());
                for a in &t.types {
                    items.push(self.type_of_at(*a)?);
                }

                self.types.tuple(&items).into()
            }
            ASLXTypeRef::NULLABLE => {
                let element = self.type_of_at(t.element)?;
                self.types.nullable(&element)
            }
            ASLXTypeRef::LITERAL => {
                let base = self.type_of_at(t.element)?;
                let value = match t.literal_kind {
                    0 => LiteralValue::String(t.literal_string.clone()),
                    1 => LiteralValue::Long(t.literal_integer),
                    2 => LiteralValue::Double(t.literal_real),
                    _ => LiteralValue::Bool(t.literal_bool),
                };
                self.types.literal(&base, value, &t.text)
            }
            ASLXTypeRef::UNION => {
                let mut members = Vec::with_capacity(t.types.len());
                for a in &t.types {
                    members.push(self.type_of_at(*a)?);
                }

                self.types.union(members)
            }
            ASLXTypeRef::RECORD => {
                let key = self.type_of_at(t.element)?;
                let value = self.type_of_at(t.second)?;
                self.types.record(&key, &value).into()
            }
            tag => return Err(ASLXException::one(format!("type {} has tag {}", index, tag))),
        };
        self.type_objects[index] = Some(made.clone());
        Ok(made)
    }

    fn fill(&mut self, j: usize) -> ASLXResult<()> {
        let d = self.definition(j);
        let d = &*d;
        let symbol = self.symbols[self.imports + j].clone().expect("every definition is made before it is filled");
        let container = if d.container >= 0 { Some(self.sym_at(d.container)?) } else { None };
        symbol.set_container(container);
        symbol.set_modifiers(Modifier(d.modifiers as u16));
        let file = self.file_of(d.file);
        symbol.set_file(file);
        match &symbol {
            Symbol::Type(r#type) => {
                r#type.set_inherited_type_parameters(d.inherited_type_parameters);
                r#type.set_own_arity(d.own_arity);
                r#type.set_is_shape(d.type_flags & 1 != 0);
                r#type.set_is_flags(d.type_flags & 2 != 0);
                let from = if d.instantiated_from >= 0 { Some(self.type_at(d.instantiated_from)?) } else { None };
                r#type.set_instantiated_from(from);
                let mut arguments = Vec::with_capacity(d.type_arguments.len());
                for a in &d.type_arguments {
                    arguments.push(self.type_of_at(*a)?);
                }

                r#type.set_type_arguments(arguments);
                let mut parameters = Vec::with_capacity(d.type_parameters.len());
                for p in &d.type_parameters {
                    parameters.push(self.type_parameter_at(*p)?);
                }

                r#type.set_type_parameters(parameters);
                let constructed = self.optional_type(d.constructed_self)?.and_then(|t| t.as_aggregate());
                if let Some(constructed) = &constructed {
                    constructed.set_constructed(r#type);
                }

                r#type.set_constructed_self(constructed);
                let base = self.optional_type(d.base_type)?;
                r#type.set_base_type(base);
                let mut interfaces = Vec::with_capacity(d.interfaces.len());
                for i in &d.interfaces {
                    interfaces.push(self.type_of_at(*i)?);
                }

                r#type.set_interfaces(interfaces);
                let backing = self.optional_type(d.backing_type)?;
                r#type.set_backing_type(backing);
                for member in &d.members {
                    let made = self.sym_at(*member)?;
                    r#type.members_mut().push(made);
                }

                r#type.set_attributes(d.attributes.iter().map(|name| attribute(name)).collect());
            }
            Symbol::TypeParameter(parameter) => {
                let base = self.optional_type(d.base_constraint)?;
                parameter.set_base_constraint(base);
                let mut faces = Vec::with_capacity(d.interface_constraints.len());
                for i in &d.interface_constraints {
                    faces.push(self.type_of_at(*i)?);
                }

                parameter.set_interface_constraints(faces);
            }
            Symbol::Field(field) => {
                let r#type = self.type_of_at(d.r#type)?;
                field.set_type(r#type);
                field.set_is_optional(d.field_flags & 1 != 0);
                field.set_slot_index(d.slot_index.clamp(-1, i32::MAX as i64) as i32);

                // A closed generic's storage sits among its generic's members, where the statics are laid out
                if d.field_flags & 2 != 0 {
                    if let Some(Symbol::Type(owner)) = field.container() {
                        let member = Symbol::Field(field.clone());
                        if !owner.members_ref().contains(&member) {
                            owner.members_mut().push(member);
                        }
                    }
                }
            }
            Symbol::Parameter(parameter) => {
                let r#type = self.type_of_at(d.r#type)?;
                parameter.set_type(r#type);
                parameter.set_mode(ParameterMode::from_index(d.mode as usize).unwrap_or_default());
                parameter.set_is_varargs(d.parameter_flags & 1 != 0);
                parameter.set_is_named(d.parameter_flags & 2 != 0);
                parameter.set_is_props_rest(d.parameter_flags & 4 != 0);
                parameter.set_group(d.group);
                parameter.set_group_label(d.group_label.clone());
                parameter.set_local_name(d.local_name.clone());
                let props = self.optional_type(d.group_props)?;
                parameter.set_group_props(props);
                parameter.set_default_value(default_of(d));
            }
            Symbol::Method(method) => {
                method.set_is_script_body(d.method_flags & 1 != 0);
                method.set_is_instantiation(d.method_flags & 2 != 0);
                method.set_is_indexer(d.method_flags & 4 != 0);
                method.set_is_indexer_set(d.method_flags & 8 != 0);
                method.set_is_compound_operator(d.method_flags & 16 != 0);
                method.set_is_implicit_conversion(d.method_flags & 32 != 0);
                method.set_is_property_get(d.method_flags & 64 != 0);
                method.set_is_property_set(d.method_flags & 128 != 0);
                let from = if d.instantiated_from >= 0 { Some(self.method_at(d.instantiated_from)?) } else { None };
                method.set_instantiated_from(from);
                let mut arguments = Vec::with_capacity(d.type_arguments.len());
                for a in &d.type_arguments {
                    arguments.push(self.type_of_at(*a)?);
                }

                method.set_type_arguments(arguments);
                method.set_operator(TokenKind::from_index(d.operator.max(0) as usize).unwrap_or(TokenKind::EndOfFile));
                let mut type_parameters = Vec::with_capacity(d.type_parameters.len());
                for p in &d.type_parameters {
                    type_parameters.push(self.type_parameter_at(*p)?);
                }

                method.set_type_parameters(type_parameters);
                let mut parameters = Vec::with_capacity(d.parameters.len());
                for p in &d.parameters {
                    parameters.push(self.parameter_at(*p)?);
                }

                method.set_parameters(parameters);
                let returns = self.type_of_at(d.return_type)?;
                method.set_return_type(returns);
                method.set_method_index(d.method_index.clamp(-1, i32::MAX as i64) as i32);
            }
            _ => {}
        }

        Ok(())
    }

    // A closed type the process had already: it gains the instantiations this program's code names
    fn complete(&mut self, j: usize) -> ASLXResult<()> {
        let Some(Symbol::Type(r#type)) = self.symbols[self.imports + j].clone() else { return Ok(()) };
        let d = self.definition(j);
        for member in &d.members {
            let made = self.sym_at(*member)?;
            let is_instantiation = matches!(&made, Symbol::Method(m) if m.is_instantiation());
            if is_instantiation && !r#type.members_ref().contains(&made) {
                r#type.share_member(made);
            }
        }

        Ok(())
    }

    // ---- natives, signatures, policy -----------------------------------------------------------------------------

    fn check_natives(&mut self) {
        let mut expected: Vec<(usize, String, String)> = Vec::new();
        for (i, symbol) in self.symbols.iter().enumerate() {
            if let Some(Symbol::Method(method)) = symbol {
                if (method.modifiers() & Modifier::Extern) != Modifier::None {
                    expected.push((i, method.qualified_name(), native_signature(method)));
                }
            }
        }

        let same = expected.len() == self.file.natives.len()
            && expected.iter().zip(&self.file.natives).all(|((index, name, signature), native)| {
                native.symbol as i64 == *index as i64 && native.name == *name && native.signature == *signature
            });
        if !same {
            self.problems.push("the natives list is not what the file's symbols declare".to_string());
            return;
        }

        // A host native is one the program's declarations make (the host's API); the library's are the runtime's own
        let Some(host) = self.host else { return };
        let Some(provided) = &host.natives else { return };
        let allowed: HashSet<(&str, &str)> = provided.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
        for (index, name, signature) in &expected {
            if *index < self.imports || allowed.contains(&(name.as_str(), signature.as_str())) {
                continue;
            }

            let offered: Vec<&str> = provided.iter().filter(|(n, _)| n == name).map(|(_, s)| s.as_str()).collect();
            self.problems.push(if offered.is_empty() {
                format!("needs {} — not provided by {}", signature, host.name)
            } else {
                format!("needs {} — {} provides {}", signature, host.name, offered.join(", "))
            });
        }
    }

    // An import's signature, now that it is found, is the one the file was compiled against
    fn check_signatures(&mut self) {
        for i in 0..self.imports {
            if self.file.imports[i].kind != ASLXImport::METHOD {
                continue;
            }

            if let Some(Symbol::Method(method)) = &self.symbols[i] {
                let signature = method.signature();
                if signature != self.file.imports[i].signature {
                    let path = self.path(i as i32);
                    self.problems.push(format!("needs {} — this runtime's library has {}", path, signature));
                }
            }
        }
    }

    fn check_policy(&mut self, module: &BytecodeModule) {
        let Some(host) = self.host else { return };
        if host.refused.is_empty() {
            return;
        }

        let mut reported: HashSet<String> = HashSet::new();
        let mut problems: Vec<String> = Vec::new();
        let mut refuse = |symbol: Option<Symbol>| {
            let Some(mut symbol) = symbol else { return };
            while let Symbol::Method(method) = &symbol {
                let Some(from) = method.instantiated_from() else { break };
                symbol = Symbol::Method(from);
            }

            while let Symbol::Type(r#type) = &symbol {
                let Some(from) = r#type.instantiated_from() else { break };
                symbol = Symbol::Type(from);
            }

            let qualified = symbol.qualified_name();
            if let Some(why) = host.why(&qualified) {
                if reported.insert(qualified.clone()) {
                    let what = match &symbol {
                        Symbol::Method(method) => native_signature(method),
                        _ => qualified,
                    };
                    problems.push(format!("uses {} — refused by {}: {}", what, host.name, why));
                }
            }
        };

        // Every native, wherever it is called from: they are what reach outside
        for native in &self.file.natives {
            refuse(self.symbols.get(native.symbol as usize).cloned().flatten());
        }

        // Everything the program's own code names
        let own: HashSet<&str> = self.file.files.iter().map(|s| s.as_str()).collect();
        for function in &module.functions {
            let function = function.borrow();
            let Some(file) = function.symbol().and_then(|s| s.file()) else { continue };
            if !own.contains(file.name()) {
                continue;
            }

            for block in &function.blocks {
                for ip in &block.borrow().instructions {
                    refuse(ip.symbol.clone());
                    refuse(ip.r#type.aggregate.clone().map(Symbol::Type));
                    if let Some(declared) = &ip.declared_type {
                        if let Some(aggregate) = declared.as_aggregate() {
                            refuse(Some(Symbol::Type(aggregate.definition())));
                        }
                    }

                    for operand in &ip.operands {
                        if operand.kind() == OperandKind::Symbol {
                            refuse(operand.symbol());
                        }
                    }
                }
            }
        }

        self.problems.extend(problems);
    }

    // ---- code ----------------------------------------------------------------------------------------------------

    fn bc(&mut self, t: &ASLXBytecodeType) -> ASLXResult<BytecodeType> {
        let aggregate = if t.aggregate >= 0 { Some(self.type_at(t.aggregate)?) } else { None };
        Ok(BytecodeType { kind: BYTECODE_KINDS[(t.kind as usize).min(8)], aggregate })
    }

    fn module(&mut self) -> ASLXResult<BytecodeModule> {
        let mut module = BytecodeModule::new(self.file.module_name.clone());
        let file = self.file.clone();
        for (f, source) in file.functions.iter().enumerate() {
            let debug = file.debug.as_ref().and_then(|d| d.get(f));
            let symbol = if source.symbol >= 0 { Some(self.method_at(source.symbol)?) } else { None };
            let function = module.add_function(symbol, source.name.clone());
            let mut made = function.borrow_mut();
            made.return_type = self.bc(&source.return_type)?;
            for (p, parameter) in source.parameter_types.iter().enumerate() {
                let parameter = self.bc(parameter)?;
                made.parameter_types.push(parameter);
                made.parameter_names.push(match debug.and_then(|d| d.parameter_names.get(p)) {
                    Some(name) => name.clone(),
                    None => format!("p{}", p),
                });
            }

            made.set_register_count(source.register_count);
            for b in 0..source.blocks.len() {
                let name = match debug.and_then(|d| d.block_names.get(b)) {
                    Some(name) => name.clone(),
                    None => format!("bb{}", b),
                };
                made.add_block(name);
            }

            let blocks = made.blocks.clone();
            drop(made);
            for (b, instructions) in source.blocks.iter().enumerate() {
                let mut list = Vec::with_capacity(instructions.len());
                for ip in instructions {
                    let mut made = BytecodeInstruction {
                        op: Op::from_u8(ip.op).unwrap_or(Op::Unreachable),
                        r#type: self.bc(&ip.r#type)?,
                        dispatches: ip.flags & ASLXInstruction::DISPATCHES != 0,
                        declared_type: if ip.declared_type >= 0 { Some(self.type_of_at(ip.declared_type)?) } else { None },
                        symbol: if ip.symbol >= 0 { Some(self.sym_at(ip.symbol)?) } else { None },
                        unwind: if ip.unwind >= 0 { Some(blocks[ip.unwind as usize].clone()) } else { None },
                        int_constant: ip.integer,
                        float_constant: ip.real,
                        text_constant: ip.text.clone(),
                        site_target: if ip.extras & ASLXInstruction::EXTRA_MEMBER != 0 {
                            let member: Rc<dyn std::any::Any> = Rc::new(ip.member.clone());
                            Some(member)
                        } else {
                            None
                        },
                        second_type: if ip.extras & ASLXInstruction::EXTRA_SECOND_TYPE != 0 {
                            self.bc(&ip.second_type)?
                        } else {
                            BytecodeType::default()
                        },
                        ..Default::default()
                    };
                    if ip.flags & ASLXInstruction::HAS_RESULT != 0 {
                        made.result = ip.result;
                        made.result_is_slot = ip.flags & ASLXInstruction::RESULT_IS_SLOT != 0;
                        made.result_slot_width = ip.result_slot_width;
                        made.result_slot_is_float = ip.flags & ASLXInstruction::RESULT_SLOT_IS_FLOAT != 0;
                    }

                    for operand in &ip.operands {
                        made.operands.push(match operand.kind {
                            ASLXOperand::NONE => BytecodeOperand::default(),
                            ASLXOperand::REGISTER => BytecodeOperand::register(operand.index),
                            ASLXOperand::PARAMETER => BytecodeOperand::parameter(operand.index),
                            ASLXOperand::BLOCK => BytecodeOperand::for_block(&blocks[operand.index as usize]),
                            ASLXOperand::SYMBOL => BytecodeOperand::for_symbol(self.sym_at(operand.index)?),
                            ASLXOperand::SLOT => BytecodeOperand::slot(operand.index, operand.width as i32, operand.is_float),
                            ASLXOperand::INTEGER => BytecodeOperand::immediate(operand.constant),
                            _ => BytecodeOperand::immediate_real(f64::from_bits(operand.constant as u64)),
                        });
                    }

                    for (value, target) in ip.case_values.iter().zip(&ip.case_blocks) {
                        made.case_values.push(*value);
                        made.case_targets.push(blocks[*target as usize].clone());
                    }

                    list.push(made);
                }

                let mut block = blocks[b].borrow_mut();
                block.instructions = list;
                block.freeze();
            }
        }

        for _ in 0..file.static_sites {
            module.claim_static_site();
        }

        Ok(module)
    }

    // A call passes what its method takes: as many values, each of a kind the parameter holds
    fn check_calls(&mut self, module: &BytecodeModule) {
        let mut bodies: HashMap<MethodSymbol, usize> = HashMap::new();
        for (i, function) in module.functions.iter().enumerate() {
            if let Some(symbol) = function.borrow().symbol() {
                bodies.entry(symbol.clone()).or_insert(i);
            }
        }

        for function in &module.functions {
            let function = function.borrow();
            for block in &function.blocks {
                for ip in &block.borrow().instructions {
                    if !matches!(ip.op, Op::Call | Op::CallVirt | Op::CallIface | Op::Invoke) {
                        continue;
                    }

                    let Some(Symbol::Method(callee)) = &ip.symbol else {
                        self.problems.push(format!("{}: a call names no method", function.name()));
                        return;
                    };

                    let values = ip.operands.iter().filter(|o| o.kind() != OperandKind::Block).count();
                    let takes = callee.parameters_ref().len() + if callee.is_static() { 0 } else { 1 };
                    if values != takes && !callee.parameters_ref().iter().any(|p| p.is_varargs()) && callee.intrinsic() == Intrinsic::None {
                        if let Some(target) = bodies.get(callee) {
                            let target_count = module.functions[*target].borrow().parameter_types.len();
                            if target_count != values {
                                self.problems.push(format!(
                                    "{}: a call to {} passes {} values, it takes {}",
                                    function.name(),
                                    callee.qualified_name(),
                                    values,
                                    target_count
                                ));
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    // The parameters a function takes by address, as the runtime reads them: a struct method's receiver, each ref or
    // out parameter
    fn address_parameters(method: Option<&MethodSymbol>) -> HashSet<usize> {
        let mut addresses = HashSet::new();
        let Some(method) = method else { return addresses };
        let container = method.container();
        let receiver = matches!(container, Some(Symbol::Type(_))) && !method.is_static();
        if receiver && matches!(&container, Some(Symbol::Type(t)) if t.aggregate_kind() == AggregateKind::Struct) {
            addresses.insert(0);
        }

        for (i, parameter) in method.parameters_ref().iter().enumerate() {
            if parameter.mode() != ParameterMode::Value {
                addresses.insert(usize::from(receiver) + i);
            }
        }

        addresses
    }

    // An address is only ever one: what a function reads or writes through is a local's, a field's, an element's or a
    // static's address, or a parameter it takes by address; and what it passes for a parameter taken by address is one
    // of those. A number never becomes a place to read or write.
    fn check_addresses(&mut self, module: &BytecodeModule) {
        let bodies: HashSet<MethodSymbol> = module.functions.iter().filter_map(|f| f.borrow().symbol().cloned()).collect();
        for function in &module.functions {
            let function = function.borrow();
            let own = Self::address_parameters(function.symbol());
            let mut made = HashSet::new();
            let mut structs = HashSet::new();
            let mut references = HashSet::new();
            for block in &function.blocks {
                for ip in &block.borrow().instructions {
                    if !ip.has_result() || ip.result_is_slot {
                        continue;
                    }

                    if matches!(ip.op, Op::Alloca | Op::FieldAddr | Op::ArrayAddr | Op::StaticAddr) {
                        made.insert(ip.result);
                    } else if ip.r#type.kind == BytecodeTypeKind::Struct && !Ops::is_comparison(ip.op) {
                        structs.insert(ip.result);
                    } else if (ip.r#type.kind == BytecodeTypeKind::Ptr || ip.op == Op::StringOf) && !Ops::is_comparison(ip.op) {
                        references.insert(ip.result);
                    }
                }
            }

            // A struct's value is where it is kept: a struct method is given it as its receiver; a local's slot is
            // passed as its address
            let is_address = |operand: &BytecodeOperand| match operand.kind() {
                OperandKind::Slot => true,
                OperandKind::Register => made.contains(&operand.index()) || structs.contains(&operand.index()),
                OperandKind::Parameter => {
                    own.contains(&(operand.index() as usize))
                        || function.parameter_types[operand.index() as usize].kind == BytecodeTypeKind::Struct
                }
                _ => false,
            };

            for block in &function.blocks {
                for ip in &block.borrow().instructions {
                    let through: Option<usize> = match ip.op {
                        Op::Load | Op::StructStore => Some(0),
                        Op::Store => Some(1),
                        _ => None,
                    };
                    if let Some(operand) = through.and_then(|t| ip.operands.get(t)) {
                        if operand.kind() == OperandKind::Parameter && !is_address(operand) {
                            self.problems.push(format!(
                                "{}: reads or writes through parameter {}, which it does not take by address",
                                function.name(),
                                operand.index()
                            ));
                            return;
                        }
                    }

                    // A function of the file's own (a native reads its values itself); a struct method's receiver
                    // may also be a box, a reference
                    if !matches!(ip.op, Op::Call | Op::CallVirt | Op::CallIface | Op::Invoke) {
                        continue;
                    }

                    let Some(Symbol::Method(callee)) = &ip.symbol else { continue };
                    if !bodies.contains(callee) {
                        continue;
                    }

                    let theirs = Self::address_parameters(Some(callee));
                    if theirs.is_empty() {
                        continue;
                    }

                    let receiver = matches!(callee.container(), Some(Symbol::Type(t)) if t.aggregate_kind() == AggregateKind::Struct)
                        && !callee.is_static();
                    let mut value = 0usize;
                    for operand in &ip.operands {
                        if operand.kind() == OperandKind::Block {
                            continue;
                        }

                        let boxed = receiver
                            && value == 0
                            && match operand.kind() {
                                OperandKind::Register => references.contains(&operand.index()),
                                OperandKind::Parameter => {
                                    function.parameter_types[operand.index() as usize].kind == BytecodeTypeKind::Ptr
                                        && !own.contains(&(operand.index() as usize))
                                }
                                _ => false,
                            };
                        if theirs.contains(&value) && !is_address(operand) && !boxed {
                            self.problems.push(format!(
                                "{}: passes {} a value that is no address for parameter {}, which it takes by address",
                                function.name(),
                                callee.qualified_name(),
                                value
                            ));
                            return;
                        }

                        value += 1;
                    }
                }
            }
        }
    }

    fn dynamic(&mut self, module: &mut BytecodeModule) -> ASLXResult<()> {
        let file = self.file.clone();
        for r#type in &file.constructed_bases {
            let made = self.type_at(*r#type)?;
            module.constructed_bases.insert(made);
        }

        for method in &file.dynamic_delegates {
            let made = self.method_at(*method)?;
            module.dynamic_delegates.insert(made);
        }

        for (method, parameters) in &file.dynamic_parameters {
            let key = self.method_at(*method)?;
            let mut list = Vec::with_capacity(parameters.len());
            for p in parameters {
                list.push(self.parameter_at(*p)?);
            }

            module.dynamic_parameters.insert(key, list);
        }

        for (method, overloads) in &file.dynamic_functions {
            let key = self.method_at(*method)?;
            let mut list = Vec::with_capacity(overloads.len());
            for o in overloads {
                list.push(self.method_at(*o)?);
            }

            module.dynamic_functions.insert(key, list);
        }

        for (r#type, name, overloads) in &file.dynamic_methods {
            let key = self.type_at(*r#type)?;
            let mut list = Vec::with_capacity(overloads.len());
            for o in overloads {
                list.push(self.method_at(*o)?);
            }

            module.dynamic_methods.insert((key, name.clone()), list);
        }

        for (name, overloads) in &file.dynamic_array_methods {
            let mut list = Vec::with_capacity(overloads.len());
            for o in overloads {
                list.push(self.method_at(*o)?);
            }

            module.dynamic_array_methods.insert(name.clone(), list);
        }

        for (name, overloads) in &file.dynamic_type_methods {
            let mut list = Vec::with_capacity(overloads.len());
            for o in overloads {
                list.push(self.method_at(*o)?);
            }

            module.dynamic_type_methods.insert(name.clone(), list);
        }

        Ok(())
    }
}

fn attribute(name: &str) -> Rc<AttributeSyntax> {
    Rc::new(AttributeSyntax {
        r#type: Some(TypeSyntax::NamedTypeSyntax(Rc::new(NamedTypeSyntax {
            span: Span::default(),
            segments: vec![NameSegment::new(name, Span::default(), Vec::new())],
        }))),
        ..Default::default()
    })
}

fn default_of(d: &ASLXDefinition) -> Option<Expression> {
    let literal = || match d.default_literal {
        1 => TokenKind::IntLiteral,
        2 => TokenKind::FloatLiteral,
        3 => TokenKind::DoubleLiteral,
        4 => TokenKind::StringLiteral,
        5 => TokenKind::CharLiteral,
        6 => TokenKind::True,
        7 => TokenKind::False,
        _ => TokenKind::Null,
    };
    let literal_expression =
        || Expression::LiteralExpression(Rc::new(LiteralExpression { span: Span::default(), literal: literal(), text: d.default_text.clone() }));

    match d.default_kind {
        1 => Some(literal_expression()),
        2 => Some(Expression::UnaryExpression(Rc::new(UnaryExpression {
            span: Span::default(),
            operator: TokenKind::Minus,
            operand: Some(literal_expression()),
        }))),
        3 => Some(Expression::NameExpression(Rc::new(NameExpression { name: "default".to_string(), ..Default::default() }))),
        _ => None,
    }
}

