// Boarding bridges for airports whose list of stands (aprons-*.json) is already made.
//   node crates/world/tools/bridges.mjs mapped <bridges.json from OpenStreetMap> <airport> [ch, es, isles, coast]     adds those that are mapped
//   node crates/world/tools/bridges.mjs schiphol <folder for the piers without tunnels>  takes the bridges out of FlightGear's models of the piers: the round
//     house and the fixed passage stay, the tunnel with cab and wheels goes, and the moving one is hung there instead
import fs from 'node:fs'; import path from 'node:path'; import url from 'node:url';
const src = path.join(import.meta.dirname, '../src'), nl = path.join(import.meta.dirname, '../../../assets-src/scenery/nl'); const [what, arg] = process.argv.slice(2), round = v => +v.toFixed(7);
function put(file, icao, bridges) { const f = path.join(src, file), all = JSON.parse(fs.readFileSync(f)), a = all.find(a => a.icao === icao); a.bridges = bridges; fs.writeFileSync(f, '[\n' + all.map(a => JSON.stringify(a)).join(',\n') + '\n]\n'); console.log(icao, bridges.length, 'bridges') }
const plane = a => { const kx = 111320 * Math.cos(a.lat * Math.PI / 180), ky = 111250; return { xy: (la, lo) => [(lo - a.lon) * kx, (la - a.lat) * ky], ll: p => [round(a.lat + p[1] / ky), round(a.lon + p[0] / kx)] } }, bearing = (a, b) => +((Math.atan2(b[0] - a[0], b[1] - a[1]) * 180 / Math.PI + 360) % 360).toFixed(1);
const fieldOf = (f, icao) => JSON.parse(fs.readFileSync(path.join(src, f))).find(a => a.icao === icao);
if (what === 'mapped') { const [, , , , icao, land] = process.argv, sfx = land ? '-' + land : '';
  const p = plane(fieldOf(`airfields${sfx}.json`, icao)), file = path.join(src, `aprons${sfx}.json`), all = JSON.parse(fs.readFileSync(file)), a = all.find(a => a.icao === icao), dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]), lines = a.lines.map(l => l.map(q => p.xy(...q)));
  const ways = JSON.parse(fs.readFileSync(arg)).elements.filter(e => e.geometry?.length > 2).map(e => e.geometry.map(q => p.xy(q.lat, q.lon))); let more = 0;
  // The map has these gates' bridges but not the gates: an aircraft stands with its door at the bridge's end, on the line that leads there.
  for (const g of ways) { const [m, b] = [g.at(-2), g.at(-1)], h = Math.atan2(b[0] - m[0], b[1] - m[1]) - Math.PI / 2, f = [Math.sin(h), Math.cos(h)], r = [Math.cos(h), -Math.sin(h)], s = [0, 1].map(k => b[k] - f[k] * 12.9 + r[k] * 2); let best = [1e9, 0];
    for (const l of lines) l.forEach((q, i) => { const o = l[i + 1] ?? l[i - 1]; if (o && dist(q, s) < best[0]) best = [dist(q, s), Math.atan2(o[0] - q[0], o[1] - q[1])] }); const off = Math.abs(((best[1] - h) * 180 / Math.PI + 1170) % 180 - 90);
    if (best[0] > 9 || off > 20 || a.spots.some(q => dist(p.xy(q[0], q[1]), s) < 34)) continue; a.spots.push([...p.ll(s), round((h * 180 / Math.PI + 720) % 360), 18]); more++ }
  fs.writeFileSync(file, '[\n' + all.map(a => JSON.stringify(a)).join(',\n') + '\n]\n'); console.log(more, 'gates more');
  // The tunnel is the longest leg; it turns about its beginning.
  put(`aprons${sfx}.json`, icao, ways.map(g => { let i = 0; g.forEach((q, k) => { if (k + 1 < g.length && dist(q, g[k + 1]) > dist(g[i], g[i + 1])) i = k }); return [...p.ll(g[i]), i ? bearing(g[i - 1], g[i]) : bearing(g[i], g[i + 1]), ...p.ll(g[i + 1])] }));
}
if (what === 'schiphol') {
  const A = fieldOf('airfields-nl.json', 'EHAM'), P = plane(A), out = []; fs.mkdirSync(arg, { recursive: true });
  for (const [name, la, lo, h] of A.models.filter(m => /Schiphol_Gate_[BCDE]$/.test(m[0]))) {
    const file = fs.readdirSync(nl).map(d => path.join(nl, d, name.split('/').pop() + '.ac')).find(p => fs.existsSync(p)), L = fs.readFileSync(file, 'utf8').split(/\r?\n/), t = h * Math.PI / 180, o = P.xy(la, lo), world = ([x, z]) => [o[0] - z * Math.cos(t) - x * Math.sin(t), o[1] - x * Math.cos(t) + z * Math.sin(t)];
    // Pieces: what hangs together by its corners.
    const meshes = []; for (let i = 0; i < L.length; i++) { if (L[i].startsWith('OBJECT poly')) meshes.push({ loc: [0, 0, 0], v: [], refs: [] }); const m = meshes.at(-1); if (!m) continue; if (L[i].startsWith('loc')) m.loc = L[i].split(/\s+/).slice(1).map(Number); else if (L[i].startsWith('numvert')) { const n = +L[i].split(' ')[1]; for (let k = 1; k <= n; k++) m.v.push(L[i + k].trim().split(/\s+/).map((q, a) => +q + m.loc[a])); i += n } else if (L[i].startsWith('numsurf')) m.at = i; else if (L[i].startsWith('refs')) { const n = +L[i].split(' ')[1]; m.refs.push({ from: i, n, idx: Array.from({ length: n }, (_, k) => +L[i + 1 + k].trim().split(/\s+/)[0]) }); i += n } }
    const pieces = meshes.flatMap(m => { const par = m.v.map((_, i) => i), f = i => par[i] === i ? i : (par[i] = f(par[i])), seen = new Map(); m.v.forEach((v, i) => { const k = v.map(x => x.toFixed(2)).join(); seen.has(k) ? par[f(i)] = f(seen.get(k)) : seen.set(k, i) }); for (const r of m.refs) for (const b of r.idx) par[f(b)] = f(r.idx[0]);
      const by = new Map(); m.v.forEach((v, i) => { const k = f(i); if (!by.has(k)) by.set(k, { m, k, v: [], f }); by.get(k).v.push(v) }); return [...by.values()].map(p => ({ ...p, lo: [0, 1, 2].map(a => Math.min(...p.v.map(v => v[a]))), hi: [0, 1, 2].map(a => Math.max(...p.v.map(v => v[a]))) })) });
    for (const p of pieces) { p.size = p.hi.map((h, a) => h - p.lo[a]); p.mid = p.hi.map((h, a) => (h + p.lo[a]) / 2) } const near = (v, a, b) => v >= a && v <= b, d2 = (a, b) => Math.hypot(a.mid[0] - b.mid[0], a.mid[2] - b.mid[2]);
    const houses = pieces.filter(p => p.size[1] < .05 && near(p.lo[1], 7.7, 8.3) && near(p.size[0], 2.5, 3.5) && near(p.size[2], 2.5, 3.5) && p.v.length === 9); let gone = new Set(), n = 0;
    for (const r of houses) {
      // The tunnel: long, from the round house down to the cab.
      const tunnel = pieces.filter(p => p.v.length === 8 && p.lo[1] < 2.2 && p.hi[1] > 7 && p.hi[1] < 8.7 && Math.max(p.size[0], p.size[2]) > 9 && Math.max(p.size[0], p.size[2]) < 48).filter(p => Math.min(...p.v.map(v => Math.hypot(v[0] - r.mid[0], v[2] - r.mid[2]))) < 3.5)[0]; if (!tunnel) { n++; continue }
      const far = tunnel.v.map(v => [Math.hypot(v[0] - r.mid[0], v[2] - r.mid[2]), v]).sort((a, b) => b[0] - a[0]).slice(0, 4).map(e => e[1]), end = [0, 2].map(a => far.reduce((s, v) => s + v[a], 0) / 4), dx = end[0] - r.mid[0], dz = end[1] - r.mid[2], long = Math.hypot(dx, dz), u = [dx / long, dz / long];
      const mine = pieces.filter(p => { const x = p.mid[0] - r.mid[0], z = p.mid[2] - r.mid[2], along = x * u[0] + z * u[1], off = Math.abs(x * u[1] - z * u[0]); return p === tunnel || p.v.length < 30 && Math.max(p.size[0], p.size[2]) < 5.5 && along > 5 && along < long + 7 && off < 5 && p.hi[1] < 9 }); mine.forEach(p => gone.add(p));
      const a = world([r.mid[0], r.mid[2]]), b = world([end[0] + u[0] * 1.5, end[1] + u[1] * 1.5]); out.push([...P.ll(a), bearing(a, b), ...P.ll(b), 5.3]);
    }
    // The model again, without those faces.
    const drop = new Map(); for (const p of gone) for (const r of p.m.refs) if (p.m && p.f(r.idx[0]) === p.k) { (drop.get(p.m) ?? drop.set(p.m, new Set()).get(p.m)).add(r) } const skip = new Set(), change = new Map(); for (const [m, rs] of drop) { change.set(m.at, `numsurf ${+L[m.at].split(' ')[1] - rs.size}`); for (const r of rs) for (let i = r.from - (L[r.from - 1].startsWith('mat') ? 2 : 1); i <= r.from + r.n; i++) skip.add(i) }
    fs.writeFileSync(path.join(arg, path.basename(file)), L.map((l, i) => skip.has(i) ? null : change.get(i) ?? l).filter(l => l !== null).join('\n')); console.log(path.basename(file), houses.length, 'round houses,', n, 'without a tunnel,', gone.size, 'pieces taken out,', [...drop.values()].reduce((s, r) => s + r.size, 0), 'faces');
  }
  put('aprons-nl.json', 'EHAM', out);
}
