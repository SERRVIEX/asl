import { workloads } from './workloads.js';
import { runCli } from './cli.mjs';
runCli(workloads, 'javascript', new URL('./workloads.js', import.meta.url));
