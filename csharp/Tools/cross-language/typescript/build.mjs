import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const compiler = join(here, 'node_modules/typescript/lib/tsc.js');
if (!existsSync(compiler)) throw new Error('Run npm install in the typescript benchmark folder first');
const result = spawnSync(process.execPath, [compiler, '--project', join(here, 'tsconfig.json')], { stdio: 'inherit' });
if (result.status !== 0) process.exit(result.status ?? 1);
mkdirSync(join(here, '../javascript'), { recursive: true });
// JavaScript and TypeScript must differ only by erased type annotations, never by benchmark algorithm.
copyFileSync(join(here, 'dist/workloads.js'), join(here, '../javascript/workloads.js'));
