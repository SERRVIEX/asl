module System
{
    /**
     * What every attribute is: a class extending this one, as in C#. `@Tag("mob")` on a declaration makes a `Tag` the
     * way `new Tag("mob")` would, and reflection gives it back (`typeof(Mob).getAttribute<Tag>()`).
     *
     * @example
     * class Tag extends Attribute
     * {
     *     public name: string;
     *     public weight = 1;
     *     public Tag(name: string) { self.name = name; }
     * }
     *
     * @Tag("mob", weight: 2)
     * class Mob { }
     */
    public abstract class Attribute { }

    // ---- attributes the COMPILER reads -----------------------------------------------------------
    //
    // Every other attribute in a program is data: the compiler stores it and reflection reads it back.
    // These four are different - the compiler acts on them - and that is the only reason they live in
    // the standard library rather than in whatever program wants them.
    //
    // Which is also why they are so few. An attribute the compiler ignores is worth nothing and costs
    // a name; one it acts on has to earn its place by changing what a program does.

    /**
     * `@Inline`: paste this method's answer at the call site instead of calling it.
     *
     * Only for a method whose body is one `return <expression>;` - which is what an accessor, a small
     * piece of arithmetic and a one-line helper are. The arguments are still evaluated once each, in
     * the order they were written; what disappears is the frame, and a frame costs about as much as
     * thirty instructions.
     *
     * Refused, silently and on purpose, for anything where it would change what the program means: a
     * virtual, abstract or overriding method, an interface's, a struct's instance method, a generic one,
     * one taking `ref`, `out` or the rest, an iterator, an async method, one whose answer makes a function,
     * reaches `super` or awaits, and a method that reaches itself (its inner call is a call). A hint that cannot be honoured is not an error - `@Inline` says
     * "if you can".
     */
    public class Inline extends Attribute { }

    /**
     * `@Obsolete` or `@Obsolete("use Modern instead")`: this should not be used any more.
     *
     * This exists but should not be used any more, and here is what to use instead. Reported at every
     * use, so the message arrives while the call is still on screen.
     *
     * Two constructors, because both shapes are worth writing: `@Obsolete` when there is nothing to
     * add, and `@Obsolete("use Modern instead")` when there is. An attribute's constructors say what
     * its arguments are - how many, in what order, and which may be left out.
     */
    public class Obsolete extends Attribute
    {
        /** What to use instead. */
        public instead: string;

        /** With nothing to add. */
        public Obsolete() { self.instead = ""; }

        /**
         * @param instead What to use instead.
         */
        public Obsolete(instead: string) { self.instead = instead; }
    }

    /**
     * `@Sequential`: the fields laid out in the order written.
     *
     * The fields of the struct it is written on are laid out in the order they are WRITTEN, with no packing by width.
     * What a struct crossing to the host needs: the two sides have to agree, and "declaration order" is the
     * only rule both of them can state.
     */
    public class Sequential extends Attribute { }
}
