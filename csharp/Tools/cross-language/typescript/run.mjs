import { workloads } from './dist/workloads.js';
import { runCli } from '../javascript/cli.mjs';
runCli(workloads, 'typescript', new URL('./dist/workloads.js', import.meta.url));
