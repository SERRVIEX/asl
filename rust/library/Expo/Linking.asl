// Expo's expo-linking: the app opened by its own links, and opening any link. app.json's `scheme` ("sampleapp") makes
// sampleapp://... open the app — on a phone from a browser, a message, another app; on a computer too.
//
//     const first = await getInitialURL();                       // the link the app was started with, or null
//     const sub = addEventListener("url", e => open(e.url));      // each one that comes while it runs
//     const url = useURL();                                       // both, in a component
//     const link = parse(url);                                    // { scheme, hostname, path, queryParams }
//     await openURL("https://example.com");                     // the browser, another app, this one
module Expo.Linking
{
    import { Bridge, Subscription } from Expo;
    import { useState, useEffect } from React.Hooks;
    import { Promise } from System;
    import { Map } from System.Collections;
    import { Uri } from System.Net;

    /** What a link event carries: the whole link, as the system gave it. */
    public type LinkingEvent = { url: string };

    /**
     * A link taken apart, as Expo's `parse` gives it: `sampleapp://event/summer?code=AB12` is scheme "sampleapp",
     * hostname "event", path "summer", queryParams `{ code: "AB12" }` (read `link.queryParams.code`).
     */
    public type ParsedURL = { scheme: string?, hostname: string?, path: string?, queryParams: any };

    /** What `createURL` takes: the query, and a scheme other than the app's own. */
    public type CreateURLOptions = { queryParams?: any, scheme?: string };

    /**
     * The link the app was started with: the app was closed, and a link opened it. Null when it was started some other way.
     *
     * @returns The whole link, or null.
     * @example
     * const first = await getInitialURL();
     * if (first != null) { open(first); }
     */
    public async function getInitialURL(): Promise<string?>
    {
        const url = await Bridge.call("linking.initialUrl", null);
        if (url == null) { return null; }
        const text: string = url;
        return text;
    }

    /**
     * Hears the links that come while the app runs (it was in the background, or in front): only "url".
     *
     * @param type "url".
     * @param handler Hears each one: `e.url`, the whole link.
     * @returns The subscription that stops it: `sub.remove()`.
     * @example
     * useEffect(() => {
     *     const sub = addEventListener("url", e => open(e.url));
     *     return () => { sub.remove(); };
     * }, []);
     */
    public function addEventListener(type: string, handler: (event: LinkingEvent) => void): Subscription
    {
        return Bridge.on("url", (data: any) => { const e: LinkingEvent = data; handler(e); });
    }

    /**
     * The latest link: the one the app started with, then each that comes; the component renders with each. Null until
     * there is one.
     *
     * @returns The whole link, or null.
     * @example
     * const url = useURL();
     * useEffect(() => { if (url != null) { open(url); } }, [url]);
     */
    public function useURL(): string?
    {
        const url = useState<string?>(null);
        useEffect(() => {
            getInitialURL().then(first => { if (first != null) { url.set(first); } return first; });
            const sub = addEventListener("url", e => { url.set(e.url); });
            return () => { sub.remove(); };
        }, []);
        return url.value;
    }

    /**
     * Opens a link with what the system has for it: a web page in the browser, another app by its scheme, this app.
     *
     * @param url The link.
     * @returns True when something opened it.
     * @throws InvalidOperationException Nothing on this device opens it.
     * @example
     * await openURL("https://example.com/news");
     * await openURL("mailto:help@example.com");
     */
    public async function openURL(url: string): Promise<bool>
    {
        const opened: bool = await Bridge.call("linking.openUrl", { url });
        if (!opened) { throw new InvalidOperationException($"Nothing opens '{url}'"); }
        return true;
    }

    /**
     * Whether something on this device opens the link (an app for its scheme). On iOS another app's scheme answers only
     * when the app lists it (app.json's ios.infoPlist LSApplicationQueriesSchemes).
     *
     * @param url The link.
     * @returns Whether it can be opened.
     */
    public async function canOpenURL(url: string): Promise<bool>
    {
        const can: bool = await Bridge.call("linking.canOpenUrl", { url });
        return can;
    }

    /**
     * The app's page in the system's settings (its permissions: what was refused can be allowed there).
     *
     * @returns True when it opened.
     */
    public async function openSettings(): Promise<bool>
    {
        const opened: bool = await Bridge.call("linking.openSettings", null);
        return opened;
    }

