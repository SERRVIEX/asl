use crate::bytecode::bytecode_instruction::FunctionRef;
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_dynamic::{ForgeDynamic, HIT_COUNT};
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_handles::ForgeHandles;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_runtime::{ForgeCallee, ForgeContext, ForgeGlobal, ForgeStack};
use crate::forge::forge_strings::ForgeTemporaries;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::runtime_rules::RuntimeRules;
use crate::semantics::builtins::Builtins;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, MethodSymbol, ParameterSymbol, TypeSymbol};
use std::rc::{Rc, Weak};

/// What is done to an `any` by calling: `value.speak(1)` and `f(1)`, worked out on what it holds when it
/// runs, for every kind of value alike.
///
/// Every call passes the receiver and an array of boxed arguments to a generated entry. That entry binds
/// defaults and rest arguments and uses ordinary assignment conversions before making the typed call.
pub struct ForgeDynamicCalls;

// No objects or native callee addresses live here. A hit only selects the same generated adapter; argument
// conversion, default/rest binding, captures, and the receiver still come from the current call.
const SITE_COUNT: usize = 256;
static SITES: ForgeGlobal<Vec<Option<Box<CallSite>>>> = ForgeGlobal::new(|| (0..SITE_COUNT).map(|_| None).collect());

// The calls resolved last, by the instruction, what it was called on and what its arguments were: the entry to run.
// Only calls whose choice rests on those alone: a few arguments, none an array or a function
const HIT_ARGUMENTS: usize = 4;
static HITS: ForgeGlobal<[CallHit; HIT_COUNT]> = ForgeGlobal::new(|| [CallHit::NONE; HIT_COUNT]);

// A shape no hit has: an array's or a function's
const UNKNOWN: u64 = u64::MAX;

// Tells a function's callee from an object's kind and class
const FUNCTION_BIT: u64 = 1 << 63;

impl ForgeDynamicCalls {
    /// Releases sites that belong to, or resolve functions through, a module being disposed.
    pub fn forget_module(module: i32) {
        unsafe {
            *HITS.get() = [CallHit::NONE; HIT_COUNT];
            for at in (*SITES.get()).iter_mut() {
                let Some(site) = at else {
                    continue;
                };

                if site.module == module || site.entries.iter().any(|e| e.module_id == Some(module)) {
                    *at = None;
                }
            }
        }
    }

    /// Forgets shapes before a disposed script's runtime type numbers can be reused.
    pub fn forget_types() {
        unsafe {
            *HITS.get() = [CallHit::NONE; HIT_COUNT];
            (*SITES.get()).iter_mut().for_each(|site| *site = None);
        }
    }

    // DynamicCall: A the answer, B the value, C the arguments (an any[]); the name the instruction's
    #[inline(never)]
    pub unsafe fn call(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = *f.add((*ip).b as usize) as *mut u64;
        let given = *f.add((*ip).c as usize) as *mut u64;
        if !given.is_null() && !ForgeDynamic::is_list(given) {
            return ForgeDynamic::not_a_list(ip, f);
        }

        // Fields given to the object since could be what is called: those are looked for first
        if !target.is_null() && Sweeper::kind_of(*target) == Sweeper::KIND_OBJECT && (*target & Sweeper::PROPERTIES_BIT) == 0 {
            let receiver = *target & ForgeDynamic::RECEIVER_BITS;
            let hit = Self::hit_of(ip, receiver, given);
            if !hit.is_null() {
                return Self::run(ip, f, (*hit).callee, target as u64, given);
            }

            return Self::call_remembered(ip, f, target, given, ForgeExceptions::name_ref((*ip).table as isize as i32), receiver);
        }

        Self::call_named(ip, f, target, given, ForgeExceptions::name_ref((*ip).table as isize as i32))
    }

