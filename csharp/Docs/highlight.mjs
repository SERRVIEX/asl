// ASL's code coloured for the docs: the same kinds of words as the VS Code grammar (csharp/Tools/vscode), each a class
// the page's stylesheet gives the extension's colour. Also JSON, and plain text for anything else.

const FLOW = new Set(["if", "else", "for", "foreach", "while", "do", "switch", "case", "default", "break", "continue",
    "return", "throw", "try", "catch", "finally", "await", "yield", "when", "in", "or", "and", "not"]);
const DECLARE = new Set(["function", "class", "struct", "interface", "enum", "flags", "type", "let", "const", "module",
    "import", "from", "new", "is", "as", "typeof", "operator", "get", "set", "implicit", "explicit", "extends",
    "implements"]);
const MODIFIER = new Set(["public", "private", "protected", "internal", "static", "abstract", "virtual", "override",
    "async", "extern", "final", "ref", "out"]);
const PRIMITIVE = new Set(["any", "unknown", "void", "bool", "char", "byte", "int", "long", "float", "double", "string"]);
const CONSTANT = new Set(["true", "false", "null"]);
const SELF = new Set(["self", "super"]);

const escapeHtml = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const span = (kind, text) => kind ? `<span class="t-${kind}">${escapeHtml(text)}</span>` : escapeHtml(text);

const isIdentStart = c => /[A-Za-z_]/.test(c);
const isIdent = c => /[A-Za-z0-9_]/.test(c);
const isPascal = w => /^[A-Z]/.test(w) && /[a-z]/.test(w);

/** Colours ASL source; returns HTML. */
export function highlightAsl(source)
{
    const out = [];
    const lexer = new Lexer(source, out);
    lexer.code(null);
    return out.join("");
}

class Lexer
{
    constructor(text, out)
    {
        this.s = text;
        this.i = 0;
        this.out = out;
        // what the last real token was, to tell `<` (less than) from `<Tag` (markup) and a type from a call
        this.last = "";
        this.lastKind = "";
        this.beforeLast = "";
    }

    emit(kind, text)
    {
        this.out.push(span(kind, text));
        if (!/^\s+$/.test(text) && kind !== "comment")
        {
            this.beforeKind = this.lastKind;
            this.beforeLast = this.last;
            this.last = text;
            this.lastKind = kind;
        }
    }

    peek(n = 0) { return this.s[this.i + n] ?? ""; }

    // Code until `stop` (a closing brace that ends an interpolation hole or a markup expression) at depth 0
    code(stop)
    {
        let depth = 0;
        while (this.i < this.s.length)
        {
            const c = this.peek();
            if (stop && c === stop && depth === 0) { return; }
            if (c === "{") { depth++; }
            if (c === "}") { depth--; }
            this.token();
        }
    }

    token()
    {
        const s = this.s;
        const c = this.peek();
        const start = this.i;

        if (/\s/.test(c))
        {
            while (/\s/.test(this.peek()) && this.i < s.length) { this.i++; }
            this.out.push(escapeHtml(s.slice(start, this.i)));
            return;
        }
        if (c === "/" && this.peek(1) === "/")
        {
            while (this.i < s.length && this.peek() !== "\n") { this.i++; }
            this.emit("comment", s.slice(start, this.i));
            return;
        }
        if (c === "/" && this.peek(1) === "*")
        {
            const end = s.indexOf("*/", this.i + 2);
            this.i = end < 0 ? s.length : end + 2;
            this.emit("comment", s.slice(start, this.i));
            return;
        }
        if (c === '"' && this.peek(1) === '"' && this.peek(2) === '"')
        {
            const end = s.indexOf('"""', this.i + 3);
            this.i = end < 0 ? s.length : end + 3;
            this.emit("string", s.slice(start, this.i));
            return;
        }
        if (c === "$" && this.peek(1) === '"') { this.interpolated(); return; }
        if (c === '"') { this.quoted('"'); return; }
        if (c === "'") { this.quoted("'"); return; }
        if (/[0-9]/.test(c) || (c === "." && /[0-9]/.test(this.peek(1)) && !isIdent(s[this.i - 1] ?? "")))
        {
            this.number();
            return;
        }
        if (isIdentStart(c)) { this.word(); return; }
        if (c === "<" && this.markupStarts()) { this.tag(); return; }

        // operators and punctuation
        const three = s.slice(this.i, this.i + 4);
        const op = [">>>=", "<<=", ">>=", ">>>", "??=", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "++", "--",
            "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>"].find(o => three.startsWith(o));
        if (op)
        {
            this.i += op.length;
            this.emit(this.last === "operator" ? "func" : "op", op);
            return;
        }
        this.i++;
        this.emit(this.last === "operator" && /[+\-*/%=<>!&|^~]/.test(c) ? "func" : /[+\-*/%=<>!&|^~?:]/.test(c) ? "op" : "punct", c);
    }

