// Builds assets/ground/close.bin: five layers of 1024 x 1024 x 4 bytes. 0 grass, 1 rock, 2 stones, 3 snow: colour divided by its average (102 = average) and height; 4: water waves, height in every channel.
import { execFileSync } from 'node:child_process'; import fs from 'node:fs';
const N = 1024, out = Buffer.alloc(N * N * 4 * 5);
const raw = (f, fmt) => execFileSync('ffmpeg', ['-v', 'error', '-i', f, '-vf', `scale=${N}:${N}`, '-f', 'rawvideo', '-pix_fmt', fmt, '-'], { maxBuffer: 1 << 28 });
const linear = Float64Array.from({ length: 256 }, (_, v) => { const x = v / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; });
['grass', 'rock', 'stones', 'snow'].forEach((name, layer) => {
  const c = raw(`assets-src/ground/${name}/diff.jpg`, 'rgb24'), h = raw(`assets-src/ground/${name}/disp.jpg`, 'gray'), mean = [0, 0, 0];
  for (let i = 0; i < N * N * 3; i++) mean[i % 3] += linear[c[i]] / (N * N);
  const at = layer * N * N * 4;
  for (let i = 0; i < N * N; i++) { for (let k = 0; k < 3; k++) out[at + i * 4 + k] = Math.min(255, Math.round(102 * linear[c[i * 3 + k]] / mean[k])); out[at + i * 4 + 3] = h[i]; }
  console.log(name, mean.map(v => v.toFixed(3)).join(' '));
});
// Waves with a whole number of crests across the square, so that it repeats without a seam; mostly along one direction, as wind makes them.
let seed = 7; const rnd = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
const h = new Float32Array(N * N);
for (let w = 0; w < 90; w++) {
  const size = 3 * 2 ** (rnd() * 5), turn = (rnd() + rnd() + rnd() - 1.5) * 1.5, kx = Math.round(size * Math.cos(turn)), ky = Math.round(size * Math.sin(turn)), k = Math.hypot(kx, ky); if (!k) continue;
  const a = 1 / k ** 1.15, p = rnd() * 6.283; for (let y = 0, i = 0; y < N; y++) for (let x = 0; x < N; x++, i++) h[i] += a * Math.sin(6.283185307 * ((kx * x + ky * y) % N) / N + p);
}
let lo = 1e9, hi = -1e9; for (const v of h) { lo = Math.min(lo, v); hi = Math.max(hi, v); }
for (let i = 0, at = 4 * N * N * 4; i < N * N; i++) out.fill(Math.round(255 * (h[i] - lo) / (hi - lo)), at + i * 4, at + i * 4 + 4);
fs.writeFileSync('assets/ground/close.bin', out); console.log('close.bin', out.length);
