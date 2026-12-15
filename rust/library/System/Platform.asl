module System
{
    /**
     * The two things a script asks the world for: the time and a seed. Both are native, the same everywhere a
     * script runs; the disk and the network are the host's to grant (File, Directory, fetch).
     */
    public static class Platform
    {
        /**
         * Milliseconds since 1970-01-01 UTC.
         *
         * @returns The milliseconds.
         */
        public extern static function unixMilliseconds(): long;

        /**
         * 62 random bits, always positive. Enough for a Guid's random half and for anything that
         * needs a seed; a host that cares about cryptographic quality binds one that has it.
         *
         * @returns The bits.
         */
        public extern static function randomBits(): long;
    }
}
