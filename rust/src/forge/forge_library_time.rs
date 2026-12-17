use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{to_host, ForgeHandler, ForgeLibrary};
use crate::forge::forge_strings::ForgeStrings;

// A language's calendar names and formats, ICU's; one it does not know, or none, is the invariant English
static CULTURES: LazyLock<Mutex<HashMap<String, Arc<CultureInfo>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// DateTime's externs: the calendar, as milliseconds since 1970-01-01 UTC, for any year (proleptic Gregorian).
impl ForgeLibrary {
    const MILLIS_A_DAY: i64 = 86400000;

    /// What `DateTime.parsedMillis` answers for text that is not an ISO-8601 instant.
    pub const NOT_A_DATE: i64 = i64::MIN;

    pub(crate) fn time_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.DateTime.daysFromCivil" => Self::date_days_from_civil,
            "System.DateTime.yearOf" => Self::date_year_of,
            "System.DateTime.monthOf" => Self::date_month_of,
            "System.DateTime.dayOf" => Self::date_day_of,
            "System.DateTime.hourOf" => Self::date_hour_of,
            "System.DateTime.minuteOf" => Self::date_minute_of,
            "System.DateTime.secondOf" => Self::date_second_of,
            "System.DateTime.millisecondOf" => Self::date_millisecond_of,
            "System.DateTime.dayOfWeekOf" => Self::date_day_of_week_of,
            "System.DateTime.dayOfYearOf" => Self::date_day_of_year_of,
            "System.DateTime.isLeapYear" => Self::date_is_leap_year,
            "System.DateTime.daysInMonth" => Self::date_days_in_month,
            "System.DateTime.monthsAdded" => Self::date_months_added,
            "System.DateTime.dayStart" => Self::date_day_start,
            "System.DateTime.monthStart" => Self::date_month_start,
            "System.DateTime.monthEnd" => Self::date_month_end,
            "System.DateTime.iso" => Self::date_iso,
            "System.DateTime.formatted" => Self::date_formatted,
            "System.DateTime.dayNameOf" => Self::date_day_name_of,
            "System.DateTime.monthNameOf" => Self::date_month_name_of,
            "System.DateTime.parsedMillis" => Self::date_parsed_millis,
            _ => return None,
        };
        Some(handler)
    }

    unsafe fn culture(f: *mut u64, word: i32) -> Arc<CultureInfo> {
        let language = to_host(ForgeStrings::span(Self::r#ref(f, word)));
        if language.is_empty() {
            return CultureInfo::invariant_culture();
        }

        // Ordinal, ignoring case, as the C# dictionary's comparer
        let key = language.to_lowercase();
        CULTURES.lock().unwrap().entry(key).or_insert_with(|| CultureInfo::get_culture_info(&language)).clone()
    }

    fn day_name(millis: i64, culture: &CultureInfo, brief: bool) -> String {
        let day = Self::part(Self::days_of(millis) + 4, 7) as usize;
        if brief { culture.abbreviated_day_names[day].to_string() } else { culture.day_names[day].to_string() }
    }

    fn month_name(millis: i64, culture: &CultureInfo, brief: bool) -> String {
        let month = (Self::civil(Self::days_of(millis)).1 - 1) as usize;
        if brief { culture.abbreviated_month_names[month].to_string() } else { culture.month_names[month].to_string() }
    }

    // Floor division, not truncation: a negative instant is before the epoch, and truncating puts it in the wrong day
    pub(crate) fn floor_div(value: i64, by: i64) -> i64 {
        let quotient = value.wrapping_div(by);
        if value.wrapping_rem(by) != 0 && value < 0 { quotient - 1 } else { quotient }
    }

    // A floored remainder: 1969 is not "minus four o'clock"
    pub(crate) fn part(value: i64, by: i64) -> i32 {
        (((value.wrapping_rem(by)) + by) % by) as i32
    }

    fn days_of(millis: i64) -> i64 {
        Self::floor_div(millis, Self::MILLIS_A_DAY)
    }

    // Days from 1970-01-01 to a civil date. The shifted-year algorithm: the year starts in March, so the leap day lands
    // at the end of it and the month lengths are a formula
    pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
        let y = if month <= 2 { year - 1 } else { year };
        let era = Self::floor_div(y, 400);
        let year_of_era = y - (era * 400);
        let shifted = if month > 2 { month - 3 } else { month + 9 };
        let day_of_year = (((153 * shifted) + 2) / 5) + day - 1;
        let day_of_era = (year_of_era * 365) + (year_of_era / 4) - (year_of_era / 100) + day_of_year;
        (era * 146097) + day_of_era - 719468
    }

    // And back: the year, the month and the day of a day number
    pub(crate) fn civil(days: i64) -> (i64, i64, i64) {
        let z = days + 719468;
        let era = Self::floor_div(z, 146097);
        let day_of_era = z - (era * 146097);
        let year_of_era = (day_of_era - (day_of_era / 1460) + (day_of_era / 36524) - (day_of_era / 146096)) / 365;
        let year = year_of_era + (era * 400);
        let day_of_year = day_of_era - ((365 * year_of_era) + (year_of_era / 4) - (year_of_era / 100));
        let shifted = ((5 * day_of_year) + 2) / 153;
        let day = day_of_year - (((153 * shifted) + 2) / 5) + 1;
        let month = if shifted >= 10 { shifted - 9 } else { shifted + 3 };
        (if month <= 2 { year + 1 } else { year }, month, day)
    }

    // A month or a day out of its range carried over: month 13 is January of the next
    // year, month 0 December of the one before, day 0 the last day of the month before, day 32 of January the 1st of
    // February
    fn carried_days(year: i64, month: i64, day: i64) -> i64 {
        let years = Self::floor_div(month - 1, 12);
        Self::days_from_civil(year + years, month - (years * 12), 1) + day - 1
    }

    fn millis_of(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> i64 {
        ((((((Self::days_from_civil(year, month, day) * 24) + hour) * 60) + minute) * 60) + second) * 1000
    }

    pub(crate) fn is_leap(year: i64) -> bool {
        year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
    }

    pub(crate) fn days_in(year: i64, month: i64) -> i32 {
        if month == 2 {
            if Self::is_leap(year) { 29 } else { 28 }
        } else if matches!(month, 4 | 6 | 9 | 11) {
            30
        } else {
            31
        }
    }

    // A year in at least four digits, a sign before one before year 0 (ISO-8601's: year 0 is 1 BC, -0001 is 2 BC)
    fn year_text(year: i64) -> String {
        if year < 0 { "-".to_string() + &Self::digits(-year, 4) } else { Self::digits(year, 4) }
    }

    fn hour(millis: i64) -> i32 {
        Self::part(Self::floor_div(millis, 3600000), 24)
    }

    fn minute(millis: i64) -> i32 {
        Self::part(Self::floor_div(millis, 60000), 60)
    }

    fn second(millis: i64) -> i32 {
        Self::part(Self::floor_div(millis, 1000), 60)
    }

    #[inline(never)]
    unsafe fn date_days_from_civil(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let year = Self::word(f, (*ip).b) as i64 as i32 as i64;
        let month = Self::word(f, (*ip).c) as i64 as i32 as i64;
        let day = Self::word(f, (*ip).d) as i64 as i32 as i64;
        Self::answer_long(ip, f, Self::carried_days(year, month, day))
    }

    #[inline(never)]
    unsafe fn date_year_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::civil(Self::days_of(Self::word(f, (*ip).b) as i64)).0 as i32 as i64)
    }

    #[inline(never)]
    unsafe fn date_month_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::civil(Self::days_of(Self::word(f, (*ip).b) as i64)).1 as i32 as i64)
    }

    #[inline(never)]
    unsafe fn date_day_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::civil(Self::days_of(Self::word(f, (*ip).b) as i64)).2 as i32 as i64)
    }

    #[inline(never)]
    unsafe fn date_hour_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::hour(Self::word(f, (*ip).b) as i64) as i64)
    }

    #[inline(never)]
    unsafe fn date_minute_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::minute(Self::word(f, (*ip).b) as i64) as i64)
    }

    #[inline(never)]
    unsafe fn date_second_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::second(Self::word(f, (*ip).b) as i64) as i64)
    }

    #[inline(never)]
    unsafe fn date_millisecond_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::part(Self::word(f, (*ip).b) as i64, 1000) as i64)
    }

    // 0 is Sunday (1970-01-01 was a Thursday)
    #[inline(never)]
    unsafe fn date_day_of_week_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::part(Self::days_of(Self::word(f, (*ip).b) as i64) + 4, 7) as i64)
    }

    #[inline(never)]
    unsafe fn date_day_of_year_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let days = Self::days_of(Self::word(f, (*ip).b) as i64);
        let first = Self::days_from_civil(Self::civil(days).0, 1, 1);
        Self::answer_long(ip, f, (days - first) as i32 as i64 + 1)
    }

    #[inline(never)]
    unsafe fn date_is_leap_year(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_bool(ip, f, Self::is_leap(Self::word(f, (*ip).b) as i64 as i32 as i64))
    }

    // A month out of its range carried over into the year, as fromParts carries it
    #[inline(never)]
    unsafe fn date_days_in_month(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let year = Self::word(f, (*ip).b) as i64 as i32 as i64;
        let month = Self::word(f, (*ip).c) as i64 as i32 as i64;
        let years = Self::floor_div(month - 1, 12);
        Self::answer_long(ip, f, Self::days_in(year + years, month - (years * 12)) as i64)
    }

    // A month later is not thirty days later: the 31st of January plus a month is the last day of February
    #[inline(never)]
    unsafe fn date_months_added(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let millis = Self::word(f, (*ip).b) as i64;
        let (year, month, day) = Self::civil(Self::days_of(millis));
        let total = ((year * 12) + month - 1 + (Self::word(f, (*ip).c) as i64 as i32 as i64)) as i32 as i64;
        let moved_year = Self::floor_div(total, 12);
        let moved_month = total - (moved_year * 12) + 1;
        let moved_day = day.min(Self::days_in(moved_year, moved_month) as i64);
        let moved = Self::millis_of(
            moved_year,
            moved_month,
            moved_day,
            Self::hour(millis) as i64,
            Self::minute(millis) as i64,
            Self::second(millis) as i64,
        );
        Self::answer_long(ip, f, moved + Self::part(millis, 1000) as i64)
    }

    #[inline(never)]
    unsafe fn date_day_start(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_long(ip, f, Self::days_of(Self::word(f, (*ip).b) as i64) * Self::MILLIS_A_DAY)
    }

    #[inline(never)]
    unsafe fn date_month_start(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (year, month, _) = Self::civil(Self::days_of(Self::word(f, (*ip).b) as i64));
        Self::answer_long(ip, f, Self::millis_of(year, month, 1, 0, 0, 0))
    }

    #[inline(never)]
    unsafe fn date_month_end(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (year, month, _) = Self::civil(Self::days_of(Self::word(f, (*ip).b) as i64));
        Self::answer_long(ip, f, Self::millis_of(year, month, Self::days_in(year, month) as i64, 23, 59, 59))
    }

    fn digits(value: i64, width: usize) -> String {
        format!("{:0>width$}", value, width = width)
    }

    // ISO-8601, which sorts as text in the order it sorts as time
    #[inline(never)]
    unsafe fn date_iso(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let millis = Self::word(f, (*ip).b) as i64;
        let (year, month, day) = Self::civil(Self::days_of(millis));
        let text = format!(
            "{}-{}-{}T{}:{}:{}Z",
            Self::year_text(year),
            Self::digits(month, 2),
            Self::digits(day, 2),
            Self::digits(Self::hour(millis) as i64, 2),
            Self::digits(Self::minute(millis) as i64, 2),
            Self::digits(Self::second(millis) as i64, 2)
        );
        Self::answer_str(ip, f, &text)
    }

    // The date format, in the language's names and separators: `dddd, d MMMM yyyy`, `ddd`, `MMM`, `HH:mm`, `tt`, or
    // a standard one (`D`, `t`...). An instant outside the years 1 to 9999, where the host has no date, is written by
    // the library's own subset (yyyy MMMM MMM dddd ddd MM dd HH mm ss) in the same names.
    #[inline(never)]
    unsafe fn date_formatted(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let millis = Self::word(f, (*ip).b) as i64;
        let pattern: Vec<u16> = ForgeStrings::span(Self::r#ref(f, (*ip).c)).to_vec();
        let culture = Self::culture(f, (*ip).d);
        if (-62135596800000..=253402300799999).contains(&millis) {
            return match date_time_to_string(millis, &to_host(&pattern), &culture) {
                Ok(text) => Self::answer_str(ip, f, &text),
                Err(()) => ForgeExceptions::raise(
                    ip,
                    f,
                    "System.FormatException",
                    &format!("'{}' is not a date format", to_host(&pattern)),
                ),
            };
        }

        let (year, month, day) = Self::civil(Self::days_of(millis));
        let mut text: Vec<u16> = Vec::new();
        let push = |text: &mut Vec<u16>, s: &str| text.extend(s.encode_utf16());
        let starts = |i: usize, with: &str| -> bool {
            let w: Vec<u16> = with.encode_utf16().collect();
            i + w.len() <= pattern.len() && pattern[i..i + w.len()] == w[..]
        };
        let mut i = 0;
        while i < pattern.len() {
            if starts(i, "yyyy") { push(&mut text, &Self::year_text(year)); i += 4; }
            else if starts(i, "MMMM") { push(&mut text, &Self::month_name(millis, &culture, false)); i += 4; }
            else if starts(i, "MMM") { push(&mut text, &Self::month_name(millis, &culture, true)); i += 3; }
            else if starts(i, "dddd") { push(&mut text, &Self::day_name(millis, &culture, false)); i += 4; }
            else if starts(i, "ddd") { push(&mut text, &Self::day_name(millis, &culture, true)); i += 3; }
            else if starts(i, "MM") { push(&mut text, &Self::digits(month, 2)); i += 2; }
            else if starts(i, "dd") { push(&mut text, &Self::digits(day, 2)); i += 2; }
            else if starts(i, "HH") { push(&mut text, &Self::digits(Self::hour(millis) as i64, 2)); i += 2; }
            else if starts(i, "mm") { push(&mut text, &Self::digits(Self::minute(millis) as i64, 2)); i += 2; }
            else if starts(i, "ss") { push(&mut text, &Self::digits(Self::second(millis) as i64, 2)); i += 2; }
            else if pattern[i] == 'd' as u16 { push(&mut text, &Self::digits(day, 1)); i += 1; }
            else if pattern[i] == 'M' as u16 { push(&mut text, &Self::digits(month, 1)); i += 1; }
            else if pattern[i] == 'H' as u16 { push(&mut text, &Self::digits(Self::hour(millis) as i64, 1)); i += 1; }
            else if pattern[i] == 'm' as u16 { push(&mut text, &Self::digits(Self::minute(millis) as i64, 1)); i += 1; }
            else if pattern[i] == 's' as u16 { push(&mut text, &Self::digits(Self::second(millis) as i64, 1)); i += 1; }
            else { text.push(pattern[i]); i += 1; }
        }

        Self::answer_text(ip, f, &text)
    }

    // In the language's names; `short` the abbreviated one ("Mon", "Jan")
    #[inline(never)]
    unsafe fn date_day_name_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let culture = Self::culture(f, (*ip).c);
        let name = Self::day_name(Self::word(f, (*ip).b) as i64, &culture, Self::word(f, (*ip).d) != 0);
        Self::answer_str(ip, f, &name)
    }

    #[inline(never)]
    unsafe fn date_month_name_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let culture = Self::culture(f, (*ip).c);
        let name = Self::month_name(Self::word(f, (*ip).b) as i64, &culture, Self::word(f, (*ip).d) != 0);
        Self::answer_str(ip, f, &name)
    }

    // ISO-8601, UTC unless an offset says otherwise: `yyyy-MM-dd`, then (after `T` or a space) `HH:mm`, `:ss`, `.fff`
    // (milliseconds; finer digits read and dropped), and `Z` or an offset (`+02:00`, `-0530`, `+01`). Every part
    // digits only and in its range, the day one its month has; anything else, or anything after, is not a date
    #[inline(never)]
    unsafe fn date_parsed_millis(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        Self::answer_long(ip, f, if text.is_null() { Self::NOT_A_DATE } else { Self::parsed_millis(ForgeStrings::span(text)) })
    }

    pub(crate) fn parsed_millis(text: &[u16]) -> i64 {
        let mut at = 0usize;
        let (mut year, mut month, mut day) = (0i64, 0i64, 0i64);
        if !Self::take_digits(text, &mut at, 4, &mut year)
            || !Self::take(text, &mut at, '-')
            || !Self::take_digits(text, &mut at, 2, &mut month)
            || !Self::take(text, &mut at, '-')
            || !Self::take_digits(text, &mut at, 2, &mut day)
            || !(1..=12).contains(&month)
            || day < 1
            || day > Self::days_in(year, month) as i64
        {
            return Self::NOT_A_DATE;
        }

        let (mut hour, mut minute, mut second, mut millis, mut offset) = (0i64, 0i64, 0i64, 0i64, 0i64);
        if at < text.len() && (text[at] == 'T' as u16 || text[at] == ' ' as u16) {
            at += 1;
            if !Self::take_digits(text, &mut at, 2, &mut hour)
                || !Self::take(text, &mut at, ':')
                || !Self::take_digits(text, &mut at, 2, &mut minute)
                || (Self::take(text, &mut at, ':') && !Self::take_digits(text, &mut at, 2, &mut second))
            {
                return Self::NOT_A_DATE;
            }

            if Self::take(text, &mut at, '.') {
                let first = at;
                let mut scale = 100i64;
                while at < text.len() && (b'0' as u16..=b'9' as u16).contains(&text[at]) {
                    millis += (text[at] - b'0' as u16) as i64 * scale;
                    at += 1;
                    scale /= 10;
                }

                if at == first {
                    return Self::NOT_A_DATE;
                }
            }

            if hour > 23 || minute > 59 || second > 59 {
                return Self::NOT_A_DATE;
            }

            if at < text.len() && (text[at] == '+' as u16 || text[at] == '-' as u16) {
                let sign = if text[at] == '-' as u16 { -1 } else { 1 };
                at += 1;
                let mut offset_minutes = 0i64;
                let mut offset_hours = 0i64;
                if !Self::take_digits(text, &mut at, 2, &mut offset_hours)
                    || (if Self::take(text, &mut at, ':') {
                        !Self::take_digits(text, &mut at, 2, &mut offset_minutes)
                    } else {
                        at < text.len() && !Self::take_digits(text, &mut at, 2, &mut offset_minutes)
                    })
                    || offset_hours > 23
                    || offset_minutes > 59
                {
                    return Self::NOT_A_DATE;
                }

                offset = sign * ((offset_hours * 60) + offset_minutes) * 60000;
            } else {
                Self::take(text, &mut at, 'Z');
            }
        }

        if at != text.len() {
            Self::NOT_A_DATE
        } else {
            Self::millis_of(year, month, day, hour, minute, second) + millis - offset
        }
    }

    // `count` digits at `at`, as a number, and past them
    fn take_digits(text: &[u16], at: &mut usize, count: usize, value: &mut i64) -> bool {
        *value = 0;
        if *at + count > text.len() {
            return false;
        }

        for i in 0..count {
            let c = text[*at + i];
            if c < b'0' as u16 || c > b'9' as u16 {
                return false;
            }

            *value = (*value * 10) + (c - b'0' as u16) as i64;
        }

        *at += count;
        true
    }

    fn take(text: &[u16], at: &mut usize, c: char) -> bool {
        if *at < text.len() && text[*at] == c as u16 {
            *at += 1;
            return true;
        }

        false
    }
}

