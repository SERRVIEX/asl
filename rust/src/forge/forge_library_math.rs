use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{ForgeHandler, ForgeLibrary};
use crate::runtime::integer_conversion::IntegerConversion;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::MethodSymbol;

/// Math's externs (`System.Math`): chosen by name and signature, each call one native instruction.
///
/// `Math.clamp`, `Math.lerp`, `Math.sin` and the rest are declared `extern` in `Math.asl`, and
/// this is where they are: chosen by name and signature where a call is lowered (overloads share a name, so the
/// signature says which), the call becomes a single instruction that reads its arguments' words and writes the answer.
///
/// A float one rounds to float after every operation as Forge's float arithmetic does, `abs` keeps -0, a NaN
/// goes where the comparisons send it, and an int overflows as an int.
impl ForgeLibrary {
    /// The native form of a Math method, by its name and signature (`d` double,
    /// `f` float, `i` int, `l` long; `b` a bool answer), as `System.Math.clamp(fff)f`.
    pub fn find_math(
        qualified_name: &str,
        arguments: &str,
        returns: char,
        handler: &mut Option<ForgeHandler>,
        table: &mut *mut i64,
    ) -> bool {
        if qualified_name.starts_with(Self::EASING_PREFIX) {
            return Self::find_easing(qualified_name, arguments, returns, handler, table);
        }

        let rest = qualified_name.get("System.Math.".len()..).unwrap_or("");
        let native: Native = match format!("{}({}){}", rest, arguments, returns).as_str() {
            // double
            "abs(d)d" => Self::d1(Self::abs_d),
            "sqrt(d)d" => Self::d1(Self::sqrt_d),
            "cbrt(d)d" => Self::d1(f64::cbrt),
            "exp(d)d" => Self::d1(f64::exp),
            "log(d)d" => Self::d1(f64::ln),
            "log2(d)d" => Self::d1(f64::log2),
            "log10(d)d" => Self::d1(f64::log10),
            "sin(d)d" => Self::d1(f64::sin),
            "cos(d)d" => Self::d1(f64::cos),
            "tan(d)d" => Self::d1(f64::tan),
            "asin(d)d" => Self::d1(f64::asin),
            "acos(d)d" => Self::d1(f64::acos),
            "atan(d)d" => Self::d1(f64::atan),
            "floor(d)d" => Self::d1(Self::floor_d),
            "ceil(d)d" => Self::d1(Self::ceil_d),
            "round(d)d" => Self::d1(Self::round_d),
            "truncate(d)d" => Self::d1(Self::trunc_d),
            "clamp01(d)d" => Self::d1(Self::clamp01_d),
            "degrees(d)d" => Self::d1(Self::degrees_d),
            "radians(d)d" => Self::d1(Self::radians_d),
            "min(dd)d" => Self::d2(Self::min_d),
            "max(dd)d" => Self::d2(Self::max_d),
            "pow(dd)d" => Self::d2(f64::powf),
            "atan2(dd)d" => Self::d2(f64::atan2),
            "mod(dd)d" => Self::d2(ieee_remainder),
            "repeat(dd)d" => Self::d2(Self::repeat_d),
            "pingPong(dd)d" => Self::d2(Self::ping_pong_d),
            "clamp(ddd)d" => Self::d3(Self::clamp_d),
            "lerp(ddd)d" => Self::d3(Self::lerp_d),
            "lerpUnclamped(ddd)d" => Self::d3(Self::lerp_unclamped_d),
            "inverseLerp(ddd)d" => Self::d3(Self::inverse_lerp_d),
            "smoothStep(ddd)d" => Self::d3(Self::smooth_step_d),
            "moveTowards(ddd)d" => Self::d3(Self::move_towards_d),
            "sign(d)i" => Native::new(Self::sign_of_d, std::ptr::null_mut()),

            // float
            "abs(f)f" => Self::f1(Self::abs_f),
            "sqrt(f)f" => Self::f1(Self::sqrt_f),
            "sin(f)f" => Self::f1(Self::sin_f),
            "cos(f)f" => Self::f1(Self::cos_f),
            "tan(f)f" => Self::f1(Self::tan_f),
            "floor(f)f" => Self::f1(Self::floor_f),
            "ceil(f)f" => Self::f1(Self::ceil_f),
            "round(f)f" => Self::f1(Self::round_f),
            "clamp01(f)f" => Self::f1(Self::clamp01_f),
            "degrees(f)f" => Self::f1(Self::degrees_f),
            "radians(f)f" => Self::f1(Self::radians_f),
            "min(ff)f" => Self::f2(Self::min_f),
            "max(ff)f" => Self::f2(Self::max_f),
            "pow(ff)f" => Self::f2(Self::pow_f),
            "atan2(ff)f" => Self::f2(Self::atan2_f),
            "repeat(ff)f" => Self::f2(Self::repeat_f),
            "pingPong(ff)f" => Self::f2(Self::ping_pong_f),
            "clamp(fff)f" => Self::f3(Self::clamp_f),
            "lerp(fff)f" => Self::f3(Self::lerp_f),
            "lerpUnclamped(fff)f" => Self::f3(Self::lerp_unclamped_f),
            "inverseLerp(fff)f" => Self::f3(Self::inverse_lerp_f),
            "smoothStep(fff)f" => Self::f3(Self::smooth_step_f),
            "moveTowards(fff)f" => Self::f3(Self::move_towards_f),
            "sign(f)i" => Native::new(Self::sign_of_f, std::ptr::null_mut()),

            // int and long
            "abs(i)i" => Self::i1(Self::abs_i),
            "sign(i)i" => Self::i1(Self::sign_i),
            "min(ii)i" => Self::i2(Self::min_i),
            "max(ii)i" => Self::i2(Self::max_i),
            "clamp(iii)i" => Self::i3(Self::clamp_i),
            "abs(l)l" => Self::l1(Self::abs_l),
            "min(ll)l" => Self::l2(Self::min_l),
            "max(ll)l" => Self::l2(Self::max_l),
            "sign(l)i" => Native::new(Self::sign_of_l, std::ptr::null_mut()),

            // to an int, and the answers that are yes or no
            "floorToInt(f)i" => Native::new(Self::floor_to_int_f, std::ptr::null_mut()),
            "floorToInt(d)i" => Native::new(Self::floor_to_int_d, std::ptr::null_mut()),
            "ceilToInt(f)i" => Native::new(Self::ceil_to_int_f, std::ptr::null_mut()),
            "ceilToInt(d)i" => Native::new(Self::ceil_to_int_d, std::ptr::null_mut()),
            "roundToInt(f)i" => Native::new(Self::round_to_int_f, std::ptr::null_mut()),
            "roundToInt(d)i" => Native::new(Self::round_to_int_d, std::ptr::null_mut()),
            "log(dd)d" => Self::d2(Self::log_of_d),
            "approximately(ff)b" => Native::new(Self::approximately_f, std::ptr::null_mut()),
            "approximately(dd)b" => Native::new(Self::approximately_d, std::ptr::null_mut()),
            "isNaN(d)b" => Native::new(Self::is_na_n_d, std::ptr::null_mut()),
            "isFinite(d)b" => Native::new(Self::is_finite_d, std::ptr::null_mut()),
            _ => Native::default(),
        };
        *handler = native.handler;
        *table = native.table;
        handler.is_some()
    }

