module System.Text
{
    import { List } from System.Collections;

    /**
     * One match of a Regex.
     *
     * One match: where it starts and how long it is, in code points as `text.length` counts them, and what each group
     * took (the whole match first; null for a group that took no part).
     */
    public class Match
    {
        /** Whether it matched. */
        public success: bool;

        /** Where it starts, in code points. */
        public start: int;

        /** How long it is, in code points. */
        public length: int;

        /** What each group took: the whole match first; null for a group that took no part. */
        public groups: List<string>;

        /**
         * @param text The text searched.
         * @returns What matched ("" when nothing did).
         */
        public function value(text: string): string
        {
            if (!self.success) { return ""; }
            return text.substring(self.start, self.length);
        }

        // From the spans the native search found: each group's start and length, -1 for one that took no part
        internal static function of(text: string, spans: int[], at: int, groups: int): Match
        {
            const made = new Match();
            made.groups = new List<string>();
            if (spans.length <= at) { return made; }
            made.success = true;
            made.start = spans[at];
            made.length = spans[at + 1];
            for (let g = 0; g < groups; g++)
            {
                const start = spans[at + g * 2];
                made.groups.add(start < 0 ? null : text.substring(start, spans[at + g * 2 + 1]));
            }
            return made;
        }
    }

    /**
     * Regular expressions.
     *
     * Regular expressions: classes, quantifiers (greedy and lazy), groups, alternation, anchors, backreferences,
     * lookarounds. A pattern runs at most two seconds a call (a TimeoutException after that), so a pathological one
     * cannot hold a frame. `from` is a code point, as the match's positions are.
     *
     * @example
     * const digits = Regex.compile("(\\d+)-(\\d+)");
     * const m = digits.find("from 10-20", 0);
     * m.groups[1];   // "10"
     */
    public class Regex
    {
        private pattern: string;
        private _groupCount: int;

        /**
         * A pattern made ready.
         *
         * An ArgumentException for a pattern that is not one.
         *
         * @param pattern The pattern.
         * @returns The regex.
         */
        public static function compile(pattern: string): Regex
        {
            const made = new Regex();
            made.pattern = pattern;
            made._groupCount = Regex.groupsIn(pattern);
            return made;
        }

        /**
         * The whole match counted.
         *
         * @returns How many groups, the whole match counted.
         */
        public function groupCount(): int { return self._groupCount; }

        /**
         * @param text The text.
         * @returns Whether the pattern is found in it.
         */
        public function isMatch(text: string): bool { return Regex.matches(self.pattern, text); }

        /**
         * The first match at or after `from`.
         *
         * @param text The text.
         * @param from From where, in code points.
         * @returns The match (`success` false when none).
         */
        public function find(text: string, from: int): Match { return Match.of(text, Regex.located(self.pattern, text, from), 0, self._groupCount); }

        /**
         * Every match, left to right, not overlapping.
         *
         * @param text The text.
         * @returns The matches.
         */
        public function findAll(text: string): List<Match>
        {
            const found = new List<Match>();
            const spans = Regex.locatedAll(self.pattern, text);
            for (let at = 0; at < spans.length; at = at + self._groupCount * 2) { found.add(Match.of(text, spans, at, self._groupCount)); }
            return found;
        }

        /**
         * Every match replaced by `with` as it is written (no `$1`).
         *
         * @param text The text.
         * @param with What each match becomes.
         * @returns The text with them replaced.
         */
        public function replace(text: string, with: string): string { return Regex.replaced(self.pattern, text, with); }

        // ---- native ------------------------------------------------------------------------------------

        private extern static function groupsIn(pattern: string): int;
        private extern static function matches(pattern: string, text: string): bool;
        private extern static function located(pattern: string, text: string, from: int): int[];
        private extern static function locatedAll(pattern: string, text: string): int[];
        private extern static function replaced(pattern: string, text: string, with: string): string;
    }
}