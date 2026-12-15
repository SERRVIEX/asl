#nullable enable
using System;
using System.Globalization;
using System.Text;

namespace ASL.Forge;

/// <summary>DateTime's externs: the calendar, as milliseconds since 1970-01-01 UTC, for any year (proleptic Gregorian).</summary>
internal static unsafe partial class ForgeLibrary
{
    private const long MillisADay = 86400000;

    /// <summary>What <c>DateTime.parsedMillis</c> answers for text that is not an ISO-8601 instant.</summary>
    public const long NotADate = long.MinValue;

    // A language's calendar names and formats, ICU's; one it does not know, or none, is the invariant English
    private static readonly System.Collections.Concurrent.ConcurrentDictionary<string, CultureInfo> Cultures = new(StringComparer.OrdinalIgnoreCase);

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> TimeNamed(string name) => name switch
    {
        "System.DateTime.daysFromCivil" => &DateDaysFromCivil,
        "System.DateTime.yearOf" => &DateYearOf,
        "System.DateTime.monthOf" => &DateMonthOf,
        "System.DateTime.dayOf" => &DateDayOf,
        "System.DateTime.hourOf" => &DateHourOf,
        "System.DateTime.minuteOf" => &DateMinuteOf,
        "System.DateTime.secondOf" => &DateSecondOf,
        "System.DateTime.millisecondOf" => &DateMillisecondOf,
        "System.DateTime.dayOfWeekOf" => &DateDayOfWeekOf,
        "System.DateTime.dayOfYearOf" => &DateDayOfYearOf,
        "System.DateTime.isLeapYear" => &DateIsLeapYear,
        "System.DateTime.daysInMonth" => &DateDaysInMonth,
        "System.DateTime.monthsAdded" => &DateMonthsAdded,
        "System.DateTime.dayStart" => &DateDayStart,
        "System.DateTime.monthStart" => &DateMonthStart,
        "System.DateTime.monthEnd" => &DateMonthEnd,
        "System.DateTime.iso" => &DateIso,
        "System.DateTime.formatted" => &DateFormatted,
        "System.DateTime.dayNameOf" => &DateDayNameOf,
        "System.DateTime.monthNameOf" => &DateMonthNameOf,
        "System.DateTime.parsedMillis" => &DateParsedMillis,
        _ => null,
    };

    private static CultureInfo Culture(ulong* f, int word)
    {
        string language = ForgeStrings.Span(Ref(f, word)).ToString();
        return language.Length == 0 ? CultureInfo.InvariantCulture : Cultures.GetOrAdd(language, static name =>
        {
            try
            {
                return CultureInfo.GetCultureInfo(name);
            }
            catch (CultureNotFoundException)
            {
                return CultureInfo.InvariantCulture;
            }
        });
    }

    private static string DayName(long millis, CultureInfo culture, bool brief)
    {
        DateTimeFormatInfo names = culture.DateTimeFormat;
        int day = Part(DaysOf(millis) + 4, 7);
        return brief ? names.AbbreviatedDayNames[day] : names.DayNames[day];
    }

    private static string MonthName(long millis, CultureInfo culture, bool brief)
    {
        DateTimeFormatInfo names = culture.DateTimeFormat;
        int month = (int)Civil(DaysOf(millis)).Month - 1;
        return brief ? names.AbbreviatedMonthNames[month] : names.MonthNames[month];
    }

    // Floor division, not truncation: a negative instant is before the epoch, and truncating puts it in the wrong day
    private static long FloorDiv(long value, long by)
    {
        long quotient = value / by;
        return value % by != 0 && value < 0 ? quotient - 1 : quotient;
    }

    // A floored remainder: 1969 is not "minus four o'clock"
    private static int Part(long value, long by) => (int)(((value % by) + by) % by);

    private static long DaysOf(long millis) => FloorDiv(millis, MillisADay);

    // Days from 1970-01-01 to a civil date. The shifted-year algorithm: the year starts in March, so the leap day lands
    // at the end of it and the month lengths are a formula
    private static long DaysFromCivil(long year, long month, long day)
    {
        long y = month <= 2 ? year - 1 : year;
        long era = FloorDiv(y, 400);
        long yearOfEra = y - (era * 400);
        long shifted = month > 2 ? month - 3 : month + 9;
        long dayOfYear = (((153 * shifted) + 2) / 5) + day - 1;
        long dayOfEra = (yearOfEra * 365) + (yearOfEra / 4) - (yearOfEra / 100) + dayOfYear;
        return (era * 146097) + dayOfEra - 719468;
    }

