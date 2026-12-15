use std::collections::HashMap;

use crate::lexing::token_kind::TokenKind;
use crate::semantics::r#type::{ASLType, TypeSystem};
use crate::semantics::symbol::{
    AggregateKind, FieldSymbol, MethodSymbol, ModuleSymbol, ParameterSymbol, Symbol, SymbolKind, TypeSymbol,
};
use crate::syntax::expressions::{Expression, LiteralExpression};
use crate::syntax::node::Modifier;

/// An operation the runtime performs itself rather than one written in ASL.
///
/// The value is what the generator emits and what the VM switches on, so a method carrying one is
/// never given a body and never gets a frame. Everything here is either impossible to write in the
/// language — `GetType` has no value to read it from — or quadratic if written in it:
/// `Join` and `Split` are one pass and one allocation, where the same loop in script
/// concatenates a string per element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum Intrinsic {
    /// An ordinary method, with a body.
    #[default]
    None,

    /// Text for a value.
    ToString,

    /// Value equality.
    Equals,

    /// A hash consistent with `Equals`.
    GetHashCode,

    /// The runtime type handle.
    GetType,

    /// `string.ToUpper()`.
    ToUpper,

    /// `string.ToLower()`.
    ToLower,

    /// `string.Substring(start, count)`.
    Substring,

    /// `string.IndexOf(text)`.
    IndexOf,

    /// `string.Contains(text)`.
    Contains,

    /// `string.StartsWith(text)`.
    StartsWith,

    /// `string.EndsWith(text)`.
    EndsWith,

    /// `string.Trim()`.
    Trim,

    /// `string.Replace(from, to)`.
    Replace,

    /// `separator.Join(parts)`.
    Join,

    /// `text.Split(separator)`.
    Split,

    /// `string.CharAt(index)`.
    CharAt,

    /// `JSON.parse(text)`: objects, arrays and numbers, as an `any`.
    JSONParse,

    /// `JSON.stringify(value, keys?, space?)`.
    JSONStringify,

    /// `Object.keys(o)`.
    ObjectKeys,

    /// Ordering: negative, zero or positive. Numbers and strings answer it themselves; a
    /// class answers with its own `CompareTo`.
    CompareTo,
}

impl std::fmt::Display for Intrinsic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

/// The types the language declares for itself, so no file has to be compiled for them to exist.
///
/// A few things live here, for one reason each. `any` is the root every class without an
/// `extends` gets, which is what makes `ToString` a virtual a type can replace rather than
/// an operation the runtime performs on a value. `Type` is what `GetType` hands back.
/// `String` is the class behind the `string` keyword: the keyword is the spelling, the class
/// is where the members live, and there is exactly one type either way. `JSON` and `Object` are
/// the two built-in holders of statics.
///
/// They are described as a table and installed by walking it, rather than built one statement at a
/// time. The shape of a built-in is then the same shape a reader sees for every other one, and
/// adding an intrinsic is a row rather than a paragraph.
pub struct Builtins;

impl Builtins {
    /// The module every built-in that is reachable unqualified also lives in.
    pub const GLOBAL_MODULE: &'static str = "";

    /// The module the built-in classes are declared in.
    pub const SYSTEM_MODULE: &'static str = "System";

    /// The root class of every reference type.
    pub const ROOT_NAME: &'static str = "any";

    /// The runtime type handle.
    pub const TYPE_HANDLE_NAME: &'static str = "Type";

    /// The class behind the `string` keyword.
    pub const STRING_NAME: &'static str = "String";

    /// `JSON`.
    pub const JSON_NAME: &'static str = "JSON";

    /// `Object`.
    pub const OBJECT_NAME: &'static str = "Object";

