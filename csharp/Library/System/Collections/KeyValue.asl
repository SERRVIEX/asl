module System.Collections
{
    /**
     * One entry of a map: its key and its value.
     *
     * One entry of a map. Two fields, in this order, which is what lets
     * `foreach (const [key, value] in map)` destructure it.
     *
     * A struct: an entry is a value, and walking a map allocates nothing per entry. It could not be
     * one until generic types were monomorphised - a layout computed once for every argument cannot
     * place a `TKey` that is an int in one instantiation and a string in another.
     */
    public struct KeyValue<TKey, TValue>
    {
        /** The key. */
        public key: TKey;

        /** Its value. */
        public value: TValue;
    }
}
