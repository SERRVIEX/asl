module React
{
    import { List } from System.Collections;
    import { Strings } from System.Text;
    import { Math } from System;

    /**
     * Styles, written as objects, resolved by name.
     *
     * A stylesheet is an object whose keys are class names:
     *
     * { card:         { padding: 8, background: "#202020" },
     * "card:hover": { background: "#2a2a2a" },
     * title:        { size: 16, weight: "bold" } }
     *
     * and `cls="card title"` means both, later winning, with anything written inline winning over all
     * of them. That is CSS's cascade with everything hard about CSS left out: no selectors, no
     * inheritance, no specificity arithmetic - just names, in the order they were written.
     *
     * The `:hover` form is the one CSS idea worth keeping whole. A host knows which node the pointer
     * is over and this module does not, so the host asks for a style in a state and gets the variant
     * merged over the base. Nothing re-renders for a hover: the same paint node resolves differently,
     * which is what keeps pointer movement off the render path entirely.
     */
    public class Stylesheet
    {
        // Layers, later ones winning per property, which is what a second `.row` rule means in CSS: a skin is a set of
        // utilities with a panel's own names over the top.
        private layers: List<any> = new List<any>();

        /**
         * @param rules Its first layer: class names to styles.
         */
        public Stylesheet(rules: any) { self.layers.add(rules); }

        /**
         * The one to reach for: `Stylesheet.create({ panel: { padding: 8 } })`, written the way it reads.
         *
         * @param rules Class names to styles.
         * @returns The stylesheet.
         */
        public static function create(rules): Stylesheet { return new Stylesheet(rules); }

        /**
         * For a stylesheet that arrived as TEXT - read from a file, or sent by a tool. Not the way to
         * write one in source.
         *
         * @param text JSON.
         * @returns The stylesheet.
         */
        public static function parse(text: string): Stylesheet { return new Stylesheet(JSON.parse(text)); }

        /**
         * Another sheet over this one. What a panel does to the editor's utilities.
         *
         * @param rules Class names to styles.
         * @returns This stylesheet.
         */
        public function layer(rules): Stylesheet { self.layers.add(rules); return self; }

        /**
         * @returns How many layers it has.
         */
        public function layerCount(): int { return self.layers.count(); }

        /**
         * @param name A class name.
         * @returns Whether a layer mentions it.
         */
        public function has(name: string): bool
        {
            foreach (const layer in self.layers) { if (layer[name] != null) { return true; } }
            return false;
        }

        /**
         * One name, as the topmost layer that mentions it says. `resolve` is what merges; this is for
         * asking what a single sheet holds.
         *
         * @param name A class name.
         * @returns Its style, or null.
         */
        public function rule(name: string): any
        {
            for (let i = self.layers.count(); i > 0; i--)
            {
                const rule = self.layers.get(i - 1)[name];
                if (rule != null) { return rule; }
            }
            return null;
        }

        /**
         * The style for one node: every class named, in order, then the state variants of each, then
         * whatever was written inline - one object, a later entry winning.
         *
         * @param cls Class names, space separated.
         * @param state "hover", "pressed", or "".
         * @param inline The inline style, or null.
         * @returns The style.
         */
        public function resolve(cls: string, state: string, inline): any
        {
            let merged: any = {};
            if (cls != null && cls.length > 0)
            {
                const names = Strings.splitInto(" ", cls);
                foreach (const each in names)
                {
                    const name = each.trim();
                    if (name.length > 0) { merged = self.mergeName(merged, name); }
                }

                // Variants after ALL the bases, so `card:hover` beats `title` rather than losing to
                // it. A state is a stronger statement than another class name.
                if (state != null && state.length > 0)
                {
                    foreach (const each in names)
                    {
                        const name = each.trim();
                        if (name.length > 0) { merged = self.mergeName(merged, name + ":" + state); }
                    }
                }
            }

            return inline == null ? merged : { ...merged, ...inline };
        }

        /**
         * The style of classes.
         *
         * @param cls Class names, space separated.
         * @returns The style.
         */
        public function resolve(cls: string): any { return self.resolve(cls, "", null); }

        /**
         * The style of classes, with an inline style over them.
         *
         * @param cls Class names, space separated.
         * @param inline The inline style.
         * @returns The style.
         */
        public function resolve(cls: string, inline): any { return self.resolve(cls, "", inline); }

        /**
         * Resolve straight from a tag's own cls and style.
         *
         * @param tag The tag.
         * @param state "hover", "pressed", or "".
         * @returns Its style.
         */
        public function forTag(tag: Tag, state: string): any { return self.resolve(tag.text("cls"), state, tag.get("style")); }

        // One name, through every layer bottom to top, so a panel's `row` adds to the utilities' `row`
        // rather than replacing it.
        private function mergeName(merged, name: string): any
        {
            foreach (const layer in self.layers)
            {
                const rule = layer[name];
                if (rule != null) { merged = { ...merged, ...rule }; }
            }
            return merged;
        }
    }

    /**
     * React Native's StyleSheet: styles made once, outside any render.
     *
     * @example
     * const styles = StyleSheet.create({
     *     card: { padding: 12, borderRadius: 8, backgroundColor: "#202020" },
     * });
     */
    public static class StyleSheet
    {
        /**
         * The styles as they are (made once, in a module's const).
         *
         * @param styles Names to styles.
         * @returns The same object.
         */
        public static function create(styles): any { return styles; }

        /** Fills its parent: absolute, every edge 0. */
        public static absoluteFill: any = { position: "absolute", left: 0, top: 0, right: 0, bottom: 0 };

        /** Fills its parent, as an object to spread into another style. */
        public static absoluteFillObject: any = { position: "absolute", left: 0, top: 0, right: 0, bottom: 0 };

        /** The thinnest line the screen draws: one device pixel. */
        public static hairlineWidth: double { get { return 1.0 / Math.max(1.0, React.Native.PixelRatio.get()); } }

        /**
         * A style list (nested, nulls and false left out) as one object, later entries winning.
         *
         * @param style A style or a list of them.
         * @returns One style.
         */
        public static function flatten(style: any): any
        {
            if (style == null || style is bool) { return null; }
            if (!(style is any[] list)) { return style; }
            const made: any = {};
            let found = false;
            foreach (const part in list)
            {
                const flat = StyleSheet.flatten(part);
                if (flat == null) { continue; }
                foreach (const key in Object.keys(flat)) { made[key] = flat[key]; found = true; }
            }
            return found ? made : null;
        }

        /**
         * Two styles as one list, or the one that is there.
         *
         * @param style1 The first.
         * @param style2 The second, winning.
         * @returns `[style1, style2]`, or the one given.
         */
        public static function compose(style1: any, style2: any): any
        {
            if (style1 != null && style2 != null) { return [style1, style2]; }
            return style1 != null ? style1 : style2;
        }
    }
}
