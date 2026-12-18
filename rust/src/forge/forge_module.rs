//! The module is held in an `Rc` (`ForgeModule::new` hands one back): its functions, the handles it makes and its
//! context lead back to it, and the registry of live modules holds it weakly. Its tables sit in cells, so every method
//! takes `&self` — lowering a function lowers what it calls through the same module, re-entrantly. Dropping the last
//! `Rc` frees it, as the C# finalizer does; `dispose` frees it sooner.

use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::time::Duration;

use crate::runtime::runtime_layout::RuntimeLayout;
use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_struct_storage::ForgeStructStorage;
use crate::bytecode::bytecode_instruction::{BytecodeModule, FunctionRef};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::op::Op;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_compiler::ForgeCompiler;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_dynamic_calls::ForgeDynamicCalls;
use crate::forge::forge_event_loop::ForgeEventLoop;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_function::ForgeFunction;
use crate::forge::forge_handles::ForgeHandles;
use crate::forge::forge_host_calls::ForgeHostCalls;
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_runtime::{bridge, ForgeCallee, ForgeGlobal};
use crate::forge::forge_script_context::ForgeScriptContext;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::script_context::ScriptContext;
use crate::runtime::script_object::{FieldShape, Widths};
use crate::semantics::binder::Binder;
use crate::semantics::builtins::{Builtins, Intrinsic};
use crate::semantics::compilation::Compilation;
use crate::semantics::r#type::{ArrayType, AggregateType};
use crate::semantics::symbol::{AggregateKind, FieldSymbol, MethodSymbol, Symbol, TypeSymbol};

// Every module not yet gone, by its number: what a function's descriptor (ForgeCallee.Module) leads back to
static LIVE: ForgeGlobal<HashMap<i32, Weak<ForgeModule>>> = ForgeGlobal::new(HashMap::new);
static NEXT_ID: AtomicI32 = AtomicI32::new(0);

// A type's static fields: a block of words owned by the module, its references the collector's roots
struct StaticBlockOf {
    words: *mut u64,
    indices: HashMap<FieldSymbol, i32>,
    shapes: Vec<FieldShape>,
    places: Vec<i32>,
}

/// Lowers a module's functions for Forge, each with everything it calls.
///
/// Forge is ASL's native core: bytecode lowered once into native instructions (a handler, its operands
/// and where it goes next), run over a stack of plain words, with every object on Sweeper, its own
/// heap and collector — nothing of it on the host's heap. The interpreter is what it is checked against:
/// the same program prints the same text and throws the same exceptions on both.
///
/// A function is lowered the first time it is asked for, and the functions it calls with it: a call is
/// a pointer to the callee's descriptor, reserved before the callee's body is lowered so recursion
/// works. When anything a function reaches cannot be lowered, neither can it, and whatever was lowered
/// on the way is forgotten, so nothing is left pointing at a function that never got its code.
///
/// Generic methods need nothing of their own: the compiler makes one function per set of type
/// arguments, and each is lowered like any other.
///
/// Owns every native block it made — code, constants, switch tables, call sites, descriptors — and
/// frees them all when disposed.
pub struct ForgeModule {
    by_symbol: RefCell<HashMap<MethodSymbol, FunctionRef>>,
    callees: RefCell<HashMap<FunctionRef, *mut ForgeCallee>>,
    failed: RefCell<HashMap<FunctionRef, String>>,
    listings: RefCell<HashMap<FunctionRef, (i32, String)>>,
    order: RefCell<Vec<FunctionRef>>,

    // Every native block it made, with its size (what freeing it needs)
    owned: RefCell<HashMap<usize, usize>>,
    module: Option<Rc<BytecodeModule>>,
    types: RefCell<Vec<TypeSymbol>>,
    dispatch: RefCell<HashMap<MethodSymbol, usize>>,
    dispatch_counts: RefCell<HashMap<MethodSymbol, i32>>,

    // Where each plain struct's values are in memory, for code that keeps them a word each
    places: RefCell<HashMap<TypeSymbol, *const i32>>,

    // Each type's static fields: a block of words owned by the module, its references the collector's roots
    statics: RefCell<HashMap<TypeSymbol, Rc<StaticBlockOf>>>,
    uninitialized: RefCell<HashSet<TypeSymbol>>,

    // Each function by its generic definition and its own name, which carries the type arguments it was
    // made for, each in brackets (BytecodeGenerator.Instantiated): Get in a List<int> is Get<int>. A
    // class's members are its definition's, shared by every instantiation, so this is how an override
    // found in them becomes the function made for the object's own type arguments.
    by_name: RefCell<HashMap<(MethodSymbol, String), FunctionRef>>,

