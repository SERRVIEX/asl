use std::cell::RefCell;
use std::collections::HashMap;

use super::host_functions::{HostException, HostExceptionKind};
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{AggregateKind, Symbol, TypeSymbol};

thread_local! {
    static FRAMES: RefCell<HashMap<TypeSymbol, Option<String>>> = RefCell::new(HashMap::new());
}

/// The rules every engine keeps the same: what a type test passes, how a real prints, what a
/// host's exception becomes.
pub(crate) struct RuntimeRules;

impl RuntimeRules {
    /// Whether a class (`value_type`, the object's class) is, extends or implements a type: the type test.
    pub(crate) fn derives(value_type: Option<&TypeSymbol>, r#type: &TypeSymbol) -> bool {
        let mut current = value_type.cloned();
        while let Some(at) = current {
            if at == *r#type || RuntimeRules::implements(&at, r#type) {
                return true;
            }

            current = at.base_symbol();
        }

        // A function is any function type of its parameters and result, as TypeScript's are: one made as
        // `Action<GestureResponderEvent>` (a `useCallback`'s) is a `GestureHandler`
        match value_type {
            Some(value_type) if value_type.aggregate_kind() == AggregateKind::Delegate && r#type.aggregate_kind() == AggregateKind::Delegate => {
                match RuntimeRules::frame(r#type) {
                    Some(wanted) => RuntimeRules::frame(value_type).as_deref() == Some(wanted.as_str()),
                    None => false,
                }
            }
            _ => false,
        }
    }

    /// What was really thrown, past whatever wrapped it.
    ///
    /// A binding that reaches its method indirectly gets the exception back inside a
    /// TargetInvocationException, and reporting *that* to a script means the script catches
    /// the wrong thing - an index the host rejected would not be an OutOfRangeException.
    pub(crate) fn unwrapped(thrown: &HostException) -> &HostException {
        match (&thrown.kind, &thrown.inner) {
            (HostExceptionKind::TargetInvocation, Some(inner)) => RuntimeRules::unwrapped(inner),
            _ => thrown,
        }
    }

    /// Which of the language's exceptions a host's exception arrives as.
    ///
    /// Matched on the ones that mean the same thing on both sides, so a script catching
    /// `OutOfRangeException` catches an index the host rejected as well as one it rejected
    /// itself. Everything else is the general one: a script has no business knowing the host's
    /// exception hierarchy, and pretending otherwise would tie the two together for ever.
    pub(crate) fn fault_for(thrown: &HostException) -> &'static str {
        match thrown.kind {
            HostExceptionKind::NullReference | HostExceptionKind::ArgumentNull => "System.NullReferenceException",
            HostExceptionKind::IndexOutOfRange | HostExceptionKind::ArgumentOutOfRange => "System.OutOfRangeException",
            HostExceptionKind::NotImplemented | HostExceptionKind::NotSupported => "System.NotImplementedException",
            _ => "System.InvalidOperationException",
        }
    }

    /// A real, printed the way the language prints one.
    ///
    /// A whole number keeps a trailing zero, so `1.0` reads as a real and not as an int — which
    /// is the difference between a value a reader can tell the type of and one they cannot. The three
    /// that are not numbers are written `NaN`, `Infinity` and `-Infinity`, the names
    /// `double.parse` reads back.
    pub(crate) fn text_of_real(value: f64) -> String {
        if value.is_nan() {
            return "NaN".to_string();
        }

        if value == f64::INFINITY {
            return "Infinity".to_string();
        }

        if value == f64::NEG_INFINITY {
            return "-Infinity".to_string();
        }

        RuntimeRules::pointed(RuntimeRules::round_trip(format!("{:e}", value), value == 0.0, 17))
    }

    /// A float as text: its own shortest digits (0.33333334), not the double it widens to.
    pub(crate) fn text_of_single(value: f32) -> String {
        if value.is_finite() {
            RuntimeRules::pointed(RuntimeRules::round_trip(format!("{:e}", value), value == 0.0, 9))
        } else {
            RuntimeRules::text_of_real(value as f64)
        }
    }

    // A delegate type's parameters and result, as text, its type arguments put in (null: an open generic)
    fn frame(delegate_type: &TypeSymbol) -> Option<String> {
        if let Some(found) = FRAMES.with(|frames| frames.borrow().get(delegate_type).cloned()) {
            return found;
        }

        let frame = RuntimeRules::frame_of(delegate_type);
        FRAMES.with(|frames| frames.borrow_mut().insert(delegate_type.clone(), frame.clone()));
        frame
    }

    fn frame_of(delegate_type: &TypeSymbol) -> Option<String> {
        let definition = delegate_type.instantiated_from().unwrap_or_else(|| delegate_type.clone());
        let parameters = definition.type_parameters();
        let arguments = delegate_type.type_arguments();
        if parameters.len() > arguments.len() {
            return None;
        }

        let members = definition.members_ref();
        let invoke = members.iter().find_map(|member| match member {
            Symbol::Method(method) if method.name() == "invoke" => Some(method.clone()),
            _ => None,
        })?;

        let text = |written: &ASLType| -> String {
            if let Some(parameter) = written.as_type_parameter() {
                let symbol = parameter.symbol();
                for i in 0..parameters.len() {
                    if parameters[i] == symbol {
                        return arguments[i].to_string();
                    }
                }
            }

            written.to_string()
        };

        let taken: Vec<String> = invoke
            .parameters()
            .iter()
            .map(|p| format!("{}{}", if p.is_varargs() { "..." } else { "" }, text(&p.r#type())))
            .collect();
        Some(format!("{}({})", text(&invoke.return_type()), taken.join(",")))
    }

    fn implements(r#type: &TypeSymbol, wanted: &TypeSymbol) -> bool {
        let interfaces = r#type.interfaces();
        for implemented in interfaces.iter() {
            let Some(aggregate) = implemented.as_aggregate() else { continue };
            let definition = aggregate.definition();
            if definition == *wanted || RuntimeRules::implements(&definition, wanted) {
                return true;
            }
        }

        false
    }

    // .NET's "R" format from Rust's shortest round-trip digits (`{:e}`: `d.ddde±x`), as .NET Core 3.0+
    // writes it: the exponent form (`E+XX`, `E-XX`) when the point would be more than max(digits,
    // precision) places right (precision 15 for a double, 7 for a float) or more than three zeros left
    fn round_trip(scientific: String, zero: bool, precision: i32) -> String {
        let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
        let exponent: i32 = exponent.parse().unwrap_or(0);
        let negative = mantissa.starts_with('-');
        let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
        let sign = if negative { "-" } else { "" };
        if zero {
            return format!("{}0", sign);
        }

        let count = digits.len() as i32;
        let scale = exponent + 1;
        if scale > count.max(precision) || scale < -3 {
            let (first, rest) = digits.split_at(1);
            let fraction = if rest.is_empty() { String::new() } else { format!(".{}", rest) };
            return format!("{}{}{}E{}{:02}", sign, first, fraction, if exponent < 0 { '-' } else { '+' }, exponent.abs());
        }

        if exponent < 0 {
            format!("{}0.{}{}", sign, "0".repeat((-exponent - 1) as usize), digits)
        } else if exponent + 1 >= count {
            format!("{}{}{}", sign, digits, "0".repeat((exponent + 1 - count) as usize))
        } else {
            let (whole, fraction) = digits.split_at((exponent + 1) as usize);
            format!("{}{}.{}", sign, whole, fraction)
        }
    }

    fn pointed(text: String) -> String {
        if text.contains('.') || text.contains('E') {
            text
        } else {
            text + ".0"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RuntimeRules;

    #[test]
    fn reals_print_as_dotnet_does() {
        assert_eq!(RuntimeRules::text_of_real(1.0), "1.0");
        assert_eq!(RuntimeRules::text_of_real(-2.5), "-2.5");
        assert_eq!(RuntimeRules::text_of_real(0.1), "0.1");
        assert_eq!(RuntimeRules::text_of_real(0.0001), "0.0001");
        assert_eq!(RuntimeRules::text_of_real(0.00001), "1E-05");
        assert_eq!(RuntimeRules::text_of_real(1e15), "1000000000000000.0");
        assert_eq!(RuntimeRules::text_of_real(1e16), "10000000000000000.0");
        assert_eq!(RuntimeRules::text_of_real(1e17), "1E+17");
        assert_eq!(RuntimeRules::text_of_real(123456789012345.0), "123456789012345.0");
        assert_eq!(RuntimeRules::text_of_real(1.5e300), "1.5E+300");
        assert_eq!(RuntimeRules::text_of_real(f64::NAN), "NaN");
        assert_eq!(RuntimeRules::text_of_real(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(RuntimeRules::text_of_single(1.0f32 / 3.0), "0.33333334");
        assert_eq!(RuntimeRules::text_of_single(16777216.0), "16777216.0");
        assert_eq!(RuntimeRules::text_of_single(1e7), "10000000.0");
        assert_eq!(RuntimeRules::text_of_single(1e8), "100000000.0");
        assert_eq!(RuntimeRules::text_of_single(1e9), "1E+09");
        assert_eq!(RuntimeRules::text_of_real(1234567890123456.0), "1234567890123456.0");
        assert_eq!(RuntimeRules::text_of_real(-0.0), "-0.0");
    }
}