// ---- .NET's CultureInfo and DateTime.ToString, as far as std reaches ------------------------------------------------

/// A culture's calendar names (`CultureInfo.DateTimeFormat`): only the invariant one's are here, as std has no ICU/CLDR
/// data; a language it does not have is the invariant English, as the C# answers one ICU does not know.
pub(crate) struct CultureInfo {
    pub day_names: [&'static str; 7],
    pub abbreviated_day_names: [&'static str; 7],
    pub month_names: [&'static str; 12],
    pub abbreviated_month_names: [&'static str; 12],
    pub am_designator: &'static str,
    pub pm_designator: &'static str,

    /// The standard patterns: `D`, `d`, `t`, `T`, `M`, `Y`.
    pub long_date: &'static str,
    pub short_date: &'static str,
    pub short_time: &'static str,
    pub long_time: &'static str,
    pub month_day: &'static str,
    pub year_month: &'static str,
}

impl CultureInfo {
    pub fn invariant_culture() -> Arc<CultureInfo> {
        static INVARIANT: LazyLock<Arc<CultureInfo>> = LazyLock::new(|| {
            Arc::new(CultureInfo {
                day_names: ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
                abbreviated_day_names: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
                month_names: [
                    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
                    "November", "December",
                ],
                abbreviated_month_names: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
                am_designator: "AM",
                pm_designator: "PM",
                long_date: "dddd, dd MMMM yyyy",
                short_date: "MM/dd/yyyy",
                short_time: "HH:mm",
                long_time: "HH:mm:ss",
                month_day: "MMMM dd",
                year_month: "yyyy MMMM",
            })
        });
        INVARIANT.clone()
    }

    /// A culture by its name (`en`, `en-GB`, `fr-FR`...). std has no ICU data, so the names and patterns of the
    /// languages a game most likely asks for are kept here as .NET's ICU gives them; any other is the invariant one,
    /// as the C# answers a culture ICU does not know.
    pub fn get_culture_info(name: &str) -> Arc<CultureInfo> {
        let lower = name.to_ascii_lowercase().replace('_', "-");
        let language = lower.split('-').next().unwrap_or("").to_string();
        let english = |long_date, short_date, short_time, long_time, month_day, am, pm| CultureInfo {
            day_names: ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
            abbreviated_day_names: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
            month_names: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
            abbreviated_month_names: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
            am_designator: am,
            pm_designator: pm,
            long_date,
            short_date,
            short_time,
            long_time,
            month_day,
            year_month: "MMMM yyyy",
        };
        let culture = match (language.as_str(), lower.as_str()) {
            (_, "en-gb") | (_, "en-ie") | (_, "en-au") | (_, "en-nz") => english("dddd d MMMM yyyy", "dd/MM/yyyy", "HH:mm", "HH:mm:ss", "d MMMM", "am", "pm"),
            ("en", _) => english("dddd, MMMM d, yyyy", "M/d/yyyy", "h:mm tt", "h:mm:ss tt", "MMMM d", "AM", "PM"),
            ("fr", _) => CultureInfo {
                day_names: ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"],
                abbreviated_day_names: ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."],
                month_names: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
                abbreviated_month_names: ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
                am_designator: "AM",
                pm_designator: "PM",
                long_date: "dddd d MMMM yyyy",
                short_date: "dd/MM/yyyy",
                short_time: "HH:mm",
                long_time: "HH:mm:ss",
                month_day: "d MMMM",
                year_month: "MMMM yyyy",
            },
            ("de", _) => CultureInfo {
                day_names: ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
                abbreviated_day_names: ["So.", "Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa."],
                month_names: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
                abbreviated_month_names: ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."],
                am_designator: "AM",
                pm_designator: "PM",
                long_date: "dddd, d. MMMM yyyy",
                short_date: "dd.MM.yyyy",
                short_time: "HH:mm",
                long_time: "HH:mm:ss",
                month_day: "d. MMMM",
                year_month: "MMMM yyyy",
            },
            ("ro", _) => CultureInfo {
                day_names: ["duminică", "luni", "marți", "miercuri", "joi", "vineri", "sâmbătă"],
                abbreviated_day_names: ["dum.", "lun.", "mar.", "mie.", "joi", "vin.", "sâm."],
                month_names: ["ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august", "septembrie", "octombrie", "noiembrie", "decembrie"],
                abbreviated_month_names: ["ian.", "feb.", "mar.", "apr.", "mai", "iun.", "iul.", "aug.", "sept.", "oct.", "nov.", "dec."],
                am_designator: "a.m.",
                pm_designator: "p.m.",
                long_date: "dddd, d MMMM yyyy",
                short_date: "dd.MM.yyyy",
                short_time: "HH:mm",
                long_time: "HH:mm:ss",
                month_day: "d MMMM",
                year_month: "MMMM yyyy",
            },
            ("es", _) => CultureInfo {
                day_names: ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"],
                abbreviated_day_names: ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"],
                month_names: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
                abbreviated_month_names: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
                am_designator: "a. m.",
                pm_designator: "p. m.",
                long_date: "dddd, d 'de' MMMM 'de' yyyy",
                short_date: "d/M/yyyy",
                short_time: "H:mm",
                long_time: "H:mm:ss",
                month_day: "d 'de' MMMM",
                year_month: "MMMM 'de' yyyy",
            },
            ("it", _) => CultureInfo {
                day_names: ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"],
                abbreviated_day_names: ["dom", "lun", "mar", "mer", "gio", "ven", "sab"],
                month_names: ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
                abbreviated_month_names: ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
                am_designator: "AM",
                pm_designator: "PM",
                long_date: "dddd d MMMM yyyy",
                short_date: "dd/MM/yyyy",
                short_time: "HH:mm",
                long_time: "HH:mm:ss",
                month_day: "d MMMM",
                year_month: "MMMM yyyy",
            },
            ("pt", _) => CultureInfo {
                day_names: ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"],
                abbreviated_day_names: ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."],
                month_names: ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
                abbreviated_month_names: ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."],
                am_designator: "AM",
                pm_designator: "PM",
                long_date: "dddd, d 'de' MMMM 'de' yyyy",
                short_date: "dd/MM/yyyy",
                short_time: "HH:mm",
                long_time: "HH:mm:ss",
                month_day: "d 'de' MMMM",
                year_month: "MMMM 'de' yyyy",
            },
            _ => return Self::invariant_culture(),
        };
        Arc::new(culture)
    }
}

/// `DateTime.UnixEpoch.AddMilliseconds(millis).ToString(pattern, culture)` (a UTC DateTime; the invariant culture's
/// patterns and separators). Err for a format .NET refuses.
pub(crate) fn date_time_to_string(millis: i64, pattern: &str, culture: &CultureInfo) -> Result<String, ()> {
    let expanded: String;
    let pattern = if pattern.is_empty() { "G" } else { pattern };
    let custom = if pattern.chars().count() == 1 {
        let c = culture;
        expanded = match pattern {
            "d" => c.short_date.to_string(),
            "D" => c.long_date.to_string(),
            "f" => format!("{} {}", c.long_date, c.short_time),
            "F" | "U" => format!("{} {}", c.long_date, c.long_time),
            "g" => format!("{} {}", c.short_date, c.short_time),
            "G" => format!("{} {}", c.short_date, c.long_time),
            "m" | "M" => c.month_day.to_string(),
            "o" | "O" => "yyyy'-'MM'-'dd'T'HH':'mm':'ss'.'fffffffK".to_string(),
            "r" | "R" => "ddd, dd MMM yyyy HH':'mm':'ss 'GMT'".to_string(),
            "s" => "yyyy'-'MM'-'dd'T'HH':'mm':'ss".to_string(),
            "t" => c.short_time.to_string(),
            "T" => c.long_time.to_string(),
            "u" => "yyyy'-'MM'-'dd HH':'mm':'ss'Z'".to_string(),
            "y" | "Y" => c.year_month.to_string(),
            _ => return Err(()),
        };
        expanded.as_str()
    } else {
        pattern
    };

    let days = ForgeLibrary::floor_div(millis, 86400000);
    let (year, month, day) = ForgeLibrary::civil(days);
    let hour = ForgeLibrary::part(ForgeLibrary::floor_div(millis, 3600000), 24) as i64;
    let minute = ForgeLibrary::part(ForgeLibrary::floor_div(millis, 60000), 60) as i64;
    let second = ForgeLibrary::part(ForgeLibrary::floor_div(millis, 1000), 60) as i64;
    let fraction = ForgeLibrary::part(millis, 1000) as i64 * 10000; // in ticks: seven digits
    let day_of_week = ForgeLibrary::part(days + 4, 7) as usize;

    let chars: Vec<char> = custom.chars().collect();
    let mut text = String::new();
    let mut i = 0;
    let repeat = |i: usize, c: char| -> usize {
        let mut n = 0;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        n
    };
    let pad = |value: i64, width: usize| format!("{:0>width$}", value, width = width);
    while i < chars.len() {
        let c = chars[i];
        match c {
            'd' => {
                let n = repeat(i, c);
                match n {
                    1 => text.push_str(&day.to_string()),
                    2 => text.push_str(&pad(day, 2)),
                    3 => text.push_str(culture.abbreviated_day_names[day_of_week]),
                    _ => text.push_str(culture.day_names[day_of_week]),
                }
                i += n;
            }
            'f' | 'F' => {
                let n = repeat(i, c);
                if n > 7 {
                    return Err(());
                }
                let digits = pad(fraction, 7)[..n].to_string();
                if c == 'f' {
                    text.push_str(&digits);
                } else {
                    text.push_str(digits.trim_end_matches('0'));
                }
                i += n;
            }
            'g' => {
                let n = repeat(i, c);
                text.push_str("A.D.");
                i += n;
            }
            'h' => {
                let n = repeat(i, c);
                let twelve = if hour % 12 == 0 { 12 } else { hour % 12 };
                text.push_str(&if n == 1 { twelve.to_string() } else { pad(twelve, 2) });
                i += n;
            }
            'H' => {
                let n = repeat(i, c);
                text.push_str(&if n == 1 { hour.to_string() } else { pad(hour, 2) });
                i += n;
            }
            'm' => {
                let n = repeat(i, c);
                text.push_str(&if n == 1 { minute.to_string() } else { pad(minute, 2) });
                i += n;
            }
            's' => {
                let n = repeat(i, c);
                text.push_str(&if n == 1 { second.to_string() } else { pad(second, 2) });
                i += n;
            }
            'M' => {
                let n = repeat(i, c);
                match n {
                    1 => text.push_str(&month.to_string()),
                    2 => text.push_str(&pad(month, 2)),
                    3 => text.push_str(culture.abbreviated_month_names[(month - 1) as usize]),
                    _ => text.push_str(culture.month_names[(month - 1) as usize]),
                }
                i += n;
            }
            't' => {
                let n = repeat(i, c);
                let designator = if hour < 12 { culture.am_designator } else { culture.pm_designator };
                if n == 1 {
                    text.extend(designator.chars().take(1));
                } else {
                    text.push_str(designator);
                }
                i += n;
            }
            'y' => {
                let n = repeat(i, c);
                match n {
                    1 => text.push_str(&(year % 100).to_string()),
                    2 => text.push_str(&pad(year % 100, 2)),
                    _ => text.push_str(&pad(year, n)),
                }
                i += n;
            }
            'z' => {
                // A UTC DateTime's offset is none
                let n = repeat(i, c);
                text.push_str(match n {
                    1 => "+0",
                    2 => "+00",
                    _ => "+00:00",
                });
                i += n;
            }
            'K' => {
                text.push('Z');
                i += 1;
            }
            ':' => {
                text.push(':');
                i += 1;
            }
            '/' => {
                text.push('/');
                i += 1;
            }
            '\'' | '"' => {
                let mut j = i + 1;
                let mut quoted = String::new();
                loop {
                    if j >= chars.len() {
                        return Err(());
                    }
                    if chars[j] == c {
                        break;
                    }
                    if chars[j] == '\\' && j + 1 < chars.len() {
                        j += 1;
                    }
                    quoted.push(chars[j]);
                    j += 1;
                }
                text.push_str(&quoted);
                i = j + 1;
            }
            '%' => {
                // The one specifier after it, alone
                if i + 1 >= chars.len() || chars[i + 1] == '%' {
                    return Err(());
                }
                let single: String = chars[i + 1].to_string();
                let rest = date_time_to_string(millis, &format!("{}{}", single, "'\u{0}'"), culture)?;
                text.push_str(rest.trim_end_matches('\u{0}'));
                i += 2;
            }
            '\\' => {
                if i + 1 >= chars.len() {
                    return Err(());
                }
                text.push(chars[i + 1]);
                i += 2;
            }
            _ => {
                text.push(c);
                i += 1;
            }
        }
    }

    Ok(text)
}
