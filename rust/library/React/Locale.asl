module React.Locale
{
    import { Store } from React;
    import { useStore } from React.Hooks;
    import { Map } from System.Collections;
    import { DateTime } from System;

    // Phrases: the texts a UI shows, by language (the host gives them, a JSON file each: nested or with
    // dotted keys), `useLocale()` in a component, `locale.t("shop.title")` for a text.
    //
    // Changing the language (`setLocale("ro")`) re-renders every component that called
    // `useLocale()`, wherever it is - a memoized parent does not stop it, because each one is
    // subscribed for itself. A text made in a `useMemo` puts `t` in its dependencies: `t` is a new
    // object for each language, so the memo is made again.
    //
    // `t("market.offers", { count: 3 })` fills `{{count}}`, and with a `count` it reads
    // `market.offers_one` or `market.offers_other` when they exist. A key with no text in the language
    // falls back to `fallback`'s, then to the key itself.

    /** What a component translates with: the language it was made for. */
    public class Locale
    {
        /** The language: "en", "ro". */
        public language: string;

        /**
         * @param language The language.
         */
        public Locale(language: string) { self.language = language; }

        /**
         * A phrase in this language.
         *
         * @param key Its key: "shop.title".
         * @returns Its text; else the fallback language's; else the key.
         */
        public function t(key: string): string { return text(self.language, key, null); }

        /**
         * A phrase in this language, filled: `{{count}}` from `{ count: 3 }`, and with a `count` the `_one` or `_other`
         * form.
         *
         * @param key Its key.
         * @param args What fills it.
         * @returns Its text.
         * @example
         * locale.t("market.offers", { count: 3 })
         */
        public function t(key: string, args): string { return text(self.language, key, args); }
    }

    /** The language a phrase missing in the current one is read from ("en"). */
    public fallback: string = "en";
    let current: string = "en";
    let system: string = "en";

    // Bumped by anything that changes what a text says: the language, or new texts for it
    let version: Store<int> = new Store<int>(0);
    let texts: Map<string, Map<string, string>> = new Map<string, Map<string, string>>();
    let made: Locale = null;

    // ---- the hook ----

    /**
     * The current language's phrases. The component renders again when the language or its phrases change.
     *
     * @returns `locale.t(key)` reads a phrase.
     * @example
     * const locale = useLocale();
     * <Text>{locale.t("hud.health")}</Text>
     */
    public function useLocale(): Locale
    {
        useStore(version);
        if (made == null || made.language != current) { made = new Locale(current); }
        return made;
    }

    // ---- outside components (a store, a toast) ----

    /**
     * A phrase outside a component (a store, a toast).
     *
     * @param key Its key.
     * @returns Its text.
     */
    public function phrase(key: string): string { return text(current, key, null); }

    /**
     * A phrase outside a component, filled.
     *
     * @param key Its key.
     * @param args What fills it.
     * @returns Its text.
     */
    public function phrase(key: string, args): string { return text(current, key, args); }

    /**
     * @returns The current language.
     */
    public function localeName(): string { return current; }

    /**
     * The system's language ("ro", "en", "pt"), as Godot reads it: what `setLocale` could start from.
     *
     * @returns The system's language.
     */
    public function systemLocale(): string { return system; }

    /**
     * From the host, at start.
     *
     * Not for apps.
     *
     * @param language The system's language.
     */
    public function setSystemLocale(language: string) { system = language; }

    /**
     * Changes the language: every component that called useLocale renders again, and dates name their days and months
     * in it.
     *
     * @param language The language: "ro".
     */
    public function setLocale(language: string)
    {
        if (language == current) { return; }
        current = language;
        // Dates name their days and months in it too
        DateTime.language = language;
        made = null;
        version.set(version.get() + 1);
    }

    /**
     * A language's texts (what the host loads from its JSON file): added to what it has.
     *
     * @param language The language.
     * @param given Its phrases: nested objects or dotted keys.
     */
    public function addPhrases(language: string, given)
    {
        if (!texts.has(language)) { texts.set(language, new Map<string, string>()); }
        flatten("", given, texts.get(language));
        if (language == current || language == fallback)
        {
            made = null;
            version.set(version.get() + 1);
        }
    }

    /**
     * @param language A language.
     * @returns Whether it has phrases.
     */
    public function hasLanguage(language: string): bool { return texts.has(language); }

    // ---- reading ----

    function text(language: string, key: string, args): string
    {
        const counted = plural(key, args);
        const found = find(language, counted) ?? find(language, key) ?? find(fallback, counted) ?? find(fallback, key) ?? key;
        return args == null ? found : fill(found, args);
    }

    function find(language: string, key: string): string
    {
        if (!texts.has(language)) { return null; }
        const own = texts.get(language);
        return own.has(key) ? own.get(key) : null;
    }

    function plural(key: string, args): string
    {
        if (args == null || args.count == null) { return key; }
        return key + (args.count == 1 ? "_one" : "_other");
    }

    // `{{name}}` filled from the arguments
    function fill(text: string, args): string
    {
        foreach (const name in Object.keys(args))
        {
            text = text.replace("{{" + name + "}}", "" + args[name]);
        }
        return text;
    }

    // Nested objects as dotted keys: { shop: { title: "Shop" } } is "shop.title"
    function flatten(prefix: string, node, into: Map<string, string>)
    {
        if (node != null && !(node is string) && !(node is any[]) && Object.keys(node).length > 0)
        {
            foreach (const key in Object.keys(node))
            {
                flatten(prefix.length == 0 ? key : prefix + "." + key, node[key], into);
            }
            return;
        }

        if (prefix.length > 0) { into.set(prefix, "" + node); }
    }
}
