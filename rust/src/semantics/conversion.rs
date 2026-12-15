//! The C#'s `Classify(ASLType? from, ASLType? to)` takes nulls and answers `None` for them; here the two
//! are references, and a caller holding an `Option` answers `None` itself.

use std::cell::RefCell;
use std::collections::HashSet;

use crate::runtime::integer_conversion::IntegerConversion;
use crate::semantics::r#type::{ASLType, AggregateType, ArrayType, TypeKind, TypeSystem};
use crate::semantics::symbol::{AggregateKind, MethodSymbol, ParameterSymbol, Symbol, SymbolKind};
use crate::syntax::node::ParameterMode;

/// What sort of conversion carries one type to another.
///
/// The order matters: everything up to and including `ImplicitUserDefined` applies on its
/// own, and everything after it needs a cast. `ConversionInfo::is_implicit` is that
/// comparison, so adding a kind in the wrong place changes what the language accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum ConversionKind {
    /// There is none. The two types are unrelated.
    #[default]
    None,

    /// The same type.
    Identity,

    /// A widening that cannot lose a bit.
    ImplicitNumeric,

    /// An integer literal that the target holds exactly.
    ImplicitLiteral,

    /// Derived to base, or class to interface.
    ImplicitReference,

    /// A value type to `any`.
    Boxing,

    /// `T` to `T?`.
    ImplicitNullable,

    /// An `implicit` operator the type declared.
    ImplicitUserDefined,

    /// A narrowing, which may lose information.
    ExplicitNumeric,

    /// Base to derived, checked when it runs.
    ExplicitReference,

    /// `any` back to a value type.
    Unboxing,

    /// `T?` to `T`, which fails when it is null.
    ExplicitNullable,

    /// An enum to or from its backing type.
    ExplicitEnum,

    /// An `explicit` operator the type declared.
    ExplicitUserDefined,

    /// `string` to `char[]`, by copying.
    StringToChars,

    /// `char[]` to `string`, by copying.
    CharsToString,

    /// Anything involving the error type.
    ///
    /// Exists, converts silently and reports nothing. One unresolved name then produces one
    /// diagnostic rather than one plus every conversion that could not be checked because of it.
    ErrorTolerant,
}

/// A conversion, and the operator behind it when a type declared one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct ConversionInfo {
    /// What sort it is.
    pub kind: ConversionKind,

    /// The user-defined operator, or null.
    pub method: Option<MethodSymbol>,
}

impl ConversionInfo {
    /// Nothing carries one type to the other.
    pub fn none() -> ConversionInfo {
        ConversionInfo::default()
    }

    /// Whether a conversion exists at all.
    pub fn exists(&self) -> bool {
        self.kind != ConversionKind::None
    }

    /// Whether it applies without a cast.
    pub fn is_implicit(&self) -> bool {
        self.kind != ConversionKind::None && self.kind <= ConversionKind::ImplicitUserDefined
    }

    /// Whether the two types are the same.
    pub fn is_identity(&self) -> bool {
        self.kind == ConversionKind::Identity
    }

    /// Whether a type's own operator performs it.
    pub fn is_user_defined(&self) -> bool {
        matches!(self.kind, ConversionKind::ImplicitUserDefined | ConversionKind::ExplicitUserDefined)
    }

    /// How good it is, lower being better, for choosing between two applicable overloads.
    ///
    /// Identity beats a literal that fits, which beats a built-in widening, which beats boxing, which
    /// beats an operator somebody wrote. A user-defined conversion never wins against a built-in one:
    /// a library that declares `implicit operator int` must not be able to steal a call that
    /// would otherwise have gone somewhere obvious.
    pub fn rank(&self) -> i32 {
        match self.kind {
            ConversionKind::ErrorTolerant | ConversionKind::Identity => 0,
            ConversionKind::ImplicitLiteral => 1,
            ConversionKind::ImplicitNumeric | ConversionKind::ImplicitReference => 2,
            ConversionKind::ImplicitNullable => 3,
            ConversionKind::Boxing => 4,
            ConversionKind::ImplicitUserDefined => 5,

            // Everything explicit, and None. Neither ever applies where a rank is being asked for.
            _ => 1000,
        }
    }

