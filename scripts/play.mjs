// Puts the last built game where the desktop shortcut looks for it: play/Altiport.exe, without the black text window, and its icon.
// It gets its own copy of the assets, so that work on the project never changes a game that is being played.
//   node scripts/play.mjs
import fs from 'node:fs'; import path from 'node:path'; import { encode } from '../crates/ui/tools/png.mjs';
const root = path.resolve(import.meta.dirname, '..'), to = path.join(root, 'play'); fs.mkdirSync(to, { recursive: true });
const b = fs.readFileSync(path.join(root, 'target/debug/altiport.exe')), pe = b.readUInt32LE(0x3c); if (b.toString('latin1', pe, pe + 4) !== 'PE\0\0') throw new Error('not a program');
b.writeUInt16LE(2, pe + 24 + 68); fs.writeFileSync(path.join(to, 'Altiport.exe.new'), b); 
// A running game can be moved aside but not overwritten.
const exe = path.join(to, 'Altiport.exe'), old = path.join(to, 'Altiport-old.exe'); try { fs.rmSync(old, { force: true }) } catch {} if (fs.existsSync(exe)) fs.renameSync(exe, fs.existsSync(old) ? old.replace('old', 'old' + Date.now()) : old); fs.renameSync(path.join(to, 'Altiport.exe.new'), exe); try { fs.rmSync(old, { force: true }) } catch {}
fs.cpSync(path.join(root, 'assets'), path.join(to, 'assets'), { recursive: true, force: true, preserveTimestamps: true, filter: (from, dest) => { const s = fs.statSync(from); if (s.isDirectory()) return true; const d = fs.statSync(dest, { throwIfNoEntry: false }); return !d || d.size !== s.size || Math.abs(d.mtimeMs - s.mtimeMs) > 2 } });
// Aircraft files, map data and photos are shared, and so are the player's own settings.
fs.mkdirSync(path.join(root, 'photos'), { recursive: true }); for (const d of ['assets-src', 'data', 'photos']) if (!fs.existsSync(path.join(to, d))) fs.symlinkSync(path.join(root, d), path.join(to, d), 'junction');
for (const f of ['controls.json', 'settings.json', 'records.json']) if (fs.existsSync(path.join(root, f)) && !fs.existsSync(path.join(to, f))) fs.linkSync(path.join(root, f), path.join(to, f));

// The icon: two snowy peaks at dawn with a runway climbing towards them.
const N = 256, S = 4, px = Buffer.alloc(N * N * 4), inside = (p, x, y) => { let c = false; for (let i = 0, j = p.length - 1; i < p.length; j = i++) if (p[i][1] > y !== p[j][1] > y && x < (p[j][0] - p[i][0]) * (y - p[i][1]) / (p[j][1] - p[i][1]) + p[i][0]) c = !c; return c };
const round = (x, y) => { const r = 52, q = [Math.max(r - x, x - (N - r), 0), Math.max(r - y, y - (N - r), 0)]; return Math.hypot(...q) <= r }, mix = (a, c, t) => a.map((v, i) => v + (c[i] - v) * t);
const shapes = [[[[-10, 214], [92, 88], [176, 214]], [86, 112, 142]], [[[92, 88], [62, 126], [82, 118], [94, 134], [108, 120], [118, 127]], [226, 234, 242]], [[[70, 214], [166, 54], [270, 214]], [48, 70, 98]], [[[166, 54], [132, 111], [150, 104], [166, 124], [180, 106], [204, 112]], [248, 250, 252]],
  [[[-10, 200], [266, 200], [266, 266], [-10, 266]], [24, 36, 52]], [[[92, 266], [121, 200], [135, 200], [164, 266]], [70, 82, 96]], [[[125, 266], [126.6, 236], [129.4, 236], [131, 266]], [255, 186, 92]], [[[127, 226], [127.4, 208], [128.6, 208], [129, 226]], [255, 186, 92]]];
for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) { let c = [0, 0, 0], n = 0; for (let j = 0; j < S; j++) for (let i = 0; i < S; i++) { const u = x + (i + .5) / S, v = y + (j + .5) / S; if (!round(u, v)) continue; n++; let k = mix([22, 44, 78], [255, 176, 104], Math.min(1, v / 205) ** 1.7); for (const [p, q] of shapes) if (inside(p, u, v)) k = q; c = c.map((s, m) => s + k[m]) }
  const o = (y * N + x) * 4; if (n) for (let m = 0; m < 3; m++) px[o + m] = Math.round(c[m] / n); px[o + 3] = Math.round(n / S / S * 255) }
const png = encode(N, N, 4, px), head = Buffer.alloc(22); head.writeUInt16LE(1, 2); head.writeUInt16LE(1, 4); head.writeUInt16LE(1, 10); head.writeUInt16LE(32, 12); head.writeUInt32LE(png.length, 14); head.writeUInt32LE(22, 18);
fs.writeFileSync(path.join(to, 'altiport.ico'), Buffer.concat([head, png])); fs.writeFileSync(path.join(root, 'target/small/icon.png'), png); console.log('ready');
