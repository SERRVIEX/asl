module System
{
    /**
     * A point in time, in UTC.
     *
     * A point in time, as milliseconds since 1970-01-01 UTC. The calendar is the proleptic Gregorian one, for any year.
     *
     * UTC and nothing else. A local time is a UTC instant plus a rule about where somebody is standing, and storing
     * the result of that rule is how programs end up an hour wrong twice a year.
     *
     * @example
     * const now = DateTime.now();
     * now.format("dddd, d MMMM", {});   // "Monday, 5 May"
     * now.addDays(7).isAfter(now);      // true
     */
    public struct DateTime
    {
        /** Milliseconds since 1970-01-01 UTC. */
        public unixMilliseconds: long;

        /**
         * 1970-01-01T00:00:00Z, and 0001-01-01T00:00:00Z and 9999-12-31T23:59:59.999Z, the range a four-digit year
         * can name.
         */
        public static final epoch: DateTime = DateTime.fromUnixMilliseconds(0);

        /** 0001-01-01T00:00:00Z. */
        public static final minValue: DateTime = DateTime.fromUnixMilliseconds(-62135596800000);

        /** 9999-12-31T23:59:59.999Z. */
        public static final maxValue: DateTime = DateTime.fromUnixMilliseconds(253402300799999);

        /**
         * @returns The time now.
         */
        public static function now(): DateTime { return DateTime.fromUnixMilliseconds(Platform.unixMilliseconds()); }

        /**
         * @param value Milliseconds since 1970-01-01 UTC.
         * @returns The time.
         */
        public static function fromUnixMilliseconds(value: long): DateTime
        {
            let at: DateTime;
            at.unixMilliseconds = value;
            return at;
        }

        /**
         * A part out of its range carried over: month 13 is January of the next year,
         * day 0 the last day of the month before, hour 24 the next day's midnight.
         *
         * @param year The year.
         * @param month 1 to 12.
         * @param day 1 to 31.
         * @param hour 0 to 23.
         * @param minute 0 to 59.
         * @param second 0 to 59.
         * @returns The time, UTC.
         */
        public static function fromParts(year: int, month: int, day: int, hour: int, minute: int, second: int): DateTime
        {
            return DateTime.fromUnixMilliseconds((((DateTime.daysFromCivil(year, month, day) * 24 + hour) * 60 + minute) * 60 + second) * 1000);
        }

        /**
         * @returns Its year.
         */
        public function year(): int { return DateTime.yearOf(self.unixMilliseconds); }

        /**
         * @returns Its month, 1 to 12.
         */
        public function month(): int { return DateTime.monthOf(self.unixMilliseconds); }

        /**
         * @returns Its day of the month, 1 to 31.
         */
        public function day(): int { return DateTime.dayOf(self.unixMilliseconds); }

        /**
         * Floored, not the language's `%`: an instant before the epoch is not "minus four o'clock".
         *
         * @returns Its hour, 0 to 23.
         */
        public function hour(): int { return DateTime.hourOf(self.unixMilliseconds); }

        /**
         * @returns Its minute, 0 to 59.
         */
        public function minute(): int { return DateTime.minuteOf(self.unixMilliseconds); }

        /**
         * @returns Its second, 0 to 59.
         */
        public function second(): int { return DateTime.secondOf(self.unixMilliseconds); }

        /**
         * @returns Its millisecond, 0 to 999.
         */
        public function millisecond(): int { return DateTime.millisecondOf(self.unixMilliseconds); }

        /**
         * 0 is Sunday, which is what every calendar prints first.
         *
         * @returns 0 (Sunday) to 6.
         */
        public function dayOfWeek(): int { return DateTime.dayOfWeekOf(self.unixMilliseconds); }

        /**
         * @returns 1 to 366.
         */
        public function dayOfYear(): int { return DateTime.dayOfYearOf(self.unixMilliseconds); }

        /**
         * @param span How long.
         * @returns The time that much later.
         */
        public function add(span: TimeSpan): DateTime { return DateTime.fromUnixMilliseconds(self.unixMilliseconds + span.milliseconds); }

        /**
         * @param earlier Another time.
         * @returns How long after it this is.
         */
        public function since(earlier: DateTime): TimeSpan { return TimeSpan.fromMilliseconds(self.unixMilliseconds - earlier.unixMilliseconds); }

        /**
         * @param other Another time.
         * @returns Whether this is before it.
         */
        public function isBefore(other: DateTime): bool { return self.unixMilliseconds < other.unixMilliseconds; }

        /**
         * @param other Another time.
         * @returns Whether this is after it.
         */
        public function isAfter(other: DateTime): bool { return self.unixMilliseconds > other.unixMilliseconds; }

        /**
         * @param other Another time.
         * @returns Whether they are the same instant.
         */
        public function equals(other: DateTime): bool { return self.unixMilliseconds == other.unixMilliseconds; }

        /**
         * @param other Another time.
         * @returns Negative, 0 or positive.
         */
        public function compareTo(other: DateTime): int
        {
            return self.unixMilliseconds < other.unixMilliseconds ? -1 : self.unixMilliseconds > other.unixMilliseconds ? 1 : 0;
        }

        /**
         * ISO-8601, which sorts as text in the same order it sorts as time - the whole reason to prefer it over
         * anything friendlier.
         *
         * @returns "2026-10-14T09:30:00.000Z".
         */
        public override function toString(): string { return DateTime.iso(self.unixMilliseconds); }

        /**
         * ISO-8601, strictly: `yyyy-MM-dd`, then (after `T` or a space) `HH:mm`, `:ss`, `.fff`, and `Z` or an offset
         * (`+02:00`); every part in its range and the day one its month has. `ok` false (and the epoch) otherwise.
         *
         * @param text The text.
         * @param ok Whether it was a time.
         * @returns The time.
         */
        public static function parse(text: string, out ok: bool): DateTime
        {
            const millis = DateTime.parsedMillis(text);
            ok = millis != long.minValue;
            return DateTime.fromUnixMilliseconds(ok ? millis : 0);
        }

        /**
         * @param year A year.
         * @returns Whether it has 29 February.
         */
        public extern static function isLeapYear(year: int): bool;

        /**
         * @param year A year.
         * @param month 1 to 12.
         * @returns 28 to 31.
         */
        public extern static function daysInMonth(year: int, month: int): int;

        /**
         * Adding a month is not adding thirty days: the 31st of January plus a month is the last day of February,
         * because there is no 31st.
         *
         * @param months How many (negative: back).
         * @returns The time.
         */
        public function addMonths(months: int): DateTime { return DateTime.fromUnixMilliseconds(DateTime.monthsAdded(self.unixMilliseconds, months)); }

        /**
         * @param years How many.
         * @returns The time.
         */
        public function addYears(years: int): DateTime { return self.addMonths(years * 12); }

        /**
         * @param days How many.
         * @returns The time.
         */
        public function addDays(days: long): DateTime { return self.add(TimeSpan.fromDays(days)); }

        /**
         * @param hours How many.
         * @returns The time.
         */
        public function addHours(hours: long): DateTime { return self.add(TimeSpan.fromHours(hours)); }

        /**
         * @param minutes How many.
         * @returns The time.
         */
        public function addMinutes(minutes: long): DateTime { return self.add(TimeSpan.fromMinutes(minutes)); }

        /**
         * @param seconds How many.
         * @returns The time.
         */
        public function addSeconds(seconds: long): DateTime { return self.add(TimeSpan.fromSeconds(seconds)); }

        /**
         * Midnight, which is what "which day is this" means once you have to compare two of them.
         *
         * @returns Its day at 00:00.
         */
        public function startOfDay(): DateTime { return DateTime.fromUnixMilliseconds(DateTime.dayStart(self.unixMilliseconds)); }

        /**
         * @returns The first of its month at 00:00.
         */
        public function startOfMonth(): DateTime { return DateTime.fromUnixMilliseconds(DateTime.monthStart(self.unixMilliseconds)); }

        /**
         * The last day of its month, at 23:59:59.
         *
         * @returns The time.
         */
        public function endOfMonth(): DateTime { return DateTime.fromUnixMilliseconds(DateTime.monthEnd(self.unixMilliseconds)); }

        /**
         * @param other Another time.
         * @returns Whether they are on the same day.
         */
        public function isSameDay(other: DateTime): bool { return DateTime.dayStart(self.unixMilliseconds) == DateTime.dayStart(other.unixMilliseconds); }

        /**
         * The language names and formats are in when a call gives none: "en", "ro", "de-AT"... (`setLocale` sets it
         * too). One the platform does not know reads as English.
         */
        public static language: string = "en";

        /**
         * The day's and the month's names in a language, `short` the abbreviated ones ("Mon", "Jan").
         *
         * @param options `language` (the current one when none), `short`.
         * @returns The name: "Monday", "Mon".
         */
        public function dayName({ language = "", short = false }: { language?: string, short?: bool }): string
        {
            return DateTime.dayNameOf(self.unixMilliseconds, language == "" ? DateTime.language : language, short);
        }

        /**
         * The month's name in a language, `short` the abbreviated one ("Jan").
         *
         * @param options `language`, `short`.
         * @returns The name.
         */
        public function monthName({ language = "", short = false }: { language?: string, short?: bool }): string
        {
            return DateTime.monthNameOf(self.unixMilliseconds, language == "" ? DateTime.language : language, short);
        }

        /**
         * Date patterns, in the language's names and separators: `dddd, d MMMM yyyy`, `ddd d MMM`, `HH:mm`,
         * `h:mm tt`, or a standard one (`D` the long date, `t` the short time...).
         *
         * @param pattern The pattern.
         * @param options `language`.
         * @returns The text.
         * @example
         * now.format("HH:mm", {})
         */
        public function format(pattern: string, { language = "" }: { language?: string }): string
        {
            return DateTime.formatted(self.unixMilliseconds, pattern, language == "" ? DateTime.language : language);
        }

        // ---- native ------------------------------------------------------------------------------------

        private extern static function daysFromCivil(year: int, month: int, day: int): long;
        private extern static function yearOf(millis: long): int;
        private extern static function monthOf(millis: long): int;
        private extern static function dayOf(millis: long): int;
        private extern static function hourOf(millis: long): int;
        private extern static function minuteOf(millis: long): int;
        private extern static function secondOf(millis: long): int;
        private extern static function millisecondOf(millis: long): int;
        private extern static function dayOfWeekOf(millis: long): int;
        private extern static function dayOfYearOf(millis: long): int;
        private extern static function monthsAdded(millis: long, months: int): long;
        private extern static function dayStart(millis: long): long;
        private extern static function monthStart(millis: long): long;
        private extern static function monthEnd(millis: long): long;
        private extern static function iso(millis: long): string;
        private extern static function formatted(millis: long, pattern: string, language: string): string;
        private extern static function dayNameOf(millis: long, language: string, short: bool): string;
        private extern static function monthNameOf(millis: long, language: string, short: bool): string;
        // long.minValue when the text is not an instant
        private extern static function parsedMillis(text: string): long;
    }
}