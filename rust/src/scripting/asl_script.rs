//! The C# abstract class is the trait [`ASLScript`], which an engine's script implements (Forge's
//! `ForgeScript`); the state the abstract class keeps is [`ASLScriptBase`], which the implementor
//! holds and lends out through [`base`](ASLScript::base). The members the C# keeps protected for the
//! engine (`Find`, `Method`, `Function(name, arity)`, `IsScriptFile`) are on the base. The C# generic
//! members, and those the static `Forge`/`Compile` of `ASLScript.Create.cs`, are on `dyn ASLScript`
//! (`<dyn ASLScript>::forge(source, None)`).
//!
//! Values cross as [`HostObject`]s (`Rc<dyn Any>`): a number as the machine type, text as a `String`,
//! one of the script's objects as an `Rc<dyn ASLInstance>` inside one.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::asl_exception::ASLException;
use super::asl_instance::ASLInstance;
use crate::bytecode::bytecode_instruction::{BytecodeModule, FunctionRef};
use crate::diagnostics::Diagnostic;
use crate::runtime::foreign::HostObject;
use crate::runtime::host_functions::{HostFunction, HostFunctions};
use crate::runtime::script_context::{ScriptContext, TextWriter};
use crate::semantics::compilation::Compilation;
use crate::semantics::symbol::TypeSymbol;

/// A function of the script prepared for words: its arguments as words in, its result as a word out.
///
/// What an engine hands [`ASLScript::typed`] back when a function's arguments and result are all
/// numbers or bools of exactly the host types asked for: the fast way [`function1`](ASLScript::function1)
/// and the rest call it, with nothing allocated per call. (The Rust stand-in for the C# engine
/// overriding the generic `Function<T1, TResult>` and the rest, which a trait object cannot.)
pub type TypedFunction = Rc<dyn Fn(&[u64]) -> Result<u64, ASLException>>;

/// The state of the C# abstract class: what an engine's [`ASLScript`] holds.
pub struct ASLScriptBase {
    files: HashSet<String>,

    // What each name and arity was found to be, so a call by name searches once, not every time
    found: RefCell<HashMap<(String, i32), Option<FunctionRef>>>,

    compilation: Compilation,

    module: Rc<BytecodeModule>,

    warnings: RefCell<Vec<Diagnostic>>,
}

impl ASLScriptBase {
    /// What the script was compiled from.
    pub fn compilation(&self) -> &Compilation {
        &self.compilation
    }

    /// The script's bytecode.
    pub fn module(&self) -> &Rc<BytecodeModule> {
        &self.module
    }

    /// What the compiler warned of (the language's lint among them): the script runs all the same.
    pub fn warnings(&self) -> Vec<Diagnostic> {
        self.warnings.borrow().clone()
    }

    /// Says what the compiler warned of (the C# `init`: set as the script is made).
    pub(crate) fn set_warnings(&self, value: Vec<Diagnostic>) {
        *self.warnings.borrow_mut() = value;
    }

    /// A script over what was compiled.
    ///
    /// `compilation` the compilation; `module` its bytecode; `files` the script's own files, where
    /// [`run`](ASLScript::run) looks for its entry.
    pub fn new(compilation: Compilation, module: Rc<BytecodeModule>, files: impl IntoIterator<Item = String>) -> ASLScriptBase {
        ASLScriptBase {
            files: files.into_iter().collect(),
            found: RefCell::new(HashMap::new()),
            compilation,
            module,
            warnings: RefCell::new(Vec::new()),
        }
    }

    /// Whether a file is one of the script's own (rather than the library's or the host's).
    pub(crate) fn is_script_file(&self, name: &str) -> bool {
        self.files.contains(name)
    }

    /// A function by its name and how many arguments it takes (a method's object counted).
    ///
    /// # Panics
    /// The script has no such function (the C# `ArgumentException`).
    pub fn function_of(&self, qualified_name: &str, arity: i32) -> FunctionRef {
        self.find(qualified_name, arity).unwrap_or_else(|| {
            panic!("the script has no '{}' taking {} argument{}", qualified_name, arity, if arity == 1 { "" } else { "s" })
        })
    }

