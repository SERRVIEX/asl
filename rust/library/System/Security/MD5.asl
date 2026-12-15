module System.Security
{
    /**
     * MD5, from RFC 1321. Native.
     *
     * BROKEN for anything security-shaped. Collisions can be produced on a laptop in seconds, and have
     * been used to forge certificates. It is here to read formats that already use it - old asset
     * pipelines, package manifests, ETags - and for checksums where the only adversary is a corrupt
     * disk. Use SHA256 for anything else.
     */
    public static class MD5
    {
        /**
         * Lowercase hex of the text's UTF-8.
         *
         * @param text The text.
         * @returns 32 hex digits.
         */
        public extern static function ofText(text: string): string;

        /**
         * The four words, each little-endian: MD5's output order, which is why its digests look
         * byte-swapped next to SHA's.
         *
         * @param message The bytes.
         * @returns The words.
         */
        public extern static function ofBytes(message: byte[]): int[];
    }
}