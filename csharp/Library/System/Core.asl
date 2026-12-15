module System
{
    // The interfaces every library leans on: the generic ones only, none kept for older
    // non-generic collections.

    /**
     * A type that can be a Map's key or a Set's value: it has getHashCode.
     *
     * A type that can be put in a hash table. The root already declares getHashCode, so every type has
     * one - naming it as an interface is what lets a container REQUIRE it, which is how the call inside
     * the container resolves to the key's own implementation instead of dispatching on the root.
     */
    public interface IHashable
    {
        function getHashCode(): int;
    }

    /**
     * A type that says when two of it are equal: `equals(other)`.
     *
     * Equality that knows what it is comparing. The root's equals takes `any`, which boxes a value type
     * and compares references; this one takes the type itself.
     */
    public interface IEquatable<T>
    {
        function equals(other: T): bool;
    }

    /**
     * A type with an order: `compareTo(other)`, negative, 0 or positive. A list of it sorts by it.
     *
     * Ordering. Negative, zero, positive - the convention every sort in every language uses, because
     * one comparison answering three questions is what makes a sort one pass.
     */
    public interface IComparable<T>
    {
        function compareTo(other: T): int;
    }

    /**
     * A type written as text with a format.
     *
     * Something with a name in text. Separate from toString because a formatter takes options and
     * toString cannot.
     */
    public interface IFormattable
    {
        function format(format: string): string;
    }

    /**
     * Something holding a resource to give back: `dispose()`, which `using` calls.
     *
     * Something holding a resource that has to be given back. `using` calls this.
     */
    public interface IDisposable
    {
        function dispose();
    }
}
