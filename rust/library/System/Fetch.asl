module System
{
    import { List, Map } from System.Collections;

    // HTTP: `const res = await fetch(url);`, `await res.json()`.
    //
    // The request goes out from the engine, not from the script: the script is handed a promise at
    // once and goes on, and the event loop settles the promise when the answer has arrived. Nothing
    // waits. Only to approved domains: the host program keeps the list (ASLRuntime.ApprovedDomains,
    // or ASLOptions.ApprovedDomains for one script), and a fetch anywhere else - or a redirect there -
    // rejects naming the host.

    /**
     * How a request is made.
     *
     * How a request is made: `fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: text
     * })`.
     */
    public type RequestInit = {
        /** GET when not given; any method the server understands: POST, PUT, PATCH, DELETE, HEAD, OPTIONS... */
        method?: string,
        /** A Headers, or an object of names and values. */
        headers?: any,
        /** The body, as text: JSON.stringify(value) for JSON. */
        body?: string,
        /** "follow" (the default) follows redirects; "manual" hands back the redirect itself. */
        redirect?: string,
        /** Milliseconds before the request is given up with a rejection; 0 or not given: 100 seconds. */
        timeout?: int
    };

    /**
     * Header names and their values.
     *
     * Header names and their values. Names are case-insensitive: `get("content-type")` finds
     * `Content-Type`. A name given twice holds both values, joined with ", ".
     */
    public class Headers
    {
        private values: Map<string, string>;
        private names: Map<string, string>;

        /** None. */
        public Headers()
        {
            self.values = new Map<string, string>();
            self.names = new Map<string, string>();
        }

        /**
         * From another Headers, or from an object of names and values: `new Headers({ Accept: "text/plain" })`.
         *
         * @param init A Headers, or an object of names and values.
         */
        public Headers(init: any)
        {
            self.values = new Map<string, string>();
            self.names = new Map<string, string>();
            if (init == null) { return; }
            if (init is Headers other)
            {
                other.forEach((value, name) => { self.append(name, value); });
                return;
            }
            foreach (const name in Object.keys(init))
            {
                const value: any = init[name];
                self.append(name, "" + value);
            }
        }

        /**
         * Adds a value to a header (a second one joined with ", ").
         *
         * @param name The header.
         * @param value Its value.
         */
        public function append(name: string, value: string)
        {
            const key = name.toLower();
            if (self.values.has(key)) { self.values.set(key, self.values.get(key) + ", " + value); return; }
            self.values.set(key, value);
            self.names.set(key, name);
        }

        /**
         * Gives a header its value, replacing what it had.
         *
         * @param name The header.
         * @param value Its value.
         */
        public function set(name: string, value: string)
        {
            const key = name.toLower();
            self.values.set(key, value);
            self.names.set(key, name);
        }

        /**
         * The value, or null when there is none.
         *
         * @param name The header, any case.
         * @returns Its value.
         */
        public function get(name: string): string
        {
            const key = name.toLower();
            return self.values.has(key) ? self.values.get(key) : null;
        }

        /**
         * @param name The header, any case.
         * @returns Whether it is there.
         */
        public function has(name: string): bool { return self.values.has(name.toLower()); }

        /**
         * Takes a header out.
         *
         * @param name The header.
         */
        public function delete(name: string)
        {
            const key = name.toLower();
            self.values.removeKey(key);
            self.names.removeKey(key);
        }

        /**
         * Each header, its value first, as written when it was set.
         *
         * @param each Called with each value and its name.
         */
        public function forEach(each: Action<string, string>)
        {
            foreach (const [key, value] in self.values) { each(value, self.names.get(key)); }
        }

        // `Name: value` lines, as they go on the wire.
        internal function lines(): string
        {
            let text = "";
            foreach (const [key, value] in self.values) { text += self.names.get(key) + ": " + value + "\n"; }
            return text;
        }

        internal static function parse(lines: string): Headers
        {
            const made = new Headers();
            if (lines == null) { return made; }
            foreach (const line in lines.split("\n"))
            {
                const colon = line.indexOf(":");
                if (colon <= 0) { continue; }
                made.append(line.substring(0, colon).trim(), line.substring(colon + 1, line.length - colon - 1).trim());
            }
            return made;
        }
    }

    /**
     * What a server answered.
     *
     * What came back. The body has arrived whole by the time the fetch settles; `text()` and
     * `json()` read it, once.
     */
    public class Response
    {
        /** The status: 200, 404... */
        public status: int;

        /** The status's words: "OK", "Not Found". */
        public statusText: string;

        /** 200 to 299. */
        public ok: bool;

        /** Where the answer came from, after any redirects. */
        public url: string;

        /** Whether a redirect was followed. */
        public redirected: bool;

        /** The headers. */
        public headers: Headers;

        /** Whether the body has been read. */
        public bodyUsed: bool;
        private content: string;

        /**
         * A response made by hand (a test, a cache).
         *
         * @param body The body.
         * @param status The status (200).
         * @param statusText Its words.
         */
        public Response(body: string, status = 200, statusText = "")
        {
            self.content = body ?? "";
            self.status = status;
            self.statusText = statusText;
            self.ok = status >= 200 && status < 300;
            self.url = "";
            self.headers = new Headers();
        }

        /**
         * The body as text.
         *
         * @returns A promise of the text.
         */
        public function text(): Promise<string>
        {
            if (self.bodyUsed) { return Promise.reject<string>(new InvalidOperationException("the body has been read already")); }
            self.bodyUsed = true;
            return Promise.resolve(self.content);
        }

        /**
         * The body read as JSON: objects, arrays, numbers, as JSON.parse makes them. Text that is
         * not JSON rejects.
         *
         * @returns A promise of the value.
         * @example
         * const scores = await (await fetch(url)).json();
         * scores[0].name
         */
        public function json(): Promise<any>
        {
            if (self.bodyUsed) { return Promise.reject<any>(new InvalidOperationException("the body has been read already")); }
            self.bodyUsed = true;
            try { return Promise.resolve<any>(JSON.parse(self.content)); }
            catch (Exception e) { return Promise.reject<any>(e); }
        }

        /**
         * A copy, so the body can be read twice.
         *
         * @returns The copy.
         */
        public function clone(): Response
        {
            const copy = new Response(self.content, self.status, self.statusText);
            copy.url = self.url;
            copy.redirected = self.redirected;
            copy.headers = new Headers(self.headers);
            return copy;
        }
    }

    /**
     * Asks a server, and settles with its answer: any status the server gives (a 404 is an answer,
     * `ok` false); a rejection only when there was no answer (no network, no such host, a timeout,
     * a domain not approved).
     *
     * @param url The address: an approved domain.
     * @param init `{ method, headers, body, redirect, timeout }`.
     * @returns A promise of the response.
     * @example
     * const res = await fetch("https://api.example.com/scores", { method: "POST", body: JSON.stringify(score) });
     * if (res.ok) { const saved = await res.json(); }
     */
    public function fetch(url: string, init?: RequestInit): Promise<Response>
    {
        const promise = new Promise<Response>();
        let method = "GET";
        let headers = "";
        let body: string = null;
        let follow = true;
        let timeout = 0;
        if (init != null)
        {
            if (init.method != null) { method = init.method.toUpper(); }
            if (init.headers != null) { headers = new Headers(init.headers).lines(); }
            body = init.body;
            follow = init.redirect != "manual";
            timeout = init.timeout ?? 0;
        }

        const id = FetchNative.start(method, url, headers, body, follow, timeout);
        if (id < 0)
        {
            promise.fail(new IOException(FetchNative.refusal()));
            return promise;
        }

        EventLoop.watch(() => {
            const state = FetchNative.state(id);
            if (state == 0) { return false; }
            if (state == 2)
            {
                promise.fail(new IOException("fetch " + url + " failed: " + FetchNative.error(id)));
            }
            else
            {
                const response = new Response(FetchNative.body(id), FetchNative.status(id), FetchNative.statusText(id));
                response.url = FetchNative.url(id);
                response.redirected = response.url != url;
                response.headers = Headers.parse(FetchNative.headers(id));
                promise.fulfil(response);
            }
            FetchNative.release(id);
            return true;
        });
        return promise;
    }

    // The engine's half: it sends the request on its own and keeps the answer until it is taken.
    internal class FetchNative
    {
        /**
         * Not for apps.
         *
         * An id, or -1 when the address is refused (refusal() says why: not an approved domain...).
         *
         * @param method The method.
         * @param url The address.
         * @param headers The header lines.
         * @param body The body.
         * @param follow Whether redirects are followed.
         * @param timeout Milliseconds.
         * @returns The id.
         */
        public extern static function start(method: string, url: string, headers: string, body: string, follow: bool, timeout: int): long;

        /**
         * @returns Why the last start was refused.
         */
        public extern static function refusal(): string;

        /**
         * 0 still going, 1 answered, 2 failed.
         *
         * @param id The request.
         * @returns Its state.
         */
        public extern static function state(id: long): int;

        /**
         * @param id The request.
         * @returns Its status.
         */
        public extern static function status(id: long): int;

        /**
         * @param id The request.
         * @returns Its status's words.
         */
        public extern static function statusText(id: long): string;

        /**
         * @param id The request.
         * @returns Where the answer came from.
         */
        public extern static function url(id: long): string;

        /**
         * `Name: value` lines.
         *
         * @param id The request.
         * @returns Its headers.
         */
        public extern static function headers(id: long): string;

        /**
         * @param id The request.
         * @returns Its body.
         */
        public extern static function body(id: long): string;

        /**
         * @param id The request.
         * @returns Why it failed.
         */
        public extern static function error(id: long): string;

        /**
         * Lets the request go.
         *
         * @param id The request.
         */
        public extern static function release(id: long);
    }
}
