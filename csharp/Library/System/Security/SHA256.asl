module System.Security
{
    /**
     * SHA-256, from FIPS 180-4. native: the platform's, a hundred times what the same bit arithmetic does in
     * the language.
     *
     * This is the one to reach for. MD5 and SHA1 are here for reading old formats; both have practical
     * collisions and neither should carry anything that matters.
     *
     * @example
     * const digest = SHA256.ofText(save);   // 64 hex digits
     */
    public static class SHA256
    {
        /**
         * Lowercase hex of the text's UTF-8, which is what every tool prints and every test vector is written in.
         *
         * @param text The text.
         * @returns 64 hex digits.
         */
        public extern static function ofText(text: string): string;

        /**
         * The eight big-endian words.
         *
         * @param message The bytes.
         * @returns The words.
         */
        public extern static function ofBytes(message: byte[]): int[];
    }
}