    // And back: the year, the month and the day of a day number
    private static (long Year, long Month, long Day) Civil(long days)
    {
        long z = days + 719468;
        long era = FloorDiv(z, 146097);
        long dayOfEra = z - (era * 146097);
        long yearOfEra = (dayOfEra - (dayOfEra / 1460) + (dayOfEra / 36524) - (dayOfEra / 146096)) / 365;
        long year = yearOfEra + (era * 400);
        long dayOfYear = dayOfEra - ((365 * yearOfEra) + (yearOfEra / 4) - (yearOfEra / 100));
        long shifted = ((5 * dayOfYear) + 2) / 153;
        long day = dayOfYear - (((153 * shifted) + 2) / 5) + 1;
        long month = shifted >= 10 ? shifted - 9 : shifted + 3;
        return (month <= 2 ? year + 1 : year, month, day);
    }

    // A month or a day out of its range carried over: month 13 is January of the next
    // year, month 0 December of the one before, day 0 the last day of the month before, day 32 of January the 1st of
    // February
    private static long CarriedDays(long year, long month, long day)
    {
        long years = FloorDiv(month - 1, 12);
        return DaysFromCivil(year + years, month - (years * 12), 1) + day - 1;
    }

    private static long MillisOf(long year, long month, long day, long hour, long minute, long second)
        => ((((((DaysFromCivil(year, month, day) * 24) + hour) * 60) + minute) * 60) + second) * 1000;

