module System.Collections
{
    /**
     * A map read but not written.
     *
     * A key-to-value table. `Map` rather than `Dictionary`: it is what the thing is called nearly
     * everywhere, and it is shorter to write where it appears most - a declaration.
     *
     * It is a collection OF ITS ENTRIES, which is why walking one yields a KeyValue and why the same
     * `foreach` works on it as on a list.
     */
    public interface IReadOnlyMap<TKey, TValue> extends IReadOnlyCollection<KeyValue<TKey, TValue>>
    {
        function has(key: TKey): bool;
        function get(key: TKey): TValue;
        function keys(): IReadOnlyList<TKey>;
    }

    /** A map that can be written. */
    public interface IMap<TKey, TValue> extends IReadOnlyMap<TKey, TValue>
    {
        function set(key: TKey, value: TValue);
        function removeKey(key: TKey): bool;
        function clear();
    }
}
