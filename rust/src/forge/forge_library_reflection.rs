//! Reflection's externs (`System.Types`): a `Type`'s members, attributes, base and interfaces, read from the symbols
//! the module's code was made from, and a method called by its name.

use std::collections::HashSet;
use std::rc::Rc;

use crate::runtime::runtime_layout::RuntimeLayout;
use crate::forge::forge_types::ForgeTypes;
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_dynamic_calls::ForgeDynamicCalls;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_handles::ForgeHandles;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_library::{ForgeHandler, ForgeLibrary};
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_runtime::{ForgeCallee, ForgeStack};
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};
use crate::forge::forge_structs::ForgeStructs;
use crate::forge::sweeper::Sweeper;
use crate::runtime::script_object::FieldShape;
use crate::semantics::binder::Binder;
use crate::semantics::compilation::Compilation;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{MethodSymbol, Symbol, SymbolKind, TypeSymbol};
use crate::syntax::node::Modifier;

// What System.Types asks for (its fieldKind, propertyKind and methodKind)
const FIELD_KIND: i32 = 0;
const PROPERTY_KIND: i32 = 1;
const METHOD_KIND: i32 = 2;

// What a member is (its staticFlag, readFlag and writeFlag)
const STATIC_FLAG: i64 = 1;
const READ_FLAG: i64 = 2;
const WRITE_FLAG: i64 = 4;