    // The instantiated classes the module makes objects of, by name and type arguments (for a base)
    instantiations: RefCell<HashMap<String, TypeSymbol>>,
    context: RefCell<Option<Rc<dyn ScriptContext>>>,
    to_strings: Cell<usize>,
    to_string_count: Cell<i32>,
    types_found: Cell<bool>,
    disposed: Cell<bool>,
    found: RefCell<HashMap<usize, FunctionRef>>,
    named: RefCell<HashMap<(String, i32), FunctionRef>>,
    // Each iterator class's $close (None: it has none), by type id: a foreach's end asks it every time
    closers: RefCell<HashMap<i32, Option<FunctionRef>>>,
    // The types the module's code knows, by qualified name: what reflection reads a Type's members from
    types_by_name: RefCell<HashMap<String, TypeSymbol>>,
    // The types `typeof` names in the module's code: what reflection knows besides the ones it makes and calls
    types_asked: RefCell<Vec<TypeSymbol>>,
    array_casts: RefCell<Vec<ArrayType>>,
    keep_listings: Cell<bool>,
    owner: Cell<i32>,
    id: i32,

    // Itself, for what it hands out that leads back to it (a function, a context, the handles)
    me: Weak<ForgeModule>,
}

impl ForgeModule {
    pub fn array_casts(&self) -> std::cell::RefMut<'_, Vec<ArrayType>> {
        self.array_casts.borrow_mut()
    }

    /// What the module's scripts run in: the host functions their `extern` calls go to, and where
    /// they print. Made over the compilation by [`initialize_statics`](Self::initialize_statics) when none was given.
    pub fn context(&self) -> Option<Rc<dyn ScriptContext>> {
        self.context.borrow().clone()
    }

    pub fn set_context(&self, value: Option<Rc<dyn ScriptContext>>) {
        *self.context.borrow_mut() = value.clone();
        ForgeHostCalls::attach(self.id, value);
    }

    /// Whether each function's lowering is kept as text, for `ForgeListing`: off unless a
    /// tool asks (`ASLOptions.Listings`), since every script would carry it.
    pub fn keep_listings(&self) -> bool {
        self.keep_listings.get()
    }

    pub fn set_keep_listings(&self, value: bool) {
        self.keep_listings.set(value);
    }

    /// Its owner number (ForgeLimits): what its functions allocate counts against it.
    pub fn owner(&self) -> i32 {
        self.owner.get()
    }

    /// Whether it is gone.
    pub fn is_disposed(&self) -> bool {
        self.disposed.get()
    }

    /// Its number, which its functions carry (ForgeCallee.Module).
    pub fn id(&self) -> i32 {
        self.id
    }

    /// Lowers functions of a module; calls are resolved against its functions.
    ///
    /// * `module` - The module, or None to lower single functions that call nothing.
    pub fn new(module: Option<Rc<BytecodeModule>>) -> Rc<ForgeModule> {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst) + 1;
        let made = Rc::new_cyclic(|me| ForgeModule {
            by_symbol: RefCell::new(HashMap::new()),
            callees: RefCell::new(HashMap::new()),
            failed: RefCell::new(HashMap::new()),
            listings: RefCell::new(HashMap::new()),
            order: RefCell::new(Vec::new()),
            owned: RefCell::new(HashMap::new()),
            module: module.clone(),
            types: RefCell::new(Vec::new()),
            dispatch: RefCell::new(HashMap::new()),
            dispatch_counts: RefCell::new(HashMap::new()),
            places: RefCell::new(HashMap::new()),
            statics: RefCell::new(HashMap::new()),
            uninitialized: RefCell::new(HashSet::new()),
            by_name: RefCell::new(HashMap::new()),
            instantiations: RefCell::new(HashMap::new()),
            context: RefCell::new(None),
            to_strings: Cell::new(0),
            to_string_count: Cell::new(0),
            types_found: Cell::new(false),
            disposed: Cell::new(false),
            found: RefCell::new(HashMap::new()),
            named: RefCell::new(HashMap::new()),
            closers: RefCell::new(HashMap::new()),
            types_by_name: RefCell::new(HashMap::new()),
            types_asked: RefCell::new(Vec::new()),
            array_casts: RefCell::new(Vec::new()),
            keep_listings: Cell::new(false),
            owner: Cell::new(ForgeLimits::take(0, Duration::ZERO)),
            id,
            me: me.clone(),
        });

        unsafe { (*LIVE.get()).insert(id, Rc::downgrade(&made)) };
        let Some(module) = module else {
            return made;
        };

        for function in module.functions.iter() {
            let symbol = function.borrow().symbol().cloned();
            if let Some(symbol) = symbol {
                made.by_symbol.borrow_mut().insert(symbol.clone(), function.clone());
                made.by_name.borrow_mut().insert((Self::root(&symbol), symbol.name().to_string()), function.clone());
                if let Some(owner) = bridge::container_type(symbol.container()) {
                    ForgeExceptions::register(id, &owner);
                }
            }
        }

        made
    }

    /// Lowers a function, and everything it calls.
    ///
    /// * `function` - The function.
    /// * `reason` - Why not, when it is not lowered.
    ///
    /// Returns the function, ready to run, or None.
    pub fn compile(&self, function: &FunctionRef, reason: &mut Option<String>) -> Option<ForgeFunction> {
        let callee = self.prepare(function, reason);
        if callee.is_null() {
            return None;
        }

        let (count, listing) = self.listings.borrow().get(function).cloned().unwrap_or((0, String::new()));
        let (takes_numbers, numbers) = {
            let function = function.borrow();
            let takes_numbers = function.parameter_types.iter().all(|t| t.is_numeric());
            let numbers = takes_numbers && (function.return_type.is_numeric() || function.return_type.kind == BytecodeTypeKind::Void);
            (takes_numbers, numbers)
        };
        let mut lowered = ForgeFunction::new(self.me.upgrade().expect("a module that is gone"), callee, count, numbers, takes_numbers);
        lowered.set_listing(listing);
        Some(lowered)
    }

    /// Runs the program's static initializers on Forge, in the compilation's order.
    ///
    /// * `compilation` - The compilation the module was generated from.
    ///
    /// Returns the types whose initializer could not run here (it uses what the core does not do yet):
    /// code touching their statics is not lowered, so it never reads them uninitialized.
    pub fn initialize_statics(&self, compilation: &Compilation) -> Vec<String> {
        if self.context().is_none() {
            let me = self.me.upgrade().expect("a module that is gone");
            let context: Rc<dyn ScriptContext> = Rc::new(ForgeScriptContext::new(compilation.clone(), me));
            self.set_context(Some(context));
        }

        if let Some(handle) = compilation.built_in_types().get(Builtins::TYPE_HANDLE_NAME) {
            ForgeHandles::register(&self.me.upgrade().expect("a module that is gone"), handle.clone());
        }

        let mut skipped: Vec<String> = Vec::new();
        for initializer in compilation.static_initializers().iter() {
            let Some(function) = self.resolve(initializer) else {
                continue;
            };

            let mut reason = None;
            let ran = match self.compile(&function, &mut reason) {
                Some(lowered) => {
                    let mut result = 0i64;
                    lowered.try_run(&[], &mut result)
                }
                None => false,
            };
            if !ran {
                if let Some(owner) = bridge::container_type(initializer.container()) {
                    self.uninitialized.borrow_mut().insert(owner);
                }

                skipped.push(format!("{}: {}", function.borrow().name(), reason.unwrap_or_else(|| "faulted".to_string())));
            }
        }

        // Then each generic type's, made for the arguments this module uses it with
        let generic: Vec<MethodSymbol> = self.module.as_ref().map(|m| m.generic_static_initializers.clone()).unwrap_or_default();
        for initializer in generic.iter() {
            if let Some(function) = self.resolve(initializer) {
                let mut reason = None;
                let ran = match self.compile(&function, &mut reason) {
                    Some(lowered) => {
                        let mut result = 0i64;
                        lowered.try_run(&[], &mut result)
                    }
                    None => false,
                };
                if !ran {
                    skipped.push(format!("{}: {}", function.borrow().name(), reason.unwrap_or_else(|| "faulted".to_string())));
                }
            }
        }

        skipped
    }

    pub fn dispose(&self) {
        self.free();
    }

    /// Every function lowered so far, by name, with its native listing.
    pub fn listings(&self) -> Vec<(String, String)> {
        self.listings.borrow().iter().map(|(f, l)| (f.borrow().name().to_string(), l.1.clone())).collect()
    }

    /// Lowers every function of the module now, rather than as each is first called: what lets
    /// a script drop its bytecode, which is far bigger than what Forge runs.
    ///
    /// * `dynamic_entries` - The ones calls through `any` enter too, otherwise lowered when one is first made.
    pub fn lower_all(&self, dynamic_entries: bool) {
        let Some(module) = self.module.clone() else {
            return;
        };

        self.find_types();
        for function in module.functions.clone() {
            if dynamic_entries || !self.is_dynamic_entry(&function) {
                let mut reason = None;
                self.prepare(&function, &mut reason);
            }
        }
    }

    pub fn is_dynamic_entry(&self, function: &FunctionRef) -> bool {
        let symbol = function.borrow().symbol().cloned();
        match (symbol, &self.module) {
            (Some(symbol), Some(module)) => module.dynamic_parameters.contains_key(&symbol),
            _ => false,
        }
    }

    /// The module of this number, while it is not gone.
    pub fn of(id: i32) -> Option<Rc<ForgeModule>> {
        unsafe { (*LIVE.get()).get(&id).and_then(Weak::upgrade) }
    }

    /// Sets what the module's script may spend.
    ///
    /// * `memory` - Bytes it may hold, 0 for none of its own.
    /// * `time` - How long one call into it may run, zero for no limit.
    pub fn limit(&self, memory: i64, time: Duration) {
        ForgeEventLoop::forget(self.owner());
        ForgeLibrary::forget_shared_values(self.owner());
        ForgeLimits::give(self.owner());
        self.owner.set(ForgeLimits::take(memory, time));
    }

    /// Asks the module's running code to stop.
    pub fn cancel(&self) {
        ForgeLimits::cancel(self.owner());
    }

    /// How long a call into the module may run from its next call on.
    pub fn set_time_limit(&self, time: Duration) {
        ForgeLimits::set_time(self.owner(), time);
    }

    pub unsafe fn dynamic_function(&self, method: &MethodSymbol, given: *mut u64) -> Option<FunctionRef> {
        let entries = self.module.as_ref()?.dynamic_functions.get(method)?.clone();
        self.dynamic_overload(&entries, given)
    }

    pub fn is_dynamic_delegate(&self, function: &FunctionRef) -> bool {
        let symbol = function.borrow().symbol().cloned();
        match (symbol, &self.module) {
            (Some(method), Some(module)) => module.dynamic_delegates.contains(&method),
            _ => false,
        }
    }

    pub unsafe fn dynamic_method(&self, r#type: &TypeSymbol, name: &str, given: *mut u64) -> Option<FunctionRef> {
        let entries = self.module.as_ref()?.dynamic_methods.get(&(r#type.clone(), name.to_string()))?.clone();
        self.dynamic_overload(&entries, given)
    }

    /// System.Types's function of a name for a Type held in an any; `given` the type first, then the arguments.
    pub unsafe fn dynamic_type_method(&self, name: &str, given: *mut u64) -> Option<FunctionRef> {
        let entries = self.module.as_ref()?.dynamic_type_methods.get(name)?.clone();
        self.dynamic_overload(&entries, given)
    }

    /// System.Arrays's function of a name for an array held in an any; `given` the array first,
    /// then the arguments.
    pub unsafe fn dynamic_array_method(&self, name: &str, given: *mut u64) -> Option<FunctionRef> {
        let entries = self.module.as_ref()?.dynamic_array_methods.get(name)?.clone();
        self.dynamic_overload(&entries, given)
    }

    /// Where a static field lives (a plain struct: the first of its values), and the width it is stored at; null when the
    /// type has no such field.
    ///
    /// One block per declaring type: statics are not inherited,
    /// and a generic type's are its definition's.
    pub fn static_word(&self, field: &FieldSymbol, shape: &mut FieldShape) -> *mut u64 {
        *shape = FieldShape::full();
        let Some(owner) = bridge::container_type(field.container()) else {
            return std::ptr::null_mut();
        };

        if self.uninitialized.borrow().contains(&owner) {
            return std::ptr::null_mut();
        }

        let known = self.statics.borrow().get(&owner).cloned();
        let block = match known {
            Some(block) => block,
            None => {
                let mut indices: HashMap<FieldSymbol, i32> = HashMap::new();
                let mut shapes: Vec<FieldShape> = Vec::new();
                let mut references: Vec<i32> = Vec::new();
                let mut places: Vec<i32> = Vec::new();

                // A word before them all: a pointer to a struct is to the word before its values
                let mut size = 1;
                for member in bridge::fields(&owner) {
                    if !member.is_static() {
                        continue;
                    }

                    // What holds a reference is a root: an object, a string, an array, a box, what a plain struct's own words
                    // hold, and any other struct, whose static word is its object on the heap
                    let r#type = BytecodeType::of(Some(&member.r#type()));
                    let plain = RuntimeLayout::plain_struct(Some(&member.r#type()));
                    if let Some(plain) = &plain {
                        references.extend(ForgeStructStorage::of(plain).references.iter().map(|&r| size + r - 1));
                    } else if r#type.kind == BytecodeTypeKind::Ptr || r#type.kind == BytecodeTypeKind::Struct {
                        references.push(size);
                    }

                    indices.insert(member.clone(), shapes.len() as i32);
                    shapes.push(Widths::shape_of(&r#type));
                    places.push(size);
                    size += plain.map_or(1, |plain| ForgeCells::words_of(RuntimeLayout::of(&plain).bytes()));
                }

                let words = self.allocate(size * 8) as *mut u64;
                let reference_indices = self.allocate(std::cmp::max(references.len() as i32, 1) * 4) as *mut i32;
                for (i, &reference) in references.iter().enumerate() {
                    unsafe { *reference_indices.add(i) = reference };
                }

                unsafe { Sweeper::add_roots(words, reference_indices, references.len() as i32) };
                let block = Rc::new(StaticBlockOf { words, indices, shapes, places });
                self.statics.borrow_mut().insert(owner.clone(), block.clone());
                block
            }
        };

        let Some(&index) = block.indices.get(field) else {
            return std::ptr::null_mut();
        };

        *shape = block.shapes[index as usize];
        unsafe { block.words.add(block.places[index as usize] as usize) }
    }

    /// The function a call names, or None when it has none here (an intrinsic, an extern).
    pub fn resolve(&self, symbol: &MethodSymbol) -> Option<FunctionRef> {
        self.by_symbol.borrow().get(symbol).cloned()
    }

    /// A function's descriptor, lowering it first when it has not been; null when it cannot be.
    pub fn prepare(&self, function: &FunctionRef, reason: &mut Option<String>) -> *mut ForgeCallee {
        assert!(!self.disposed.get(), "the ForgeModule is disposed");
        if let Some(failed) = self.failed.borrow().get(function) {
            *reason = Some(failed.clone());
            return std::ptr::null_mut();
        }

        // Lowered already, or being lowered further up this call (recursion): its descriptor
        if let Some(&existing) = self.callees.borrow().get(function) {
            *reason = None;
            return existing;
        }

        let callee = self.allocate(std::mem::size_of::<ForgeCallee>() as i32) as *mut ForgeCallee;
        static NUMBERS: AtomicU32 = AtomicU32::new(0);
        unsafe { (*callee).number = NUMBERS.fetch_add(1, Ordering::Relaxed) + 1 };
        self.callees.borrow_mut().insert(function.clone(), callee);
        let started = self.order.borrow().len();
        self.order.borrow_mut().push(function.clone());
        let mut count = 0;
        let mut listing = String::new();
        if !ForgeCompiler::lower(function, self, callee, reason, &mut count, &mut listing) {
            // Everything lowered since this one began may point at it: forget them too
            let gone: Vec<FunctionRef> = self.order.borrow_mut().drain(started..).collect();
            for function in gone.iter().rev() {
                self.callees.borrow_mut().remove(function);
                self.listings.borrow_mut().remove(function);
            }

            self.failed.borrow_mut().insert(function.clone(), reason.clone().unwrap_or_else(|| "cannot be lowered".to_string()));
            return std::ptr::null_mut();
        }

        self.listings.borrow_mut().insert(function.clone(), (count, listing));
        callee
    }

    /// Whether a value is the address of something the module made (a string constant, a type
    /// handle): a reference, never to be read as a number.
    pub fn owns(&self, value: u64) -> bool {
        usize::try_from(value).is_ok_and(|block| self.owned.borrow().contains_key(&block))
    }

    /// How many instructions a lowered function has (0 when it is not lowered).
    pub fn count_of(&self, function: &FunctionRef) -> i32 {
        self.listings.borrow().get(function).map_or(0, |l| l.0)
    }

    /// Every function lowered so far, with its descriptor.
    pub fn lowered(&self) -> Vec<(FunctionRef, *mut ForgeCallee)> {
        let callees = self.callees.borrow();
        self.order.borrow().iter().map(|f| (f.clone(), callees[f])).collect()
    }

    /// The function a descriptor was lowered from, or None.
    pub fn function_of(&self, callee: *mut ForgeCallee) -> Option<FunctionRef> {
        // Found once a descriptor: a function held in an `any` is called through here again and again
        if let Some(known) = self.found.borrow().get(&(callee as usize)) {
            return Some(known.clone());
        }

        let found = self.callees.borrow().iter().find(|(_, &descriptor)| descriptor == callee).map(|(f, _)| f.clone());
        if let Some(function) = &found {
            self.found.borrow_mut().insert(callee as usize, function.clone());
        }

        found
    }

    /// A type by its qualified name, as a `Type` names it: one the module makes objects of, one its functions belong
    /// to, or a base or interface of either; None when the module knows none.
    pub fn type_named(&self, qualified_name: &str) -> Option<TypeSymbol> {
        if self.types_by_name.borrow().is_empty() {
            self.find_types();
            let mut known: Vec<TypeSymbol> = self.types.borrow().clone();
            known.extend(self.types_asked.borrow().iter().cloned());
            if let Some(module) = &self.module {
                for function in module.functions.iter() {
                    if let Some(Symbol::Type(owner)) = function.borrow().symbol().and_then(|s| s.container()) {
                        known.push(owner);
                    }
                }
            }

            let mut by_name = self.types_by_name.borrow_mut();
            for r#type in known {
                Self::know(&mut by_name, &r#type);
            }
        }

        self.types_by_name.borrow().get(qualified_name).cloned()
    }

    // A type, its base and its interfaces, by qualified name
    fn know(by_name: &mut HashMap<String, TypeSymbol>, r#type: &TypeSymbol) {
        let definition = r#type.instantiated_from().unwrap_or_else(|| r#type.clone());
        let name = definition.qualified_name();
        if by_name.contains_key(&name) {
            return;
        }

        by_name.insert(name, definition.clone());
        if let Some(parent) = definition.base_type().and_then(|b| b.as_aggregate()) {
            Self::know(by_name, &parent.definition());
        }

        for implemented in definition.interfaces() {
            if let Some(contract) = implemented.as_aggregate() {
                Self::know(by_name, &contract.definition());
            }
        }
    }

    /// The classes reflection can make: those whose `$create` the module has.
    pub fn creatable(&self) -> Vec<TypeSymbol> {
        let Some(module) = &self.module else {
            return Vec::new();
        };

        module
            .functions
            .iter()
            .filter_map(|function| {
                let symbol = function.borrow().symbol().cloned()?;
                if symbol.name() != Binder::CREATE_FUNCTION || !symbol.is_static() {
                    return None;
                }

                match symbol.container() {
                    Some(Symbol::Type(owner)) => Some(owner),
                    _ => None,
                }
            })
            .collect()
    }

    /// A function by its qualified name and how many it takes (an object counted): what a method called on an
    /// `any` is found as; None when this module has none.
    pub fn function_named(&self, name: &str, arity: i32) -> Option<FunctionRef> {
        let mut named = self.named.borrow_mut();
        if named.is_empty() {
            if let Some(module) = &self.module {
                for function in module.functions.iter() {
                    let key = {
                        let f = function.borrow();
                        (f.name().to_string(), f.parameter_types.len() as i32)
                    };
                    named.entry(key).or_insert_with(|| function.clone());
                }
            }
        }

        named.get(&(name.to_string(), arity)).cloned()
    }

    /// The `$close` of an iterator of this class (its type id), or None when it has none.
    pub fn closer_of(&self, r#type: i32, name: impl FnOnce() -> String) -> Option<FunctionRef> {
        if let Some(closer) = self.closers.borrow().get(&r#type) {
            return closer.clone();
        }

        let closer = self.function_named(&name(), 1);
        self.closers.borrow_mut().insert(r#type, closer.clone());
        closer
    }

    /// A class's id, carried in each of its objects' headers (ForgeTypes).
    pub fn type_id(&self, r#type: &TypeSymbol) -> i32 {
        let id = ForgeTypes::id(r#type);
        if !self.types.borrow().contains(r#type) {
            self.types.borrow_mut().push(r#type.clone());
            self.instantiations.borrow_mut().entry(Self::key(r#type)).or_insert_with(|| r#type.clone());
        }

        id
    }

    /// A virtual or interface method's callee for each class the module makes objects of, indexed by
    /// type id (null where a class has none, or its override cannot be lowered): what a virtual call
    /// looks its callee up in.
    ///
    /// Found as the interpreter finds it (Interpreter.ResolveVirtual): up from the object's class, the
    /// first method of the same name and signature that has a body. Every class any function creates
    /// with `new` is a type an object can have, so the table is complete for anything a run makes.
    pub fn dispatch_table(&self, declared: &MethodSymbol, count: &mut i32) -> *mut *mut ForgeCallee {
        self.find_types();
        if let Some(&made) = self.dispatch.borrow().get(declared) {
            *count = self.dispatch_counts.borrow()[declared];
            return made as *mut *mut ForgeCallee;
        }

        *count = ForgeTypes::count();
        let table = self.allocate(*count * std::mem::size_of::<usize>() as i32) as *mut *mut ForgeCallee;
        self.dispatch.borrow_mut().insert(declared.clone(), table as usize);
        self.dispatch_counts.borrow_mut().insert(declared.clone(), *count);
        let types: Vec<TypeSymbol> = self.types.borrow().clone();
        for r#type in types {
            let id = ForgeTypes::id(&r#type);
            if id < *count {
                if let Some(function) = self.r#override(&r#type, declared) {
                    let mut reason = None;
                    unsafe { *table.add(id as usize) = self.prepare(&function, &mut reason) };
                }
            }
        }

        table
    }

    /// Each class's own ToString (a method of that name with no parameters and a body, up the class's
    /// chain, as the interpreter's FindToString finds it), by class id: what turning an object into
    /// text calls before describing it as json.
    pub fn to_string_table(&self, count: &mut i32) -> *mut *mut ForgeCallee {
        self.find_types();
        *count = ForgeTypes::count();
        if self.to_strings.get() != 0 {
            *count = self.to_string_count.get();
            return self.to_strings.get() as *mut *mut ForgeCallee;
        }

        let table = self.allocate(*count * std::mem::size_of::<usize>() as i32) as *mut *mut ForgeCallee;
        self.to_strings.set(table as usize);
        self.to_string_count.set(*count);
        let types: Vec<TypeSymbol> = self.types.borrow().clone();
        for r#type in types {
            let id = ForgeTypes::id(&r#type);
            if id < *count {
                if let Some(function) = self.own_to_string(&r#type) {
                    let mut reason = None;
                    unsafe { *table.add(id as usize) = self.prepare(&function, &mut reason) };
                }
            }
        }

        table
    }

    /// The place of each value of a plain struct in memory ([`RuntimeLayout::values`]), for code that keeps them a word
    /// each.
    pub(crate) fn places_of(&self, plain: &TypeSymbol) -> *const i32 {
        if let Some(&known) = self.places.borrow().get(plain) {
            return known;
        }

        let places = RuntimeLayout::of(plain).values();
        let made = self.allocate(places.len() as i32 * 4) as *mut i32;
        unsafe { std::ptr::copy_nonoverlapping(places.as_ptr(), made, places.len()) };
        self.places.borrow_mut().insert(plain.clone(), made);
        made
    }

    /// A zeroed native block, freed with the module.
    pub fn allocate(&self, bytes: i32) -> *mut u8 {
        let size = std::cmp::max(bytes, 8) as usize;
        let block = unsafe { alloc_zeroed(Layout::from_size_align(size, 64).expect("a block's layout")) };
        if block.is_null() {
            std::alloc::handle_alloc_error(Layout::from_size_align(size, 64).unwrap());
        }

        self.owned.borrow_mut().insert(block as usize, size);
        block
    }

    unsafe fn dynamic_overload(&self, entries: &[MethodSymbol], given: *mut u64) -> Option<FunctionRef> {
        let module = self.module.as_ref()?;
        let mut found = entries.first()?.clone();
        let mut best = i32::MAX;
        for entry in entries {
            let parameters = module.dynamic_parameters.get(entry).cloned().unwrap_or_default();
            let score = ForgeDynamicCalls::applicability(&parameters, given);
            if score < best {
                best = score;
                found = entry.clone();
            }
        }

        self.resolve(&found)
    }

    fn own_to_string(&self, r#type: &TypeSymbol) -> Option<FunctionRef> {
        let mut current = Some(r#type.clone());
        while let Some(at) = current {
            let source = at.instantiated_from().unwrap_or_else(|| at.clone());
            for candidate in bridge::methods(&source) {
                if candidate.parameters_ref().is_empty() && candidate.intrinsic() == Intrinsic::None && candidate.name() == "toString" {
                    let name = candidate.name().to_string() + &at.type_arguments().iter().map(|a| format!("<{}>", a)).collect::<String>();
                    let made = self.by_name.borrow().get(&(Self::root(&candidate), name)).cloned();
                    return made.or_else(|| self.resolve(&candidate));
                }
            }

            current = at.base_symbol();
        }

        None
    }

    // The function an object of this class runs for a virtual call, found as the interpreter finds it
    // (up from the class, the first method of the same name and signature with a body), then taken in
    // the instantiation made for the class's own type arguments
    pub(crate) fn r#override(&self, r#type: &TypeSymbol, declared: &MethodSymbol) -> Option<FunctionRef> {
        let wanted = Self::root(declared);
        let mut current = Some(r#type.clone());
        let mut depth = 0;
        while let Some(at) = current {
            if depth >= 64 {
                break;
            }

            let source = at.instantiated_from().unwrap_or_else(|| at.clone());
            for candidate in bridge::methods(&source) {
                // A class's own `CompareTo(Pet other)` is its natural order, whatever it names its type
                let natural_order = wanted.intrinsic() == Intrinsic::CompareTo
                    && candidate.parameters_ref().len() == 1
                    && candidate.parameters_ref()[0].r#type().is_reference_type()
                    && !candidate.is_static();
                if candidate.name() != wanted.name() || (!crate::semantics::implementations::writes(&Self::root(&candidate), &wanted, &source) && !natural_order) {
                    continue;
                }

                let name = candidate.name().to_string()
                    + &at.type_arguments().iter().chain(declared.type_arguments().iter()).map(|a| format!("<{}>", a)).collect::<String>();
                if let Some(made) = self.by_name.borrow().get(&(Self::root(&candidate), name)).cloned() {
                    return Some(made);
                }

                if at.type_arguments().is_empty() {
                    if let Some(plain) = self.resolve(&candidate) {
                        return Some(plain);
                    }
                }
            }

            current = match at.base_type().and_then(|b| b.as_aggregate()) {
                Some(parent) => self
                    .instantiations
                    .borrow()
                    .get(&Self::key_of_aggregate(&parent))
                    .cloned()
                    .or_else(|| if parent.type_arguments().is_empty() { Some(parent.definition()) } else { None }),
                None => None,
            };
            depth += 1;
        }

        None
    }

    fn root(method: &MethodSymbol) -> MethodSymbol {
        let mut method = method.clone();
        while let Some(from) = method.instantiated_from() {
            method = from;
        }

        method
    }

    fn key(r#type: &TypeSymbol) -> String {
        let definition = r#type.instantiated_from().unwrap_or_else(|| r#type.clone());
        let arguments: Vec<String> = r#type.type_arguments().iter().map(|a| a.to_string()).collect();
        format!("{}<{}>", definition.qualified_name(), arguments.join(","))
    }

    // `Key(AggregateType)` (C# overloads by parameter type)
    fn key_of_aggregate(r#type: &AggregateType) -> String {
        let arguments: Vec<String> = r#type.type_arguments().iter().map(|a| a.to_string()).collect();
        format!("{}<{}>", r#type.definition().qualified_name(), arguments.join(","))
    }

    // Every class the module's code makes objects of, given ids up front so dispatch tables cover them all
    fn find_types(&self) {
        if self.types_found.get() || self.module.is_none() {
            self.types_found.set(true);
            return;
        }

        self.types_found.set(true);
        let module = self.module.clone().unwrap();

        // A constructed base supplies inherited dispatch targets even when only its subclass is allocated.
        for r#type in module.constructed_bases.iter() {
            self.type_id(r#type);
        }

        for function in module.functions.iter() {
            let blocks = function.borrow().blocks.clone();
            for block in blocks {
                {
                    let needs = {
                        let b = block.borrow();
                        b.code().is_empty() && !b.instructions.is_empty()
                    };
                    if needs {
                        block.borrow_mut().freeze();
                    }
                }

                let code = block.borrow().code().clone();
                for ip in code.iter() {
                    // Register delegates before a cast table snapshots a recycled type ID as vacant.
                    if ip.op == Op::DelegateNew {
                        if let Some(handler) = ip.declared_type.as_ref().and_then(|t| t.as_aggregate()) {
                            if handler.definition().aggregate_kind() == AggregateKind::Delegate {
                                self.type_id(&handler.definition());
                            }
                        }
                    }

                    let made = if ip.op == Op::New { bridge::type_symbol(ip.symbol.as_ref()) } else { None };
                    if let Some(r#type) = made.filter(|t| matches!(t.aggregate_kind(), AggregateKind::Class | AggregateKind::Struct)) {
                        self.type_id(&r#type);
                    } else if let Some(struct_type) = ip.r#type.aggregate.as_ref().filter(|_| ip.r#type.kind == BytecodeTypeKind::Struct) {
                        // A struct's values are objects too, made where its locals start
                        self.type_id(struct_type);
                    } else if let (Op::TypeHandle, Some(Symbol::Type(asked))) = (ip.op, ip.symbol.as_ref()) {
                        // A type only asked about (`typeof(Spot).isStruct`): known by name for reflection
                        self.types_asked.borrow_mut().push(asked.clone());
                    } else if let Some(Symbol::Method(called)) = ip.symbol.as_ref() {
                        // An extern's answer may be an object it made (TOML.parse's TomlTable): numbered now, so the
                        // tables built from these ids (its own toString) cover it
                        for made in called.made_by_extern() {
                            self.type_id(&made);
                        }
                    }
                }
            }
        }
    }

    fn free(&self) {
        if self.disposed.get() {
            return;
        }

        self.disposed.set(true);
        unsafe { (*LIVE.get()).remove(&self.id) };
        ForgeEventLoop::forget(self.owner());
        ForgeLibrary::forget_shared_values(self.owner());
        ForgeLimits::give(self.owner());
        self.owner.set(0);
        ForgeExceptions::forget(self.id);
        ForgeCasts::forget(self.id);
        ForgeHandles::forget(self.id);
        ForgeHostCalls::forget(self.id);
        ForgeDynamic::forget_module(self.id);
        ForgeDynamicCalls::forget_module(self.id);
        for block in self.statics.borrow().values() {
            unsafe { Sweeper::remove_roots(block.words) };
        }

        for (block, size) in self.owned.borrow_mut().drain() {
            unsafe { dealloc(block as *mut u8, Layout::from_size_align_unchecked(size, 64)) };
        }

        // The context holds the module (the C#'s collector would see through the two holding each other)
        if let Ok(mut context) = self.context.try_borrow_mut() {
            *context = None;
        }
    }
}

impl Drop for ForgeModule {
    /// Gives back the native memory of a module that was not disposed.
    fn drop(&mut self) {
        self.free();
    }
}