    // `<` begins markup where an expression starts and a tag name (or `>` of a fragment) follows
    markupStarts()
    {
        const next = this.peek(1);
        if (!(isIdentStart(next) || next === ">")) { return false; }
        const before = this.last;
        if (before === "" || ["(", ",", "=", "=>", "return", "?", ":", "{", "[", "&&", "||", "??"].includes(before)) { return true; }
        return false;
    }

    tag()
    {
        const s = this.s;
        // <Name or </Name or <> </>
        this.i++;
        this.out.push(span("tagp", "<"));
        let closing = false;
        if (this.peek() === "/") { closing = true; this.i++; this.out.push(span("tagp", "/")); }
        let name = "";
        while (isIdent(this.peek()) || this.peek() === ".") { name += this.peek(); this.i++; }
        if (name) { this.out.push(span(/^[a-z]/.test(name) ? "tag" : "component", name)); }

        // attributes
        let selfClosing = false;
        while (this.i < s.length)
        {
            const c = this.peek();
            if (/\s/.test(c)) { const a = this.i; while (/\s/.test(this.peek())) { this.i++; } this.out.push(escapeHtml(s.slice(a, this.i))); continue; }
            if (c === "/" && this.peek(1) === ">") { this.i += 2; this.out.push(span("tagp", "/>")); selfClosing = true; break; }
            if (c === ">") { this.i++; this.out.push(span("tagp", ">")); break; }
            if (isIdentStart(c))
            {
                const a = this.i;
                while (isIdent(this.peek()) || this.peek() === "-") { this.i++; }
                this.out.push(span("attr", s.slice(a, this.i)));
                continue;
            }
            if (c === "=") { this.i++; this.out.push(span("op", "=")); continue; }
            if (c === '"') { this.quoted('"'); continue; }
            if (c === "{")
            {
                this.i++;
                this.out.push(span("embed", "{"));
                this.last = "{";
                this.code("}");
                if (this.peek() === "}") { this.i++; this.out.push(span("embed", "}")); }
                continue;
            }
            this.i++;
            this.out.push(escapeHtml(c));
        }

        this.last = ">";
        if (closing || selfClosing)
        {
            this.last = ")";   // a whole element is a value, like a closing parenthesis
            return;
        }

        // children: text, {expressions}, nested tags, until </Name>
        while (this.i < s.length)
        {
            const c = this.peek();
            if (c === "<" && this.peek(1) === "/")
            {
                this.tag();
                return;
            }
            if (c === "<" && (isIdentStart(this.peek(1)) || this.peek(1) === ">")) { this.tag(); continue; }
            if (c === "{")
            {
                this.i++;
                this.out.push(span("embed", "{"));
                this.last = "{";
                this.code("}");
                if (this.peek() === "}") { this.i++; this.out.push(span("embed", "}")); }
                continue;
            }
            const a = this.i;
            while (this.i < s.length && this.peek() !== "<" && this.peek() !== "{") { this.i++; }
            this.out.push(span("text", s.slice(a, this.i)));
        }
    }

    quoted(q)
    {
        const s = this.s;
        let html = escapeHtml(q);
        this.i++;
        while (this.i < s.length && this.peek() !== q && this.peek() !== "\n")
        {
            if (this.peek() === "\\")
            {
                html += `</span>${span("escape", s.slice(this.i, this.i + 2))}<span class="t-string">`;
                this.i += 2;
                continue;
            }
            html += escapeHtml(this.peek());
            this.i++;
        }
        if (this.peek() === q) { html += escapeHtml(q); this.i++; }
        this.out.push(`<span class="t-string">${html}</span>`);
        this.last = "\"\"";
        this.lastKind = "string";
    }

    interpolated()
    {
        const s = this.s;
        this.out.push(span("string", '$"'));
        this.i += 2;
        let run = "";
        const flush = () => { if (run) { this.out.push(span("string", run)); run = ""; } };
        while (this.i < s.length && this.peek() !== '"' && this.peek() !== "\n")
        {
            const c = this.peek();
            if (c === "\\") { flush(); this.out.push(span("escape", s.slice(this.i, this.i + 2))); this.i += 2; continue; }
            if (c === "{" && this.peek(1) === "{") { run += "{{"; this.i += 2; continue; }
            if (c === "{")
            {
                flush();
                this.out.push(span("escape", "{"));
                this.i++;
                this.last = "(";
                // the hole's expression, then `,width` and `:format`
                let depth = 0;
                const start = this.i;
                let end = this.i;
                while (end < s.length)
                {
                    const d = s[end];
                    if (d === "{" ) { depth++; }
                    else if (d === "}") { if (depth === 0) { break; } depth--; }
                    else if ((d === ":" || d === ",") && depth === 0 && !/\?/.test(s[end - 1] ?? "")) { break; }
                    else if (d === '"') { end++; while (end < s.length && s[end] !== '"') { end++; } }
                    end++;
                }
                const inner = new Lexer(s.slice(start, end), this.out);
                inner.code(null);
                this.i = end;
                if (this.peek() === "," || this.peek() === ":")
                {
                    const f = this.i;
                    while (this.i < s.length && this.peek() !== "}") { this.i++; }
                    this.out.push(span("escape", s.slice(f, this.i)));
                }
                if (this.peek() === "}") { this.out.push(span("escape", "}")); this.i++; }
                continue;
            }
            run += c;
            this.i++;
        }
        if (this.peek() === '"') { run += '"'; this.i++; }
        flush();
        this.last = "\"\"";
        this.lastKind = "string";
    }

