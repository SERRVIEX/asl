module React
{
    import { List } from System.Collections;

    /**
     * What markup makes: `<div cls="slot" onClick={pick}>{text}</div>` is a
     * Tag - its type, its key, its props (the values themselves: numbers, text, functions, objects), its
     * children. A component's tag carries the call that makes it (`Make`), and so the
     * function. Nothing is serialized: a tag is compared by being the same object, then prop by prop.
     */
    public class Tag
    {
        /** Its type: "view", "text", a component's name. */
        public type: string;

        /** Its key among its siblings ("" when none). */
        public key: string = "";

        /** A component's call that renders it; null for a host element. */
        public make: Components.Make;

        /**
         * For a component held in a value (`<FastPrice />` where FastPrice = memo(Price)): that function, so memo knows
         * it.
         */
        public source: any = null;

        /** What is inside it; null when nothing. */
        public children: List<Tag> = null;

        /**
         * The props, in the order given: two arrays made with the first one (most tags have a few). Read
         * directly by the reconciler; written only through `prop`.
         */
        public names: string[];

        /** The props' values, by `names`. */
        public values: any[];

        /** How many props. */
        public size: int;

        /**
         * @param type Its type.
         * @param key Its key.
         */
        public Tag(type: string, key: string)
        {
            self.type = type;
            self.key = key == null ? "" : key;
        }

        /**
         * A prop, kept when it says something (null is "not given").
         *
         * @param name The prop.
         * @param value Its value; null leaves it out.
         * @returns The tag.
         */
        public function prop(name: string, value): Tag
        {
            if (value == null) { return self; }
            if (self.names == null)
            {
                self.names = new string[4];
                self.values = new any[4];
            }
            else if (self.size == self.names.length)
            {
                const names = new string[self.size * 2];
                const values = new any[self.size * 2];
                for (let i = 0; i < self.size; i++) { names[i] = self.names[i]; values[i] = self.values[i]; }
                self.names = names;
                self.values = values;
            }

            self.names[self.size] = name;
            self.values[self.size] = value;
            self.size = self.size + 1;
            return self;
        }

        /**
         * The component function this tag renders, when it is held in a value.
         *
         * @param source The function.
         * @returns The tag.
         */
        public function from(source: any): Tag { self.source = source; return self; }

        /**
         * @param name A prop.
         * @returns Whether it is given.
         */
        public function has(name: string): bool
        {
            for (let i = 0; i < self.size; i++) { if (self.names[i] == name) { return true; } }
            return false;
        }

        /**
         * @returns How many props it has.
         */
        public function count(): int { return self.size; }

        /**
         * @param index A prop's place.
         * @returns Its name.
         */
        public function nameAt(index: int): string { return self.names[index]; }

        /**
         * @param index A prop's place.
         * @returns Its value.
         */
        public function valueAt(index: int): any { return self.values[index]; }

        /**
         * @param name A prop.
         * @returns Its value, or null.
         */
        public function get(name: string): any
        {
            for (let i = 0; i < self.size; i++) { if (self.names[i] == name) { return self.values[i]; } }
            return null;
        }

        /**
         * @param name A prop.
         * @returns Its value as text ("" when not given).
         */
        public function text(name: string): string
        {
            const value = self.get(name);
            return value == null ? "" : "" + value;
        }

        /**
         * @returns Whether a component renders it.
         */
        public function isComponent(): bool { return self.make != null; }

        /**
         * As the JSON text it describes ({ type, key, props, children }): what printing markup shows,
         * and what a list row is handed to the host as. Handlers are left out.
         *
         * @returns JSON.
         */
        public function toText(): string
        {
            let props = "{";
            for (let i = 0; i < self.size; i++)
            {
                const value = self.values[i];
                if (Events.isHandler(value) || value is Screens.RowRenderer) { continue; }
                if (props.length > 1) { props = props + ","; }
                props = props + JSON.stringify(self.names[i]) + ":" + JSON.stringify(value);
            }

            let kids = "[";
            if (self.children != null)
            {
                foreach (const child in self.children)
                {
                    if (kids.length > 1) { kids = kids + ","; }
                    kids = kids + child.toText();
                }
            }

            return "{\"type\":" + JSON.stringify(self.type) + ",\"key\":" + JSON.stringify(self.key) + ",\"props\":" + props + "},\"children\":" + kids + "]}";
        }
    }

    /** Element helpers: children made from what markup puts between tags, keys given to a list. */
    public static class Element
    {
        /** A text's type. */
        public const text: string = "text";

        /** A fragment's type. */
        public const fragment: string = "fragment";

        /** A Suspense's type. */
        public const suspense: string = "suspense";

        /** The root's type. */
        public const root: string = "root";

        /**
         * What is between a tag's brackets, as tags: a tag, a list or array of them (spread), text and
         * numbers (text tags), null (nothing).
         *
         * @param parts What is between the brackets.
         * @returns The tags.
         */
        public static function kids(parts: any[]): List<Tag>
        {
            if (parts == null) { return null; }
            const made = new List<Tag>();
            Element.into(parts, made);
            return made;
        }

        private static function into(parts: any[], into: List<Tag>)
        {
            for (let i = 0; i < parts.length; i++) { Element.one(parts[i], into); }
        }

        private static function one(part, into: List<Tag>)
        {
            if (part == null) { return; }
            if (part is Tag tag) { into.add(tag); return; }
            if (part is List<Tag> tags) { foreach (const t in tags) { if (t != null) { into.add(t); } } return; }
            if (part is any[] nested) { Element.into(nested, into); return; }
            into.add(Element.words("" + part));
        }

        /**
         * Text, as a tag of its own.
         *
         * @param text The text.
         * @returns A text tag.
         */
        public static function words(text: string): Tag
        {
            const made = new Tag(Element.text, "");
            made.prop("value", text);
            return made;
        }

        /**
         * Several tags as one, each given a key: what a list built by hand needs.
         *
         * @param children The tags.
         * @param keys Their keys.
         * @returns A fragment.
         */
        public static function groupKeyed(children: List<Tag>, keys: List<string>): Tag
        {
            const group = new Tag(Element.fragment, "");
            group.children = new List<Tag>();
            for (let i = 0; i < children.count(); i++)
            {
                const child = children[i];
                if (i < keys.count()) { child.key = keys[i]; }
                group.children.add(child);
            }
            return group;
        }

        /**
         * Several tags as one fragment.
         *
         * @param children The tags.
         * @returns The fragment.
         */
        public static function group(children: List<Tag>): Tag
        {
            const group = new Tag(Element.fragment, "");
            group.children = children;
            return group;
        }

        /**
         * Text as a JSON string.
         *
         * @param text The text.
         * @returns It quoted.
         */
        public static function quote(text: string): string { return "\"" + text.replace("\\", "\\\\").replace("\"", "\\\"") + "\""; }
    }
}
