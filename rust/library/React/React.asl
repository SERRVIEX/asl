// React's element API, as React has it: Children (map, forEach, count, toArray, only), cloneElement,
// isValidElement, createElement, and the Fragment and StrictMode components.
//
//     Children.map(children, (child, i) => <Item key={"i" + i}>{child}</Item>)
//     Children.count(children)
//     cloneElement(<View cls="card" />, { cls: "card chosen" })
module React
{
    import { List } from System.Collections;

    /**
     * React's Children: what a component does with the children it was given.
     *
     * @example
     * Children.map(children, (child, i) => <Item key={"i" + i}>{child}</Item>)
     */
    public static class Children
    {
        /**
         * Each child (arrays and lists flattened; an empty one, null or a bool, handed over as null), through `fn`, as
         * a list of tags: a null result is left out; what `fn` gives back keeps its own key, else it is keyed by where
         * its child was, as React keys them (".0", ".$key", ".3:1" inside a nested array).
         *
         * @param children The children.
         * @param fn Makes what each becomes, from it and its index.
         * @returns The tags.
         */
        public static function map(children: any[], fn: (child: any, index: int) => any): List<Tag>
        {
            const made = new List<Tag>();
            if (children == null) { return made; }
            const flat = new List<any>();
            const paths = new List<string>();
            Children.into(children, ".", flat, paths);
            for (let i = 0; i < flat.count(); i++)
            {
                const result = fn(flat.get(i), i);
                if (result == null) { continue; }
                foreach (const tag in Element.kids([result]))
                {
                    if (tag.key.length == 0) { tag.key = paths.get(i); }
                    made.add(tag);
                }
            }
            return made;
        }

        /**
         * Each child (arrays and lists flattened), through `fn`.
         *
         * @param children The children.
         * @param fn Called with each and its index.
         */
        public static function forEach(children: any[], fn: (child: any, index: int) => void)
        {
            if (children == null) { return; }
            const flat = Children.flatten(children);
            for (let i = 0; i < flat.count(); i++) { fn(flat.get(i), i); }
        }

        /**
         * How many nodes there are: arrays and lists don't count, what is in them does; text, numbers and empty
         * ones (null, bools) do.
         *
         * @param children The children.
         * @returns How many.
         */
        public static function count(children: any[]): int
        {
            return children == null ? 0 : Children.flatten(children).count();
        }

        /**
         * The children flattened into one list of tags, each keyed as `map` keys them, the empty ones left out.
         *
         * @param children The children.
         * @returns The tags.
         */
        public static function toArray(children: any[]): List<Tag>
        {
            return Children.map(children, (child: any, index: int) => child);
        }

        /**
         * The only child, which must be one element: otherwise an exception, as React's.
         *
         * @param children The children.
         * @returns The one.
         */
        public static function only(children: any[]): Tag
        {
            const flat = children == null ? new List<any>() : Children.flatten(children);
            if (flat.count() != 1 || flat.get(0) == null || !(flat.get(0) is Tag))
            {
                throw new InvalidOperationException("React.Children.only expected to receive a single React element child.");
            }
            return (Tag)flat.get(0);
        }

        private static function flatten(children: any[]): List<any>
        {
            const flat = new List<any>();
            Children.into(children, ".", flat, new List<string>());
            return flat;
        }

        // Arrays and lists opened (a bool is an empty node, as null is), each node with its key path: its key
        // ("$key") or its place, joined by ":" inside nested arrays
        private static function into(parts: any[], prefix: string, flat: List<any>, paths: List<string>)
        {
            for (let i = 0; i < parts.length; i++)
            {
                const part = parts[i];
                const name = part is Tag tag && tag.key.length > 0 ? "$" + tag.key : "" + i;
                if (part is List<Tag> tags)
                {
                    let j = 0;
                    foreach (const t in tags)
                    {
                        if (t != null)
                        {
                            flat.add(t);
                            paths.add(prefix + name + ":" + (t.key.length > 0 ? "$" + t.key : "" + j));
                        }
                        j++;
                    }
                    continue;
                }
                if (part is any[] nested) { Children.into(nested, prefix + name + ":", flat, paths); continue; }
                flat.add(part is bool ? null : part);
                paths.add(prefix + name);
            }
        }
    }

    /**
     * Whether a value is an element (what markup makes).
     *
     * @param value Anything.
     * @returns Whether.
     */
    public function isValidElement(value: any): bool { return value is Tag; }

