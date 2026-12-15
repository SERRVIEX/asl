'use strict';

const readline = require('node:readline');

function mandelbrot() {
  const size = 320;
  let total = 0;
  for (let py = 0; py < size; py++) {
    const y0 = py * 2.0 / size - 1.0;
    for (let px = 0; px < size; px++) {
      const x0 = px * 3.0 / size - 2.0;
      let x = 0.0, y = 0.0, step = 0;
      while (step < 50) {
        const xx = x * x, yy = y * y;
        if (xx + yy > 4.0) break;
        y = 2.0 * x * y + y0;
        x = xx - yy + x0;
        step++;
      }
      total += step;
    }
  }
  return total;
}

function loop() {
  let a = 1, f = 0.0;
  for (let i = 0; i < 1000000; i++) {
    a = (Math.imul(a, 1664525) + 1013904223) & 0x7fffffff;
    f = f + (a & 1023) * 0.5 - f * 0.001;
  }
  return a + Math.floor(f * 1000.0 + 0.5);
}

function loop50m() {
  let a = 1, f = 0.0;
  for (let i = 0; i < 50000000; i++) {
    a = (Math.imul(a, 1103515245) + 12345) & 0x7fffffff;
    f = f + (a & 1023) * 0.5 - f * 0.001;
  }
  return a + Math.floor(f * 1000.0 + 0.5);
}

function fibonacci(n) {
  if (n <= 1) return n;
  return fibonacci(n - 1) + fibonacci(n - 2);
}

function sieve() {
  const limit = 200000;
  const composite = new Uint8Array(limit + 1);
  for (let i = 2; i * i <= limit; i++) {
    if (!composite[i]) {
      for (let j = i * i; j <= limit; j += i) composite[j] = 1;
    }
  }
  let count = 0;
  for (let i = 2; i <= limit; i++) {
    if (!composite[i]) count++;
  }
  return count;
}

function json() {
  const mob = {
    name: 'zombie', hp: 100, speed: 3.5, damage: 7.5, hostile: true,
    drops: ['bone', 'flesh', 'coin'], spawn: { minY: 0, maxY: 64, light: 7 }
  };
  let total = 0;
  for (let i = 0; i < 100000; i++) {
    const text = JSON.stringify(mob);
    const back = JSON.parse(text);
    total += text.length + back.hp + back.spawn.maxY;
  }
  return total;
}

function strings() {
  let total = 0;
  for (let i = 0; i < 100000; i++) {
    const a = 'mob' + i + ':' + (i * 3) + '/' + 'hp';
    const b = `mob ${i} hp ${i % 100} at ${i * 2},${i * 7}`;
    total += a.length + b.length;
  }
  return total;
}

function list() {
  const values = [];
  let s = 12345;
  for (let i = 0; i < 1000000; i++) {
    s = (Math.imul(s, 1103515245) + 12345) & 0x7fffffff;
    values.push(s % 1000000);
  }
  values.sort((a, b) => a - b);
  let sum = 0, previous = -1;
  for (const value of values) {
    if (value < previous) throw new Error('list out of order');
    sum += value;
    previous = value;
  }
  return sum;
}

const workloads = { mandelbrot, loop, loop50m, fib: () => fibonacci(27), sieve, json, strings, list };
const name = process.argv[2];
if (process.argv.length !== 3 || !Object.hasOwn(workloads, name)) {
  throw new Error('expected workload: ' + Object.keys(workloads).join(', '));
}
const run = workloads[name];
let loaded = false;
const input = readline.createInterface({ input: process.stdin, terminal: false });
input.on('line', command => {
  switch (command) {
    case 'load':
      if (loaded) throw new Error('already loaded');
      loaded = true;
      console.log('LOADED');
      break;
    case 'run':
      if (!loaded) throw new Error('not loaded');
      console.log('RESULT\n' + run() + '\nEND');
      break;
    case 'dispose':
      loaded = false;
      console.log('DISPOSED');
      break;
    case 'exit':
      input.close();
      process.stdin.destroy();
      break;
    default:
      throw new Error('unknown command: ' + command);
  }
});
console.log('READY');