    /// A conversion.
    ///
    /// * `kind` - What sort it is.
    /// * `method` - The user-defined operator, or null.
    pub fn new(kind: ConversionKind, method: Option<MethodSymbol>) -> ConversionInfo {
        ConversionInfo { kind, method }
    }

    /// A conversion no operator performs (C#'s `new ConversionInfo(kind)`).
    pub fn of(kind: ConversionKind) -> ConversionInfo {
        ConversionInfo { kind, method: None }
    }
}

/// Decides what converts to what, and which of two conversions is better.
///
/// Separate from the binder because the rules are a closed set that reads on its own, and because
/// overload resolution asks these questions far more often than it asks anything else.
///
/// **The implicit numeric set is deliberately small.** The rule is that an implicit
/// conversion must not lose information. `int` to `float` would drop the low
/// bits of anything above 2^24, and `long` to `double` would drop them above 2^53 —
/// silently, in the middle of an expression. Both need a cast here. What keeps that from being
/// tiresome is `ConversionKind::ImplicitLiteral`: `let speed: float = 5;` still works,
/// because the compiler can see that 5 survives; `let x: float = someInt;` cannot, and the cast is
/// the honest part.
pub struct Conversions {
    types: TypeSystem,

    comparing_functions: RefCell<HashSet<(ASLType, ASLType)>>,
}

impl Conversions {
    /// Creates the rules.
    ///
    /// * `types` - The type system, needed to substitute type arguments while walking a base chain.
    pub fn new(types: TypeSystem) -> Conversions {
        Conversions { types, comparing_functions: RefCell::new(HashSet::new()) }
    }

    /// Classifies the conversion from one type to another.
    ///
    /// * `from` - The source.
    /// * `to` - The target.
    ///
    /// Returns the conversion, or `ConversionInfo::none()`.
    pub fn classify(&self, from: &ASLType, to: &ASLType) -> ConversionInfo {
        // This one check is what stops a single unknown name producing a diagnostic at every site
        // that consumed it.
        if from.is_error() || to.is_error() {
            return ConversionInfo::of(ConversionKind::ErrorTolerant);
        }

        if from == to {
            return ConversionInfo::of(ConversionKind::Identity);
        }

        if from.is_void() || to.is_void() {
            return ConversionInfo::none();
        }

        if from.is_null() {
            // `null` reaches every reference type and no value type; nothing converts back to it.
            return if to.kind() == TypeKind::Nullable {
                ConversionInfo::of(ConversionKind::ImplicitNullable)
            } else if to.is_value_type() {
                ConversionInfo::none()
            } else {
                ConversionInfo::of(ConversionKind::ImplicitReference)
            };
        }

        if to.is_null() {
            return ConversionInfo::none();
        }

        let characters = Self::characters(from, to);
        if characters.exists() {
            return characters;
        }

        if to.kind() == TypeKind::Any {
            return ConversionInfo::of(if from.is_value_type() { ConversionKind::Boxing } else { ConversionKind::ImplicitReference });
        }

        if from.kind() == TypeKind::Any {
            return ConversionInfo::of(if to.is_value_type() { ConversionKind::Unboxing } else { ConversionKind::ExplicitReference });
        }

        let nullable = self.nullables(from, to);
        if nullable.exists() {
            return nullable;
        }

        // A nullable that reached here has an element that goes nowhere useful.
        if from.kind() == TypeKind::Nullable {
            return ConversionInfo::none();
        }

        let enumeration = Self::enums(from, to);
        if enumeration.exists() {
            return enumeration;
        }

        let numeric = Self::numeric(from, to);
        if numeric.exists() {
            return numeric;
        }

        // Down the hierarchy without a cast, up it with one, because up can fail.
        if self.is_derived_from(from, to) {
            return ConversionInfo::of(ConversionKind::ImplicitReference);
        }

        if self.is_derived_from(to, from) {
            return ConversionInfo::of(ConversionKind::ExplicitReference);
        }

        let array = self.arrays(from, to);
        if array.exists() {
            return array;
        }

        if self.functions(from, to) {
            return ConversionInfo::of(ConversionKind::ImplicitReference);
        }

        if let Some(parameter) = from.as_type_parameter() {
            let symbol = parameter.symbol();
            if symbol.base_constraint().is_some_and(|constraint| self.has_implicit(&constraint, to))
                || symbol.interface_constraints().iter().any(|c| self.has_implicit(c, to))
            {
                return ConversionInfo::of(ConversionKind::ImplicitReference);
            }
        }

        // An unconstrained type parameter does not convert to an unrelated type.
        if from.kind() == TypeKind::TypeParameter || to.kind() == TypeKind::TypeParameter {
            return ConversionInfo::none();
        }

        Self::user_defined(from, to)
    }

