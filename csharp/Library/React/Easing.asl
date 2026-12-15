// React Native's Easing: the same functions, the same numbers (Libraries/Animated/Easing.js and bezier.js).
//
//     Easing.out(Easing.cubic)          Easing.inOut(Easing.quad)          Easing.bezier(0.25, 0.1, 0.25, 1)
//     Easing.elastic(2)                 Easing.back(1.5)                   Easing.poly(4)
module React.Native
{
    import { Math } from System;

    /** Time to progress, both 0 to 1 (progress may overshoot). */
    public type EasingFunction = (t: double) => double;

    /** Native (Forge's ForgeLibrary.Easing): each call one instruction, as Math's are. */
    public static class Easing
    {
        /**
         * 0 until t passes 0, then 1.
         *
         * @param n Time.
         * @returns 0 or 1.
         */
        public extern static function step0(n: double): double;

        /**
         * 0 until t reaches 1.
         *
         * @param n Time.
         * @returns 0 or 1.
         */
        public extern static function step1(n: double): double;

        /**
         * Even all the way.
         *
         * @param t Time, 0 to 1.
         * @returns `t`.
         */
        public extern static function linear(t: double): double;

        /**
         * A gentle start: the CSS `ease-in` curve, bezier(0.42, 0, 1, 1).
         *
         * @param t Time, 0 to 1.
         * @returns Progress.
         */
        public extern static function ease(t: double): double;

        /**
         * t²: a slow start.
         *
         * @param t Time, 0 to 1.
         * @returns Progress.
         */
        public extern static function quad(t: double): double;

        /**
         * t³: a slower start.
         *
         * @param t Time, 0 to 1.
         * @returns Progress.
         */
        public extern static function cubic(t: double): double;

        /**
         * A sine's quarter.
         *
         * @param t Time, 0 to 1.
         * @returns Progress.
         */
        public extern static function sin(t: double): double;

        /**
         * A circle's quarter.
         *
         * @param t Time, 0 to 1.
         * @returns Progress.
         */
        public extern static function circle(t: double): double;

        /**
         * Exponential: very slow, then very fast.
         *
         * @param t Time, 0 to 1.
         * @returns Progress.
         */
        public extern static function exp(t: double): double;

        /**
         * Bounces at the end, as a ball dropped.
         *
         * @param t Time, 0 to 1.
         * @returns Progress.
         */
        public extern static function bounce(t: double): double;

        /**
         * t to the power n.
         *
         * @param n The power.
         * @returns The easing.
         */
        public static function poly(n: double): EasingFunction { return (t: double) => Easing.polyAt(t, n); }

        /**
         * A spring that overshoots and settles; more bounciness, more swings.
         *
         * @param bounciness How much it swings (1).
         * @returns The easing.
         * @example
         * Easing.elastic(2)
         */
        public static function elastic(bounciness: double = 1.0): EasingFunction { return (t: double) => Easing.elasticAt(t, bounciness); }

        /**
         * Pulled back a little before going forward.
         *
         * @param s How far back (1.70158).
         * @returns The easing.
         */
        public static function back(s: double = 1.70158): EasingFunction { return (t: double) => Easing.backAt(t, s); }

        /**
         * `poly`'s curve at t. Not for apps.
         *
         * @param t Time.
         * @param n The power.
         * @returns Progress.
         */
        public extern static function polyAt(t: double, n: double): double;

        /**
         * `elastic`'s curve at t. Not for apps.
         *
         * @param t Time.
         * @param bounciness How much it swings.
         * @returns Progress.
         */
        public extern static function elasticAt(t: double, bounciness: double): double;

        /**
         * `back`'s curve at t. Not for apps.
         *
         * @param t Time.
         * @param s How far back.
         * @returns Progress.
         */
        public extern static function backAt(t: double, s: double): double;

        /**
         * A cubic bezier, as CSS's cubic-bezier(x1, y1, x2, y2): its own sample table, worked out in ASL (a native
         * call takes three numbers at most).
         *
         * @param x1 The first control point's x, 0 to 1.
         * @param y1 Its y.
         * @param x2 The second control point's x, 0 to 1.
         * @param y2 Its y.
         * @returns The easing.
         * @example
         * Easing.bezier(0.25, 0.1, 0.25, 1)
         */
        public static function bezier(x1: double, y1: double, x2: double, y2: double): EasingFunction
        {
            return new Bezier(x1, y1, x2, y2).at;
        }

        /**
         * An easing forwards, as it is.
         *
         * @param easing The easing.
         * @returns The same.
         */
        public static function in(easing: EasingFunction): EasingFunction { return easing; }

