module System.Net
{
    import { Map } from System.Collections;

    /**
     * A URL, taken apart. Pure string work, native, so it parses the same everywhere and needs no network to be tested.
     *
     * @example
     * let ok = false;
     * const uri = Uri.parse("https://example.com/a?b=1", out ok);
     * uri.queryValues().get("b");   // "1"
     */
    public class Uri
    {
        /** "https", "http"... in lower case. */
        public scheme: string;

        /** The host, in lower case. */
        public host: string;

        /** The port (443 or 80 when none is written). */
        public port: int;

        /** The path: "/a/b". */
        public pathPart: string;

        /** What follows `?`, without it. */
        public query: string;

        /** What follows `#`, without it. */
        public fragment: string;

        /**
         * `ok` when it has a scheme (up to `://`) and a host, and a port, if written, 0 to 65535; the port 443 for
         * https, else 80, when none is written. The scheme and the host in lower case, as they compare; an IPv6 host
         * with its brackets (`[::1]`).
         *
         * @param text The URL.
         * @param ok Whether it was one.
         * @returns Its parts.
         */
        public static function parse(text: string, out ok: bool): Uri
        {
            const parts = Uri.parts(text);
            const uri = new Uri();
            uri.scheme = parts[0];
            uri.host = parts[1];
            uri.port = int.parse(parts[2]);
            uri.pathPart = parts[3];
            uri.query = parts[4];
            uri.fragment = parts[5];
            ok = parts[6] == "ok";
            return uri;
        }

        /**
         * `a=1&b=2` taken apart, both halves percent-decoded.
         *
         * @returns The query's names and values.
         */
        public function queryValues(): Map<string, string>
        {
            const values = new Map<string, string>();
            const pairs = Uri.queryPairs(self.query);
            for (let i = 0; i + 1 < pairs.length; i = i + 2) { values.set(pairs[i], pairs[i + 1]); }
            return values;
        }

        /**
         * The port left out when it is the scheme's own.
         *
         * @returns The URL.
         */
        public override function toString(): string
        {
            return Uri.joined([self.scheme, self.host, "" + self.port, self.pathPart, self.query, self.fragment]);
        }

        /**
         * Percent-encoding of the UTF-8. Unreserved characters (letters, digits, - _ . ~) are left alone, which keeps
         * an encoded URL readable and stops a second pass changing it again.
         *
         * @param text The text.
         * @returns It percent-encoded.
         */
        public extern static function encode(text: string): string;

        /**
         * `%xx` and `+` (a space) undone.
         *
         * @param text The text.
         * @returns It decoded.
         */
        public extern static function decode(text: string): string;

        // ---- native ------------------------------------------------------------------------------------

        // scheme, host, port, path, query, fragment, "ok" when it is a URL
        private extern static function parts(text: string): string[];
        private extern static function joined(parts: string[]): string;
        private extern static function queryPairs(query: string): string[];
    }
}