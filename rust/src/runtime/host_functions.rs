use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::script_context::ScriptContext;
use super::script_object::ScriptString;
use super::value::Value;
use crate::scripting::asl_exception::ASLException;

/// What a host function does when a script calls it.
///
/// `context`: what the script runs in, for output and for making objects. `arguments`: what the call
/// passed, receiver first for an instance method. Returns what it produced.
///
/// What a C# host function throws, a Rust one returns as its error: the engine turns a
/// [`HostException`] into the script's exception ([`RuntimeRules::fault_for`](super::runtime_rules::RuntimeRules::fault_for)),
/// and one carrying a script's own exception goes on as itself.
pub type HostFunction = Rc<dyn Fn(&dyn ScriptContext, &[Value]) -> Result<Value, HostException>>;

/// Which of .NET's exceptions a host's failure stands for: the ones that mean something to a script
/// ([`RuntimeRules::fault_for`](super::runtime_rules::RuntimeRules::fault_for)), and the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostExceptionKind {
    /// `NullReferenceException`: something used through a null.
    NullReference,

    /// `ArgumentNullException`.
    ArgumentNull,

    /// `IndexOutOfRangeException`.
    IndexOutOfRange,

    /// `ArgumentOutOfRangeException`.
    ArgumentOutOfRange,

    /// `NotImplementedException`.
    NotImplemented,

    /// `NotSupportedException`.
    NotSupported,

    /// `InvalidOperationException`.
    InvalidOperation,

    /// `ArgumentException`.
    Argument,

    /// `TargetInvocationException`: what a binding reaching its method indirectly wraps the real one in ([`HostException::inner`]).
    TargetInvocation,

    /// A script's own exception, come back through the host ([`HostException::script`]).
    Script,

    /// Anything else.
    Other,
}

/// What a host function failed with: the Rust stand-in for `System.Exception`, as far as a script can see one.
pub struct HostException {
    /// Which exception it stands for.
    pub kind: HostExceptionKind,

    /// What it says.
    pub message: String,

    /// What it wraps, for a [`HostExceptionKind::TargetInvocation`].
    pub inner: Option<Box<HostException>>,

    /// The script's exception, for a [`HostExceptionKind::Script`]: it goes on as itself.
    pub script: Option<Box<ASLException>>,
}

impl HostException {
    /// A failure of one kind.
    pub fn new(kind: HostExceptionKind, message: impl Into<String>) -> HostException {
        HostException { kind, message: message.into(), inner: None, script: None }
    }

    /// A `NullReferenceException`.
    pub fn null_reference(message: impl Into<String>) -> HostException {
        HostException::new(HostExceptionKind::NullReference, message)
    }

    /// An `InvalidOperationException`.
    pub fn invalid_operation(message: impl Into<String>) -> HostException {
        HostException::new(HostExceptionKind::InvalidOperation, message)
    }
}

impl From<ASLException> for HostException {
    fn from(thrown: ASLException) -> HostException {
        HostException {
            kind: HostExceptionKind::Script,
            message: thrown.script_message().to_string(),
            inner: None,
            script: Some(Box::new(thrown)),
        }
    }
}

impl fmt::Display for HostException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl fmt::Debug for HostException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for HostException {}

/// The methods a script declares `extern` and the host implements.
///
/// This is how a script reaches the world. It is deliberately not a foreign-function interface:
/// there is no calling convention to describe, no marshalling to get wrong and no way to hand a
/// script a raw pointer. An extern takes and returns the same values every other method does.
///
/// Bound by qualified name, and looked up once when a call first reaches it. Nothing here is
/// registered by default beyond the pure ones — arithmetic, a clock, a bit mixer — because a host
/// that wants a script to touch its filesystem should have to say so.
///
/// A host function may bind more functions while a script runs. All table borrows end before
/// the callback executes.
pub struct HostFunctions {
    bindings: RefCell<Bindings>,
}

#[derive(Default)]
struct Bindings {
    bound: HashMap<String, usize>,
    overloads: HashMap<i32, HashMap<String, usize>>,
    functions: Vec<HostFunction>,
    identity: Option<Rc<()>>,
}

// The token identifies this table and its set of names and arities. The site holds neither
// the context nor a callback alive when the host replaces its bindings.
pub(crate) struct HostBinding {
    identity: Rc<()>,
    slot: usize,
}

impl Bindings {
    fn slot(&self, name: &str, arity: i32) -> Option<usize> {
        self.overloads.get(&arity).and_then(|group| group.get(name)).or_else(|| self.bound.get(name)).copied()
    }

    fn bind(&mut self, name: &str, arity: Option<i32>, implementation: HostFunction) -> Option<HostFunction> {
        let slots = match arity {
            Some(n) => self.overloads.entry(n).or_default(),
            None => &mut self.bound,
        };
        if let Some(&slot) = slots.get(name) {
            return Some(std::mem::replace(&mut self.functions[slot], implementation));
        }

        // A new overload can take precedence over a name-only binding at an existing site.
        slots.insert(name.to_owned(), self.functions.len());
        self.functions.push(implementation);
        self.identity = None;
        None
    }
}

