module System
{
    /**
     * A 128-bit identifier.
     *
     * A 128-bit identifier, held as two longs because that is what it is. Made and written natively.
     *
     * Two versions, and they answer different questions:
     *
     * v4 - 122 random bits (the platform's cryptographic ones). Unguessable, and unordered: a million of
     * them inserted into a sorted index land in a million random places, so the index fragments and
     * every insert is a page fault somewhere new.
     *
     * v7 - 48 bits of Unix milliseconds, then 74 random. Sorts by when it was made, which keeps an
     * index dense and makes "the newest thousand" a range rather than a scan. RFC 9562 added
     * it for exactly that, and it is what a key should be unless it must also be unguessable.
     *
     * @example
     * const id = Guid.newV7();
     * const key = id.toString();   // "0192f7a8-..."
     */
    public struct Guid
    {
        /** Its first 64 bits. */
        public high: long;

        /** Its last 64 bits. */
        public low: long;

        /**
         * 8-4-4-4-12 lowercase hex, most significant digit first, which is the only spelling anything reads back.
         *
         * @returns The text.
         */
        public override function toString(): string { return Guid.text(self.high, self.low); }

        /**
         * @param other Another Guid.
         * @returns Whether they are the same.
         */
        public function equals(other: Guid): bool { return self.high == other.high && self.low == other.low; }

        /**
         * @returns Whether it is all zeros.
         */
        public function isEmpty(): bool { return self.high == 0 && self.low == 0; }

        /**
         * A random one: unguessable, unordered.
         *
         * @returns The Guid.
         */
        public static function newV4(): Guid
        {
            let made: Guid;
            made.high = Guid.randomHigh(4);
            made.low = Guid.randomLow();
            return made;
        }

        /**
         * One that sorts by when it was made: what a key should be.
         *
         * Time first, so two made in order sort in order.
         *
         * @returns The Guid.
         */
        public static function newV7(): Guid
        {
            let made: Guid;
            made.high = Guid.timeHigh();
            made.low = Guid.randomLow();
            return made;
        }

        /**
         * The 48-bit timestamp a v7 carries. Zero for any other version, which is what makes it worth
         * asking rather than assuming.
         *
         * @returns Unix milliseconds, or 0.
         */
        public function timeMilliseconds(): long
        {
            if (self.version() != 7) { return 0; }
            return (self.high >> 16) & 0xFFFFFFFFFFFF;
        }

        /**
         * @returns Its version: 4, 7.
         */
        public function version(): int { return (int)((self.high >> 12) & 0xF); }

        // Random bits, the version in bits 12..15
        private extern static function randomHigh(version: int): long;
        // Random bits, the top two RFC 9562's variant (10)
        private extern static function randomLow(): long;
        // 48 bits of Unix milliseconds, version 7, then 12 random bits
        private extern static function timeHigh(): long;
        private extern static function text(high: long, low: long): string;
    }
}