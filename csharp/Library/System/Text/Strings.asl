module System.Text
{
    import { List } from System.Collections;
    import { Format, FormatException, IFormattable } from System;

    /**
     * Text helpers beyond a string's own methods.
     *
     * What text is asked to do beyond its own methods: native, each call one instruction. Lengths and
     * positions are code points, as `text.length` counts them.
     *
     * @example
     * Strings.padLeft("7", 3, "0")   // "007"
     * Strings.lines(text)
     */
    public static class Strings
    {
        /**
         * Text with the arguments put in its holes, as C#'s `string.Format`: `{0}` is the first argument, `{1,8}` the
         * second padded to 8 (`{1,-8}` on the right), `{2:0.00}` the third in a format (see `Format.of`). `{{` and `}}`
         * are braces. `String.format` is this one.
         *
         * @param pattern The text with its holes.
         * @param args What goes in them.
         * @returns The text.
         * @example
         * String.format("{0} has {1:0.0} hp", name, health)
         */
        public static function format(pattern: string, ...args: object[]): string
        {
            const out = new StringBuilder();
            const n = pattern.length;
            let at = 0;
            let i = 0;
            while (i < n)
            {
                const c = pattern.charAt(i);
                if (c != '{' && c != '}') { i++; continue; }
                out.append(pattern.substring(at, i - at));
                if (i + 1 < n && pattern.charAt(i + 1) == c)
                {
                    out.append(c);
                    i += 2;
                    at = i;
                    continue;
                }
                if (c == '}') throw new FormatException($"'}}' at {i} closes no hole; write '}}}}' for a brace");
                let end = i + 1;
                while (end < n && pattern.charAt(end) != '}') end++;
                if (end >= n) throw new FormatException($"the hole at {i} is not closed");
                out.append(Strings.hole(pattern.substring(i + 1, end - i - 1), args));
                i = end + 1;
                at = i;
            }
            out.append(pattern.substring(at, n - at));
            return out.toString();
        }

        // One hole's text: `index[,width][:format]`
        private static function hole(inside: string, args: object[]): string
        {
            let spec = "";
            let head = inside;
            const colon = inside.indexOf(":");
            if (colon >= 0)
            {
                spec = inside.substring(colon + 1);
                head = inside.substring(0, colon);
            }
            let width = 0;
            const comma = head.indexOf(",");
            if (comma >= 0)
            {
                let ok = false;
                width = Numbers.parseInt(head.substring(comma + 1).trim(), out ok);
                if (!ok) throw new FormatException($"'{inside}': the width is a whole number");
                head = head.substring(0, comma);
            }
            let found = false;
            const index = Numbers.parseInt(head.trim(), out found);
            if (!found || index < 0) throw new FormatException($"'{{{inside}}}' is not a hole: write {{0}}, {{1}}...");
            if (index >= args.length) throw new FormatException($"'{{{inside}}}' wants argument {index}, and {args.length} were given");
            const text = Strings.shaped(args[index], spec);
            return width == 0 ? text : Format.aligned(text, width);
        }

        private static function shaped(value: object, spec: string): string
        {
            if (spec.length == 0) return $"{value}";
            if (value is int i) return Format.of(i, spec);
            if (value is long l) return Format.of(l, spec);
            if (value is double d) return Format.of(d, spec);
            if (value is float f) return Format.of(f, spec);
            if (value is IFormattable formattable) return formattable.format(spec);
            return $"{value}";
        }

        /**
         * @param text The text.
         * @returns Whether it is null or "".
         */
        public extern static function isEmpty(text: string): bool;

        /**
         * The parts with the separator between them: `string.join(", ", names)`
         *
         * @param separator What goes between.
         * @param parts The parts.
         * @returns The text.
         */
        public static function join(separator: string, parts: string[]): string { return separator.join(parts); }
        public static function join(separator: string, parts: List<string>): string { return separator.join(parts.toArray()); }

        public static function join<T>(separator: string, parts: T[]): string
        {
            const text = new string[parts.length];
            for (let i = 0; i < parts.length; i++)
            {
                const value: any = parts[i];
                text[i] = value == null ? "" : "" + value;
            }
            return separator.join(text);
        }

        public static function join<T>(separator: string, parts: System.Collections.IReadOnlyList<T>): string
        {
            const text = new string[parts.count()];
            for (let i = 0; i < text.length; i++)
            {
                const value: any = parts.get(i);
                text[i] = value == null ? "" : "" + value;
            }
            return separator.join(text);
        }

        /**
         * The text so many times over.
         *
         * @param text The text.
         * @param times How many times.
         * @returns The text repeated.
         */
        public extern static function repeat(text: string, times: int): string;

        /**
         * Padded at the start to exactly the width, in code points: the pad repeated and cut where the width is
         * reached.
         *
         * To exactly the width, in code points: the pad repeated and cut where the width is reached (`padLeft("a", 4,
         * "xy")` is "xyxa"); an empty pad, or text already that wide, is the text as it is.
         *
         * @param text The text.
         * @param width The width.
         * @param pad What fills: " ", "0".
         * @returns The padded text.
         * @example
         * Strings.padLeft("a", 4, "xy")   // "xyxa"
         */
        public extern static function padLeft(text: string, width: int, pad: string): string;

        /**
         * Padded at the end to exactly the width, as padLeft pads at the start.
         *
         * @param text The text.
         * @param width The width.
         * @param pad What fills.
         * @returns The padded text.
         */
        public extern static function padRight(text: string, width: int, pad: string): string;

        /**
         * The text split at every separator, as a list.
         *
         * @param separator What splits it.
         * @param text The text.
         * @returns The parts.
         */
        public static function splitInto(separator: string, text: string): List<string>
        {
            const found = new List<string>();
            foreach (const part in text.split(separator)) { found.add(part); }
            return found;
        }

        /**
         * The last time `part` appears, or -1. `indexOf` finds the first; searching backwards is what
         * splitting a path on its final separator needs.
         *
         * @param text The text.
         * @param part What is looked for.
         * @returns Where it last starts, or -1.
         */
        public extern static function lastIndexOf(text: string, part: string): int;

        /**
         * Without the white space at the start (Unicode's: spaces of every width, tabs, line endings).
         *
         * Without the white space at the start, or at the end: Unicode's, as `trim()` takes off (spaces of every width,
         * tabs, line endings).
         *
         * @param text The text.
         * @returns The text trimmed.
         */
        public extern static function trimStart(text: string): string;

        /**
         * Without the white space at the end.
         *
         * @param text The text.
         * @returns The text trimmed.
         */
        public extern static function trimEnd(text: string): string;

        /**
         * Like `substring`, but counted from the end when the start is negative and clamped rather than
         * refused - which is what makes `slice(text, 0 - 3, 3)` read as "the last three".
         *
         * @param text The text.
         * @param start From where (negative: from the end).
         * @param count How many code points.
         * @returns The part.
         */
        public extern static function slice(text: string, start: int, count: int): string;

        /**
         * @param text The text.
         * @returns Its code points in reverse.
         */
        public extern static function reverse(text: string): string;

        /**
         * Negative if `a` sorts first, positive if `b` does, zero if they are the same - the shape
         * List.sort wants. By code point; null first.
         *
         * @param a One text.
         * @param b The other.
         * @returns Negative, 0 or positive.
         */
        public extern static function compare(a: string, b: string): int;

        /**
         * Null, empty, or only white space (Unicode's).
         *
         * @param text The text.
         * @returns Whether it is.
         */
        public extern static function isBlankText(text: string): bool;

        /**
         * Split on any line ending (LF, CR, or a CRLF as one); a trailing ending makes no last empty line.
         *
         * @param text The text.
         * @returns Its lines.
         */
        public extern static function lines(text: string): string[];
    }

    /**
     * Text to numbers, with whether it was one.
     *
     * Text to numbers, and the failure that comes with it.
     *
     * `ok` rather than an exception: parsing input that might not be a number is not exceptional, it is
     * the normal case, and a language whose parse throws makes every caller write a try around it.
     *
     * @example
     * let ok = false;
     * const n = Numbers.parseInt(input, out ok);
     */
    public static class Numbers
    {
        /**
         * Exact, and refusing what does not fit: "99999999999" is not an int, "1e5" is a double.
         *
         * @param text The text: a sign and digits.
         * @param ok Whether it was an int.
         * @returns The int, or 0.
         */
        public static function parseInt(text: string, out ok: bool): int
        {
            ok = Numbers.isWhole(text, 32);
            return ok ? (int)Numbers.whole(text) : 0;
        }

        /**
         * A long from text, exactly.
         *
         * @param text The text.
         * @param ok Whether it was a long.
         * @returns The long, or 0.
         */
        public static function parseLong(text: string, out ok: bool): long
        {
            ok = Numbers.isWhole(text, 64);
            return ok ? Numbers.whole(text) : 0L;
        }

        /**
         * A double from text: a sign, digits, a point, an exponent.
         *
         * @param text The text.
         * @param ok Whether it was a double.
         * @returns The double, or 0.
         */
        public static function parseDouble(text: string, out ok: bool): double
        {
            ok = Numbers.isReal(text);
            return ok ? Numbers.real(text) : 0.0;
        }

        /**
         * A double as text with exactly `places` after the point (0 to 100), rounded rather than cut - which is
         * the difference between a score of 1.995 showing as 2.00 and showing as 1.99. Rounded from the double's
         * exact value, an exact half away from zero (0.125 is "0.13"); NaN and the
         * infinities by their names. Fixed width is what a table, a timer and a money column all need, and what
         * `"" + value` cannot give.
         *
         * @param value The number.
         * @param places Digits after the point, 0 to 100.
         * @returns The text.
         * @example
         * Numbers.fixed(1.995, 2)   // "2.00"
         */
        public extern static function fixed(value: double, places: int): string;

        /**
         * A whole number padded to a width, for lining a column up.
         *
         * @param value The number.
         * @param width The width, padded with spaces.
         * @returns The text.
         */
        public static function padded(value: long, width: int): string
        {
            return Strings.padLeft("" + value, width, " ");
        }

        // What the runtime reads numbers with: the invariant rules, '.' for the point, no spaces.
        // `bits`: 8, 32 or 64, the width the whole number must fit
        internal extern static function isWhole(text: string, bits: int): bool;
        internal extern static function whole(text: string): long;
        internal extern static function isReal(text: string): bool;
        internal extern static function real(text: string): double;
    }
}