    #[inline(always)]
    unsafe fn hit_of(ip: *mut ForgeInstruction, receiver: u64, given: *mut u64) -> *const CallHit {
        let hit = (HITS.get() as *const CallHit).add(ForgeDynamic::hit_at(ip, receiver));
        if (*hit).address != ip || (*hit).receiver != receiver {
            return std::ptr::null();
        }

        let count = if given.is_null() { 0 } else { *given.add(1) as usize };
        if (*hit).count != count {
            return std::ptr::null();
        }

        for i in 0..count {
            if (*hit).arguments[i] != Self::fast_shape(*given.add(2 + i) as *mut u64) {
                return std::ptr::null();
            }
        }

        hit
    }

    // Remembers what an instruction's call came to, when its receiver and arguments' shapes are all it rests on
    unsafe fn remember(ip: *mut ForgeInstruction, receiver: u64, given: *mut u64, callee: *mut ForgeCallee) {
        let count = if given.is_null() { 0 } else { *given.add(1) as usize };
        if count > HIT_ARGUMENTS {
            return;
        }

        let mut hit = CallHit { address: ip, receiver, callee, count, arguments: [0; HIT_ARGUMENTS] };
        for i in 0..count {
            hit.arguments[i] = Self::fast_shape(*given.add(2 + i) as *mut u64);
            if hit.arguments[i] == UNKNOWN {
                return;
            }
        }

        *(HITS.get() as *mut CallHit).add(ForgeDynamic::hit_at(ip, receiver)) = hit;
    }

    // What an overload is chosen by, in a word (what shape_of tells apart); UNKNOWN for an array or a function
    #[inline(always)]
    unsafe fn fast_shape(value: *mut u64) -> u64 {
        if value.is_null() {
            return 0;
        }

        let header = *value & ForgeDynamic::RECEIVER_BITS;
        match header >> 32 {
            Sweeper::KIND_BOX => {
                let word = *value.add(1) as i64;
                if header as u32 == ForgeCasts::tag(BytecodeTypeKind::I64) as u32 && word == word as i32 as i64 {
                    header | Sweeper::MARK_BIT
                } else {
                    header
                }
            }
            Sweeper::KIND_OBJECT | Sweeper::KIND_FOREIGN => header,
            Sweeper::KIND_STRING => Sweeper::KIND_STRING << 32,
            _ => UNKNOWN,
        }
    }

    /// Calls a value's method by its name, its arguments an `any[]` (or null for none): what a call on an `any` does,
    /// and reflection's `invoke`. The answer goes to A.
    pub unsafe fn call_named(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64, given: *mut u64, name: &str) -> *mut ForgeInstruction {
        Self::call_remembered(ip, f, target, given, name, 0)
    }

    // With its receiver's bits, the name is the instruction's own, and what is found is remembered for it
    unsafe fn call_remembered(
        ip: *mut ForgeInstruction,
        f: *mut u64,
        mut target: *mut u64,
        given: *mut u64,
        name: &str,
        receiver: u64,
    ) -> *mut ForgeInstruction {
        if target.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", &format!("'{}' was called on a null", name));
        }

        if Sweeper::kind_of(*target) == Sweeper::KIND_DELEGATE && name == "invoke" {
            return Self::invoke_value(ip, f, target, given, "invoke");
        }

        // An own field shadows inherited methods, as a JavaScript member access does
        let mut field = 0u64;
        if ForgeDynamic::member(ip, f, target, name, &mut field) {
            ForgeTemporaries::hold(target);
            let next = Self::invoke_value(ip, f, field as *mut u64, given, name);
            ForgeTemporaries::release(1);
            return next;
        }

