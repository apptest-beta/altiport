// Reads the surfaces of an AC3D file: [{ name, tris: [[x, y, z] × 3, …] }], with every object's own offset applied.
import fs from 'node:fs';
export function load(file) {
  const L = fs.readFileSync(file, 'latin1').split(/\r?\n/).filter(l => l.trim()), out = []; let i = 0;
  const words = () => L[i++].trim().split(/\s+/);
  function object(m, p) {
    const o = { name: '', tris: [] }; let loc = [0, 0, 0], rot = [1, 0, 0, 0, 1, 0, 0, 0, 1], verts = [], world; out.push(o);
    const put = v => [0, 1, 2].map(k => v[0] * rot[k] + v[1] * rot[3 + k] + v[2] * rot[6 + k] + loc[k]);
    const place = () => world ??= { m: null, at: v => p(put(v)) };
    while (i < L.length) {
      const w = words();
      if (w[0] === 'name') o.name = w.slice(1).join(' ').replaceAll('"', '');
      else if (w[0] === 'data') i++;
      else if (w[0] === 'loc') loc = w.slice(1).map(Number); else if (w[0] === 'rot') rot = w.slice(1).map(Number);
      else if (w[0] === 'numvert') { const at = place().at; for (let n = +w[1]; n; n--) verts.push(at(words().map(Number))) }
      else if (w[0] === 'numsurf') { for (let n = +w[1]; n; n--) {
        const kind = parseInt(words()[1]) & 15; let r = words(); if (r[0] === 'mat') r = words(); const k = +r[1], f = []; for (let q = 0; q < k; q++) f.push(verts[+words()[0]]);
        if (!kind) for (let q = 2; q < k; q++) o.tris.push([f[0], f[q - 1], f[q]]);
      } }
      else if (w[0] === 'kids') { const at = place().at; for (let n = +w[1]; n; n--) { while (!L[i].startsWith('OBJECT')) i++; i++; object(m, at) } return }
    }
  }
  while (!L[i].startsWith('OBJECT')) i++; i++; object(null, v => v); return out.filter(o => o.tris.length);
}
export const bounds = tris => { const lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9]; for (const t of tris) for (const v of t) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], v[k]); hi[k] = Math.max(hi[k], v[k]) } return [lo, hi] };
