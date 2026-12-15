module System.Collections
{
    /**
     * Equality and hashing given from outside a type.
     *
     * Equality and hashing supplied from outside the type. A map keyed by a case-insensitive string, or
     * by one field of a struct, needs the comparison to live somewhere other than the key - and this is
     * where it lives.
     */
    public interface IEqualityComparer<T>
    {
        function equals(left: T, right: T): bool;
        function getHashCode(value: T): int;
    }
}
