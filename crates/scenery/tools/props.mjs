// Turns Poly Haven models (CC0) into assets/scenery/cab/*.bin, the form that crates/scenery/src/parked.rs reads.
//   node crates/scenery/tools/props.mjs <folder for downloads> name[:largest picture]…
import { execFileSync } from 'node:child_process'; import fs from 'node:fs'; import path from 'node:path';
const [dir, ...names] = process.argv.slice(2); const to = path.join(import.meta.dirname, '../../../assets/scenery/cab'); fs.mkdirSync(to, { recursive: true });
const web = async url => { const r = await fetch(url, { headers: { 'user-agent': 'flight-sim/0.1' } }); if (!r.ok) throw new Error(`${url}: ${r.status}`); return r };
const mul = (a, b) => { const o = Array(16).fill(0); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k]; return o };
const local = n => { if (n.matrix) return n.matrix; const [x, y, z, w] = n.rotation ?? [0, 0, 0, 1], [a, b, c] = n.scale ?? [1, 1, 1], t = n.translation ?? [0, 0, 0]; return [(1 - 2 * (y * y + z * z)) * a, 2 * (x * y + z * w) * a, 2 * (x * z - y * w) * a, 0, 2 * (x * y - z * w) * b, (1 - 2 * (x * x + z * z)) * b, 2 * (y * z + x * w) * b, 0, 2 * (x * z + y * w) * c, 2 * (y * z - x * w) * c, (1 - 2 * (x * x + y * y)) * c, 0, ...t, 1] };
for (const arg of names) {
  const [name, size = '512'] = arg.split(':'), here = path.join(dir, name); fs.mkdirSync(here, { recursive: true });
  const inside = p => { const f = path.resolve(here, p); if (!f.startsWith(path.resolve(here) + path.sep)) throw new Error(`${p} leaves its folder`); return f };
  const files = await (await web(`https://api.polyhaven.com/files/${name}`)).json(), g = files.gltf['1k'].gltf; const get = async (p, url) => { const f = inside(p); if (!fs.existsSync(f)) { fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, Buffer.from(await (await web(url)).arrayBuffer())) } };
  await get('model.gltf', g.url); for (const [p, f] of Object.entries(g.include)) if (!/_(nor_gl|rough|metal|arm)_1k/.test(p)) await get(p, f.url);
  const j = JSON.parse(fs.readFileSync(inside('model.gltf'), 'utf8')), bins = j.buffers.map(b => fs.readFileSync(inside(b.uri)));
  const read = i => { const a = j.accessors[i], v = j.bufferViews[a.bufferView], n = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 }[a.type], [wide, f] = { 5126: [4, 'readFloatLE'], 5125: [4, 'readUInt32LE'], 5123: [2, 'readUInt16LE'], 5121: [1, 'readUInt8'] }[a.componentType], step = v.byteStride ?? n * wide, b = bins[v.buffer], at = (v.byteOffset ?? 0) + (a.byteOffset ?? 0); return Array.from({ length: a.count }, (_, k) => Array.from({ length: n }, (_, c) => b[f](at + k * step + c * wide))) };
  const pictures = [], parts = []; const lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9];
  const walk = (i, up) => { const n = j.nodes[i], m = mul(up, local(n)); if (n.mesh != null) for (const p of j.meshes[n.mesh].primitives) {
      const mat = j.materials?.[p.material] ?? {}, base = mat.pbrMetallicRoughness ?? {}, tex = base.baseColorTexture; let picture = 0xffffffff; if (tex) { const uri = j.images[j.textures[tex.index].source].uri; picture = pictures.indexOf(uri); if (picture < 0) picture = pictures.push(uri) - 1 }
      const at = read(p.attributes.POSITION), nor = read(p.attributes.NORMAL), uv = p.attributes.TEXCOORD_0 != null ? read(p.attributes.TEXCOORD_0) : at.map(() => [0, 0]), tri = p.indices != null ? read(p.indices).flat() : at.map((_, k) => k), c = (base.baseColorFactor ?? [1, 1, 1]).slice(0, 3);
      const flags = (mat.doubleSided ? 1 : 0) | (mat.alphaMode === 'MASK' ? 2 : mat.alphaMode === 'BLEND' ? 4 : 0); const b = Buffer.alloc(at.length * 44);
      at.forEach((v, k) => { const q = [0, 1, 2].map(r => m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2] + m[12 + r]), w = [0, 1, 2].map(r => m[r] * nor[k][0] + m[4 + r] * nor[k][1] + m[8 + r] * nor[k][2]), l = Math.hypot(...w) || 1; q.forEach((x, r) => { lo[r] = Math.min(lo[r], x); hi[r] = Math.max(hi[r], x) }); [...q, ...w.map(x => x / l), ...uv[k], ...c].forEach((x, r) => b.writeFloatLE(x, k * 44 + r * 4)) });
      parts.push({ flags, picture, corners: b, n: at.length, tri }) }
    for (const c of n.children ?? []) walk(c, m) };
  for (const n of j.scenes[j.scene ?? 0].nodes) walk(n, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  const int = (...v) => { const b = Buffer.alloc(v.length * 4); v.forEach((x, i) => b.writeUInt32LE(x >>> 0, i * 4)); return b }, real = v => { const b = Buffer.alloc(v.length * 4); v.forEach((x, i) => b.writeFloatLE(x, i * 4)); return b };
  const out = [Buffer.from('PARKED01'), real(lo), real(hi), int(parts.length)]; for (const p of parts) out.push(int(p.flags, p.picture, p.n, p.tri.length), p.corners, int(...p.tri.slice(0, 0)), Buffer.from(new Uint32Array(p.tri).buffer));
  out.push(int(pictures.length)); for (const uri of pictures) { const b = execFileSync('ffmpeg', ['-v', 'error', '-i', inside(uri), '-vf', `scale=${size}:-1`, '-q:v', '3', '-f', 'mjpeg', '-'], { maxBuffer: 1 << 26 }); out.push(int(b.length), b) }
  const all = Buffer.concat(out); fs.writeFileSync(path.join(to, `${name}.bin`), all); console.log(name, parts.length, 'parts', pictures.length, 'pictures', parts.reduce((s, p) => s + p.tri.length / 3, 0), 'triangles', (all.length / 1e6).toFixed(2), 'MB', 'from', lo.map(v => v.toFixed(2)).join(' '), 'to', hi.map(v => v.toFixed(2)).join(' '), 'flags', parts.map(p => p.flags).join());
}
