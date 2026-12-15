// Builds the extension: the client bundled into dist/extension.js (esbuild, with vscode-languageclient in it), and the
// language server published into server/ (it needs .NET 8). Then the folder is the whole extension: copy it into
// VS Code's extensions folder.
import { execSync } from "node:child_process";
import { existsSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const run = (command, cwd = here) => execSync(command, { cwd, stdio: "inherit" });

if (!existsSync(join(here, "node_modules", "vscode-languageclient"))) run("npm install --no-audit --no-fund");
run("npx esbuild src/extension.js --bundle --platform=node --format=cjs --external:vscode --outfile=dist/extension.js --minify");

rmSync(join(here, "server"), { recursive: true, force: true });
// Keep the portable extension separate from development builds and their local debug paths.
run([
  "dotnet publish -c Release --nologo -v q",
  "-p:UseAppHost=false -p:DebugType=None -p:DebugSymbols=false",
  "-p:IncludeSourceRevisionInInformationalVersion=false",
  "-p:IntermediateOutputPath=obj/extension/ -p:OutputPath=bin/extension/",
  `-p:PathMap="${join(here, "..", "..")}=/_/src" -o "${join(here, "server")}"`,
].join(" "), join(here, "..", "LanguageServer"));
console.log("built dist/extension.js and server/");
