// Builds ASL's docs: every chapter in docs/*.md (in file-name order) into the repository's docs/index.html, one
// self-contained page (its stylesheet, script and search index inside), opened straight from the disk or served anywhere.
//
//   node build.mjs            writes ../../docs/index.html
//   node build.mjs --watch    and again whenever a chapter, the stylesheet or the script changes
//
// A chapter is `# Title`, its sections `## Title`, theirs `### Title`; they are numbered 1, 1.1, 1.1.1 by where they
// stand. Code fences say their language (```asl, ```json, ```sh); ```asl error is an example that does not compile, on
// purpose, and ```asl ui one that is a UI (`check.mjs` checks each as it says). `> **Note**` and `> **Tip**` begin call-outs.
import { readFileSync, writeFileSync, mkdirSync, readdirSync, watch } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { highlight } from "./highlight.mjs";

// The words ASL reserves (Lexing/Lexer.cs) and those it reads by place (function, type, get, set...), and the attributes
// the compiler acts on: each one an address of its own (#ref, #final, #Inline) and a row of the keyword index.
const KEYWORDS = {
    "Declarations": ["module", "import", "from", "function", "class", "struct", "interface", "enum", "flags", "type", "extends",
        "implements", "operator", "implicit", "explicit", "get", "set", "let", "const", "new"],
    "Modifiers": ["public", "private", "protected", "internal", "static", "abstract", "extern", "virtual", "override",
        "final", "async", "ref", "out", "in"],
    "Control flow": ["if", "else", "for", "foreach", "while", "do", "switch", "case", "default", "when", "break", "continue",
        "return", "yield", "await", "try", "catch", "finally", "throw", "using"],
    "Expressions": ["self", "super", "null", "true", "false", "is", "as", "typeof", "keyof"],
    "Types": ["any", "object", "void", "bool", "char", "byte", "int", "long", "float", "double", "string"],
    "Attributes": ["@Inline", "@Obsolete", "@Sequential"],
};
// English words too common in titles to tell a section by: these find theirs by the code that shows them
const COMMON = new Set(["in", "and", "or", "not", "as", "is", "for", "do", "if", "new", "set", "get", "type", "from", "when",
    "case", "default", "let", "const", "return", "using", "out", "true", "false", "null", "string", "any", "final", "self"]);
const term = s => s.trim().toLowerCase().replace(/^@/, "").replace(/\(\)$/, "");

const here = dirname(fileURLToPath(import.meta.url));
const docs = join(here, "docs");

const escapeHtml = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const slug = s => s.toLowerCase().replace(/`/g, "").replace(/<[^>]+>/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

// ---- inline: `code`, **bold**, *italic*, [links](#id or url) -----------------------------------------

function inline(text)
{
    const parts = [];
    let at = 0;
    for (const m of text.matchAll(/`([^`]+)`/g))
    {
        parts.push(prose(text.slice(at, m.index)));
        parts.push(`<code>${escapeHtml(m[1])}</code>`);
        at = m.index + m[0].length;
    }
    parts.push(prose(text.slice(at)));
    return parts.join("");
}

function prose(text)
{
    return escapeHtml(text)
        .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
        .replace(/(^|[\s(])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>")
        .replace(/\[([^\]]+)\]\(([^)]+)\)/g, (m, label, href) =>
            href.startsWith("#") ? `<a href="${href}" data-link="${href.slice(1)}">${label}</a>`
                : `<a href="${href}" target="_blank" rel="noopener">${label}</a>`);
}

// ---- blocks ----------------------------------------------------------------------------------------------