    /// A function by its name and arity (a method's object counted), or null.
    ///
    /// A function written outside any class is found by its module and name (`Shop.Price`), or by
    /// its name alone when the script has no module.
    pub fn find(&self, qualified_name: &str, arity: i32) -> Option<FunctionRef> {
        let key = (qualified_name.to_string(), arity);
        if let Some(function) = self.found.borrow().get(&key) {
            return function.clone();
        }

        let function = self.search(qualified_name, arity);
        self.found.borrow_mut().insert(key, function.clone());
        function
    }

    /// A method of a class or one it extends, by its name and arity (its object counted).
    pub fn method(&self, r#type: Option<&TypeSymbol>, member: &str, arity: i32) -> Option<FunctionRef> {
        let mut at = r#type.cloned();
        while let Some(link) = at {
            if let Some(found) = self.find(&format!("{}.{}", link.qualified_name(), member), arity) {
                return Some(found);
            }

            at = link.base_symbol();
        }

        None
    }

    fn search(&self, qualified_name: &str, arity: i32) -> Option<FunctionRef> {
        let functions = &self.module.functions;
        functions
            .iter()
            .find(|f| {
                let f = f.borrow();
                f.name() == qualified_name && f.parameter_types.len() as i32 == arity
            })
            .or_else(|| {
                functions.iter().find(|f| {
                    let f = f.borrow();
                    f.parameter_types.len() as i32 == arity
                        && f.symbol().is_some_and(|symbol| self.owns(symbol.file().as_deref().map(|file| file.name())))
                        && ASLScriptBase::without_holder(f.name()) == qualified_name
                })
            })
            .cloned()
    }

    // Whether a function's file is one the script looks in: its own, or any when it names none
    fn owns(&self, file: Option<&str>) -> bool {
        match file {
            None => true,
            Some(name) => self.files.is_empty() || self.files.contains(name),
        }
    }

    // `Shop.$file$shop.Price` as it is written: `Shop.Price`
    fn without_holder(name: &str) -> String {
        let Some(at) = name.find("$file$") else {
            return name.to_string();
        };

        match name[at..].find('.') {
            None => name.to_string(),
            Some(end) => format!("{}{}", &name[..at], &name[at + end + 1..]),
        }
    }

    // The entry Run calls: the script body, Program.run, Program.main, else its one run or main
    fn entry(&self, arity: i32) -> String {
        let candidates: Vec<FunctionRef> = self
            .module
            .functions
            .iter()
            .filter(|f| {
                let f = f.borrow();
                f.parameter_types.len() as i32 == arity
                    && f.symbol().is_some_and(|symbol| {
                        (symbol.is_script_body() || symbol.name() == "run" || symbol.name() == "main")
                            && self.owns(symbol.file().as_deref().map(|file| file.name()))
                    })
            })
            .cloned()
            .collect();

        // Statements written straight in the file are the script, and run before anything else would
        let entry = candidates
            .iter()
            .find(|f| f.borrow().symbol().is_some_and(|symbol| symbol.is_script_body()))
            .or_else(|| candidates.iter().find(|f| f.borrow().name().ends_with(".Program.run")))
            .or_else(|| candidates.iter().find(|f| f.borrow().name().ends_with(".Program.main")))
            .or(if candidates.len() == 1 { candidates.first() } else { None });
        match entry {
            Some(entry) => entry.borrow().name().to_string(),
            None if candidates.is_empty() => panic!("the script declares no run or main to run"),
            None => panic!("the script declares several run and main methods: call one by name"),
        }
    }
}

