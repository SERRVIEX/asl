// Run after node build.mjs with node --test test/navigation.test.mjs.
// Use the extension's published server and a multi-file project over LSP.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import rpc from "vscode-jsonrpc/node.js";

const theme = `module Demo.Theme
{
    import { StyleSheet } from React;
    public const ui = StyleSheet.create({
        // Main screen title.
        heading: { fontSize: 16, fontWeight: "bold" },
        "caption": { fontSize: 10 },
    });
}`;

const screen = `module Demo.Screens
{
    import { StyleSheet, Tag } from React;
    import { Text } from React.Native;
    import { ui } from Demo.Theme;

    const screenStyles = StyleSheet.create({
        heading: { fontSize: 24 },
    });

    function Screen(other: any): Tag
    {
        const options = { labels: { title: "Worlds" } };
        const alias = ui;
        const local = StyleSheet.create({ label: { color: "red" } });
        const heading = alias.heading;
        return <Text style={[ui.heading, screenStyles.heading, other.heading, ui.unknown,
            local.label, alias.caption, heading]}>{options.labels.title}</Text>;
    }
}`;

// Locate the token in a unique snippet using LSP's zero-based UTF-16 positions.
function tokenRange(source, snippet, token) {
  const offset = source.indexOf(snippet);
  assert.ok(offset >= 0 && offset === source.lastIndexOf(snippet), snippet);
  assert.ok(snippet.includes(token), token);
  const lines = source.slice(0, offset + snippet.indexOf(token)).split("\n");
  const start = { line: lines.length - 1, character: lines.at(-1).length };
  return { start, end: { ...start, character: start.character + token.length } };
}

