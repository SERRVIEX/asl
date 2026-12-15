'use strict';

const readline = require('node:readline');

function hash(x, z) {
  let h = (Math.imul(x, 374761393) + Math.imul(z, 668265263) + 1337) | 0;
  h = Math.imul(h ^ (h >> 13), 1274126177);
  return (h ^ (h >> 16)) & 255;
}

function noise(x, z, scale) {
  const gx = Math.floor(x / scale);
  const gz = Math.floor(z / scale);
  const tx = x % scale;
  const tz = z % scale;
  const a = hash(gx, gz);
  const b = hash(gx + 1, gz);
  const c = hash(gx, gz + 1);
  const d = hash(gx + 1, gz + 1);
  const top = a * (scale - tx) + b * tx;
  const bottom = c * (scale - tx) + d * tx;
  return Math.floor((top * (scale - tz) + bottom * tz) / (scale * scale));
}

function run() {
  const chunks = new Array(16);
  for (let cz = 0; cz < 4; cz++) {
    for (let cx = 0; cx < 4; cx++) {
      const chunk = new Uint8Array(65536);
      chunks[cz * 4 + cx] = chunk;
      const heights = new Int32Array(256);
      for (let z = 0; z < 16; z++) {
        for (let x = 0; x < 16; x++) {
          const worldX = cx * 16 + x;
          const worldZ = cz * 16 + z;
          heights[z * 16 + x] = 48 + Math.floor(noise(worldX, worldZ, 16) / 4)
            + Math.floor(noise(worldX, worldZ, 8) / 8);
        }
      }
      for (let y = 0; y < 256; y++) {
        for (let z = 0; z < 16; z++) {
          for (let x = 0; x < 16; x++) {
            const height = heights[z * 16 + x];
            let block = 0;
            if (y === 0) block = 4;
            else if (y < height - 4) block = 1;
            else if (y < height - 1) block = 2;
            else if (y < height) block = 3;
            else if (y < 64) block = 5;
            chunk[(y * 16 + z) * 16 + x] = block;
          }
        }
      }
    }
  }
  let checksum = 0;
  for (let c = 0; c < 16; c++) {
    const chunk = chunks[c];
    for (let i = 0; i < 65536; i++) {
      checksum += chunk[i] * (c * 65536 + i + 1);
    }
  }
  return 'blocks=1048576\nchecksum=' + checksum;
}

// Same phase protocol as minimal-host/Protocol.cs; all measurement is external.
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
