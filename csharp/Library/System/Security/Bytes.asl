module System.Security
{
    /** What every hash here needs: text to UTF-8, and bytes to hex. native, each call one instruction. */
    public static class Bytes
    {
        /**
         * UTF-8 of each code point (a lone surrogate as the three bytes of its own value).
         *
         * @param text The text.
         * @returns Its UTF-8.
         */
        public extern static function utf8(text: string): byte[];

        /**
         * An int's four bytes as lowercase hex, the high byte first or the low byte first.
         *
         * @param value The int.
         * @param bigEndian The high byte first.
         * @returns Eight hex digits.
         */
        public extern static function hex(value: int, bigEndian: bool): string;

        /**
         * Right shift with no sign, which is what a hash is defined in terms of (`>>` keeps the sign).
         *
         * @param value The int.
         * @param by How far.
         * @returns It shifted.
         */
        public extern static function shift(value: int, by: int): int;

        /**
         * Left rotation.
         *
         * @param value The int.
         * @param by How far.
         * @returns It rotated.
         */
        public extern static function rotate(value: int, by: int): int;
    }
}