/// A compiled script, ready to call: what [`forge`](<dyn ASLScript>::forge) gives.
///
/// Values cross by the types the script declares: numbers, `bool`, `char`, enums and `string` are
/// copied; arrays of those are copied both ways; the host's own objects arrive as themselves (the same
/// object, not a copy); one of the script's objects comes back as an [`ASLInstance`]. An exception the
/// script does not catch is an [`ASLException`].
///
/// The host's functions a script's `extern` methods call are bound with [`bind`](<dyn ASLScript>::bind),
/// or all at once for registered types with [`ASLOptions::foreign`](super::asl_options::ASLOptions::foreign).
///
/// Disposing is [`dispose`](ASLScript::dispose), as the C# `IDisposable` is: called once, when the
/// host is done with the script.
pub trait ASLScript {
    /// The script itself, to downcast to its implementation.
    fn as_any(&self) -> &dyn std::any::Any;

    /// The state the C# abstract class keeps.
    fn base(&self) -> &ASLScriptBase;

    /// What the script runs in: the context its host functions are handed.
    fn context(&self) -> &dyn ScriptContext;

    /// What the script was compiled from.
    fn compilation(&self) -> &Compilation {
        self.base().compilation()
    }

    /// The script's bytecode.
    fn module(&self) -> &Rc<BytecodeModule> {
        self.base().module()
    }

    /// Where what the script prints goes.
    fn output(&self) -> TextWriter {
        self.context().output()
    }

    /// Says where what the script prints goes.
    fn set_output(&self, value: TextWriter) {
        self.context().set_output(value);
    }

    /// The host functions the script's `extern` methods call.
    fn host(&self) -> &HostFunctions {
        self.context().host()
    }

    /// Where one of the script's shared values (Reanimated's, moved natively) is now: what a host
    /// reads each frame for an element bound to it, with no call into the script. 0 for an id it
    /// does not have.
    fn shared_value(&self, _id: i32) -> f64 {
        0.0
    }

    /// An animation the host ran for the script ended (an entering or exiting animation's
    /// `withCallback`): the callback the script kept as `callback` hears `finished` in its next frame.
    fn animation_ended(&self, _callback: i32, _finished: bool) {}

    /// Asks the script's running code to stop, from any thread: what is running ends with an
    /// [`ASLLimitException`](super::asl_exception::ASLLimitException) ([`ASLLimit::Cancelled`](super::asl_exception::ASLLimit::Cancelled))
    /// within a few microseconds.
    fn cancel(&self) {}

    /// What [`cancel`](ASLScript::cancel)s the script from another thread: the script itself stays on its own (an
    /// `Rc`), what the C# `Cancel()` does from any thread is this, handed to the thread that cancels. Calling it once
    /// the script is disposed does nothing to it.
    fn canceller(&self) -> std::sync::Arc<dyn Fn() + Send + Sync> {
        std::sync::Arc::new(|| {})
    }

    /// How long one call into the script may run from its next call on (`ASLOptions::time_limit`
    /// was the first; zero: no limit). A host gives a longer limit to what it runs while loading
    /// (a plugin's setup) than to what runs every frame. A call already running keeps its deadline.
    fn set_time_limit(&self, _time: std::time::Duration) {}

    /// One turn of the script's event loop: its microtasks, then every timer that is due
    /// (`setTimeout`, `setInterval`, `Promise.delay`), each followed by what it queued. A game calls it
    /// once a frame; a tool with nothing else to do may sleep for what it returns.
    ///
    /// Milliseconds until the next timer is due, or -1 when none is waiting. Microtasks need no call:
    /// they run after every call into the script, before it returns.
    fn run_event_loop(&self) -> Result<i64, ASLException> {
        Ok(-1)
    }

    /// The memory this script holds now (bytes: what the last collection found it keeps, plus what it has made since
    /// that the runtime has counted), against its [`ASLOptions::memory_limit`](super::asl_options::ASLOptions::memory_limit);
    /// -1 when the backend does not count it.
    fn memory_held(&self) -> i64 {
        -1
    }

