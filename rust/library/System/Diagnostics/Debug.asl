module System.Diagnostics
{
    import { Exception } from System;
    import { StringBuilder } from System.Text;


    /**
     * Messages from a running script, to the host's log.
     *
     * Named for what it is used for rather than for what it does: `Debug.log` is
     * the first thing anybody writes in a new script, and it should not require choosing a logger, a
     * category and a sink first.
     *
     * @example
     * Debug.log("loaded " + count);
     * Debug.warn("no save");
     */
    public static class Debug
    {
        // One call for every level, because a host binds one thing (`System.Diagnostics.Debug.write`) and decides
        // for itself how a warning differs from an error. 1 info, 2 warning, 3 error.
        private extern static function write(level: int, message: string);

        private static enabled: bool = true;

        /**
         * Off in a shipped build, and one branch when it is. Formatting the message is what costs -
         * building a string to throw it away is most of what makes logging expensive - so a caller in
         * a hot loop asks first.
         *
         * @returns Whether log and warn are written.
         */
        public static function isEnabled(): bool { return Debug.enabled; }

        /**
         * Turns log and warn on or off (errors are always written).
         *
         * @param enabled Whether.
         */
        public static function setEnabled(enabled: bool) { Debug.enabled = enabled; }

        /**
         * Writes a message.
         *
         * @param message The message: any value, written as text is (`Debug.log(3)`, `Debug.log(list)`): what its `toString` gives.
         */
        public static function log(message: object)
        {
            if (Debug.enabled) { Debug.write(1, $"{message}"); }
        }

        /**
         * Writes a warning.
         *
         * @param message The warning: any value, written as text is (`Debug.log(3)`, `Debug.log(list)`): what its `toString` gives.
         */
        public static function warn(message: object)
        {
            if (Debug.enabled) { Debug.write(2, $"{message}"); }
        }

        /**
         * Writes an error, even in a shipped build.
         *
         * @param message The error: any value, written as text is.
         */
        public static function error(message: object)
        {
            // Errors are not silenced. A build that hides its failures is a build nobody can debug.
            Debug.write(3, $"{message}");
        }

        /**
         * An exception with its cause chain, which is the thing a handler usually wants to say.
         *
         * @param thrown The exception.
         */
        public static function exception(thrown: Exception)
        {
            Debug.write(3, thrown.toString());
        }

        /**
         * Throws an AssertionFailed when a condition does not hold.
         *
         * Fails loudly when it does not hold. A condition that is merely logged is a condition that
         * gets ignored, and the point of asserting is to stop.
         *
         * @param condition What must hold.
         * @param message What it means.
         */
        public static function assert(condition: bool, message: string)
        {
            if (condition) { return; }
            throw new AssertionFailed(message);
        }
    }

    /** What Debug.assert throws. */
    public class AssertionFailed extends System.Exception
    {
        /**
         * @param message What did not hold.
         */
        public AssertionFailed(message: string) { super(message); }
    }
}
