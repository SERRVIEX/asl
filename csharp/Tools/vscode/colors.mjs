// ASL's code colours: `node colors.mjs` writes them to colors/asl-colors.json, and `node colors.mjs --install`
// puts them in VS Code's user settings (editor.tokenColorCustomizations), under whatever theme is on.
//
// Only code: every rule names a scope ending in `.asl`, which only the ASL grammar makes, so nothing else
// (other languages, the editor's own colours) changes.
import { readFileSync, writeFileSync, mkdirSync, copyFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { homedir } from "node:os";
import { fileURLToPath } from "node:url";

// ---- The palette --------------------------------------------------------------------------------------
//
// Each kind of word its own colour, red kept for one thing: where the code goes (if, return, await, throw).
// Calm colours for the rest, so a screen of code reads at a glance.

const C = {
    text: "#d6deeb",        // names in use
    dim: "#7f8a99",         // punctuation
    comment: "#6a7390",

    flow: "#ff5370",        // where the code goes: if, else, for, return, break, throw, await, yield
    declare: "#c792ea",     // what declares: function, class, let, const, type, module, import, new
    modifier: "#a990d8",    // public, static, async, extends
    func: "#82aaff",        // functions and methods
    type: "#ffcb6b",        // types: List, Promise, Player; int, string, bool in italic
    markup: "#ff9d5c",      // UI markup: <View>, <Text>
    attribute: "#ddb6f2",   // markup attributes: cls, onPress
    string: "#c3e88d",      // strings
    number: "#f78c6c",      // numbers, true, false, null, constants
    param: "#e8c9a0",       // parameters
    member: "#a9c7e8",      // fields, properties, object keys
    named: "#eeffff",       // a name being declared: let score, public hp
    escape: "#89ddff",      // escapes, interpolation holes, operators
    namespace: "#b2ccd6",   // modules: System.Collections
};

// ---- Token colours ----------------------------------------------------------------------------------

const rule = (scopes, foreground, fontStyle) => ({
    scope: scopes.map(s => `${s}.asl`),
    settings: fontStyle === undefined ? { foreground } : { foreground, fontStyle },
});

const tokenColors = [
    rule(["comment.line.double-slash", "comment.block", "punctuation.definition.comment"], C.comment, "italic"),
    rule(["comment.line.triple-slash.documentation"], C.comment, "italic"),

    rule(["keyword.control.flow", "keyword.control.conditional", "keyword.control.loop", "keyword.control.exception", "keyword.control.pattern"], C.flow),
    rule(["keyword.control.flow.async"], C.flow, "bold"),
    rule(["keyword.control.import", "keyword.control.from"], C.declare),
    rule(["storage.type", "storage.type.function", "storage.type.class", "storage.type.struct", "storage.type.interface",
        "storage.type.enum", "storage.type.type", "storage.type.let", "storage.type.const", "storage.type.namespace",
        "storage.type.operator", "storage.type.accessor.get", "storage.type.accessor.set", "storage.type.event"], C.declare),
    rule(["storage.modifier", "storage.modifier.extends", "storage.modifier.implements", "storage.modifier.ref", "storage.modifier.out",
        "storage.modifier.async"], C.modifier, "italic"),
    rule(["storage.type.function.arrow"], C.declare),
    rule(["keyword.operator.new", "keyword.operator.is", "keyword.operator.as", "keyword.operator.typeof", "keyword.operator.not"], C.declare),

    rule(["entity.name.function", "entity.name.function.member", "entity.name.function.operator", "entity.name.function.signal",
        "support.function"], C.func),

    rule(["entity.name.type", "entity.name.type.class", "entity.name.type.struct", "entity.name.type.interface",
        "entity.name.type.enum", "entity.name.type.alias", "entity.name.type.attribute", "support.class"], C.type),
    // keyword.type.int.asl, ...: a selector matches from the front, so each by name
    rule(["any", "object", "void", "bool", "char", "byte", "int", "long", "float", "double", "string"].map(t => `keyword.type.${t}`), C.type, "italic"),
    rule(["entity.name.namespace"], C.namespace),

    rule(["support.class.component", "entity.name.tag"], C.markup),
    rule(["punctuation.definition.tag.begin", "punctuation.definition.tag.end"], C.dim),
    rule(["entity.other.attribute-name"], C.attribute, "italic"),
    rule(["string.unquoted.text"], C.text),
    rule(["punctuation.section.embedded.begin", "punctuation.section.embedded.end"], C.escape),

    rule(["string.quoted.double", "string.quoted.single", "string.quoted.triple", "string.quoted.double.interpolated", "punctuation.definition.string"], C.string),
    rule(["constant.character.escape", "constant.other.format-spec", "punctuation.definition.interpolation.begin",
        "punctuation.definition.interpolation.end"], C.escape),

    rule(["constant.numeric.decimal", "constant.numeric.hex", "constant.numeric.binary", "constant.language.true",
        "constant.language.false", "constant.language.null", "variable.other.constant", "variable.other.enummember"], C.number),

    rule(["variable.language.self", "variable.language.super"], C.flow, "italic"),
    rule(["variable.language.discard"], C.dim),
    rule(["variable.parameter"], C.param, "italic"),
    rule(["variable.other.property", "variable.other.property.key"], C.member),
    rule(["variable.other.declaration", "variable.other.property.declaration"], C.named),
    rule(["variable.other.readwrite"], C.text),

    rule(["keyword.operator", "keyword.operator.assignment", "keyword.operator.assignment.compound", "keyword.operator.arithmetic",
        "keyword.operator.comparison", "keyword.operator.logical", "keyword.operator.bitwise", "keyword.operator.increment",
        "keyword.operator.conditional", "keyword.operator.null-coalescing", "keyword.operator.optional-chain",
        "keyword.operator.spread", "keyword.operator.type.union", "keyword.operator.optional", "keyword.operator.nullable"], C.escape),

    rule(["punctuation.terminator.statement", "punctuation.separator.comma", "punctuation.accessor", "punctuation.parenthesis",
        "punctuation.squarebracket", "punctuation.curlybrace", "punctuation.curlybrace.open", "punctuation.curlybrace.close",
        "punctuation.separator.type", "punctuation.separator.key-value", "punctuation.definition.parameters.begin",
        "punctuation.definition.parameters.end", "punctuation.definition.typeparameters", "punctuation.definition.typeparameters.begin",
        "punctuation.definition.typeparameters.end", "punctuation.definition.block", "punctuation.definition.binding-pattern.begin",
        "punctuation.definition.binding-pattern.end", "punctuation.definition.binding-pattern.array"], C.dim),
    rule(["punctuation.definition.annotation"], C.markup),
];

// ---- Written out ----------------------------------------------------------------------------------------

const here = dirname(fileURLToPath(import.meta.url));
mkdirSync(join(here, "colors"), { recursive: true });
writeFileSync(join(here, "colors", "asl-colors.json"), JSON.stringify({ textMateRules: tokenColors }, null, 2) + "\n");
console.log("colors/asl-colors.json written");

// --install: into the user's settings.json, ASL's rules replacing any ASL rules already there; every other
// setting, and every rule for anything else, left as it was (a copy of the file is kept beside it first)
if (process.argv.includes("--install")) {
    const folder = process.platform === "win32" ? join(process.env.APPDATA, "Code", "User")
        : process.platform === "darwin" ? join(homedir(), "Library", "Application Support", "Code", "User")
        : join(homedir(), ".config", "Code", "User");
    const file = join(folder, "settings.json");
    const text = existsSync(file) ? readFileSync(file, "utf8") : "{}";
    // settings.json may hold comments and trailing commas: read it as VS Code does
    const settings = Function(`"use strict"; return (${text.replace(/^\s*\/\/.*$/gm, "")});`)();
    copyFileSync(file, file + ".before-asl");
    const custom = settings["editor.tokenColorCustomizations"] ?? {};
    const others = (custom.textMateRules ?? []).filter(r => ![].concat(r.scope ?? []).some(s => String(s).endsWith(".asl")));
    settings["editor.tokenColorCustomizations"] = { ...custom, textMateRules: [...others, ...tokenColors] };
    writeFileSync(file, JSON.stringify(settings, null, 2) + "\n");
    console.log(`ASL's colours put in ${file} (the old one kept as settings.json.before-asl)`);
}