    /// Whether a call to this method runs natively: what the inliner treats as one plain
    /// instruction.
    pub fn is_native_math(method: &MethodSymbol) -> bool {
        let mut arguments = String::new();
        let mut returns = '?';
        let mut handler = None;
        let mut table = std::ptr::null_mut();
        Self::math_signature(method, &mut arguments, &mut returns)
            && Self::find_math(&method.qualified_name(), &arguments, returns, &mut handler, &mut table)
    }

    /// A method's signature in the letters [`ForgeLibrary::find_math`] takes, when it is all numbers.
    pub fn math_signature(method: &MethodSymbol, arguments: &mut String, returns: &mut char) -> bool {
        arguments.clear();
        *returns = Self::letter(&method.return_type());
        let qualified = method.qualified_name();
        let parameters = method.parameters();
        if *returns == '?'
            || !method.is_static()
            || !(qualified.starts_with("System.Math.") || qualified.starts_with(Self::EASING_PREFIX))
            || parameters.is_empty()
            || parameters.len() > 3
        {
            return false;
        }

        let mut letters = String::with_capacity(parameters.len());
        for parameter in parameters.iter() {
            let letter = Self::letter(&parameter.r#type());
            if letter == '?' {
                return false;
            }

            letters.push(letter);
        }

        *arguments = letters;
        true
    }

    /// Each handler that calls the function in its table, with the Rust type that takes and gives and how many it takes.
    pub(crate) fn math_handlers() -> [(ForgeHandler, &'static str, &'static str); 11] {
        [
            (Self::run_d1, "f64", "1"),
            (Self::run_d2, "f64", "2"),
            (Self::run_d3, "f64", "3"),
            (Self::run_f1, "f32", "1"),
            (Self::run_f2, "f32", "2"),
            (Self::run_f3, "f32", "3"),
            (Self::run_i1, "i32", "1"),
            (Self::run_i2, "i32", "2"),
            (Self::run_i3, "i32", "3"),
            (Self::run_l1, "i64", "1"),
            (Self::run_l2, "i64", "2"),
        ]
    }

    /// The Rust method a math function is, where compiled code had better call that: the host's compiler knows it as
    /// one instruction. Empty for any other.
    pub(crate) fn math_name(function: *mut i64) -> &'static str {
        type Function = fn(f64) -> f64;
        let named: [(Function, &str); 4] =
            [(Self::sqrt_d, "sqrt"), (Self::floor_d, "floor"), (Self::ceil_d, "ceil"), (Self::trunc_d, "trunc")];
        named.iter().find(|(known, _)| *known as usize == function as usize).map_or("", |&(_, name)| name)
    }

