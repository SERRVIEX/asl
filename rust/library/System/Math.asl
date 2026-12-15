module System
{
    /**
     * Arithmetic that is not an operator: rounding, trigonometry, interpolation.
     *
     * Arithmetic that is not an operator, all of it native (`Forge/ForgeLibrary.Math.cs`): each call is one native
     * instruction. Doubles and floats alike; a float one rounds to float after every step, as float
     * arithmetic does here.
     *
     * @example
     * const t = Math.clamp01(elapsed / duration);
     * const x = Math.lerp(from, to, Math.smoothStep(0.0, 1.0, t));
     */
    public static class Math
    {
        /**
         * @returns π: 3.14159…
         */
        public static function PI(): double { return 3.14159265358979323846; }

        /**
         * @returns τ, a whole turn in radians: 6.28318…
         */
        public static function tau(): double { return 6.28318530717958647692; }

        /**
         * @returns e: 2.71828…
         */
        public static function E(): double { return 2.71828182845904523536; }

        /**
         * Where floats stop distinguishing. What an "are these the same" comparison should use.
         *
         * @returns 0.00001.
         */
        public static function epsilon(): float { return (float)0.00001; }

        // ---- shape ---------------------------------------------------------------------------------

        /**
         * The magnitude: x without its sign.
         *
         * -x for a negative x; -0 is 0 (the sign cleared, as IEEE has it), and an int's smallest value stays itself (it
         * overflows).
         *
         * @param x The value.
         * @returns Its magnitude.
         */
        public extern static function abs(x: int): int;
        public extern static function abs(x: long): long;
        public extern static function abs(x: float): float;
        public extern static function abs(x: double): double;

        /**
         * The sign.
         *
         * -1, 0 or 1.
         *
         * @param x The value.
         * @returns -1, 0 or 1.
         */
        public extern static function sign(x: int): int;
        public extern static function sign(x: long): int;
        public extern static function sign(x: float): int;
        public extern static function sign(x: double): int;

        /**
         * The smaller of two.
         *
         * The first when they are equal; a NaN goes where the comparison sends it.
         *
         * @param a One.
         * @param b The other.
         * @returns The smaller.
         */
        public extern static function min(a: int, b: int): int;
        public extern static function min(a: long, b: long): long;
        public extern static function min(a: float, b: float): float;
        public extern static function min(a: double, b: double): double;

        /**
         * The smallest of three or more, as JavaScript's `Math.min(...values)` (two: the function above).
         *
         * @param values The values; at least one.
         * @returns The smallest.
         */
        public static function min(...values: int[]): int
        {
            let best = values[0];
            for (let i = 1; i < values.length; i++) { if (values[i] < best) { best = values[i]; } }
            return best;
        }

        /**
         * The smallest of three or more, as JavaScript's `Math.min(...values)` (two: the function above).
         *
         * @param values The values; at least one.
         * @returns The smallest.
         */
        public static function min(...values: double[]): double
        {
            let best = values[0];
            for (let i = 1; i < values.length; i++) { if (values[i] < best) { best = values[i]; } }
            return best;
        }

        /**
         * The larger; the first when they are equal.
         *
         * @param a One.
         * @param b The other.
         * @returns The larger.
         */
        public extern static function max(a: int, b: int): int;
        public extern static function max(a: long, b: long): long;
        public extern static function max(a: float, b: float): float;
        public extern static function max(a: double, b: double): double;

        /**
         * The largest of three or more, as JavaScript's `Math.max(...values)` (two: the function above).
         *
         * @param values The values; at least one.
         * @returns The largest.
         */
        public static function max(...values: int[]): int
        {
            let best = values[0];
            for (let i = 1; i < values.length; i++) { if (values[i] > best) { best = values[i]; } }
            return best;
        }

        /**
         * The largest of three or more, as JavaScript's `Math.max(...values)` (two: the function above).
         *
         * @param values The values; at least one.
         * @returns The largest.
         */
        public static function max(...values: double[]): double
        {
            let best = values[0];
            for (let i = 1; i < values.length; i++) { if (values[i] > best) { best = values[i]; } }
            return best;
        }

        /**
         * x kept between two bounds.
         *
         * `low` below it, `high` above it, else x itself.
         *
         * @param x The value.
         * @param low The least.
         * @param high The most.
         * @returns It, clamped.
         */
        public extern static function clamp(x: int, low: int, high: int): int;
        public extern static function clamp(x: float, low: float, high: float): float;
        public extern static function clamp(x: double, low: double, high: double): double;

        /**
         * x kept between 0 and 1.
         *
         * @param x The value.
         * @returns It, clamped.
         */
        public extern static function clamp01(x: float): float;
        public extern static function clamp01(x: double): double;

        // ---- interpolation -------------------------------------------------------------------------

        /**
         * The point a fraction of the way between two values.
         *
         * Clamped: `from + (to - from) * clamp01(t)`. `lerpUnclamped` is the one that extrapolates, and it
         * is spelled differently because reading past the end of a range is nearly always a mistake.
         *
         * @param from Where t = 0 is.
         * @param to Where t = 1 is.
         * @param t How far, 0 to 1 (clamped).
         * @returns The point between.
         * @example
         * Math.lerp(0.0, 10.0, 0.25)   // 2.5
         */
        public extern static function lerp(from: float, to: float, t: float): float;
        public extern static function lerp(from: double, to: double, t: double): double;

        /**
         * The point a fraction of the way between two values, or past either end.
         *
         * @param from Where t = 0 is.
         * @param to Where t = 1 is.
         * @param t How far (any).
         * @returns The point.
         */
        public extern static function lerpUnclamped(from: float, to: float, t: float): float;
        public extern static function lerpUnclamped(from: double, to: double, t: double): double;

        /**
         * How far a value is between two, 0 to 1.
         *
         * Where `value` sits between the two, as 0..1 (clamped). The inverse of lerp, and 0 when the range
         * is empty rather than a division by zero.
         *
         * @param from The range's start.
         * @param to Its end.
         * @param value The value.
         * @returns 0 to 1.
         */
        public extern static function inverseLerp(from: float, to: float, value: float): float;
        public extern static function inverseLerp(from: double, to: double, value: double): double;

        /**
         * Ease in and out: the cubic `x * x * (3 - 2 * x)` of the clamped t, not a call to cos.
         *
         * @param from Where t = 0 is.
         * @param to Where t = 1 is.
         * @param t How far, 0 to 1.
         * @returns The eased point.
         */
        public extern static function smoothStep(from: float, to: float, t: float): float;
        public extern static function smoothStep(from: double, to: double, t: double): double;

        /**
         * Towards `to` by at most `maxStep`, never past it. What a per-frame movement wants.
         *
         * @param from Where it is.
         * @param to Where it goes.
         * @param maxStep The most it moves.
         * @returns Where it ends up.
         */
        public extern static function moveTowards(from: float, to: float, maxStep: float): float;
        public extern static function moveTowards(from: double, to: double, maxStep: double): double;

        /**
         * 0..length, wrapping - and unlike `%` it is never negative, which is what makes it usable on a
         * coordinate that can go either way. 0 for a length of 0.
         *
         * @param x The value.
         * @param length The length.
         * @returns 0 to length.
         */
        public extern static function repeat(x: float, length: float): float;
        public extern static function repeat(x: double, length: double): double;

        /**
         * 0..length and back again. A triangle wave.
         *
         * @param x The value.
         * @param length The length.
         * @returns 0 to length.
         */
        public extern static function pingPong(x: float, length: float): float;
        public extern static function pingPong(x: double, length: double): double;

        /**
         * Radians to degrees.
         *
         * @param radians An angle in radians.
         * @returns It in degrees.
         */
        public extern static function degrees(radians: float): float;
        public extern static function degrees(radians: double): double;

        /**
         * Degrees to radians.
         *
         * @param degrees An angle in degrees.
         * @returns It in radians.
         */
        public extern static function radians(degrees: float): float;
        public extern static function radians(degrees: double): double;

        /**
         * Floats compare badly. This is the comparison to reach for, and the reason `==` on two computed
         * floats is nearly always a bug: within a millionth of the larger, or eight epsilons.
         *
         * @param a One.
         * @param b The other.
         * @returns Whether they are close enough to be the same.
         */
        public extern static function approximately(a: float, b: float): bool;

        /**
         * Whether two doubles are the same but for rounding: within a billionth of the larger, or 1e-12 near zero.
         *
         * @param a One.
         * @param b The other.
         * @returns Whether they are close enough to be the same.
         */
        public extern static function approximately(a: double, b: double): bool;

        // ---- what libm owns ------------------------------------------------------------------------

        /**
         * The square root.
         *
         * @param x The value.
         * @returns √x (NaN below 0).
         */
        public extern static function sqrt(x: float): float;
        public extern static function sqrt(x: double): double;

        /**
         * The cube root.
         *
         * @param x The value.
         * @returns ∛x.
         */
        public extern static function cbrt(x: double): double;

        /**
         * x to the power y.
         *
         * @param x The base.
         * @param y The power.
         * @returns xʸ.
         */
        public extern static function pow(x: float, y: float): float;
        public extern static function pow(x: double, y: double): double;

        /**
         * e to the power x.
         *
         * @param x The power.
         * @returns eˣ.
         */
        public extern static function exp(x: double): double;

        /**
         * The natural logarithm.
         *
         * @param x The value.
         * @returns ln x.
         */
        public extern static function log(x: double): double;

        /**
         * The logarithm in a base.
         *
         * @param x The value.
         * @param base The base.
         * @returns logₐ x.
         */
        public extern static function log(x: double, base: double): double;

        /**
         * The base-2 logarithm.
         *
         * @param x The value.
         * @returns log₂ x.
         */
        public extern static function log2(x: double): double;

        /**
         * The base-10 logarithm.
         *
         * @param x The value.
         * @returns log₁₀ x.
         */
        public extern static function log10(x: double): double;

        /**
         * The sine.
         *
         * @param x An angle in radians.
         * @returns sin x.
         */
        public extern static function sin(x: float): float;
        public extern static function sin(x: double): double;

        /**
         * The cosine.
         *
         * @param x An angle in radians.
         * @returns cos x.
         */
        public extern static function cos(x: float): float;
        public extern static function cos(x: double): double;

        /**
         * The tangent.
         *
         * @param x An angle in radians.
         * @returns tan x.
         */
        public extern static function tan(x: float): float;
        public extern static function tan(x: double): double;

        /**
         * The arc sine.
         *
         * @param x -1 to 1.
         * @returns The angle in radians.
         */
        public extern static function asin(x: double): double;

        /**
         * The arc cosine.
         *
         * @param x -1 to 1.
         * @returns The angle in radians.
         */
        public extern static function acos(x: double): double;

        /**
         * The arc tangent.
         *
         * @param x The value.
         * @returns The angle in radians.
         */
        public extern static function atan(x: double): double;

        /**
         * The one that knows which quadrant it is in, which is why an angle from a direction uses it.
         *
         * @param y Down (or up) of the direction.
         * @param x Across.
         * @returns The angle in radians, -π to π.
         */
        public extern static function atan2(y: float, x: float): float;
        public extern static function atan2(y: double, x: double): double;

        /**
         * Down to a whole number.
         *
         * @param x The value.
         * @returns The largest whole number not above it.
         */
        public extern static function floor(x: float): float;
        public extern static function floor(x: double): double;

        /**
         * Up to a whole number.
         *
         * @param x The value.
         * @returns The smallest whole number not below it.
         */
        public extern static function ceil(x: float): float;
        public extern static function ceil(x: double): double;

        /**
         * To the nearest whole number.
         *
         * Halves away from zero: 2.5 is 3, -2.5 is -3.
         *
         * @param x The value.
         * @returns The nearest whole number.
         */
        public extern static function round(x: float): float;
        public extern static function round(x: double): double;

        /**
         * Its fraction cut off (toward zero).
         *
         * @param x The value.
         * @returns The whole part.
         */
        public extern static function truncate(x: double): double;

        /**
         * Down to a whole number, as an int.
         *
         * @param x The value.
         * @returns The int.
         */
        public extern static function floorToInt(x: float): int;
        public extern static function floorToInt(x: double): int;

        /**
         * Up to a whole number, as an int.
         *
         * @param x The value.
         * @returns The int.
         */
        public extern static function ceilToInt(x: float): int;
        public extern static function ceilToInt(x: double): int;

        /**
         * To the nearest whole number, as an int (halves away from zero).
         *
         * @param x The value.
         * @returns The int.
         */
        public extern static function roundToInt(x: float): int;
        public extern static function roundToInt(x: double): int;

        /**
         * The floating-point remainder (IEEE's), which `%` is not for doubles.
         *
         * @param x The value.
         * @param y The divisor.
         * @returns The remainder.
         */
        public extern static function mod(x: double, y: double): double;

        /**
         * Whether x is not a number.
         *
         * Not a number, and not infinite. A computed float that came from a division is worth asking
         * about before it spreads.
         *
         * @param x The value.
         * @returns Whether it is NaN.
         */
        public extern static function isNaN(x: double): bool;

        /**
         * @param x The value.
         * @returns Whether it is neither NaN nor infinite.
         */
        public extern static function isFinite(x: double): bool;
    }
}
