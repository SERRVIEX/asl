module System
{
    import { Strings } from System.Text;

    /**
     * What a string can do beyond its own methods, as in TypeScript: `"7".padStart(3, "0")`. Called as the string's
     * own methods.
     *
     * What a string can do beyond its own methods, named as TypeScript's: `"7".padStart(3, "0")`,
     * `path.slice(-4)`, `"a-b".replaceAll("-", "+")`. The compiler calls these for a method asked of a string
     * that it does not have itself: `text.padStart(3, "0")` is `Texts.padStart(text, 3, "0")`. Positions are code
     * points, as `text.length` counts them.
     */
    public static class Texts
    {
        /**
         * Whether a part is in it: `contains`, by TypeScript's name.
         *
         * @param text The text.
         * @param part What is looked for.
         * @returns Whether it is there.
         */
        public static function includes(text: string, part: string): bool { return text.contains(part); }

        /**
         * Every time one part appears, another in its place (`replace` replaces every one too).
         *
         * @param text The text.
         * @param from What is replaced.
         * @param to What goes in its place.
         * @returns The new text.
         * @example
         * "a-b-c".replaceAll("-", "+")   // "a+b+c"
         */
        public static function replaceAll(text: string, from: string, to: string): string { return text.replace(from, to); }

        /**
         * Padded at the start to the width: the pad repeated and cut where the width is reached.
         *
         * @param text The text.
         * @param width The width.
         * @param pad What fills (a space when not given).
         * @returns The padded text.
         * @example
         * "7".padStart(3, "0")   // "007"
         */
        public static function padStart(text: string, width: int, pad = " "): string { return Strings.padLeft(text, width, pad); }

        /**
         * Padded at the end to the width, as padStart pads at the start.
         *
         * @param text The text.
         * @param width The width.
         * @param pad What fills (a space when not given).
         * @returns The padded text.
         */
        public static function padEnd(text: string, width: int, pad = " "): string { return Strings.padRight(text, width, pad); }

        /**
         * The text so many times over.
         *
         * @param text The text.
         * @param count How many times.
         * @returns The text repeated.
         */
        public static function repeat(text: string, count: int): string { return Strings.repeat(text, count); }

        /**
         * The character at a position, as a string; counted from the end when it is negative.
         *
         * @param text The text.
         * @param index Where (-1: the last).
         * @returns It, or null outside the text.
         * @example
         * "abc".at(-1)   // "c"
         */
        public static function at(text: string, index: int): string?
        {
            const from = index < 0 ? text.length + index : index;
            if (from < 0 || from >= text.length) { return null; }
            return text.substring(from, 1);
        }

        /**
         * The part from one position up to another (not taken), as TypeScript's: negative ones count from the end.
         *
         * @param text The text.
         * @param start From where.
         * @param end Up to where (the end when not given).
         * @returns The part.
         * @example
         * "file.json".slice(-4)   // "json"
         * "file.json".slice(0, 4)   // "file"
         */
        public static function slice(text: string, start: int, end = 2147483647): string
        {
            const length = text.length;
            const from = start < 0 ? Math.max(length + start, 0) : Math.min(start, length);
            const to = end < 0 ? Math.max(length + end, 0) : Math.min(end, length);
            return to > from ? text.substring(from, to - from) : "";
        }

        /**
         * The last time a part appears, or -1.
         *
         * @param text The text.
         * @param part What is looked for.
         * @returns Where it last starts, or -1.
         */
        public static function lastIndexOf(text: string, part: string): int { return Strings.lastIndexOf(text, part); }

        /**
         * Without the white space at the start.
         *
         * @param text The text.
         * @returns The text trimmed.
         */
        public static function trimStart(text: string): string { return Strings.trimStart(text); }

        /**
         * Without the white space at the end.
         *
         * @param text The text.
         * @returns The text trimmed.
         */
        public static function trimEnd(text: string): string { return Strings.trimEnd(text); }

        /**
         * Ordered against another: negative before it, 0 the same, positive after (for `sort`).
         *
         * @param text The text.
         * @param other The other.
         * @returns Negative, 0 or positive.
         */
        public static function localeCompare(text: string, other: string): int { return Strings.compare(text, other); }
    }
}