    /// Every built-in type, in the order they must be created.
    ///
    /// `Type` comes first because the root's `GetType` returns one, and a member's type has
    /// to exist before the member does.
    pub(crate) fn table() -> Vec<Builtin> {
        let public = Modifier::Public;
        let public_final = Modifier::Public | Modifier::Final;
        let public_static = Modifier::Public | Modifier::Static;
        let public_virtual = Modifier::Public | Modifier::Virtual;
        let p = |name: &'static str, r#type: Slot| Param::new(name, r#type, false);

        vec![
            Builtin::new(
                Self::TYPE_HANDLE_NAME,
                Self::GLOBAL_MODULE,
                Reach::Qualified,
                public_final,
                vec![
                    // Fields rather than properties: nothing is computed, and a handle is read far more often
                    // than it is made.
                    Member::new("name", Slot::String, Intrinsic::None, public_final, None),
                    Member::new("qualifiedName", Slot::String, Intrinsic::None, public_final, None),
                    // What kind of type it is, as C#'s Type says: set when the handle is made, so asking is reading a
                    // field
                    Member::new("isClass", Slot::Bool, Intrinsic::None, public_final, None),
                    Member::new("isStruct", Slot::Bool, Intrinsic::None, public_final, None),
                    Member::new("isEnum", Slot::Bool, Intrinsic::None, public_final, None),
                    Member::new("isInterface", Slot::Bool, Intrinsic::None, public_final, None),
                    Member::new("isArray", Slot::Bool, Intrinsic::None, public_final, None),
                    Member::new("isPrimitive", Slot::Bool, Intrinsic::None, public_final, None),
                    Member::new("isValueType", Slot::Bool, Intrinsic::None, public_final, None),
                    Member::new("isGeneric", Slot::Bool, Intrinsic::None, public_final, None),
                ],
            ),
            Builtin::new(
                Self::STRING_NAME,
                Self::SYSTEM_MODULE,
                Reach::Unqualified,
                public_final,
                vec![
                    Member::new("toUpper", Slot::String, Intrinsic::ToUpper, public, Some(vec![])),
                    Member::new("toLower", Slot::String, Intrinsic::ToLower, public, Some(vec![])),
                    Member::new("trim", Slot::String, Intrinsic::Trim, public, Some(vec![])),
                    Member::new("substring", Slot::String, Intrinsic::Substring, public, Some(vec![p("start", Slot::Int)])),
                    Member::new(
                        "substring",
                        Slot::String,
                        Intrinsic::Substring,
                        public,
                        Some(vec![p("start", Slot::Int), p("count", Slot::Int)]),
                    ),
                    Member::new("indexOf", Slot::Int, Intrinsic::IndexOf, public, Some(vec![p("text", Slot::String)])),
                    Member::new("contains", Slot::Bool, Intrinsic::Contains, public, Some(vec![p("text", Slot::String)])),
                    Member::new("startsWith", Slot::Bool, Intrinsic::StartsWith, public, Some(vec![p("text", Slot::String)])),
                    Member::new("endsWith", Slot::Bool, Intrinsic::EndsWith, public, Some(vec![p("text", Slot::String)])),
                    Member::new(
                        "replace",
                        Slot::String,
                        Intrinsic::Replace,
                        public,
                        Some(vec![p("from", Slot::String), p("to", Slot::String)]),
                    ),
                    Member::new("join", Slot::String, Intrinsic::Join, public, Some(vec![p("parts", Slot::StringArray)])),
                    Member::new("split", Slot::StringArray, Intrinsic::Split, public, Some(vec![p("text", Slot::String)])),
                    Member::new("charAt", Slot::Char, Intrinsic::CharAt, public, Some(vec![p("index", Slot::Int)])),
                ],
            ),
            // JSON.parse(text) makes objects (an `any`), JSON.stringify(value) writes them
            Builtin::new(
                Self::JSON_NAME,
                Self::SYSTEM_MODULE,
                Reach::Unqualified,
                public_final,
                vec![
                    Member::new("parse", Slot::Any, Intrinsic::JSONParse, public_static, Some(vec![p("text", Slot::String)])),
                    Member::new("stringify", Slot::String, Intrinsic::JSONStringify, public_static, Some(vec![p("value", Slot::Any)])),
                    Member::new(
                        "stringify",
                        Slot::String,
                        Intrinsic::JSONStringify,
                        public_static,
                        Some(vec![p("value", Slot::Any), p("keys", Slot::StringArray), Param::new("space", Slot::Any, true)]),
                    ),
                ],
            ),
            Builtin::new(
                Self::OBJECT_NAME,
                Self::SYSTEM_MODULE,
                Reach::Unqualified,
                public_final,
                vec![Member::new("keys", Slot::StringArray, Intrinsic::ObjectKeys, public_static, Some(vec![p("o", Slot::Any)]))],
            ),
            Builtin::new(
                Self::ROOT_NAME,
                Self::GLOBAL_MODULE,
                Reach::Qualified,
                public,
                vec![
                    // Virtual, so a type can replace them and a call through a base reaches the replacement.
                    // That is the whole reason `any` is a class rather than a bare primitive.
                    Member::new("toString", Slot::String, Intrinsic::ToString, public_virtual, Some(vec![])),
                    Member::new("getHashCode", Slot::Int, Intrinsic::GetHashCode, public_virtual, Some(vec![])),
                    Member::new("getType", Slot::TypeHandle, Intrinsic::GetType, public_virtual, Some(vec![])),
                    Member::new("equals", Slot::Bool, Intrinsic::Equals, public_virtual, Some(vec![p("other", Slot::Any)])),
                    Member::new("compareTo", Slot::Int, Intrinsic::CompareTo, public_virtual, Some(vec![p("other", Slot::Any)])),
                ],
            ),
        ]
    }