impl HostFunctions {
    /// Creates a table with the pure functions already in it.
    pub fn new() -> HostFunctions {
        let host = HostFunctions { bindings: RefCell::new(Bindings::default()) };
        host.bind_standard();
        host
    }

    /// Binds one function: `qualified_name` the method's qualified name, as the script declares it.
    pub fn bind(&self, qualified_name: &str, implementation: HostFunction) {
        // Release the replaced callback after the borrow, in case its destructor calls the host.
        let _previous = self.bindings.borrow_mut().bind(qualified_name, None, implementation);
    }

    /// Binds one of several methods sharing a name: `arity` how many arguments it takes, the receiver counted.
    ///
    /// A property's getter and its setter are one name: `Thing.Value(self)` reads and
    /// `Thing.Value(self, v)` writes. Bound by name alone the second would replace the first and
    /// reading a property would assign to it, so anything with an overload set says how many
    /// arguments it wanted.
    pub fn bind_arity(&self, qualified_name: &str, arity: i32, implementation: HostFunction) {
        let _previous = self.bindings.borrow_mut().bind(qualified_name, Some(arity), implementation);
    }

    /// Finds a function, or null when nothing bound it.
    pub fn find(&self, qualified_name: &str) -> Option<HostFunction> {
        let bindings = self.bindings.borrow();
        let slot = *bindings.bound.get(qualified_name)?;
        Some(bindings.functions[slot].clone())
    }

    /// Finds the one of that name taking this many arguments (the receiver counted), or null when nothing bound it.
    ///
    /// The count is tried first and the bare name second, so a host that bound one function under a
    /// name it knows is unique keeps working without saying how many arguments it takes.
    pub fn find_arity(&self, qualified_name: &str, arity: i32) -> Option<HostFunction> {
        let bindings = self.bindings.borrow();
        let slot = bindings.slot(qualified_name, arity)?;
        Some(bindings.functions[slot].clone())
    }

    /// Resolves a fixed call site against the current host and overload set.
    pub(crate) fn resolve(&self, name: &str, arity: i32, cache: &mut Option<HostBinding>) -> Option<HostFunction> {
        let mut bindings = self.bindings.borrow_mut();
        if let (Some(identity), Some(binding)) = (&bindings.identity, &*cache) {
            if Rc::ptr_eq(identity, &binding.identity) {
                return Some(bindings.functions[binding.slot].clone());
            }
        }

        let slot = bindings.slot(name, arity)?;
        let identity = bindings.identity.get_or_insert_with(|| Rc::new(())).clone();
        *cache = Some(HostBinding { identity, slot });
        Some(bindings.functions[slot].clone())
    }

    pub(crate) fn argument(arguments: &[Value], index: i32) -> Value {
        if (index as u32 as usize) < arguments.len() {
            arguments[index as usize].clone()
        } else {
            Value::default()
        }
    }

    /// The functions that are the same wherever a script runs.
    ///
    /// A clock, random bits, a bit mixer, the log. Everything with a side effect outside the process —
    /// files, the network, threads — is left for a host to bind deliberately, so a script that
    /// reaches for one in an environment that did not offer it fails loudly rather than quietly
    /// doing nothing.
    fn bind_standard(&self) {
        // The library's own work is not here: every one of its externs is one native instruction (forge/forge_library.rs)
        self.bind(
            "System.Platform.unixMilliseconds",
            Rc::new(|_, _| {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
                Ok(Value::int(now))
            }),
        );

        // A seed, not a sequence. What a script does with it is the script's business — and keeping
        // the generator in the language is what makes a run reproducible from a seed it chose.
        self.bind("System.Platform.randomBits", Rc::new(|_, _| Ok(Value::int(random_bits()))));

        self.bind("System.Diagnostics.Debug.write", Rc::new(HostFunctions::write));
    }

    fn write(context: &dyn ScriptContext, arguments: &[Value]) -> Result<Value, HostException> {
        let message = HostFunctions::argument(arguments, 1)
            .object()
            .and_then(|object| object.downcast::<ScriptString>().map(|text| text.text().to_string()))
            .unwrap_or_default();
        let output = context.output();
        let _ = writeln!(output.borrow_mut(), "[{}] {}", HostFunctions::argument(arguments, 0).bits(), message);
        Ok(Value::default())
    }
}

impl Default for HostFunctions {
    fn default() -> HostFunctions {
        HostFunctions::new()
    }
}

// System.Random.Shared.NextInt64(): a non-negative 63-bit number from a generator seeded by the OS's
// hasher keys and the clock (no dependency to ask the OS for randomness directly)
fn random_bits() -> i64 {
    use std::cell::Cell;
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    thread_local! {
        static STATE: Cell<u64> = Cell::new({
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
            hasher.finish() | 1
        });
    }

    STATE.with(|state| {
        // splitmix64
        let mut z = state.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
        state.set(z);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 1) as i64
    })
}