    number()
    {
        const s = this.s;
        const start = this.i;
        if (this.peek() === "0" && /[xXbB]/.test(this.peek(1))) { this.i += 2; while (/[0-9A-Fa-f_]/.test(this.peek())) { this.i++; } }
        else
        {
            while (/[0-9_.]/.test(this.peek()) && !(this.peek() === "." && !/[0-9]/.test(this.peek(1)))) { this.i++; }
            if (/[eE]/.test(this.peek()) && /[0-9+\-]/.test(this.peek(1))) { this.i += 2; while (/[0-9]/.test(this.peek())) { this.i++; } }
        }
        if (/[LlFfDdUu]/.test(this.peek())) { this.i++; }
        this.emit("number", s.slice(start, this.i));
    }

    word()
    {
        const s = this.s;
        const start = this.i;
        while (isIdent(this.peek())) { this.i++; }
        const w = s.slice(start, this.i);
        const prev = this.last;
        let j = this.i;
        while (s[j] === " ") { j++; }
        const next = s[j] ?? "";
        const calls = next === "(" || (next === "<" && /^<[A-Za-z, <>\[\]]+>\s*\(/.test(s.slice(j)));

        let kind;
        if (FLOW.has(w)) { kind = "flow"; }
        else if (DECLARE.has(w)) { kind = "declare"; }
        else if (MODIFIER.has(w)) { kind = "modifier"; }
        else if (PRIMITIVE.has(w)) { kind = "primitive"; }
        else if (CONSTANT.has(w)) { kind = "number"; }
        else if (SELF.has(w)) { kind = "self"; }
        else if (prev === "function" || prev === "operator") { kind = "func"; }
        else if (prev === "new") { kind = "type"; }
        else if (["class", "struct", "interface", "enum", "flags", "type", "extends", "implements"].includes(prev)) { kind = "type"; }
        else if (prev === "module" || (prev === "from" && this.lastKind === "declare")) { kind = "namespace"; }
        else if (prev === "." && this.beforeKind === "namespace") { kind = "namespace"; }   // System.Collections
        else if (prev === "." && isPascal(w) && isPascal(this.beforeLast) && !calls) { kind = "enum"; }
        else if (calls) { kind = "func"; }
        else if (prev === "." ) { kind = isPascal(w) ? "type" : "member"; }
        else if (/^[A-Z][A-Z0-9_]+$/.test(w) && w.length > 1 && w !== "JSON") { kind = "number"; }
        else if (isPascal(w) || w === "JSON") { kind = "type"; }
        else if (next === ":" && s[j + 1] !== ":" && /[,({]\s*$|^\s*$/.test(this.lastText(start))) { kind = "member"; }
        else { kind = "name"; }
        this.emit(kind, w);
    }

    // the text on the line before a position (to tell `name:` of a parameter or object key)
    lastText(at)
    {
        const lineStart = this.s.lastIndexOf("\n", at - 1) + 1;
        return this.s.slice(lineStart, at);
    }
}

/** JSON: keys, strings, numbers, constants. */
export function highlightJson(source)
{
    const token = /("(?:[^"\\]|\\.)*")(\s*:)?|(-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\b|\b(true|false|null)\b|([{}\[\],])/g;
    let html = "";
    let at = 0;
    for (const m of source.matchAll(token))
    {
        html += escapeHtml(source.slice(at, m.index));
        const [, str, colon, num, lit, punct] = m;
        if (str) { html += colon ? span("member", str) + escapeHtml(colon) : span("string", str); }
        else if (num) { html += span("number", num); }
        else if (lit) { html += span("number", lit); }
        else { html += span("punct", punct); }
        at = m.index + m[0].length;
    }
    return html + escapeHtml(source.slice(at));
}

/** A code block by its language. */
export function highlight(source, language)
{
    if (language === "asl" || language === "csharp") { return highlightAsl(source); }
    if (language === "json") { return highlightJson(source); }
    if (language === "sh" || language === "shell" || language === "bash")
    {
        return escapeHtml(source).replace(/^(\s*)([a-zA-Z][\w./-]*)/gm, (m, sp, cmd) => sp + `<span class="t-func">${cmd}</span>`)
            .replace(/(\s)(--?[\w=-]+)/g, (m, sp, flag) => sp + `<span class="t-modifier">${flag}</span>`);
    }
    return escapeHtml(source);
}