        /**
         * Run backwards: fast first, slow at the end.
         *
         * @param easing The easing.
         * @returns It backwards.
         * @example
         * Easing.out(Easing.cubic)
         */
        public static function out(easing: EasingFunction): EasingFunction { return (t: double) => 1.0 - easing(1.0 - t); }

        /**
         * Forwards for the first half, backwards for the second.
         *
         * @param easing The easing.
         * @returns It both ways.
         */
        public static function inOut(easing: EasingFunction): EasingFunction
        {
            return (t: double) => t < 0.5 ? easing(t * 2.0) / 2.0 : 1.0 - easing((1.0 - t) * 2.0) / 2.0;
        }
    }

    /**
     * bezier-easing, as React Native has it: a table of samples (kept as floats, as its Float32Array keeps them),
     * then Newton's method, or halving where the curve is flat.
     */
    public class Bezier
    {
        private const newtonIterations: int = 4;
        private const newtonMinSlope: double = 0.001;
        private const subdivisionPrecision: double = 0.0000001;
        private const subdivisionMaxIterations: int = 10;
        private const tableSize: int = 11;
        private const stepSize: double = 0.1;

        private x1: double;
        private y1: double;
        private x2: double;
        private y2: double;
        private samples: float[] = new float[11];

        /**
         * @param x1 The first control point's x, 0 to 1.
         * @param y1 Its y.
         * @param x2 The second control point's x, 0 to 1.
         * @param y2 Its y.
         */
        public Bezier(x1: double, y1: double, x2: double, y2: double)
        {
            if (!(x1 >= 0.0 && x1 <= 1.0 && x2 >= 0.0 && x2 <= 1.0)) { throw new ArgumentException("bezier x values must be in [0, 1] range"); }
            self.x1 = x1;
            self.y1 = y1;
            self.x2 = x2;
            self.y2 = y2;
            if (x1 != y1 || x2 != y2)
            {
                for (let i = 0; i < Bezier.tableSize; i++) { self.samples[i] = (float)Bezier.calc(i * Bezier.stepSize, x1, x2); }
            }
        }

        /**
         * @param x Time, 0 to 1.
         * @returns Progress.
         */
        public function at(x: double): double
        {
            if (self.x1 == self.y1 && self.x2 == self.y2) { return x; }
            if (x == 0.0) { return 0.0; }
            if (x == 1.0) { return 1.0; }
            return Bezier.calc(self.tForX(x), self.y1, self.y2);
        }

        private static function a(a1: double, a2: double): double { return 1.0 - 3.0 * a2 + 3.0 * a1; }
        private static function b(a1: double, a2: double): double { return 3.0 * a2 - 6.0 * a1; }
        private static function c(a1: double): double { return 3.0 * a1; }

        private static function calc(t: double, a1: double, a2: double): double
        {
            return ((Bezier.a(a1, a2) * t + Bezier.b(a1, a2)) * t + Bezier.c(a1)) * t;
        }

        private static function slope(t: double, a1: double, a2: double): double
        {
            return 3.0 * Bezier.a(a1, a2) * t * t + 2.0 * Bezier.b(a1, a2) * t + Bezier.c(a1);
        }

        private function tForX(x: double): double
        {
            let intervalStart = 0.0;
            let current = 1;
            const last = Bezier.tableSize - 1;
            while (current != last && self.samples[current] <= x)
            {
                intervalStart += Bezier.stepSize;
                current++;
            }
            current--;
            const dist = (x - self.samples[current]) / (self.samples[current + 1] - self.samples[current]);
            const guess = intervalStart + dist * Bezier.stepSize;
            const initialSlope = Bezier.slope(guess, self.x1, self.x2);
            if (initialSlope >= Bezier.newtonMinSlope) { return self.newton(x, guess); }
            if (initialSlope == 0.0) { return guess; }
            return self.subdivide(x, intervalStart, intervalStart + Bezier.stepSize);
        }

        private function newton(x: double, guess: double): double
        {
            let t = guess;
            for (let i = 0; i < Bezier.newtonIterations; i++)
            {
                const s = Bezier.slope(t, self.x1, self.x2);
                if (s == 0.0) { return t; }
                t -= (Bezier.calc(t, self.x1, self.x2) - x) / s;
            }
            return t;
        }

        private function subdivide(x: double, from: double, to: double): double
        {
            let a = from;
            let b = to;
            let t = 0.0;
            let currentX = 0.0;
            let i = 0;
            do
            {
                t = a + (b - a) / 2.0;
                currentX = Bezier.calc(t, self.x1, self.x2) - x;
                if (currentX > 0.0) { b = t; } else { a = t; }
                i++;
            } while (Math.abs(currentX) > Bezier.subdivisionPrecision && i < Bezier.subdivisionMaxIterations);
            return t;
        }
    }
}
