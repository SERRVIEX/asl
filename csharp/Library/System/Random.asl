module System
{
    import { List } from System.Collections;
    import { IndexOutOfRange } from System.Collections;

    /**
     * Random numbers: ranges, chances, shapes, shuffles. Seedable, so a run can be repeated.
     *
     * Random numbers, and the shapes people actually want them in. The generator is native
     * (`Forge/ForgeLibrary.System.cs`): each call one native instruction.
     *
     * splitmix64: add a constant to the state, then avalanche it. It is what everything else seeds from for a
     * reason - the state advance cannot degenerate (a counter has no bad seeds and no short cycles), and the mixing
     * passes the statistical suites. Every number it produces is 64 fresh bits over a full 2^64 period.
     *
     * The state stays in this object, which is what keeps a `Random` an ordinary instance: two of them never
     * interfere, either is reproducible from its seed, and nothing has to be freed.
     *
     * NOT for keys or tokens. It is fast, seedable and reproducible - which are exactly the properties that make it
     * unsuitable for anything an attacker gets to see. `Guid.newV4()` and `Platform.randomBits()` are where that
     * question goes.
     *
     * @example
     * const roll = Random.shared.range(1, 7);          // 1 to 6
     * if (Random.shared.chance(0.1f)) { dropRare(); }
     * const rng = new Random(seed);                    // the same sequence every run
     */
    public class Random
    {
        private state: long;

        /** Seeded from the clock, so two runs differ. `new Random(seed)` when they should not. */
        public Random()
        {
            self.state = Platform.unixMilliseconds() ^ Platform.randomBits();
        }

        /**
         * The seed IS the state. A caller passing 0 gets a perfectly good sequence, which is not true of every
         * generator and is the reason this one was chosen for seeding the others.
         *
         * @param seed The seed.
         */
        public Random(seed: long)
        {
            self.state = seed;
        }

        /** The shared one: a game that never cares about reproducibility uses this and never makes an instance. */
        public static shared: Random { public get { return Random._shared; } }
        private static _shared: Random = new Random();

        /**
         * @returns Its state now (a Random made from it goes on the same).
         */
        public function seed(): long { return self.state; }

        // ---- the generator -----------------------------------------------------------------------

        /**
         * 64 fresh bits.
         *
         * @returns The bits.
         */
        public extern function nextLong(): long;

        /**
         * The whole 32-bit range, negatives included. `range` is what a caller usually wants.
         *
         * @returns The int.
         */
        public extern function nextInt(): int;

        /**
         * [0, 1). The top 53 bits, which is every bit a double can hold - so no value is twice as likely as its
         * neighbour, which is what a multiply of a smaller integer would give.
         *
         * @returns 0 to below 1.
         */
        public extern function nextDouble(): double;

        /**
         * A float from 0 to below 1.
         *
         * @returns The float.
         */
        public extern function value(): float;

        /**
         * @returns true or false, even odds.
         */
        public extern function nextBool(): bool;

        /**
         * @returns 0 to 255.
         */
        public extern function nextByte(): byte;

        // ---- ranges -------------------------------------------------------------------------------

        /**
         * A whole number from min to below max.
         *
         * [min, max) - the upper bound is NOT included. An empty or backwards range answers `min` rather than
         * throwing: a range computed from data is empty sometimes, and a crash is not a useful reaction to that.
         * Any width: `range(int.minValue, int.maxValue)` spreads over all of it.
         *
         * @param min The least.
         * @param max One past the most.
         * @returns The number.
         * @example
         * rng.range(1, 7)   // a die: 1 to 6
         */
        public extern function range(min: int, max: int): int;
        public extern function range(min: long, max: long): long;

        /**
         * A number from min to max, both included.
         *
         * [min, max] - the upper bound IS included, as a float range's is. The two differ and it is a genuine
         * trap, so it is said plainly in both places.
         *
         * @param min The least.
         * @param max The most.
         * @returns The number.
         */
        public extern function range(min: float, max: float): float;
        public extern function range(min: double, max: double): double;

        /**
         * True this often. `chance(0)` never, `chance(1)` always.
         *
         * @param probability 0 to 1.
         * @returns Whether it happened.
         */
        public extern function chance(probability: float): bool;

        /**
         * Bell-shaped rather than flat: Box-Muller.
         *
         * @param options `mean` (0) and `deviation` (1).
         * @returns The number.
         */
        public extern function gaussian({ mean = 0, deviation = 1 }: { mean?: float, deviation?: float }): float;

        // ---- shapes -------------------------------------------------------------------------------
        //
        // Every one of these is uniform over the shape, which is the part that is easy to get wrong. Picking an
        // angle and a radius uniformly clusters points at the centre; picking three angles clusters them at the
        // poles.

        /**
         * Uniform in the unit disc: pick in the square, drop what falls outside (four throws in five land).
         *
         * @param x Gets across.
         * @param y Gets down.
         */
        public function insideUnitCircle(out x: float, out y: float)
        {
            while (true)
            {
                const a: float = (float)(self.nextDouble() * 2 - 1);
                const b: float = (float)(self.nextDouble() * 2 - 1);
                if (a * a + b * b <= 1) { x = a; y = b; return; }
            }
        }

        /**
         * A point on the unit circle, uniform.
         *
         * @param x Gets across.
         * @param y Gets down.
         */
        public function onUnitCircle(out x: float, out y: float)
        {
            const angle: float = (float)(self.nextDouble() * 6.28318530717958647692);
            x = Math.cos(angle);
            y = Math.sin(angle);
        }

        /**
         * Uniform in the unit ball: half the cube is inside the sphere, so two throws on average.
         *
         * @param x Gets x.
         * @param y Gets y.
         * @param z Gets z.
         */
        public function insideUnitSphere(out x: float, out y: float, out z: float)
        {
            while (true)
            {
                const a: float = (float)(self.nextDouble() * 2 - 1);
                const b: float = (float)(self.nextDouble() * 2 - 1);
                const c: float = (float)(self.nextDouble() * 2 - 1);
                if (a * a + b * b + c * c <= 1) { x = a; y = b; z = c; return; }
            }
        }

        /**
         * Uniform on the sphere's surface. Archimedes: a uniform height and a uniform angle around the axis.
         *
         * @param x Gets x.
         * @param y Gets y.
         * @param z Gets z.
         */
        public function onUnitSphere(out x: float, out y: float, out z: float)
        {
            const height: float = (float)(self.nextDouble() * 2 - 1);
            const around: float = (float)(self.nextDouble() * 6.28318530717958647692);
            const ring = Math.sqrt(1 - height * height);
            x = ring * Math.cos(around);
            y = ring * Math.sin(around);
            z = height;
        }

        /**
         * Uniform in an axis-aligned box.
         *
         * @param sizeX Its width.
         * @param sizeY Its height.
         * @param sizeZ Its depth.
         * @param x Gets x.
         * @param y Gets y.
         * @param z Gets z.
         */
        public function insideBox(sizeX: float, sizeY: float, sizeZ: float, out x: float, out y: float, out z: float)
        {
            x = self.range(0, sizeX);
            y = self.range(0, sizeY);
            z = self.range(0, sizeZ);
        }

        /**
         * Uniform on a cube centred on the origin - what scattering inside a chunk wants.
         *
         * @param half Half its side.
         * @param x Gets x.
         * @param y Gets y.
         * @param z Gets z.
         */
        public function insideCube(half: float, out x: float, out y: float, out z: float)
        {
            x = self.range(-half, half);
            y = self.range(-half, half);
            z = self.range(-half, half);
        }

        // ---- collections ---------------------------------------------------------------------------

        /**
         * Shuffles a list where it lies.
         *
         * Fisher-Yates, in place. Each element is equally likely to end anywhere, which the "sort by a random key"
         * trick is not.
         *
         * @param items The list.
         */
        public function shuffle<T>(items: List<T>)
        {
            for (let i = items.count() - 1; i > 0; i = i - 1)
            {
                const j = self.range(0, i + 1);
                const held = items[i];
                items[i] = items[j];
                items[j] = held;
            }
        }

        /**
         * One item of a list, each as likely.
         *
         * Throws on an empty list rather than answering a zero: there is no element to have picked.
         *
         * @param items The list.
         * @returns The item.
         */
        public function pick<T>(items: List<T>): T
        {
            if (items == null || items.count() == 0)
            {
                throw new IndexOutOfRange("nothing to pick from");
            }
            return items[self.range(0, items.count())];
        }

        /**
         * An index, chosen in proportion to its weight. Negative weights count as zero; all-zero weights answer 0
         * rather than dividing by nothing.
         *
         * @param weights Each index's weight.
         * @returns The index picked.
         * @example
         * const i = rng.weightedPick(new List<float> { 70.0f, 25.0f, 5.0f });   // common, rare, epic
         */
        public function weightedPick(weights: List<float>): int
        {
            let total: float = 0;
            for (let i = 0; i < weights.count(); i = i + 1)
            {
                if (weights[i] > 0) { total = total + weights[i]; }
            }
            if (total <= 0) { return 0; }

            const target = self.range(0, total);
            let seen: float = 0;
            for (let i = 0; i < weights.count(); i = i + 1)
            {
                if (weights[i] <= 0) { continue; }
                seen = seen + weights[i];
                if (target < seen) { return i; }
            }
            return weights.count() - 1;
        }

        // ---- characters ----------------------------------------------------------------------------

        /**
         * One of the alphabet's characters; a space when there are none.
         *
         * @param alphabet The characters.
         * @returns One of them.
         */
        public extern function nextChar(alphabet: string): char;

        /**
         * A string of them. The default alphabet is the one that survives being copied out of a terminal and
         * pasted into a file name.
         *
         * @param length How long.
         * @param options `alphabet`.
         * @returns The text.
         */
        public extern function nextString(length: int, {
            alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789",
        }: { alphabet?: string }): string;

        /**
         * Random bytes into a buffer.
         *
         * Fills a buffer in ONE call, however big it is.
         *
         * @param buffer The buffer.
         */
        public extern function fill(buffer: byte[]);
    }
}
