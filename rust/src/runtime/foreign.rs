//! The C# hands host objects around as `object` and names their types with `System.Type`. Rust has
//! neither, so this file also holds what stands for them: [`HostObject`] (`Rc<dyn Any>`: a host
//! value, boxed — numbers and strings included, as a boxed `object` holds them) and [`HostType`]
//! (a type's identity and the few facts the registry reads off a `Type`: its name, namespace,
//! `TypeCode`, whether it is an interface, a value type, an enum, an array, and its base). A host
//! type says what it is by implementing [`HostTyped`]; the machine types, `String`, `()` (void) and
//! `Vec<T>` (one-dimensional arrays) already do.

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use super::host_functions::{HostException, HostFunctions};
use super::script_foreign::ScriptForeign;
use super::script_object::{FieldShape, ScriptObject, ScriptString};
use super::value::Value;

/// A host value, held by reference: the Rust stand-in for `object`.
///
/// What the host hands a script, and what it gets back: one of its own objects, or a boxed number
/// (`Rc::new(5i64)`), flag or `String`. Identity is the `Rc`'s.
pub type HostObject = Rc<dyn Any>;

/// What a host type is, as .NET's `TypeCode` says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostTypeCode {
    /// No type (`TypeCode.Empty`).
    Empty,
    /// Anything that is not one of the others: a class, an interface, a struct, an array, void.
    Object,
    /// `bool`.
    Boolean,
    /// `char` (a UTF-16 unit in .NET; a code point here).
    Char,
    /// `i8`.
    SByte,
    /// `u8`.
    Byte,
    /// `i16`.
    Int16,
    /// `u16`.
    UInt16,
    /// `i32`.
    Int32,
    /// `u32`.
    UInt32,
    /// `i64`.
    Int64,
    /// `u64`.
    UInt64,
    /// `f32`.
    Single,
    /// `f64`.
    Double,
    /// `decimal` (no Rust type is one; for a host that declares its own).
    Decimal,
    /// `DateTime` (likewise).
    DateTime,
    /// `String`.
    String,
}

/// A host type: what stands for .NET's `System.Type` in the registry.
///
/// Identity is the Rust type's [`TypeId`]; the rest is what the C# reads off a `Type` without
/// reflecting over its members — and since a Rust type cannot be asked even that, the type says it
/// ([`HostTyped`]). Two `HostType`s are equal when they name the same Rust type.
#[derive(Clone)]
pub struct HostType {
    id: TypeId,
    name: Rc<str>,
    namespace: Option<Rc<str>>,
    code: HostTypeCode,
    is_interface: bool,
    is_value_type: bool,
    is_enum: bool,
    base: Option<Rc<HostType>>,
    element: Option<Rc<HostType>>,
    from_bits: Option<fn(i64) -> HostObject>,
}

impl HostType {
    /// Which Rust type it is.
    pub fn id(&self) -> TypeId {
        self.id
    }

    /// Its name (`Type.Name`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its namespace (`Type.Namespace`), when it has one.
    pub fn namespace(&self) -> Option<&str> {
        self.namespace.as_deref()
    }

    /// Its `TypeCode`.
    pub fn code(&self) -> HostTypeCode {
        self.code
    }

    /// Whether it is an interface.
    pub fn is_interface(&self) -> bool {
        self.is_interface
    }

    /// Whether it is a value type (a number, a struct, an enum, void).
    pub fn is_value_type(&self) -> bool {
        self.is_value_type
    }

    /// Whether it is an enum.
    pub fn is_enum(&self) -> bool {
        self.is_enum
    }

    /// What it derives from (`Type.BaseType`), when that was said.
    pub fn base_type(&self) -> Option<&HostType> {
        self.base.as_deref()
    }

    /// Its element type, when it is a one-dimensional array (`Vec<T>`).
    pub fn element_type(&self) -> Option<&HostType> {
        self.element.as_deref()
    }

    /// Whether it is a one-dimensional array.
    pub fn is_array(&self) -> bool {
        self.element.is_some()
    }

    /// Whether it is `void` (`()`).
    pub fn is_void(&self) -> bool {
        self.id == TypeId::of::<()>()
    }

