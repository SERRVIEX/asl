module System.Collections
{
    /**
     * Counting and membership: what every collection answers.
     *
     * Counting and membership, which every collection can answer whatever its shape.
     *
     * Split from IList: a method that only needs to know how
     * many there are, and whether one is in there, should not have to take something indexable.
     */
    public interface IReadOnlyCollection<T> extends Iterable<T>
    {
        function count(): int;
        function contains(value: T): bool;
    }

    /** A collection that can be added to and taken from. */
    public interface ICollection<T> extends IReadOnlyCollection<T>
    {
        function add(value: T);
        function remove(value: T): bool;
        function clear();
    }
}