    /// Calls one of the script's static methods: `qualified_name` its name, module and type included
    /// (`Game.Rules.Double`). What it returned, or what the script threw.
    ///
    /// # Panics
    /// The script has no such method (the C# `ArgumentException`).
    fn call(&self, qualified_name: &str, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, ASLException>;

    /// The function's prepared code when every argument and the result are a number or a bool of
    /// exactly the host types given (`i32`, `i64`, `f32`, `f64`, `bool`); null sends the call the
    /// general way. What [`function0`](<dyn ASLScript>::function0) and the rest ask first: the C#
    /// engine's override of the generic `Function`s. None unless an engine says otherwise.
    fn typed(&self, _name: &str, _arguments: &[TypeId], _result: TypeId) -> Option<TypedFunction> {
        None
    }

    /// Gets every function the script's own code reaches ready now, rather than on its first call:
    /// no pause the first time something runs.
    fn prepare(&self) {}

    /// Makes one of the script's objects, running the constructor that takes these arguments:
    /// `type_name` its class, qualified (`Game.Player`).
    ///
    /// # Panics
    /// The script declares no such type, or it has no constructor taking so many.
    fn create(&self, type_name: &str, arguments: &[Option<HostObject>]) -> Result<Rc<dyn ASLInstance>, ASLException>;

    /// Lets go of what the script holds (the C# `Dispose()`).
    fn dispose(&self) {
        self.dispose_with(true);
    }

    /// Lets go of what the script holds: `disposing` whether this is [`dispose`](ASLScript::dispose)
    /// rather than a finalizer (the C# `Dispose(bool)`).
    fn dispose_with(&self, _disposing: bool) {}
}

impl dyn ASLScript {
    /// Binds a host function to an `extern` method the script declares: `qualified_name` the
    /// method's name, module and type included. This script, to bind more.
    pub fn bind(&self, qualified_name: &str, body: HostFunction) -> &dyn ASLScript {
        self.host().bind(qualified_name, body);
        self
    }

    /// Binds a host function to the `extern` method of that name taking `arity` arguments (a
    /// getter and its setter share a name). This script, to bind more.
    pub fn bind_arity(&self, qualified_name: &str, arity: i32, body: HostFunction) -> &dyn ASLScript {
        self.host().bind_arity(qualified_name, arity, body);
        self
    }

    /// Waits for a promise the script gave back (an async function's, or its top's), running the event
    /// loop until it settles: its value, or its rejection as an [`ASLException`]. Anything that is no
    /// promise comes back as it is. What a tool does with a script's result; a game runs
    /// [`run_event_loop`](ASLScript::run_event_loop) once a frame instead.
    ///
    /// # Panics
    /// It is pending with nothing left to settle it (the C# `InvalidOperationException`).
    pub fn run_until_settled(&self, value: Option<HostObject>) -> Result<Option<HostObject>, ASLException> {
        let is_instance = value.as_ref().is_some_and(|v| v.downcast_ref::<Rc<dyn ASLInstance>>().is_some());
        if !is_instance || self.base().find("System.EventLoop.settled", 1).is_none() {
            return Ok(value);
        }

        let settled = |script: &dyn ASLScript| -> Result<bool, ASLException> {
            let answer = script.call("System.EventLoop.settled", std::slice::from_ref(&value))?;
            Ok(!answer.is_some_and(|a| a.downcast_ref::<bool>() == Some(&false)))
        };

        while !settled(self)? {
            let wait = self.run_event_loop()?;
            if wait < 0 && !settled(self)? {
                panic!("the promise never settles: nothing is left to run");
            }

            if wait > 0 {
                std::thread::sleep(std::time::Duration::from_millis(wait.min(50) as u64));
            }
        }

        self.call("System.EventLoop.outcome", std::slice::from_ref(&value))
    }