    /// Classifies a conversion whose source is a literal the compiler can see the value of.
    ///
    /// * `from` - The literal's type.
    /// * `to` - The target.
    /// * `is_integer_literal` - Whether the value below is meaningful.
    /// * `value` - The literal's value.
    ///
    /// Returns the conversion.
    ///
    /// An integer literal converts implicitly to any numeric type that holds it **exactly**. That
    /// is the whole difference between `let speed: float = 5;` and `let x: float = someInt;` — one
    /// value is on the page and the other is not.
    pub fn classify_from_literal(&self, from: &ASLType, to: &ASLType, is_integer_literal: bool, value: i64) -> ConversionInfo {
        let direct = self.classify(from, to);
        if direct.is_implicit() || !is_integer_literal {
            return direct;
        }

        let fits = match to.kind() {
            TypeKind::Byte => (0..=255).contains(&value),
            TypeKind::Int => value >= i32::MIN as i64 && value <= i32::MAX as i64,
            TypeKind::Long => true,

            // Exactly representable when the round trip returns the same integer.
            TypeKind::Float => IntegerConversion::from_real((value as f32) as f64) == value,
            TypeKind::Double => IntegerConversion::from_real(value as f64) == value,
            _ => false,
        };

        if fits {
            ConversionInfo::of(ConversionKind::ImplicitLiteral)
        } else {
            direct
        }
    }

    /// Whether an implicit conversion exists.
    ///
    /// * `from` - The source.
    /// * `to` - The target.
    ///
    /// Returns whether it converts without a cast.
    pub fn has_implicit(&self, from: &ASLType, to: &ASLType) -> bool {
        self.classify(from, to).is_implicit()
    }

    /// Whether converting to one type beats converting to another.
    ///
    /// * `from` - The argument's type.
    /// * `first` - One candidate parameter type.
    /// * `second` - The other.
    ///
    /// Returns whether the first is the better conversion.
    pub fn is_better_conversion(&self, from: &ASLType, first: &ASLType, second: &ASLType) -> bool {
        if first == second {
            return false;
        }

        let to_first = self.classify(from, first);
        let to_second = self.classify(from, second);

        if !to_first.is_implicit() {
            return false;
        }

        if !to_second.is_implicit() {
            return true;
        }

        if to_first.rank() != to_second.rank() {
            return to_first.rank() < to_second.rank();
        }

        // Same rank: the more specific target wins. If the first reaches the second and not the other
        // way, the first is nearer the argument — `f(int)` beats `f(long)` for an `int`.
        if self.has_implicit(first, second) && !self.has_implicit(second, first) {
            return true;
        }

        // Neither reaches the other (a long does not become a double on its own): a whole number is kept whole
        // where it can be, so `f(long)` beats `f(double)` for an `int`
        !self.has_implicit(second, first) && Self::is_whole(from) && Self::is_whole(first) && Self::is_real(second)
    }