impl ForgeLibrary {
    pub(crate) fn reflection_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.Types.memberNames" => Self::types_member_names,
            "System.Types.memberType" => Self::types_member_type,
            "System.Types.memberFlags" => Self::types_member_flags,
            "System.Types.parameterNames" => Self::types_parameter_names,
            "System.Types.parameterTypes" => Self::types_parameter_types,
            "System.Types.attributesMade" => Self::types_attributes_made,
            "System.Types.invoke" => Self::types_invoke,
            "System.Types.invokeStatic" => Self::types_invoke_static,
            "System.Types.classesMade" => Self::types_classes_made,
            "System.Types.created" => Self::types_created,
            "System.Types.baseTypeOf" => Self::types_base_type_of,
            "System.Types.interfacesOf" => Self::types_interfaces_of,
            "System.Types.staticValue" => Self::types_static_value,
            "System.Types.setStaticValue" => Self::types_set_static_value,
            _ => return None,
        };
        Some(handler)
    }

    // memberNames(type, kind): B the type, C the kind
    #[inline(never)]
    unsafe fn types_member_names(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let kind = Self::word(f, (*ip).c) as i32;
        let mut names: Vec<String> = Vec::new();
        if let Some(r#type) = Self::reflected(f, (*ip).b) {
            for member in Self::public_members(&r#type, kind) {
                let name = member.name().to_string();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }

        let units: Vec<Vec<u16>> = names.iter().map(|n| n.encode_utf16().collect()).collect();
        Self::answer(ip, f, Self::new_strings(f, &units) as u64)
    }

    // memberType(type, kind, name): B the type, C the kind, D the name
    #[inline(never)]
    unsafe fn types_member_type(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let held = match Self::member(f, (*ip).b, Self::word(f, (*ip).c) as i32, (*ip).d) {
            Some(Symbol::Field(field)) => Some(field.r#type()),
            Some(Symbol::Method(setter)) if setter.is_property_set() => setter.parameters().last().map(|p| p.r#type()),
            Some(Symbol::Method(method)) => Some(method.return_type()),
            _ => None,
        };

        Self::answer(ip, f, Self::handle_of(f, held.as_ref()) as u64)
    }

    // memberFlags(type, kind, name): B the type, C the kind, D the name
    #[inline(never)]
    unsafe fn types_member_flags(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let kind = Self::word(f, (*ip).c) as i32;
        let name = ForgeStrings::text(Self::r#ref(f, (*ip).d));
        let named: Vec<Symbol> = match Self::reflected(f, (*ip).b) {
            Some(r#type) => Self::public_members(&r#type, kind).into_iter().filter(|m| m.name() == name).collect(),
            None => Vec::new(),
        };
        let mut flags = if named.first().is_some_and(|m| m.is_static()) { STATIC_FLAG } else { 0 };
        if kind == PROPERTY_KIND {
            if named.iter().any(|m| matches!(m, Symbol::Method(method) if method.is_property_get())) {
                flags |= READ_FLAG;
            }

            if named.iter().any(|m| matches!(m, Symbol::Method(method) if method.is_property_set())) {
                flags |= WRITE_FLAG;
            }
        }

        Self::answer_long(ip, f, flags)
    }

    // parameterNames(type, method): B the type, C the method's name
    #[inline(never)]
    unsafe fn types_parameter_names(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let names: Vec<Vec<u16>> = match Self::member(f, (*ip).b, METHOD_KIND, (*ip).c) {
            Some(Symbol::Method(method)) => method.parameters().iter().map(|p| p.name().encode_utf16().collect()).collect(),
            _ => Vec::new(),
        };
        Self::answer(ip, f, Self::new_strings(f, &names) as u64)
    }

    // parameterTypes(type, method): B the type, C the method's name
    #[inline(never)]
    unsafe fn types_parameter_types(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let types: Vec<ASLType> = match Self::member(f, (*ip).b, METHOD_KIND, (*ip).c) {
            Some(Symbol::Method(method)) => method.parameters().iter().map(|p| p.r#type()).collect(),
            _ => Vec::new(),
        };
        let names: Vec<String> = types.iter().map(Self::named).collect();
        Self::answer(ip, f, Self::new_handles(f, &names) as u64)
    }

    // attributesMade(type, member): B the type, C the member's name ("" for the type's own); what the declaration's
    // `$attributes` function makes, null when it has none
    #[inline(never)]
    unsafe fn types_attributes_made(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let r#type = Self::reflected(f, (*ip).b);
        let member = ForgeStrings::text(Self::r#ref(f, (*ip).c));
        let module = Self::caller_module(f);
        let function = if member.is_empty() { Compilation::ATTRIBUTES_FUNCTION.to_string() } else { format!("{}${}", Compilation::ATTRIBUTES_FUNCTION, member) };
        let (Some(r#type), Some(module)) = (r#type, module) else {
            return Self::answer(ip, f, 0);
        };

        let Some(made) = module.function_named(&format!("{}.{}", r#type.qualified_name(), function), 0) else {
            return Self::answer(ip, f, 0);
        };

        let mut reason = None;
        let callee = module.prepare(&made, &mut reason);
        if callee.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NotSupportedException",
                &format!("the attributes of '{}' cannot be made: {}", r#type.name(), reason.unwrap_or_default()),
            );
        }

        let mut attributes = 0u64;
        let thrown = Self::invoke_from(f, callee, &[], &mut attributes);
        if thrown.is_null() {
            Self::answer(ip, f, attributes)
        } else {
            ForgeExceptions::throw(ip, f, thrown)
        }
    }

    // invoke(target, name, arguments): B the object, C the method's name, D its arguments (an any[])
    #[inline(never)]
    unsafe fn types_invoke(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let name = ForgeStrings::text(Self::r#ref(f, (*ip).c));
        ForgeDynamicCalls::call_named(ip, f, Self::r#ref(f, (*ip).b), Self::r#ref(f, (*ip).d), &name)
    }

    // invokeStatic(type, name, arguments): B the type, C the static method's name, D its arguments (an any[]); the
    // method of that name taking as many, each argument read as its parameter's type
    #[inline(never)]
    unsafe fn types_invoke_static(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let r#type = Self::reflected(f, (*ip).b);
        let name = ForgeStrings::text(Self::r#ref(f, (*ip).c));
        let given = Self::r#ref(f, (*ip).d);
        let count = if given.is_null() { 0 } else { *given.add(1) as usize };
        let method: Option<MethodSymbol> = r#type.as_ref().and_then(|t| {
            Self::public_members(t, METHOD_KIND).into_iter().find_map(|m| match m {
                Symbol::Method(method) if method.is_static() && method.name() == name && method.parameters().len() == count => Some(method),
                _ => None,
            })
        });
        let Some(method) = method else {
            let owner = r#type.as_ref().map(|t| t.name().to_string()).unwrap_or_else(|| "?".to_string());
            return ForgeExceptions::raise(ip, f, "System.MissingMethodException", &format!("'{owner}' has no public static '{name}' taking {count}"));
        };

        let parameters = method.parameters();
        let mut arguments = Vec::with_capacity(count);
        for (i, parameter) in parameters.iter().enumerate() {
            let wanted = parameter.r#type();
            let Some(value) = Self::unboxed(*given.add(2 + i) as *mut u64, &wanted) else {
                return ForgeExceptions::raise(
                    ip,
                    f,
                    "System.InvalidCastException",
                    &format!("'{name}' takes {wanted} for '{}', and the value given is not one", parameter.name()),
                );
            };

            arguments.push(value);
        }

        let mut result = 0u64;
        let thrown = Self::call_static(ip, f, &method, &arguments, &mut result);
        if !thrown.is_null() {
            return thrown;
        }

        let returned = method.return_type();
        let answer = if returned.is_void() { 0 } else { Self::boxed(f, result, &returned) };
        Self::answer(ip, f, answer)
    }

    // classesMade(): the classes whose `$create` the module has
    #[inline(never)]
    unsafe fn types_classes_made(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let names: Vec<String> = Self::caller_module(f).map(|m| m.creatable().iter().map(|t| t.qualified_name()).collect()).unwrap_or_default();
        Self::answer(ip, f, Self::new_handles(f, &names) as u64)
    }

    // created(type, arguments): B the class, C its constructor's arguments (an any[]); what its `$create` makes
    #[inline(never)]
    unsafe fn types_created(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let r#type = Self::reflected(f, (*ip).b);
        let arguments = Self::r#ref(f, (*ip).c);
        let count = if arguments.is_null() { 0 } else { *arguments.add(1) };
        let module = Self::caller_module(f);
        let name = r#type
            .as_ref()
            .map(|t| t.name().to_string())
            .or_else(|| ForgeHandles::name_of(Self::r#ref(f, (*ip).b)))
            .unwrap_or_else(|| "?".to_string());
        let creator = match (&r#type, &module) {
            (Some(t), Some(m)) => m.function_named(&format!("{}.{}", t.qualified_name(), Binder::CREATE_FUNCTION), 1),
            _ => None,
        };
        let callee = match (creator, &module) {
            (Some(creator), Some(module)) => module.prepare(&creator, &mut None),
            _ => std::ptr::null_mut(),
        };
        if callee.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.MissingMethodException",
                &format!("'{name}' cannot be made by reflection: it is abstract, static or generic, or has no public constructor"),
            );
        }

        let mut made = 0u64;
        let thrown = Self::invoke_from(f, callee, &[arguments as u64], &mut made);
        if !thrown.is_null() {
            return ForgeExceptions::throw(ip, f, thrown);
        }

        if made != 0 {
            Self::answer(ip, f, made)
        } else {
            ForgeExceptions::raise(ip, f, "System.MissingMethodException", &format!("no public constructor of '{name}' takes {count}"))
        }
    }

    // baseTypeOf(type): B the type; null for none
    #[inline(never)]
    unsafe fn types_base_type_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let parent = Self::reflected(f, (*ip).b).and_then(|t| t.base_type());
        let answer = match parent {
            Some(parent) => Self::handle_of(f, Some(&parent)) as u64,
            None => 0,
        };
        Self::answer(ip, f, answer)
    }

    // interfacesOf(type): B the type; its own and its bases', each once
    #[inline(never)]
    unsafe fn types_interfaces_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut names: Vec<String> = Vec::new();
        let mut at = Self::reflected(f, (*ip).b);
        while let Some(r#type) = at {
            for contract in r#type.interfaces() {
                let name = Self::named(&contract);
                if !names.contains(&name) {
                    names.push(name);
                }
            }

            at = r#type.base_symbol();
        }

        Self::answer(ip, f, Self::new_handles(f, &names) as u64)
    }

    // staticValue(type, name): B the type, C the static field's or property's name; its value as an any
    #[inline(never)]
    unsafe fn types_static_value(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let r#type = Self::reflected(f, (*ip).b);
        let name = ForgeStrings::text(Self::r#ref(f, (*ip).c));
        match r#type.as_ref().and_then(|t| Self::static_member(t, &name, false)) {
            Some(Symbol::Field(field)) => {
                let mut shape = FieldShape::default();
                let word = Self::caller_module(f).map(|m| m.static_word(&field, &mut shape)).unwrap_or(std::ptr::null_mut());
                let answer = if word.is_null() {
                    0
                } else if RuntimeLayout::plain_struct(Some(&field.r#type())).is_some() {
                    Self::boxed(f, word.sub(1) as u64, &field.r#type())
                } else {
                    Self::boxed(f, Self::read(word, &shape), &field.r#type())
                };
                Self::answer(ip, f, answer)
            }
            Some(Symbol::Method(getter)) => {
                let mut value = 0u64;
                let thrown = Self::call_static(ip, f, &getter, &[], &mut value);
                if !thrown.is_null() {
                    return thrown;
                }

                let answer = Self::boxed(f, value, &getter.return_type());
                Self::answer(ip, f, answer)
            }
            _ => Self::no_static(ip, f, r#type.as_ref(), &name),
        }
    }

    // setStaticValue(type, name, value): B the type, C the static field's or property's name, D the value (an any)
    #[inline(never)]
    unsafe fn types_set_static_value(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let r#type = Self::reflected(f, (*ip).b);
        let name = ForgeStrings::text(Self::r#ref(f, (*ip).c));
        let member = r#type.as_ref().and_then(|t| Self::static_member(t, &name, true));
        let held = match &member {
            Some(Symbol::Field(field)) => field.r#type(),
            Some(Symbol::Method(setter)) => setter.parameters()[0].r#type(),
            _ => return Self::no_static(ip, f, r#type.as_ref(), &name),
        };

        let Some(value) = Self::unboxed(Self::r#ref(f, (*ip).d), &held) else {
            return ForgeExceptions::raise(ip, f, "System.InvalidCastException", &format!("'{name}' holds {held}, and the value given is not one"));
        };

        match member {
            Some(Symbol::Field(written)) => {
                let mut shape = FieldShape::default();
                let word = Self::caller_module(f).map(|m| m.static_word(&written, &mut shape)).unwrap_or(std::ptr::null_mut());
                if !word.is_null() {
                    Self::write_word(word, &shape, value);
                }

                Self::answer(ip, f, 0)
            }
            Some(Symbol::Method(setter)) => {
                let mut ignored = 0u64;
                let failed = Self::call_static(ip, f, &setter, &[value], &mut ignored);
                if failed.is_null() {
                    Self::answer(ip, f, 0)
                } else {
                    failed
                }
            }
            _ => Self::no_static(ip, f, r#type.as_ref(), &name),
        }
    }

    // A public static field of a name, or else its static property's getter (setter)
    fn static_member(r#type: &TypeSymbol, name: &str, setter: bool) -> Option<Symbol> {
        Self::public_members(r#type, FIELD_KIND).into_iter().find(|m| m.is_static() && m.name() == name).or_else(|| {
            Self::public_members(r#type, PROPERTY_KIND).into_iter().find(|m| {
                matches!(m, Symbol::Method(method) if method.is_static() && method.name() == name
                    && if setter { method.is_property_set() } else { method.is_property_get() })
            })
        })
    }

    unsafe fn no_static(ip: *mut ForgeInstruction, f: *mut u64, r#type: Option<&TypeSymbol>, name: &str) -> *mut ForgeInstruction {
        let owner = r#type.map(|t| t.name().to_string()).unwrap_or_else(|| "?".to_string());
        ForgeExceptions::raise(ip, f, "System.MissingMemberException", &format!("'{owner}' has no public static '{name}'"))
    }

    // A static method called with its arguments' words: null with its answer, or where what it threw goes
    unsafe fn call_static(ip: *mut ForgeInstruction, f: *mut u64, method: &MethodSymbol, arguments: &[u64], result: &mut u64) -> *mut ForgeInstruction {
        *result = 0;
        let module = Self::caller_module(f).expect("an extern runs in a module");
        let callee = match module.function_named(&method.qualified_name(), arguments.len() as i32) {
            Some(function) => module.prepare(&function, &mut None),
            None => std::ptr::null_mut(),
        };
        if callee.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NotSupportedException", &format!("'{}' cannot be called here", method.name()));
        }

        let thrown = Self::invoke_from(f, callee, arguments, result);
        if thrown.is_null() {
            std::ptr::null_mut()
        } else {
            ForgeExceptions::throw(ip, f, thrown)
        }
    }

    // A function run from this frame (its stack the one the call starts on): what it threw, or null
    unsafe fn invoke_from(f: *mut u64, callee: *mut ForgeCallee, arguments: &[u64], result: &mut u64) -> *mut u64 {
        let outer = ForgeStack::calling();
        ForgeStack::set_calling(f);
        let thrown = ForgeCalls::invoke(callee, arguments, result);
        ForgeStack::set_calling(outer);
        thrown
    }

    // A stored value's word, as wide as its shape (a float widened to the double a word holds)
    unsafe fn read(word: *mut u64, shape: &FieldShape) -> u64 {
        match (shape.width, shape.is_float) {
            (1, _) => *(word as *mut u8) as u64,
            (4, true) => (*(word as *mut f32) as f64).to_bits(),
            (4, false) => *(word as *mut i32) as i64 as u64,
            _ => *word,
        }
    }

    unsafe fn write_word(word: *mut u64, shape: &FieldShape, value: u64) {
        match (shape.width, shape.is_float) {
            (1, _) => *(word as *mut u8) = value as u8,
            (4, true) => *(word as *mut f32) = f64::from_bits(value) as f32,
            (4, false) => *(word as *mut i32) = value as i32,
            _ => *word = value,
        }
    }

    // A value of a type as an any: a reference as it is, a struct copied, a number boxed
    unsafe fn boxed(f: *mut u64, word: u64, r#type: &ASLType) -> u64 {
        let kind = BytecodeType::of(Some(r#type)).kind;
        match kind {
            BytecodeTypeKind::Ptr => word,
            BytecodeTypeKind::Struct if word == 0 => 0,
            BytecodeTypeKind::Struct => match RuntimeLayout::plain_struct(Some(r#type)) {
                Some(plain) => ForgeStructs::boxed(f, word as *mut u64, ForgeTypes::id(&plain)) as u64,
                None => ForgeStructs::copied(f, word as *mut u64) as u64,
            },
            _ => ForgeJSONObjects::r#box(f, word, kind),
        }
    }

    // An any as a value of a type: a number fitted to its kind, a reference as it is; None when it is not one
    unsafe fn unboxed(value: *mut u64, r#type: &ASLType) -> Option<u64> {
        let kind = BytecodeType::of(Some(r#type)).kind;
        match kind {
            BytecodeTypeKind::Ptr => Some(value as u64),
            BytecodeTypeKind::Struct => None,
            _ => ForgeDynamic::fit_number(value, kind, r#type.kind() == TypeKind::Char),
        }
    }

    // ---- what they share ------------------------------------------------------------------------------

    // The module of the function running the extern
    unsafe fn caller_module(f: *mut u64) -> Option<Rc<ForgeModule>> {
        ForgeModule::of((*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module)
    }

    // The type a Type handle names, as the module knows it; None for a primitive, an array, or one it does not know
    unsafe fn reflected(f: *mut u64, word: i32) -> Option<TypeSymbol> {
        let name = ForgeHandles::qualified_name_of(Self::r#ref(f, word))?;
        Self::caller_module(f)?.type_named(&name)
    }

    // The public members of a kind, declared first, then inherited (one a subclass overrides, its own)
    fn public_members(r#type: &TypeSymbol, kind: i32) -> Vec<Symbol> {
        let mut members = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut at = Some(r#type.clone());
        while let Some(current) = at.filter(|t| !t.is_built_in()) {
            let own: Vec<Symbol> = current
                .members_ref()
                .iter()
                .filter(|member| Self::is_public(member) && Self::is_of_kind(member, kind) && !seen.contains(member.name()))
                .cloned()
                .collect();
            seen.extend(own.iter().map(|member| member.name().to_string()));
            members.extend(own);
            at = current.base_symbol();
        }

        members
    }

    // A member a program wrote public (not one the compiler made: `$init`, `$attributes`, a property's `<hp>`)
    fn is_public(member: &Symbol) -> bool {
        (member.modifiers() & Modifier::Public) != Modifier::None && !member.name().starts_with('$') && !member.name().contains('<')
    }

    fn is_of_kind(member: &Symbol, kind: i32) -> bool {
        match (kind, member) {
            (FIELD_KIND, Symbol::Field(_)) => true,
            (PROPERTY_KIND, Symbol::Method(method)) => method.is_property_get() || method.is_property_set(),
            (METHOD_KIND, Symbol::Method(method)) => method.kind() == SymbolKind::Method && !method.is_property_get() && !method.is_property_set(),
            _ => false,
        }
    }

    // A public member of a kind by its name (D or C a string); a property's getter before its setter
    unsafe fn member(f: *mut u64, type_word: i32, kind: i32, name_word: i32) -> Option<Symbol> {
        let r#type = Self::reflected(f, type_word)?;
        let name = ForgeStrings::text(Self::r#ref(f, name_word));
        let named: Vec<Symbol> = Self::public_members(&r#type, kind).into_iter().filter(|m| m.name() == name).collect();
        let setter = |m: &Symbol| matches!(m, Symbol::Method(method) if method.is_property_set());
        named.iter().find(|m| !setter(m)).or_else(|| named.first()).cloned()
    }

    // A type's name as `typeof` gives it: a declared type's qualified name, a primitive's or an array's own
    fn named(r#type: &ASLType) -> String {
        match r#type.as_aggregate() {
            Some(aggregate) => aggregate.definition().qualified_name(),
            None => r#type.to_string(),
        }
    }

    // A type's handle in the caller's module; `void` for none
    unsafe fn handle_of(f: *mut u64, r#type: Option<&ASLType>) -> *mut u64 {
        let name = r#type.map(Self::named).unwrap_or_else(|| "void".to_string());
        ForgeHandles::r#for((*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module, &name)
    }

    // A Type[] of the handles of types by their qualified names
    unsafe fn new_handles(f: *mut u64, names: &[String]) -> *mut u64 {
        let module = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module;
        let info = match ForgeHandles::handle_type(module) {
            Some(handle) => ForgeArrays::info(&handle),
            None => ForgeArrays::info(TypeKind::Any),
        };
        let array = Sweeper::allocate(f, 2 + names.len() as i64, Sweeper::header(Sweeper::KIND_ARRAY, info));
        *array.add(1) = names.len() as u64;
        ForgeTemporaries::hold(array);
        for (i, name) in names.iter().enumerate() {
            *array.add(2 + i) = ForgeHandles::r#for(module, name) as u64;
        }

        ForgeTemporaries::release(1);
        array
    }
}
