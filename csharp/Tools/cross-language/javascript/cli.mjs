import { readFileSync, writeSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const normalize = value => String(value).replaceAll('\r\n', '\n').replace(/[\r\n]+$/, '');
const emit = value => writeSync(1, JSON.stringify(value) + '\n');
const hash = value => createHash('sha256').update(value).digest('hex');

export function runCli(workloads, language, implementationUrl) {
    const args = process.argv.slice(2);
    // Require the V8 flag on Node itself; a script argument cannot disable its JIT.
    const execArgv = [...process.execArgv];
    let jitless = false;
    for (const flag of execArgv) {
        if (flag === '--jitless' || flag === '--jitless=true') jitless = true;
        else if (flag === '--no-jitless' || flag === '--jitless=false') jitless = false;
    }
    if (args.includes('--jitless')) throw new Error('Pass --jitless to Node before the script path');
    if (args.includes('--require-jitless') && !jitless) throw new Error('This run requires an explicit Node --jitless flag');
    function arg(flag, fallback) {
        const at = args.indexOf(flag);
        if (at >= 0 && at + 1 < args.length) return args[at + 1];
        const attached = args.find(value => value.startsWith(flag + '='));
        return attached === undefined ? fallback : attached.slice(flag.length + 1);
    }
    const warmups = Number(arg('--warmups', '3'));
    const iterations = Number(arg('--iterations', '3'));
    if (!Number.isInteger(warmups) || warmups < 0 || !Number.isInteger(iterations) || iterations < 1) {
        throw new Error('warmups must be a nonnegative integer; iterations must be a positive integer');
    }
    const goldens = arg('--goldens', fileURLToPath(new URL('../../../Tests/golden/bench/', import.meta.url)));
    const corpus = arg('--corpus', fileURLToPath(new URL('../../../Tests/corpus/', import.meta.url)));
    const only = arg('--only', '');
    const names = only ? only.split(',') : Object.keys(workloads).sort();
    emit({ kind: 'environment', language, runtimeVersion: process.version, v8Version: process.versions.v8,
        executionMode: jitless ? 'jitless' : 'jit', jitless, execArgv,
        compilerVersion: language === 'typescript' ? '5.9.3' : null,
        timestampUtc: new Date().toISOString(), processId: process.pid,
        platform: process.platform, architecture: process.arch, warmups, iterations,
        implementationSha256: hash(readFileSync(implementationUrl)),
        rssSource: 'process.memoryUsage().rss at run endpoints; external parent can add interval samples',
        cpuPercentMeaning: '100% is one fully occupied logical core; includes all process threads',
        memoryMeaning: 'RSS is whole-process resident RAM, not allocation traffic or JavaScript heap size',
        corpus, goldens });
    let passed = 0, failed = 0;
    for (const name of names) {
        try {
            const run = workloads[name];
            if (typeof run !== 'function') throw new Error('Unknown benchmark: ' + name);
            const goldenBytes = readFileSync(join(goldens, name + '.txt'));
            const expected = normalize(goldenBytes.toString('utf8'));
            const sourceBytes = readFileSync(join(corpus, name + '.asl'));
            for (let iteration = -warmups; iteration < iterations; iteration++) {
                const warmup = iteration < 0;
                emit({ kind: 'begin', benchmark: name, iteration, warmup });
                const rssStartBytes = process.memoryUsage().rss;
                const cpuStart = process.cpuUsage();
                const start = process.hrtime.bigint();
                const result = run();
                const wallMs = Number(process.hrtime.bigint() - start) / 1e6;
                const cpu = process.cpuUsage(cpuStart);
                const cpuMs = (cpu.user + cpu.system) / 1000;
                const rssEndBytes = process.memoryUsage().rss;
                const actual = normalize(result);
                if (actual !== expected) throw new Error(`${name} run ${iteration}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
                emit({ kind: 'sample', benchmark: name, sample: {
                    iteration, warmup, wallMs, cpuMs, cpuPercent: cpuMs / wallMs * 100,
                    rssStartBytes, rssEndBytes, sampledPeakRssBytes: Math.max(rssStartBytes, rssEndBytes), goldenMatches: true,
                } });
            }
            emit({ kind: 'benchmark', benchmark: name, passed: true,
                sourceSha256: hash(sourceBytes), goldenSha256: hash(goldenBytes) });
            passed++;
        } catch (error) {
            failed++;
            emit({ kind: 'failure', benchmark: name, error: String(error?.stack ?? error) });
        }
    }
    emit({ kind: 'complete', passed, failed });
    if (failed !== 0) process.exitCode = 1;
}
