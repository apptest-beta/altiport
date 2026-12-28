// Packs the measured surface maps that belong to the photographs in close.bin and stuff.bin (Poly Haven, CC0; data/raw/pbr/<name>/nor_gl.jpg and arm.jpg):
// relief.bin beside each of them, layers of 1024 x 1024 x 4 bytes: slope along u and v, roughness, open sky (ambient occlusion).
// Slopes are stored in the scale of the height map in the photograph's fourth channel (height 0 to 1 per width of the picture), divided by the layer's REACH, which this prints.
// Also adds brushed concrete as the ninth layer of stuff.bin.
import { execFileSync } from 'node:child_process'; import fs from 'node:fs';
const N = 1024, P = N * N, dir = 'data/raw/pbr';
const raw = (f, fmt) => execFileSync('ffmpeg', ['-v', 'error', '-i', f, '-vf', `scale=${N}:${N}`, '-f', 'rawvideo', '-pix_fmt', fmt, '-'], { maxBuffer: 1 << 28 });
const linear = Float64Array.from({ length: 256 }, (_, v) => { const x = v / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4 });
const stuffFile = 'assets/scenery/stuff.bin'; let stuff = fs.readFileSync(stuffFile).subarray(0, 8 * P * 4);
{ const c = raw(`${dir}/brushed_concrete_03/diff.jpg`, 'rgb24'), h = raw(`${dir}/brushed_concrete_03/disp.jpg`, 'gray'), mean = [0, 0, 0], o = Buffer.alloc(P * 4); for (let i = 0; i < P * 3; i++) mean[i % 3] += linear[c[i]] / P;
  let lo = 255, hi = 0; for (const v of h) { lo = Math.min(lo, v); hi = Math.max(hi, v) }
  for (let i = 0; i < P; i++) { for (let k = 0; k < 3; k++) o[i * 4 + k] = Math.min(255, Math.round(102 * linear[c[i * 3 + k]] / mean[k])); o[i * 4 + 3] = Math.round(255 * (h[i] - lo) / Math.max(1, hi - lo)) }
  stuff = Buffer.concat([stuff, o]) }
function pack(to, photos, names) {
  const out = Buffer.alloc(P * 4 * names.length), reach = [];
  names.forEach((name, layer) => {
    const n = raw(`${dir}/${name}/nor_gl.jpg`, 'rgb24'), arm = raw(`${dir}/${name}/arm.jpg`, 'rgb24'), at = layer * P * 4, su = new Float32Array(P), sv = new Float32Array(P); let nn = 0, hh = 0, uu = 0, vv = 0, mu = 0, mv = 0, rough = 0, open = 0;
    // The green of these maps points up the picture, v runs down it.
    for (let i = 0; i < P; i++) { const x = n[i * 3] / 127.5 - 1, y = n[i * 3 + 1] / 127.5 - 1, z = Math.max(0.15, n[i * 3 + 2] / 127.5 - 1); su[i] = -x / z; sv[i] = y / z; mu += su[i] / P; mv += sv[i] / P }
    for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) { const i = y * N + x, H = (a, b) => photos[at + (((b + N) % N) * N + (a + N) % N) * 4 + 3] / 255, hu = (H(x + 2, y) - H(x - 2, y)) * N / 4, hv = (H(x, y + 2) - H(x, y - 2)) * N / 4; su[i] -= mu; sv[i] -= mv; nn += su[i] ** 2 + sv[i] ** 2; hh += hu ** 2 + hv ** 2; uu += hu * su[i]; vv += hv * sv[i] }
    const k = Math.sqrt(hh / nn), R = 4 * Math.sqrt(hh / P / 2); reach.push(R);
    for (let i = 0; i < P; i++) { const q = v => Math.max(1, Math.min(255, Math.round(128 + 127 * v * k / R))); out[at + i * 4] = q(su[i]); out[at + i * 4 + 1] = q(sv[i]); out[at + i * 4 + 2] = arm[i * 3 + 1]; out[at + i * 4 + 3] = arm[i * 3]; rough += arm[i * 3 + 1] / 255 / P; open += arm[i * 3] / 255 / P }
    console.log(layer, name.padEnd(26), 'agrees with the heights', (uu / Math.sqrt(hh * nn) * 2).toFixed(2), (vv / Math.sqrt(hh * nn) * 2).toFixed(2), ' reach', R.toFixed(2), ' rough', rough.toFixed(2), ' open', open.toFixed(2), ' mean slope', mu.toFixed(3), mv.toFixed(3));
  }); fs.writeFileSync(to, out); console.log(to, out.length, '\nREACH', reach.map(r => r.toFixed(2)).join(', '));
}
pack('assets/ground/relief.bin', fs.readFileSync('assets/ground/close.bin'), ['aerial_grass_rock', 'aerial_rocks_02', 'rocks_ground_05', 'snow_02']);
pack('assets/scenery/relief.bin', stuff, ['asphalt_02', 'aerial_asphalt_01', 'white_plaster_02', 'weathered_planks', 'rock_wall_08', 'corrugated_iron_03', 'roof_slates_02', 'clay_roof_tiles_03', 'brushed_concrete_03']);
if (process.argv[2] === 'write') { fs.writeFileSync(stuffFile, stuff); console.log('stuff.bin', stuff.length) }
