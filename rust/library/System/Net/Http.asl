module System.Net
{
    import { List, Map, KeyValue } from System.Collections;
    import { StringBuilder, Strings, Numbers } from System.Text;

    // A request built a piece at a time, sent with `fetch` (System's): `await HttpRequest.post(url).json(text).send()`.
    // `fetch(url, { method, headers, body })` says the same in one call.

    /** What `HttpRequest.send` answers: the status, the headers and the body. */
    public class HttpResponse
    {
        /** Whether an answer came. */
        public success: bool;

        /** The status. */
        public status: int;

        /** The status's words. */
        public statusText: string;

        /** The headers, names in lower case. */
        public headers: Map<string, string>;

        /** The body. */
        public body: string;

        /**
         * @returns Whether the status is 200 to 299.
         */
        public function isOk(): bool { return self.status >= 200 && self.status < 300; }
    }

    /**
     * A request built a piece at a time.
     *
     * @example
     * const res = await HttpRequest.post(url).header("Authorization", token).json(JSON.stringify(save)).send();
     */
    public class HttpRequest
    {
        private method: string;
        private url: string;
        private headers: Map<string, string>;
        private _body: string;

        /**
         * @param method GET, POST...
         * @param url The address.
         */
        public HttpRequest(method: string, url: string)
        {
            self.method = method;
            self.url = url;
            self.headers = new Map<string, string>();
            self._body = "";
        }

        /**
         * @param url The address.
         * @returns A GET request.
         */
        public static function get(url: string): HttpRequest { return new HttpRequest("GET", url); }

        /**
         * @param url The address.
         * @returns A POST request.
         */
        public static function post(url: string): HttpRequest { return new HttpRequest("POST", url); }

        /**
         * @param url The address.
         * @returns A PUT request.
         */
        public static function put(url: string): HttpRequest { return new HttpRequest("PUT", url); }

        /**
         * @param url The address.
         * @returns A PATCH request.
         */
        public static function patch(url: string): HttpRequest { return new HttpRequest("PATCH", url); }

        /**
         * @param url The address.
         * @returns A DELETE request.
         */
        public static function delete(url: string): HttpRequest { return new HttpRequest("DELETE", url); }

        /**
         * Adds a header.
         *
         * @param name The header.
         * @param value Its value.
         * @returns The request.
         */
        public function header(name: string, value: string): HttpRequest
        {
            self.headers.set(name, value);
            return self;
        }

        /**
         * Sets the body.
         *
         * @param text The body.
         * @returns The request.
         */
        public function body(text: string): HttpRequest
        {
            self._body = text;
            return self;
        }

        /**
         * Sets a JSON body, and its Content-Type.
         *
         * @param text JSON.
         * @returns The request.
         */
        public function json(text: string): HttpRequest
        {
            self._body = text;
            return self.header("Content-Type", "application/json");
        }

        /**
         * Headers as `Name: value` lines, which is how they go on the wire and so the least the host
         * has to understand about them.
         *
         * @returns The lines.
         */
        public function headerText(): string
        {
            const built = new StringBuilder();
            foreach (const [name, value] in self.headers)
            {
                built.append(name).append(": ").append(value).append("\r\n");
            }
            return built.toString();
        }

        /**
         * Sends it: the answer whatever its status, or a rejection when there was none.
         *
         * @returns A promise of the response.
         */
        public async function send(): Promise<HttpResponse>
        {
            const headers = new Headers();
            foreach (const [name, value] in self.headers) { headers.set(name, value); }
            const answer = await fetch(self.url, { method: self.method, headers: headers, body: self._body == "" ? null : self._body });

            const response = new HttpResponse();
            response.success = true;
            response.status = answer.status;
            response.statusText = answer.statusText;
            response.headers = new Map<string, string>();
            answer.headers.forEach((value, name) => { response.headers.set(name.toLower(), value); });
            response.body = await answer.text();
            return response;
        }
    }

    /** HTTP's text. Not for apps: HttpRequest and fetch use it. */
    public static class Http
    {
        /**
         * `HTTP/1.1 200 OK`, headers, a blank line, then the body. Parsed here rather than in the
         * host, so one host binding serves every platform and the parsing is testable without a
         * network.
         *
         * @param raw The response as it came.
         * @returns It taken apart.
         */
        public static function parseResponse(raw: string): HttpResponse
        {
            const response = new HttpResponse();
            response.headers = new Map<string, string>();
            response.body = "";
            response.statusText = "";
            response.status = 0;
            response.success = false;
            if (raw == null) { return response; }

            let split = raw.indexOf("\r\n\r\n");
            let skip = 4;
            if (split < 0) { split = raw.indexOf("\n\n"); skip = 2; }

            let head = raw;
            if (split >= 0)
            {
                head = raw.substring(0, split);
                response.body = raw.substring(split + skip, raw.length - split - skip);
            }

            const lines = head.replace("\r\n", "\n").split("\n");
            if (lines.length == 0) { return response; }

            // `HTTP/1.1 200 OK` - the version, the code, and the rest is the reason phrase, which may
            // contain spaces and is why this is not a three-way split.
            const status = lines[0];
            const firstSpace = status.indexOf(" ");
            if (firstSpace < 0) { return response; }
            const afterVersion = status.substring(firstSpace + 1, status.length - firstSpace - 1);
            const secondSpace = afterVersion.indexOf(" ");
            let code = afterVersion;
            if (secondSpace >= 0)
            {
                code = afterVersion.substring(0, secondSpace);
                response.statusText = afterVersion.substring(secondSpace + 1,
                                                             afterVersion.length - secondSpace - 1);
            }
            let ok = false;
            response.status = Numbers.parseInt(code, out ok);
            if (!ok) { return response; }

            for (let i = 1; i < lines.length; i = i + 1)
            {
                const line = lines[i];
                const colon = line.indexOf(":");
                if (colon < 0) { continue; }
                const name = line.substring(0, colon).trim();
                const value = line.substring(colon + 1, line.length - colon - 1).trim();
                // Lowercased, because a header name is case-insensitive and a caller should not have
                // to guess which case this particular server chose.
                response.headers.set(name.toLower(), value);
            }

            response.success = true;
            return response;
        }
    }
}
