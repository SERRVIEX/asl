module React
{
    import { List } from System.Collections;

    /**
     * A component is a function: `<Slot item={x} key="s1" />` is a tag of type "Slot" holding its props (item) and the
     * call that renders it, which reads them from the tag being rendered (`Components.prop("item")`), as React renders
     * a function component from its element's props. The props are the tag's alone: memo compares them, cloneElement
     * replaces them. It renders when the reconciler reaches it, with hooks of its own.
     */
    public static class Components
    {
        /** Renders a component's tag. */
        public type Make = () => Tag;

        /** The tag whose component is rendering now: what its call reads its props from. */
        public static current: Tag = null;

        // The functions memo() made memoized, with their own comparers (null for the shallow one)
        private static memoized: List<any> = new List<any>();
        private static comparers: List<(previous: Tag, next: Tag) => bool> = new List<(previous: Tag, next: Tag) => bool>();

        /**
         * A component's tag; the compiler adds its props (.prop(name, value)) and, for a function held in a value, the
         * function (.from(fn)). Rendered later, by the reconciler.
         *
         * @param name The component's name.
         * @param key Its key.
         * @param make Its call.
         * @returns Its tag.
         */
        public static function use(name: string, key: string, make: Make): Tag
        {
            const tag = new Tag(name, key);
            tag.make = make;
            return tag;
        }

        /**
         * One prop of the tag rendering now.
         *
         * @param name The prop.
         * @returns Its value, or null.
         */
        public static function prop(name: string): any { return Components.current == null ? null : Components.current.get(name); }

        /**
         * Renders a component's tag: its call, reading its props from it.
         *
         * @param tag The tag.
         * @returns What it renders.
         */
        public static function render(tag: Tag): Tag
        {
            const was = Components.current;
            Components.current = tag;
            try { return tag.make(); }
            finally { Components.current = was; }
        }

        /**
         * Markup with its components rendered all the way down, as React's renderToStaticMarkup renders it: for a tree
         * built as a document (none of its components may use a hook: there is no fiber to keep their state).
         *
         * @param tag The markup.
         * @returns It with only host elements.
         */
        public static function expand(tag: Tag): Tag
        {
            if (tag == null) { return null; }
            if (tag.make != null)
            {
                const made = Components.expand(Components.render(tag));
                if (made != null && tag.key.length > 0) { made.key = tag.key; }
                return made;
            }
            if (tag.children != null)
            {
                const kids = new List<Tag>();
                foreach (const child in tag.children)
                {
                    const expanded = Components.expand(child);
                    if (expanded != null) { kids.add(expanded); }
                }
                tag.children = kids;
            }
            return tag;
        }

        /**
         * Marks a function memoized (what memo does). Not for apps.
         *
         * @param component The function.
         * @param compare Its comparer, or null for the shallow one.
         */
        public static function remember(component: any, compare: (previous: Tag, next: Tag) => bool)
        {
            if (Components.memoized.indexOf(component) >= 0) { return; }
            Components.memoized.add(component);
            Components.comparers.add(compare);
        }

        /**
         * Whether a tag's component was memoized and its props are the same as the tag it rendered last.
         *
         * @param previous The tag it rendered last.
         * @param next The new one.
         * @returns Whether it may skip rendering.
         */
        public static function unchanged(previous: Tag, next: Tag): bool
        {
            if (previous == null || next.source == null || previous.source != next.source) { return false; }
            const at = Components.memoized.indexOf(next.source);
            if (at < 0) { return false; }
            const compare = Components.comparers.get(at);
            if (compare != null) { return compare(previous, next); }
            return Components.shallowEqual(previous, next);
        }

        /**
         * React's shallowEqual on props: the same names, each value Object.is the same (numbers and text by value,
         * anything else by being the same object).
         *
         * @param previous One tag.
         * @param next Another.
         * @returns Whether their props are the same.
         */
        public static function shallowEqual(previous: Tag, next: Tag): bool
        {
            if (previous.count() != next.count()) { return false; }
            for (let i = 0; i < next.count(); i++)
            {
                const name = next.nameAt(i);
                const was: any = previous.get(name);
                const now: any = next.valueAt(i);
                if (was != now) { return false; }
                if (was == null && !previous.has(name)) { return false; }
            }
            return true;
        }
    }
}
