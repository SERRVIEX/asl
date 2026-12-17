//! The compilation (and the fields of its second part, `compilation_shapes.rs`).
//!
//! A `Compilation` is shared — by the binders it makes, by the closures that infer a return type when
//! first asked, by every script compiled over a library — so it is a handle (`Rc` of
//! [`CompilationData`]) whose tables are in cells, and every method takes `&self`. No borrow of a
//! table is held across a call into a [`Binder`] or a [`TypeScope`], which call back in.
//!
//! The C#'s dictionaries keep the order things were added in, and what is found first (`FindType`
//! walks the modules), what is declared first and what runs first (the static initialisers) all
//! depend on it: those are an [`OrderedMap`] here, which keeps it the same way.
//!
//! Overloads of one C# name: `AddSource(file)` / `AddSource(name, text)` are [`Compilation::add_source`]
//! / [`Compilation::add_source_text`]; the private static `Release(TypeSymbol)` is `release_type`.

use std::borrow::Borrow;
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::{Rc, Weak};

use crate::diagnostics::{DiagId, DiagnosticBag, Note};
use crate::lexing::token_kind::TokenKind;
use crate::parsing::parser::Parser;
use crate::scripting::standard_library::StandardLibrary;
use crate::semantics::binder::Binder;
use crate::semantics::bound_tree::{AsyncInfo, BoundAnonymousMethod, BoundBlock, IteratorInfo};
use crate::semantics::builtins::{Builtins, Intrinsic};
use crate::semantics::conversion::Conversions;
use crate::semantics::instantiations::Instantiations;
use crate::semantics::literals::Literals;
use crate::bytecode::layout::Layout;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::semantics::owned::Owned;
use crate::semantics::r#type::{ASLType, TypeKind, TypeSystem};
use crate::semantics::symbol::{
    AggregateKind, EnumMemberSymbol, FieldSymbol, MethodSymbol, MethodSymbolData, ModuleSymbol, ParameterSymbol, Symbol, SymbolKind,
    TypeParameterSymbol, TypeSymbol,
};
use crate::semantics::type_scope::TypeScope;
use crate::source::{SourceFile, Span};
use crate::syntax::declarations::{
    AttributeSyntax, CompilationUnitSyntax, ConstructorDeclaration, ConversionDeclaration, DelegateDeclaration, EnumDeclaration, FieldDeclaration,
    MemberDeclaration, MethodDeclaration, OperatorDeclaration, ParameterSyntax, TypeDeclaration, TypeDeclarationKind, TypeParameterSyntax,
};
use crate::syntax::expressions::{Expression, LiteralExpression};
use crate::syntax::node::{Modifier, TypeSyntax};

/// One source file and what parsing it produced.
#[derive(Clone, Debug)]
pub struct ParsedFile {
    /// The file.
    pub file: Rc<SourceFile>,

    /// Its syntax.
    pub unit: Rc<CompilationUnitSyntax>,
}

impl ParsedFile {
    /// One source file and what parsing it produced.
    ///
    /// * `file` - The file.
    /// * `unit` - Its syntax.
    pub fn new(file: Rc<SourceFile>, unit: Rc<CompilationUnitSyntax>) -> ParsedFile {
        ParsedFile { file, unit }
    }

    /// The file.
    pub fn file(&self) -> Rc<SourceFile> {
        self.file.clone()
    }

    /// Its syntax.
    pub fn unit(&self) -> Rc<CompilationUnitSyntax> {
        self.unit.clone()
    }
}

/// A map that keeps the order its keys were first added in, as .NET's `Dictionary` does while nothing
/// is removed from it. Setting a key already there replaces its value where it stands.
#[derive(Clone, Debug)]
pub struct OrderedMap<K, V> {
    entries: Vec<(K, V)>,
    index: HashMap<K, usize>,
}

impl<K, V> Default for OrderedMap<K, V> {
    fn default() -> Self {
        OrderedMap { entries: Vec::new(), index: HashMap::new() }
    }
}

impl<K: Hash + Eq + Clone, V> OrderedMap<K, V> {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many entries it has.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The value of a key, if it has one.
    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.index.get(key).map(|&at| &self.entries[at].1)
    }

    /// Whether a key is in it.
    pub fn contains_key<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.index.contains_key(key)
    }

    /// Sets a key's value (the C#'s indexer): replaced where it stands when the key is there, added last when not.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(&at) = self.index.get(&key) {
            return Some(std::mem::replace(&mut self.entries[at].1, value));
        }

        self.index.insert(key.clone(), self.entries.len());
        self.entries.push((key, value));
        None
    }

    /// The keys, in order.
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.iter().map(|(k, _)| k)
    }

    /// The values, in order.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }

    /// The entries, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    /// Empties it.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }
}

/// Every file being compiled together, and the symbols they declare.
///
/// Declarations are collected in passes, and the order is forced by what each needs. Every type must
/// exist before any base type is resolved, or a class extending one declared later in the file
/// would fail. Every base type must be resolved before members are created, or a field of an
/// inherited type would not find it. And every member must exist before any body is bound, or a
/// method calling one declared below it would not see it.
///
/// That is the whole reason this is not one recursive walk: a language where declaration order does
/// not matter cannot be compiled in one.
#[derive(Clone)]
pub struct Compilation(pub Rc<CompilationData>);

/// What a [`Compilation`] holds.
pub struct CompilationData {
    files: RefCell<Vec<ParsedFile>>,
    modules: RefCell<OrderedMap<String, ModuleSymbol>>,
    pub(crate) type_files: RefCell<OrderedMap<TypeSymbol, ParsedFile>>,

    // Every generic type named with arguments, checked against its constraints once every declaration is in
    constrained: RefCell<Vec<(TypeSymbol, Vec<ASLType>, Span, Option<Rc<SourceFile>>)>>,
    pub(crate) bodies: RefCell<OrderedMap<MethodSymbol, BoundBlock>>,
    headers_resolved: RefCell<HashSet<TypeSymbol>>,
    field_initializers: RefCell<OrderedMap<TypeSymbol, MethodSymbol>>,
    pub(crate) static_initializers: RefCell<OrderedMap<TypeSymbol, MethodSymbol>>,
    closures: RefCell<HashMap<MethodSymbol, BoundAnonymousMethod>>,
    iterators: RefCell<HashMap<MethodSymbol, IteratorInfo>>,
    asyncs: RefCell<HashMap<MethodSymbol, AsyncInfo>>,

    builtins: Rc<HashMap<String, TypeSymbol>>,

    // What this compilation builds on: the standard library, compiled once and shared by every script
    library: Option<Compilation>,

    // Fields with no type written: being inferred (false) or done (true)
    inferred: RefCell<HashMap<FieldSymbol, bool>>,

    instantiations: RefCell<Option<Instantiations>>,

    // Made from a compiled file (image::linker): its static initialisers in the order the file gives them
    image_static_initializers: RefCell<Option<Vec<MethodSymbol>>>,

    aliases: RefCell<HashMap<TypeSymbol, Option<ASLType>>>,

    /// The types, interned.
    types: TypeSystem,

    /// The object literals' own types, one for each set of fields (`{ d: int, asd: string }`).
    object_types: RefCell<HashMap<String, TypeSymbol>>,

    /// Those of them not yet a member of the type that first used one (made while an overload was only tried).
    unplaced_object_types: RefCell<HashSet<TypeSymbol>>,

    /// Everything reported so far.
    diagnostics: RefCell<DiagnosticBag>,

    /// Whether the files added are judged by the language's lint; the standard library is not.
    lint: Cell<bool>,

    /// The classes this compilation declared, known once `release` has run; empty before.
    own_types: RefCell<Owned>,

    // (CompilationShapes) The shapes whose members are declared, and those whose included fields are being
    // gathered (a shape that includes itself, through others or not, is reported rather than read half made)
    pub(crate) members_declared: RefCell<HashSet<TypeSymbol>>,
    pub(crate) including: RefCell<HashSet<TypeSymbol>>,

    // Set only on a library made from its metadata catalog (image::runtime_catalog): its types are made as they are
    // first looked up. A compilation from source keeps its ordinary lookup.
    pub(crate) runtime_type_lookup: RefCell<Option<RuntimeTypeLookup>>,
}

/// Finds a library type by module, name and arity, making it from the metadata catalog the first time.
pub(crate) type RuntimeTypeLookup = Rc<dyn Fn(&str, &str, i32) -> Option<TypeSymbol>>;

impl std::ops::Deref for Compilation {
    type Target = CompilationData;

    fn deref(&self) -> &CompilationData {
        &self.0
    }
}

impl PartialEq for Compilation {
    fn eq(&self, other: &Compilation) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Compilation {}

// `ModuleFor` over a table, so the built-in types can be declared before the compilation exists
fn module_for_in(modules: &mut OrderedMap<String, ModuleSymbol>, name: &str) -> ModuleSymbol {
    if let Some(module) = modules.get(name) {
        return module.clone();
    }

    let module = ModuleSymbol::new(name);
    modules.insert(name.to_string(), module.clone());

    // Its parents too, so `Lib.Words.Shout(...)` walks from `Lib`
    if let Some(dot) = name.rfind('.') {
        if dot > 0 {
            module_for_in(modules, &name[..dot]);
        }
    }

    module
}

impl Compilation {
    /// The name of the function that makes a type's attributes; a member's is this, `$` and its name.
    pub const ATTRIBUTES_FUNCTION: &'static str = "$attributes";

    fn blank(types: TypeSystem, builtins: Rc<HashMap<String, TypeSymbol>>, library: Option<Compilation>, modules: OrderedMap<String, ModuleSymbol>) -> Compilation {
        Compilation(Rc::new(CompilationData {
            files: RefCell::new(Vec::new()),
            modules: RefCell::new(modules),
            type_files: RefCell::new(OrderedMap::new()),
            constrained: RefCell::new(Vec::new()),
            bodies: RefCell::new(OrderedMap::new()),
            headers_resolved: RefCell::new(HashSet::new()),
            field_initializers: RefCell::new(OrderedMap::new()),
            static_initializers: RefCell::new(OrderedMap::new()),
            closures: RefCell::new(HashMap::new()),
            iterators: RefCell::new(HashMap::new()),
            asyncs: RefCell::new(HashMap::new()),
            builtins,
            library,
            inferred: RefCell::new(HashMap::new()),
            instantiations: RefCell::new(None),
            image_static_initializers: RefCell::new(None),
            aliases: RefCell::new(HashMap::new()),
            types,
            object_types: RefCell::new(HashMap::new()),
            unplaced_object_types: RefCell::new(HashSet::new()),
            diagnostics: RefCell::new(DiagnosticBag::new()),
            lint: Cell::new(true),
            own_types: RefCell::new(Owned::new(Vec::new())),
            members_declared: RefCell::new(HashSet::new()),
            including: RefCell::new(HashSet::new()),
            runtime_type_lookup: RefCell::new(None),
        }))
    }

    /// Whether two handles are on the same compilation.
    pub fn ptr_eq(a: &Compilation, b: &Compilation) -> bool {
        Rc::ptr_eq(&a.0, &b.0)
    }

    /// The types, interned.
    pub fn types(&self) -> TypeSystem {
        self.types.clone()
    }

    /// The object literals' own types not yet a member of the type that first used one (made while an overload was
    /// only tried), to change.
    pub(crate) fn unplaced_object_types_mut(&self) -> RefMut<'_, HashSet<TypeSymbol>> {
        self.unplaced_object_types.borrow_mut()
    }

    /// The library this compilation builds on, or null.
    pub fn library(&self) -> Option<Compilation> {
        self.library.clone()
    }

    /// System.Attribute: what every attribute extends (None without the standard library).
    pub(crate) fn attribute_type(&self) -> Option<TypeSymbol> {
        self.modules().get(Builtins::SYSTEM_MODULE).and_then(|system| system.types().into_iter().find(|t| t.name() == "Attribute"))
    }

    /// The generic instantiations made so far: the library's, when there is one, so every
    /// script over it shares them.
    pub fn instantiations(&self) -> Instantiations {
        if let Some(library) = &self.library {
            return library.instantiations();
        }

        self.instantiations.borrow_mut().get_or_insert_with(Instantiations::new).clone()
    }

    /// The types the language declares for itself, by name.
    pub fn built_in_types(&self) -> &HashMap<String, TypeSymbol> {
        &self.builtins
    }

