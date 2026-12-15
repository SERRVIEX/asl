module System.Security
{
    /**
     * SHA-1, from FIPS 180-4. Native.
     *
     * BROKEN for anything security-shaped: a chosen-prefix collision was demonstrated in 2019 and the
     * cost has only fallen. It is here because git object names, older signatures and a good deal of
     * existing content addressing use it, and reading those requires computing it. Use SHA256.
     */
    public static class SHA1
    {
        /**
         * Lowercase hex of the text's UTF-8.
         *
         * @param text The text.
         * @returns 40 hex digits.
         */
        public extern static function ofText(text: string): string;

        /**
         * The five big-endian words.
         *
         * @param message The bytes.
         * @returns The words.
         */
        public extern static function ofBytes(message: byte[]): int[];
    }
}