test("ASL navigation", { timeout: 30000 }, async (t) => {
  const root = mkdtempSync(join(tmpdir(), "asl-navigation-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  function write(path, text) {
    const file = join(root, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, text);
    return pathToFileURL(file).href;
  }
  write("App.asl", "function App(): void {}");
  const themeUri = write("theme/Theme.asl", theme);
  const screenUri = write("screens/Screen.asl", screen);
  const sibling = "// Another screen\r\nmodule Demo.Screens {}";
  const siblingUri = write("screens/game/Screen.asl", sibling);
  write("screens/helper.asl", "module Demo.Screens.Helpers {}");
  const navigator = "module Demo.Router { import Demo.Screens; }";
  const navigatorUri = write("Navigator.asl", navigator);

  const server = fileURLToPath(new URL("../server/asl-lsp.dll", import.meta.url));
  const child = spawn("dotnet", [server], { stdio: ["pipe", "pipe", "inherit"] });
  const client = rpc.createMessageConnection(child.stdout, child.stdin);
  t.after(() => { client.dispose(); child.kill(); });
  const errors = [];
  client.onNotification("textDocument/publishDiagnostics", ({ diagnostics }) => {
    errors.push(...diagnostics.filter(diagnostic => diagnostic.severity === 1));
  });
  client.listen();
  await client.sendRequest("initialize", { rootUri: pathToFileURL(root).href, capabilities: {} });
  await client.sendNotification("initialized", {});
  const open = (uri, text) => client.sendNotification("textDocument/didOpen", {
    textDocument: { uri, text, languageId: "asl", version: 1 },
  });
  await open(screenUri, screen);

  const query = (method, range, uri = screenUri) => client.sendRequest("textDocument/" + method, {
    textDocument: { uri }, position: range.start,
  });
  const lenses = uri => client.sendRequest("textDocument/codeLens", { textDocument: { uri } });

  const moduleName = "Demo.Screens";
  const header = tokenRange(screen, moduleName, moduleName);
  const parts = [
    { uri: screenUri, range: header },
    { uri: siblingUri, range: tokenRange(sibling, moduleName, moduleName) },
  ];
  await t.test("both parts of a dotted module find every exact declaration, including the current file", async () => {
    for (const token of ["Demo", "Screens"]) {
      const position = tokenRange(screen, moduleName, token);
      const hover = await query("hover", position);
      assert.deepEqual(hover.range, header);
      assert.match(hover.contents.value, /2 files/);
      assert.deepEqual(await query("definition", position), parts);
    }
    const imported = tokenRange(navigator, "import Demo.Screens", "Screens");
    assert.deepEqual(await query("definition", imported, navigatorUri), parts);
  });
  await t.test("the file picker appears only on a multi-file declaration", async () => {
    assert.deepEqual(await lenses(screenUri), [{
      range: header,
      command: { title: "2 files", command: "asl.showModuleFiles", arguments: [moduleName, screenUri, header.start] },
    }]);
    assert.deepEqual(await lenses(themeUri), []);
    assert.deepEqual(await lenses(navigatorUri), []);
  });
  await t.test("named imports distinguish the symbol, its module and the standard library", async () => {
    const imported = tokenRange(screen, "from Demo.Theme", "Theme");
    assert.deepEqual(await query("definition", imported), [
      { uri: themeUri, range: tokenRange(theme, "module Demo.Theme", "Demo.Theme") },
    ]);
    const native = await query("definition", tokenRange(screen, "from React.Native", "Native"));
    assert.ok(native.length > 1);
    assert.ok(native.some(location => location.uri.endsWith("/React/Native.asl")));
  });
  await t.test("an unsaved module change removes its file from the list", async () => {
    await open(siblingUri, sibling);
    await client.sendNotification("textDocument/didChange", {
      textDocument: { uri: siblingUri, version: 2 }, contentChanges: [{ text: "module Demo.Other {}" }],
    });
    assert.deepEqual(await query("definition", header), [parts[0]]);
    assert.deepEqual(await lenses(screenUri), []);
  });

  async function check(expression, token, uri, text, declaration, preview) {
    const range = tokenRange(screen, expression, token);
    const hover = await query("hover", range);
    assert.deepEqual(hover?.range, range);
    assert.ok(hover.contents.value.includes(token), hover.contents.value);
    if (preview) assert.ok(hover.contents.value.includes(preview), hover.contents.value);
    assert.deepEqual(await query("definition", range), { uri, range: tokenRange(text, declaration, token) });
    return hover.contents.value;
  }

  await t.test("imported stylesheet", () =>
    check("ui.heading", "ui", themeUri, theme, "const ui", "StyleSheet.create"));
  await t.test("key in the imported stylesheet", async () => {
    const preview = await check("ui.heading", "heading", themeUri, theme, "heading:", "fontSize: 16");
    assert.match(preview, /Main screen title/);
  });
  await t.test("local stylesheet", () =>
    check("screenStyles.heading", "screenStyles", screenUri, screen, "const screenStyles"));
  await t.test("same key in a different stylesheet", () =>
    check("screenStyles.heading", "heading", screenUri, screen, "heading:", "fontSize: 24"));
  await t.test("stylesheet declared in a function", () =>
    check("local.label", "label", screenUri, screen, "label:", 'color: "red"'));
  await t.test("alias in an initializer and a quoted key in markup", async () => {
    await check("alias.heading", "heading", themeUri, theme, "heading:", "fontSize: 16");
    await check("alias.caption", "caption", themeUri, theme, '"caption":', "fontSize: 10");
  });
  await t.test("nested object in a function", async () => {
    await check("options.labels.title", "options", screenUri, screen, "const options");
    await check("options.labels.title", "labels", screenUri, screen, "labels:");
    await check("options.labels.title", "title", screenUri, screen, "title:");
  });
  await t.test("unknown receivers and missing keys have no target", async () => {
    assert.equal(await query("definition", tokenRange(screen, "other.heading", "heading")), null);
    assert.equal(await query("definition", tokenRange(screen, "ui.unknown", "unknown")), null);
  });
  await t.test("an unsaved edit moves the declaration in the imported file", async () => {
    await open(themeUri, theme);
    const edited = theme.replace("heading:", "small: { fontSize: 12 },\n        heading:").replace("fontSize: 16", "fontSize: 42");
    await client.sendNotification("textDocument/didChange", {
      textDocument: { uri: themeUri, version: 2 }, contentChanges: [{ text: edited }],
    });
    await check("ui.heading", "heading", themeUri, edited, "heading:", "fontSize: 42");
  });
  await client.sendRequest("shutdown");
  await client.sendNotification("exit");
  assert.deepEqual(errors, []);
});
