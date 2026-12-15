module System.Security
{
    /**
     * CRC-32, the one zip, png and gzip use. Not a hash in the security sense and never claimed to be:
     * it detects a corrupted byte, and anyone who can choose the input can choose the checksum. Native.
     *
     * @example
     * CRC32.hexOfText("hello")
     */
    public static class CRC32
    {
        /**
         * Of the text's UTF-8.
         *
         * @param text The text.
         * @returns The checksum.
         */
        public extern static function ofText(text: string): int;

        /**
         * The checksum of bytes.
         *
         * @param message The bytes.
         * @returns The checksum.
         */
        public extern static function ofBytes(message: byte[]): int;

        /**
         * As eight lowercase hex digits, high byte first.
         *
         * @param text The text.
         * @returns The hex.
         */
        public extern static function hexOfText(text: string): string;
    }
}