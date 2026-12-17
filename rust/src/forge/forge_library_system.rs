use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use crate::forge::forge_bulk::ForgeBulk;
use crate::forge::forge_event_loop::ForgeEventLoop;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_library::{ForgeHandler, ForgeLibrary};
use crate::forge::forge_strings::ForgeStrings;
use crate::forge::forge_sorting::ForgeSorting;
use crate::forge::forge_style_changes::ForgeStyleChanges;
use crate::forge::sweeper::Sweeper;
use crate::forge::forge_types::ForgeTypes;
use crate::runtime::runtime_layout::RuntimeLayout;

// Where a generator's `state` sits, by its class (a class extending Random has its own layout)
static STATE_SLOTS: LazyLock<Mutex<HashMap<i32, i32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// System's externs: `Guid`, `Random`, `Platform`, and the runtime's own (a style's sameness, the
/// event loop's wake).
impl ForgeLibrary {
    // ---- Random ---------------------------------------------------------------------------------------
    //
    // splitmix64, its state the script object's own `state` field: a seed gives the same sequence it always did,
    // two generators never interfere, and nothing has to be freed. B is the generator.

    const GAMMA: i64 = 0x9E3779B97F4A7C15u64 as i64;
    const TWO_TO_MINUS53: f64 = 0.00000000000000011102230246251565;
    const TAU: f64 = std::f64::consts::TAU;

    pub(crate) fn system_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.Guid.text" => Self::guid_text,
            "System.Guid.randomHigh" => Self::guid_random_high,
            "System.Guid.randomLow" => Self::guid_random_low,
            "System.Guid.timeHigh" => Self::guid_time_high,

            "System.Random.nextLong" => Self::random_next_long,
            "System.Random.nextInt" => Self::random_next_int,
            "System.Random.nextDouble" => Self::random_next_double,
            "System.Random.value" => Self::random_value,
            "System.Random.nextBool" => Self::random_next_bool,
            "System.Random.nextByte" => Self::random_next_byte,
            "System.Random.range(ii)i" => Self::random_range_int,
            "System.Random.range(ll)l" => Self::random_range_long,
            "System.Random.range(ff)f" => Self::random_range_float,
            "System.Random.range(dd)d" => Self::random_range_double,
            "System.Random.chance" => Self::random_chance,
            "System.Random.gaussian" => Self::random_gaussian,
            "System.Random.nextChar" => Self::random_next_char,
            "System.Random.nextString" => Self::random_next_string,
            "System.Random.fill" => Self::random_fill,

