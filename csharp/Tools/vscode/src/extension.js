// ASL in VS Code: the language server (asl-lsp, beside this in server/) started for .asl files, so the editor shows
// ASL's own diagnostics as you type, hover, definitions, references, rename, the outline, completion and signatures.
const path = require("path");
const fs = require("fs");
const os = require("os");
const vscode = require("vscode");
const { LanguageClient, TransportKind } = require("vscode-languageclient/node");

let client;

// The module header's file count opens a searchable version of Go to Definition.
async function showModuleFiles(name, source, start) {
  const origin = vscode.Uri.parse(source);
  const locations = await vscode.commands.executeCommand(
    "vscode.executeDefinitionProvider", origin, new vscode.Position(start.line, start.character),
  );
  const items = (locations || []).map((location) => {
    const uri = location.targetUri || location.uri;
    const selection = location.targetSelectionRange || location.targetRange || location.range;
    const folder = path.dirname(vscode.workspace.asRelativePath(uri));
    const current = uri.toString() === origin.toString();
    return {
      label: path.basename(uri.fsPath),
      description: [folder === "." ? "" : folder, current ? "(current)" : ""].filter(Boolean).join(" "),
      uri, selection,
    };
  });
  if (!items.length) return;
  items.sort((a, b) => a.label.localeCompare(b.label) || a.description.localeCompare(b.description));
  const picked = await vscode.window.showQuickPick(items, {
    title: name,
    placeHolder: "Search by file name or folder",
    matchOnDescription: true,
  });
  if (picked) await vscode.window.showTextDocument(picked.uri, { selection: picked.selection });
}

// dotnet: the setting's, else where installers put it (VS Code started from the Dock does not have the shell's PATH)
function findDotnet(configured) {
  if (configured) return configured;
  const candidates = [
    process.env.DOTNET_ROOT && path.join(process.env.DOTNET_ROOT, "dotnet"),
    path.join(os.homedir(), ".dotnet", "dotnet"),
    "/usr/local/share/dotnet/dotnet",
    "/opt/homebrew/bin/dotnet",
    "/usr/share/dotnet/dotnet",
    "C:\\Program Files\\dotnet\\dotnet.exe",
  ].filter(Boolean);
  return candidates.find((c) => fs.existsSync(c)) || "dotnet";
}

async function start(context) {
  const config = vscode.workspace.getConfiguration("asl");
  const server = config.get("server.path") || context.asAbsolutePath(path.join("server", "asl-lsp.dll"));
  if (!fs.existsSync(server)) {
    vscode.window.showWarningMessage(`ASL: the language server is not here (${server}). Build it: node build.mjs in the extension's folder.`);
    return;
  }
  const serverOptions = { command: findDotnet(config.get("server.dotnet")), args: [server], transport: TransportKind.stdio };
  const clientOptions = {
    documentSelector: [{ scheme: "file", language: "asl" }],
    synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher("**/*.asl") },
    initializationOptions: { libraryPath: config.get("libraryPath") || undefined },
  };
  client = new LanguageClient("asl", "ASL", serverOptions, clientOptions);
  await client.start();
}

exports.activate = async function (context) {
  let starting = start(context);
  context.subscriptions.push(
    vscode.commands.registerCommand("asl.showModuleFiles", showModuleFiles),
    vscode.commands.registerCommand("asl.restartServer", async () => {
      if (client) await client.stop();
      client = undefined;
      starting = start(context);
      await starting;
    }),
  );
  // The .aslx preview asks the server once it is up
  require("./aslx").register(context, async () => {
    await starting.catch(() => undefined);
    return client;
  });
  await starting;
};

exports.deactivate = () => (client ? client.stop() : undefined);
