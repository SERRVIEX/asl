module System
{
    /**
     * A length of time, in milliseconds.
     *
     * A length of time, in milliseconds. Not a point in time - that is DateTime, and keeping them
     * different types is what stops a duration being added to a duration and called a date.
     *
     * @example
     * const wait = TimeSpan.fromMinutes(5);
     * const later = DateTime.now().add(wait);
     */
    public struct TimeSpan
    {
        /** Its length in milliseconds. */
        public milliseconds: long;

        /**
         * @param value Milliseconds.
         * @returns The span.
         */
        public static function fromMilliseconds(value: long): TimeSpan { let t: TimeSpan; t.milliseconds = value; return t; }

        /**
         * @param value Seconds.
         * @returns The span.
         */
        public static function fromSeconds(value: long): TimeSpan { return TimeSpan.fromMilliseconds(value * 1000); }

        /**
         * @param value Minutes.
         * @returns The span.
         */
        public static function fromMinutes(value: long): TimeSpan { return TimeSpan.fromSeconds(value * 60); }

        /**
         * @param value Hours.
         * @returns The span.
         */
        public static function fromHours(value: long): TimeSpan { return TimeSpan.fromMinutes(value * 60); }

        /**
         * @param value Days.
         * @returns The span.
         */
        public static function fromDays(value: long): TimeSpan { return TimeSpan.fromHours(value * 24); }

        /**
         * @returns Its whole seconds.
         */
        public function totalSeconds(): long { return self.milliseconds / 1000; }

        /**
         * @returns Its whole minutes.
         */
        public function totalMinutes(): long { return self.milliseconds / 60000; }

        /**
         * @returns Its whole hours.
         */
        public function totalHours(): long { return self.milliseconds / 3600000; }

        /**
         * @returns Its whole days.
         */
        public function totalDays(): long { return self.milliseconds / 86400000; }

        /**
         * @returns "1500ms".
         */
        public override function toString(): string { return "" + self.milliseconds + "ms"; }
    }
}