    /// Runs the script's top-level statements, else `Program.run`, `Program.main`, or its one `run` or
    /// `main`. What it returned.
    ///
    /// # Panics
    /// The script has nothing to run, or several (the C# `InvalidOperationException`).
    pub fn run(&self, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, ASLException> {
        let entry = self.base().entry(arguments.len() as i32);
        self.call(&entry, arguments)
    }

    /// Calls one of the script's static methods, its result as a host type: what it returned, or
    /// null when it is not one.
    pub fn call_as<T: Clone + 'static>(&self, qualified_name: &str, arguments: &[Option<HostObject>]) -> Result<Option<T>, ASLException> {
        Ok(<dyn ASLInstance>::r#as::<T>(self.call(qualified_name, arguments)?))
    }

    /// A function of the script as a host closure, looked up once: the fast way to call one again
    /// and again. Numbers and bools (`i32`, `i64`, `f32`, `f64`, `bool`) go straight in and out, with
    /// nothing allocated per call. `name` its name (`Rules.Score`, or a function outside any class by its name).
    pub fn function0<R: Clone + 'static>(self: &Rc<Self>, name: &str) -> Box<dyn Fn() -> Result<Option<R>, ASLException>> {
        if let Some(callee) = self.typed(name, &[], TypeId::of::<R>()) {
            return Box::new(move || Ok(Some(ScriptWords::result::<R>(callee(&[])?))));
        }

        let (script, name) = (self.clone(), name.to_string());
        Box::new(move || script.call_as::<R>(&name, &[]))
    }

    /// [`function0`](<dyn ASLScript>::function0) for a function of one argument.
    pub fn function1<T1: Clone + 'static, R: Clone + 'static>(self: &Rc<Self>, name: &str) -> Box<dyn Fn(T1) -> Result<Option<R>, ASLException>> {
        if let Some(callee) = self.typed(name, &[TypeId::of::<T1>()], TypeId::of::<R>()) {
            return Box::new(move |a| Ok(Some(ScriptWords::result::<R>(callee(&[ScriptWords::word(&a)])?))));
        }

        let (script, name) = (self.clone(), name.to_string());
        Box::new(move |a| script.call_as::<R>(&name, &[ScriptWords::boxed(a)]))
    }

    /// [`function0`](<dyn ASLScript>::function0) for a function of two arguments.
    pub fn function2<T1: Clone + 'static, T2: Clone + 'static, R: Clone + 'static>(
        self: &Rc<Self>,
        name: &str,
    ) -> Box<dyn Fn(T1, T2) -> Result<Option<R>, ASLException>> {
        if let Some(callee) = self.typed(name, &[TypeId::of::<T1>(), TypeId::of::<T2>()], TypeId::of::<R>()) {
            return Box::new(move |a, b| Ok(Some(ScriptWords::result::<R>(callee(&[ScriptWords::word(&a), ScriptWords::word(&b)])?))));
        }

        let (script, name) = (self.clone(), name.to_string());
        Box::new(move |a, b| script.call_as::<R>(&name, &[ScriptWords::boxed(a), ScriptWords::boxed(b)]))
    }

    /// [`function0`](<dyn ASLScript>::function0) for a function of three arguments.
    pub fn function3<T1: Clone + 'static, T2: Clone + 'static, T3: Clone + 'static, R: Clone + 'static>(
        self: &Rc<Self>,
        name: &str,
    ) -> Box<dyn Fn(T1, T2, T3) -> Result<Option<R>, ASLException>> {
        let types = [TypeId::of::<T1>(), TypeId::of::<T2>(), TypeId::of::<T3>()];
        if let Some(callee) = self.typed(name, &types, TypeId::of::<R>()) {
            return Box::new(move |a, b, c| {
                Ok(Some(ScriptWords::result::<R>(callee(&[ScriptWords::word(&a), ScriptWords::word(&b), ScriptWords::word(&c)])?)))
            });
        }

        let (script, name) = (self.clone(), name.to_string());
        Box::new(move |a, b, c| script.call_as::<R>(&name, &[ScriptWords::boxed(a), ScriptWords::boxed(b), ScriptWords::boxed(c)]))
    }