    fn letter(r#type: &ASLType) -> char {
        match r#type.kind() {
            TypeKind::Double => 'd',
            TypeKind::Float => 'f',
            TypeKind::Int => 'i',
            TypeKind::Long => 'l',
            TypeKind::Bool => 'b',
            _ => '?',
        }
    }

    pub(crate) fn d1(f: fn(f64) -> f64) -> Native {
        Native::new(Self::run_d1, f as usize as *mut i64)
    }

    pub(crate) fn d2(f: fn(f64, f64) -> f64) -> Native {
        Native::new(Self::run_d2, f as usize as *mut i64)
    }

    pub(crate) fn d3(f: fn(f64, f64, f64) -> f64) -> Native {
        Native::new(Self::run_d3, f as usize as *mut i64)
    }

    fn f1(f: fn(f32) -> f32) -> Native {
        Native::new(Self::run_f1, f as usize as *mut i64)
    }

    fn f2(f: fn(f32, f32) -> f32) -> Native {
        Native::new(Self::run_f2, f as usize as *mut i64)
    }

    fn f3(f: fn(f32, f32, f32) -> f32) -> Native {
        Native::new(Self::run_f3, f as usize as *mut i64)
    }

    fn i1(f: fn(i32) -> i32) -> Native {
        Native::new(Self::run_i1, f as usize as *mut i64)
    }

    fn i2(f: fn(i32, i32) -> i32) -> Native {
        Native::new(Self::run_i2, f as usize as *mut i64)
    }

    fn i3(f: fn(i32, i32, i32) -> i32) -> Native {
        Native::new(Self::run_i3, f as usize as *mut i64)
    }

    fn l1(f: fn(i64) -> i64) -> Native {
        Native::new(Self::run_l1, f as usize as *mut i64)
    }

    fn l2(f: fn(i64, i64) -> i64) -> Native {
        Native::new(Self::run_l2, f as usize as *mut i64)
    }

    // ---- words in and out: a double as its bits, a float as the bits of the double it widens to
    // (how every float word is kept), an int sign-extended -------------------------------------------

    #[inline(always)]
    fn d(word: u64) -> f64 {
        f64::from_bits(word)
    }

    #[inline(always)]
    fn f(word: u64) -> f32 {
        f64::from_bits(word) as f32
    }

    #[inline(always)]
    fn of_double(value: f64) -> u64 {
        value.to_bits()
    }

    #[inline(always)]
    fn of_float(value: f32) -> u64 {
        (value as f64).to_bits()
    }

    #[inline(always)]
    fn of_int(value: i32) -> u64 {
        value as i64 as u64
    }

    #[inline(never)]
    unsafe fn run_d1(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(f64) -> f64 = std::mem::transmute((*ip).table);
        Self::set_word(f, (*ip).a, Self::of_double(call(Self::d(Self::word(f, (*ip).b)))));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_d2(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(f64, f64) -> f64 = std::mem::transmute((*ip).table);
        Self::set_word(f, (*ip).a, Self::of_double(call(Self::d(Self::word(f, (*ip).b)), Self::d(Self::word(f, (*ip).c)))));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_d3(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(f64, f64, f64) -> f64 = std::mem::transmute((*ip).table);
        let value = call(Self::d(Self::word(f, (*ip).b)), Self::d(Self::word(f, (*ip).c)), Self::d(Self::word(f, (*ip).d)));
        Self::set_word(f, (*ip).a, Self::of_double(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_f1(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(f32) -> f32 = std::mem::transmute((*ip).table);
        Self::set_word(f, (*ip).a, Self::of_float(call(Self::f(Self::word(f, (*ip).b)))));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_f2(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(f32, f32) -> f32 = std::mem::transmute((*ip).table);
        Self::set_word(f, (*ip).a, Self::of_float(call(Self::f(Self::word(f, (*ip).b)), Self::f(Self::word(f, (*ip).c)))));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_f3(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(f32, f32, f32) -> f32 = std::mem::transmute((*ip).table);
        let value = call(Self::f(Self::word(f, (*ip).b)), Self::f(Self::word(f, (*ip).c)), Self::f(Self::word(f, (*ip).d)));
        Self::set_word(f, (*ip).a, Self::of_float(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_i1(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(i32) -> i32 = std::mem::transmute((*ip).table);
        Self::set_word(f, (*ip).a, Self::of_int(call(Self::word(f, (*ip).b) as i64 as i32)));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_i2(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(i32, i32) -> i32 = std::mem::transmute((*ip).table);
        let value = call(Self::word(f, (*ip).b) as i64 as i32, Self::word(f, (*ip).c) as i64 as i32);
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_i3(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(i32, i32, i32) -> i32 = std::mem::transmute((*ip).table);
        let value = call(
            Self::word(f, (*ip).b) as i64 as i32,
            Self::word(f, (*ip).c) as i64 as i32,
            Self::word(f, (*ip).d) as i64 as i32,
        );
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_l1(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(i64) -> i64 = std::mem::transmute((*ip).table);
        Self::set_word(f, (*ip).a, call(Self::word(f, (*ip).b) as i64) as u64);
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn run_l2(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let call: fn(i64, i64) -> i64 = std::mem::transmute((*ip).table);
        Self::set_word(f, (*ip).a, call(Self::word(f, (*ip).b) as i64, Self::word(f, (*ip).c) as i64) as u64);
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn sign_of_d(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let x = Self::d(Self::word(f, (*ip).b));
        Self::set_word(f, (*ip).a, Self::of_int(if x < 0.0 { -1 } else if x > 0.0 { 1 } else { 0 }));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn sign_of_f(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let x = Self::f(Self::word(f, (*ip).b));
        Self::set_word(f, (*ip).a, Self::of_int(if x < 0.0 { -1 } else if x > 0.0 { 1 } else { 0 }));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn sign_of_l(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let x = Self::word(f, (*ip).b) as i64;
        Self::set_word(f, (*ip).a, Self::of_int(if x < 0 { -1 } else if x > 0 { 1 } else { 0 }));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn floor_to_int_d(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = IntegerConversion::from_real(Self::d(Self::word(f, (*ip).b)).floor()) as i32;
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn floor_to_int_f(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = IntegerConversion::from_real((Self::f(Self::word(f, (*ip).b)) as f64).floor()) as i32;
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn ceil_to_int_f(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = IntegerConversion::from_real((Self::f(Self::word(f, (*ip).b)) as f64).ceil()) as i32;
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn ceil_to_int_d(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = IntegerConversion::from_real(Self::d(Self::word(f, (*ip).b)).ceil()) as i32;
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn round_to_int_d(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        // Math.Round(x, MidpointRounding.AwayFromZero) is Rust's round
        let value = IntegerConversion::from_real(Self::d(Self::word(f, (*ip).b)).round()) as i32;
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn round_to_int_f(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        // Math.Round(x, MidpointRounding.AwayFromZero) is Rust's round
        let value = IntegerConversion::from_real((Self::f(Self::word(f, (*ip).b)) as f64).round()) as i32;
        Self::set_word(f, (*ip).a, Self::of_int(value));
        ip.add(1)
    }

    // Within a millionth of the larger, or eight epsilons (0.00001 each)
    #[inline(never)]
    unsafe fn approximately_f(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        // As the library wrote it: a double literal times a float is a double, so the bound is one
        let (a, b) = (Self::f(Self::word(f, (*ip).b)), Self::f(Self::word(f, (*ip).c)));
        let bound = Self::max_d(0.000001 * Self::max_f(Self::abs_f(a), Self::abs_f(b)) as f64, (0.00001f32 * 8.0f32) as f64);
        Self::set_word(f, (*ip).a, if (Self::abs_f(b - a) as f64) < bound { 1 } else { 0 });
        ip.add(1)
    }

    // Within a billionth of the larger, or 1e-12 near zero
    #[inline(never)]
    unsafe fn approximately_d(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (a, b) = (Self::d(Self::word(f, (*ip).b)), Self::d(Self::word(f, (*ip).c)));
        let bound = (1e-9 * a.abs().max(b.abs())).max(1e-12);
        Self::set_word(f, (*ip).a, if (b - a).abs() < bound { 1 } else { 0 });
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn is_na_n_d(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::set_word(f, (*ip).a, if Self::d(Self::word(f, (*ip).b)).is_nan() { 1 } else { 0 });
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn is_finite_d(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::set_word(f, (*ip).a, if Self::d(Self::word(f, (*ip).b)).is_finite() { 1 } else { 0 });
        ip.add(1)
    }

    // ---- the bodies -----------------------------------------------------------------------------------

    fn log_of_d(x: f64, base: f64) -> f64 {
        x.ln() / base.ln()
    }

    // Told apart by their addresses (math_name), so one copy of each

    #[inline(never)]
    fn sqrt_d(x: f64) -> f64 {
        x.sqrt()
    }

    #[inline(never)]
    fn floor_d(x: f64) -> f64 {
        x.floor()
    }

    #[inline(never)]
    fn ceil_d(x: f64) -> f64 {
        x.ceil()
    }

    #[inline(never)]
    fn trunc_d(x: f64) -> f64 {
        x.trunc()
    }

    // IEEE's: the sign bit cleared, so -0 is 0
    fn abs_d(x: f64) -> f64 {
        x.abs()
    }

    pub(crate) fn min_d(a: f64, b: f64) -> f64 {
        if a < b { a } else { b }
    }

    pub(crate) fn max_d(a: f64, b: f64) -> f64 {
        if a > b { a } else { b }
    }

    pub(crate) fn clamp_d(x: f64, low: f64, high: f64) -> f64 {
        if x < low { low } else if x > high { high } else { x }
    }

    fn clamp01_d(x: f64) -> f64 {
        Self::clamp_d(x, 0.0, 1.0)
    }

    fn round_d(x: f64) -> f64 {
        x.round()
    }

    fn lerp_d(from: f64, to: f64, t: f64) -> f64 {
        from + ((to - from) * Self::clamp01_d(t))
    }

    fn lerp_unclamped_d(from: f64, to: f64, t: f64) -> f64 {
        from + ((to - from) * t)
    }

    fn inverse_lerp_d(from: f64, to: f64, value: f64) -> f64 {
        if from == to { 0.0 } else { Self::clamp01_d((value - from) / (to - from)) }
    }

    fn smooth_step_d(from: f64, to: f64, t: f64) -> f64 {
        let x = Self::clamp01_d(t);
        Self::lerp_unclamped_d(from, to, x * x * (3.0 - (2.0 * x)))
    }

    fn move_towards_d(from: f64, to: f64, max_step: f64) -> f64 {
        let gap = to - from;
        if Self::abs_d(gap) <= max_step {
            to
        } else {
            from + ((if gap < 0.0 { -1.0 } else if gap > 0.0 { 1.0 } else { 0.0 }) * max_step)
        }
    }

    fn repeat_d(x: f64, length: f64) -> f64 {
        if length == 0.0 {
            return 0.0;
        }

        let wrapped = x - ((x / length).floor() * length);
        Self::clamp_d(wrapped, 0.0, length)
    }

    fn ping_pong_d(x: f64, length: f64) -> f64 {
        let wrapped = Self::repeat_d(x, length * 2.0);
        length - Self::abs_d(wrapped - length)
    }

    fn degrees_d(radians: f64) -> f64 {
        radians * 57.29577951308232
    }

    fn radians_d(degrees: f64) -> f64 {
        degrees * 0.017453292519943295
    }

    fn abs_f(x: f32) -> f32 {
        x.abs()
    }

    fn min_f(a: f32, b: f32) -> f32 {
        if a < b { a } else { b }
    }

    fn max_f(a: f32, b: f32) -> f32 {
        if a > b { a } else { b }
    }

    fn clamp_f(x: f32, low: f32, high: f32) -> f32 {
        if x < low { low } else if x > high { high } else { x }
    }

    fn clamp01_f(x: f32) -> f32 {
        Self::clamp_f(x, 0.0, 1.0)
    }

    fn sqrt_f(x: f32) -> f32 {
        (x as f64).sqrt() as f32
    }

    fn sin_f(x: f32) -> f32 {
        (x as f64).sin() as f32
    }

    fn cos_f(x: f32) -> f32 {
        (x as f64).cos() as f32
    }

    fn tan_f(x: f32) -> f32 {
        (x as f64).tan() as f32
    }

    fn floor_f(x: f32) -> f32 {
        (x as f64).floor() as f32
    }

    fn ceil_f(x: f32) -> f32 {
        (x as f64).ceil() as f32
    }

    fn round_f(x: f32) -> f32 {
        (x as f64).round() as f32
    }

    fn pow_f(x: f32, y: f32) -> f32 {
        (x as f64).powf(y as f64) as f32
    }

    fn atan2_f(y: f32, x: f32) -> f32 {
        (y as f64).atan2(x as f64) as f32
    }

    fn lerp_f(from: f32, to: f32, t: f32) -> f32 {
        from + ((to - from) * Self::clamp01_f(t))
    }

    fn lerp_unclamped_f(from: f32, to: f32, t: f32) -> f32 {
        from + ((to - from) * t)
    }

    fn inverse_lerp_f(from: f32, to: f32, value: f32) -> f32 {
        if from == to { 0.0 } else { Self::clamp01_f((value - from) / (to - from)) }
    }

    fn smooth_step_f(from: f32, to: f32, t: f32) -> f32 {
        let x = Self::clamp01_f(t);
        Self::lerp_unclamped_f(from, to, x * x * (3.0 - (2.0 * x)))
    }

    fn move_towards_f(from: f32, to: f32, max_step: f32) -> f32 {
        let gap = to - from;
        if Self::abs_f(gap) <= max_step {
            to
        } else {
            from + ((if gap < 0.0 { -1.0f32 } else if gap > 0.0 { 1.0 } else { 0.0 }) * max_step)
        }
    }

    fn repeat_f(x: f32, length: f32) -> f32 {
        if length == 0.0 {
            return 0.0;
        }

        let wrapped = x - (Self::floor_f(x / length) * length);
        Self::clamp_f(wrapped, 0.0, length)
    }

    fn ping_pong_f(x: f32, length: f32) -> f32 {
        let wrapped = Self::repeat_f(x, length * 2.0);
        length - Self::abs_f(wrapped - length)
    }

    fn degrees_f(radians: f32) -> f32 {
        radians * (57.29577951308232f64 as f32)
    }

    fn radians_f(degrees: f32) -> f32 {
        degrees * (0.017453292519943295f64 as f32)
    }

    fn abs_i(x: i32) -> i32 {
        if x < 0 { x.wrapping_neg() } else { x }
    }

    fn sign_i(x: i32) -> i32 {
        if x < 0 { -1 } else if x > 0 { 1 } else { 0 }
    }

    fn min_i(a: i32, b: i32) -> i32 {
        if a < b { a } else { b }
    }

    fn max_i(a: i32, b: i32) -> i32 {
        if a > b { a } else { b }
    }

    fn clamp_i(x: i32, low: i32, high: i32) -> i32 {
        if x < low { low } else if x > high { high } else { x }
    }

    fn abs_l(x: i64) -> i64 {
        if x < 0 { x.wrapping_neg() } else { x }
    }

    fn min_l(a: i64, b: i64) -> i64 {
        if a < b { a } else { b }
    }

    fn max_l(a: i64, b: i64) -> i64 {
        if a > b { a } else { b }
    }
}

// A handler and the function it calls
#[derive(Clone, Copy)]
pub(crate) struct Native {
    pub handler: Option<ForgeHandler>,
    pub table: *mut i64,
}

impl Native {
    pub fn new(handler: ForgeHandler, table: *mut i64) -> Native {
        Native { handler: Some(handler), table }
    }
}

impl Default for Native {
    fn default() -> Native {
        Native { handler: None, table: std::ptr::null_mut() }
    }
}

/// `Math.IEEERemainder`, as .NET computes it.
fn ieee_remainder(x: f64, y: f64) -> f64 {
    if x.is_nan() {
        return x;
    }

    if y.is_nan() {
        return y;
    }

    let regular_mod = x % y;
    if regular_mod.is_nan() {
        return f64::NAN;
    }

    if regular_mod == 0.0 && x.is_sign_negative() {
        return -0.0;
    }

    let sign = if x < 0.0 { -1.0 } else if x > 0.0 { 1.0 } else { 0.0 };
    let alternative_result = regular_mod - (y.abs() * sign);
    if alternative_result.abs() == regular_mod.abs() {
        let division_result = x / y;
        let rounded_result = division_result.round_ties_even();
        return if rounded_result.abs() > division_result.abs() { alternative_result } else { regular_mod };
    }

    if alternative_result.abs() < regular_mod.abs() { alternative_result } else { regular_mod }
}
