// Builds assets/scenery/stuff.bin from Poly Haven photographs (CC0): eight layers of 1024 x 1024 x 4 bytes, colour divided by its
// average (102 = average) and height, so that a surface can be tinted to the colour the aerial photo shows.
//   node crates/scenery/tools/stuff.mjs <folder for downloads>
import { execFileSync } from 'node:child_process'; import fs from 'node:fs'; import path from 'node:path';
const N = 1024, dir = process.argv[2]; if (!dir) throw new Error('where should downloads go?'); fs.mkdirSync(dir, { recursive: true });
const layers = ['asphalt_02', 'aerial_asphalt_01', 'white_plaster_02', 'weathered_planks', 'rock_wall_08', 'corrugated_iron_03', 'roof_slates_02', 'clay_roof_tiles_03'];
const web = async url => { const r = await fetch(url, { headers: { 'user-agent': 'flight-sim/0.1' } }); if (!r.ok) throw new Error(`${url}: ${r.status}`); return r };
const raw = (f, fmt) => execFileSync('ffmpeg', ['-v', 'error', '-i', f, '-vf', `scale=${N}:${N}`, '-f', 'rawvideo', '-pix_fmt', fmt, '-'], { maxBuffer: 1 << 28 });
const linear = Float64Array.from({ length: 256 }, (_, v) => { const x = v / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4 });
const out = Buffer.alloc(N * N * 4 * layers.length);
for (const [layer, name] of layers.entries()) {
  const info = await (await web(`https://api.polyhaven.com/info/${name}`)).json(), files = await (await web(`https://api.polyhaven.com/files/${name}`)).json();
  const [diff, disp] = await Promise.all([['Diffuse', 'diff'], ['Displacement', 'disp']].map(async ([map, short]) => { const f = path.join(dir, `${name}_${short}.jpg`); if (!fs.existsSync(f)) fs.writeFileSync(f, Buffer.from(await (await web(files[map]['1k'].jpg.url)).arrayBuffer())); return f }));
  const c = raw(diff, 'rgb24'), h = raw(disp, 'gray'), mean = [0, 0, 0]; for (let i = 0; i < N * N * 3; i++) mean[i % 3] += linear[c[i]] / (N * N);
  let lo = 255, hi = 0; for (const v of h) { lo = Math.min(lo, v); hi = Math.max(hi, v) }
  for (let i = 0, at = layer * N * N * 4; i < N * N; i++, at += 4) { for (let k = 0; k < 3; k++) out[at + k] = Math.min(255, Math.round(102 * linear[c[i * 3 + k]] / mean[k])); out[at + 3] = Math.round(255 * (h[i] - lo) / Math.max(1, hi - lo)) }
  console.log(layer, name, Object.keys(info.authors).join(' and '), (info.dimensions?.[0] ?? 0) / 1000, 'm wide, average', mean.map(v => v.toFixed(3)).join(' '));
}
fs.writeFileSync(path.join(import.meta.dirname, '../../../assets/scenery/stuff.bin'), out);
