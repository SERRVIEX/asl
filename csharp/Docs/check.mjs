// node check.mjs [chapter]: every example of the docs, alone, as a reader would copy it.
//
// ```asl        compiles and runs; each line `Debug.log(...);   // text` prints exactly that text, in order
// ```asl files  several files, each after a `// file: Name.asl` line, run as a folder from Main.asl (an error
//               when one says `// error ASLnnn`)
// ```asl compiles  compiled, not run: it needs what a check has not (the network, a host's types)
// ```asl ui     a UI: compiled as a UI folder's App.asl, or its files as `asl files` (it needs its host to run)
// ```asl error  does not compile, on purpose; its `// error ASLnnn` comment says which error
//
// It prints what fails and how many pass, and exits 1 when any fails.
import { readFileSync, writeFileSync, readdirSync, mkdirSync, rmSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const chapters = join(here, "docs");
const runner = join(here, "..", "Tools", "asl-run", "bin", "Release", "net8.0", "asl-run");
const work = join(process.env.TMPDIR ?? "/tmp", "asl-docs-check");
rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });

function run(args)
{
    try { return execFileSync(runner, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 30000 }); }
    catch (e) { return (e.stdout ?? "") + (e.stderr ?? ""); }
}

// A block's files: each after a `// file: Name.asl` line (a path, folders made), or the whole block as the one named
function writeFiles(folder, code, single)
{
    if (!/^\/\/ file: /m.test(code)) { writeFileSync(join(folder, single), code); return; }
    for (const part of code.split(/^\/\/ file: /m).filter(p => p.trim()))
    {
        const end = part.indexOf("\n");
        const file = join(folder, part.slice(0, end).trim());
        mkdirSync(dirname(file), { recursive: true });
        writeFileSync(file, part.slice(end + 1));
    }
}

const only = process.argv[2] ?? "";
let total = 0;
const failures = [];
for (const file of readdirSync(chapters).filter(f => f.endsWith(".md") && f.includes(only)).sort())
{
    const text = readFileSync(join(chapters, file), "utf8");
    let n = 0;
    for (const m of text.matchAll(/^```asl(?: (\w+))?\n([\s\S]*?)^```/gm))
    {
        n++; total++;
        const [, kind = "", code] = m;
        const at = `${file}:${text.slice(0, m.index).split("\n").length + 1}`;
        const name = `${file.replace(".md", "")}-${n}`;
        const fail = why => failures.push(`${at} ${why}`);

        if (kind === "ui")
        {
            const folder = join(work, name);
            mkdirSync(folder);
            writeFiles(folder, code, "App.asl");
            const errors = run([folder, "--check"]).split("\n").filter(l => /error ASL/.test(l));
            if (errors.length) fail(errors[0].trim());
            continue;
        }

        let path = join(work, `${name}.asl`);
        if (kind === "files" || kind === "compiles" && /^\/\/ file: /m.test(code))
        {
            path = join(work, name);
            mkdirSync(path);
            writeFiles(path, code, "Main.asl");
        }
        else
        {
            writeFileSync(path, code);
        }
        if (kind === "compiles")
        {
            const errors = run([path, "--check"]).split("\n").filter(l => /^\S+\(\d+,\d+\): error ASL\d+/.test(l));
            if (errors.length) fail(errors[0].trim());
            continue;
        }

        if (kind === "error" || kind === "files" && /\/\/ error ASL\d+/.test(code))
        {
            const wanted = [...code.matchAll(/error (ASL\d+)/g)].map(x => x[1]);
            // the diagnostics' own lines, not the source lines they quote
            const reported = run([path, "--check"]).split("\n").filter(l => /^\S+\(\d+,\d+\): error ASL\d+/.test(l));
            if (!reported.length) fail("compiles, but is shown as an error");
            for (const id of wanted) if (!reported.some(l => l.includes(`error ${id}`))) fail(`does not give ${id}: ${reported[0]?.trim()}`);
            continue;
        }

        const output = run([path, "--plain"]);
        const errors = output.split("\n").filter(l => /error ASL|ASL\d{3}.*(fault|exception)/i.test(l));
        if (errors.length || /does not compile/.test(output)) { fail((errors[0] ?? output.split("\n").slice(0, 3).join(" ")).trim()); continue; }

        // what the comments say is printed, beside what was
        const printed = output.split("\n").filter(l => /^\[\d\] /.test(l)).map(l => l.replace(/^\[\d\] /, ""));
        // each commented log line's text, in order, among what was printed (a log in a function or a loop prints
        // where it runs, so the lines between are not matched one to one)
        const expected = [];
        for (const line of code.split("\n"))
        {
            const said = line.match(/\bDebug\.(?:log|warn|error)\(.*\);\s*\/\/ (.*)$/);
            if (said) expected.push(said[1].trim());
        }
        let from = 0;
        for (const want of expected)
        {
            const found = printed.indexOf(want, from);
            if (found < 0)
            {
                fail(`'${want}' is not printed${from < printed.length ? ` (next printed: '${printed[from]}')` : ""}`);
                break;
            }
            from = found + 1;
        }
    }
}

for (const f of failures) console.log(f);
console.log(`${total - new Set(failures.map(f => f.split(" ")[0])).size}/${total} examples as they say`);
process.exit(failures.length ? 1 : 0);