    fn make<T: ?Sized + 'static>(name: &str, namespace: Option<&str>, code: HostTypeCode) -> HostType {
        HostType {
            id: TypeId::of::<T>(),
            name: name.into(),
            namespace: namespace.map(Into::into),
            code,
            is_interface: false,
            is_value_type: false,
            is_enum: false,
            base: None,
            element: None,
            from_bits: None,
        }
    }

    /// The host type of `T`, as `T` says it (`typeof(T)`).
    pub fn of<T: HostTyped + ?Sized>() -> HostType {
        T::host_type()
    }

    /// A class: held by reference, its members reached through registered closures.
    pub fn class<T: ?Sized + 'static>(name: &str, namespace: Option<&str>) -> HostType {
        HostType::make::<T>(name, namespace, HostTypeCode::Object)
    }

    /// An interface (`T` usually a `dyn Trait`).
    pub fn interface<T: ?Sized + 'static>(name: &str, namespace: Option<&str>) -> HostType {
        let mut made = HostType::make::<T>(name, namespace, HostTypeCode::Object);
        made.is_interface = true;
        made
    }

    /// A value type that is not a number: one the registry mirrors as a struct ([`ForeignRegistry::add_value`](super::foreign_registry::ForeignRegistry::add_value)).
    pub fn structure<T: 'static>(name: &str, namespace: Option<&str>) -> HostType {
        let mut made = HostType::make::<T>(name, namespace, HostTypeCode::Object);
        made.is_value_type = true;
        made
    }

    /// An enum: it crosses as its number, and `from_bits` makes the host's value back of one (`Enum.ToObject`).
    pub fn enumeration<T: 'static>(name: &str, namespace: Option<&str>, from_bits: fn(i64) -> HostObject) -> HostType {
        let mut made = HostType::make::<T>(name, namespace, HostTypeCode::Int32);
        made.is_value_type = true;
        made.is_enum = true;
        made.from_bits = Some(from_bits);
        made
    }

    /// The same type, deriving from `base`.
    pub fn with_base(mut self, base: HostType) -> HostType {
        self.base = Some(Rc::new(base));
        self
    }

    fn primitive<T: 'static>(name: &str, code: HostTypeCode) -> HostType {
        let mut made = HostType::make::<T>(name, Some("System"), code);
        made.is_value_type = code != HostTypeCode::String;
        made
    }
}

impl PartialEq for HostType {
    fn eq(&self, other: &HostType) -> bool {
        self.id == other.id
    }
}

impl Eq for HostType {}

impl std::fmt::Debug for HostType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.namespace {
            Some(namespace) => write!(f, "{}.{}", namespace, self.name),
            None => f.write_str(&self.name),
        }
    }
}

/// A Rust type that says what host type it is: what `typeof(T)` answers in the C#.
///
/// Implemented for the machine types, `String`, `()` and `Vec<T>`; a host implements it for each
/// of its own types it registers (`HostType::class::<Player>("Player", Some("Game"))`).
pub trait HostTyped: 'static {
    /// The host type it is.
    fn host_type() -> HostType;
}

macro_rules! host_typed {
    ($($rust:ty => $name:literal, $code:ident;)*) => {
        $(impl HostTyped for $rust {
            fn host_type() -> HostType {
                HostType::primitive::<$rust>($name, HostTypeCode::$code)
            }
        })*
    };
}

host_typed! {
    bool => "Boolean", Boolean;
    char => "Char", Char;
    i8 => "SByte", SByte;
    u8 => "Byte", Byte;
    i16 => "Int16", Int16;
    u16 => "UInt16", UInt16;
    i32 => "Int32", Int32;
    u32 => "UInt32", UInt32;
    i64 => "Int64", Int64;
    u64 => "UInt64", UInt64;
    f32 => "Single", Single;
    f64 => "Double", Double;
    String => "String", String;
}

impl HostTyped for () {
    fn host_type() -> HostType {
        let mut made = HostType::make::<()>("Void", Some("System"), HostTypeCode::Object);
        made.is_value_type = true;
        made
    }
}

impl<T: HostTyped> HostTyped for Vec<T> {
    fn host_type() -> HostType {
        let element = T::host_type();
        let mut made = HostType::make::<Vec<T>>(&format!("{}[]", element.name), element.namespace.as_deref(), HostTypeCode::Object);
        made.element = Some(Rc::new(element));
        made
    }
}

impl HostTyped for dyn Any {
    fn host_type() -> HostType {
        HostType::class::<dyn Any>("Object", Some("System"))
    }
}

