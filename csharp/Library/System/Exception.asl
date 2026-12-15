module System
{
    /**
     * What everything thrown derives from: `catch (Exception e)` catches all.
     *
     * What everything thrown derives from.
     *
     * One root means a `catch (Exception e)` at the top of a frame catches everything a script can
     * raise, and means every failure carries a message without each type inventing its own field for
     * it: a handler that has to know every
     * possible type is a handler that will miss one.
     *
     * @example
     * try { load(); }
     * catch (Exception e) { Debug.error(e.message()); }
     */
    public class Exception
    {
        // Not assignable on purpose. An exception describes something that already happened, and a handler
        // that edits the description is hiding what did.
        private _message: string;
        private _cause: Exception;

        /**
         * @param message What went wrong.
         */
        public Exception(message: string) { self._message = message; self._cause = null; }

        /**
         * @returns What went wrong.
         */
        public function message(): string { return self._message; }

        /**
         * What this was thrown in response to, when it was. A handler that catches one failure and
         * raises a more meaningful one should not lose the first: the cause is what makes the chain
         * readable at the top.
         *
         * @returns The cause, or null.
         */
        public function cause(): Exception { return self._cause; }

        /**
         * Sets what this was thrown in response to.
         *
         * @param cause The first failure.
         * @returns This exception.
         * @example
         * throw new IOException("save failed").because(e);
         */
        public function because(cause: Exception): Exception { self._cause = cause; return self; }

        /**
         * @returns Its type and message, and its cause's.
         */
        public override function toString(): string
        {
            let text = self.getType().name + ": " + self._message;
            if (self._cause != null) { text = text + "\n  because " + self._cause.toString(); }
            return text;
        }
    }

    /**
     * An argument the method cannot work with. The name of the parameter is in the message, because
     * a caller reading it is looking at a call with several arguments.
     */
    public class ArgumentException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public ArgumentException(message: string) { super(message); }
    }

    /** An index or a key outside what the collection holds. */
    public class OutOfRangeException extends ArgumentException
    {
        /**
         * @param message What went wrong.
         */
        public OutOfRangeException(message: string) { super(message); }
    }

    /**
     * The object is fine and the argument is fine, but not in this order or not in this state -
     * popping an empty stack, reading a map key that is not there.
     */
    public class InvalidOperationException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public InvalidOperationException(message: string) { super(message); }
    }

    /** Text that was supposed to be a number, a date, a URL. */
    public class FormatException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public FormatException(message: string) { super(message); }
    }

    /** A file, a socket, a device: something outside the program said no. */
    public class IOException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public IOException(message: string) { super(message); }
    }

    /** Something given a time to finish in did not: a regular expression past its two seconds. */
    public class TimeoutException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public TimeoutException(message: string) { super(message); }
    }

    // ---- what the runtime itself raises ------------------------------------------------------------
    //
    // These four are thrown by the machine rather than by a `throw`, and they are ordinary exceptions
    // because a script that indexes past the end of an array has
    // made a mistake, and a mistake a handler can catch is one a game can survive. They used to unwind
    // with nothing at all, so `catch (Exception e)` matched none of them and the failure was reported
    // as a bug in the compiler.

    /** Something was null that had to be an object: a field read, a method call, an index. */
    public class NullReferenceException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public NullReferenceException(message: string) { super(message); }
    }

    /**
     * Integer division or remainder by zero. Floating point does not raise this - it produces an
     * infinity or a NaN, which is what IEEE says and what every other language does.
     */
    public class DivideByZeroException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public DivideByZeroException(message: string) { super(message); }
    }

    /** `(Derived)b` where `b` is not one. `as` answers null instead, which is the whole difference. */
    public class InvalidCastException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public InvalidCastException(message: string) { super(message); }
    }

    /** The call stack got too deep - runaway recursion, nearly always. */
    public class StackOverflowException extends Exception
    {
        /**
         * @param message What went wrong.
         */
        public StackOverflowException(message: string) { super(message); }
    }

    /**
     * Reached code that exists but is not finished. Distinct from InvalidOperation because it is a
     * statement about this program rather than about how it was called.
     */
    public class NotImplementedException extends Exception
    {
        /**
         * @param message What went wrong; C#'s words when left out.
         */
        public NotImplementedException(message = "The method or operation is not implemented.") { super(message); }
    }
}