        let count = if given.is_null() { 0 } else { *given.add(1) as i32 };
        let caller = *f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee;
        let module = ForgeModule::of((*caller).module);
        if let Some(module) = &module {
            if let Some(method) = Self::resolved(ip, f, module, Selection::Method, target, name, None, given) {
                let mut reason = None;
                let callee = module.prepare(&method, &mut reason);
                if callee.is_null() {
                    return ForgeExceptions::raise(
                        ip,
                        f,
                        "System.NotSupportedException",
                        &format!("'{}' cannot run: {}", name, reason.unwrap_or_default()),
                    );
                }

                if receiver != 0 {
                    Self::remember(ip, receiver, given, callee);
                }

                return Self::run(ip, f, callee, target as u64, given);
            }
        }

        // An array: what a typed array has, System.Arrays's, the array its first argument
        if Sweeper::kind_of(*target) == Sweeper::KIND_ARRAY {
            if let Some(arrays) = &module {
                ForgeTemporaries::hold(target);
                if !given.is_null() {
                    ForgeTemporaries::hold(given);
                }

                // Numbers boxed, as System.Arrays's functions take an any[] here (a copy: what changes an array in place
                // changes the copy)
                target = ForgeDynamic::boxed_items(f, target);
                ForgeTemporaries::hold(target);
                let with_array = Sweeper::allocate(f, 3 + count as i64, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Any)));
                *with_array.add(1) = (count + 1) as u64;
                *with_array.add(2) = target as u64;
                for i in 0..count as usize {
                    *with_array.add(3 + i) = *given.add(2 + i);
                }

