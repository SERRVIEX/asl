use std::any::{Any, TypeId};

use super::asl_exception::ASLException;
use crate::runtime::foreign::HostObject;

/// One of a script's objects, held by the host: its fields, properties and methods by name.
///
/// A property is found before the field behind it, so the script's own accessor runs. A method is
/// looked for on the object's class and then up its chain. A delegate or closure the script handed
/// back is called with [`invoke`](ASLInstance::invoke). Values cross as they do for `ASLScript::call`:
/// as [`HostObject`]s, an object of the script's itself as an `Rc<dyn ASLInstance>` inside one
/// (`value.downcast_ref::<Rc<dyn ASLInstance>>()`).
///
/// The abstract class is a trait (Forge's `ForgeInstance` implements it); its generic members are on
/// `dyn ASLInstance`.
pub trait ASLInstance {
    /// The object itself, to downcast to its implementation.
    fn as_any(&self) -> &dyn std::any::Any;

    /// The object's class, qualified; null for something that is not an object of a class.
    fn type_name(&self) -> Option<String>;

    /// Reads a property or field.
    fn get(&self, member: &str) -> Result<Option<HostObject>, ASLException>;

    /// Writes a property or field.
    fn set(&self, member: &str, value: Option<HostObject>) -> Result<(), ASLException>;

    /// Calls a method.
    fn call(&self, method: &str, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, ASLException>;

    /// Calls it, when it is a delegate or closure.
    fn invoke(&self, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, ASLException>;
}

impl dyn ASLInstance {
    /// Reads a property or field as a host type: its value, or null when it is not one.
    pub fn get_as<T: Clone + 'static>(&self, member: &str) -> Result<Option<T>, ASLException> {
        Ok(<dyn ASLInstance>::r#as::<T>(self.get(member)?))
    }

    /// Calls a method, its result as a host type: what it returned, or null when it is not one.
    pub fn call_as<T: Clone + 'static>(&self, method: &str, arguments: &[Option<HostObject>]) -> Result<Option<T>, ASLException> {
        Ok(<dyn ASLInstance>::r#as::<T>(self.call(method, arguments)?))
    }

    /// A value as a host type: itself, or a number converted to the number type asked for.
    ///
    /// Only a number becomes another number (`Convert.ChangeType`): text is not one, and a number
    /// that does not fit is not one either. The numbers are the machine types, `bool` and `char`.
    pub(crate) fn r#as<T: Clone + 'static>(value: Option<HostObject>) -> Option<T> {
        let value = value?;
        let any: &dyn Any = &*value;
        if let Some(wanted) = any.downcast_ref::<T>() {
            return Some(wanted.clone());
        }

        let number = Number::of(any)?;
        let made = number.to(TypeId::of::<T>())?;
        made.downcast_ref::<T>().cloned()
    }
}

// A number crossing to the number type asked for, by .NET's Convert rules: a real rounds half to even,
// one that does not fit is no number at all (an OverflowException), a char only meets the integers
enum Number {
    Whole(i128),
    Real(f64),
    Flag(bool),
    Letter(char),
}

impl Number {
    fn of(any: &dyn Any) -> Option<Number> {
        macro_rules! whole {
            ($($t:ty),*) => {
                $(if let Some(&n) = any.downcast_ref::<$t>() {
                    return Some(Number::Whole(n as i128));
                })*
            };
        }

        whole!(i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);
        if let Some(&n) = any.downcast_ref::<f64>() {
            return Some(Number::Real(n));
        }

        if let Some(&n) = any.downcast_ref::<f32>() {
            return Some(Number::Real(n as f64));
        }

        if let Some(&b) = any.downcast_ref::<bool>() {
            return Some(Number::Flag(b));
        }

        any.downcast_ref::<char>().map(|&c| Number::Letter(c))
    }

    fn to(&self, target: TypeId) -> Option<Box<dyn Any>> {
        macro_rules! whole {
            ($($t:ty),*) => {
                $(if target == TypeId::of::<$t>() {
                    let n: i128 = match *self {
                        Number::Whole(n) => n,
                        Number::Real(r) => {
                            let rounded = r.round_ties_even();
                            if !rounded.is_finite() || rounded < <$t>::MIN as f64 - 1.0 || rounded > <$t>::MAX as f64 + 1.0 {
                                return None;
                            }

                            rounded as i128
                        }
                        Number::Flag(b) => b as i128,
                        Number::Letter(c) => c as i128,
                    };

                    return <$t>::try_from(n).ok().map(|n| Box::new(n) as Box<dyn Any>);
                })*
            };
        }

        whole!(i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);
        if target == TypeId::of::<f64>() || target == TypeId::of::<f32>() {
            let r = match *self {
                Number::Whole(n) => n as f64,
                Number::Real(r) => r,
                Number::Flag(b) => b as i32 as f64,
                Number::Letter(_) => return None,
            };

            return Some(if target == TypeId::of::<f64>() { Box::new(r) } else { Box::new(r as f32) });
        }

        if target == TypeId::of::<bool>() {
            return match *self {
                Number::Whole(n) => Some(Box::new(n != 0)),
                Number::Real(r) => Some(Box::new(r != 0.0)),
                Number::Flag(b) => Some(Box::new(b)),
                Number::Letter(_) => None,
            };
        }

        if target == TypeId::of::<char>() {
            return match *self {
                Number::Whole(n) if (0..=0xFFFF).contains(&n) => char::from_u32(n as u32).map(|c| Box::new(c) as Box<dyn Any>),
                Number::Letter(c) => Some(Box::new(c)),
                _ => None,
            };
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn numbers_become_numbers() {
        let long: HostObject = Rc::new(42i64);
        assert_eq!(<dyn ASLInstance>::r#as::<i32>(Some(long.clone())), Some(42));
        assert_eq!(<dyn ASLInstance>::r#as::<f64>(Some(long)), Some(42.0));
        assert_eq!(<dyn ASLInstance>::r#as::<i32>(Some(Rc::new(2.5f64))), Some(2));
        assert_eq!(<dyn ASLInstance>::r#as::<i32>(Some(Rc::new(3.5f64))), Some(4));
        assert_eq!(<dyn ASLInstance>::r#as::<u8>(Some(Rc::new(300i64))), None);
        assert_eq!(<dyn ASLInstance>::r#as::<i32>(Some(Rc::new("1".to_string()))), None);
        assert_eq!(<dyn ASLInstance>::r#as::<String>(Some(Rc::new("1".to_string()))), Some("1".to_string()));
    }
}
