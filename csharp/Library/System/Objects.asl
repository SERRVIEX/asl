module System
{
    /**
     * Loose objects (an `any`: JSON, objects made in place) by their fields.
     *
     * Loose objects (an `any`: JSON, objects made in place) by their fields. `Object.values(o)`, `Object.entries(o)`,
     * `Object.fromEntries(pairs)` and `Object.assign(target, from)` are these, called through `Object` as in
     * TypeScript.
     */
    public static class Objects
    {
        /**
         * The values of its fields, in the order of its keys.
         *
         * @param value The object.
         * @returns Its values.
         * @example
         * Object.values({ a: 1, b: 2 })   // [1, 2]
         */
        public static function values(value: any): any[]
        {
            const keys = Object.keys(value);
            const made = new any[keys.length];
            for (let i = 0; i < keys.length; i++) { made[i] = value[keys[i]]; }
            return made;
        }

        /**
         * Its fields as pairs of key and value, in the order of its keys.
         *
         * @param value The object.
         * @returns Its pairs.
         * @example
         * foreach (const [key, count] in Object.entries(counts)) { ... }
         */
        public static function entries(value: any): [string, any][]
        {
            const keys = Object.keys(value);
            const made = new [string, any][keys.length];
            for (let i = 0; i < keys.length; i++) { made[i] = [keys[i], value[keys[i]]]; }
            return made;
        }

        /**
         * An object of pairs of key and value: what `entries` gives, put back.
         *
         * @param pairs Its pairs.
         * @returns The object.
         */
        public static function fromEntries(pairs: [string, any][]): any
        {
            const made: any = {};
            foreach (const pair in pairs) { made[pair[0]] = pair[1]; }
            return made;
        }

        /**
         * One field set, by a key worked out when it runs: what `{ [key]: value }` does.
         *
         * @param target The object.
         * @param key Its key (made text).
         * @param value Its value.
         * @returns The object.
         */
        public static function with(target: any, key: any, value: any): any
        {
            const name: string = $"{key}";
            target[name] = value;
            return target;
        }

        /**
         * Every field of one put in another: what `{ [k]: v, ...rest }` does with the rest.
         *
         * @param target What they go in.
         * @param from What they come from.
         * @returns The target.
         */
        public static function assign(target: any, from: any): any
        {
            if (from == null) { return target; }
            foreach (const key in Object.keys(from)) { target[key] = from[key]; }
            return target;
        }

        /**
         * Its fields but those named: what `const { a, ...rest } = value;` gives `rest` of an `any`.
         *
         * @param value The object.
         * @param keys The fields left out.
         * @returns A new object.
         */
        public static function omit(value: any, keys: string[]): any
        {
            const made: any = {};
            if (value == null) { return made; }
            foreach (const key in Object.keys(value))
            {
                if (!keys.includes(key)) { made[key] = value[key]; }
            }

            return made;
        }
    }
}
