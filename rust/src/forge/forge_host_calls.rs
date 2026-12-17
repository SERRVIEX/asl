// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::bytecode::layout::Layout;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instance::ForgeInstance;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_runtime::{ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::forge_values::ForgeValues;
use crate::runtime::host_functions::HostBinding;
use crate::runtime::runtime_rules::RuntimeRules;
use crate::runtime::script_context::ScriptContext;
use crate::runtime::value::Value;
use crate::semantics::r#type::ASLType;

/// Calls from Forge into functions a host binds: files, the network, its own natives.
///
/// Each site resolves its binding in the current module context. Changing the host or adding an
/// overload invalidates the cached slot. A missing binding raises `NotImplementedException`.
///
/// The arguments become the runtime's values ([`ForgeValues`]) and the result comes back the
/// same way; what the host throws is what the script catches. While the host runs, the calling frame
/// is [`ForgeStack::calling`], so the host can call back into the script (a handler it was
/// given) and its frames go on after this one. A call through here is a host call with values
/// made, not one native instruction: the standard functions that run hot have handlers of their own
/// (`ForgeLibrary`).
pub struct ForgeHostCalls;

struct ForgeHostCallsStatics {
    sites: Vec<Option<Rc<HostSite>>>,
    free_sites: Vec<i32>,
    contexts: HashMap<i32, Rc<dyn ScriptContext>>,
}

static STATICS: ForgeGlobal<ForgeHostCallsStatics> =
    ForgeGlobal::new(|| ForgeHostCallsStatics { sites: Vec::new(), free_sites: Vec::new(), contexts: HashMap::new() });

impl ForgeHostCalls {
    pub const KIND_NUMBER: i32 = 0;
    pub const KIND_REAL: i32 = 1;
    pub const KIND_REFERENCE: i32 = 2;
    pub const KIND_NOTHING: i32 = 3;

    /// A plain struct: this and its class's id.
    pub const KIND_STRUCT: i32 = 4;

    /// The context a module's calls go to.
    pub fn attach(module: i32, context: Option<Rc<dyn ScriptContext>>) {
        let s = STATICS.get();
        unsafe {
            match context {
                None => {
                    (*s).contexts.remove(&module);
                }
                Some(context) => {
                    (*s).contexts.insert(module, context);
                }
            }
        }
    }

    /// A call site: the function's name, where its arguments are and what they are; its number.
    pub fn site(module: i32, name: &str, words: Vec<i32>, kinds: Vec<i32>, result: i32, r#type: ASLType) -> i32 {
        let made = Rc::new(HostSite { module, name: name.to_string(), words, kinds, result, r#type, binding: RefCell::new(None) });
        let s = STATICS.get();
        unsafe {
            if let Some(free) = (*s).free_sites.pop() {
                (*s).sites[free as usize] = Some(made);
                return free;
            }

            (*s).sites.push(Some(made));
            (*s).sites.len() as i32 - 1
        }
    }

    /// The frame words a site passes (what compiled code must have up to date before it).
    pub fn words_of(site: i32) -> Vec<i32> {
        unsafe { (*STATICS.get()).sites[site as usize].as_ref().map(|s| s.words.clone()).unwrap_or_default() }
    }

    /// Forgets a module's sites and context (it is gone).
    pub fn forget(module: i32) {
        let s = STATICS.get();
        unsafe {
            (*s).contexts.remove(&module);
            for i in 0..(*s).sites.len() {
                if (*s).sites[i].as_ref().is_some_and(|site| site.module == module) {
                    (*s).sites[i] = None;
                    (*s).free_sites.push(i as i32);
                }
            }
        }
    }

    // A call to a host function: D is the site
    #[inline(never)]
    pub unsafe fn call(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let s = STATICS.get();
        let site = (*s).sites[(*ip).d as usize].clone().expect("a host call site");
        let context = (*s).contexts.get(&site.module).cloned();
        let function = context.as_ref().and_then(|c| c.host().resolve(&site.name, site.words.len() as i32, &mut site.binding.borrow_mut()));
        let (Some(context), Some(function)) = (context, function) else {
            return ForgeExceptions::raise(ip, f, "System.NotImplementedException", &format!("'{}' has no body", site.name));
        };

        // A host only borrows its arguments. Each reentrant call gets independent storage.
        let mut inline: [Value; 4] = std::array::from_fn(|_| Value::null());
        let mut rest;
        let arguments = if site.words.len() <= inline.len() {
            &mut inline[..site.words.len()]
        } else {
            rest = vec![Value::null(); site.words.len()];
            rest.as_mut_slice()
        };
        for i in 0..arguments.len() {
            let word = *f.add(site.words[i] as usize);
            let owner = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).owner;
            if site.kinds[i] >= Self::KIND_STRUCT {
                if word != 0 {
                    arguments[i] = ForgeValues::struct_of(word as *mut u64, &ForgeTypes::type_of(site.kinds[i] - Self::KIND_STRUCT), owner);
                }
            } else if site.kinds[i] != Self::KIND_REFERENCE {
                arguments[i] = Value::int(word as i64);
            } else if !ForgeValues::try_value(word as *mut u64, &mut arguments[i], owner) {
                return ForgeExceptions::raise(
                    ip,
                    f,
                    "System.NotImplementedException",
                    &format!("'{}' was given something the host cannot read", site.name),
                );
            }
        }

        let outer = ForgeStack::calling();
        ForgeStack::set_calling(f);
        let produced = function(&*context, arguments);
        ForgeStack::set_calling(outer);
        ForgeLimits::returned(f);
        let produced = match produced {
            Ok(produced) => produced,
            Err(thrown) => {
                let from_script = thrown
                    .script
                    .as_ref()
                    .and_then(|e| e.thrown().cloned())
                    .and_then(|i| i.as_any().downcast_ref::<ForgeInstance>().map(|i| i.block()));
                if let Some(block) = from_script {
                    // A script exception that came back through the host goes on as itself
                    return ForgeExceptions::throw(ip, f, block);
                }

                let real = RuntimeRules::unwrapped(&thrown);
                return ForgeExceptions::raise(ip, f, RuntimeRules::fault_for(real), &real.message);
            }
        };

        match site.result {
            Self::KIND_NOTHING => {}
            Self::KIND_REFERENCE => {
                let made = ForgeValues::made(f, &produced, Some(&site.r#type));
                let is_other = || Layout::struct_of(Some(&site.r#type)).is_some_and(|given| !ForgeValues::is_of(made, &given));
                if if made.is_null() { !produced.is_null() } else { is_other() } {
                    return ForgeExceptions::raise(
                        ip,
                        f,
                        "System.NotImplementedException",
                        &format!("'{}' gave back something Forge cannot hold", site.name),
                    );
                }

                *f.add((*ip).a as usize) = made as u64;
            }
            _ => *f.add((*ip).a as usize) = produced.bits() as u64,
        }

        ip.add(1)
    }
}

struct HostSite {
    module: i32,
    name: String,
    words: Vec<i32>,
    kinds: Vec<i32>,
    result: i32,
    r#type: ASLType,
    binding: RefCell<Option<HostBinding>>,
}
