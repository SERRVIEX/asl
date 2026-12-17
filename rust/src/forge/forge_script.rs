//! The C# overrides of the generic `Function<..>`s are [`typed`](ASLScript::typed) here, the way the trait asks an
//! engine for them; their `Word<T>` and `Result<T>` are `ScriptWords` (scripting/asl_script.rs), which the trait's
//! `function0` and the rest call.

use std::any::{Any, TypeId};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::rc::{Rc, Weak};

use crate::bytecode::bytecode_instruction::{BytecodeModule, FunctionRef};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::layout::Layout;
use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_event_loop::ForgeEventLoop;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_gate::ForgeGate;
use crate::forge::forge_instance::ForgeInstance;
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_roots::ForgeRoots;
use crate::forge::forge_runtime::{ForgeCallee, ForgeStack};
use crate::forge::forge_script_context::ForgeScriptContext;
use crate::forge::forge_strings::ForgeTemporaries;
use crate::forge::forge_structs::ForgeStructs;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::forge_values::ForgeValues;
use crate::lexing::token_kind::TokenKind;
use crate::runtime::foreign::HostObject;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::runtime::script_context::ScriptContext;
use crate::scripting::asl_exception::{ASLException, ASLExceptionUnwinding};
use crate::scripting::asl_instance::ASLInstance;
use crate::scripting::asl_options::ASLOptions;
use crate::scripting::asl_program::ASLProgram;
use crate::scripting::asl_script::{ASLScript, ASLScriptBase, TypedFunction};
use crate::scripting::fetch_host::FetchHost;
use crate::semantics::compilation::Compilation;
use crate::semantics::literals::Literals;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, TypeSymbol};
use crate::syntax::expressions::Expression;

