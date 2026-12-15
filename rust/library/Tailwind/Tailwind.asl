// Tailwind CSS for ASL UI: utility classes turned into styles, as twrnc and NativeWind do for React Native.
//
//     <View className="flex-1 items-center justify-center bg-slate-900 p-4">
//         <Text className="text-2xl font-bold text-white md:text-4xl">Hello</Text>
//         <Pressable className="rounded-xl bg-blue-500 px-6 py-3 active:bg-blue-700 disabled:opacity-50" onPress={go}>
//     const box = tw("rounded-lg shadow-md bg-white/90");      // the same as a style object
//
// The classes are Tailwind's (v3.4, its default theme), arbitrary values too (`w-[37px]`, `bg-[#1a2b3c]`,
// `grid-cols-[1fr_2fr]`, `[aspect-ratio:3/2]`), with the variants a game's UI has: `hover:` `active:` (`pressed:`)
// `focus:` `disabled:` on what can be pressed, `dark:`, the screens `sm:` `md:` `lg:` `xl:` `2xl:` (and `max-md:`),
// `portrait:` `landscape:`, the platforms `ios:` `android:` `windows:` `macos:` `linux:` `web:` `native:`, and
// `motion-reduce:` `motion-safe:`. Later classes win, and a `style` given beside `className` wins over both.
// What CSS draws that Frame does not (gradients as backgrounds, transitions, blend modes, the children's selectors
// `space-*` and `divide-*` stand in for with gaps) is listed by `Tailwind.check`.
module Tailwind
{
    import { List, Map } from System.Collections;
    import { Math } from System;

    /** A className's styles: its own, and the ones of each state (null when it has none). */
    public type TailwindStyles = {
        /** Always: the classes with no state variant (and those of the screen, scheme and platform now). */
        style: any,
        /** `hover:`: while the pointer is over it. */
        hoverStyle: any,
        /** `active:` (`pressed:`): while it is held. */
        pressedStyle: any,
        /** `focus:`: while it has the focus. */
        focusedStyle: any,
        /** `disabled:`: while it is disabled. */
        disabledStyle: any,
        /** Classes it did not know. */
        unknown: string[],
    };

    /**
     * The style of Tailwind classes, for the window, the colour scheme and the platform now.
     *
     * @param classes Utility classes, space separated: "p-4 bg-white rounded-lg".
     * @returns A style object (the same object for the same classes, until something they depend on changes).
     * @example
     * <View style={tw("flex-row items-center gap-2 p-4")} />
     */
    public function tw(classes: string): any { return Tailwind.style(classes); }

    /** Tailwind: classes resolved to styles, its theme and what the classes depend on. */
    public static class Tailwind
    {
        /** The theme every class reads: Tailwind's own, with what `configure` gave. */
        public static theme: Theme = new Theme();

        /** The window's width, in pixels: what `md:` and the other screens ask. */
        public static width: double = 1280.0;

        /** The window's height, in pixels. */
        public static height: double = 720.0;

        /** "light" or "dark": what `dark:` asks. */
        public static colorScheme: string = "light";

        /** "ios", "android", "windows", "macos", "linux" or "web": what `ios:` and the others ask. */
        public static platform: string = "windows";

        /** Whether motion is to be reduced: what `motion-reduce:` asks. */
        public static reduceMotion: bool = false;

        private static cache = new Map<string, TailwindStyles>();
        private static context: string = "";
        private static empty: TailwindStyles = { style: null, hoverStyle: null, pressedStyle: null, focusedStyle: null, disabledStyle: null, unknown: [] };

        /**
         * The style of classes now (their state variants left out).
         *
         * @param classes Utility classes, space separated.
         * @returns The style object, or null for none.
         */
        public static function style(classes: string): any { return Tailwind.styles(classes).style; }

        /**
         * The styles of classes now: their own and each state's (what a Pressable takes as `pressedStyle`...).
         *
         * @param classes Utility classes, space separated.
         * @returns The styles.
         * @example
         * const s = Tailwind.styles("bg-blue-500 active:bg-blue-700");
         * <Pressable style={s.style} pressedStyle={s.pressedStyle} />
         */
        public static function styles(classes: string): TailwindStyles
        {
            if (classes == null || classes.length == 0) { return Tailwind.empty; }
            if (Tailwind.context.length == 0) { Tailwind.context = Tailwind.contextKey(); }
            const id = Tailwind.context + "|" + classes;
            if (Tailwind.cache.has(id)) { return Tailwind.cache.get(id); }
            if (Tailwind.cache.count() > 4000) { Tailwind.cache.clear(); }
            const made = Resolver.resolve(classes);
            Tailwind.cache.set(id, made);
            return made;
        }

        /**
         * The classes it does not know (or that Frame cannot draw): for a check while writing a UI.
         *
         * @param classes Utility classes, space separated.
         * @returns The ones not known.
         */
        public static function check(classes: string): string[] { return Tailwind.styles(classes).unknown; }

        /**
         * A theme colour as CSS: "blue-500" is "#3b82f6", "black/50" "rgba(0, 0, 0, 0.5)" (twrnc's tw.color).
         *
         * @param name A colour of the theme, with an opacity after a slash if wanted.
         * @returns The colour, or null when there is none of that name.
         */
        public static function color(name: string): string { return Resolver.color(name); }