    /// [`function0`](<dyn ASLScript>::function0) for a function of four arguments.
    #[allow(clippy::type_complexity)]
    pub fn function4<T1: Clone + 'static, T2: Clone + 'static, T3: Clone + 'static, T4: Clone + 'static, R: Clone + 'static>(
        self: &Rc<Self>,
        name: &str,
    ) -> Box<dyn Fn(T1, T2, T3, T4) -> Result<Option<R>, ASLException>> {
        let types = [TypeId::of::<T1>(), TypeId::of::<T2>(), TypeId::of::<T3>(), TypeId::of::<T4>()];
        if let Some(callee) = self.typed(name, &types, TypeId::of::<R>()) {
            return Box::new(move |a, b, c, d| {
                let words = [ScriptWords::word(&a), ScriptWords::word(&b), ScriptWords::word(&c), ScriptWords::word(&d)];
                Ok(Some(ScriptWords::result::<R>(callee(&words)?)))
            });
        }

        let (script, name) = (self.clone(), name.to_string());
        Box::new(move |a, b, c, d| {
            script.call_as::<R>(&name, &[ScriptWords::boxed(a), ScriptWords::boxed(b), ScriptWords::boxed(c), ScriptWords::boxed(d)])
        })
    }

    /// What the compiler warned of (the language's lint among them): the script runs all the same.
    pub fn warnings(&self) -> Vec<Diagnostic> {
        self.base().warnings()
    }
}

/// A number or a bool as the word a function takes, and a word as one: what Forge's `Word<T>` and
/// `Result<T>` do, the host type asked by its `TypeId` (each check a constant once `T` is known).
pub struct ScriptWords;

impl ScriptWords {
    /// A number or a bool as its word (an `f32` widened to the `f64` a word holds).
    pub fn word<T: 'static>(value: &T) -> u64 {
        let any: &dyn Any = value;
        if let Some(&number) = any.downcast_ref::<i32>() {
            return number as i64 as u64;
        }

        if let Some(&number) = any.downcast_ref::<i64>() {
            return number as u64;
        }

        if let Some(&number) = any.downcast_ref::<f64>() {
            return number.to_bits();
        }

        if let Some(&number) = any.downcast_ref::<f32>() {
            return (number as f64).to_bits();
        }

        u64::from(any.downcast_ref::<bool>().copied().unwrap_or(false))
    }

    /// A word as `T`: an `i32`, `i64`, `f32`, `f64` or `bool`.
    ///
    /// # Panics
    /// `T` is none of them (an engine hands back a [`TypedFunction`] only for those).
    pub fn result<T: 'static>(word: u64) -> T {
        let made: Box<dyn Any> = match TypeId::of::<T>() {
            t if t == TypeId::of::<i32>() => Box::new(word as i64 as i32),
            t if t == TypeId::of::<i64>() => Box::new(word as i64),
            t if t == TypeId::of::<f64>() => Box::new(f64::from_bits(word)),
            t if t == TypeId::of::<f32>() => Box::new(f64::from_bits(word) as f32),
            _ => Box::new(word != 0),
        };

        *made.downcast::<T>().unwrap_or_else(|_| panic!("a word is a number or a bool, not a {}", std::any::type_name::<T>()))
    }

    // An argument crossing the general way, as C# boxes it
    fn boxed<T: 'static>(value: T) -> Option<HostObject> {
        Some(Rc::new(value) as HostObject)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holders_are_left_out_of_names() {
        assert_eq!(ASLScriptBase::without_holder("Shop.$file$shop.Price"), "Shop.Price");
        assert_eq!(ASLScriptBase::without_holder("Shop.Price"), "Shop.Price");
        assert_eq!(ASLScriptBase::without_holder("$file$shop"), "$file$shop");
    }

    #[test]
    fn words_cross_both_ways() {
        assert_eq!(ScriptWords::result::<i32>(ScriptWords::word(&-5i32)), -5);
        assert_eq!(ScriptWords::result::<i64>(ScriptWords::word(&(1i64 << 40))), 1 << 40);
        assert_eq!(ScriptWords::result::<f64>(ScriptWords::word(&2.5f64)), 2.5);
        assert_eq!(ScriptWords::result::<f32>(ScriptWords::word(&1.5f32)), 1.5);
        assert!(ScriptWords::result::<bool>(ScriptWords::word(&true)));
    }
}