    /// Declares every built-in type into a compilation.
    ///
    /// * `types` - The type system to intern with.
    /// * `module` - Finds or creates a module by its dotted name.
    ///
    /// Returns the types created, by name.
    ///
    /// A built-in never conflicts with a library file: `module System { }` in the standard
    /// library resolves to the same module symbol, and its own types are added beside these.
    pub fn declare(types: &TypeSystem, module: &mut dyn FnMut(&str) -> ModuleSymbol) -> HashMap<String, TypeSymbol> {
        let mut created: HashMap<String, TypeSymbol> = HashMap::new();

        for builtin in Self::table() {
            let owner = module(builtin.module);
            let r#type = TypeSymbol::new(builtin.name, AggregateKind::Class);
            r#type.set_container(Some(Symbol::Module(owner.clone())));
            r#type.set_modifiers(builtin.modifiers);
            r#type.set_is_built_in(true);

            owner.declare(&r#type);
            if builtin.reach == Reach::Unqualified {
                // The keyword spelling always reaches it, so the class spelling must too — one symbol
                // in two places, never two symbols that could disagree.
                module(Self::GLOBAL_MODULE).declare(&r#type);
            }

            created.insert(builtin.name.to_string(), r#type.clone());

            for member in &builtin.members {
                let declared = Self::declare_member(member, &r#type, types, &created);
                r#type.members_mut().push(declared);
            }
        }

        created
    }

    fn declare_member(member: &Member, owner: &TypeSymbol, types: &TypeSystem, created: &HashMap<String, TypeSymbol>) -> Symbol {
        let r#type = Self::resolve(member.r#type, types, created);

        if member.intrinsic == Intrinsic::None && member.parameters.is_none() {
            let field = FieldSymbol::new(member.name, r#type);
            field.set_container(Some(Symbol::Type(owner.clone())));
            field.set_modifiers(member.modifiers);
            return Symbol::Field(field);
        }

        let method = MethodSymbol::new(SymbolKind::Method, member.name);
        method.set_container(Some(Symbol::Type(owner.clone())));
        method.set_modifiers(member.modifiers);
        method.set_return_type(r#type);
        method.set_intrinsic(member.intrinsic);

        let none: Vec<Param> = Vec::new();
        let parameters = member.parameters.as_ref().unwrap_or(&none);
        method.set_parameters(
            parameters
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let parameter = ParameterSymbol::new(p.name, Self::resolve(p.r#type, types, created), i as i32);
                    parameter.set_container(Some(Symbol::Method(method.clone())));
                    parameter.set_default_value(p.optional.then(|| {
                        Expression::from(LiteralExpression { literal: TokenKind::Null, text: "null".to_string(), ..Default::default() })
                    }));
                    parameter
                })
                .collect(),
        );

        Symbol::Method(method)
    }

    fn resolve(slot: Slot, types: &TypeSystem, created: &HashMap<String, TypeSymbol>) -> ASLType {
        match slot {
            Slot::Bool => types.bool(),
            Slot::Int => types.int(),
            Slot::Char => types.char(),
            Slot::String => types.string(),
            Slot::Any => types.any(),
            Slot::StringArray => types.array(&types.string(), 1).into(),
            Slot::TypeHandle => types.aggregate(&created[Self::TYPE_HANDLE_NAME], &[]).into(),
            Slot::Void => types.void(),
        }
    }
}

/// Where a built-in type is reachable from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// Only by the module it names.
    Qualified,

    /// By its module and unqualified, because a keyword always is.
    Unqualified,
}

/// How a built-in member's type is spelled without a `TypeSystem` to hand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// No type; a constructor-like member (the C# enum's zero value; nothing names it here).
    #[allow(dead_code)]
    Void,

    /// `bool`.
    Bool,

    /// `int`.
    Int,

    /// `char`.
    Char,

    /// `string`.
    String,

    /// `any`.
    Any,

    /// `string[]`.
    StringArray,

    /// The runtime type handle.
    TypeHandle,
}

struct Param {
    name: &'static str,
    r#type: Slot,
    optional: bool,
}

impl Param {
    fn new(name: &'static str, r#type: Slot, optional: bool) -> Param {
        Param { name, r#type, optional }
    }
}

struct Member {
    name: &'static str,
    r#type: Slot,
    intrinsic: Intrinsic,
    modifiers: Modifier,
    parameters: Option<Vec<Param>>,
}

impl Member {
    fn new(name: &'static str, r#type: Slot, intrinsic: Intrinsic, modifiers: Modifier, parameters: Option<Vec<Param>>) -> Member {
        Member { name, r#type, intrinsic, modifiers, parameters }
    }
}

pub(crate) struct Builtin {
    pub(crate) name: &'static str,
    module: &'static str,
    reach: Reach,
    modifiers: Modifier,
    members: Vec<Member>,
}

impl Builtin {
    fn new(name: &'static str, module: &'static str, reach: Reach, modifiers: Modifier, members: Vec<Member>) -> Builtin {
        Builtin { name, module, reach, modifiers, members }
    }
}