        /**
         * Changes the theme, as tailwind.config.js does: `theme.extend` adds to Tailwind's, `theme` replaces a scale.
         * Colours are a colour or shades (`{ brand: "#4af", accent: { 500: "#f60", 600: "#e50" } }`); spacing, font
         * sizes, radii, blurs, screens and max widths are pixels; font families names; shadows CSS box-shadows.
         *
         * @param config `{ theme: { colors, spacing, fontSize, fontFamily, borderRadius, boxShadow, blur, screens, maxWidth, extend: {...} } }`.
         * @example
         * Tailwind.configure({ theme: { extend: { colors: { brand: { 500: "#4a8", 600: "#397" } }, spacing: { "18": 72 } } } });
         */
        public static function configure(config: any)
        {
            const made = new Theme();
            const theme: any = config == null ? null : config.theme;
            if (theme != null)
            {
                Tailwind.apply(made, theme, true);
                if (theme.extend != null) { Tailwind.apply(made, theme.extend, false); }
            }
            Tailwind.theme = made;
            Tailwind.changed();
        }

        /**
         * The window's size, from React's safe area as it changes. Not for apps.
         *
         * @param width Its width, in pixels.
         * @param height Its height.
         */
        public static function setWindow(width: double, height: double)
        {
            if (width == Tailwind.width && height == Tailwind.height) { return; }
            Tailwind.width = width;
            Tailwind.height = height;
            Tailwind.changed();
        }

        /**
         * The device, from React's Platform as it changes. Not for apps.
         *
         * @param platform "ios", "android", "windows", "macos", "linux" or "web".
         * @param colorScheme "light" or "dark".
         */
        public static function setDevice(platform: string, colorScheme: string)
        {
            if (platform == Tailwind.platform && colorScheme == Tailwind.colorScheme) { return; }
            Tailwind.platform = platform;
            Tailwind.colorScheme = colorScheme;
            Tailwind.changed();
        }

        /**
         * Whether motion is to be reduced, from React's AccessibilityInfo. Not for apps.
         *
         * @param reduce Whether.
         */
        public static function setReduceMotion(reduce: bool)
        {
            if (reduce == Tailwind.reduceMotion) { return; }
            Tailwind.reduceMotion = reduce;
            Tailwind.changed();
        }

        /**
         * What the variants depend on now, as one text: the screen, the orientation, the scheme, the platform and motion.
         * Two moments with the same key resolve every class the same.
         *
         * @returns The key: "md|landscape|dark|ios|motion".
         */
        public static function contextKey(): string
        {
            return Tailwind.screenKey(Tailwind.width, Tailwind.height) + "|" + Tailwind.colorScheme + "|" + Tailwind.platform
                + "|" + (Tailwind.reduceMotion ? "reduce" : "motion");
        }

        /**
         * The screens a window of this size is at least, and its orientation: what the screen variants of every class
         * depend on. A window resized within one breakpoint keeps the same key.
         *
         * @param width The window's width, in pixels.
         * @param height Its height.
         * @returns The key: "sm,md,|landscape".
         */
        public static function screenKey(width: double, height: double): string
        {
            let screen = "";
            foreach (const entry in Tailwind.theme.screens)
            {
                if (width >= entry.value) { screen = screen + entry.key + ","; }
            }
            return screen + "|" + (width > height ? "landscape" : "portrait");
        }

        // The cache is for this context: what was resolved for another stays out of it
        private static function changed()
        {
            const key = Tailwind.contextKey();
            if (key == Tailwind.context) { return; }
            Tailwind.context = key;
            Tailwind.cache.clear();
        }

        // One scale of a config into a theme: replacing it, or (`extend`) adding to it
        private static function apply(made: Theme, scales: any, replace: bool)
        {
            if (scales.colors != null)
            {
                if (replace) { made.colors.clear(); }
                foreach (const name in Object.keys(scales.colors))
                {
                    const value: any = scales.colors[name];
                    if (value is string text) { made.colors.set(name, text); continue; }
                    foreach (const shade in Object.keys(value))
                    {
                        const hex: string = "" + value[shade];
                        if (shade == "DEFAULT") { made.colors.set(name, hex); } else { made.colors.set(name + "-" + shade, hex); }
                    }
                }
            }
            Tailwind.numbers(made.spacing, scales.spacing, replace);
            Tailwind.numbers(made.radii, scales.borderRadius, replace);
            Tailwind.numbers(made.blurs, scales.blur, replace);
            Tailwind.numbers(made.screens, scales.screens, replace);
            Tailwind.numbers(made.maxWidths, scales.maxWidth, replace);
            if (scales.fontSize != null)
            {
                if (replace) { made.fontSizes.clear(); made.lineHeights.clear(); }
                foreach (const name in Object.keys(scales.fontSize))
                {
                    const value: any = scales.fontSize[name];
                    if (value is any[] pair)
                    {
                        made.fontSizes.set(name, Resolver.pixels("" + pair[0]));
                        made.lineHeights.set(name, Resolver.pixels("" + pair[1]));
                    }
                    else
                    {
                        const size = Resolver.pixels("" + value);
                        made.fontSizes.set(name, size);
                        made.lineHeights.set(name, size * 1.5);
                    }
                }
            }
            if (scales.fontFamily != null)
            {
                if (replace) { made.fontFamilies.clear(); }
                foreach (const name in Object.keys(scales.fontFamily))
                {
                    const value: any = scales.fontFamily[name];
                    made.fontFamilies.set(name, value is any[] list ? "" + list[0] : "" + value);
                }
            }
            if (scales.boxShadow != null)
            {
                if (replace) { made.shadows.clear(); }
                foreach (const name in Object.keys(scales.boxShadow))
                {
                    made.shadows.set(name == "DEFAULT" ? "" : name, "" + scales.boxShadow[name]);
                }
            }
        }

        private static function numbers(into: Map<string, double>, given: any, replace: bool)
        {
            if (given == null) { return; }
            if (replace) { into.clear(); }
            foreach (const name in Object.keys(given))
            {
                into.set(name == "DEFAULT" ? "" : name, Resolver.pixels("" + given[name]));
            }
        }
    }
}
