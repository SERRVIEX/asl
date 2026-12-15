module React
{
    import { InvalidOperationException } from System;

    /**
     * A hook was called somewhere a hook cannot know whose state it means - outside a render, or from
     * a handler that ran long after one. Its own type, because it is the mistake this module exists to
     * make impossible to make quietly.
     */
    public class HookOutsideRenderException extends InvalidOperationException
    {
        /**
         * @param message What was called where.
         */
        public HookOutsideRenderException(message: string) { super(message); }
    }

    /**
     * A component named by an element was never registered. Only reachable by building an element by
     * hand: a `<Tag>` writes the name and the body into the registry in the same call.
     */
    public class UnknownComponentException extends InvalidOperationException
    {
        /**
         * @param message Which name.
         */
        public UnknownComponentException(message: string) { super(message); }
    }
}
