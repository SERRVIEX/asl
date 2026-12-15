module System
{
    import { Numbers } from System.Text;

    /**
     * `int`'s statics: `int.parse("42")`, `int.maxValue`.
     *
     * What the number keywords answer: `int.parse("42")`, `int.maxValue`, `double.tryParse(text, out d)`.
     * Each a door onto `Numbers`, which does the reading: Parse throws a FormatException on text that is
     * not one, TryParse says whether it was.
     */
    public static class Int
    {
        /** The largest int: 2147483647. */
        public const maxValue: int = 2147483647;

        /** The smallest int: -2147483648. */
        public const minValue: int = -2147483647 - 1;

        /**
         * An int from text (a sign and digits); a FormatException when it is not one.
         *
         * @param text The text.
         * @returns The int.
         */
        public static function parse(text: string): int
        {
            let ok: bool;
            const value = Numbers.parseInt(text, out ok);
            if (!ok) { throw new FormatException("'" + text + "' is not an int"); }
            return value;
        }

        /**
         * An int from text, if it is one.
         *
         * @param text The text.
         * @param value Gets the int (0 when it is not one).
         * @returns Whether it was one.
         * @example
         * let n = 0;
         * if (int.tryParse(input, out n)) { ... }
         */
        public static function tryParse(text: string, out value: int): bool
        {
            let ok: bool;
            value = Numbers.parseInt(text, out ok);
            return ok;
        }
    }

    /** `long`'s statics: `long.parse`, `long.maxValue`. */
    public static class Long
    {
        /** The largest long. */
        public const maxValue: long = 9223372036854775807L;

        /** The smallest long. */
        public const minValue: long = -9223372036854775807L - 1L;

        /**
         * A long from text; a FormatException when it is not one.
         *
         * @param text The text.
         * @returns The long.
         */
        public static function parse(text: string): long
        {
            let ok: bool;
            const value = Numbers.parseLong(text, out ok);
            if (!ok) { throw new FormatException("'" + text + "' is not a long"); }
            return value;
        }

        /**
         * A long from text, if it is one.
         *
         * @param text The text.
         * @param value Gets the long.
         * @returns Whether it was one.
         */
        public static function tryParse(text: string, out value: long): bool
        {
            let ok: bool;
            value = Numbers.parseLong(text, out ok);
            return ok;
        }
    }

    /** `double`'s statics: `double.parse`, `double.NaN`, `double.isNaN`. */
    public static class Double
    {
        /** The largest double. */
        public const maxValue: double = 1.7976931348623157E+308;

        /** The most negative double. */
        public const minValue: double = -1.7976931348623157E+308;

        /** Infinity. */
        public const positiveInfinity: double = 1.0 / 0.0;

        /** -Infinity. */
        public const negativeInfinity: double = -1.0 / 0.0;

        /** Not a number. */
        public const NaN: double = 0.0 / 0.0;

        /**
         * @param value A double.
         * @returns Whether it is NaN.
         */
        public static function isNaN(value: double): bool { return Math.isNaN(value); }

        /**
         * A double from text (a sign, digits, a point, an exponent; "NaN", "Infinity"); a FormatException when it is
         * not one.
         *
         * @param text The text.
         * @returns The double.
         */
        public static function parse(text: string): double
        {
            let ok: bool;
            const value = Numbers.parseDouble(text, out ok);
            if (!ok) { throw new FormatException("'" + text + "' is not a number"); }
            return value;
        }

        /**
         * A double from text, if it is one.
         *
         * @param text The text.
         * @param value Gets the double.
         * @returns Whether it was one.
         */
        public static function tryParse(text: string, out value: double): bool
        {
            let ok: bool;
            value = Numbers.parseDouble(text, out ok);
            return ok;
        }
    }

    /** `float`'s statics. */
    public static class Float
    {
        /** The largest float. */
        public const maxValue: float = 3.4028235E+38f;

        /** The most negative float. */
        public const minValue: float = -3.4028235E+38f;

        /**
         * A float from text; a FormatException when it is not one.
         *
         * @param text The text.
         * @returns The float.
         */
        public static function parse(text: string): float { return (float)Double.parse(text); }

        /**
         * A float from text, if it is one.
         *
         * @param text The text.
         * @param value Gets the float.
         * @returns Whether it was one.
         */
        public static function tryParse(text: string, out value: float): bool
        {
            let ok: bool;
            value = (float)Numbers.parseDouble(text, out ok);
            return ok;
        }
    }

    /** `bool`'s statics. */
    public static class Bool
    {
        /**
         * true or false from "true" or "false" (any case); a FormatException otherwise.
         *
         * @param text The text.
         * @returns The bool.
         */
        public static function parse(text: string): bool
        {
            let value: bool;
            if (!Bool.tryParse(text, out value)) { throw new FormatException("'" + text + "' is not true or false"); }
            return value;
        }

        /**
         * true or false from text, if it is one.
         *
         * @param text The text.
         * @param value Gets the bool.
         * @returns Whether it was one.
         */
        public static function tryParse(text: string, out value: bool): bool
        {
            value = text == "true" || text == "True";
            return value || text == "false" || text == "False";
        }
    }

    /**
     * `char`'s statics: what a character is, by Unicode.
     *
     * Unicode's answers: a letter, a space, a case of any script.
     */
    public static class Char
    {
        /**
         * @param c A character.
         * @returns Whether it is 0 to 9.
         */
        public static function isDigit(c: char): bool { return c >= '0' && c <= '9'; }

        /**
         * @param c A character.
         * @returns Whether it is a letter, of any script.
         */
        public extern static function isLetter(c: char): bool;

        /**
         * @param c A character.
         * @returns Whether it is a letter or 0 to 9.
         */
        public static function isLetterOrDigit(c: char): bool { return Char.isDigit(c) || Char.isLetter(c); }

        /**
         * @param c A character.
         * @returns Whether it is white space (Unicode's).
         */
        public extern static function isWhiteSpace(c: char): bool;

        /**
         * @param c A character.
         * @returns Whether it is upper case.
         */
        public extern static function isUpper(c: char): bool;

        /**
         * @param c A character.
         * @returns Whether it is lower case.
         */
        public extern static function isLower(c: char): bool;

        /**
         * @param c A character.
         * @returns Whether it is punctuation.
         */
        public extern static function isPunctuation(c: char): bool;

        /**
         * @param c A character.
         * @returns It in upper case.
         */
        public extern static function toUpper(c: char): char;

        /**
         * @param c A character.
         * @returns It in lower case.
         */
        public extern static function toLower(c: char): char;
    }
}