function render(markdown, chapterNumber)
{
    const lines = markdown.replace(/\r\n/g, "\n").split("\n");
    const html = [];
    const toc = [];          // { level, number, title, id }
    const search = [];       // { id, number, title, text }
    let chapter = null;
    let section = 0;
    let sub = 0;
    let current = null;      // the search entry text is gathered into

    const addText = t =>
    {
        if (!current) { return; }
        for (const m of t.matchAll(/`([^`]+)`/g)) { current.codes.push(term(m[1])); }
        current.text += " " + t.replace(/[`*#>|]/g, " ").replace(/\s+/g, " ");
    };
    const headCodes = title => [...title.matchAll(/`([^`]+)`/g)].map(m => term(m[1]));

    for (let i = 0; i < lines.length; i++)
    {
        const line = lines[i];

        // fenced code
        const fence = line.match(/^```(\w*)(?:\s+\w+)?\s*$/);
        if (fence)
        {
            const language = fence[1] || "text";
            const body = [];
            i++;
            while (i < lines.length && !/^```\s*$/.test(lines[i])) { body.push(lines[i]); i++; }
            const code = body.join("\n");
            addText(code);
            if (current) { current.fence += " " + code; }
            html.push(`<div class="code" data-lang="${language}"><div class="code-bar"><span>${language === "text" ? "" : language}</span><button class="copy" type="button" aria-label="Copy code">Copy</button></div><pre><code>${highlight(code, language)}</code></pre></div>`);
            continue;
        }

        // `<!-- keywords: ref, out -->`: the section is where these words are explained
        const claim = line.match(/^<!--\s*keywords:\s*(.*?)\s*-->\s*$/);
        if (claim)
        {
            if (current) { current.claims.push(...claim[1].split(",").map(term).filter(Boolean)); }
            continue;
        }

        // headings
        const heading = line.match(/^(#{1,3})\s+(.*)$/);
        if (heading)
        {
            const level = heading[1].length;
            const title = heading[2].trim();
            if (level === 1)
            {
                chapter = { title, id: slug(title) };
                section = 0;
                sub = 0;
                const number = `${chapterNumber}`;
                html.push(`<h1 id="${chapter.id}"><span class="num">${number}</span><span class="title">${inline(title)}</span></h1>`);
                current = { id: chapter.id, number, title, text: "", fence: "", codes: [], claims: [], head: headCodes(title), level: 1 };
                search.push(current);
                continue;
            }
            if (level === 2) { section++; sub = 0; } else { sub++; }
            const number = level === 2 ? `${chapterNumber}.${section}` : `${chapterNumber}.${section}.${sub}`;
            const id = `${chapter.id}--${slug(title)}`;
            toc.push({ level, number, title, id });
            html.push(`<h${level} id="${id}"><a class="anchor" href="#${id}" data-link="${id}" aria-label="Link to this section">#</a><span class="num">${number}</span><span class="title">${inline(title)}</span></h${level}>`);
            current = { id, number, title, text: "", fence: "", codes: [], claims: [], head: headCodes(title), level };
            search.push(current);
            continue;
        }

        // table
        if (/^\|/.test(line))
        {
            const rows = [];
            while (i < lines.length && /^\|/.test(lines[i])) { rows.push(lines[i]); i++; }
            i--;
            const cells = r => r.replace(/^\||\|\s*$/g, "").split(/(?<!\\)\|/).map(c => c.trim().replace(/\\\|/g, "|"));
            const head = cells(rows[0]);
            const body = rows.slice(2).map(cells);
            rows.filter(r => !/^\|[\s:|-]+$/.test(r)).forEach(r => addText(r));
            html.push(`<div class="table"><table><thead><tr>${head.map(h => `<th>${inline(h)}</th>`).join("")}</tr></thead><tbody>${body.map(r => `<tr>${r.map(c => `<td>${inline(c)}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`);
            continue;
        }

        // call-out
        if (/^>\s?/.test(line))
        {
            const body = [];
            while (i < lines.length && /^>\s?/.test(lines[i])) { body.push(lines[i].replace(/^>\s?/, "")); i++; }
            i--;
            const text = body.join(" ");
            addText(text);
            const kind = /^\*\*(Tip)/i.test(text) ? "tip" : /^\*\*(Warning|Careful)/i.test(text) ? "warn" : "note";
            html.push(`<aside class="callout ${kind}">${inline(text)}</aside>`);
            continue;
        }

        // lists: items may continue on indented lines
        const item = line.match(/^(\s*)([-*]|\d+\.)\s+(.*)$/);
        if (item)
        {
            const ordered = /\d/.test(item[2]);
            const items = [];
            while (i < lines.length)
            {
                const m = lines[i].match(/^(\s*)([-*]|\d+\.)\s+(.*)$/);
                if (m && m[1].length === 0) { items.push(m[3]); i++; continue; }
                if (items.length && /^\s{2,}\S/.test(lines[i]) && !/^\s*```/.test(lines[i])) { items[items.length - 1] += " " + lines[i].trim(); i++; continue; }
                break;
            }
            i--;
            items.forEach(addText);
            const tag = ordered ? "ol" : "ul";
            html.push(`<${tag}>${items.map(t => `<li>${inline(t)}</li>`).join("")}</${tag}>`);
            continue;
        }

        if (/^\s*$/.test(line)) { continue; }
        if (/^---\s*$/.test(line)) { html.push("<hr>"); continue; }

        // paragraph: lines until a blank or another block
        const para = [line];
        while (i + 1 < lines.length && !/^\s*$/.test(lines[i + 1]) && !/^(#{1,3}\s|```|\||>|\s*([-*]|\d+\.)\s)/.test(lines[i + 1]))
        {
            para.push(lines[++i]);
        }
        const text = para.join(" ");
        addText(text);
        html.push(`<p>${inline(text)}</p>`);
    }

    return { chapter, html: html.join("\n"), toc, search };
}

// ---- the page --------------------------------------------------------------------------------------------

function build()
{
    const files = readdirSync(docs).filter(f => f.endsWith(".md")).sort();
    const chapters = files.map((file, index) =>
    {
        const made = render(readFileSync(join(docs, file), "utf8"), index + 1);
        if (!made.chapter) { throw new Error(`${file} has no '# Title'`); }
        return { number: index + 1, ...made };
    });

    // ---- where each keyword is explained, and the index of them ----

    const entries = chapters.flatMap(c => c.search.map(s => ({ ...s, chapter: c })));
    const words = s => s.toLowerCase().replace(/`/g, "").split(/[^a-z0-9@]+/).filter(Boolean);
    function explainedAt(name)
    {
        const t = term(name);
        const exact = new RegExp(`(^|[^A-Za-z0-9_@])@?${t}([^A-Za-z0-9_]|$)`, "gi");
        let best = null;
        let bestScore = 0;
        for (const e of entries)
        {
            let score = e.claims.includes(t) ? 1000 : 0;
            if (e.head.includes(t)) { score += 100; }
            else if (e.head.some(h => h.split(/\s+/)[0] === t)) { score += 60; }
            if (!COMMON.has(t) && words(e.title).includes(t)) { score += 40; }
            score += 4 * Math.min(6, e.codes.filter(c => c === t).length);
            score += 2 * Math.min(4, e.codes.filter(c => c !== t && c.split(/[\s(<:]+/)[0] === t).length);
            score += 0.25 * Math.min(8, (e.fence.match(exact) || []).length);
            if (score > bestScore) { best = e; bestScore = score; }
        }
        return best;
    }

    const keys = {};
    const indexRows = [];
    for (const [group, names] of Object.entries(KEYWORDS))
    {
        const rows = [];
        for (const name of names)
        {
            const at = explainedAt(name);
            if (!at) { continue; }
            keys[term(name)] = at.id;
            rows.push(`<tr><td><a href="#${term(name)}" data-link="${term(name)}"><code>${escapeHtml(name)}</code></a></td><td><a href="#${at.id}" data-link="${at.id}"><span class="num">${at.number}</span> ${inline(at.title)}</a><span class="where">${escapeHtml(at.chapter.chapter.title.replace(/`/g, ""))}</span></td></tr>`);
        }
        indexRows.push({ group, rows });
    }
    // every word a section claims is an address too (#lambda, #usestate), and so is every name a heading shows as
    // code (#icomparer)
    for (const e of entries)
    {
        for (const c of e.claims) { if (!(c in keys)) { keys[c] = e.id; } }
    }
    for (const e of entries)
    {
        for (const h of e.head) { if (/^[a-z_][a-z0-9_]*$/.test(h) && !(h in keys)) { keys[h] = e.id; } }
    }

    const indexNumber = chapters.length + 1;
    const indexId = "keyword-index";
    const indexToc = indexRows.map((g, i) => ({ level: 2, number: `${indexNumber}.${i + 1}`, title: g.group, id: `${indexId}--${slug(g.group)}` }));
    chapters.push({
        number: indexNumber,
        chapter: { title: "Keyword index", id: indexId },
        toc: indexToc,
        search: [],
        html: `<h1 id="${indexId}"><span class="num">${indexNumber}</span>Keyword index</h1>
<p>Every word ASL reserves, and the attributes the compiler acts on, with the section that explains it. Each one is an
address of its own: <a href="#ref" data-link="ref"><code>#ref</code></a>, <a href="#final" data-link="final"><code>#final</code></a>
and <a href="#inline" data-link="inline"><code>#inline</code></a> open the section, and so does any word after
the <code>#</code> that a section is about.</p>
${indexRows.map((g, i) => `<h2 id="${indexToc[i].id}"><a class="anchor" href="#${indexToc[i].id}" data-link="${indexToc[i].id}" aria-label="Link to this section">#</a><span class="num">${indexToc[i].number}</span>${g.group}</h2>
<div class="table keywords"><table><thead><tr><th>Keyword</th><th>Explained in</th></tr></thead><tbody>${g.rows.join("")}</tbody></table></div>`).join("\n")}`,
    });

    const nav = chapters.map(c => `<li class="chapter" data-chapter="${c.chapter.id}">
  <a href="#${c.chapter.id}" data-link="${c.chapter.id}" class="chapter-link"><span class="num">${c.number}</span><span class="label">${escapeHtml(c.chapter.title.replace(/`/g, ""))}</span></a>
  <ul class="sections">${c.toc.filter(t => t.level === 2).map(t => `<li><a href="#${t.id}" data-link="${t.id}"><span class="num">${t.number}</span><span class="label">${inline(t.title)}</span></a></li>`).join("")}</ul>
</li>`).join("\n");

    const icon = readFileSync(join(here, "icon.svg"), "utf8");
    const iconData = "data:image/svg+xml," + encodeURIComponent(icon);
    const articles = chapters.map((c, i) =>
    {
        const prev = chapters[i - 1];
        const next = chapters[i + 1];
        const pager = `<nav class="pager">${prev ? `<a class="prev" href="#${prev.chapter.id}" data-link="${prev.chapter.id}"><small>Previous</small><span>${prev.number}. ${escapeHtml(prev.chapter.title.replace(/`/g, ""))}</span></a>` : "<span></span>"}${next ? `<a class="next" href="#${next.chapter.id}" data-link="${next.chapter.id}"><small>Next</small><span>${next.number}. ${escapeHtml(next.chapter.title.replace(/`/g, ""))}</span></a>` : "<span></span>"}</nav>`;
        const onPage = `<ul>${c.toc.map(t => `<li class="l${t.level}"><a href="#${t.id}" data-link="${t.id}"><span class="num">${t.number}</span>${inline(t.title)}</a></li>`).join("")}</ul>`;
        return `<article class="chapter-page" data-chapter="${c.chapter.id}" hidden>
<div class="content">${i === 0 ? `<div class="hero"><img src="${iconData}" alt="ASL" width="132" height="132"></div>` : ""}${c.html}${pager}</div>
<aside class="on-page"><div class="on-page-inner"><h2>On this page</h2>${onPage}</div></aside>
</article>`;
    }).join("\n");

    const index = chapters.flatMap(c => c.search.map(s => ({ c: c.chapter.title.replace(/`/g, ""), id: s.id, n: s.number, t: s.title.replace(/`/g, ""), x: s.text.trim().slice(0, 4000), k: [...new Set([...s.head, ...s.codes])].filter(k => k.length <= 40), h: s.head })));
    const css = readFileSync(join(here, "site.css"), "utf8");
    const js = readFileSync(join(here, "site.js"), "utf8");

    const page = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ASL 1.0 Docs</title>
<link rel="icon" href="${iconData}">
<script>try { const t = localStorage.getItem("asl-docs-theme"); if (t) { document.documentElement.dataset.theme = t; } } catch { }</script>
<style>${css}</style>
</head>
<body>
<header class="top">
  <div class="progress" aria-hidden="true"></div>
  <button class="menu" type="button" aria-label="Open the contents"><svg viewBox="0 0 24 24" width="20" height="20"><path d="M4 7h16M4 12h16M4 17h16" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg></button>
  <a class="brand" href="#${chapters[0].chapter.id}" data-link="${chapters[0].chapter.id}"><img src="${iconData}" alt="" width="32" height="32"><span>ASL 1.0</span><small>Advanced Scripting Language</small></a>
  <div class="search">
    <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><circle cx="11" cy="11" r="7" fill="none" stroke="currentColor" stroke-width="2"/><path d="M20 20l-4-4" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>
    <input type="search" placeholder="Search the docs, or a keyword: ref, final, async…" aria-label="Search the docs" autocomplete="off" spellcheck="false">
    <kbd>⌘K</kbd>
    <div class="results" hidden></div>
  </div>
  <button class="theme" type="button" aria-label="Switch light and dark"><svg viewBox="0 0 24 24" width="18" height="18"><path d="M12 3a9 9 0 1 0 9 9 7 7 0 0 1-9-9z" fill="currentColor"/></svg></button>
</header>
<div class="shell">
  <nav class="sidebar" aria-label="Contents"><ol class="chapters">${nav}</ol></nav>
  <div class="scrim" hidden></div>
  <main>${articles}</main>
</div>
<div class="toast" role="status" aria-live="polite"></div>
<script>const SEARCH = ${JSON.stringify(index)}; const KEYS = ${JSON.stringify(keys)};</script>
<script>${js}</script>
</body>
</html>`;

    const out = join(here, "..", "..", "docs");
    mkdirSync(out, { recursive: true });
    writeFileSync(join(out, "index.html"), page);
    const sections = chapters.reduce((n, c) => n + c.toc.length, 0);
    console.log(`docs/index.html written: ${chapters.length} chapters, ${sections} sections, ${(page.length / 1024).toFixed(0)} KB`);
}

build();
if (process.argv.includes("--watch"))
{
    let timer = null;
    const again = () => { clearTimeout(timer); timer = setTimeout(() => { try { build(); } catch (e) { console.error(e.message); } }, 100); };
    watch(docs, again);
    watch(join(here, "site.css"), again);
    watch(join(here, "site.js"), again);
    console.log("watching docs/, site.css, site.js");
}
