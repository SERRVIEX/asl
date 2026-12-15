# ASL for VS Code

ASL in VS Code: its grammar and colours, snippets, file icons, and its language server, which compiles what you
write with ASL's own compiler and answers as any language's does:

- **Errors as you type**, ASL's own (`ASL309: no name 'scroe' in scope`), with their notes.
- **Hover**: what a name is (`function List.add(item: T): void`, `const count: int`) and the comment written above it;
  over any other expression, its type.
- **Go to definition** (F12, Cmd/Ctrl+click), into the standard library too; **find references** (Shift+F12); the
  same name **highlighted** where it is used; **rename** (F2) across a program's files.
- **Completion**: after a dot an expression's members, a type's statics, a module's contents; elsewhere the method's
  locals and parameters, the module's and the imported names, the keywords. **Signature help** in a call.
- **The outline** of a file, and **symbols** across the workspace (Cmd/Ctrl+T).

In `<Text style={ui.heading}>`, hover over `ui` to preview the stylesheet's keys or over `heading` to see
its value and documentation. Cmd+click on macOS, Ctrl+click on Windows or Linux, or press F12 on either
name. The first opens the stylesheet declaration and the second opens the exact key, even in another
module. The same navigation works for nested object literals when the source of the value is known.

For a module declared in several files, click the file count above `module Examples.Screens` and
search by file name or folder. Cmd/Ctrl+click or F12 on the module name in a declaration or import also
lists its definitions. Hover over the name to see how many files declare it.

A program is what ASL compiles together: a file's folder (and the folders above it that hold .asl files too), every
module there, and a script with them. The nearest `asl.json` can include shared modules. The standard library is the workspace's own
when it has one (`csharp/Library`), else the one built into ASL. The server is `../LanguageServer` (C#, .NET 8);
`ASL: Restart the Language Server` starts it again.

- **The grammar** knows everything ASL writes: modules and imports; classes, structs, interfaces, enums; `type` shapes,
  unions and function types; `function` and `async function`, constructors and methods with typed parameters,
  destructured props and return types; fields (`public hp: int = 100;`); `let` and `const` (destructuring too);
  `await`, `yield`, arrows; casts, generics, `is`/`as`; `$"…{value,8:N0}…"`; and the UI markup
  (`<View cls="hud">HP {hp}</View>`, `<Icon />`, `<>…</>`). The library is known on sight: its types (`List`, `Map`,
  `Promise`, `Response`, `Tag`...) and the functions every script reaches (`fetch`, `setTimeout`, `useState`...).
- **Snippets**: `class`, `classx`, `fn`, `afn` (async), `method`, `field`, `type`, `foreach`, `foreachkv`, `try`,
  `fetch`, `fetchpost`, `promise`, `timeout`, `interval`, `comp` (a UI component), `state`, `effect`...
- **File icons**: a red voxel for `.asl`, the same voxel forged gold with an X for `.aslx` (a compiled image).

## ASL's colours

Each kind of word its own colour, red kept for one thing, where the code goes (`if`, `return`, `await`, `throw`):
violet for what declares (`function`, `class`, `let`, `const`, `type`), blue for functions, gold for types, orange for
UI markup, green for strings, coral for numbers and `true`/`false`/`null`, sand for parameters, light blue for fields.

They are VS Code settings, not a theme: `node colors.mjs --install` puts them in your user `settings.json`
(`editor.tokenColorCustomizations`, the old file kept as `settings.json.before-asl`). Every rule names a scope only the
ASL grammar makes, so only `.asl` code changes colour: other languages and the editor itself stay as they are. To
change one, edit the palette in `colors.mjs` and run it again; to take them away, delete the rules ending in `.asl`.

## Building

```
node build.mjs             the client (dist/extension.js) and the language server (server/): needs Node and .NET 8
node --test test/navigation.test.mjs   checks hover and definition against the bundled language server
node grammar.mjs           writes syntaxes/asl.tmLanguage.json
node colors.mjs            writes colors/asl-colors.json
node colors.mjs --install  and puts them in VS Code's user settings
```

## Installing (no marketplace)

Copy this folder into VS Code's extensions folder, then **Developer: Reload Window**:

- Windows (PowerShell, from the repository root): `Copy-Item -Recurse -Force csharp\Tools\vscode "$env:USERPROFILE\.vscode\extensions\asl.asl-0.3.1"`
- macOS / Linux: `cp -R csharp/Tools/vscode ~/.vscode/extensions/asl.asl-0.3.1`

## A host's API: asl.json

A host (a game) compiles its scripts with its own API, a `module Game` of extern declarations, and the modules
other scripts make. Tell the language server where they are with an `asl.json` in the scripts' folder or any folder
above it (the nearest counts), as `aslc -I` is told:

```json
{ "include": ["../scripts/Plugins/ASL/API", "scripting/include/*.d.asl"] }
```

Each entry, relative to the file or absolute, is a folder (every .asl under it), a file, or a folder and a file
pattern (`*.d.asl`). A module's made declarations (`*.d.asl`) are left out where its source is in the program.
Comments are allowed. `aslc` (C# and Rust) reads the same file after its `-I` folders (`--no-project`: not), so the
editor and the command line compile the same program; the reader is `ASLProjectFile` (`csharp/Scripting`,
`rust/src/scripting/asl_project_file.rs`).

Settings: `asl.libraryPath` (another standard library), `asl.server.path`, `asl.server.dotnet`.

Then `node csharp/Tools/vscode/colors.mjs --install` for the colours.