    /**
     * A copy of an element with props laid over its own (a `key` among them its key), and new children when given. A
     * component renders from its tag's props, so a component's copy renders with the new ones.
     *
     * @param element The element.
     * @param props Props laid over its own.
     * @param children New children.
     * @returns The copy.
     * @example
     * cloneElement(<View cls="card" />, { cls: "card chosen" })
     */
    public function cloneElement(element: Tag, props: any = null, ...children: any[]): Tag
    {
        const made = new Tag(element.type, element.key);
        made.make = element.make;
        made.source = element.source;
        const overrides = new List<string>();
        if (props != null)
        {
            foreach (const name in Object.keys(props))
            {
                if (name == "key") { made.key = "" + props[name]; continue; }
                overrides.add(name);
            }
        }
        for (let i = 0; i < element.count(); i++)
        {
            const name = element.nameAt(i);
            if (overrides.contains(name)) { continue; }
            if (name == "children" && children.length > 0) { continue; }
            made.prop(name, element.valueAt(i));
        }
        foreach (const name in overrides) { made.prop(name, props[name]); }
        if (children.length > 0)
        {
            if (element.make != null) { made.prop("children", children); }
            else { made.children = Element.kids(children); }
        }
        else { made.children = element.children; }
        return made;
    }

    /**
     * A component that renders only when its props changed (React.memo): `const FastPrice = memo(Price);` and then
     * `<FastPrice amount={5} />`. Props compared shallowly (Object.is each), or by `arePropsEqual(previous, next)`
     * given a tag each (equal: not rendered). Its own state, a store part it reads or a context still render it.
     *
     * @param component The component.
     * @returns The same component, memoized.
     */
    public function memo<T>(component: T): T { Components.remember(component, null); return component; }

    /**
     * A component that renders only when `arePropsEqual` says its props changed.
     *
     * @param component The component.
     * @param arePropsEqual Whether two tags' props are equal (then it does not render).
     * @returns The same component, memoized.
     */
    public function memo<T>(component: T, arePropsEqual: (previous: Tag, next: Tag) => bool): T
    {
        Components.remember(component, arePropsEqual);
        return component;
    }

    /**
     * An element made by name, as markup makes it: `createElement("view", { cls: "row" }, child)`
     *
     * @param type The type: "view", "text".
     * @param props Its props.
     * @param children Its children.
     * @returns The element.
     */
    public function createElement(type: string, props: any = null, ...children: any[]): Tag
    {
        let key = "";
        if (props != null && props["key"] != null) { key = "" + props["key"]; }
        const made = new Tag(type, key);
        if (props != null)
        {
            foreach (const name in Object.keys(props)) { if (name != "key") { made.prop(name, props[name]); } }
        }
        if (children.length > 0) { made.children = Element.kids(children); }
        return made;
    }

    /** What a Fragment takes. */
    public type FragmentProps = {
        /** Tells it apart from its siblings in a list: `items.map(i => <Fragment key={i.id}>...</Fragment>)`. */
        key?: string,
        /** What it holds. */
        children?: any[],
    };

    /**
     * Children with nothing around them: what `<>...</>` is, written as a tag when it needs a key.
     *
     * @example
     * <Fragment key={row.id}><Cell /><Cell /></Fragment>
     */
    public function Fragment({ key = "", children = null }: FragmentProps): Tag
    {
        const group = Element.group(Element.kids(children));
        group.key = key;
        return group;
    }

    /** What a Suspense takes. */
    public type SuspenseProps = {
        /** Shown while a child waits for a promise. */
        fallback?: Tag,
        /** What it shows once nothing waits. */
        children?: any[],
    };

    /**
     * Its children, or `fallback` while one of them waits for a promise (`use(promise)`); they render again when it
     * settles. (Content already shown is made again after the wait, where React keeps it hidden.).
     *
     * @example
     * <Suspense fallback={<ActivityIndicator />}><Profile id={id} /></Suspense>
     */
    public function Suspense({ fallback = null, children = null }: SuspenseProps): Tag
    {
        const made = new Tag(Element.suspense, "");
        if (fallback != null) { made.prop("fallback", fallback); }
        made.children = Element.kids(children);
        return made;
    }

    /** React's development checks: nothing more here, its children as they are. */
    public function StrictMode({ children = null }: { children?: any[] }): Tag { return Element.group(Element.kids(children)); }
}