/// A script on Forge: what `ASLScript.Forge` gives.
///
/// Lowered as it is called: a function and everything it reaches the first time it is asked for.
/// The static initializers run when the script is made.
pub struct ForgeScript {
    // The C# base class's state
    base: ASLScriptBase,
    forge: Rc<ForgeModule>,
    context: Rc<ForgeScriptContext>,
    tick: Option<FunctionRef>,
    // The program it was made from with others (they share its compilation and bytecode), or null when alone
    program: Option<Rc<ASLProgram>>,
    // Itself, for the objects it hands out (each knows its script)
    me: Weak<ForgeScript>,
    // Whether it is still there, for a canceller on another thread: its owner is another script's once it is gone
    alive: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl ForgeScript {
    /// The module the script is lowered in.
    pub fn lowered(&self) -> &Rc<ForgeModule> {
        &self.forge
    }

    /// The owner its objects are held under.
    pub(crate) fn owner(&self) -> i32 {
        self.forge.owner()
    }

    /// Whether it is gone.
    pub(crate) fn is_disposed(&self) -> bool {
        self.forge.is_disposed()
    }

    /// A script over what was compiled; what setting its statics threw, when that threw.
    pub fn new(
        compilation: Compilation,
        module: Rc<BytecodeModule>,
        files: Vec<String>,
        options: &ASLOptions,
        program: Option<Rc<ASLProgram>>,
    ) -> Result<Rc<ForgeScript>, ASLException> {
        let base = ASLScriptBase::new(compilation.clone(), module.clone(), files);
        let _gate = ForgeGate::enter();
        let forge = ForgeModule::new(Some(module.clone()));
        forge.set_keep_listings(options.listings);
        forge.limit(options.memory_limit, options.time_limit);

        // Every class the runtime may make by name (an InvalidCastException for a failed cast, a
        // NullReferenceException), whether or not the script's code reaches its constructor
        // (The C# reads them under the library's lock, as a worker may be linking another image; the library here is
        // the thread's own, so nothing else adds to it meanwhile.)
        let declared: Vec<TypeSymbol> = compilation.modules().values().flat_map(|m| m.types()).collect();
        for r#type in declared.iter() {
            if r#type.aggregate_kind() == AggregateKind::Class {
                ForgeExceptions::register(forge.id(), r#type);

                // An exception the runtime makes has no `new` for the type scan to find: numbered
                // now, before any catch or cast table is built, so those tables cover it
                if Self::is_exception(r#type) {
                    ForgeModule::type_id(&forge, r#type);
                }
            }
        }

        let context = Rc::new(ForgeScriptContext::new(compilation.clone(), forge.clone()));
        if let Some(output) = options.output.as_ref() {
            context.set_output(output.clone());
        }

        let shared: Rc<dyn ScriptContext> = context.clone();
        forge.set_context(Some(shared.clone()));
        if let Some(foreign) = options.foreign.as_ref() {
            foreign.bind_to(&shared);
        }

        FetchHost::bind(context.host(), options.approved_domains.clone());

        // The script's event loop, when it has one: drained after each call into it (ForgeEventLoop),
        // ticked by the host (RunEventLoop). Found before the statics run, which may queue work already
        if let Some(drain) = base.find("System.EventLoop.drain", 0) {
            let mut reason = None;
            let drainer = forge.prepare(&drain, &mut reason);
            if !drainer.is_null() {
                ForgeEventLoop::register(forge.owner(), drainer);
            }
        }

        let tick = base.find("System.EventLoop.tick", 0);
        let script = Rc::new_cyclic(|me| ForgeScript { base, forge: forge.clone(), context, tick, program: program.clone(), me: me.clone(), alive: Default::default() });
        script.alive.store(true, std::sync::atomic::Ordering::SeqCst);
        ForgeCalls::catching(|| {
            forge.initialize_statics(&compilation);
        })?;

        // Made with others: the program lets go of what they share once every one is made
        if program.is_some() {
            return Ok(script);
        }

        // The bytecode is made and the statics are set: what only compiling needed can go. And unless a
        // tool wants it, the bytecode too, once Forge has lowered all of it
        compilation.release();
        if !options.keep_bytecode {
            forge.lower_all(false);
            for function in module.functions.iter() {
                if !forge.is_dynamic_entry(function) {
                    function.borrow_mut().release_code();
                }
            }
        }

        Ok(script)
    }

    /// Lowers every function now (a program's scripts, before their bytecode goes).
    pub(crate) fn lower_all(&self) {
        self.forge.lower_all(false);
    }

    /// Whether a function is called by name through an `any`, so its bytecode stays.
    pub(crate) fn is_dynamic_entry(&self, function: &FunctionRef) -> bool {
        self.forge.is_dynamic_entry(function)
    }

    pub(crate) fn find_function(&self, qualified_name: &str, arity: i32) -> Option<FunctionRef> {
        self.base.find(qualified_name, arity)
    }

    /// The function a host call with these arguments runs, and all the arguments it takes: the one taking
    /// exactly as many, else one whose parameters past them all have a default the host can give (a literal, or none
    /// for a `...rest`), those filled in. Null when there is neither.
    ///
    /// `find` the function taking so many arguments (its object counted), or null; `passed` what the host passed;
    /// `first` 1 for a method or constructor, whose object comes first, else 0.
    pub(crate) fn with_defaults(
        find: impl Fn(i32) -> Option<FunctionRef>,
        passed: &[Option<HostObject>],
        first: i32,
    ) -> Option<(FunctionRef, Vec<Option<HostObject>>)> {
        if let Some(exact) = find(passed.len() as i32 + first) {
            return Some((exact, passed.to_vec()));
        }

        for more in 1..=16 {
            let Some(function) = find(passed.len() as i32 + first + more) else {
                continue;
            };

            let Some(parameters) = function.borrow().symbol().map(|s| s.parameters()) else {
                continue;
            };

            let mut full: Vec<Option<HostObject>> = passed.to_vec();
            full.resize(passed.len() + more as usize, None);
            let mut given = true;
            let mut i = passed.len();
            while i < full.len() && given {
                let parameter = &parameters[i];
                if parameter.is_varargs() {
                    full[i] = Some(Rc::new(Vec::<Option<HostObject>>::new()));
                } else {
                    given = match parameter.default_value() {
                        Some(fallback) => Self::constant(&fallback, &mut full[i]),
                        None => false,
                    };
                }

                i += 1;
            }

            if given {
                return Some((function, full));
            }
        }

        None
    }

    /// Runs a function: its object (for a method) and arguments made into words, its result read back.
    ///
    /// What the script throws unwinds as a panic carrying the `ASLException` (an `ASLExceptionUnwinding`), which the
    /// host's entry points catch ([`ForgeCalls::catching`]); a function Forge cannot run is a panic of its own (the
    /// C# `NotSupportedException`), as is an argument of another script's.
    pub(crate) fn invoke(&self, function: &FunctionRef, self_: Option<&ForgeInstance>, arguments: &[Option<HostObject>]) -> Option<HostObject> {
        let _gate = ForgeGate::enter();
        let mut reason = None;
        let callee = self.forge.prepare(function, &mut reason);
        let name = function.borrow().name().to_string();
        if callee.is_null() {
            panic!("Forge cannot run '{}': {}", name, reason.unwrap_or_default());
        }

        // A generic's body is made for each type it is used with; the host names none, so there is no body to run
        let symbol = function.borrow().symbol().cloned();
        if let Some(generic) = symbol.as_ref().filter(|s| !s.is_instantiation() && !s.type_parameters().is_empty()) {
            panic!("'{}' is generic: the host calls a function of the script that uses it with its types", generic.name());
        }

        let parameters = symbol.as_ref().map(|s| s.parameters()).unwrap_or_default();
        let kept: Vec<BytecodeType> = function.borrow().parameter_types.clone();
        let first = if self_.is_none() { 0 } else { 1 };
        let mut words = vec![0u64; arguments.len() + first];
        if let Some(instance) = self_ {
            words[0] = instance.block() as u64;
        }

        // Each argument held while the rest are made: making one can collect
        let mut held = 0;
        let ran = catch_unwind(AssertUnwindSafe(|| unsafe {
            let f = ForgeStack::calling();
            for i in 0..arguments.len() {
                // An object of another script would outlive it here: that script's classes go with it
                let from = arguments[i]
                    .as_ref()
                    .and_then(|a| a.downcast_ref::<Rc<dyn ASLInstance>>())
                    .and_then(|a| a.as_any().downcast_ref::<ForgeInstance>())
                    .and_then(|a| a.from().cloned());
                if from.is_some_and(|from| !std::ptr::eq(Rc::as_ptr(&from), self)) {
                    panic!("argument {} is an object of another script (Parameter 'arguments')", i + 1);
                }

                let r#type = self.seen(parameters.get(i).map(|p| p.r#type()), &kept[first + i]);
                let parameter_name = match parameters.get(i) {
                    Some(p) => p.name().to_string(),
                    None => format!("argument {}", i + 1),
                };
                let word = ForgeValues::argument_of(f, arguments[i].as_ref(), r#type.as_ref(), &parameter_name);
                words[first + i] = word;
                if matches!(kept[first + i].kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) && word != 0 {
                    ForgeTemporaries::hold(word as *mut u64);
                    held += 1;
                }
            }

            let mut result = 0u64;
            let thrown = ForgeCalls::invoke(callee, &words, &mut result);
            if !thrown.is_null() {
                std::panic::resume_unwind(Box::new(ASLExceptionUnwinding(ASLException::of(thrown, self.me.upgrade(), 0))));
            }

            let return_type = symbol.as_ref().map(|s| s.return_type());
            let read = self.seen(return_type, &function.borrow().return_type);
            ForgeValues::object_of(result, read.as_ref(), self.me.upgrade().as_ref())
        }));
        ForgeTemporaries::release(held);
        match ran {
            Ok(value) => value,
            Err(payload) => resume_unwind(payload),
        }
    }

    fn is_exception(r#type: &TypeSymbol) -> bool {
        let mut at = Some(r#type.clone());
        while let Some(link) = at {
            if link.qualified_name() == "System.Exception" {
                return true;
            }

            at = link.base_symbol();
        }

        false
    }

    // A default written as a literal (or a negative number)
    fn constant(expression: &Expression, value: &mut Option<HostObject>) -> bool {
        *value = None;
        match expression {
            Expression::LiteralExpression(literal) => match literal.literal {
                TokenKind::IntLiteral => {
                    let number = Literals::integer(&literal.text);
                    *value = Some(if number.wants_long { Rc::new(number.value) as HostObject } else { Rc::new(number.value as i32) });
                    true
                }
                TokenKind::FloatLiteral | TokenKind::DoubleLiteral => {
                    *value = Some(Rc::new(Literals::real(&literal.text)));
                    true
                }
                TokenKind::StringLiteral => {
                    *value = Some(Rc::new(Literals::text(&literal.text)));
                    true
                }
                TokenKind::CharLiteral => {
                    *value = Some(Rc::new(char::from_u32(Literals::character(&literal.text) as u32).unwrap_or('\u{FFFD}')));
                    true
                }
                TokenKind::True | TokenKind::False => {
                    *value = Some(Rc::new(literal.literal == TokenKind::True));
                    true
                }
                TokenKind::Null => true,
                _ => false,
            },
            Expression::UnaryExpression(unary) if unary.operator == TokenKind::Minus && unary.operand.is_some() => {
                let mut positive = None;
                if !Self::constant(unary.operand.as_ref().unwrap(), &mut positive) {
                    return false;
                }

                let positive = positive.as_ref().map(|p| &**p as &dyn Any);
                *value = if let Some(&whole) = positive.and_then(|p| p.downcast_ref::<i32>()) {
                    Some(Rc::new(whole.wrapping_neg()))
                } else if let Some(&whole) = positive.and_then(|p| p.downcast_ref::<i64>()) {
                    Some(Rc::new(whole.wrapping_neg()))
                } else if let Some(&real) = positive.and_then(|p| p.downcast_ref::<f64>()) {
                    Some(Rc::new(-real))
                } else {
                    None
                };
                value.is_some()
            }
            _ => false,
        }
    }

    // A type as the host reads and writes it: an instantiation keeps its generic's signature, so a `T` there is the
    // number or bool it was made for when the bytecode keeps one, else any reference
    fn seen(&self, declared: Option<ASLType>, kept: &BytecodeType) -> Option<ASLType> {
        if !declared.as_ref().is_some_and(|d| d.as_type_parameter().is_some()) {
            return declared;
        }

        let types = self.base.compilation().types();
        match kept.kind {
            BytecodeTypeKind::I1 => Some(types.bool()),
            BytecodeTypeKind::I8 => Some(types.primitive_of(TypeKind::Byte)),
            BytecodeTypeKind::I32 => Some(types.primitive_of(TypeKind::Int)),
            BytecodeTypeKind::I64 => Some(types.primitive_of(TypeKind::Long)),
            BytecodeTypeKind::F32 => Some(types.primitive_of(TypeKind::Float)),
            BytecodeTypeKind::F64 => Some(types.primitive_of(TypeKind::Double)),
            _ => None,
        }
    }

    // The function's prepared code when every argument and the result are a number or a bool of
    // exactly the host types given; null sends the call the general way
    fn typed_callee(&self, name: &str, arguments: &[TypeId], result: TypeId) -> Option<*mut ForgeCallee> {
        let function = self.base.function_of(name, arguments.len() as i32);
        let symbol = function.borrow().symbol().cloned()?;
        let parameters = symbol.parameters();
        if parameters.len() != arguments.len() || !Self::fits(&symbol.return_type(), result) {
            return None;
        }

        for i in 0..arguments.len() {
            if !Self::fits(&parameters[i].r#type(), arguments[i]) {
                return None;
            }
        }

        let mut reason = None;
        let callee = self.forge.prepare(&function, &mut reason);
        if callee.is_null() {
            panic!("Forge cannot run '{}': {}", function.borrow().name(), reason.unwrap_or_default());
        }

        Some(callee)
    }

    fn fits(r#type: &ASLType, host: TypeId) -> bool {
        match r#type.kind() {
            TypeKind::Int => host == TypeId::of::<i32>(),
            TypeKind::Long => host == TypeId::of::<i64>(),
            TypeKind::Float => host == TypeId::of::<f32>(),
            TypeKind::Double => host == TypeId::of::<f64>(),
            TypeKind::Bool => host == TypeId::of::<bool>(),
            _ => false,
        }
    }

    fn run(callee: *mut ForgeCallee, words: &[u64]) -> u64 {
        let mut result = 0u64;
        let thrown = ForgeCalls::invoke(callee, words, &mut result);
        if !thrown.is_null() {
            std::panic::resume_unwind(Box::new(ASLExceptionUnwinding(unsafe { ASLException::of(thrown, None, (*callee).owner) })));
        }

        result
    }
}

impl ASLScript for ForgeScript {
    fn base(&self) -> &ASLScriptBase {
        &self.base
    }

    fn context(&self) -> &dyn ScriptContext {
        &*self.context
    }

    fn shared_value(&self, id: i32) -> f64 {
        ForgeLibrary::shared_value_of(self.forge.owner(), id)
    }

    fn memory_held(&self) -> i64 {
        ForgeLimits::held_by(self.forge.owner())
    }

    fn animation_ended(&self, callback: i32, finished: bool) {
        ForgeLibrary::shared_callback_for(self.forge.owner(), callback, finished);
    }

    fn cancel(&self) {
        self.forge.cancel();
    }

    fn set_time_limit(&self, time: std::time::Duration) {
        self.forge.set_time_limit(time);
    }

    fn canceller(&self) -> std::sync::Arc<dyn Fn() + Send + Sync> {
        let (owner, alive) = (self.forge.owner(), self.alive.clone());
        std::sync::Arc::new(move || {
            if alive.load(std::sync::atomic::Ordering::SeqCst) {
                crate::forge::forge_limits::ForgeLimits::cancel(owner);
            }
        })
    }

    fn run_event_loop(&self) -> Result<i64, ASLException> {
        let Some(tick) = self.tick.as_ref() else {
            return Ok(-1);
        };

        let waited = ForgeCalls::catching(|| self.invoke(tick, None, &[]))?;
        Ok(waited.and_then(|w| w.downcast_ref::<i64>().copied()).unwrap_or(-1))
    }

    fn call(&self, qualified_name: &str, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, ASLException> {
        let _gate = ForgeGate::enter();
        let Some((function, full)) = Self::with_defaults(|arity| self.base.find(qualified_name, arity), arguments, 0) else {
            panic!(
                "the script has no '{}' taking {} argument{} (Parameter 'qualifiedName')",
                qualified_name,
                arguments.len(),
                if arguments.len() == 1 { "" } else { "s" }
            );
        };

        ForgeCalls::catching(|| self.invoke(&function, None, &full))
    }

    fn typed(&self, name: &str, arguments: &[TypeId], result: TypeId) -> Option<TypedFunction> {
        let callee = self.typed_callee(name, arguments, result)?;
        Some(Rc::new(move |words: &[u64]| ForgeCalls::catching(|| Self::run(callee, words))))
    }

    fn prepare(&self) {
        for function in self.module().functions.iter() {
            let file = function.borrow().symbol().and_then(|s| s.file()).map(|f| f.name().to_string());
            if file.is_some_and(|file| self.base.is_script_file(&file)) {
                let mut reason = None;
                self.forge.prepare(function, &mut reason);
            }
        }
    }

    fn create(&self, type_name: &str, arguments: &[Option<HostObject>]) -> Result<Rc<dyn ASLInstance>, ASLException> {
        let _gate = ForgeGate::enter();
        let Some(r#type) = self.compilation().find_type(type_name, -1) else {
            panic!("the script declares no type '{}' (Parameter 'typeName')", type_name);
        };

        if !r#type.type_parameters().is_empty() && r#type.instantiated_from().is_none() {
            panic!("'{}' is generic: the host makes one through a function of the script that names its types", type_name);
        }

        let made = unsafe { ForgeStructs::make(ForgeStack::calling(), &r#type) };
        let instance = Rc::new(ForgeInstance::new(made, self.me.upgrade(), 0));

        // The field initialisers, base class first, as `new` runs them: the constructor sees the declared values
        let mut chain: Vec<TypeSymbol> = Vec::new();
        let mut link = Some(r#type.clone());
        while let Some(at) = link {
            link = at.base_symbol();
            chain.push(at);
        }

        ForgeCalls::catching(|| {
            for i in (0..chain.len()).rev() {
                if let Some(init) = self.base.find(&format!("{}.$init", chain[i].qualified_name()), 1) {
                    self.invoke(&init, Some(&instance), &[]);
                }
            }

            // A constructor is a method named after its type, taking its object first
            let constructor = format!("{}.{}", r#type.qualified_name(), r#type.name());
            if let Some((constructor, full)) = Self::with_defaults(|arity| self.base.find(&constructor, arity), arguments, 1) {
                self.invoke(&constructor, Some(&instance), &full);
            } else if !arguments.is_empty() {
                panic!(
                    "'{}' has no constructor taking {} argument{} (Parameter 'arguments')",
                    type_name,
                    arguments.len(),
                    if arguments.len() == 1 { "" } else { "s" }
                );
            }
        })?;

        Ok(instance as Rc<dyn ASLInstance>)
    }

    fn dispose_with(&self, disposing: bool) {
        if !disposing {
            return;
        }

        let _gate = ForgeGate::enter();
        self.alive.store(false, std::sync::atomic::Ordering::SeqCst);
        let owner = self.forge.owner();
        self.forge.dispose();

        // What the host still holds of it is let go of: its classes are forgotten next
        ForgeRoots::drop(owner);

        // Compiled over the shared library: forget everything its tables hold of this script (of a program, once
        // its last script is gone: the others use the same types)
        let last = self.program.as_ref().map(|p| p.dropped()).unwrap_or(true);
        let compilation = self.compilation();
        if last {
            if let Some(library) = compilation.library() {
                let owned = compilation.own_types();
                if !owned.is_empty() {
                    library.types().forget(&owned);
                    library.instantiations().forget(&owned);
                    ForgeTypes::forget(&owned);
                    RuntimeLayout::forget(&owned);
                    ForgeDynamic::forget(&owned);
                    Layout::forget(&owned);
                }
            }

            compilation.cut_cycles();
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod smoke_tests {
    use std::rc::Rc;

    use crate::runtime::foreign::HostObject;
    use crate::scripting::asl_options::ASLOptions;
    use crate::scripting::asl_script::ASLScript;

    fn run(body: &str, entry: &str, arguments: &[Option<HostObject>]) -> Option<HostObject> {
        let source = format!("module M\n{{\n    public static class Program\n    {{\n{}\n    }}\n}}\n", body);
        let mut options = ASLOptions::new();
        options.standard_library = false;
        options.file_name = "m.asl".to_string();
        options.listings = true;
        let script = <dyn ASLScript>::forge(&source, Some(options)).unwrap_or_else(|e| panic!("compile: {:?}", e.to_string()));
        let result = script.call(entry, arguments).unwrap_or_else(|e| panic!("run: {}", e));
        let failures = crate::forge::forge_listing::ForgeListing::failures(&*script);
        assert!(failures.is_empty(), "not lowered: {:?}", failures);
        let listings = crate::forge::forge_listing::ForgeListing::of(&*script);
        assert!(!listings.is_empty());
        script.dispose();
        result
    }

    #[test]
    fn adds() {
        let made = run("public static function add(a: int, b: int): int { return a + b; }", "M.Program.add", &[Some(Rc::new(2i32)), Some(Rc::new(40i32))]);
        assert_eq!(made.and_then(|v| v.downcast_ref::<i32>().copied()), Some(42));
    }

    #[test]
    fn loops_and_calls() {
        let made = run(
            "public static function fib(n: int): int { if (n < 2) { return n; } return Program.fib(n - 1) + Program.fib(n - 2); }\n\
             public static function sum(n: int): long { let total: long = 0; for (let i = 0; i < n; i++) { total += Program.fib(i % 10); } return total; }",
            "M.Program.sum",
            &[Some(Rc::new(100i32))],
        );
        assert_eq!(made.and_then(|v| v.downcast_ref::<i64>().copied()), Some(880));
    }

    #[test]
    fn objects_and_strings() {
        let made = run(
            "public static function name(n: int): string { const parts = new int[n]; for (let i = 0; i < n; i++) { parts[i] = i * i; } return $\"n={parts[n - 1]}\"; }",
            "M.Program.name",
            &[Some(Rc::new(5i32))],
        );
        assert_eq!(made.and_then(|v| v.downcast_ref::<String>().cloned()), Some("n=16".to_string()));
    }

    fn run_module(source: &str, entry: &str) -> Option<HostObject> {
        let mut options = ASLOptions::new();
        options.standard_library = false;
        options.file_name = "m.asl".to_string();
        let script = <dyn ASLScript>::forge(source, Some(options)).unwrap_or_else(|e| panic!("compile: {:?}", e.to_string()));
        let failures = crate::forge::forge_listing::ForgeListing::failures(&*script);
        assert!(failures.is_empty(), "not lowered: {:?}", failures);
        let result = script.call(entry, &[]).unwrap_or_else(|e| panic!("run: {}", e));
        script.dispose();
        result
    }

    #[test]
    fn classes_structs_and_catches() {
        let source = r#"
module M
{
    public struct Point
    {
        public x: int;
        public y: int;
    }

    public class Shape
    {
        public virtual function area(): int { return 0; }
    }

    public class Square extends Shape
    {
        private side: int;
        public Square(side: int) { self.side = side; }
        public override function area(): int { return self.side * self.side; }
    }

    public static class Program
    {
        public static function ask(): int
        {
            let p = new Point();
            p.x = 3;
            p.y = 4;
            const shape: Shape = new Square(5);
            let total = shape.area() + p.x * p.y;
            return total;
        }
    }
}
"#;
        let made = run_module(source, "M.Program.ask");
        assert_eq!(made.and_then(|v| v.downcast_ref::<i32>().copied()), Some(37));
    }
}
