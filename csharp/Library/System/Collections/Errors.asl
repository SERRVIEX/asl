module System.Collections
{
    import { OutOfRangeException, InvalidOperationException } from System;

    /**
     * An index past either end of a list.
     *
     * The two failures a collection has. Both derive from Exception through the general kinds, so a
     * caller can catch exactly this, or anything out of range, or anything at all.
     */
    public class IndexOutOfRange extends OutOfRangeException
    {
        /**
         * @param message Which index.
         */
        public IndexOutOfRange(message: string) { super(message); }
    }

    /** A key a map does not have, read with `get` (`getOr` and `tryGet` do not throw). */
    public class KeyNotFound extends InvalidOperationException
    {
        /**
         * @param message Which key.
         */
        public KeyNotFound(message: string) { super(message); }
    }
}
