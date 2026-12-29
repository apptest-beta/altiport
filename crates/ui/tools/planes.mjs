// Draws the side view of every aircraft from its own 3D model, all at the same scale: assets/ui/<id>.png.
//   node crates/ui/tools/planes.mjs [id]
import fs from 'node:fs'; import path from 'node:path'; import { load, bounds } from './ac3d.mjs'; import { encode } from './png.mjs';
const root = path.resolve(import.meta.dirname, '../../..'), dir = path.join(root, 'assets-src/aircraft'), FINE = 4, SCALE = 72; // pixels a metre
const GLASS = /glas|window(?!frame)|windscreen|windshield/i;
const PLANES = {
  c172p: { files: ['c172p/Models/c172-common.ac'], skip: /hotspot|plug|\.fast|blocker|interior|panel|seat|carpet|cover|pitotflag|chock|tiedown|flood|damage|light|courtesy|float|ski|beaconoff|vent|strobe|handle/i },
  dr400: { files: ['x-DR400-dauphin/DR400-dauphin/Models/dr400.ac'], skip: /-int$|seat|panel|flaps-axis|light/i },
  dhc6: { files: ['x-dhc6/dhc6/Models/dhc-6.ac', 'x-dhc6/dhc6/Models/wheels.ac'], skip: /disk|interior|bluntnose|float|hotspot|ski|taxilight|lndlight|strobe|flare|navlights|landing_light|panel|seat|spinner.rot/i },
  pc6: { files: ['x-PC-6/PC-6/Models/porter.ac'], skip: /interiour|panel|siege|seat|banquette|colonne|yoke|throttle|condition|feather|trim(?!mer)|flaps_manette|click|parking_brake|tailwheel_lock|texts|cabin_light|ics\.|fuel_valve|tirette|extinguisher|support_soa|trapdoorcover|\.light$|video/i },
  b789: { scale: 36, files: ['x-787-family/787-family/Models/787-9.ac', 'x-787-family/787-family/Models/GEnx.ac'], skip: /light|lite|beacon|lenz|turnoff|landlt|tlight|lights|logolts|winglts|windows-|lead2|^wing$|fan1|fanb|ring$/i },
  b78x: { scale: 36, files: ['x-787-family/787-family/Models/787-10.ac', 'x-787-family/787-family/Models/Trent1000.ac'], skip: /light|lite|beacon|lenz|turnoff|landlt|tlight|lights|logolts|winglts|windows-|lead2|^wing$|fan1|fanb|ring$/i },
  a359: { scale: 36, files: ['x-A350XWB/A350XWB/Models/A350XWB-900.ac'], skip: /lamp|wing\.text/i },
  a388: { scale: 36, files: ['x-A380-omega/A380-omega/Models/a380.ac', 'x-A380-omega/A380-omega/Models/trent900.ac'], skip: /static_disc|shadow|^poly$|FTF/i },
  // Half as fine, being five times as long.
  a320: { scale: 36, files: ['x-a320/A320-family/Models/Fuselage/res/A320-216.ac', 'x-a320/A320-family/Models/Fuselage/res/CFMLEAP1A.ac'], skip: /\.Inner|Placards|^ULD|WingtipFence|^navglass$|^LightWing|CargoDoorAct|^Rat$|RatSpinner|^NurbsPath|MLG(Gear|Wing)Door/ },
};
for (const [id, p] of Object.entries(PLANES)) { if (process.argv[2] && process.argv[2] !== id) continue;
  const parts = p.files.flatMap(f => load(path.join(dir, f))).filter(o => !p.skip.test(o.name)), [lo, hi] = bounds(parts.flatMap(o => o.tris)), S = (p.scale ?? SCALE) * FINE, pad = 6 * FINE;
  const W = Math.ceil(((hi[0] - lo[0]) * S + pad * 2) / FINE) * FINE, H = Math.ceil(((hi[1] - lo[1]) * S + pad * 2) / FINE) * FINE;
  const depth = new Float32Array(W * H).fill(-1e9), who = new Int16Array(W * H).fill(-1), slope = new Float32Array(W * H), glass = new Float32Array(W * H).fill(-1e9);
  parts.forEach((o, n) => { const clear = GLASS.test(o.name); for (const t of o.tris) {
    const [a, b, c] = t.map(v => [(v[0] - lo[0]) * S + pad, (hi[1] - v[1]) * S + pad, v[2]]), area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]); if (Math.abs(area) < 1e-6) continue;
    const u = [0, 1, 2].map(k => t[1][k] - t[0][k]), v = [0, 1, 2].map(k => t[2][k] - t[0][k]), m = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], l = Math.hypot(...m) || 1;
    const up = m[1] / l * Math.sign(m[2] || 1);
    for (let y = Math.max(0, Math.floor(Math.min(a[1], b[1], c[1]))); y <= Math.min(H - 1, Math.max(a[1], b[1], c[1])); y++) for (let x = Math.max(0, Math.floor(Math.min(a[0], b[0], c[0]))); x <= Math.min(W - 1, Math.max(a[0], b[0], c[0])); x++) {
      const px = x + 0.5, py = y + 0.5, wb = ((px - a[0]) * (c[1] - a[1]) - (py - a[1]) * (c[0] - a[0])) / area, wc = ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area; if (wb < -1e-4 || wc < -1e-4 || wb + wc > 1.0001) continue;
      const z = a[2] + wb * (b[2] - a[2]) + wc * (c[2] - a[2]), i = y * W + x; if (clear) { glass[i] = Math.max(glass[i], z); continue }
      if (z > depth[i]) { depth[i] = z; who[i] = n; slope[i] = up }
    }
  } });
  // A step in depth only counts where the surface does not simply slope away.
  // A line wherever the outline ends, one thing stands in front of another, or a surface turns sharply.
  const seen = i => glass[i] > depth[i] ? 1 : 0, ink = new Float32Array(W * H), R = 2;
  for (let y = R; y < H - R; y++) for (let x = R; x < W - R; x++) { const i = y * W + x; let k = 0;
    for (const j of [i + R, i + R * W, i - R, i - R * W]) {
      const empty = (depth[i] < -1e8 && !seen(i)) !== (depth[j] < -1e8 && !seen(j));
      if (empty) k = Math.max(k, 1); else if (seen(i) !== seen(j)) k = Math.max(k, 0.8); else if (depth[i] - depth[j] > 0.1 && Math.abs(depth[i] * 2 - depth[j] - depth[2 * i - j]) > 0.1) k = Math.max(k, 0.85); else if (who[i] !== who[j] && !seen(i)) k = Math.max(k, 0.4); else if (Math.abs(slope[i] - slope[j]) > 0.35) k = Math.max(k, 0.3);
    } ink[i] = k }
  const w = W / FINE, h = H / FINE, out = Buffer.alloc(w * h * 4), INK = [22, 34, 43], GLAZE = [176, 199, 209];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const c = [0, 0, 0]; let a = 0;
    for (let q = 0; q < FINE * FINE; q++) { const i = (y * FINE + (q >> 2)) * W + x * FINE + (q & 3), solid = depth[i] > -1e8, g = seen(i); if (!solid && !g && !ink[i]) continue;
      const s = 226 + 29 * Math.max(-1, Math.min(1, slope[i] * 1.4)), base = g ? GLAZE : [s, s, s + 1].map(v => Math.min(255, v)); a++; for (let k = 0; k < 3; k++) c[k] += base[k] * (1 - ink[i]) + INK[k] * ink[i] }
    const o = (y * w + x) * 4; if (a) for (let k = 0; k < 3; k++) out[o + k] = c[k] / a; out[o + 3] = a / (FINE * FINE) * 255 }
  fs.writeFileSync(path.join(root, 'assets/ui', `${id}.png`), encode(w, h, 4, out)); console.log(id, w, h, `${((hi[0] - lo[0])).toFixed(2)} m long`);
}