                let found = Self::resolved(ip, f, arrays, Selection::Array, target, name, None, with_array);
                let next = found.map(|function| {
                    let mut reason = None;
                    let callee = arrays.prepare(&function, &mut reason);
                    if callee.is_null() {
                        ForgeExceptions::raise(
                            ip,
                            f,
                            "System.NotSupportedException",
                            &format!("'{}' cannot run: {}", name, reason.unwrap_or_default()),
                        )
                    } else {
                        Self::run(ip, f, callee, 0, with_array)
                    }
                });
                ForgeTemporaries::release(if !given.is_null() { 3 } else { 2 });
                if let Some(next) = next {
                    return next;
                }
            }
        }

        // A Type: what reflection gives one, System.Types's, the type its first argument
        if let Some(reflection) = module.as_ref().filter(|_| ForgeHandles::qualified_name_of(target).is_some()) {
            ForgeTemporaries::hold(target);
            if !given.is_null() {
                ForgeTemporaries::hold(given);
            }

            let with_type = Sweeper::allocate(f, 3 + count as i64, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Any)));
            *with_type.add(1) = (count + 1) as u64;
            *with_type.add(2) = target as u64;
            for i in 0..count as usize {
                *with_type.add(3 + i) = *given.add(2 + i);
            }

            let found = Self::resolved(ip, f, reflection, Selection::Type, target, name, None, with_type);
            let next = found.map(|function| {
                let mut reason = None;
                let callee = reflection.prepare(&function, &mut reason);
                if callee.is_null() {
                    ForgeExceptions::raise(ip, f, "System.NotSupportedException", &format!("'{}' cannot run: {}", name, reason.unwrap_or_default()))
                } else {
                    Self::run(ip, f, callee, 0, with_type)
                }
            });
            ForgeTemporaries::release(if !given.is_null() { 2 } else { 1 });
            if let Some(next) = next {
                return next;
            }
        }

        ForgeExceptions::raise(
            ip,
            f,
            "System.InvalidOperationException",
            &format!(
                "{} has no method '{}' taking {} argument{}",
                ForgeDynamic::describe(target),
                name,
                count,
                if count == 1 { "" } else { "s" }
            ),
        )
    }

    // DynamicInvoke: A the answer, B the function, C the arguments (an any[]); the name (what was called) the instruction's
    #[inline(never)]
    pub unsafe fn invoke(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let given = *f.add((*ip).c as usize) as *mut u64;
        if !given.is_null() && !ForgeDynamic::is_list(given) {
            return ForgeDynamic::not_a_list(ip, f);
        }

        let name = ForgeExceptions::name_ref((*ip).table as isize as i32);
        Self::invoke_value(ip, f, *f.add((*ip).b as usize) as *mut u64, *f.add((*ip).c as usize) as *mut u64, name)
    }

    #[inline(never)]
    pub unsafe fn close_iterator(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = *f.add((*ip).b as usize) as *mut u64;
        let caller = *f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee;
        if target.is_null() {
            return ip.add(1);
        }

        let module = ForgeModule::of((*caller).module).expect("the caller's module");
        let r#type = ForgeTypes::type_of(*target as u32 as i32);
        let qualified = Self::qualified_member(&r#type, "$close");
        let Some(method) = module.function_named(&qualified, 1) else {
            return ip.add(1);
        };

        let mut reason = None;
        let callee = module.prepare(&method, &mut reason);
        if callee.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NotSupportedException",
                &format!("iterator cannot close: {}", reason.unwrap_or_default()),
            );
        }

        let outer = ForgeStack::calling();
        ForgeStack::set_calling(f);
        let mut result = 0u64;
        let thrown = ForgeCalls::invoke(callee, &[target as u64], &mut result);
        ForgeStack::set_calling(outer);
        if thrown.is_null() {
            ip.add(1)
        } else {
            ForgeExceptions::throw(ip, f, thrown)
        }
    }

    pub(crate) unsafe fn function_value(mut value: *mut u64) -> *mut u64 {
        while !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_DELEGATE {
            let callee = *value.add(2) as *mut ForgeCallee;
            let Some(module) = ForgeModule::of((*callee).module) else {
                break;
            };

            let Some(function) = module.function_of(callee) else {
                break;
            };

            if !module.is_dynamic_delegate(&function) {
                break;
            }

            value = *value.add(1) as *mut u64;
        }

        value
    }

    pub(crate) unsafe fn access(
        ip: *mut ForgeInstruction,
        f: *mut u64,
        target: *mut u64,
        name: &str,
        arguments: &[u64],
        next: &mut *mut ForgeInstruction,
    ) -> bool {
        *next = std::ptr::null_mut();
        if target.is_null() {
            return false;
        }

        ForgeTemporaries::hold(target);
        for &value in arguments {
            ForgeTemporaries::hold(value as *mut u64);
        }

        let given = Sweeper::allocate(f, 2 + arguments.len() as i64, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Any)));
        *given.add(1) = arguments.len() as u64;
        for (i, &value) in arguments.iter().enumerate() {
            *given.add(2 + i) = value;
        }

        ForgeTemporaries::hold(given);
        let id = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module;
        let module = ForgeModule::of(id);
        let method = module.as_ref().and_then(|module| Self::resolved(ip, f, module, Selection::Method, target, name, None, given));
        let found = match method {
            None => false,
            Some(method) => {
                let mut reason = None;
                let callee = module.as_ref().expect("the caller's module").prepare(&method, &mut reason);
                *next = if callee.is_null() {
                    ForgeExceptions::raise(ip, f, "System.NotSupportedException", &reason.unwrap_or_else(|| name.to_string()))
                } else {
                    Self::run(ip, f, callee, target as u64, given)
                };
                true
            }
        };
        ForgeTemporaries::release(1);
        ForgeTemporaries::release(1 + arguments.len() as i32);
        found
    }

    pub(crate) unsafe fn applicability(parameters: &[ParameterSymbol], given: *mut u64) -> i32 {
        let count = if given.is_null() { 0 } else { *given.add(1) as i32 };
        let rest = !parameters.is_empty() && parameters[parameters.len() - 1].is_varargs();
        let fixed_count = parameters.len() as i32 - if rest { 1 } else { 0 };
        let mut score = if rest { 1 } else { 0.max(count - fixed_count) * 8 };
        for i in 0..fixed_count {
            if i >= count && parameters[i as usize].default_value().is_none() {
                score += 4;
            }
        }

        let mut i = 0;
        while i < count && (rest || i < fixed_count) {
            let r#type = if i < fixed_count {
                parameters[i as usize].r#type()
            } else {
                parameters[parameters.len() - 1].r#type().as_array().expect("a rest parameter's array").element()
            };
            let value = *given.add(2 + i as usize) as *mut u64;
            i += 1;
            if value.is_null() {
                score += 1;
                continue;
            }

            if r#type.kind() == TypeKind::Any {
                score += 2;
                continue;
            }

            let kind = Sweeper::kind_of(*value);
            let storage = BytecodeType::of(Some(&r#type)).kind;
            if !matches!(storage, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
                if ForgeDynamic::fit_number(value, storage, false).is_none() {
                    return i32::MAX;
                }

                if *value as u32 != ForgeCasts::tag(storage) as u32 {
                    score += 1;
                }

                continue;
            }

            let delegate = r#type.as_aggregate().filter(|a| a.definition().aggregate_kind() == AggregateKind::Delegate);
            let fits = if r#type.kind() == TypeKind::String {
                kind == Sweeper::KIND_STRING
            } else if r#type.as_array().is_some() {
                ForgeCasts::fits_reference(value, &r#type)
            } else if r#type.as_nullable().is_some() {
                kind == Sweeper::KIND_BOX
            } else if delegate.is_some() {
                kind == Sweeper::KIND_DELEGATE
            } else if let Some(aggregate) = r#type.as_aggregate() {
                let id = *value as u32;
                (kind == Sweeper::KIND_OBJECT || kind == Sweeper::KIND_FOREIGN)
                    && id > 0
                    && id < ForgeCasts::BOX_TAG
                    && RuntimeRules::derives(Some(&ForgeTypes::type_of(id as i32)), &aggregate.definition())
            } else {
                true
            };
            if !fits {
                return i32::MAX;
            }

            // A function given where a function is wanted: the overload whose function takes as many parameters as it
            // does first (a map's `item => ...` and `(item, index) => ...`)
            if let (Some(wanted), Some(has)) = (delegate, Self::arity(value)) {
                let invoke = wanted.definition().members_ref().iter().filter_map(|m| m.as_method().cloned()).find(|m| m.name() == "invoke");
                if invoke.is_some_and(|invoke| invoke.parameters().len() as i32 != has) {
                    score += 3;
                }
            }
        }

        score
    }

    // The C#'s private Invoke(ip, f, made, given, name)
    unsafe fn invoke_value(ip: *mut ForgeInstruction, f: *mut u64, made: *mut u64, given: *mut u64, name: &str) -> *mut ForgeInstruction {
        if !made.is_null() && Sweeper::kind_of(*made) == Sweeper::KIND_DELEGATE {
            let hit = Self::hit_of(ip, *made.add(2) | FUNCTION_BIT, given);
            if !hit.is_null() {
                return Self::run(ip, f, (*hit).callee, *made.add(1), given);
            }
        }

        let held = made;
        let made = Self::function_value(made);
        if made.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NullReferenceException",
                &format!("'{}' is null, not a function, and cannot be called", name),
            );
        }

        if Sweeper::kind_of(*made) != Sweeper::KIND_DELEGATE {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidOperationException",
                &format!("'{}' is {}, not a function, and cannot be called", name, ForgeDynamic::describe(made)),
            );
        }

        let callee = *made.add(2) as *mut ForgeCallee;
        let module = ForgeModule::of((*callee).module);
        let Some(function) = module.as_ref().and_then(|m| m.function_of(callee)) else {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NotSupportedException",
                &format!("'{}' is a function whose parameters cannot be read", name),
            );
        };

        let module = module.expect("the function's module");
        let symbol = function.borrow().symbol().cloned();
        let entry = symbol.and_then(|symbol| Self::resolved(ip, f, &module, Selection::Function, std::ptr::null_mut(), name, Some(&symbol), given));
        let adapted = match entry {
            None => std::ptr::null_mut(),
            Some(entry) => {
                let mut reason = None;
                module.prepare(&entry, &mut reason)
            }
        };
        if adapted.is_null() {
            ForgeExceptions::raise(ip, f, "System.NotSupportedException", &format!("'{}' has no dynamic entry", name))
        } else {
            if held == made {
                Self::remember(ip, *made.add(2) | FUNCTION_BIT, given, adapted);
            }

            Self::run(ip, f, adapted, *made.add(1), given)
        }
    }

    unsafe fn method_of(owner: &ForgeModule, target: *mut u64, name: &str, given: *mut u64) -> Option<FunctionRef> {
        let context = owner.context()?;
        let kind = Sweeper::kind_of(*target);
        let id = *target as u32;
        let built_in = context.compilation().built_in_types().clone();
        let r#type: Option<TypeSymbol> = if kind == Sweeper::KIND_STRING {
            built_in.get(Builtins::STRING_NAME).cloned()
        } else if (kind == Sweeper::KIND_OBJECT || kind == Sweeper::KIND_DELEGATE || kind == Sweeper::KIND_FOREIGN)
            && id > 0
            && id < ForgeCasts::BOX_TAG
        {
            Some(ForgeTypes::type_of(id as i32))
        } else {
            None
        };
        let mut at = r#type;
        while let Some(link) = at {
            if let Some(method) = owner.dynamic_method(&link, name, given) {
                return Some(method);
            }

            at = link.base_symbol();
        }

        owner.dynamic_method(built_in.get(Builtins::ROOT_NAME).expect("the root type"), name, given)
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn resolved(
        ip: *mut ForgeInstruction,
        f: *mut u64,
        module: &Rc<ForgeModule>,
        selection: Selection,
        target: *mut u64,
        name: &str,
        function: Option<&MethodSymbol>,
        given: *mut u64,
    ) -> Option<FunctionRef> {
        let count = if given.is_null() { 0 } else { *given.add(1) as usize };
        // Reference-array applicability inspects mutable contents, not just an element type tag. Leave those calls
        // on the ordinary resolver, including nested arrays. Large spread calls also need no permanent shape copy.
        let mut cacheable = count <= 16;
        let mut i = 0;
        while cacheable && i < count {
            let value = *given.add(2 + i) as *mut u64;
            if !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_ARRAY && (*value & Sweeper::ARRAY_OF_REFERENCES) != 0 {
                cacheable = false;
            }

            i += 1;
        }

        let context = module.context();
        let context_address = context.as_ref().map_or(std::ptr::null(), |c| Rc::as_ptr(c) as *const ());
        let owner = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module;
        let address = ip as usize;
        let index = ((address >> 3) ^ (address >> 11)) & (SITE_COUNT - 1);
        let mut site: *mut CallSite = std::ptr::null_mut();
        let mut receiver = ValueShape::default();
        if cacheable {
            let at = (&mut *SITES.get())[index].get_or_insert_with(|| Box::new(CallSite::default()));
            if at.address != address || at.module != owner {
                at.address = address;
                at.module = owner;
                at.next = 0;
                at.entries = Default::default();
            }

            site = &mut **at as *mut CallSite;
            receiver = Self::shape_of(target);
            for entry in (*site).entries.iter() {
                let same_module = entry.module.as_ref().is_some_and(|m| std::ptr::eq(m.as_ptr(), Rc::as_ptr(module)));
                let same_function = match (&entry.function, function) {
                    (None, None) => true,
                    (Some(a), Some(b)) => MethodSymbol::ptr_eq(a, b),
                    _ => false,
                };
                if !same_module
                    || entry.context != context_address
                    || entry.selection != Some(selection)
                    || &*entry.name != name
                    || !same_function
                    || entry.receiver != receiver
                    || entry.arguments.as_ref().map(|a| a.len()) != Some(count)
                {
                    continue;
                }

                let arguments = entry.arguments.as_ref().unwrap();
                let mut matched = 0;
                while matched < count && arguments[matched] == Self::shape_of(*given.add(2 + matched) as *mut u64) {
                    matched += 1;
                }

                if matched == count {
                    return entry.result.clone();
                }
            }
        }

        let result = match selection {
            Selection::Method => Self::method_of(module, target, name, given),
            Selection::Function => module.dynamic_function(function.expect("the function"), given),
            Selection::Array => module.dynamic_array_method(name, given),
            Selection::Type => module.dynamic_type_method(name, given),
        };
        // Resolving makes no script calls, but the site is found again rather than trusted across it
        if cacheable {
            site = match (&mut *SITES.get())[index].as_mut() {
                Some(at) if at.address == address && at.module == owner => &mut **at as *mut CallSite,
                _ => std::ptr::null_mut(),
            };
        }

        if !site.is_null() {
            let next = (*site).next;
            let mut shapes = (*site).entries[next].arguments.take().unwrap_or_default();
            shapes.clear();
            for i in 0..count {
                shapes.push(Self::shape_of(*given.add(2 + i) as *mut u64));
            }

            (*site).entries[next] = CallEntry {
                module: Some(Rc::downgrade(module)),
                module_id: Some(module.id()),
                context: context_address,
                selection: Some(selection),
                name: name.into(),
                function: function.cloned(),
                receiver,
                arguments: Some(shapes),
                result: result.clone(),
            };
            (*site).next = (next + 1) & ((*site).entries.len() - 1);
        }

        result
    }

    unsafe fn shape_of(value: *mut u64) -> ValueShape {
        if value.is_null() {
            return ValueShape::default();
        }

        let kind = Sweeper::kind_of(*value);
        let info = *value as u32;
        // A string's low header bits may cache its code-point count; text length never affects overload selection.
        if kind == Sweeper::KIND_STRING {
            return ValueShape { kind, info: 0, r#type: ShapeType::None, detail: 0 };
        }

        let r#type = if kind == Sweeper::KIND_ARRAY {
            ShapeType::Element(ForgeArrays::element(value))
        } else if matches!(kind, Sweeper::KIND_OBJECT | Sweeper::KIND_FOREIGN | Sweeper::KIND_DELEGATE | Sweeper::KIND_BOX)
            && info > 0
            && info < ForgeCasts::BOX_TAG
        {
            ShapeType::Type(ForgeTypes::type_of(info as i32))
        } else {
            ShapeType::None
        };
        // FitNumber accepts a boxed long as an int only inside the int range. Values on either side of that
        // boundary can select different overloads despite having exactly the same boxed runtime type.
        let detail = if kind == Sweeper::KIND_DELEGATE {
            Self::arity(value).unwrap_or(-1)
        } else if kind == Sweeper::KIND_BOX
            && info == ForgeCasts::tag(BytecodeTypeKind::I64) as u32
            && (*value.add(1) as i64) >= i32::MIN as i64
            && (*value.add(1) as i64) <= i32::MAX as i64
        {
            1
        } else {
            0
        };
        ValueShape { kind, info, r#type, detail }
    }

    // How many parameters the function a value holds takes, when that is known
    unsafe fn arity(value: *mut u64) -> Option<i32> {
        let value = Self::function_value(value);
        if value.is_null() || Sweeper::kind_of(*value) != Sweeper::KIND_DELEGATE {
            return None;
        }

        let callee = *value.add(2) as *mut ForgeCallee;
        let function = ForgeModule::of((*callee).module)?.function_of(callee)?;
        let count = function.borrow().symbol()?.parameters().len() as i32;
        Some(count)
    }

    unsafe fn run(ip: *mut ForgeInstruction, f: *mut u64, callee: *mut ForgeCallee, first: u64, mut given: *mut u64) -> *mut ForgeInstruction {
        if given.is_null() {
            given = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Any)));
            *given.add(1) = 0;
        }

        // A frame right after the caller's, as any call from a script: it holds the receiver and the arguments
        let caller = *f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee;
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        let g = f.offset((*caller).frame_words as isize);
        if g.offset((*callee).frame_words as isize) > (*context).end {
            return ForgeExceptions::raise(ip, f, "System.StackOverflowException", "calls nested too deep");
        }

        (*context).depth += 1;
        let depth = (*context).depth;
        if depth > ForgeStack::MOST_DEPTH || (depth & 31) == 0 && !ForgeStack::sufficient_execution_stack() {
            (*context).depth -= 1;
            return ForgeExceptions::raise(ip, f, "System.StackOverflowException", "calls nested too deep");
        }

        ForgeStack::enter(callee, g);
        *g.add(ForgeStack::CONTEXT_WORD) = context as u64;
        *g.add(ForgeStack::FIRST_PARAMETER as usize) = first;
        *g.add(ForgeStack::FIRST_PARAMETER as usize + 1) = given as u64;
        ForgeStack::run(callee, g);
        (*context).depth -= 1;
        if *g.add(1) != 0 {
            return ForgeExceptions::throw(ip, f, *g.add(1) as *mut u64);
        }

        *f.add((*ip).a as usize) = *g;
        ip.add(1)
    }

    // A member's name on a type: a generic's instantiation keeps its methods under the generic's name, the type's
    // arguments last (`List<int>`'s `$close` is `List.$close<int>`)
    fn qualified_member(r#type: &TypeSymbol, member: &str) -> String {
        let qualified = r#type.qualified_name();
        match r#type.instantiated_from() {
            Some(generic) if qualified.starts_with(&generic.qualified_name()) => {
                let generic_name = generic.qualified_name();
                format!("{}.{}{}", generic_name, member, &qualified[generic_name.len()..])
            }
            _ => format!("{}.{}", qualified, member),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selection {
    Method,
    Function,
    Array,
    Type,
}

// What a value's runtime type is, for a shape: an array's element type, an object's (or box's) class
#[derive(Clone, Default, PartialEq)]
enum ShapeType {
    #[default]
    None,
    Element(ASLType),
    Type(TypeSymbol),
}

#[derive(Clone, Default, PartialEq)]
struct ValueShape {
    kind: u64,
    info: u32,
    r#type: ShapeType,
    detail: i32,
}

// A module is held weakly (so no allocation is reused under an entry) and compared by address, as the C#'s
// ReferenceEquals; the context by its address
struct CallEntry {
    module: Option<Weak<ForgeModule>>,
    module_id: Option<i32>,
    context: *const (),
    selection: Option<Selection>,
    name: Box<str>,
    function: Option<MethodSymbol>,
    receiver: ValueShape,
    arguments: Option<Vec<ValueShape>>,
    result: Option<FunctionRef>,
}

impl Default for CallEntry {
    fn default() -> Self {
        CallEntry {
            module: None,
            module_id: None,
            context: std::ptr::null(),
            selection: None,
            name: Box::from(""),
            function: None,
            receiver: ValueShape::default(),
            arguments: None,
            result: None,
        }
    }
}

#[derive(Clone, Copy)]
struct CallHit {
    address: *mut ForgeInstruction,

    // An object's kind and class, or the function's callee
    receiver: u64,
    callee: *mut ForgeCallee,
    count: usize,
    arguments: [u64; HIT_ARGUMENTS],
}

impl CallHit {
    const NONE: CallHit =
        CallHit { address: std::ptr::null_mut(), receiver: 0, callee: std::ptr::null_mut(), count: 0, arguments: [0; HIT_ARGUMENTS] };
}

#[derive(Default)]
struct CallSite {
    address: usize,
    module: i32,
    next: usize,
    entries: [CallEntry; 4],
}