    private static bool IsLeap(long year) => year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);

    private static int DaysIn(long year, long month)
        => month == 2 ? (IsLeap(year) ? 29 : 28) : month is 4 or 6 or 9 or 11 ? 30 : 31;

    // A year in at least four digits, a sign before one before year 0 (ISO-8601's: year 0 is 1 BC, -0001 is 2 BC)
    private static string YearText(long year) => year < 0 ? "-" + Digits(-year, 4) : Digits(year, 4);

    private static int Hour(long millis) => Part(FloorDiv(millis, 3600000), 24);

    private static int Minute(long millis) => Part(FloorDiv(millis, 60000), 60);

    private static int Second(long millis) => Part(FloorDiv(millis, 1000), 60);

    private static ForgeInstruction* DateDaysFromCivil(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, CarriedDays((int)(long)f[ip->B], (int)(long)f[ip->C], (int)(long)f[ip->D]));

    private static ForgeInstruction* DateYearOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)(int)Civil(DaysOf((long)f[ip->B])).Year);

    private static ForgeInstruction* DateMonthOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)(int)Civil(DaysOf((long)f[ip->B])).Month);

    private static ForgeInstruction* DateDayOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)(int)Civil(DaysOf((long)f[ip->B])).Day);

    private static ForgeInstruction* DateHourOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)Hour((long)f[ip->B]));

    private static ForgeInstruction* DateMinuteOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)Minute((long)f[ip->B]));

    private static ForgeInstruction* DateSecondOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)Second((long)f[ip->B]));

    private static ForgeInstruction* DateMillisecondOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)Part((long)f[ip->B], 1000));

    // 0 is Sunday (1970-01-01 was a Thursday)
    private static ForgeInstruction* DateDayOfWeekOf(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)Part(DaysOf((long)f[ip->B]) + 4, 7));

    private static ForgeInstruction* DateDayOfYearOf(ForgeInstruction* ip, ulong* f)
    {
        long days = DaysOf((long)f[ip->B]);
        long first = DaysFromCivil(Civil(days).Year, 1, 1);
        return Answer(ip, f, (long)(int)(days - first) + 1);
    }

    private static ForgeInstruction* DateIsLeapYear(ForgeInstruction* ip, ulong* f) => Answer(ip, f, IsLeap((int)(long)f[ip->B]));

    // A month out of its range carried over into the year, as fromParts carries it
    private static ForgeInstruction* DateDaysInMonth(ForgeInstruction* ip, ulong* f)
    {
        long year = (int)(long)f[ip->B], month = (int)(long)f[ip->C];
        long years = FloorDiv(month - 1, 12);
        return Answer(ip, f, (long)DaysIn(year + years, month - (years * 12)));
    }

    // A month later is not thirty days later: the 31st of January plus a month is the last day of February
    private static ForgeInstruction* DateMonthsAdded(ForgeInstruction* ip, ulong* f)
    {
        long millis = (long)f[ip->B];
        (long year, long month, long day) = Civil(DaysOf(millis));
        long total = (int)((year * 12) + month - 1 + (int)(long)f[ip->C]);
        long movedYear = FloorDiv(total, 12);
        long movedMonth = total - (movedYear * 12) + 1;
        long movedDay = Math.Min(day, DaysIn(movedYear, movedMonth));
        long moved = MillisOf(movedYear, movedMonth, movedDay, Hour(millis), Minute(millis), Second(millis));
        return Answer(ip, f, moved + Part(millis, 1000));
    }

    private static ForgeInstruction* DateDayStart(ForgeInstruction* ip, ulong* f) => Answer(ip, f, DaysOf((long)f[ip->B]) * MillisADay);

    private static ForgeInstruction* DateMonthStart(ForgeInstruction* ip, ulong* f)
    {
        (long year, long month, _) = Civil(DaysOf((long)f[ip->B]));
        return Answer(ip, f, MillisOf(year, month, 1, 0, 0, 0));
    }

    private static ForgeInstruction* DateMonthEnd(ForgeInstruction* ip, ulong* f)
    {
        (long year, long month, _) = Civil(DaysOf((long)f[ip->B]));
        return Answer(ip, f, MillisOf(year, month, DaysIn(year, month), 23, 59, 59));
    }

    private static string Digits(long value, int width) => value.ToString(CultureInfo.InvariantCulture).PadLeft(width, '0');

    // ISO-8601, which sorts as text in the order it sorts as time
    private static ForgeInstruction* DateIso(ForgeInstruction* ip, ulong* f)
    {
        long millis = (long)f[ip->B];
        (long year, long month, long day) = Civil(DaysOf(millis));
        return Answer(ip, f,
            $"{YearText(year)}-{Digits(month, 2)}-{Digits(day, 2)}T{Digits(Hour(millis), 2)}:{Digits(Minute(millis), 2)}:{Digits(Second(millis), 2)}Z");
    }

    // The date format, in the language's names and separators: `dddd, d MMMM yyyy`, `ddd`, `MMM`, `HH:mm`, `tt`, or
    // a standard one (`D`, `t`...). An instant outside the years 1 to 9999, where the host has no date, is written by
    // the library's own subset (yyyy MMMM MMM dddd ddd MM dd HH mm ss) in the same names.
    private static ForgeInstruction* DateFormatted(ForgeInstruction* ip, ulong* f)
    {
        long millis = (long)f[ip->B];
        string pattern = ForgeStrings.Span(Ref(f, ip->C)).ToString();
        CultureInfo culture = Culture(f, ip->D);
        if (millis is >= -62135596800000 and <= 253402300799999)
        {
            try
            {
                return Answer(ip, f, DateTime.UnixEpoch.AddMilliseconds(millis).ToString(pattern, culture));
            }
            catch (FormatException)
            {
                return ForgeExceptions.Raise(ip, f, "System.FormatException", $"'{pattern}' is not a date format");
            }
        }

        (long year, long month, long day) = Civil(DaysOf(millis));
        var text = new StringBuilder();
        int i = 0;
        while (i < pattern.Length)
        {
            if (string.CompareOrdinal(pattern, i, "yyyy", 0, 4) == 0) { text.Append(YearText(year)); i += 4; }
            else if (string.CompareOrdinal(pattern, i, "MMMM", 0, 4) == 0) { text.Append(MonthName(millis, culture, false)); i += 4; }
            else if (string.CompareOrdinal(pattern, i, "MMM", 0, 3) == 0) { text.Append(MonthName(millis, culture, true)); i += 3; }
            else if (string.CompareOrdinal(pattern, i, "dddd", 0, 4) == 0) { text.Append(DayName(millis, culture, false)); i += 4; }
            else if (string.CompareOrdinal(pattern, i, "ddd", 0, 3) == 0) { text.Append(DayName(millis, culture, true)); i += 3; }
            else if (string.CompareOrdinal(pattern, i, "MM", 0, 2) == 0) { text.Append(Digits(month, 2)); i += 2; }
            else if (string.CompareOrdinal(pattern, i, "dd", 0, 2) == 0) { text.Append(Digits(day, 2)); i += 2; }
            else if (string.CompareOrdinal(pattern, i, "HH", 0, 2) == 0) { text.Append(Digits(Hour(millis), 2)); i += 2; }
            else if (string.CompareOrdinal(pattern, i, "mm", 0, 2) == 0) { text.Append(Digits(Minute(millis), 2)); i += 2; }
            else if (string.CompareOrdinal(pattern, i, "ss", 0, 2) == 0) { text.Append(Digits(Second(millis), 2)); i += 2; }
            else if (pattern[i] == 'd') { text.Append(Digits(day, 1)); i++; }
            else if (pattern[i] == 'M') { text.Append(Digits(month, 1)); i++; }
            else if (pattern[i] == 'H') { text.Append(Digits(Hour(millis), 1)); i++; }
            else if (pattern[i] == 'm') { text.Append(Digits(Minute(millis), 1)); i++; }
            else if (pattern[i] == 's') { text.Append(Digits(Second(millis), 1)); i++; }
            else { text.Append(pattern[i]); i++; }
        }

        return Answer(ip, f, text.ToString());
    }

    // In the language's names; `short` the abbreviated one ("Mon", "Jan")
    private static ForgeInstruction* DateDayNameOf(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, DayName((long)f[ip->B], Culture(f, ip->C), f[ip->D] != 0));

    private static ForgeInstruction* DateMonthNameOf(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, MonthName((long)f[ip->B], Culture(f, ip->C), f[ip->D] != 0));

    // ISO-8601, UTC unless an offset says otherwise: `yyyy-MM-dd`, then (after `T` or a space) `HH:mm`, `:ss`, `.fff`
    // (milliseconds; finer digits read and dropped), and `Z` or an offset (`+02:00`, `-0530`, `+01`). Every part
    // digits only and in its range, the day one its month has; anything else, or anything after, is not a date
    private static ForgeInstruction* DateParsedMillis(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, Ref(f, ip->B) == null ? NotADate : ParsedMillis(ForgeStrings.Span(Ref(f, ip->B))));

    private static long ParsedMillis(ReadOnlySpan<char> text)
    {
        int at = 0;
        if (!TakeDigits(text, ref at, 4, out long year) || !Take(text, ref at, '-') || !TakeDigits(text, ref at, 2, out long month)
            || !Take(text, ref at, '-') || !TakeDigits(text, ref at, 2, out long day)
            || month is < 1 or > 12 || day < 1 || day > DaysIn(year, month))
        {
            return NotADate;
        }

        long hour = 0, minute = 0, second = 0, millis = 0, offset = 0;
        if (at < text.Length && text[at] is 'T' or ' ')
        {
            at++;
            if (!TakeDigits(text, ref at, 2, out hour) || !Take(text, ref at, ':') || !TakeDigits(text, ref at, 2, out minute)
                || (Take(text, ref at, ':') && !TakeDigits(text, ref at, 2, out second)))
            {
                return NotADate;
            }

            if (Take(text, ref at, '.'))
            {
                int first = at;
                for (long scale = 100; at < text.Length && text[at] is >= '0' and <= '9'; at++, scale /= 10)
                {
                    millis += (text[at] - '0') * scale;
                }

                if (at == first)
                {
                    return NotADate;
                }
            }

            if (hour > 23 || minute > 59 || second > 59)
            {
                return NotADate;
            }

            if (at < text.Length && text[at] is '+' or '-')
            {
                long sign = text[at] == '-' ? -1 : 1;
                at++;
                long offsetMinutes = 0;
                if (!TakeDigits(text, ref at, 2, out long offsetHours)
                    || (Take(text, ref at, ':') ? !TakeDigits(text, ref at, 2, out offsetMinutes)
                        : at < text.Length && !TakeDigits(text, ref at, 2, out offsetMinutes))
                    || offsetHours > 23 || offsetMinutes > 59)
                {
                    return NotADate;
                }

                offset = sign * ((offsetHours * 60) + offsetMinutes) * 60000;
            }
            else
            {
                Take(text, ref at, 'Z');
            }
        }

        return at != text.Length ? NotADate : MillisOf(year, month, day, hour, minute, second) + millis - offset;
    }

    // `count` digits at `at`, as a number, and past them
    private static bool TakeDigits(ReadOnlySpan<char> text, ref int at, int count, out long value)
    {
        value = 0;
        if (at + count > text.Length)
        {
            return false;
        }

        for (int i = 0; i < count; i++)
        {
            char c = text[at + i];
            if (c is < '0' or > '9')
            {
                return false;
            }

            value = (value * 10) + (c - '0');
        }

        at += count;
        return true;
    }

    private static bool Take(ReadOnlySpan<char> text, ref int at, char c)
    {
        if (at < text.Length && text[at] == c)
        {
            at++;
            return true;
        }

        return false;
    }
}
