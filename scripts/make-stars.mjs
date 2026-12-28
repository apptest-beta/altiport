// Builds assets/sky/stars.f32 (position, light, colour of every star the eye can see) and assets/sky/moon.bin (the near side, 256 px and smaller copies).
//   node scripts/make-stars.mjs
import fs from 'node:fs'; import path from 'node:path'; import zlib from 'node:zlib'; import { execFileSync } from 'node:child_process';
const root = path.resolve(import.meta.dirname, '..'), rad = Math.PI / 180;

// Yale Bright Star Catalogue, 5th edition: fixed columns, equinox J2000.
const rows = zlib.gunzipSync(fs.readFileSync(path.join(root, 'assets-src/stars/bsc5.dat.gz'))).toString('latin1').split('\n'), out = [];
for (const r of rows) {
  const n = (a, b) => parseFloat(r.slice(a - 1, b)); const mag = n(103, 107); if (!(mag < 9) || !r.slice(75, 77).trim()) continue;
  const ra = (n(76, 77) + n(78, 79) / 60 + n(80, 83) / 3600) * 15 * rad;
  // The sign belongs to degrees, minutes and seconds together: -00 17 57 is south of the equator too.
  const dec = (r[83] === '-' ? -1 : 1) * (n(85, 86) + n(87, 88) / 60 + n(89, 90) / 3600) * rad;
  const bv = Math.max(-0.35, Math.min(2, n(110, 114) || 0)), t = 4600 * (1 / (0.92 * bv + 1.7) + 1 / (0.92 * bv + 0.62));
  // Planck's law at the three primaries, divided by the sun's, with the middle one kept at 1. Eyes see star colours faintly, so half of it.
  const planck = (um, k) => 1 / (um ** 5 * (Math.exp(14388 / (um * k)) - 1)), c = [0.61, 0.55, 0.465].map(u => planck(u, t) / planck(u, 5900)), col = c.map(v => Math.pow(v / c[1], 0.5));
  out.push(Math.cos(dec) * Math.cos(ra), Math.cos(dec) * Math.sin(ra), Math.sin(dec), 2.54e-6 * 10 ** (-0.4 * mag), ...col, 0);
}
fs.writeFileSync(path.join(root, 'assets/sky/stars.f32'), Buffer.from(new Float32Array(out).buffer));

// NASA's map has longitude 0 in the middle; seen from the Earth it becomes a disc.
const src = path.join(root, 'assets-src/moon/lroc_color_2k.jpg'), [W, H] = [1280, 640], map = execFileSync('ffmpeg', ['-v', 'error', '-i', src, '-f', 'rawvideo', '-pix_fmt', 'gray', '-'], { maxBuffer: 1 << 26 });
if (map.length !== W * H) throw Error('unexpected size of the moon map');
const linear = v => (v / 255) ** 2.2, S = 256; let level = new Float64Array(S * S);
for (let y = 0; y < S; y++) for (let x = 0; x < S; x++) {
  let [u, v] = [(x + 0.5) / S * 2 - 1, 1 - (y + 0.5) / S * 2]; const l = Math.hypot(u, v); if (l > 0.995) { u *= 0.995 / l; v *= 0.995 / l }
  const lat = Math.asin(v), lon = Math.atan2(u, Math.sqrt(1 - u * u - v * v)); level[y * S + x] = linear(map[Math.min(H - 1, Math.floor((0.5 - lat / Math.PI) * H)) * W + Math.floor((0.5 + lon / (2 * Math.PI)) * W)]);
}
const mean = level.reduce((a, b) => a + b) / level.length, parts = [];
for (let s = S; s >= 8; s >>= 1) { parts.push(Buffer.from(level.map(v => Math.min(255, v / mean * 110)))); const h = s >> 1, next = new Float64Array(h * h); for (let y = 0; y < h; y++) for (let x = 0; x < h; x++) next[y * h + x] = (level[2 * y * s + 2 * x] + level[2 * y * s + 2 * x + 1] + level[(2 * y + 1) * s + 2 * x] + level[(2 * y + 1) * s + 2 * x + 1]) / 4; level = next }
fs.writeFileSync(path.join(root, 'assets/sky/moon.bin'), Buffer.concat(parts));
console.log(`${out.length / 8} stars; moon in ${parts.length} sizes`);