/// Registering a host type so a script can hold one and use its members.
///
/// The script side is an ordinary ASL class whose members are all `extern`:
///
/// ```text
/// public class GameObject
/// {
///     public extern name: string { public get; public set; }
///     public extern function setActive(active: bool): void;
///     public extern static function find(name: string): GameObject;
/// }
/// ```
///
/// which the compiler type-checks like any other class — `thing.nmae` is an error at compile
/// time, not a null at run time — and which lowers to ordinary calls. This is the other half: what
/// those calls actually do.
///
/// Every member is a closure, so nothing is discovered at run time. That is what lets it be
/// published ahead of time and survive trimming, and it is the same reason the host's own bindings
/// will be generated rather than written: a hundred types is a hundred of these, and a generator
/// does not get bored.
///
/// `T` is the host type, found in a [`ScriptForeign`]'s target by downcasting; members get `&T`, so a
/// setter changes what it holds through interior mutability (`Cell`, `RefCell`). With `T` left out
/// (`Foreign::of(..)`) this is the C# static class `Foreign`: values crossing between a script and its host.
pub struct Foreign<'a, T: 'static = ()> {
    host: &'a HostFunctions,
    r#type: String,
    marker: PhantomData<fn(&T)>,
}

impl<'a, T: 'static> Foreign<'a, T> {
    /// Starts registering one type: `host` where the members go, `qualified_name` what the script calls it, module included.
    pub fn new(host: &'a HostFunctions, qualified_name: &str) -> Foreign<'a, T> {
        Foreign { host, r#type: qualified_name.to_string(), marker: PhantomData }
    }

    /// A property the script can read: `read` what reading it does. This, so members chain.
    pub fn get(&self, member: &str, read: impl Fn(&T) -> Result<Value, HostException> + 'static) -> &Self {
        // One argument: the receiver. The setter of the same property takes two, which is the whole
        // reason the host table knows about arity.
        self.host.bind_arity(
            &format!("{}.{}", self.r#type, member),
            1,
            Rc::new(move |_, a| match Foreign::<T>::self_(a) {
                Some(this) => read(this),
                None => Ok(Value::default()),
            }),
        );
        self
    }

    /// A property the script can write: `write` what writing it does.
    pub fn set(&self, member: &str, write: impl Fn(&T, Value) -> Result<(), HostException> + 'static) -> &Self {
        self.host.bind_arity(
            &format!("{}.{}", self.r#type, member),
            2,
            Rc::new(move |_, a| {
                if let Some(this) = Foreign::<T>::self_(a) {
                    write(this, Foreign::<T>::at(a, 1))?;
                }

                Ok(Value::default())
            }),
        );
        self
    }

    /// A method called on an instance: `parameters` how many arguments it declares, `body` what it does.
    pub fn method(&self, member: &str, parameters: i32, body: impl Fn(&T, &[Value]) -> Result<Value, HostException> + 'static) -> &Self {
        self.host.bind_arity(
            &format!("{}.{}", self.r#type, member),
            parameters + 1,
            Rc::new(move |_, a| match Foreign::<T>::self_(a) {
                Some(this) => body(this, &a[1..]),
                None => Ok(Value::default()),
            }),
        );
        self
    }

    /// A method called on the type: `parameters` how many arguments it declares, `body` what it does.
    pub fn r#static(&self, member: &str, parameters: i32, body: impl Fn(&[Value]) -> Result<Value, HostException> + 'static) -> &Self {
        self.host.bind_arity(&format!("{}.{}", self.r#type, member), parameters, Rc::new(move |_, a| body(a)));
        self
    }

    /// What the host's objects of this type print as: `text` what one says (the C# object's own `ToString()`, which a
    /// `dyn Any` has none of). A script turning one into text (`"" + thing`) is told this.
    pub fn shown_as(&self, text: impl Fn(&T) -> String + 'static) -> &Self {
        let shown: Rc<dyn Fn(&dyn Any) -> Option<String>> = Rc::new(move |target: &dyn Any| target.downcast_ref::<T>().map(&text));
        TEXTS.with(|texts| texts.borrow_mut().insert(TypeId::of::<T>(), shown));
        self
    }

    fn self_(arguments: &[Value]) -> Option<&T> {
        let object = arguments.first()?.object()?;
        object.downcast::<ScriptForeign>()?.target().downcast_ref::<T>()
    }

    fn at(arguments: &[Value], index: i32) -> Value {
        if (index as u32 as usize) < arguments.len() {
            arguments[index as usize].clone()
        } else {
            Value::default()
        }
    }
}

thread_local! {
    /// What host objects print as, by their type ([`Foreign::shown_as`]).
    static TEXTS: RefCell<HashMap<TypeId, Rc<dyn Fn(&dyn Any) -> Option<String>>>> = RefCell::new(HashMap::new());

    /// One wrapper per host object, so identity survives the crossing.
    ///
    /// Without this, handing the same object to a script twice makes two wrappers, and the script
    /// asking whether they are the same object is told no. Everything the language says about
    /// reference identity — `==`, using one as a key, checking it against one held earlier —
    /// would be answering about the wrapper rather than the thing. Weak, because a script
    /// having borrowed an object once is not a reason to keep it for ever: keyed by the target's
    /// address, which cannot be reused while the wrapper (which holds the target) is alive.
    static WRAPPERS: RefCell<HashMap<usize, Weak<ScriptForeign>>> = RefCell::new(HashMap::new());

    // When the table is next swept of wrappers nobody holds
    static SWEEP_AT: Cell<usize> = const { Cell::new(64) };
}

/// Values crossing between a script and its host (the C# static class `Foreign`).
impl Foreign<'static, ()> {
    /// What a host object prints as, when its type was given a text ([`Foreign::shown_as`]).
    pub fn shown(target: &dyn Any) -> Option<String> {
        let text = TEXTS.with(|texts| texts.borrow().get(&target.type_id()).cloned())?;
        text(target)
    }

    /// Hands a host object to a script.
    ///
    /// The same object always arrives as the same reference, and a script that changes what it finds
    /// there changes the host's object — there is no copy anywhere in this.
    pub fn of(target: Option<&HostObject>) -> Value {
        let Some(target) = target else { return Value::null() };
        let key = Rc::as_ptr(target) as *const () as usize;
        let wrapper = WRAPPERS.with(|wrappers| {
            let mut wrappers = wrappers.borrow_mut();
            if let Some(held) = wrappers.get(&key).and_then(Weak::upgrade) {
                return held;
            }

            if wrappers.len() >= SWEEP_AT.with(Cell::get) {
                wrappers.retain(|_, held| held.strong_count() > 0);
                SWEEP_AT.with(|at| at.set((wrappers.len() * 2).max(64)));
            }

            let made = Rc::new(ScriptForeign::new(target.clone(), None));
            wrappers.insert(key, Rc::downgrade(&made));
            made
        });

        Value::r#ref(Some(wrapper as Rc<dyn ScriptObject>))
    }

    /// Takes a host object back, or null when it is something else.
    pub fn r#as<T: 'static>(value: &Value) -> Option<Rc<T>> {
        let foreign = value.object()?.downcast::<ScriptForeign>()?;
        foreign.target().clone().downcast::<T>().ok()
    }

    /// The text of a script string, or empty.
    pub fn text(value: &Value) -> String {
        value
            .object()
            .and_then(|object| object.downcast::<ScriptString>().map(|text| text.text().to_string()))
            .unwrap_or_default()
    }

    /// A string, as a script value.
    pub fn of_text(text: Option<&str>) -> Value {
        match text {
            Some(text) => Value::r#ref(Some(Rc::new(ScriptString::new(text)))),
            None => Value::null(),
        }
    }

    /// A number, as a script value.
    pub fn of_long(value: i64) -> Value {
        Value::int(value)
    }

    /// A real, as a script value.
    pub fn of_real(value: f64) -> Value {
        Value::real2(value)
    }

    /// A flag, as a script value.
    pub fn of_bool(value: bool) -> Value {
        Value::bool(value)
    }

    /// A host value of any known shape, as a script value.
    ///
    /// The machine types become numbers, a string becomes a string, and everything else is held as
    /// itself. Nothing is copied and nothing is converted that did not have to be. (An enum cannot be
    /// told from a `dyn Any`: a host hands one over as its number.)
    pub fn from(value: Option<&HostObject>) -> Value {
        let Some(value) = value else { return Value::null() };
        let any: &dyn Any = &**value;
        if let Some(text) = any.downcast_ref::<String>() {
            return Foreign::of_text(Some(text));
        }

        if let Some(text) = any.downcast_ref::<&'static str>() {
            return Foreign::of_text(Some(text));
        }

        if let Some(&flag) = any.downcast_ref::<bool>() {
            return Value::bool(flag);
        }

        if let Some(&real) = any.downcast_ref::<f64>() {
            return Value::real2(real);
        }

        if let Some(&real) = any.downcast_ref::<f32>() {
            return Value::real2(real as f64);
        }

        macro_rules! number {
            ($($t:ty),*) => {
                $(if let Some(&number) = any.downcast_ref::<$t>() {
                    return Value::int(number as i64);
                })*
            };
        }

        number!(i64, i32, i16, i8, u8, u16, u32, u64);
        if let Some(&letter) = any.downcast_ref::<char>() {
            return Value::int(letter as i64);
        }

        Foreign::of(Some(value))
    }

    /// A script value as the host type that is wanted.
    pub fn to(value: &Value, wanted: &HostType) -> Option<HostObject> {
        if wanted.id() == TypeId::of::<String>() {
            return value.object().and_then(|object| object.downcast::<ScriptString>()).map(|text| Rc::new(text.text().to_string()) as HostObject);
        }

        if wanted.is_enum() {
            return wanted.from_bits.map(|make| make(value.bits()));
        }

        let bits = value.bits();
        Some(match wanted.code() {
            HostTypeCode::Boolean => Rc::new(bits != 0),
            HostTypeCode::Double => Rc::new(value.real()),
            HostTypeCode::Single => Rc::new(value.real() as f32),
            HostTypeCode::Int64 => Rc::new(bits),
            HostTypeCode::UInt64 => Rc::new(bits as u64),
            HostTypeCode::Int32 => Rc::new(bits as i32),
            HostTypeCode::UInt32 => Rc::new(bits as u32),
            HostTypeCode::Int16 => Rc::new(bits as i16),
            HostTypeCode::UInt16 => Rc::new(bits as u16),
            HostTypeCode::SByte => Rc::new(bits as i8),
            HostTypeCode::Byte => Rc::new(bits as u8),
            HostTypeCode::Char => Rc::new(char::from_u32(bits as u16 as u32).unwrap_or('\u{FFFD}')),
            _ => return value.object().and_then(|object| object.downcast::<ScriptForeign>()).map(|foreign| foreign.target().clone()),
        })
    }

    /// How wide an element of this type is, and whether it is a number at all.
    ///
    /// An array of numbers is kept as numbers — a hundred thousand ints are four hundred kilobytes
    /// rather than one and a half megabytes — so what an array of these should be made of has to be
    /// worked out before it is made.
    pub fn shape_of(element: &HostType) -> FieldShape {
        if element.is_enum() {
            return FieldShape::new(4, false).with_is_number(true);
        }

        match element.code() {
            HostTypeCode::Boolean | HostTypeCode::Byte | HostTypeCode::SByte => FieldShape::new(1, false).with_is_number(true),
            HostTypeCode::Int16 | HostTypeCode::UInt16 | HostTypeCode::Int32 | HostTypeCode::UInt32 | HostTypeCode::Char => {
                FieldShape::new(4, false).with_is_number(true)
            }
            HostTypeCode::Single => FieldShape::new(4, true).with_is_number(true),
            HostTypeCode::Int64 | HostTypeCode::UInt64 | HostTypeCode::Double => FieldShape::new(8, false).with_is_number(true),
            _ => FieldShape::full(),
        }
    }

    /// What a script value says, for a message.
    pub fn describe(value: &Value) -> String {
        match value.object() {
            None => value.bits().to_string(),
            Some(object) => match object.downcast::<ScriptString>() {
                Some(text) => text.text().to_string(),
                None => object.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell as StdCell;

    struct Door {
        open: StdCell<bool>,
    }

    #[test]
    fn identity_survives_the_crossing() {
        let door: HostObject = Rc::new(Door { open: StdCell::new(false) });
        let a = Foreign::of(Some(&door));
        let b = Foreign::of(Some(&door));
        assert!(a == b);
        assert!(Foreign::r#as::<Door>(&a).is_some());
        assert!(Foreign::r#as::<String>(&a).is_none());
    }

    #[test]
    fn members_bind_by_arity() {
        let host = HostFunctions::new();
        Foreign::<Door>::new(&host, "Game.Door")
            .get("open", |door| Ok(Value::bool(door.open.get())))
            .set("open", |door, v| {
                door.open.set(v.bits() != 0);
                Ok(())
            });
        assert!(host.find_arity("Game.Door.open", 1).is_some());
        assert!(host.find_arity("Game.Door.open", 2).is_some());
        assert!(host.find_arity("Game.Door.open", 3).is_none());
    }

    #[test]
    fn values_cross_as_their_types() {
        assert_eq!(Foreign::from(Some(&(Rc::new(7i32) as HostObject))).bits(), 7);
        assert_eq!(Foreign::text(&Foreign::from(Some(&(Rc::new("hi".to_string()) as HostObject)))), "hi");
        let back = Foreign::to(&Value::int(300), &HostType::of::<u8>()).unwrap();
        assert_eq!(*back.downcast_ref::<u8>().unwrap(), 44);
        assert_eq!(Foreign::shape_of(&HostType::of::<f32>()), FieldShape::new(4, true).with_is_number(true));
    }
}
