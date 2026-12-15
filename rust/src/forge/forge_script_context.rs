use std::rc::Rc;

use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_roots::ForgeReference;
use crate::forge::forge_runtime::{ForgeCallee, ForgeStack};
use crate::forge::forge_strings::ForgeTemporaries;
use crate::forge::forge_values::ForgeValues;
use crate::runtime::host_functions::HostFunctions;
use crate::runtime::script_context::{ScriptContext, ScriptContextBase, TextWriter};
use crate::runtime::script_object::{ObjectKind, ScriptObject};
use crate::runtime::value::Value;
use crate::scripting::asl_exception::{ASLException, ASLExceptionUnwinding};
use crate::semantics::compilation::Compilation;

/// What a Forge script runs in: the context its host functions are handed.
pub struct ForgeScriptContext {
    base: ScriptContextBase,
    module: Rc<ForgeModule>,
}

impl ForgeScriptContext {
    /// The module the script's code is lowered in.
    pub fn module(&self) -> &Rc<ForgeModule> {
        &self.module
    }

    pub fn new(compilation: Compilation, module: Rc<ForgeModule>) -> ForgeScriptContext {
        ForgeScriptContext { base: ScriptContextBase::new(compilation), module }
    }
}

impl ScriptContext for ForgeScriptContext {
    fn compilation(&self) -> &Compilation {
        &self.base.compilation
    }

    fn output(&self) -> TextWriter {
        self.base.output.borrow().clone()
    }

    fn set_output(&self, value: TextWriter) {
        *self.base.output.borrow_mut() = value;
    }

    fn host(&self) -> &HostFunctions {
        &self.base.host
    }

    /// Calls a delegate or closure the script handed the host.
    ///
    /// The error is what the script threw.
    fn invoke(&self, callable: Option<&Rc<dyn ScriptObject>>, arguments: &[Value]) -> Result<Value, ASLException> {
        let Some(reference) = callable.and_then(|c| c.downcast::<ForgeReference>()).filter(|r| r.kind() == ObjectKind::Delegate) else {
            return Ok(Value::default());
        };

        ForgeCalls::catching(|| unsafe {
            let f = ForgeStack::calling();
            let mut words = vec![0u64; arguments.len()];
            let mut held = 0;
            for i in 0..arguments.len() {
                let made = if arguments[i].object().is_none() { std::ptr::null_mut() } else { ForgeValues::made(f, &arguments[i], None) };
                if !made.is_null() {
                    ForgeTemporaries::hold(made);
                    held += 1;
                }

                words[i] = if !made.is_null() { made as u64 } else { arguments[i].bits() as u64 };
            }

            let mut all = Vec::new();
            let callee: *mut ForgeCallee = ForgeCalls::through(reference.block(), &words, &mut all);
            let mut result = 0u64;
            let thrown = ForgeCalls::invoke(callee, &all, &mut result);
            ForgeTemporaries::release(held);
            if !thrown.is_null() {
                std::panic::resume_unwind(Box::new(ASLExceptionUnwinding(ASLException::of(thrown, None, (*callee).owner))));
            }

            if (*callee).returns == ForgeCallee::RETURNS_REFERENCE {
                let mut value = Value::default();
                ForgeValues::try_value(result as *mut u64, &mut value, self.module.owner());
                return value;
            }

            if (*callee).returns == ForgeCallee::RETURNS_NOTHING {
                Value::default()
            } else {
                Value::int(result as i64)
            }
        })
    }
}
