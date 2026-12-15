// ASL's docs in the browser: one chapter shown at a time (the address says which: #chapter or #chapter--section, or a
// word: #ref, #final, #inline open the section that explains it, and any other word the section search finds best),
// the contents beside it following the reading, search over every section by whole words and code, copy buttons,
// links copied from a heading's #, light and dark.
(() =>
{
    const pages = [...document.querySelectorAll(".chapter-page")];
    const chapters = [...document.querySelectorAll(".sidebar .chapter")];
    const byId = id => (id ? document.getElementById(id) : null);
    const first = pages[0].dataset.chapter;
    let shown = null;

    // ---- the index the search reads, made once ----

    const wordsOf = text => text.toLowerCase().match(/[a-z0-9_@$]+/g) || [];
    const entries = SEARCH.map(e =>
    {
        const title = e.t.toLowerCase();
        return {
            ...e,
            title,
            titleWords: new Set(wordsOf(e.t)),
            codes: new Set(e.k),
            heads: new Set(e.h),
            text: (e.c + " " + e.x).toLowerCase(),
            words: wordsOf(e.x),
        };
    });

    // ---- where an address leads ----

    function resolve(raw)
    {
        let id = raw;
        try { id = decodeURIComponent(raw); } catch { }
        if (!id) { return { id: first }; }
        if (byId(id)) { return { id }; }
        const key = id.toLowerCase().replace(/^@/, "");
        if (KEYS[key] && byId(KEYS[key])) { return { id: KEYS[key], terms: [key] }; }
        // a word no section is named by: the section the search puts first
        const query = id.replace(/[-_+]+/g, " ");
        const top = rank(query)[0];
        return top ? { id: top.entry.id, terms: terms(query) } : { id: first };
    }

    function chapterOf(id)
    {
        const target = byId(id);
        const page = target ? target.closest(".chapter-page") : null;
        return page ? page.dataset.chapter : first;
    }

    function show(chapter)
    {
        if (shown === chapter) { return; }
        pages.forEach(p => { p.hidden = p.dataset.chapter !== chapter; });
        chapters.forEach(c => c.classList.toggle("current", c.dataset.chapter === chapter));
        shown = chapter;
        const page = pages.find(p => p.dataset.chapter === chapter);
        const title = page.querySelector("h1");
        document.title = (title ? title.textContent.replace(/^\d+/, "").trim() + " · " : "") + "ASL Docs";
        const current = document.querySelector(".sidebar .chapter.current");
        if (current) { current.scrollIntoView({ block: "nearest" }); }
    }

    // scrolls the heading to just under the top bar; the page is laid out again first, as the chapter may just have
    // been shown
    function scrollToHeading(target, smooth)
    {
        const top = document.querySelector(".top").offsetHeight + 18;
        const place = () =>
        {
            const y = target.tagName === "H1" ? 0 : target.getBoundingClientRect().top + window.scrollY - top;
            window.scrollTo({ top: Math.max(0, y), behavior: smooth ? "smooth" : "auto" });
        };
        place();
        if (!smooth) { requestAnimationFrame(place); }
    }

    function flash(target)
    {
        if (target.tagName === "H1") { return; }
        target.classList.remove("flash");
        void target.offsetWidth;
        target.classList.add("flash");
    }

    function go(address, { push = true, smooth = false, terms: wanted = null } = {})
    {
        const found = resolve(address);
        const id = found.id;
        show(chapterOf(id));
        const hash = "#" + id;
        if (location.hash !== hash)
        {
            if (push) { history.pushState(null, "", hash); }
            else { history.replaceState(null, "", hash); }
        }
        unmark();
        const target = byId(id);
        if (target)
        {
            scrollToHeading(target, smooth);
            flash(target);
            const marking = wanted || found.terms;
            if (marking && marking.length) { markSection(target, marking); }
        }
        document.body.classList.remove("nav-open");
        spy();
    }

    document.addEventListener("click", e =>
    {
        const link = e.target.closest("a[data-link]");
        if (!link || e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) { return; }
        e.preventDefault();
        if (link.classList.contains("anchor")) { copyLink(link.dataset.link); }
        closeResults();
        go(link.dataset.link, { smooth: link.closest(".on-page") !== null || link.classList.contains("anchor") });
    });
    // an address typed or pasted, a plain link, back and forward: whatever changed the hash
    window.addEventListener("hashchange", () => go(location.hash.slice(1), { push: false }));

    // ---- the words searched for, marked in the section they led to ----

    function sectionNodes(heading)
    {
        // from the heading to the next heading of its level or above
        const level = Number(heading.tagName[1]);
        const nodes = [];
        for (let n = heading.nextElementSibling; n; n = n.nextElementSibling)
        {
            if (/^H[1-6]$/.test(n.tagName) && Number(n.tagName[1]) <= level) { break; }
            if (n.classList.contains("pager")) { break; }
            nodes.push(n);
        }
        return nodes;
    }

    function markSection(heading, words)
    {
        const pattern = new RegExp(`(^|[^A-Za-z0-9_])(@?(?:${words.map(w => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")}))(?![A-Za-z0-9_])`, "gi");
        for (const root of [heading, ...sectionNodes(heading)])
        {
            const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
                acceptNode: n => n.parentElement.closest(".code-bar, .anchor, .num, button") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
            });
            const texts = [];
            while (walker.nextNode()) { texts.push(walker.currentNode); }
            for (const node of texts)
            {
                const value = node.nodeValue;
                pattern.lastIndex = 0;
                if (!pattern.test(value)) { continue; }
                pattern.lastIndex = 0;
                const frag = document.createDocumentFragment();
                let at = 0;
                for (const m of value.matchAll(pattern))
                {
                    const start = m.index + m[1].length;
                    frag.append(value.slice(at, start));
                    const mark = document.createElement("mark");
                    mark.className = "hit";
                    mark.textContent = m[2];
                    frag.append(mark);
                    at = start + m[2].length;
                }
                frag.append(value.slice(at));
                node.replaceWith(frag);
            }
        }
    }

    function unmark()
    {
        document.querySelectorAll("mark.hit").forEach(m =>
        {
            const parent = m.parentNode;
            m.replaceWith(m.textContent);
            parent.normalize();
        });
    }

    // ---- the section being read ----

    let ticking = false;
    function spy()
    {
        const page = pages.find(p => !p.hidden);
        if (!page) { return; }
        const headings = [...page.querySelectorAll(".content h2, .content h3")];
        const line = document.querySelector(".top").offsetHeight + 40;
        let current = null;
        for (const h of headings)
        {
            if (h.getBoundingClientRect().top <= line) { current = h; } else { break; }
        }
        // at the very bottom, the last heading is the one being read even when it cannot reach the top
        if (headings.length && window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 4)
        {
            current = headings[headings.length - 1];
        }
        const section = current && current.tagName === "H3"
            ? [...headings].reverse().find(h => h.tagName === "H2" && h.compareDocumentPosition(current) & Node.DOCUMENT_POSITION_FOLLOWING)
            : current;
        document.querySelectorAll(".sections a.active, .on-page a.active").forEach(a => a.classList.remove("active"));
        if (section)
        {
            const a = document.querySelector(`.sections a[data-link="${section.id}"]`);
            if (a) { a.classList.add("active"); }
        }
        if (current)
        {
            const a = page.querySelector(`.on-page a[data-link="${current.id}"]`);
            if (a)
            {
                a.classList.add("active");
                const box = a.closest(".on-page-inner");
                const r = a.getBoundingClientRect();
                const b = box.getBoundingClientRect();
                if (r.top < b.top || r.bottom > b.bottom) { box.scrollTop += r.top - b.top - b.height / 2; }
            }
        }
        progress.style.transform = `scaleX(${Math.min(1, window.scrollY / Math.max(1, document.documentElement.scrollHeight - window.innerHeight))})`;
    }
    const progress = document.querySelector(".progress");
    window.addEventListener("scroll", () =>
    {
        if (!ticking) { ticking = true; requestAnimationFrame(() => { ticking = false; spy(); }); }
    }, { passive: true });

    // ---- search: whole words first, then the start of a word; a name in code counts most ----

    const input = document.querySelector(".search input");
    const results = document.querySelector(".results");
    let picked = 0;

    const escape = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    const escapeRe = s => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const terms = query => query.toLowerCase().replace(/[`"]/g, "").split(/\s+/).map(w => w.replace(/^@/, "").replace(/\(\)$/, "")).filter(Boolean);

    // words from other languages, and the word these docs use for them
    const SYNONYMS = {
        lambda: "arrow", lambdas: "arrow", arrow: "=>", this: "self", export: "public", readonly: "final",
        sealed: "final", var: "let", base: "super", delegate: "function", delegates: "function", foreach: "for",
        nullable: "null", optional: "?", template: "$", interpolation: "$", dictionary: "map", hashmap: "map",
        hashset: "set", array: "arrays", exception: "exceptions", error: "exceptions", promise: "async",
        coroutine: "generators", iterator: "yield", generator: "yield", cast: "as", instanceof: "is", pointer: "ref",
        pointers: "ref", reference: "ref", references: "ref", attribute: "attributes", annotation: "attributes",
        decorator: "attributes", reflection: "typeof", dispose: "using", destructor: "using",
    };

    const count = (text, w) => { let n = 0; for (let at = text.indexOf(w); at >= 0; at = text.indexOf(w, at + w.length)) { n++; } return n; };

    function scoreWord(e, w)
    {
        const own = scoreOwn(e, w);
        const other = SYNONYMS[w];
        return other ? Math.max(own, scoreOwn(e, other) * 0.9) : own;
    }

    function scoreOwn(e, w)
    {
        const symbol = !/[a-z0-9_]/.test(w);       // `??`, `=>`, `?.`: what code shows them counts most
        if (symbol)
        {
            let shown = 0;
            for (const c of e.codes) { if (c.includes(w)) { shown++; } }
            if (e.title.includes(w)) { shown += 6; }
            const n = count(e.text, w);
            return shown || n ? shown * 6 + Math.min(n, 12) : 0;
        }
        let score = 0;
        if (e.heads.has(w)) { score += 60; }
        if (e.codes.has(w)) { score += 30; }
        else
        {
            for (const c of e.codes) { if (c.startsWith(w + " ") || c.startsWith(w + "(") || c.startsWith(w + "<") || c.startsWith(w + ".")) { score += 12; break; } }
        }
        if (e.titleWords.has(w)) { score += 40; }
        else
        {
            for (const t of e.titleWords) { if (t.startsWith(w)) { score += w.length >= 3 ? 16 : 6; break; } }
        }
        let exact = 0;
        let prefix = 0;
        for (const word of e.words)
        {
            if (word === w) { exact++; } else if (w.length >= 2 && word.startsWith(w)) { prefix++; }
        }
        score += 7 * Math.log2(1 + exact) + Math.min(prefix, 4) * (w.length >= 3 ? 0.6 : 0.2);
        if (!score && w.length >= 4 && e.text.includes(w)) { score += 0.3; }
        return score;
    }

    function rank(query)
    {
        const words = terms(query);
        if (!words.length) { return []; }
        const phrase = words.length > 1 ? words.join(" ") : null;
        const scored = [];
        for (const entry of entries)
        {
            let total = 0;
            let all = true;
            for (const w of words)
            {
                const s = scoreWord(entry, w);
                if (!s) { all = false; break; }
                total += s;
            }
            if (!all) { continue; }
            if (phrase)
            {
                if (entry.title.includes(phrase)) { total += 40; }
                else if (entry.codes.has(phrase)) { total += 40; }
                else if (entry.text.includes(phrase)) { total += 10; }
            }
            // a word with a section of its own (#ref) puts that section first
            if (words.length === 1 && KEYS[words[0]] === entry.id) { total += 200; }
            scored.push({ entry, score: total });
        }
        scored.sort((a, b) => b.score - a.score);
        return scored;
    }

    function mark(text, words)
    {
        let html = escape(text);
        for (const w of words)
        {
            const re = /[a-z0-9_]/.test(w)
                ? new RegExp(`(^|[^A-Za-z0-9_])(${escapeRe(escape(w))}[A-Za-z0-9_]*)`, "gi")
                : new RegExp(`()(${escapeRe(escape(w))})`, "gi");
            html = html.replace(re, "$1<mark>$2</mark>");
        }
        return html;
    }

    function snippet(text, words)
    {
        let at = -1;
        for (const w of words)
        {
            const m = new RegExp(/[a-z0-9_]/.test(w) ? `(^|[^A-Za-z0-9_])${escapeRe(w)}(?![A-Za-z0-9_])` : escapeRe(w), "i").exec(text)
                || new RegExp(escapeRe(w), "i").exec(text);
            if (m) { at = m.index; break; }
        }
        if (at < 0) { return text.slice(0, 120); }
        const from = Math.max(0, at - 50);
        return (from > 0 ? "…" : "") + text.slice(from, from + 150) + (from + 150 < text.length ? "…" : "");
    }

    let lastWords = [];
    function search(query)
    {
        const words = terms(query);
        lastWords = [...words, ...words.map(w => SYNONYMS[w]).filter(w => w && /^[a-z]+$/.test(w))];
        if (!words.length) { closeResults(); return; }
        const top = rank(query).slice(0, 40);
        picked = 0;
        const keyword = words.length === 1 && KEYS[words[0]];
        results.innerHTML = top.length
            ? `<div class="r-head">${top.length === 40 ? "40+" : top.length} ${top.length === 1 ? "section" : "sections"}<span>↑↓ to move · Enter to open</span></div>` + top.map(({ entry }, i) =>
                `<a href="#${entry.id}" data-link="${entry.id}" class="${i === 0 ? "active" : ""}"><div class="r-title"><span class="num">${entry.n}</span><span class="r-name">${mark(entry.t, words)}</span>${keyword === entry.id ? `<span class="badge">keyword</span>` : ""}<span class="r-chapter">${escape(entry.c)}</span></div><div class="r-text">${mark(snippet(entry.x, words), words)}</div></a>`).join("")
            : `<div class="empty">Nothing found for “${escape(query)}”</div>`;
        results.hidden = false;
    }

    function closeResults() { results.hidden = true; }

    function openResult(link)
    {
        closeResults();
        input.blur();
        go(link.dataset.link, { terms: lastWords });
    }

    if (matchMedia("(max-width: 900px)").matches) { input.placeholder = "Search"; }
    input.addEventListener("input", () => search(input.value.trim()));
    input.addEventListener("focus", () => { if (input.value.trim()) { search(input.value.trim()); } });
    input.addEventListener("keydown", e =>
    {
        const links = [...results.querySelectorAll("a")];
        if (e.key === "ArrowDown" || e.key === "ArrowUp")
        {
            e.preventDefault();
            if (!links.length) { return; }
            picked = (picked + (e.key === "ArrowDown" ? 1 : -1) + links.length) % links.length;
            links.forEach((a, i) => a.classList.toggle("active", i === picked));
            links[picked].scrollIntoView({ block: "nearest" });
        }
        else if (e.key === "Enter" && links[picked])
        {
            e.preventDefault();
            openResult(links[picked]);
        }
        else if (e.key === "Escape") { closeResults(); input.blur(); }
    });
    results.addEventListener("click", e =>
    {
        const link = e.target.closest("a[data-link]");
        if (!link || e.metaKey || e.ctrlKey) { return; }
        e.preventDefault();
        e.stopPropagation();
        openResult(link);
    });
    document.addEventListener("click", e => { if (!e.target.closest(".search")) { closeResults(); } });
    document.addEventListener("keydown", e =>
    {
        const typing = /INPUT|TEXTAREA/.test(document.activeElement.tagName);
        if ((e.key === "/" && !typing) || (e.key.toLowerCase() === "k" && (e.metaKey || e.ctrlKey)))
        {
            e.preventDefault();
            input.focus();
            input.select();
        }
        else if (e.key === "Escape" && !typing) { unmark(); }
    });

    // ---- copy ----

    const toast = document.querySelector(".toast");
    let toastTimer = 0;
    function say(text)
    {
        toast.textContent = text;
        toast.classList.add("on");
        clearTimeout(toastTimer);
        toastTimer = setTimeout(() => toast.classList.remove("on"), 1600);
    }

    function copyLink(id)
    {
        const url = location.href.replace(/#.*$/, "") + "#" + id;
        if (navigator.clipboard) { navigator.clipboard.writeText(url).then(() => say("Link copied"), () => {}); }
    }

    document.addEventListener("click", e =>
    {
        const button = e.target.closest(".copy");
        if (!button) { return; }
        const code = button.closest(".code").querySelector("pre").innerText;
        const done = () =>
        {
            button.textContent = "Copied";
            button.classList.add("done");
            setTimeout(() => { button.textContent = "Copy"; button.classList.remove("done"); }, 1400);
        };
        if (navigator.clipboard) { navigator.clipboard.writeText(code).then(done, () => {}); }
    });

    // ---- the contents on a phone ----

    document.querySelector(".menu").addEventListener("click", () => document.body.classList.toggle("nav-open"));
    document.querySelector(".scrim").addEventListener("click", () => document.body.classList.remove("nav-open"));

    // ---- light and dark ----

    const root = document.documentElement;
    const stored = () => { try { return localStorage.getItem("asl-docs-theme"); } catch { return null; } };
    const theme = stored();
    if (theme) { root.dataset.theme = theme; }
    document.querySelector(".theme").addEventListener("click", () =>
    {
        const dark = root.dataset.theme ? root.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
        root.dataset.theme = dark ? "light" : "dark";
        try { localStorage.setItem("asl-docs-theme", root.dataset.theme); } catch { }
    });

    if ("scrollRestoration" in history) { history.scrollRestoration = "manual"; }
    go(location.hash.slice(1), { push: false });
    // the fonts and the page settle after the first paint: the section asked for stays under the top bar
    window.addEventListener("load", () =>
    {
        const target = byId(location.hash.slice(1));
        if (target && target.tagName !== "H1" && window.scrollY > 0) { scrollToHeading(target, false); }
    });
})();
