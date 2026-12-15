use std::fmt;
use std::rc::Rc;

use super::asl_instance::ASLInstance;
use crate::diagnostics::Diagnostic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instance::ForgeInstance;
use crate::forge::forge_script::ForgeScript;

/// An exception a script threw and did not catch, arriving in the host.
///
/// The error of every call into a script. A script stopped by a limit arrives as one too, saying
/// which limit ([`limit`](ASLException::limit)): the C# subclass [`ASLLimitException`] converts into it.
#[derive(Clone)]
pub struct ASLException {
    message: String,
    script_type: String,
    script_message: String,
    thrown: Option<Rc<dyn ASLInstance>>,
    limit: Option<ASLLimit>,
}

impl ASLException {
    /// What it says: `type: message` (the C# `Exception.Message`).
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The exception's class, qualified.
    pub fn script_type(&self) -> &str {
        &self.script_type
    }

    /// Its number, as compile errors have theirs: the 800s, one per fault the runtime raises
    /// (ASL801 a null, ASL802 an index out of range…), ASL800 for any other exception a script threw,
    /// ASL810–812 for a script stopped by a limit.
    pub fn code(&self) -> &'static str {
        match self.script_type.as_str() {
            "System.NullReferenceException" => "ASL801",
            "System.OutOfRangeException" | "System.Collections.IndexOutOfRange" => "ASL802",
            "System.InvalidCastException" => "ASL803",
            "System.DivideByZeroException" => "ASL804",
            "System.StackOverflowException" => "ASL805",
            "System.NotImplementedException" => "ASL806",
            "System.InvalidOperationException" | "System.Collections.KeyNotFound" => "ASL807",
            "System.ArgumentException" => "ASL808",
            "System.TimeoutException" => "ASL810",
            "System.OutOfMemoryException" => "ASL811",
            "System.OperationCanceledException" => "ASL812",
            _ => "ASL800",
        }
    }

    /// The exception's message.
    pub fn script_message(&self) -> &str {
        &self.script_message
    }

    /// The exception object, to read more from (`get("_message")`), when there is one.
    pub fn thrown(&self) -> Option<&Rc<dyn ASLInstance>> {
        self.thrown.as_ref()
    }

    /// Which limit stopped the script, when it is an [`ASLLimitException`] (the C# `is ASLLimitException`).
    pub fn limit(&self) -> Option<ASLLimit> {
        self.limit
    }

    /// An exception of the script's: `script_type` its class, qualified
    /// (`System.InvalidOperationException`); `thrown` the exception object itself, when there is one.
    pub fn new(script_type: &str, script_message: &str, thrown: Option<Rc<dyn ASLInstance>>) -> ASLException {
        ASLException {
            message: format!("{}: {}", script_type, script_message),
            script_type: script_type.to_string(),
            script_message: script_message.to_string(),
            thrown,
            limit: None,
        }
    }

    /// What Forge threw.
    ///
    /// # Safety
    /// `thrown` is a live exception block of Forge's.
    pub(crate) unsafe fn of(thrown: *mut u64, script: Option<Rc<ForgeScript>>, owner: i32) -> ASLException {
        let (r#type, message) = ForgeExceptions::describe(thrown);
        let instance: Rc<dyn ASLInstance> = Rc::new(ForgeInstance::new(thrown, script, owner));
        ASLException::new(&r#type, &message, Some(instance))
    }
}

impl fmt::Display for ASLException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl fmt::Debug for ASLException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ASLException({})", self.message)
    }
}

impl std::error::Error for ASLException {}

/// An [`ASLException`] unwinding as a panic, as the C# exception unwinds through the host's frames:
/// `std::panic::resume_unwind(Box::new(ASLExceptionUnwinding(thrown)))`, caught with `downcast::<ASLExceptionUnwinding>()`.
///
/// `resume_unwind` takes only what is `Send`, and an `ASLException` holds the thrown object in an `Rc`. A
/// panic is caught on the thread that raised it (Forge catches every one where the host called in),
/// so the exception never leaves its thread: what this wrapper promises, and all it is for.
pub struct ASLExceptionUnwinding(pub ASLException);

// SAFETY: raised and caught on the same thread (see above); never sent anywhere
unsafe impl Send for ASLExceptionUnwinding {}

/// Which limit stopped a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ASLLimit {
    /// It ran longer than its time limit allows ([`ASLOptions::time_limit`](super::asl_options::ASLOptions::time_limit)).
    Time,

    /// It held more memory than its limit ([`ASLOptions::memory_limit`](super::asl_options::ASLOptions::memory_limit)), or every script
    /// together more than the runtime's ([`ASLRuntime::memory_limit`](super::asl_runtime::ASLRuntime::memory_limit)).
    Memory,

    /// The host asked it to stop (`ASLScript::cancel`).
    Cancelled,
}

/// A script stopped by a limit: too long, too much memory, or cancelled by the host.
///
/// Not something the script can catch: a script that loops forever, or keeps everything it ever made,
/// would otherwise catch its own stop and carry on. It goes straight to the host, through every frame,
/// with no `catch` or `finally` of the script's on the way; the script stays usable for the
/// next call.
///
/// Plain data (no exception object), so it is `Send` and an engine may unwind with it
/// (`std::panic::resume_unwind`, so no panic hook prints it) to the call that catches it; that call hands it on as an [`ASLException`].
#[derive(Clone, Debug)]
pub struct ASLLimitException {
    script_type: String,
    script_message: String,
    limit: ASLLimit,
}

impl ASLLimitException {
    /// Which limit stopped it.
    pub fn limit(&self) -> ASLLimit {
        self.limit
    }

    /// The exception's class: `System.TimeoutException`, `System.OutOfMemoryException` or `System.OperationCanceledException`.
    pub fn script_type(&self) -> &str {
        &self.script_type
    }

    /// What happened.
    pub fn script_message(&self) -> &str {
        &self.script_message
    }

    /// A script stopped by a limit: `message` what happened.
    pub fn new(limit: ASLLimit, message: impl Into<String>) -> ASLLimitException {
        let script_type = match limit {
            ASLLimit::Time => "System.TimeoutException",
            ASLLimit::Memory => "System.OutOfMemoryException",
            ASLLimit::Cancelled => "System.OperationCanceledException",
        };

        ASLLimitException { script_type: script_type.to_string(), script_message: message.into(), limit }
    }
}

impl From<ASLLimitException> for ASLException {
    fn from(stopped: ASLLimitException) -> ASLException {
        let mut exception = ASLException::new(&stopped.script_type, &stopped.script_message, None);
        exception.limit = Some(stopped.limit);
        exception
    }
}

impl fmt::Display for ASLLimitException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.script_type, self.script_message)
    }
}

impl std::error::Error for ASLLimitException {}

/// A script that does not compile.
#[derive(Clone, Debug)]
pub struct ASLCompileException {
    message: String,
    errors: Vec<Diagnostic>,
}

impl ASLCompileException {
    /// What it says: the first ten errors, a line each.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Every error, where it is and what is wrong.
    pub fn errors(&self) -> &[Diagnostic] {
        &self.errors
    }

    /// The errors: what the compiler reported.
    pub fn new(errors: Vec<Diagnostic>) -> ASLCompileException {
        let lines: Vec<String> = errors.iter().take(10).map(|d| format!("  {}", d.format(None))).collect();
        ASLCompileException { message: format!("the script does not compile:\n{}", lines.join("\n")), errors }
    }
}

impl fmt::Display for ASLCompileException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ASLCompileException {}