    /// Whether one type inherits from or implements another.
    ///
    /// * `derived` - The candidate descendant.
    /// * `base_type` - The candidate ancestor.
    ///
    /// Returns whether the first reaches the second by extending or implementing.
    ///
    /// Each step carries the type arguments with it. Without that, `Derived<int>` has the
    /// base `Base<T>`, which is not `Base<int>` and not assignable to it — the
    /// whole of generic inheritance stops working, and the diagnostic blames the assignment.
    pub fn is_derived_from(&self, derived: &ASLType, base_type: &ASLType) -> bool {
        if derived == base_type {
            return true;
        }

        let Some(aggregate) = derived.as_aggregate() else {
            return false;
        };

        let definition = aggregate.definition();

        for implemented in definition.interfaces() {
            let through = self.through(&implemented, &aggregate);
            if through == *base_type || self.is_derived_from(&through, base_type) {
                return true;
            }
        }

        match definition.base_type() {
            Some(declared_base) => self.is_derived_from(&self.through(&declared_base, &aggregate), base_type),
            None => false,
        }
    }

    pub(crate) fn same_function_frame(&self, from: &ASLType, to: &ASLType) -> bool {
        let (Some(source), Some(target)) = (from.as_aggregate(), to.as_aggregate()) else {
            return false;
        };

        let gives = Self::invoke_of(&source);
        let takes = Self::invoke_of(&target);
        let (gives_parameters, takes_parameters) = (gives.parameters(), takes.parameters());
        self.through(&gives.return_type(), &source) == self.through(&takes.return_type(), &target)
            && gives_parameters.len() == takes_parameters.len()
            && gives_parameters.iter().zip(takes_parameters.iter()).all(|(first, second)| {
                first.is_varargs() == second.is_varargs()
                    && self.through(&first.r#type(), &source) == self.through(&second.r#type(), &target)
            })
    }

    // A delegate's `invoke`
    fn invoke_of(delegate: &AggregateType) -> MethodSymbol {
        delegate
            .definition()
            .members_ref()
            .iter()
            .find_map(|m| match m {
                Symbol::Method(method) if method.name() == "invoke" => Some(method.clone()),
                _ => None,
            })
            .expect("a delegate has an invoke")
    }

    fn is_whole(r#type: &ASLType) -> bool {
        matches!(r#type.kind(), TypeKind::Byte | TypeKind::Char | TypeKind::Int | TypeKind::Long)
    }

    fn is_real(r#type: &ASLType) -> bool {
        matches!(r#type.kind(), TypeKind::Float | TypeKind::Double)
    }

    /// A widening that cannot lose a bit, which is a shorter list than most languages use.
    fn is_lossless(from: TypeKind, to: TypeKind) -> bool {
        from == to
            || match from {
                // Eight bits, and twenty-one for a code point: exact in every wider type, float included.
                TypeKind::Byte | TypeKind::Char => {
                    matches!(to, TypeKind::Int | TypeKind::Long | TypeKind::Float | TypeKind::Double)
                }

                // Thirty-two bits are exact in double's fifty-three and NOT in float's twenty-four.
                TypeKind::Int => matches!(to, TypeKind::Long | TypeKind::Double),

                // Sixty-four bits are exact in nothing else.
                TypeKind::Long => false,

                TypeKind::Float => to == TypeKind::Double,
                _ => false,
            }
    }

    fn enum_backing(r#type: &ASLType) -> Option<ASLType> {
        match r#type.definition() {
            Some(definition) if definition.aggregate_kind() == AggregateKind::Enum => definition.backing_type(),
            _ => None,
        }
    }

    fn numeric(from: &ASLType, to: &ASLType) -> ConversionInfo {
        let numeric_or_char = |r#type: &ASLType| r#type.is_numeric() || r#type.kind() == TypeKind::Char;
        if !numeric_or_char(from) || !numeric_or_char(to) {
            return ConversionInfo::none();
        }

        ConversionInfo::of(if Self::is_lossless(from.kind(), to.kind()) {
            ConversionKind::ImplicitNumeric
        } else {
            ConversionKind::ExplicitNumeric
        })
    }

    /// `string` and `char[]`, each way.
    ///
    /// The two hold the same thing, so each reaches the other — but the conversion **copies**,
    /// which is what lets a `char[]` be built up and mutated freely and then frozen into a
    /// string. Explicit, because a copy of every character is not something to do by accident.
    fn characters(from: &ASLType, to: &ASLType) -> ConversionInfo {
        let is_char_array = |r#type: &ASLType| r#type.as_array().is_some_and(|a| a.element().kind() == TypeKind::Char);

        if from.kind() == TypeKind::String && is_char_array(to) {
            return ConversionInfo::of(ConversionKind::StringToChars);
        }

        if to.kind() == TypeKind::String && is_char_array(from) {
            ConversionInfo::of(ConversionKind::CharsToString)
        } else {
            ConversionInfo::none()
        }
    }

    /// An enum converts to and from its backing type only with a cast, in both directions.
    ///
    /// There is no implicit case for the literal zero: one would make `flags == 0` compile and `flags == 1` not.
    fn enums(from: &ASLType, to: &ASLType) -> ConversionInfo {
        if let Some(from_backing) = Self::enum_backing(from) {
            if from_backing == *to || to.is_numeric() {
                return ConversionInfo::of(ConversionKind::ExplicitEnum);
            }
        }

        match Self::enum_backing(to) {
            Some(to_backing) if to_backing == *from || from.is_numeric() => ConversionInfo::of(ConversionKind::ExplicitEnum),
            _ => ConversionInfo::none(),
        }
    }

    /// Arrays are covariant on reference element types, invariant on value ones.
    ///
    /// `int[]` is not a `long[]` because the elements are not the same size, and a
    /// reinterpretation would read every one of them wrong.
    fn arrays(&self, from: &ASLType, to: &ASLType) -> ConversionInfo {
        let (source, target) = (from.as_array(), to.as_array());
        if let (Some(tuple), Some(plain)) = (&source, &target) {
            if tuple.items().is_some() && plain.items().is_none() {
                return if tuple.element() == plain.element() || self.arrays(&self.strip(tuple), plain).is_implicit() {
                    ConversionInfo::of(ConversionKind::ImplicitReference)
                } else {
                    ConversionInfo::none()
                };
            }
        }

        // (an array is a tuple only when it is made one: `[1, "a"]` where a `[int, string]` is wanted)
        if target.as_ref().is_some_and(|t| t.items().is_some()) {
            return ConversionInfo::none();
        }

        match (source, target) {
            (Some(source), Some(target))
                if source.rank() == target.rank()
                    && !source.element().is_value_type()
                    && self.is_derived_from(&source.element(), &target.element()) =>
            {
                ConversionInfo::of(ConversionKind::ImplicitReference)
            }
            _ => ConversionInfo::none(),
        }
    }

    // A tuple as the plain array it is held as
    fn strip(&self, tuple: &ArrayType) -> ASLType {
        self.types.array(&tuple.element(), 1).into()
    }

    fn functions(&self, from: &ASLType, to: &ASLType) -> bool {
        let is_delegate = |t: &AggregateType| t.definition().aggregate_kind() == AggregateKind::Delegate;
        let (Some(source), Some(target)) = (from.as_aggregate(), to.as_aggregate()) else {
            return false;
        };

        if !is_delegate(&source) || !is_delegate(&target) {
            return false;
        }

        if !self.comparing_functions.borrow_mut().insert((from.clone(), to.clone())) {
            return true;
        }

        let result = self.functions_compared(&source, &target);
        self.comparing_functions.borrow_mut().remove(&(from.clone(), to.clone()));
        result
    }

    // The body of `functions`, run while the pair is being compared
    fn functions_compared(&self, source: &AggregateType, target: &AggregateType) -> bool {
        fn at(parameters: &[ParameterSymbol], index: usize) -> Option<ParameterSymbol> {
            if index < parameters.len() {
                return Some(parameters[index].clone());
            }

            parameters.last().filter(|rest| rest.is_varargs()).cloned()
        }

        let assignable = |value: &ASLType, wanted: &ASLType| {
            self.has_implicit(value, wanted) || (value.kind() == TypeKind::Any && self.classify(value, wanted).exists())
        };

        let element_if_rest = |p: &ParameterSymbol| {
            let r#type = p.r#type();
            match r#type.as_array() {
                Some(array) if p.is_varargs() => array.element(),
                _ => r#type,
            }
        };

        let gives = Self::invoke_of(source);
        let takes = Self::invoke_of(target);
        let (gives_parameters, takes_parameters) = (gives.parameters(), takes.parameters());
        let required = gives_parameters.iter().filter(|p| p.default_value().is_none() && !p.is_varargs()).count();
        if required > takes_parameters.len() {
            return false;
        }

        for i in 0..gives_parameters.len().max(takes_parameters.len()) {
            let (Some(a), Some(b)) = (at(&gives_parameters, i), at(&takes_parameters, i)) else {
                continue;
            };

            let input = self.through(&element_if_rest(&b), target);
            let accepts = self.through(&element_if_rest(&a), source);
            if a.mode() != b.mode() || (if a.mode() != ParameterMode::Value { input != accepts } else { !assignable(&input, &accepts) }) {
                return false;
            }
        }

        let result = self.through(&gives.return_type(), source);
        let wanted = self.through(&takes.return_type(), target);
        wanted.is_void() || assignable(&result, &wanted)
    }

    fn nullables(&self, from: &ASLType, to: &ASLType) -> ConversionInfo {
        if let Some(target) = to.as_nullable() {
            if target.element() == *from {
                return ConversionInfo::of(ConversionKind::ImplicitNullable);
            }

            // Lifted: when A reaches B without a cast, so does A? reach B?, and A reach B?.
            let inner = self.classify(from, &target.element());
            if inner.is_implicit() {
                return ConversionInfo::new(ConversionKind::ImplicitNullable, inner.method);
            }
        }

        if let Some(source) = from.as_nullable() {
            if source.element() == *to || self.classify(&source.element(), to).exists() {
                return ConversionInfo::of(ConversionKind::ExplicitNullable);
            }
        }

        ConversionInfo::none()
    }

    /// An `implicit` or `explicit` operator, searched on the two types and nowhere else.
    ///
    /// Only the operand types are searched, not their bases: that narrower rule is what makes
    /// the at-most-one-user-defined-conversion-in-a-chain guarantee hold, and it keeps the search
    /// from being a graph walk on every failed overload candidate.
    fn user_defined(from: &ASLType, to: &ASLType) -> ConversionInfo {
        fn search(owner: &ASLType, from: &ASLType, to: &ASLType) -> ConversionInfo {
            let Some(definition) = owner.definition() else {
                return ConversionInfo::none();
            };

            for member in definition.members_ref().iter() {
                if let Symbol::Method(conversion) = member {
                    if conversion.kind() == SymbolKind::Conversion {
                        let parameters = conversion.parameters_ref();
                        if parameters.len() == 1 && parameters[0].r#type() == *from && conversion.return_type() == *to {
                            return ConversionInfo::new(
                                if conversion.is_implicit_conversion() {
                                    ConversionKind::ImplicitUserDefined
                                } else {
                                    ConversionKind::ExplicitUserDefined
                                },
                                Some(conversion.clone()),
                            );
                        }
                    }
                }
            }

            ConversionInfo::none()
        }

        let found = search(from, from, to);
        if found.exists() {
            found
        } else {
            search(to, from, to)
        }
    }

    fn through(&self, declared: &ASLType, aggregate: &AggregateType) -> ASLType {
        if aggregate.type_arguments().is_empty() {
            declared.clone()
        } else {
            self.types.substitute(declared, aggregate.type_arguments())
        }
    }
}
