module System
{
    /**
     * Numbers as text in a given shape.
     *
     * Numbers as text in a given shape: format strings ("0.00", "F2", "N0", "P1", "X8", "D3",
     * "E2"), always with '.' for the decimal point whatever the machine's language - a save file or a
     * score line must read the same everywhere. `$"{x:0.00}"` and `$"{name,10}"` come here.
     *
     * @example
     * Format.of(3.14159, "0.00")   // "3.14"
     * Format.of(1234567, "N0")     // "1,234,567"
     */
    public static class Format
    {
        /**
         * A number as text in a format: "0.00", "F2", "N0", "P1", "X8", "D3", "E2".
         *
         * @param value The number.
         * @param format The format.
         * @returns The text.
         */
        public static function of(value: double, format: string): string { return Format.ofReal(value, format); }
        public static function of(value: float, format: string): string { return Format.ofReal((double)value, format); }
        public static function of(value: long, format: string): string { return Format.ofWhole(value, format); }
        public static function of(value: int, format: string): string { return Format.ofWhole((long)value, format); }

        /**
         * Text as it is (a format says nothing to it).
         *
         * @param value The text.
         * @param format Ignored.
         * @returns The text.
         */
        public static function of(value: string, format: string): string { return value; }

        /**
         * A width as in `{x,8}`: positive pads on the left (right-aligned), negative on the right.
         *
         * @param text The text.
         * @param width The width (negative: padded on the right).
         * @returns The text padded.
         */
        public extern static function aligned(text: string, width: int): string;

        // the native formatting, one binding each
        private extern static function ofReal(value: double, format: string): string;
        private extern static function ofWhole(value: long, format: string): string;
    }
}
