module System
{
    // A function as a value, without declaring a delegate for it: Func and Action.
    //
    // `Func` gives something back, its last type argument; `Action` does not. Up to four arguments,
    // which is as many as a function anyone passes around takes. A delegate of your own is still the
    // better name when the shape means something (`Comparison`, `Handler`); these are for the rest.

    /** A function of nothing giving a value: `() => T`. */
    public type Func<TResult> = () => TResult;

    /** A function of one argument giving a value: `(a) => R`. */
    public type Func<T1, TResult> = (a: T1) => TResult;

    /** A function of two arguments giving a value. */
    public type Func<T1, T2, TResult> = (a: T1, b: T2) => TResult;

    /** A function of three arguments giving a value. */
    public type Func<T1, T2, T3, TResult> = (a: T1, b: T2, c: T3) => TResult;

    /** A function of four arguments giving a value. */
    public type Func<T1, T2, T3, T4, TResult> = (a: T1, b: T2, c: T3, d: T4) => TResult;

    /** A function of nothing giving nothing: `() => void`. */
    public type Action = () => void;

    /** A function of one argument giving nothing. */
    public type Action<T1> = (a: T1) => void;

    /** A function of two arguments giving nothing. */
    public type Action<T1, T2> = (a: T1, b: T2) => void;

    /** A function of three arguments giving nothing. */
    public type Action<T1, T2, T3> = (a: T1, b: T2, c: T3) => void;

    /** A function of four arguments giving nothing. */
    public type Action<T1, T2, T3, T4> = (a: T1, b: T2, c: T3, d: T4) => void;

    /**
     * Not for apps: the compiler makes them.
     *
     * Where a variable lives once an anonymous function shares it: `let count = 0; const inc = () => {
     * count = count + 1; };` keeps `count` in one of these, and the function and its maker both read
     * and write the same `value`. The compiler makes them; only a variable that a function captures
     * and something writes gets one, so a variable merely read stays a plain copy.
     */
    public final class Captured<T>
    {
        /** The variable's value. */
        public value: T;

        /** Holding the type's default. */
        public Captured() { }

        /**
         * @param value Its first value.
         */
        public Captured(value: T) { self.value = value; }
    }
}