    /// Everything reported so far.
    pub fn diagnostics(&self) -> Ref<'_, DiagnosticBag> {
        self.diagnostics.borrow()
    }

    /// [`Compilation::diagnostics`], to report into.
    pub fn diagnostics_mut(&self) -> RefMut<'_, DiagnosticBag> {
        self.diagnostics.borrow_mut()
    }

    /// The modules declared, by name.
    pub fn modules(&self) -> Ref<'_, OrderedMap<String, ModuleSymbol>> {
        self.modules.borrow()
    }

    /// One module declared, by its name (the C#'s `Modules.TryGetValue`).
    pub fn module_named(&self, name: &str) -> Option<ModuleSymbol> {
        self.modules.borrow().get(name).cloned()
    }

    /// The files being compiled.
    pub fn files(&self) -> Vec<ParsedFile> {
        self.files.borrow().clone()
    }

    /// Whether the files added are judged by the language's lint (`Linter`); the standard library is not.
    pub fn lint(&self) -> bool {
        self.lint.get()
    }

    /// Sets [`Compilation::lint`].
    pub fn set_lint(&self, value: bool) {
        self.lint.set(value);
    }

    /// The classes this compilation declared (nested and generated ones too), known once
    /// [`Compilation::release`] has run; empty before.
    pub fn own_types(&self) -> Owned {
        self.own_types.borrow().clone()
    }

    /// The types this compilation's own files declare, while it is being compiled.
    pub fn declared_types(&self) -> Vec<TypeSymbol> {
        self.type_files.borrow().keys().cloned().collect()
    }

    /// Every static initialiser, each after the ones whose statics it reads.
    ///
    /// Statics belong to whoever is running the program, so whoever that is has to fill them in.
    /// Skipping it leaves every static reading as its zero — and a `const int Side = 16` that reads
    /// as nothing makes the loops using it do nothing at all, silently.
    ///
    /// Running them in the order they were declared does the same thing for the same reason: an
    /// initialiser built out of another module's consts, run before that module's, reads them as their
    /// zero. So they come out in dependency order instead — see `compilation_static_order.rs`. The library's
    /// come first regardless, having nothing of a script's to read.
    pub fn static_initializers(&self) -> Vec<MethodSymbol> {
        if let Some(image) = self.image_static_initializers.borrow().as_ref() {
            return image.clone();
        }

        let mut all = match &self.library {
            Some(library) => library.static_initializers(),
            None => Vec::new(),
        };

        all.extend(self.in_dependency_order());
        all
    }

    /// Whether this compilation was made from a compiled file rather than from source.
    pub fn is_from_image(&self) -> bool {
        self.image_static_initializers.borrow().is_some()
    }

    /// Takes what a compiled file defines: its modules (each replacing the library's of its name), the
    /// order its static initialisers run in, and the classes it declared (what is forgotten once it is gone).
    pub fn adopt_image(&self, modules: Vec<ModuleSymbol>, static_initializers: Vec<MethodSymbol>, own: Vec<TypeSymbol>) {
        for module in modules {
            self.modules.borrow_mut().insert(module.name().to_string(), module);
        }

        *self.image_static_initializers.borrow_mut() = Some(static_initializers);
        *self.own_types.borrow_mut() = Owned::new(own);
    }

    /// Every bound body, by the method that owns it: the library's too, over one.
    pub fn bodies(&self) -> OrderedMap<MethodSymbol, BoundBlock> {
        let Some(library) = &self.library else {
            return self.bodies.borrow().clone();
        };

        let mut all = library.bodies();
        for (method, body) in self.bodies.borrow().iter() {
            all.insert(method.clone(), body.clone());
        }

        all
    }

    /// Creates a compilation with the language's own types already declared.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Compilation {
        let types = TypeSystem::new();
        let mut modules = OrderedMap::new();
        let builtins = Builtins::declare(&types, &mut |name: &str| module_for_in(&mut modules, name));
        Compilation::blank(types, Rc::new(builtins), None, modules)
    }

    /// Creates a compilation of a script's own files over a library compiled already (the C#'s
    /// `Compilation(Compilation library)`).
    ///
    /// * `library` - The library: its modules, types and bodies are this compilation's too.
    ///
    /// Only the script's files are parsed, declared and bound here; every name the library declares is
    /// found in its modules, which this one starts with. What is the library's stays the library's: a
    /// body, an initialiser, a closure is looked up here first and there after. That is what lets every
    /// script share one copy of the library instead of carrying its own.
    pub fn with_library(library: Compilation) -> Compilation {
        let types = library.types();
        let builtins = library.builtins.clone();
        let modules = library.modules.borrow().clone();
        Compilation::blank(types, builtins, Some(library), modules)
    }

    /// Parses a file and adds it.
    ///
    /// * `file` - The file.
    pub fn add_source(&self, file: Rc<SourceFile>) {
        let lint = self.lint() && !StandardLibrary::owns(&file);
        let unit = Parser::parse_lint(&file, &mut self.diagnostics_mut(), lint);
        self.files.borrow_mut().push(ParsedFile::new(file, Rc::new(unit)));
    }

    /// Parses files and adds them, in the order given, their diagnostics as one parse after another would
    /// have reported them.
    ///
    /// * `files` - The files.
    ///
    /// The C# parses four or more on every core, each into a bag of its own; here they are parsed one
    /// after another, into bags of their own all the same, so what is reported is the same.
    pub fn add_sources(&self, files: &[Rc<SourceFile>]) {
        if files.len() < 4 {
            for file in files {
                self.add_source(file.clone());
            }

            return;
        }

        let mut parsed = Vec::with_capacity(files.len());
        let mut bags = Vec::with_capacity(files.len());
        for file in files {
            let mut bag = self.diagnostics().fork();
            let lint = self.lint() && !StandardLibrary::owns(file);
            let unit = Parser::parse_lint(file, &mut bag, lint);
            bags.push(bag);
            parsed.push(ParsedFile::new(file.clone(), Rc::new(unit)));
        }

        for (bag, file) in bags.into_iter().zip(parsed) {
            self.diagnostics_mut().absorb(bag);
            self.files.borrow_mut().push(file);
        }
    }

    /// Parses text as a file and adds it (the C#'s `AddSource(string name, string text)`).
    ///
    /// * `name` - What to call it.
    /// * `text` - Its contents.
    pub fn add_source_text(&self, name: &str, text: &str) {
        self.add_source(Rc::new(SourceFile::new(name, text)));
    }

    // The type files as they stand, to walk while the table may grow
    fn type_file_list(&self) -> Vec<(TypeSymbol, ParsedFile)> {
        self.type_files.borrow().iter().map(|(t, f)| (t.clone(), f.clone())).collect()
    }

    /// Runs every declaration pass.
    ///
    /// Returns whether nothing was reported as an error.
    pub fn declare(&self) -> bool {
        for file in self.files() {
            self.declare_types(&file);
        }

        // Every type's parameters before any base list, because a base may name a generic declared
        // in another file — and `implements IMap<TKey, TValue>` cannot be resolved until IMap knows
        // how many arguments it takes.
        for (r#type, file) in self.type_file_list() {
            self.resolve_type_parameters(&r#type, &file);
        }

        for (r#type, file) in self.type_file_list() {
            self.resolve_base_types(&r#type, &file);
        }

        // The shapes first, each then the object type of its fields: a literal or a written `{ ... }` with the same fields
        // is that shape
        for (r#type, file) in self.type_file_list().into_iter().filter(|(t, _)| t.is_shape()) {
            self.declare_members(&r#type, &file);
            let fields: Vec<(String, bool, ASLType)> = r#type
                .members_ref()
                .iter()
                .filter_map(|m| match m {
                    Symbol::Field(f) => Some((f.name().to_string(), f.is_optional(), f.r#type())),
                    _ => None,
                })
                .collect();
            let key = Self::object_type_key(&fields);
            self.object_types.borrow_mut().entry(key).or_insert(r#type.clone());
        }

        for (r#type, file) in self.type_file_list().into_iter().filter(|(t, _)| !t.is_shape()) {
            self.declare_members(&r#type, &file);
        }

        for (r#type, file) in self.type_file_list().into_iter().filter(|(t, _)| t.aggregate_kind() == AggregateKind::Struct) {
            self.check_struct_fields(&r#type, &file);
        }

        for file in self.files() {
            self.check_imports(&file);
        }

        !self.diagnostics().has_errors()
    }

    /// Binds every method body, once every name is known.
    ///
    /// Returns whether nothing was reported as an error.
    ///
    /// Separate from [`Compilation::declare`] because a body may name anything the whole compilation
    /// declares, in any file and in any order — so not one of them can be looked at until all of the
    /// declarations are in.
    pub fn bind_bodies(&self) -> bool {
        for (r#type, file) in self.type_file_list() {
            if !r#type.is_built_in() {
                self.check_overrides(&r#type, &file);
                self.check_class(&r#type, &file);
            }
        }

        self.check_constraints();

        // Fields with no type written first (`const Styles = StyleSheet.Create(...)`): their initializers bound once, in
        // the order written, so every body after sees their types
        for (r#type, _file) in self.type_file_list() {
            if r#type.is_built_in() {
                continue;
            }

            let inferred: Vec<FieldSymbol> = r#type
                .members_ref()
                .iter()
                .filter_map(|m| match m {
                    Symbol::Field(f) if f.is_inferred() => Some(f.clone()),
                    _ => None,
                })
                .collect();
            for field in inferred {
                self.infer_now(&field);
            }
        }

        for (r#type, file) in self.type_file_list() {
            if r#type.is_built_in() {
                continue;
            }

            // A copy, because binding a closure adds a generated type to the member list.
            let methods: Vec<MethodSymbol> = r#type
                .members_ref()
                .iter()
                .filter_map(|m| match m {
                    Symbol::Method(method) => Some(method.clone()),
                    _ => None,
                })
                .collect();
            for method in methods {
                let Some(body) = method.body() else {
                    continue;
                };

                let mut binder = Binder::new(self.clone(), file.clone(), Some(r#type.clone()), Some(method.clone()));
                let bound = binder.bind_body(&body);
                self.bodies.borrow_mut().insert(method, bound);
            }

            self.bind_initializers(&r#type, &file, false);
            self.bind_initializers(&r#type, &file, true);
            self.bind_attribute_functions(&r#type, &file);
            self.bind_creation_function(&r#type, &file);
        }

        // The types the bodies named (`new Repo<string>()`)
        self.check_constraints();
        !self.diagnostics().has_errors()
    }

    /// Records the body of one anonymous method's generated invoke.
    ///
    /// * `invoke` - The generated method.
    /// * `closure` - What it came from.
    ///
    /// Registered rather than reached, because the generator has to know which captures map to which
    /// fields before it walks the body — a captured local is a field of the receiver there, not a
    /// slot in a frame that has gone.
    pub fn add_closure(&self, invoke: &MethodSymbol, closure: &BoundAnonymousMethod) {
        let body = closure.body();
        self.closures.borrow_mut().insert(invoke.clone(), closure.clone());
        if let Some(body) = body {
            self.bodies.borrow_mut().insert(invoke.clone(), body);
        }
    }

    /// Records the state machine one iterator method becomes.
    ///
    /// * `method` - The method that yielded.
    /// * `info` - Its machine.
    pub fn add_iterator(&self, method: &MethodSymbol, info: IteratorInfo) {
        self.iterators.borrow_mut().insert(method.clone(), info);
    }

    /// The state machine one method becomes, when it is an iterator.
    ///
    /// * `method` - The method.
    ///
    /// Returns its machine, or null when it does not yield.
    pub fn iterator_for(&self, method: &MethodSymbol) -> Option<IteratorInfo> {
        let own = self.iterators.borrow().get(method).cloned();
        own.or_else(|| self.library.as_ref().and_then(|l| l.iterator_for(method)))
    }

    /// Records the state machine one async function becomes.
    ///
    /// * `method` - The async function.
    /// * `info` - Its machine.
    pub fn add_async(&self, method: &MethodSymbol, info: AsyncInfo) {
        self.asyncs.borrow_mut().insert(method.clone(), info);
    }

    /// The state machine one method becomes, when it is async.
    ///
    /// * `method` - The method.
    ///
    /// Returns its machine, or null when it is not async.
    pub fn async_for(&self, method: &MethodSymbol) -> Option<AsyncInfo> {
        let own = self.asyncs.borrow().get(method).cloned();
        own.or_else(|| self.library.as_ref().and_then(|l| l.async_for(method)))
    }

    /// Lets go of what only compiling needs, once the script's bytecode is made: the syntax
    /// trees, the bound bodies, and the symbols' ties to the syntax they came from.
    ///
    /// The symbols stay — names, types, members, layouts are what a running script and its host ask
    /// about — and so does each file's text, which an error's line is read from. Everything else was
    /// most of what a compiled script held on to, for every file of the standard library.
    pub fn release(&self) {
        // Made from a compiled file: nothing of source to let go of, and its classes are known already
        if self.is_from_image() {
            return;
        }

        // Kept: what to forget from the shared tables once the script is gone
        let mut own = Vec::new();
        let declared = self.declared_types();
        for r#type in &declared {
            Self::collect(r#type, &mut own);
        }

        *self.own_types.borrow_mut() = Owned::new(own);
        for r#type in &declared {
            Self::release_type(r#type);
        }

        *self.bodies.borrow_mut() = OrderedMap::new();
        self.release_syntax_state();
        self.closures.borrow_mut().clear();
        self.closures.borrow_mut().shrink_to_fit();
        self.iterators.borrow_mut().clear();
        self.iterators.borrow_mut().shrink_to_fit();
        self.asyncs.borrow_mut().clear();
        self.asyncs.borrow_mut().shrink_to_fit();
    }

    /// Cuts the ties that hold this compilation's own symbols to each other, once nothing will read them again (its
    /// script disposed, its compiled file written): a member's container, a type's members. The C# leaves a graph
    /// that holds itself to its collector; here each tie is a strong reference, so a script's symbols, made and
    /// dropped hundreds of times, would each stay. The library's symbols are not touched.
    pub fn cut_cycles(&self) {
        let owned = self.own_types();
        for r#type in owned.types() {
            Self::cut_type(r#type);
        }
    }

    fn cut_type(r#type: &TypeSymbol) {
        r#type.set_container(None);
        for parameter in r#type.type_parameters() {
            parameter.set_container(None);
        }

        let members = std::mem::take(&mut *r#type.members_mut());
        for member in members {
            match &member {
                Symbol::Method(method) => {
                    for parameter in method.parameters() {
                        parameter.set_container(None);
                    }

                    for parameter in method.type_parameters() {
                        parameter.set_container(None);
                    }

                    method.set_instantiated_from(None);
                    member.base().set_container(None);
                }
                Symbol::Type(nested) if nested != r#type => Self::cut_type(nested),
                _ => member.base().set_container(None),
            }
        }
    }

    /// Lets go of the syntax a library no longer needs, keeping its bound bodies: what a script
    /// built on it generates its bytecode from.
    pub fn release_syntax(&self) {
        // Its aliases resolved first: a script naming one (`GestureResponderEvent`) means the type it names
        for r#type in self.declared_types() {
            if let Some(declaration) = r#type.declaration() {
                if let Some(aliased) = &declaration.alias_of {
                    if declaration.type_parameters.is_empty() {
                        self.alias_target(&r#type, aliased);
                    }
                }
            }
        }

        for r#type in self.declared_types() {
            Self::release_type(&r#type);
        }

        self.release_syntax_state();
    }

    // The library keeps its bound bodies for later generic instantiations, not the syntax that
    // produced them. Closure bodies and inferred field values otherwise keep a second tree alive.
    fn release_syntax_state(&self) {
        for closure in self.closures.borrow().values() {
            if closure.body().is_some() {
                closure.set_syntax(None);
            }
        }

        self.files.borrow_mut().clear();
        self.files.borrow_mut().shrink_to_fit();
        *self.type_files.borrow_mut() = OrderedMap::new();
        self.headers_resolved.borrow_mut().clear();
        self.headers_resolved.borrow_mut().shrink_to_fit();
        self.members_declared.borrow_mut().clear();
        self.members_declared.borrow_mut().shrink_to_fit();
        self.including.borrow_mut().clear();
        self.including.borrow_mut().shrink_to_fit();
        self.inferred.borrow_mut().clear();
        self.inferred.borrow_mut().shrink_to_fit();
        self.constrained.borrow_mut().clear();
        self.constrained.borrow_mut().shrink_to_fit();
    }

    /// The anonymous method one generated invoke came from.
    ///
    /// * `invoke` - The generated method.
    ///
    /// Returns the closure, or null when the method is an ordinary one.
    pub fn closure_for(&self, invoke: &MethodSymbol) -> Option<BoundAnonymousMethod> {
        let own = self.closures.borrow().get(invoke).cloned();
        own.or_else(|| self.library.as_ref().and_then(|l| l.closure_for(invoke)))
    }

    /// The method that runs a type's field initialisers.
    ///
    /// * `type` - The type.
    ///
    /// Returns the generated method, or null when it declares no initialised field.
    ///
    /// A generated method rather than something the generator open-codes, because it has to run for
    /// every base in the chain and running it is an ordinary call — which is also what makes the
    /// order right: base first, then derived, then the constructor, so a constructor sees the
    /// declared values and can overwrite them.
    pub fn field_initializer_for(&self, r#type: &TypeSymbol) -> Option<MethodSymbol> {
        let own = self.field_initializers.borrow().get(r#type).cloned();
        own.or_else(|| self.library.as_ref().and_then(|l| l.field_initializer_for(r#type)))
    }

    /// The method that runs a type's static field initialisers.
    ///
    /// * `type` - The type.
    ///
    /// Returns the generated method, or null.
    pub fn static_initializer_for(&self, r#type: &TypeSymbol) -> Option<MethodSymbol> {
        let own = self.static_initializers.borrow().get(r#type).cloned();
        own.or_else(|| self.library.as_ref().and_then(|l| l.static_initializer_for(r#type)))
    }

    /// What a library's alias names, once its syntax is gone (null: not one of its aliases).
    pub fn known_alias(&self, alias: &TypeSymbol) -> Option<ASLType> {
        let own = self.aliases.borrow().get(alias).cloned().flatten();
        own.or_else(|| self.library.as_ref().and_then(|l| l.known_alias(alias)))
    }

    /// The type an alias names (`type Direction = "row" | "column";`), resolved where it was written, once. A type
    /// that names itself is reported and is the error type.
    pub fn alias_target(&self, alias: &TypeSymbol, aliased: &TypeSyntax) -> ASLType {
        let known = self.aliases.borrow().get(alias).cloned();
        if let Some(known) = known {
            if let Some(known) = known {
                return known;
            }

            self.diagnostics_mut().error(
                DiagId::UnresolvedName,
                alias.span(),
                format!("'{}' names itself", alias.name()),
                alias.file().as_ref(),
            );
            return self.types.error();
        }

        self.aliases.borrow_mut().insert(alias.clone(), None);
        let file = self.type_files.borrow().get(alias).cloned();
        let target = match file {
            Some(file) => TypeScope::new(self.clone(), file, Self::container_type(Symbol::Type(alias.clone())), None).resolve_type(aliased),
            None => self.types.error(),
        };
        self.aliases.borrow_mut().insert(alias.clone(), Some(target.clone()));
        target
    }

    /// The bound tree of one method, once [`Compilation::bind_bodies`] has run.
    ///
    /// * `method` - The method.
    ///
    /// Returns its body, or null when it has none.
    pub fn body_of(&self, method: &MethodSymbol) -> Option<BoundBlock> {
        let own = self.bodies.borrow().get(method).cloned();
        own.or_else(|| self.library.as_ref().and_then(|l| l.body_of(method)))
    }

    /// Finds a module a file may name.
    ///
    /// * `name` - The module's simple name.
    /// * `file` - The file naming it.
    ///
    /// Returns the module, or null.
    ///
    /// A simple name reaches a module only when the file's own module or one of its imports leads
    /// there, or when a module of exactly that name exists. Otherwise `System.Text` written in a
    /// file that imported nothing would resolve, and the import list would be decorative.
    pub fn find_module_named(&self, name: &str, file: &ParsedFile) -> Option<ModuleSymbol> {
        if let Some(direct) = self.module_named(name) {
            return Some(direct);
        }

        // A prefix of the file's own module or of something it imported: `module System.Text` makes
        // `System` name the module the file is nested in.
        for candidate in Self::reachable(file) {
            let head = match candidate.find('.') {
                Some(dot) => &candidate[..dot],
                None => candidate.as_str(),
            };
            if head == name {
                if let Some(found) = self.module_named(head) {
                    return Some(found);
                }
            }
        }

        None
    }

    /// The static members a file's imports made reachable without qualification.
    ///
    /// * `file` - The file.
    /// * `name` - The member's name.
    ///
    /// Returns the members, or empty.
    ///
    /// `import { Limit, Version } from Lib.Box;` names two members of a type, not two types, and
    /// this is what makes both readable bare. Only a static member: an instance one has no receiver
    /// here, so importing it could never produce something to read.
    pub fn imported_members(&self, file: &ParsedFile, name: &str) -> Vec<Symbol> {
        let mut found: Vec<Symbol> = Vec::new();
        let not_script_body = |m: &Symbol| !matches!(m, Symbol::Method(method) if method.is_script_body());

        // What the module declared outside any class, in this file or another of it: called by its bare
        // name (the binder checks who may)
        if let Some(own) = self.module_named(&file.unit.module_name.join(".")) {
            // This file's own first, so its helpers win over a sibling's of the same name
            if let Some(mine) = own.find_any(&Self::loose_type_name(file)) {
                found.extend(mine.members_ref().iter().filter(|m| m.is_static() && not_script_body(m) && m.name() == name).cloned());
            }

            if found.is_empty() {
                for holder in own.types().into_iter().filter(Self::is_loose_holder) {
                    found.extend(
                        holder.members_ref().iter().filter(|m| m.is_static() && not_script_body(m) && m.name() == name).cloned(),
                    );
                }
            }
        }

        for import in &file.unit.imports {
            if import.names.is_empty() || !import.names.iter().any(|n| n == name) {
                continue;
            }

            // `import { View } from React.Native` names a module's own function
            if let Some(from) = self.module_named(&import.parts.join(".")) {
                for holder in from.types().into_iter().filter(Self::is_loose_holder) {
                    found.extend(
                        holder
                            .members_ref()
                            .iter()
                            .filter(|m| {
                                m.is_static()
                                    && (m.modifiers() & (Modifier::Public | Modifier::Internal)) != Modifier::None
                                    && m.name() == name
                            })
                            .cloned(),
                    );
                }
            }

            // `import { Limit } from Lib.Box` names Box's member; the module is everything but the
            // last segment.
            let Some((r#type, module)) = import.parts.split_last() else {
                continue;
            };

            if let Some(definition) = self.module_named(&module.join(".")).and_then(|owner| owner.find_any(r#type)) {
                found.extend(definition.members_ref().iter().filter(|m| m.is_static() && m.name() == name).cloned());
            }
        }

        found
    }

    /// Finds a type by its qualified or simple name.
    ///
    /// * `name` - The name to look for.
    /// * `arity` - How many type arguments it was written with, or -1 for any: `Func<int>`
    ///   and `Func<int, int>` are two types of one name.
    ///
    /// Returns the type, or null.
    pub fn find_type(&self, name: &str, arity: i32) -> Option<TypeSymbol> {
        let modules: Vec<ModuleSymbol> = self.modules.borrow().values().cloned().collect();
        for module in &modules {
            if let Some(r#type) = self.find_type_in(module.name(), name, arity) {
                return Some(r#type);
            }
        }

        let last_dot = name.rfind('.')?;
        self.find_type_in(&name[..last_dot], &name[last_dot + 1..], arity)
    }

    /// A type of one module by name and arity (-1 for any): over a library made from its metadata catalog, one of
    /// the library's not made yet is made now.
    pub(crate) fn find_type_in(&self, module: &str, name: &str, arity: i32) -> Option<TypeSymbol> {
        let owner = self.module_named(module)?;
        let mut catalog = Some(self.clone());
        while let Some(at) = &catalog {
            if at.runtime_type_lookup.borrow().is_some() {
                break;
            }

            catalog = at.library();
        }

        let lookup = catalog.and_then(|c| c.runtime_type_lookup.borrow().clone());
        let Some(lookup) = lookup else { return owner.find(name, arity) };

        // Find falls back to another arity: the library's type of the arity asked for is made first, so that
        // fallback is not taken over it (an arity left out prefers the non-generic one, as Find does)
        let inherited = lookup(module, name, arity);
        let found = owner.find(name, arity);
        let preferred = if arity < 0 { 0 } else { arity };
        if found.as_ref().is_some_and(|t| t.own_arity() == preferred) {
            return found;
        }

        if inherited.as_ref().is_some_and(|t| t.own_arity() == preferred) {
            return inherited;
        }

        found.or(inherited)
    }

    /// Whether a type is one of these holders rather than something somebody wrote.
    ///
    /// * `type` - The type.
    ///
    /// Returns whether it holds a file's loose members.
    pub fn is_loose_holder(r#type: &TypeSymbol) -> bool {
        r#type.name().starts_with("$file$")
    }

    /// A field with no type written given its type now, if it has not been: what lets one module's
    /// `const Styles = { color: TextDim }` name another file's `const TextDim = "#9a9a9a";` in any order.
    ///
    /// Returns false when it is being worked out now: it was read in its own initializer.
    pub(crate) fn infer_now(&self, field: &FieldSymbol) -> bool {
        if let Some(done) = self.inferred.borrow().get(field) {
            return *done;
        }

        if !field.is_inferred() {
            return true;
        }

        let Some(Symbol::Type(r#type)) = field.container() else {
            return true;
        };

        let Some(file) = self.type_files.borrow().get(&r#type).cloned() else {
            return true;
        };

        // Read while its initializer is bound, it is the error type: no use of it goes on as a value of no type
        self.inferred.borrow_mut().insert(field.clone(), false);
        field.set_type(self.types().error());
        let mut binder = Binder::new(self.clone(), file, Some(r#type), None);
        binder.infer_field(field);
        self.inferred.borrow_mut().insert(field.clone(), true);
        true
    }

    /// The object type with these fields (one for each set of fields, in any order), made the first time it is
    /// needed; a new one belongs to nothing till a binder places it.
    pub(crate) fn object_type(&self, fields: &[(String, bool, ASLType)], container: Option<TypeSymbol>, file: Option<Rc<SourceFile>>) -> TypeSymbol {
        let key = Self::object_type_key(fields);
        if let Some(shape) = self.object_types.borrow().get(&key) {
            return shape.clone();
        }

        let name = if fields.is_empty() {
            "{}".to_string()
        } else {
            let written: Vec<String> =
                fields.iter().map(|(name, optional, r#type)| format!("{}{}: {}", name, if *optional { "?" } else { "" }, r#type)).collect();
            format!("{{ {} }}", written.join(", "))
        };

        let shape = TypeSymbol::new(name, AggregateKind::Class);
        shape.set_container(container.map(Symbol::Type));
        shape.set_modifiers(Modifier::Public);
        shape.set_is_shape(true);
        shape.set_file(file.clone());
        for (field, optional, r#type) in fields {
            // An optional one may be not there: a value type made nullable, as a declared shape's is (DeclareFields)
            let held = if *optional && !r#type.is_error() { self.types.nullable(r#type) } else { r#type.clone() };
            let symbol = FieldSymbol::new(field.clone(), held);
            symbol.set_container(Some(Symbol::Type(shape.clone())));
            symbol.set_modifiers(Modifier::Public);
            symbol.set_is_optional(*optional);
            symbol.set_file(file.clone());
            shape.members_mut().push(Symbol::Field(symbol));
        }

        self.object_types.borrow_mut().insert(key, shape.clone());
        self.unplaced_object_types.borrow_mut().insert(shape.clone());
        shape
    }

    /// A generic type named with arguments (`Repo<Mob>`): checked against its constraints later.
    pub(crate) fn note_constrained(&self, r#type: &TypeSymbol, arguments: &[ASLType], span: Span, file: Option<Rc<SourceFile>>) {
        if !r#type.type_parameters().is_empty() {
            self.constrained.borrow_mut().push((r#type.clone(), arguments.to_vec(), span, file));
        }
    }

    fn object_type_key(fields: &[(String, bool, ASLType)]) -> String {
        let mut sorted: Vec<&(String, bool, ASLType)> = fields.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        sorted
            .iter()
            .map(|(name, optional, r#type)| format!("{}{}:{}", name, if *optional { "?" } else { "" }, r#type))
            .collect::<Vec<_>>()
            .join(",")
    }

    // A symbol's container when it is a type
    fn container_type(symbol: Symbol) -> Option<TypeSymbol> {
        match symbol.container() {
            Some(Symbol::Type(outer)) => Some(outer),
            _ => None,
        }
    }

    // Every import a file writes, whether or not anything uses it: from a module or a type there is, each
    // name one it has (a type, or a function or field of its own; a class's statics), none private to another module,
    // and no name from two places
    fn check_imports(&self, file: &ParsedFile) {
        let own = file.unit.module_name.join(".");
        let mut named: HashMap<String, String> = HashMap::new();
        for import in &file.unit.imports {
            if import.parts.is_empty() {
                continue;
            }

            let path = import.parts.join(".");
            let module = self.module_named(&path);
            let mut outer: Option<ModuleSymbol> = None;
            let holder = if module.is_none() && import.parts.len() > 1 {
                outer = self.module_named(&import.parts[..import.parts.len() - 1].join("."));
                outer.as_ref().and_then(|o| o.find_any(&import.parts[import.parts.len() - 1]))
            } else {
                None
            };

            if module.is_none() && holder.is_none() {
                self.diagnostics_mut().error(
                    DiagId::UnknownModule,
                    import.span,
                    format!("'{path}' is not a module, nor a type in one"),
                    Some(&file.file),
                );
                continue;
            }

            for name in &import.names {
                // From a class: its statics, and the types of the module it is in (`import { Ref, useRef } from
                // React.Hooks` takes Ref from React, as a name resolves)
                let mut found: Vec<Symbol> = Vec::new();
                if let Some(module) = &module {
                    if let Some(r#type) = module.find_any(name) {
                        found.push(Symbol::Type(r#type));
                    }

                    for holder in module.types().into_iter().filter(Self::is_loose_holder) {
                        found.extend(holder.members_ref().iter().filter(|m| m.is_static() && m.name() == name).cloned());
                    }
                } else if let Some(holder) = &holder {
                    found.extend(holder.members_ref().iter().filter(|m| m.is_static() && m.name() == name).cloned());
                    if let Some(sibling) = outer.as_ref().and_then(|o| o.find_any(name)) {
                        found.push(Symbol::Type(sibling));
                    }
                }

                if found.is_empty() {
                    self.diagnostics_mut().error(
                        DiagId::UnknownName,
                        import.names_span,
                        format!("'{name}' is not in {path}"),
                        Some(&file.file),
                    );
                    continue;
                }

                // A module's own function or field with no modifier is the module's files' alone
                if module.is_some()
                    && own != path
                    && found
                        .iter()
                        .all(|s| !matches!(s, Symbol::Type(_)) && (s.modifiers() & (Modifier::Public | Modifier::Internal)) == Modifier::None)
                {
                    self.diagnostics_mut().error(
                        DiagId::Inaccessible,
                        import.names_span,
                        format!("'{name}' is private to {path}: only its own files see it"),
                        Some(&file.file),
                    );
                    continue;
                }

                if let Some(first) = named.get(name) {
                    if *first != path {
                        self.diagnostics_mut().error(
                            DiagId::DuplicateDeclaration,
                            import.names_span,
                            format!("'{name}' is imported from both {first} and {path}"),
                            Some(&file.file),
                        );
                        continue;
                    }
                }

                named.insert(name.clone(), path.clone());
            }
        }
    }

    fn collect(r#type: &TypeSymbol, into: &mut Vec<TypeSymbol>) {
        into.push(r#type.clone());
        let nested: Vec<TypeSymbol> = r#type
            .members_ref()
            .iter()
            .filter_map(|m| match m {
                Symbol::Type(t) if t != r#type && t.instantiated_from().is_none() => Some(t.clone()),
                _ => None,
            })
            .collect();
        for inner in nested {
            Self::collect(&inner, into);
        }
    }

    fn release_type(r#type: &TypeSymbol) {
        r#type.set_declaration(None);
        r#type.set_syntax(None);
        let members = r#type.members();
        for member in &members {
            match member {
                Symbol::Method(method) => method.set_body(None),
                Symbol::Field(field) => {
                    field.set_initializer(None);
                    field.set_inferred_initializer(None);
                }
                Symbol::Type(nested) if nested != r#type => Self::release_type(nested),
                _ => {}
            }
        }
    }

    fn bind_initializers(&self, r#type: &TypeSymbol, file: &ParsedFile, statics: bool) {
        let mut binder = Binder::new(self.clone(), file.clone(), Some(r#type.clone()), None);
        let body = binder.bind_field_initializers(statics);
        if body.statements().is_empty() {
            return;
        }

        let method = MethodSymbol::new(SymbolKind::Method, if statics { "$staticinit" } else { "$init" });
        method.set_container(Some(Symbol::Type(r#type.clone())));
        method.set_span(r#type.span());
        method.set_file(Some(file.file()));
        method.set_modifiers(Modifier::Internal | if statics { Modifier::Static } else { Modifier::None });
        method.set_return_type(self.types.void());

        r#type.members_mut().push(Symbol::Method(method.clone()));
        self.bodies.borrow_mut().insert(method.clone(), body);
        let mut initializers = if statics { self.static_initializers.borrow_mut() } else { self.field_initializers.borrow_mut() };
        initializers.insert(r#type.clone(), method);
    }

    // What each declaration's attributes make, as a function reflection calls: `$attributes` for the type,
    // `$attributes$hp` for its member `hp` (a property's two accessors, and overloads, one function: the first written)
    fn bind_attribute_functions(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        // Each declaration's attributes, and the function they are read through: the type's, a member's, a method's
        // parameter's (`$attributes$heal$0`); none for an enum member's, which are checked and read by nothing
        let mut declarations: Vec<(Option<String>, Vec<Rc<AttributeSyntax>>)> = Vec::new();
        let own = r#type.attributes();
        if !own.is_empty() {
            declarations.push((Some(Self::ATTRIBUTES_FUNCTION.to_string()), own));
        }

        let members: Vec<Symbol> = r#type.members_ref().clone();
        for member in members {
            if matches!(member, Symbol::Field(_) | Symbol::Method(_)) {
                let attributes = member.attributes();
                if !attributes.is_empty() {
                    declarations.push((Some(format!("{}${}", Self::ATTRIBUTES_FUNCTION, member.name())), attributes));
                }
            }

            if matches!(member, Symbol::EnumMember(_)) {
                let attributes = member.attributes();
                if !attributes.is_empty() {
                    declarations.push((None, attributes));
                }
            }

            if let Symbol::Method(method) = &member {
                for parameter in method.parameters().iter().filter(|p| !p.attributes().is_empty()) {
                    let name = format!("{}${}${}", Self::ATTRIBUTES_FUNCTION, method.name(), parameter.ordinal());
                    declarations.push((Some(name), parameter.attributes()));
                }
            }
        }

        // An overload's are checked as the first's are, and read through the first's function
        let mut made = HashSet::new();
        for (name, attributes) in declarations {
            let function = self.attribute_function(Some(r#type), file, name.as_deref().unwrap_or(Self::ATTRIBUTES_FUNCTION), &attributes);
            let mut binder = Binder::new(self.clone(), file.clone(), Some(r#type.clone()), Some(function.clone()));
            if let Some(body) = binder.bind_attributes(&attributes) {
                if let Some(name) = name {
                    if made.insert(name) {
                        r#type.members_mut().push(Symbol::Method(function.clone()));
                        self.bodies.borrow_mut().insert(function, body);
                    }
                }
            }
        }
    }

    /// Checks the attributes written on a parameter of a function made in a body (`(@Tag x) => ...`), which nothing
    /// reads.
    ///
    /// * `type` - The type the body is in.
    /// * `file` - The file.
    /// * `attributes` - The attributes, as written.
    pub(crate) fn check_attributes(&self, r#type: Option<&TypeSymbol>, file: &ParsedFile, attributes: &[Rc<AttributeSyntax>]) {
        if !attributes.is_empty() {
            let function = self.attribute_function(r#type, file, Self::ATTRIBUTES_FUNCTION, attributes);
            Binder::new(self.clone(), file.clone(), r#type.cloned(), Some(function)).bind_attributes(attributes);
        }
    }

    // The static function a declaration's attributes are made in: `return [new Tag(...), ...];`
    fn attribute_function(&self, r#type: Option<&TypeSymbol>, file: &ParsedFile, name: &str, attributes: &[Rc<AttributeSyntax>]) -> MethodSymbol {
        let element: ASLType = match self.attribute_type() {
            Some(attribute) => self.types.aggregate(&attribute, &[]).into(),
            None => self.types.any(),
        };
        let function = MethodSymbol::new(SymbolKind::Method, name);
        function.set_container(r#type.map(|t| Symbol::Type(t.clone())));
        function.set_span(attributes[0].span);
        function.set_file(Some(file.file()));
        function.set_modifiers(Modifier::Internal | Modifier::Static);
        function.set_return_type(self.types.array_of(&element).into());
        function
    }

    // A program's class as reflection makes it (Types.createInstance): its `$create(arguments)`, generated only when
    // the program asks for one. Not the library's own classes, nor one that cannot be made: abstract, static, generic.
    fn bind_creation_function(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        if self.library.is_none()
            || r#type.aggregate_kind() != AggregateKind::Class
            || !r#type.type_parameters().is_empty()
            || (r#type.modifiers() & (Modifier::Abstract | Modifier::Static)) != Modifier::None
            || r#type.name().contains('$')
            || r#type.name().contains('<')
        {
            return;
        }

        let function = MethodSymbol::new(SymbolKind::Method, Binder::CREATE_FUNCTION);
        function.set_container(Some(Symbol::Type(r#type.clone())));
        function.set_span(r#type.span());
        function.set_file(Some(file.file()));
        function.set_modifiers(Modifier::Internal | Modifier::Static);
        function.set_return_type(self.types.any());
        let arguments = ParameterSymbol::new(Binder::CREATE_ARGUMENTS, self.types.array_of(&self.types.any()).into(), 0);
        arguments.set_container(Some(Symbol::Method(function.clone())));
        function.set_parameters(vec![arguments]);

        // What it could not make is left out quietly: it is no code of the program's
        let reported = self.diagnostics().count();
        let mut binder = Binder::new(self.clone(), file.clone(), Some(r#type.clone()), Some(function.clone()));
        let body = binder.bind_creation(r#type);
        if let Some(body) = body.filter(|_| self.diagnostics().count() == reported) {
            r#type.members_mut().push(Symbol::Method(function.clone()));
            self.bodies.borrow_mut().insert(function, body);
        }

        self.diagnostics_mut().truncate_to(reported);
    }

    /// Every type argument meets what its parameter asks: `Repo<string>` of a
    /// `class Repo<T extends Entity>` is an error where it is written.
    fn check_constraints(&self) {
        let conversions = Conversions::new(self.types());
        let constrained = std::mem::take(&mut *self.constrained.borrow_mut());
        for (r#type, arguments, span, file) in &constrained {
            let parameters = r#type.type_parameters();
            for (parameter, argument) in parameters.iter().zip(arguments.iter()) {
                // An argument that is itself a type parameter answers to its own constraints, checked where it is given
                if argument.is_error() || argument.kind() == TypeKind::TypeParameter {
                    continue;
                }

                let mut wanted: Vec<ASLType> = Vec::new();
                if let Some(base_type) = parameter.base_constraint() {
                    wanted.push(base_type);
                }

                wanted.extend(parameter.interface_constraints());
                for constraint in &wanted {
                    let needed = self.types.substitute(constraint, arguments);
                    if !needed.is_error() && !conversions.has_implicit(argument, &needed) {
                        self.diagnostics_mut().error(
                            DiagId::ConstraintNotMet,
                            *span,
                            format!("'{}' is not a '{}', which '{}' asks of '{}'", argument, needed, r#type.name(), parameter.name()),
                            file.as_ref(),
                        );
                    }
                }
            }
        }
    }

    // A member's access as it is written ("public" when none is)
    fn access(member: &Symbol) -> &'static str {
        let modifiers = member.modifiers();
        if (modifiers & Modifier::Private) != Modifier::None {
            "private"
        } else if (modifiers & Modifier::Protected) != Modifier::None {
            "protected"
        } else if (modifiers & Modifier::Internal) != Modifier::None {
            "internal"
        } else {
            "public"
        }
    }

    // A type's methods, as they stand
    fn methods_of(r#type: &TypeSymbol) -> Vec<MethodSymbol> {
        r#type
            .members_ref()
            .iter()
            .filter_map(|m| match m {
                Symbol::Method(method) => Some(method.clone()),
                _ => None,
            })
            .collect()
    }

    /// What a class promises: a struct extends nothing, nothing extends a `final` class, and a class that is not
    /// `abstract` has a body for every abstract method it inherits and every member its interfaces declare.
    fn check_class(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        let f = Some(&file.file);
        let has = |modifiers: Modifier, flags: Modifier| (modifiers & flags) != Modifier::None;

        // What it extends is a class; what it implements, interfaces
        if r#type.aggregate_kind() == AggregateKind::Class {
            if let Some(not_class) = r#type.base_symbol().filter(|b| !b.is_built_in() && b.aggregate_kind() != AggregateKind::Class) {
                let note = if not_class.aggregate_kind() == AggregateKind::Interface {
                    format!("an interface is implemented: 'implements {}'", not_class.name())
                } else {
                    "a class extends a class".to_string()
                };
                self.diagnostics_mut()
                    .error(
                        DiagId::BaseNotClass,
                        r#type.span(),
                        format!("'{}' extends '{}', which is not a class", r#type.name(), not_class.name()),
                        f,
                    )
                    .push(Note::new(Span::default(), note));
            }
        }

        if matches!(r#type.aggregate_kind(), AggregateKind::Class | AggregateKind::Struct) {
            for face in r#type.interfaces() {
                if let Some(other) = face.as_aggregate().map(|a| a.definition()).filter(|d| d.aggregate_kind() != AggregateKind::Interface) {
                    let note = if other.aggregate_kind() == AggregateKind::Class {
                        format!("a class is extended: 'extends {}'", other.name())
                    } else {
                        "only an interface is implemented".to_string()
                    };
                    self.diagnostics_mut()
                        .error(
                            DiagId::NotAnInterface,
                            r#type.span(),
                            format!("'{}' implements '{}', which is not an interface", r#type.name(), other.name()),
                            f,
                        )
                        .push(Note::new(Span::default(), note));
                }
            }
        }

        for method in Self::methods_of(r#type) {
            if r#type.aggregate_kind() == AggregateKind::Interface && method.is_static() {
                self.diagnostics_mut()
                    .error(
                        DiagId::StaticOnInterface,
                        method.span(),
                        format!("'{}' is static, and an interface's members are its objects'", method.name()),
                        f,
                    )
                    .push(Note::new(Span::default(), "put it on a class, or leave 'static' out"));
            }

            if r#type.aggregate_kind() == AggregateKind::Interface && method.body().is_some() {
                self.diagnostics_mut()
                    .error(
                        DiagId::BodyInInterface,
                        method.span(),
                        format!("'{}' has a body, and an interface only names what its classes write", method.name()),
                        f,
                    )
                    .push(Note::new(
                        Span::default(),
                        format!(
                            "end it with ';' ('function {}(...);') and write the body in each class that implements '{}', or make '{}' an abstract class",
                            method.name(),
                            r#type.name(),
                            r#type.name()
                        ),
                    ));
            }

            if has(method.modifiers(), Modifier::Private) && has(method.modifiers(), Modifier::Virtual | Modifier::Abstract) {
                self.diagnostics_mut()
                    .error(
                        DiagId::PrivateVirtual,
                        method.span(),
                        format!("'{}' is private, so nothing outside '{}' could replace it", method.name(), r#type.name()),
                        f,
                    )
                    .push(Note::new(Span::default(), "make it protected (or public), or leave 'virtual' and 'abstract' out"));
            }

            // A method of a class or struct is written with its body, unless it is abstract or the host's
            if matches!(r#type.aggregate_kind(), AggregateKind::Class | AggregateKind::Struct)
                && method.kind() == SymbolKind::Method
                && !method.is_property_get()
                && !method.is_property_set()
                && method.body().is_none()
                && method.intrinsic() == Intrinsic::None
                && !has(method.modifiers(), Modifier::Abstract | Modifier::Extern)
                && !method.name().starts_with('$')
                && !r#type.is_shape()
            {
                self.diagnostics_mut()
                    .error(DiagId::MissingBody, method.span(), format!("'{}' has no body", method.name()), f)
                    .push(Note::new(Span::default(), "give it one, or make it 'abstract' (in an abstract class) or 'extern' (the host's)"));
            }
        }

        if r#type.aggregate_kind() == AggregateKind::Struct {
            if let Some(struct_base) = r#type.base_symbol().filter(|b| !b.is_built_in()) {
                self.diagnostics_mut()
                    .error(
                        DiagId::StructHasBase,
                        r#type.span(),
                        format!("a struct cannot extend anything, and '{}' extends '{}'", r#type.name(), struct_base.name()),
                        f,
                    )
                    .push(Note::new(
                        Span::default(),
                        "a struct is a value of its own; make it a class to extend one, or implement an interface",
                    ));
            }
        }

        if let Some(parent) = r#type.base_symbol().filter(|b| !b.is_built_in() && has(b.modifiers(), Modifier::Final)) {
            self.diagnostics_mut()
                .error(
                    DiagId::ExtendsFinal,
                    r#type.span(),
                    format!("'{}' extends '{}', which is final", r#type.name(), parent.name()),
                    f,
                )
                .push(Note::new(
                    Span::default(),
                    format!("a final class is not extended; take 'final' off '{}', or hold one instead of extending it", parent.name()),
                ));
        }

        if r#type.aggregate_kind() != AggregateKind::Class || has(r#type.modifiers(), Modifier::Abstract) {
            return;
        }

        let mut chain: Vec<TypeSymbol> = Vec::new();
        let mut at = Some(r#type.clone());
        while let Some(level) = at.filter(|l| !l.is_built_in()) {
            at = level.base_symbol();
            chain.push(level);
        }

        // Somewhere in the class or above it, a body for this name and parameter count
        let has_body = |wanted: &MethodSymbol| {
            chain.iter().any(|level| {
                Self::methods_of(level).iter().any(|m| {
                    m.name() == wanted.name()
                        && m.parameters_ref().len() == wanted.parameters_ref().len()
                        && (m.modifiers() & (Modifier::Abstract | Modifier::Extern)) != Modifier::Abstract
                        && (m.modifiers() & Modifier::Abstract) == Modifier::None
                })
            })
        };

        // Its own abstract methods: a class that can be made cannot leave one without a body
        for method in Self::methods_of(r#type).into_iter().filter(|m| has(m.modifiers(), Modifier::Abstract)) {
            self.diagnostics_mut()
                .error(
                    DiagId::AbstractInConcrete,
                    method.span(),
                    format!("'{}' is abstract, and '{}' is not", method.name(), r#type.name()),
                    f,
                )
                .push(Note::new(Span::default(), format!("make '{}' abstract, or give '{}' a body", r#type.name(), method.name())));
        }

        for level in chain.iter().skip(1) {
            for method in Self::methods_of(level).into_iter().filter(|m| has(m.modifiers(), Modifier::Abstract)) {
                if !has_body(&method) {
                    self.diagnostics_mut()
                        .error(
                            DiagId::AbstractInConcrete,
                            r#type.span(),
                            format!("'{}' does not write '{}.{}', which is abstract", r#type.name(), level.name(), method.name()),
                            f,
                        )
                        .push(Note::new(
                            Span::default(),
                            format!(
                                "add 'public override function {}(...)' to '{}', or make '{}' abstract",
                                method.name(),
                                r#type.name(),
                                r#type.name()
                            ),
                        ));
                }
            }
        }

        // Every interface it or a base names, and the interfaces those extend
        let mut interfaces: Vec<TypeSymbol> = Vec::new();
        let mut pending: Vec<ASLType> = chain.iter().flat_map(|level| level.interfaces()).collect();
        while let Some(next) = pending.pop() {
            if let Some(face) = next.as_aggregate().map(|a| a.definition()).filter(|d| d.aggregate_kind() == AggregateKind::Interface) {
                if !interfaces.contains(&face) {
                    pending.extend(face.interfaces());
                    interfaces.push(face);
                }
            }
        }

        for face in &interfaces {
            for member in Self::methods_of(face).into_iter().filter(|m| !m.is_static()) {
                if !has_body(&member) {
                    let what = if member.is_property_get() || member.is_property_set() {
                        format!("the property '{}'", member.name())
                    } else {
                        format!("'{}'", member.name())
                    };
                    self.diagnostics_mut()
                        .error(
                            DiagId::NotImplemented,
                            r#type.span(),
                            format!("'{}' implements '{}' and does not write {}", r#type.name(), face.name(), what),
                            f,
                        )
                        .push(Note::new(Span::default(), format!("add {} to '{}', as '{}' declares it", what, r#type.name(), face.name())));
                }
            }
        }
    }

    fn check_overrides(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        let replaceable = Modifier::Virtual | Modifier::Abstract | Modifier::Override;
        for method in Self::methods_of(r#type) {
            if (method.modifiers() & Modifier::Override) == Modifier::None {
                continue;
            }

            let mut plain: Option<MethodSymbol> = None;
            let mut replaces = false;

            // Up the chain, ending at the root every class has (toString, equals, getHashCode...)
            let mut chain: Vec<TypeSymbol> = Vec::new();
            let mut at = r#type.base_symbol();
            while let Some(level) = at {
                at = level.base_symbol();
                chain.push(level);
            }

            if let Some(root) = self.builtins.get(Builtins::ROOT_NAME) {
                if !chain.contains(root) {
                    chain.push(root.clone());
                }
            }

            for at in &chain {
                if replaces {
                    break;
                }

                for other in Self::methods_of(at) {
                    if other.name() != method.name() || other.parameters_ref().len() != method.parameters_ref().len() {
                        continue;
                    }

                    if (other.modifiers() & replaceable) != Modifier::None {
                        // Reached as the one it replaces is, so it is as open as that one
                        let access = Modifier::Public | Modifier::Private | Modifier::Protected | Modifier::Internal;
                        if (method.modifiers() & access) != (other.modifiers() & access) {
                            let (mine, theirs) = (Self::access(&Symbol::Method(method.clone())), Self::access(&Symbol::Method(other.clone())));
                            self.diagnostics_mut()
                                .error(
                                    DiagId::OverrideAccess,
                                    method.span(),
                                    format!(
                                        "'{}' is {}, and '{}.{}', which it overrides, is {}",
                                        method.name(),
                                        mine,
                                        at.name(),
                                        other.name(),
                                        theirs
                                    ),
                                    Some(&file.file),
                                )
                                .push(Note::new(Span::default(), format!("make it {theirs}")));
                        }

                        replaces = true;
                        break;
                    }

                    if plain.is_none() {
                        plain = Some(other);
                    }
                }
            }

            if replaces {
                continue;
            }

            let owner = plain.as_ref().and_then(|p| p.container()).map(|c| c.name().to_string()).unwrap_or_default();
            let message = match &plain {
                Some(plain) => format!(
                    "'{}' overrides '{}.{}', which is not virtual: calls through '{}' would never reach it",
                    method.name(),
                    owner,
                    plain.name(),
                    owner
                ),
                None => format!(
                    "'{}' overrides nothing: no base class of '{}' has a '{}' to replace",
                    method.name(),
                    r#type.name(),
                    method.name()
                ),
            };
            let note = match &plain {
                Some(plain) => format!("mark '{}.{}' virtual, or leave 'override' out", owner, plain.name()),
                None => "leave 'override' out".to_string(),
            };
            self.diagnostics_mut()
                .error(DiagId::NothingToOverride, method.span(), message, Some(&file.file))
                .push(Note::new(Span::default(), note));
        }
    }

    fn reachable(file: &ParsedFile) -> Vec<String> {
        let mut names = vec![file.unit.module_name.join(".")];
        names.extend(file.unit.imports.iter().map(|import| import.parts.join(".")));
        names
    }

    fn module_for(&self, name: &str) -> ModuleSymbol {
        module_for_in(&mut self.modules.borrow_mut(), name)
    }

    // A module this compilation's files declare into: its own copy of a library module (holding the
    // library's types too), so declaring never changes the library every other script shares
    fn own_module_for(&self, parts: &[String]) -> ModuleSymbol {
        let name = parts.join(".");
        let mut module = self.module_for(&name);
        if let Some(library) = &self.library {
            let shared = library.module_named(&name);
            if shared.as_ref().is_some_and(|shared| *shared == module) {
                let shared = shared.unwrap();
                module = ModuleSymbol::new(name.clone());
                for r#type in shared.types() {
                    module.declare(&r#type);
                }

                self.modules.borrow_mut().insert(name, module.clone());
            }
        }

        module
    }

    /// Creates a symbol for every type, so that nothing later has to care about declaration order.
    fn declare_types(&self, file: &ParsedFile) {
        let module = self.own_module_for(&file.unit.module_name);

        for declaration in &file.unit.types {
            self.declare_type(declaration, &Symbol::Module(module.clone()), file);
        }

        self.declare_loose_members(&module, file);
    }

    /// Gathers what a file declared straight in its module into a type of its own.
    ///
    /// * `module` - The module.
    /// * `file` - The file.
    ///
    /// **So a module of functions is a module of functions.** A file that says
    /// `public static Widget Toolbar(...)` with no class around it used to parse and then vanish:
    /// everything downstream works from a type, and a loose member belongs to none. Wrapping them in one
    /// keeps every later pass exactly as it was — members, binding, generation — and costs the author
    /// nothing, which is the whole point of writing a page as a set of functions.
    ///
    /// **One per file, not one per module.** Binding a member needs the file's imports, and two
    /// files of the same module import different things — a shared holder would resolve one file's names
    /// in the other's scope. The name cannot be written by hand, so nothing collides with it and nobody
    /// has to know it is there.
    fn declare_loose_members(&self, module: &ModuleSymbol, file: &ParsedFile) {
        let loose: Vec<MemberDeclaration> = file
            .unit
            .types
            .iter()
            .filter(|d| {
                !matches!(
                    d,
                    MemberDeclaration::TypeDeclaration(_) | MemberDeclaration::EnumDeclaration(_) | MemberDeclaration::DelegateDeclaration(_)
                )
            })
            .cloned()
            .collect();

        if loose.is_empty() {
            return;
        }

        // A function or field outside any class belongs to its module and to nothing that has instances:
        // static, with a body of its own. Who sees it: `private` (the default) its module, every file of
        // it; `internal` its module's family (all of System, for the library); `public` anyone who
        // imports it (`import { View } from React.Native;`) or names it (`React.Native.View`)
        let seen_flags = Modifier::Public | Modifier::Private | Modifier::Internal;
        let allowed_flags = Modifier::Async | Modifier::Const | seen_flags;
        for member in &loose {
            // A module's `const` field: set once by its initializer, read-only after (final)
            let allowed = if matches!(member, MemberDeclaration::FieldDeclaration(_)) { allowed_flags | Modifier::Final } else { allowed_flags };
            let outside = member.modifiers() & !allowed;
            if outside != Modifier::None {
                self.diagnostics_mut()
                    .error(
                        DiagId::ModifierOutsideClass,
                        member.span(),
                        format!("'{}' does not apply outside a class", outside.to_string().to_lowercase().replace(',', "")),
                        Some(&file.file),
                    )
                    .push(Note::new(
                        Span::default(),
                        "a function outside a class belongs to its module: it is static and has a body; \
                         'public', 'private' or 'internal' say who sees it",
                    ));
            }

            let seen = member.modifiers() & seen_flags;
            member.set_modifiers(
                (member.modifiers() & allowed & !seen_flags) | Modifier::Static | if seen == Modifier::None { Modifier::Private } else { seen },
            );
        }

        let holder = TypeDeclaration {
            name: Self::loose_type_name(file),
            kind: TypeDeclarationKind::Class,
            modifiers: Cell::new(Modifier::Public | Modifier::Static),
            members: loose,
            name_span: file.unit.module_span,
            ..Default::default()
        };

        self.declare_type(&MemberDeclaration::TypeDeclaration(Rc::new(holder)), &Symbol::Module(module.clone()), file);
    }

    /// What a file's loose members are gathered under.
    ///
    /// Starts with `$`, which no identifier may, so it is a name only the compiler can say — the
    /// same trick `$init` and `$staticinit` use. The file's path is in it (its folders and name, without the
    /// extension), so two files of one name in different folders (every UI's `App.asl`, compiled as one program)
    /// have holders of their own; the separators and dots become `$`, as a qualified name is split at its dots.
    fn loose_type_name(file: &ParsedFile) -> String {
        let mut name = file.file.name().replace('\\', "/");

        // `Path.GetExtension`: from the last dot of the last segment, when something follows it
        let segment_start = name.rfind('/').map_or(0, |at| at + 1);
        if let Some(dot) = name[segment_start..].rfind('.').map(|at| at + segment_start) {
            if dot + 1 < name.len() {
                name.truncate(dot);
            }
        }

        format!("$file${}", name.replace(['/', '.'], "$"))
    }

    fn declare_type(&self, declaration: &MemberDeclaration, container: &Symbol, file: &ParsedFile) {
        let kind = match declaration {
            MemberDeclaration::TypeDeclaration(t) if t.kind == TypeDeclarationKind::Struct => AggregateKind::Struct,
            MemberDeclaration::TypeDeclaration(t) if t.kind == TypeDeclarationKind::Interface => AggregateKind::Interface,
            MemberDeclaration::TypeDeclaration(_) => AggregateKind::Class,
            MemberDeclaration::EnumDeclaration(_) => AggregateKind::Enum,
            MemberDeclaration::DelegateDeclaration(_) => AggregateKind::Delegate,
            _ => return,
        };

        let as_type = match declaration {
            MemberDeclaration::TypeDeclaration(t) => Some(t.clone()),
            _ => None,
        };

        let r#type = TypeSymbol::new(declaration.name(), kind);
        r#type.set_container(Some(container.clone()));
        r#type.set_span(declaration.name_span());
        r#type.set_file(Some(file.file()));
        r#type.set_modifiers(declaration.modifiers());
        r#type.set_attributes(declaration.attributes().to_vec());
        r#type.set_is_shape(as_type.as_ref().is_some_and(|t| t.is_shape));
        r#type.set_declaration(as_type.clone());
        r#type.set_syntax(Some(declaration.clone()));
        r#type.set_own_arity(match declaration {
            MemberDeclaration::TypeDeclaration(generic) => generic.type_parameters.len() as i32,
            MemberDeclaration::DelegateDeclaration(generic) => generic.type_parameters.len() as i32,
            _ => 0,
        });

        match container {
            Symbol::Module(module) => {
                if !module.declare(&r#type) {
                    self.diagnostics_mut().error(
                        DiagId::DuplicateDeclaration,
                        declaration.name_span(),
                        format!("'{}' is already declared in module '{}'", r#type.name(), module.name()),
                        Some(&file.file),
                    );
                    return;
                }
            }
            Symbol::Type(outer) => outer.members_mut().push(Symbol::Type(r#type.clone())),
            _ => {}
        }

        self.type_files.borrow_mut().insert(r#type.clone(), file.clone());

        // Nested types are declared here too, so a member's type can name one without the outer
        // type having been finished first.
        if let Some(nesting) = &as_type {
            for member in &nesting.members {
                if matches!(
                    member,
                    MemberDeclaration::TypeDeclaration(_) | MemberDeclaration::EnumDeclaration(_) | MemberDeclaration::DelegateDeclaration(_)
                ) {
                    self.declare_type(member, &Symbol::Type(r#type.clone()), file);
                }
            }
        }
    }

    /// Creates a type's own parameters, and the ones its enclosing type lends it.
    fn resolve_type_parameters(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        if !self.headers_resolved.borrow_mut().insert(r#type.clone()) {
            return;
        }

        // The enclosing type first, because a nested type's parameter list begins with its
        // enclosing type's and cannot be built until those exist. Recursion rather than an ordering
        // rule, so nothing depends on which of the two the file happened to declare first.
        let outer = Self::container_type(Symbol::Type(r#type.clone()));
        if let Some(outer) = &outer {
            let outer_file = self.type_files.borrow().get(outer).cloned();
            if let Some(outer_file) = outer_file {
                self.resolve_type_parameters(outer, &outer_file);
            }
        }

        let scope = TypeScope::new(self.clone(), file.clone(), Some(r#type.clone()), None);

        // `class Pair` inside `class Box<T>` is one type per T, because its members can say T. So it
        // gets a T of its own, taken from the enclosing type — the same symbols, so the two always
        // agree — and the count is kept because nobody ever writes them at a use site.
        let mut parameters: Vec<TypeParameterSymbol> = outer.map(|enclosing| enclosing.type_parameters()).unwrap_or_default();
        r#type.set_inherited_type_parameters(parameters.len() as i32);

        // Then its own, from whichever declaration form this was — so a generic delegate gets them
        // before anything tries to resolve a signature written in terms of them.
        let owner = Symbol::Type(r#type.clone());
        let own = match r#type.syntax() {
            Some(MemberDeclaration::TypeDeclaration(declaration)) => {
                self.declare_type_parameters(&declaration.type_parameters, &owner, &scope, parameters.len() as i32)
            }
            Some(MemberDeclaration::DelegateDeclaration(declaration)) => {
                self.declare_type_parameters(&declaration.type_parameters, &owner, &scope, parameters.len() as i32)
            }
            _ => Vec::new(),
        };
        parameters.extend(own);

        r#type.set_type_parameters(parameters);
    }

    /// Resolves what a type extends and implements, now that every arity is known.
    fn resolve_base_types(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        let Some(declaration) = r#type.declaration() else {
            return;
        };

        let scope = TypeScope::new(self.clone(), file.clone(), Some(r#type.clone()), None);

        if let Some(base_syntax) = &declaration.base_type {
            let resolved = scope.resolve_type(base_syntax);

            // Extending an interface is how an interface says what it requires; extending one
            // from a class is a mistake the base list cannot express.
            let is_interface = resolved.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Interface);
            if is_interface {
                if matches!(r#type.aggregate_kind(), AggregateKind::Class | AggregateKind::Struct) {
                    self.diagnostics_mut()
                        .error(
                            DiagId::BaseNotClass,
                            base_syntax.span(),
                            format!("'{}' extends '{}', which is an interface", r#type.name(), resolved),
                            Some(&file.file),
                        )
                        .push(Note::new(Span::default(), format!("an interface is implemented: 'implements {resolved}'")));
                }

                let mut interfaces = r#type.interfaces();
                interfaces.push(resolved);
                r#type.set_interfaces(interfaces);
            } else if Self::reaches(&resolved, r#type) {
                // A class that extends itself, directly or round a chain: every walk up the chain would
                // go on forever, so the link is not made
                self.diagnostics_mut().error(
                    DiagId::CyclicBase,
                    base_syntax.span(),
                    format!("'{}' cannot extend '{}': that would make it its own base", r#type.name(), resolved),
                    Some(&file.file),
                );
            } else {
                r#type.set_base_type(Some(resolved));
            }
        }

        if !declaration.interfaces.is_empty() {
            let resolved: Vec<ASLType> = declaration.interfaces.iter().map(|i| scope.resolve_type(i)).collect();
            let mut interfaces = r#type.interfaces();
            interfaces.extend(resolved);
            r#type.set_interfaces(interfaces);
        }
    }

    // Whether walking up from a base gets back to the type
    fn reaches(start: &ASLType, r#type: &TypeSymbol) -> bool {
        let mut seen: HashSet<TypeSymbol> = HashSet::new();
        let mut at = start.as_aggregate().map(|a| a.definition());
        while let Some(level) = at {
            if !seen.insert(level.clone()) {
                break;
            }

            if level == *r#type {
                return true;
            }

            at = level.base_symbol();
        }

        false
    }

    // A struct's fields are stored in it, so one that holds the struct itself would have no end: the error is at the field
    fn check_struct_fields(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        for field in Self::stored_fields(r#type) {
            let held = field.r#type();
            if Layout::struct_of(Some(&held)).is_none() || !Self::holds(&held, r#type, &mut HashSet::new()) {
                continue;
            }

            self.diagnostics_mut()
                .error(
                    DiagId::StructInItself,
                    field.span(),
                    format!("'{}' cannot hold '{held}' in '{}': it would hold itself", r#type.name(), field.name()),
                    Some(&file.file),
                )
                .push(Note::new(
                    Span::default(),
                    format!("a struct is stored where its field is; make it a class, '{held}?' or an array"),
                ));
        }
    }

    fn stored_fields(r#type: &TypeSymbol) -> Vec<FieldSymbol> {
        let members = r#type.members_ref();
        let fields = members.iter().filter_map(|m| match m {
            Symbol::Field(f) if !f.is_static() => Some(f.clone()),
            _ => None,
        });
        fields.collect()
    }

    // Whether a value of a struct type has one of the struct in it, at any depth
    fn holds(held: &ASLType, r#type: &TypeSymbol, seen: &mut HashSet<ASLType>) -> bool {
        let Some(aggregate) = held.as_aggregate() else {
            return false;
        };
        if Layout::struct_of(Some(held)).is_none() || !seen.insert(held.clone()) {
            return false;
        }

        let made = aggregate.definition();
        let definition = made.instantiated_from().unwrap_or_else(|| made.clone());
        if definition == *r#type {
            return true;
        }

        let arguments: Vec<ASLType> =
            if made.instantiated_from().is_none() { aggregate.type_arguments().to_vec() } else { made.type_arguments().to_vec() };
        Self::stored_fields(&definition)
            .iter()
            .any(|f| Self::holds(&RuntimeLayout::resolve(f.r#type(), &definition, &arguments), r#type, seen))
    }

    fn declare_type_parameters(
        &self,
        syntax: &[Rc<TypeParameterSyntax>],
        owner: &Symbol,
        scope: &TypeScope,
        first_ordinal: i32,
    ) -> Vec<TypeParameterSymbol> {
        if syntax.is_empty() {
            return Vec::new();
        }

        let mut parameters: Vec<TypeParameterSymbol> = Vec::with_capacity(syntax.len());
        for (i, written) in syntax.iter().enumerate() {
            let parameter = TypeParameterSymbol::new(written.name.clone(), first_ordinal + i as i32);
            parameter.set_container(Some(owner.clone()));
            parameter.set_span(written.name_span);
            parameter.set_file(Some(scope.file()));
            parameters.push(parameter);
        }

        // The constraints are resolved after every parameter exists, so one may be constrained in
        // terms of another.
        scope.with_type_parameters(&parameters, || {
            for (i, written) in syntax.iter().enumerate() {
                if let Some(base_constraint) = &written.base_constraint {
                    parameters[i].set_base_constraint(Some(scope.resolve_type(base_constraint)));
                }

                parameters[i].set_interface_constraints(written.interface_constraints.iter().map(|c| scope.resolve_type(c)).collect());
            }
        });

        parameters
    }

    pub(crate) fn declare_members(&self, r#type: &TypeSymbol, file: &ParsedFile) {
        // Once each: a shape made of others declares theirs first, when it gets to them (ShapeFields)
        if !self.members_declared.borrow_mut().insert(r#type.clone()) {
            return;
        }

        let scope = TypeScope::new(self.clone(), file.clone(), Some(r#type.clone()), None);

        match (r#type.aggregate_kind(), r#type.syntax()) {
            (AggregateKind::Enum, Some(MemberDeclaration::EnumDeclaration(enumeration))) => {
                self.declare_enum_members(r#type, &enumeration, &scope);
                return;
            }
            (AggregateKind::Delegate, Some(MemberDeclaration::DelegateDeclaration(del))) => {
                self.declare_delegate_invoke(r#type, &del, &scope);
                return;
            }
            _ => {}
        }

        let Some(declaration) = r#type.declaration() else {
            return;
        };

        for member in &declaration.members {
            let made: Option<MethodSymbol> = match member {
                MemberDeclaration::FieldDeclaration(field) => {
                    self.declare_fields(r#type, field, &scope);
                    None
                }
                MemberDeclaration::MethodDeclaration(method) => Some(self.declare_method(r#type, method, &scope, SymbolKind::Method)),
                MemberDeclaration::ConstructorDeclaration(constructor) => Some(self.declare_constructor(r#type, constructor, &scope)),
                MemberDeclaration::OperatorDeclaration(op) => Some(self.declare_operator(r#type, op, &scope)),
                MemberDeclaration::ConversionDeclaration(conversion) => Some(self.declare_conversion(r#type, conversion, &scope)),
                _ => None,
            };

            if let Some(made) = made {
                r#type.members_mut().push(Symbol::Method(made));
            }
        }

        if !declaration.includes.is_empty() {
            self.include_fields(r#type, &declaration, &scope);
        }
    }

    /// Gives each enum member its value, following on from the one before when none was written.
    fn declare_enum_members(&self, r#type: &TypeSymbol, declaration: &EnumDeclaration, scope: &TypeScope) {
        r#type.set_backing_type(Some(match &declaration.backing_type {
            Some(backing) => scope.resolve_type(backing),
            None => self.types.int(),
        }));
        r#type.set_is_flags(declaration.is_flags);

        // Its members are numbers: a whole number type holds them
        if let Some(backing_type) = r#type.backing_type() {
            if !backing_type.is_error() && !matches!(backing_type.kind(), TypeKind::Byte | TypeKind::Int | TypeKind::Long) {
                let span = declaration.backing_type.as_ref().map(|b| b.span()).unwrap_or_default();
                self.diagnostics_mut()
                    .error(
                        DiagId::BadEnumBacking,
                        span,
                        format!("an enum is held as a whole number, not a '{backing_type}'"),
                        Some(&scope.file()),
                    )
                    .push(Note::new(Span::default(), "write ': byte', ': int' or ': long', or leave it out for an int"));
                r#type.set_backing_type(Some(self.types.int()));
            }
        }

        let mut next: i64 = 0;
        for member in &declaration.members {
            let mut value = next;
            if let Some(written) = &member.value {
                let mut folded = 0;
                if Self::fold_enum_value(written, r#type, &mut folded) {
                    value = folded;
                } else {
                    self.diagnostics_mut().error(
                        DiagId::NotConstant,
                        written.span(),
                        format!("'{}' must be a constant, and this is not one the compiler can work out", member.name),
                        Some(&scope.file()),
                    );
                }
            }

            let symbol = EnumMemberSymbol::new(member.name.clone(), value);
            symbol.set_container(Some(Symbol::Type(r#type.clone())));
            symbol.set_span(member.name_span);
            symbol.set_file(Some(scope.file()));
            symbol.set_modifiers(Modifier::Public | Modifier::Static);
            symbol.set_attributes(member.attributes.clone());
            r#type.members_mut().push(Symbol::EnumMember(symbol));

            next = value.wrapping_add(1);
        }
    }

    /// Works out what an enum member's value comes to.
    ///
    /// Deliberately not a general constant evaluator — that belongs to the binder, which has the
    /// types, and this runs before any of them are known. It handles exactly what an enum member may
    /// legally be: a literal, a sign in front of one, another member of the same enum, and the
    /// operators that combine them. That last part is the whole reason it exists:
    /// `all = read | write | delete` is what a flags enum is for, and folding only a bare
    /// literal makes it silently zero.
    ///
    /// A member may only refer to one declared **earlier**. Forward references are refused rather
    /// than detected, which is how a cycle stays impossible instead of merely being caught.
    fn fold_enum_value(syntax: &Expression, owner: &TypeSymbol, value: &mut i64) -> bool {
        *value = 0;

        match syntax {
            Expression::LiteralExpression(literal) if literal.literal == TokenKind::True => {
                *value = 1;
                true
            }

            Expression::LiteralExpression(literal) if literal.literal == TokenKind::False => true,

            Expression::LiteralExpression(literal) if matches!(literal.literal, TokenKind::IntLiteral | TokenKind::CharLiteral) => {
                *value = if literal.literal == TokenKind::CharLiteral {
                    Literals::character(&literal.text) as i64
                } else {
                    Literals::integer(&literal.text).value
                };
                true
            }

            Expression::NameExpression(name) => {
                for member in owner.members_ref().iter() {
                    if let Symbol::EnumMember(enum_member) = member {
                        if member.name() == name.name {
                            *value = enum_member.value();
                            return true;
                        }
                    }
                }

                false
            }

            Expression::ParenthesizedExpression(parenthesized) => match &parenthesized.inner {
                Some(inner) => Self::fold_enum_value(inner, owner, value),
                None => false,
            },

            Expression::UnaryExpression(unary) => {
                let mut single = 0;
                let Some(operand) = &unary.operand else {
                    return false;
                };

                if !Self::fold_enum_value(operand, owner, &mut single) {
                    return false;
                }

                match unary.operator {
                    TokenKind::Minus => *value = single.wrapping_neg(),
                    TokenKind::Plus => *value = single,
                    TokenKind::Tilde => *value = !single,
                    _ => return false,
                }

                true
            }

            Expression::BinaryExpression(binary) => {
                let (Some(left_syntax), Some(right_syntax)) = (&binary.left, &binary.right) else {
                    return false;
                };

                let (mut left, mut right) = (0, 0);
                if !Self::fold_enum_value(left_syntax, owner, &mut left) || !Self::fold_enum_value(right_syntax, owner, &mut right) {
                    return false;
                }

                // A shift counts by the low six bits, as the C#'s does a long
                let by = (right as i32) as u32;
                match binary.operator {
                    TokenKind::Pipe => *value = left | right,
                    TokenKind::Ampersand => *value = left & right,
                    TokenKind::Caret => *value = left ^ right,
                    TokenKind::Plus => *value = left.wrapping_add(right),
                    TokenKind::Minus => *value = left.wrapping_sub(right),
                    TokenKind::Star => *value = left.wrapping_mul(right),
                    TokenKind::LessLess => *value = left.wrapping_shl(by),
                    // The lexer has no `>>` token — it would swallow the close of a nested generic —
                    // so the parser spells a right shift with the compound one. See ParserExpressions.
                    TokenKind::GreaterGreaterEqual => *value = left.wrapping_shr(by),
                    TokenKind::GreaterGreaterGreater => *value = (left as u64).wrapping_shr(by) as i64,
                    TokenKind::Slash if right != 0 => *value = left.wrapping_div(right),
                    _ => return false,
                }

                true
            }

            _ => false,
        }
    }

    /// Turns a delegate into a type with one method, so a call through it is an ordinary call.
    fn declare_delegate_invoke(&self, r#type: &TypeSymbol, declaration: &DelegateDeclaration, scope: &TypeScope) {
        let invoke = MethodSymbol::new(SymbolKind::Method, "invoke");
        invoke.set_container(Some(Symbol::Type(r#type.clone())));
        invoke.set_span(declaration.name_span);
        invoke.set_file(Some(scope.file()));
        invoke.set_modifiers(Modifier::Public);
        invoke.set_return_type(match &declaration.return_type {
            Some(return_type) => scope.resolve_type(return_type),
            None => self.types.void(),
        });

        invoke.set_parameters(self.declare_parameters(&declaration.parameters, &Symbol::Method(invoke.clone()), scope));
        r#type.members_mut().push(Symbol::Method(invoke));
    }

    fn declare_fields(&self, r#type: &TypeSymbol, declaration: &FieldDeclaration, scope: &TypeScope) {
        let mut field_type = match &declaration.r#type {
            Some(syntax) => scope.resolve_type(syntax),
            None => self.types.error(),
        };

        // `rare?: bool` is a `bool?`: not given, it is null,
        // which a read tells from false and JSON leaves out. A reference is already what null can be.
        if declaration.optional && !field_type.is_error() {
            field_type = self.types.nullable(&field_type);
        }

        // A `const` has one value for the whole program, so it has no per-instance storage and
        // nothing to read through an instance. Making it static is not a convenience — it is what the
        // modifier already means, and without it `C.K` reports "belongs to an instance".
        let written = declaration.modifiers.get();
        let modifiers = if (written & Modifier::Const) != Modifier::None { written | Modifier::Static } else { written };

        for declarator in &declaration.declarators {
            let field = FieldSymbol::new(declarator.name.clone(), field_type.clone());
            field.set_container(Some(Symbol::Type(r#type.clone())));
            field.set_span(declarator.name_span);
            field.set_file(Some(scope.file()));
            field.set_modifiers(modifiers);
            field.set_attributes(declaration.attributes.clone());
            field.set_initializer(declarator.initializer.clone());
            field.set_is_inferred(declaration.inferred);
            field.set_is_optional(declaration.optional);
            field.set_set_by_script(declaration.set_by_script);
            r#type.members_mut().push(Symbol::Field(field));
        }
    }

    fn declare_method(&self, r#type: &TypeSymbol, declaration: &Rc<MethodDeclaration>, scope: &TypeScope, kind: SymbolKind) -> MethodSymbol {
        let method = MethodSymbol::new(kind, declaration.name.clone());
        method.set_container(Some(Symbol::Type(r#type.clone())));
        method.set_span(declaration.name_span);
        method.set_file(Some(scope.file()));
        method.set_modifiers(declaration.modifiers.get());
        method.set_attributes(declaration.attributes.clone());
        method.set_is_property_get(declaration.is_property_get);
        method.set_is_property_set(declaration.is_property_set);
        method.set_is_script_body(declaration.is_script_body);
        method.set_body(declaration.body.clone());

        method.set_type_parameters(self.declare_type_parameters(&declaration.type_parameters, &Symbol::Method(method.clone()), scope, 0));

        let type_parameters = method.type_parameters();
        scope.with_type_parameters(&type_parameters, || {
            method.set_return_type(match &declaration.return_type {
                Some(return_type) => scope.resolve_type(return_type),
                None => self.types.void(),
            });
            method.set_parameters(self.declare_parameters(&declaration.parameters, &Symbol::Method(method.clone()), scope));

            // `x is Card`: which parameter, and what it is where the function returned true
            if let Some(TypeSyntax::PredicateTypeSyntax(predicate)) = &declaration.return_type {
                let index = declaration.parameters.iter().position(|p| p.name == predicate.parameter);
                let proven = match &predicate.r#type {
                    Some(proven) => scope.resolve_type(proven),
                    None => self.types.error(),
                };
                match index {
                    None => {
                        self.diagnostics_mut().error(
                            DiagId::UnresolvedName,
                            predicate.parameter_span,
                            format!("'{}' is not a parameter of '{}'", predicate.parameter, declaration.name),
                            Some(&scope.file()),
                        );
                    }
                    Some(index) if !proven.is_error() => method.set_predicate(Some((index as i32, proven))),
                    Some(_) => {}
                }
            }
        });

        // `function name()` with no return type: what its returns are, worked out when first asked
        if declaration.infers_return {
            if let Some(body) = &declaration.body {
                let file = self.type_files.borrow().get(r#type).cloned().expect("a declared type has its file");
                method.set_return_type(self.types.error());

                // Weak, so the method and the compilation are not kept alive by the method's own closure
                let compilation: Weak<CompilationData> = Rc::downgrade(&self.0);
                let owner = r#type.clone();
                let made: Weak<MethodSymbolData> = Rc::downgrade(&method.0);
                let body = body.clone();
                method.set_infer_return(Some(Rc::new(move || {
                    let compilation = Compilation(compilation.upgrade().expect("a method's return is inferred while its compilation lives"));
                    let method = MethodSymbol(made.upgrade().expect("a method's return is inferred while it lives"));
                    let mut binder = Binder::new(compilation, file.clone(), Some(owner.clone()), Some(method));
                    binder.infer_return_type(&body)
                })));
            }
        }

        method
    }

    fn declare_constructor(&self, r#type: &TypeSymbol, declaration: &Rc<ConstructorDeclaration>, scope: &TypeScope) -> MethodSymbol {
        let constructor = MethodSymbol::new(SymbolKind::Constructor, declaration.name.clone());
        constructor.set_container(Some(Symbol::Type(r#type.clone())));
        constructor.set_span(declaration.name_span);
        constructor.set_file(Some(scope.file()));
        constructor.set_modifiers(declaration.modifiers.get());
        constructor.set_attributes(declaration.attributes.clone());
        constructor.set_return_type(self.types.void());
        constructor.set_body(declaration.body.clone());

        constructor.set_parameters(self.declare_parameters(&declaration.parameters, &Symbol::Method(constructor.clone()), scope));
        constructor
    }

    fn declare_operator(&self, r#type: &TypeSymbol, declaration: &Rc<OperatorDeclaration>, scope: &TypeScope) -> MethodSymbol {
        let op = MethodSymbol::new(SymbolKind::Operator, declaration.name.clone());
        op.set_container(Some(Symbol::Type(r#type.clone())));
        op.set_span(declaration.name_span);
        op.set_file(Some(scope.file()));
        op.set_modifiers(declaration.modifiers.get());
        op.set_attributes(declaration.attributes.clone());
        op.set_return_type(match &declaration.return_type {
            Some(return_type) => scope.resolve_type(return_type),
            None => self.types.void(),
        });
        op.set_body(declaration.body.clone());
        op.set_operator(declaration.operator);
        op.set_is_indexer(declaration.is_indexer);
        op.set_is_indexer_set(declaration.is_indexer_set);
        op.set_is_compound_operator(declaration.is_compound);

        op.set_parameters(self.declare_parameters(&declaration.parameters, &Symbol::Method(op.clone()), scope));
        op
    }

    fn declare_conversion(&self, r#type: &TypeSymbol, declaration: &Rc<ConversionDeclaration>, scope: &TypeScope) -> MethodSymbol {
        let conversion = MethodSymbol::new(SymbolKind::Conversion, declaration.name.clone());
        conversion.set_container(Some(Symbol::Type(r#type.clone())));
        conversion.set_span(declaration.name_span);
        conversion.set_file(Some(scope.file()));
        conversion.set_modifiers(declaration.modifiers.get());
        conversion.set_attributes(declaration.attributes.clone());
        conversion.set_return_type(match &declaration.target_type {
            Some(target) => scope.resolve_type(target),
            None => self.types.void(),
        });
        conversion.set_body(declaration.body.clone());
        conversion.set_is_implicit_conversion(declaration.is_implicit);

        conversion.set_parameters(self.declare_parameters(&declaration.parameters, &Symbol::Method(conversion.clone()), scope));
        conversion
    }

    fn declare_parameters(&self, syntax: &[Rc<ParameterSyntax>], owner: &Symbol, scope: &TypeScope) -> Vec<ParameterSymbol> {
        if syntax.is_empty() {
            return Vec::new();
        }

        let mut parameters: Vec<ParameterSymbol> = Vec::with_capacity(syntax.len());
        for (i, parameter) in syntax.iter().enumerate() {
            if syntax[..i].iter().any(|p| p.name == parameter.name && p.group == parameter.group) {
                self.diagnostics_mut().error(
                    DiagId::DuplicateParameter,
                    parameter.name_span,
                    format!("'{}' names two parameters", parameter.name),
                    Some(&scope.file()),
                );
            }

            if parameter.is_varargs && i < syntax.len() - 1 {
                self.diagnostics_mut().error(
                    DiagId::VarargsNotLast,
                    parameter.name_span,
                    format!("'...{}' takes the rest, so it comes last", parameter.name),
                    Some(&scope.file()),
                );
            }

            let mut r#type = match &parameter.r#type {
                Some(type_syntax) => scope.resolve_type(type_syntax),
                None => self.types.error(),
            };
            let mut default_value: Option<Expression> = parameter.default_value.clone();
            let mut group_props: Option<ASLType> = None;

            // Taken out of a destructured parameter (`{ label, disabled = false }: Props`): its field's type, one that may be
            // left out defaulting to nothing
            match (&parameter.field_of, parameter.is_props_rest) {
                (Some(rest_of), true) => {
                    // `...rest`: an object of the props' other fields, each optional, as TypeScript's `Omit<Props, taken>`
                    let props = scope.resolve_type(rest_of);
                    group_props = Some(props.clone());
                    let taken: HashSet<&str> =
                        syntax.iter().filter(|p| p.group == parameter.group && !p.is_props_rest).map(|p| p.name.as_str()).collect();
                    if let Some(fields) = self.shape_fields(&props) {
                        let rest: Vec<(String, bool, ASLType)> =
                            fields.iter().filter(|f| !taken.contains(f.name.as_str())).map(|f| (f.name.clone(), true, f.r#type.clone())).collect();
                        let shape = self.object_type(&rest, scope.container(), Some(scope.file()));
                        r#type = self.types.aggregate(&shape, &[]).into();
                    } else {
                        if !props.is_error() {
                            self.diagnostics_mut().error(
                                DiagId::CannotConvert,
                                parameter.name_span,
                                format!("'...{}' takes the rest of an object type, and '{}' is none", parameter.name, props),
                                Some(&scope.file()),
                            );
                        }

                        r#type = self.types.error();
                    }

                    default_value = None;
                }

                (Some(from), false) => {
                    let props = scope.resolve_type(from);
                    group_props = Some(props.clone());
                    let field = props.as_aggregate().and_then(|shape| {
                        shape.definition().members_ref().iter().find_map(|m| match m {
                            Symbol::Field(f) if f.name() == parameter.name => Some(f.clone()),
                            _ => None,
                        })
                    });
                    match field {
                        None => {
                            if !props.is_error() {
                                self.diagnostics_mut().error(
                                    DiagId::UnknownMember,
                                    parameter.name_span,
                                    format!("'{}' has no field '{}'", props, parameter.name),
                                    Some(&scope.file()),
                                );
                            }

                            r#type = self.types.error();
                        }

                        Some(field) => {
                            r#type = field.r#type();
                            let defaults_to_null =
                                matches!(&default_value, Some(Expression::LiteralExpression(l)) if l.literal == TokenKind::Null);
                            if field.is_optional() && default_value.is_none() {
                                default_value = Some(Expression::from(LiteralExpression {
                                    literal: TokenKind::Null,
                                    text: "null".to_string(),
                                    span: parameter.name_span,
                                }));
                                if r#type.is_value_type() && r#type.as_nullable().is_none() {
                                    r#type = self.types.nullable(&r#type);
                                }
                            }
                            // `{ short = false }: { short?: bool }` is a `bool`: a default that is not null fills in what was not
                            // given, so the parameter is never null
                            else if field.is_optional() && !defaults_to_null {
                                if let Some(nullable) = r#type.as_nullable() {
                                    r#type = nullable.element();
                                }
                            }
                        }
                    }
                }

                (None, _) => {}
            }

            // `T... values` is an array of T where the body reads it; the call site is what builds
            // one. Writing the array in the declaration would make the two spellings differ for no
            // reason, and leaving the parameter as a T makes every use of it inside a type error.
            if parameter.is_varargs && !r#type.is_error() {
                r#type = self.types.array(&r#type, 1).into();
            }

            let symbol = ParameterSymbol::new(parameter.name.clone(), r#type, i as i32);
            symbol.set_container(Some(owner.clone()));
            symbol.set_span(parameter.name_span);
            symbol.set_file(Some(scope.file()));
            symbol.set_mode(parameter.mode);
            symbol.set_is_varargs(parameter.is_varargs);
            symbol.set_is_named(parameter.is_named);
            symbol.set_group(parameter.group);
            symbol.set_group_label(parameter.group_label.clone());
            symbol.set_default_value(default_value);
            symbol.set_local_name(parameter.local_name.clone());
            symbol.set_is_props_rest(parameter.is_props_rest);
            symbol.set_group_props(group_props);
            symbol.set_attributes(parameter.attributes.clone());
            parameters.push(symbol);
        }

        parameters
    }
}