    /**
     * A link to this app: its scheme, the path and the query.
     *
     * @param path Where in the app: "event/summer".
     * @returns "sampleapp://event/summer".
     */
    public async function createURL(path: string): Promise<string> { return await createURL(path, {}); }

    /**
     * A link to this app, with a query or another scheme.
     *
     * @param path Where in the app: "event/summer".
     * @param options `queryParams` (an object: `{ code: "AB12" }`) and `scheme`.
     * @returns "sampleapp://event/summer?code=AB12".
     */
    public async function createURL(path: string, options: CreateURLOptions): Promise<string>
    {
        let scheme = options.scheme ?? "";
        if (scheme.length == 0) { const own: string = await Bridge.call("linking.scheme", null); scheme = own; }
        let made = scheme + "://" + (path.startsWith("/") ? path.substring(1) : path);
        if (options.queryParams != null)
        {
            let query = "";
            foreach (const key in Object.keys(options.queryParams))
            {
                const value = options.queryParams[key];
                if (value == null) { continue; }
                query = query + (query.length == 0 ? "" : "&") + Uri.encode(key) + "=" + Uri.encode("" + value);
            }
            if (query.length > 0) { made = made + "?" + query; }
        }
        return made;
    }

    /**
     * A link taken apart: its scheme, its host (the first part after `://`), its path (the rest, no leading `/`) and its
     * query, decoded, as an object.
     *
     * @param url The link.
     * @returns Its parts; those it lacks null.
     * @example
     * const link = parse("sampleapp://event/summer?code=AB12");
     * link.hostname;            // "event"
     * link.path;                // "summer"
     * link.queryParams.code;    // "AB12"
     */
    public function parse(url: string): ParsedURL
    {
        let rest = url;
        let scheme: string? = null;
        const colon = rest.indexOf(":");
        if (colon > 0)
        {
            scheme = rest.substring(0, colon).toLower();
            rest = rest.substring(colon + 1);
        }
        const hash = rest.indexOf("#");
        if (hash >= 0) { rest = rest.substring(0, hash); }
        let query = "";
        const mark = rest.indexOf("?");
        if (mark >= 0)
        {
            query = rest.substring(mark + 1);
            rest = rest.substring(0, mark);
        }
        let hostname: string? = null;
        if (rest.startsWith("//"))
        {
            rest = rest.substring(2);
            const slash = rest.indexOf("/");
            const host = slash >= 0 ? rest.substring(0, slash) : rest;
            hostname = host.length > 0 ? Uri.decode(host) : null;
            rest = slash >= 0 ? rest.substring(slash) : "";
        }
        while (rest.startsWith("/")) { rest = rest.substring(1); }
        const params: any = {};
        if (query.length > 0)
        {
            foreach (const pair in query.split("&"))
            {
                if (pair.length == 0) { continue; }
                const equals = pair.indexOf("=");
                const key = Uri.decode((equals >= 0 ? pair.substring(0, equals) : pair).replace("+", " "));
                params[key] = equals >= 0 ? Uri.decode(pair.substring(equals + 1).replace("+", " ")) : "";
            }
        }
        return { scheme: scheme, hostname: hostname, path: rest.length > 0 ? Uri.decode(rest) : null, queryParams: params };
    }

    /**
     * React Native's `Linking`, the same functions by its name: `Linking.openURL(...)`, `Linking.getInitialURL()`.
     */
    public static class Linking
    {
        public static function getInitialURL(): Promise<string?> { return Expo.Linking.getInitialURL(); }

        public static function addEventListener(type: string, handler: (event: LinkingEvent) => void): Subscription { return Expo.Linking.addEventListener(type, handler); }

        public static function openURL(url: string): Promise<bool> { return Expo.Linking.openURL(url); }

        public static function canOpenURL(url: string): Promise<bool> { return Expo.Linking.canOpenURL(url); }

        public static function openSettings(): Promise<bool> { return Expo.Linking.openSettings(); }

        public static function createURL(path: string): Promise<string> { return Expo.Linking.createURL(path); }

        public static function createURL(path: string, options: CreateURLOptions): Promise<string> { return Expo.Linking.createURL(path, options); }

        public static function parse(url: string): ParsedURL { return Expo.Linking.parse(url); }
    }
}