            "System.Platform.unixMilliseconds" => Self::platform_unix_milliseconds,
            "System.Arrays.sortItems" | "System.Collections.Sorting.sortItems" => ForgeSorting::sort_items,
            "System.Collections.Copying.copyItems" => ForgeBulk::copy_items,
            "System.Collections.Sorting.orderOf" => ForgeSorting::order_of,
            "System.Platform.randomBits" => Self::platform_random_bits,
            "React.Commit.sameValues" => ForgeJSONObjects::same,
            "React.Commit.changes" => ForgeStyleChanges::changes,
            "React.Commit.bitsOf" => Self::shared_bits,
            "System.EventLoop.wake" => ForgeEventLoop::wake,
            "System.Multicasts.targetOf" => Self::multicast_target_of,
            _ => return None,
        };
        Some(handler)
    }

    // ---- Guid -----------------------------------------------------------------------------------------

    // 8-4-4-4-12 lowercase hex of the two halves, most significant digit first
    // ---- Multicast -------------------------------------------------------------------------------------
    //
    // What a function was made on (a delegate block's [1]: the object of `hud.onHp`, a closure's captures, a joined
    // function's Multicast), null for anything else. B is the function.
    #[inline(never)]
    unsafe fn multicast_target_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = Self::word(f, (*ip).b) as *mut u64;
        let target = if !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_DELEGATE { *value.add(1) } else { 0 };
        *f.offset((*ip).a as isize) = target;
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn guid_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let high = format!("{:016x}", Self::word(f, (*ip).b));
        let low = format!("{:016x}", Self::word(f, (*ip).c));
        Self::answer_str(ip, f, &format!("{}-{}-{}-{}-{}", &high[..8], &high[8..12], &high[12..], &low[..4], &low[4..]))
    }

    // Sixty-four of the platform's cryptographic random bits
    pub(crate) fn secure_long() -> i64 {
        os_random_bits() as i64
    }

    // Random, its version in bits 12..15
    #[inline(never)]
    unsafe fn guid_random_high(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, (Self::secure_long() & !(0xFi64 << 12)) | (((Self::word(f, (*ip).b) as i64) & 0xF) << 12))
    }

    // Random, its top two bits RFC 9562's variant, 10
    #[inline(never)]
    unsafe fn guid_random_low(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, (Self::secure_long() & 0x3FFFFFFFFFFFFFFF) | (0x8000000000000000u64 as i64))
    }

    // 48 bits of Unix milliseconds, version 7, then 12 random bits
    #[inline(never)]
    unsafe fn guid_time_high(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, (unix_milliseconds() << 16) | 0x7000 | (Self::secure_long() & 0xFFF))
    }

    unsafe fn state(generator: *mut u64) -> *mut i64 {
        let id = (*generator & 0xFFFFFFFF) as i32;
        let slot = {
            let mut slots = STATE_SLOTS.lock().unwrap();
            *slots.entry(id).or_insert_with(|| {
                let r#type = ForgeTypes::type_of(id);
                let found = r#type.lookup("state");
                let field = found[0].as_field().expect("Random's state is a field").clone();
                RuntimeLayout::word_of(Some(&r#type), &field)
            })
        };
        generator.add(slot as usize) as *mut i64
    }

    // SplitMix64's finaliser: the state's bits avalanched
    fn mixed(state: i64) -> i64 {
        let mut z = state as u64;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        (z ^ (z >> 31)) as i64
    }

    // 64 fresh bits: the state advanced by the constant, then mixed (seed 0 gives 0xe220a8397b1dcdaf first, as
    // splitmix64 does everywhere)
    unsafe fn next(state: *mut i64) -> i64 {
        *state = (*state).wrapping_add(Self::GAMMA);
        Self::mixed(*state)
    }

    // [0, 1): the top 53 bits, every bit a double holds
    unsafe fn next_double(state: *mut i64) -> f64 {
        (((Self::next(state) as u64) >> 11) as i64) as f64 * Self::TWO_TO_MINUS53
    }

    // [min, max): an empty or backwards range is min. The span in long, so a range wider than an int holds (the whole
    // of int's) spreads over all of it
    unsafe fn range_int(state: *mut i64, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }

        let span = max as i64 - min as i64;
        (min as i64 + ((Self::next(state) & i64::MAX) % span)) as i32
    }

    // [min, max) of longs; a range wider than a long holds is taken as the unsigned span it is
    unsafe fn range_long(state: *mut i64, min: i64, max: i64) -> i64 {
        if max <= min {
            return min;
        }

        let span = max.wrapping_sub(min);
        if span > 0 {
            min + ((Self::next(state) & i64::MAX) % span)
        } else {
            min.wrapping_add(((Self::next(state) as u64) % (span as u64)) as i64)
        }
    }

    // The generator's state, or null for no generator
    unsafe fn state_of(f: *mut u64, word: i32) -> *mut i64 {
        let generator = Self::r#ref(f, word);
        if generator.is_null() {
            std::ptr::null_mut()
        } else {
            Self::state(generator)
        }
    }

    #[inline(never)]
    unsafe fn random_next_long(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() { Self::no_object(ip, f) } else { Self::answer_long(ip, f, Self::next(state)) }
    }

    // The whole 32-bit range, negatives included
    #[inline(never)]
    unsafe fn random_next_int(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() { Self::no_object(ip, f) } else { Self::answer_long(ip, f, Self::next(state) as i32 as i64) }
    }

    #[inline(never)]
    unsafe fn random_next_double(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() { Self::no_object(ip, f) } else { Self::answer_double(ip, f, Self::next_double(state)) }
    }

    #[inline(never)]
    unsafe fn random_value(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() { Self::no_object(ip, f) } else { Self::answer_float(ip, f, Self::next_double(state) as f32) }
    }

    #[inline(never)]
    unsafe fn random_next_bool(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() { Self::no_object(ip, f) } else { Self::answer_bool(ip, f, (Self::next(state) & 1) == 1) }
    }

    #[inline(never)]
    unsafe fn random_next_byte(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() { Self::no_object(ip, f) } else { Self::answer_long(ip, f, Self::next(state) & 255) }
    }

    #[inline(never)]
    unsafe fn random_range_int(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        let min = Self::word(f, (*ip).c) as i64 as i32;
        let max = Self::word(f, (*ip).d) as i64 as i32;
        Self::answer_long(ip, f, Self::range_int(state, min, max) as i64)
    }

    #[inline(never)]
    unsafe fn random_range_long(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        Self::answer_long(ip, f, Self::range_long(state, Self::word(f, (*ip).c) as i64, Self::word(f, (*ip).d) as i64))
    }

    // [min, max]: the upper bound included, as a float range's is
    #[inline(never)]
    unsafe fn random_range_float(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        let (min, max) = (Self::single(f, (*ip).c), Self::single(f, (*ip).d));
        Self::answer_float(ip, f, min + ((Self::next_double(state) as f32) * (max - min)))
    }

    #[inline(never)]
    unsafe fn random_range_double(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        let (min, max) = (Self::real(f, (*ip).c), Self::real(f, (*ip).d));
        Self::answer_double(ip, f, min + (Self::next_double(state) * (max - min)))
    }

    // True this often: chance(0) never, chance(1) always
    #[inline(never)]
    unsafe fn random_chance(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            Self::no_object(ip, f)
        } else {
            Self::answer_bool(ip, f, Self::next_double(state) < Self::single(f, (*ip).c) as f64)
        }
    }

    // Bell-shaped: Box-Muller, one of the two it makes kept
    #[inline(never)]
    unsafe fn random_gaussian(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        let (mean, deviation) = (Self::single(f, (*ip).c), Self::single(f, (*ip).d));
        let u = 1.0 - Self::next_double(state);
        let v = Self::next_double(state);
        let radius = (-2.0 * u.ln()).sqrt();
        Self::answer_float(ip, f, mean + (deviation * ((radius * (v * Self::TAU).cos()) as f32)))
    }

    // One of the alphabet's code points; a space when there are none
    unsafe fn next_char(state: *mut i64, alphabet: &[i32]) -> i32 {
        if alphabet.is_empty() {
            ' ' as i32
        } else {
            alphabet[Self::range_int(state, 0, alphabet.len() as i32) as usize]
        }
    }

    #[inline(never)]
    unsafe fn random_next_char(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        let alphabet = Self::code_points(ForgeStrings::span(Self::r#ref(f, (*ip).c)));
        Self::answer_long(ip, f, Self::next_char(state, &alphabet) as i64)
    }

    #[inline(never)]
    unsafe fn random_next_string(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        let length = Self::word(f, (*ip).c) as i64;
        let alphabet = Self::code_points(ForgeStrings::span(Self::r#ref(f, (*ip).d)));
        let mut made = Vec::new();
        let mut i = 0i64;
        while i < length {
            made.push(Self::next_char(state, &alphabet));
            i += 1;
        }

        Self::answer_text(ip, f, &Self::text_of(&made))
    }

    // A whole buffer in one call: eight bytes from each of the generator's numbers, low byte first, so the sequence
    // goes on from where the buffer left it
    #[inline(never)]
    unsafe fn random_fill(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let state = Self::state_of(f, (*ip).b);
        if state.is_null() {
            return Self::no_object(ip, f);
        }

        let buffer = Self::r#ref(f, (*ip).c);
        if !buffer.is_null() {
            let bytes = std::slice::from_raw_parts_mut(buffer.add(2) as *mut u8, *buffer.add(1) as i32 as usize);
            let mut i = 0;
            while i < bytes.len() {
                let bits = Self::next(state) as u64;
                let mut k = 0;
                while k < 8 && i + k < bytes.len() {
                    bytes[i + k] = (bits >> (8 * k)) as u8;
                    k += 1;
                }

                i += 8;
            }
        }

        ip.add(1)
    }

    // ---- Platform -------------------------------------------------------------------------------------

    #[inline(never)]
    unsafe fn platform_unix_milliseconds(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, unix_milliseconds())
    }

    // A seed, not a sequence
    #[inline(never)]
    unsafe fn platform_random_bits(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        // Random.Shared.NextInt64(): [0, long.MaxValue)
        Self::answer_long(ip, f, ((os_random_bits() >> 1) % (i64::MAX as u64)) as i64)
    }
}

/// `DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()`.
pub(crate) fn unix_milliseconds() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(since) => since.as_millis() as i64,
        Err(before) => -(before.duration().as_millis() as i64),
    }
}

/// Sixty-four random bits from what std has of the platform's randomness: the per-process random keys of
/// `RandomState` (seeded from the OS), over a counter and the clock. Unpredictable, but not a vetted CSPRNG as .NET's
/// `RandomNumberGenerator` is (that needs a crate such as `getrandom`).
pub(crate) fn os_random_bits() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    let mut hasher = KEYS.build_hasher();
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    hasher.write_u128(now);
    // A fresh RandomState's keys too (each one draws new keys per thread, incremented)
    let mut second = RandomState::new().build_hasher();
    second.write_u64(hasher.finish());
    second.finish()
}
