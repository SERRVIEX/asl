// The .aslx preview: a compiled file opened in the editor shows what is in it (its header, budget, natives, exports,
// imports and definitions, and each function's code), read by the language server (asl/aslx, ASLX.Dump).
const path = require("path");
const vscode = require("vscode");

const VIEW = "asl.aslxPreview";

function escape(text) {
  return text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

function bytes(n) {
  return n < 1024 ? `${n} B` : n < 1024 * 1024 ? `${(n / 1024).toFixed(1)} KB` : `${(n / 1024 / 1024).toFixed(2)} MB`;
}

// One instruction line: its result, operation, symbol and operands told apart; a symbol's name in its tooltip
function instruction(line, symbols) {
  const m = /^(\s*)((?:[%$]\d+) = )?(\S+)(.*)$/.exec(line);
  if (!m) return escape(line);
  const [, indent, result, op, rest] = m;
  const operands = escape(rest)
    .replace(/#(\d+)/g, (s, i) => `<span class="sym" title="${escape(symbols.get(i) || "")}">${s}</span>`)
    .replace(/(^|[\s,])(bb\d+)/g, '$1<span class="block">$2</span>')
    .replace(/(^|[\s,])([%$]\d+|arg\d+|\[\d+:\d+f?\])/g, '$1<span class="reg">$2</span>')
    .replace(/(^|[\s,])(-?\d+(?:\.\d+)?(?:E[-+]?\d+)?)(?=,|$)/g, '$1<span class="num">$2</span>');
  return `${indent}${result ? `<span class="reg">${escape(result)}</span>` : ""}<span class="op">${escape(op)}</span>${operands}`;
}

function render(name, size, text) {
  const lines = text.replace(/\r/g, "").split("\n").filter((l) => l.length > 0);
  const head = [];
  const natives = [];
  const exports_ = [];
  const symbols = [];
  const names = new Map();
  const functions = [];
  const problems = [];
  for (const line of lines) {
    if (line.startsWith("func ")) functions.push({ title: line.slice(5), code: [] });
    else if (functions.length > 0) functions[functions.length - 1].code.push(line);
    else if (line.startsWith("does not verify")) problems.push(line);
    else if (line.startsWith("native ")) natives.push(line.slice(7));
    else if (line.startsWith("export ")) exports_.push(line.slice(7));
    else if (/^\s+#\d+ /.test(line)) {
      const m = /^\s+#(\d+) (.*)$/.exec(line);
      names.set(m[1], m[2]);
      symbols.push(m);
    } else head.push(line);
  }

  const instructions = functions.reduce((n, f) => n + f.code.filter((l) => !/^\s*bb\d+:$/.test(l)).length, 0);
  const list = (items) => `<ul>${items.map((i) => `<li>${escape(i)}</li>`).join("")}</ul>`;
  const section = (title, count, body, open) =>
    count === 0 ? "" : `<details${open ? " open" : ""}><summary>${escape(title)} <span class="count">${count}</span></summary>${body}</details>`;
  const code = (f) =>
    `<pre>${f.code
      .map((l) => (/^\s*bb\d+:$/.test(l) ? `<span class="label">${escape(l)}</span>` : instruction(l, names)))
      .join("\n")}</pre>`;

  return `<!DOCTYPE html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline';">
<style>
  body { font-family: var(--vscode-font-family); color: var(--vscode-foreground); padding: 12px 20px; }
  h1 { font-size: 1.3em; margin: 0 0 4px; } h1 span { opacity: .6; font-weight: normal; font-size: .8em; }
  .facts { display: flex; flex-wrap: wrap; gap: 8px; margin: 10px 0 14px; }
  .fact { background: var(--vscode-editorWidget-background); border: 1px solid var(--vscode-widget-border, transparent); border-radius: 6px; padding: 6px 10px; }
  .fact b { display: block; font-size: 1.2em; }
  .problem { color: var(--vscode-errorForeground); }
  pre, ul { font-family: var(--vscode-editor-font-family); font-size: var(--vscode-editor-font-size); margin: 4px 0 8px 14px; }
  ul { list-style: none; padding: 0; } li { white-space: pre; }
  details { margin: 2px 0; } summary { cursor: pointer; padding: 3px 0; font-family: var(--vscode-editor-font-family); }
  summary:hover { color: var(--vscode-textLink-foreground); }
  .count { opacity: .6; font-size: .85em; } .muted { opacity: .7; }
  .op { color: var(--vscode-symbolIcon-functionForeground, #dcdcaa); } .reg { color: var(--vscode-symbolIcon-variableForeground, #9cdcfe); }
  .sym { color: var(--vscode-symbolIcon-classForeground, #4ec9b0); text-decoration: underline dotted; cursor: help; }
  .block, .label { color: var(--vscode-symbolIcon-keywordForeground, #c586c0); } .num { color: var(--vscode-debugTokenExpression-number, #b5cea8); }
</style></head><body>
<h1>${escape(name)} <span>ASL image</span></h1>
${problems.map((p) => `<div class="problem">${escape(p)}</div>`).join("")}
<div class="facts">
  <div class="fact"><b>${bytes(size)}</b>size</div>
  <div class="fact"><b>${functions.length}</b>functions</div>
  <div class="fact"><b>${instructions}</b>instructions</div>
  <div class="fact"><b>${natives.length}</b>natives</div>
  <div class="fact"><b>${exports_.length}</b>exports</div>
</div>
<div class="muted">${head.map(escape).join("<br>")}</div>
${section("exports", exports_.length, list(exports_), true)}
${section("natives", natives.length, list(natives), false)}
${section("imports and definitions", symbols.length, list(symbols.map((m) => `#${m[1]} ${m[2]}`)), false)}
${section("functions", functions.length, functions.map((f) => section(f.title, f.code.length, code(f), functions.length <= 12)).join(""), true)}
</body></html>`;
}

function errorPage(name, message) {
  return `<!DOCTYPE html><html><body style="font-family: var(--vscode-font-family); padding: 20px">
<h2>${escape(name)}</h2><p style="color: var(--vscode-errorForeground)">${escape(message)}</p></body></html>`;
}

// ready(): the started language client (or undefined when there is none)
exports.register = function (context, ready) {
  const provider = {
    openCustomDocument: (uri) => ({ uri, dispose() {} }),
    async resolveCustomEditor(document, panel) {
      panel.webview.options = { enableScripts: false };
      const file = document.uri.fsPath;
      const name = path.basename(file);
      const show = async () => {
        const client = await ready();
        if (!client) {
          panel.webview.html = errorPage(name, "The ASL language server is not running (ASL: Restart the Language Server).");
          return;
        }
        try {
          const answer = await client.sendRequest("asl/aslx", { path: file });
          panel.webview.html = answer.error ? errorPage(name, answer.error) : render(name, answer.size, answer.text);
        } catch (e) {
          panel.webview.html = errorPage(name, String(e && e.message ? e.message : e));
        }
      };
      panel.webview.html = errorPage(name, "Reading…").replace("errorForeground", "foreground");
      await show();
      // Compiled again: shown again
      const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(path.dirname(file), name));
      watcher.onDidChange(show);
      watcher.onDidCreate(show);
      panel.onDidDispose(() => watcher.dispose());
    },
  };
  context.subscriptions.push(
    vscode.window.registerCustomEditorProvider(VIEW, provider, { webviewOptions: { retainContextWhenHidden: false } }),
  );
};
