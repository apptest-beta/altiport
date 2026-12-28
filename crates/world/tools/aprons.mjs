// Makes crates/world/src/aprons.json: the painted lines of taxiways and stands, holding points, and places where aircraft are parked.
//   node crates/world/tools/aprons.mjs <aeroways.json from OpenStreetMap> <folder with buildings of IGN BD TOPO> [codes of the only fields to make again]
// With COUNTRY=nl it does the same for the Dutch fields, with buildings from the land registry BAG, and with COUNTRY=isles for those on French islands.
// Lines, stands and holding points are as mapped in OpenStreetMap. Where a small field has no mapped stands, free places on its apron are found:
// on the pavement, clear of runway, taxi lines, buildings and the stands where the player starts.
import fs from 'node:fs'; import path from 'node:path';
const [file, dir, ...only] = process.argv.slice(2), here = import.meta.dirname; fs.mkdirSync(dir, { recursive: true });
const nl = process.env.COUNTRY === 'nl', tail = process.env.COUNTRY ? '-' + process.env.COUNTRY : ''; const all = JSON.parse(fs.readFileSync(file)).elements.map(e => e.tags?.aeroway === 'taxilane' ? { ...e, tags: { ...e.tags, aeroway: 'taxiway' } } : e), fields = JSON.parse(fs.readFileSync(path.join(here, `../src/airfields${tail}.json`)));
const inside = (ring, [a, o]) => { let c = false; for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) if (ring[i][0] > a !== ring[j][0] > a && o < (ring[j][1] - ring[i][1]) * (a - ring[i][0]) / (ring[j][0] - ring[i][0]) + ring[i][1]) c = !c; return c };
const round = v => +v.toFixed(7), out = [];
const reach = f => { const p = [...f.pavement.map(p => p[0]).flat(), ...f.runways.flatMap(r => r.ends)]; return [Math.max(.012, ...p.map(q => Math.abs(q[0] - f.lat) + .001)), Math.max(.015, ...p.map(q => Math.abs(q[1] - f.lon) + .001))] };
async function buildings(f) {
  const to = path.join(dir, `${f.icao}.json`); if (nl && !fs.existsSync(to)) { const [da, dl] = reach(f), got = []; for (let k = 0; ; k += 1000) { const r = await fetch(`https://service.pdok.nl/lv/bag/wfs/v2_0?service=WFS&version=2.0.0&request=GetFeature&typeNames=bag:pand&outputFormat=application/json&srsName=EPSG:4326&count=1000&startIndex=${k}&bbox=${f.lat - da},${f.lon - dl},${f.lat + da},${f.lon + dl},urn:ogc:def:crs:EPSG::4326`, { headers: { 'user-agent': 'flight-sim/0.1' } }); if (!r.ok) throw new Error(`${f.icao}: ${r.status}`); const p = (await r.json()).features; got.push(...p.map(b => ({ geometry: { coordinates: [b.geometry.coordinates] } }))); if (p.length < 1000 || got.length > 15000) break } fs.writeFileSync(to, JSON.stringify({ features: got })) }
  if (!fs.existsSync(to)) {
    const [da, dl] = reach(f), r = await fetch(`https://data.geopf.fr/wfs/ows?SERVICE=WFS&VERSION=2.0.0&REQUEST=GetFeature&TYPENAMES=BDTOPO_V3:batiment&OUTPUTFORMAT=application/json&COUNT=5000&SRSNAME=EPSG:4326&BBOX=${f.lat - da},${f.lon - dl},${f.lat + da},${f.lon + dl},urn:ogc:def:crs:EPSG::4326`, { headers: { 'user-agent': 'flight-sim/0.1' } });
    if (!r.ok) throw new Error(`${f.icao}: ${r.status}`); fs.writeFileSync(to, Buffer.from(await r.arrayBuffer())); }
  return JSON.parse(fs.readFileSync(to)).features.flatMap(b => b.geometry.coordinates.map(c => c[0].map(p => [p[1], p[0]])));
}
const target = path.join(here, `../src/aprons${tail}.json`), before = only.length ? JSON.parse(fs.readFileSync(target)) : [];
for (const f of fields) {
  if (only.length && !only.includes(f.icao)) { out.push(before.find(a => a.icao === f.icao)); continue }
  const kx = 111320 * Math.cos(f.lat * Math.PI / 180), ky = 111150, xy = p => [(p[1] - f.lon) * kx, (p[0] - f.lat) * ky], ll = ([x, y]) => [round(f.lat + y / ky), round(f.lon + x / kx)];
  const house = await buildings(f), paved = p => f.pavement.some(r => inside(r[0], p) && !r.slice(1).some(h => inside(h, p)));
  const lanes = f.runways.map(r => { const a = xy(r.ends[0]), b = xy(r.ends[1]), L = Math.hypot(b[0] - a[0], b[1] - a[1]), u = [(b[0] - a[0]) / L, (b[1] - a[1]) / L]; return { L, w: r.width / 2, hard: r.surface === 'Asphalt', u, at: q => { const d = [q[0] - a[0], q[1] - a[1]]; return [d[0] * u[0] + d[1] * u[1], d[0] * u[1] - d[1] * u[0]] } } });
  const clear = (q, by) => lanes.every(l => { const [x, y] = l.at(q); return x < -by || x > l.L + by || Math.abs(y) > l.w + by });
  const [ra, ro] = reach(f), big = f.runways.some(r => r.width >= 44 && r.profile.length > 430);
  const mine = all.filter(e => { const g = (e.geometry ?? [e])[0]; return g?.lat && Math.abs(g.lat - f.lat) < ra + .001 && Math.abs(g.lon - f.lon) < ro + .001 }), of = k => mine.filter(e => e.tags.aeroway === k);
  // Rounded corners, a point every three metres, and only what lies on pavement outside the runway.
  const smooth = g => { let p = g; for (let k = 0; k < 2 && p.length > 2; k++) p = [p[0], ...p.slice(0, -1).flatMap((a, i) => { const b = p[i + 1], L = Math.hypot(b[0] - a[0], b[1] - a[1]), c = Math.min(.25, 6 / L); return [[a[0] + (b[0] - a[0]) * c, a[1] + (b[1] - a[1]) * c], [b[0] - (b[0] - a[0]) * c, b[1] - (b[1] - a[1]) * c]] }).slice(1, -1), p.at(-1)]; return p };
  const dense = p => p.flatMap((a, i) => { const b = p[i + 1]; if (!b) return [a]; const n = Math.max(1, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 3)); return Array.from({ length: n }, (_, k) => [a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n]) });
  const lines = [];
  for (const e of [...of('taxiway'), ...of('parking_position')].filter(e => e.type === 'way' && !/grass|ground/.test(e.tags.surface ?? ''))) {
    const p = dense(smooth(e.geometry.map(g => xy([g.lat, g.lon])))); let run = []; const end = () => { if (run.length > 2) lines.push({ stand: e.tags.aeroway !== 'taxiway', points: run }); run = [] };
    for (const q of p) if (paved(ll(q)) && clear(q, .5)) run.push(q); else end(); end();
  }
  const nearest = q => { let best = [1e9]; for (const l of lines) for (let i = 0; i + 1 < l.points.length; i++) { const a = l.points[i], b = l.points[i + 1], d = Math.hypot(a[0] - q[0], a[1] - q[1]); if (d < best[0]) best = [d, a, Math.atan2(b[0] - a[0], b[1] - a[1]) * 180 / Math.PI, l.stand] } return best };
  const holds = of('holding_position').filter(e => e.lat).flatMap(e => { const [d, a, way] = nearest(xy([e.lat, e.lon])); if (d > 12) return []; const l = lanes.filter(l => l.hard).sort((p, q) => Math.abs(p.at(a)[1]) - Math.abs(q.at(a)[1]))[0], [x, y] = l.at(a);
    // The solid lines are on the side of those who wait, so the mark faces the runway.
    const face = Math.atan2(...(([p, q]) => [p, q])([-y * l.u[1], y * l.u[0]])) * 180 / Math.PI; const turn = (face - way + 540) % 360 - 180; return [[...ll(a), round(Math.abs(turn) < 90 ? way : way + 180)]] });
  const taken = f.stands.map(s => xy(s)), spots = [], free = (q, r) => taken.every(t => Math.hypot(t[0] - q[0], t[1] - q[1]) > 13 + r) && spots.every(t => Math.hypot(t.q[0] - q[0], t.q[1] - q[1]) > t.r + r + 1.5) && clear(q, 14) && !house.some(h => inside(h, ll(q)) || h.some(p => { const c = xy(p); return Math.hypot(c[0] - q[0], c[1] - q[1]) < r + 1 }));
  // Where a stand has several lines, the one that its boarding bridge is drawn for goes first.
  const doors = fs.existsSync(path.join(path.dirname(file), 'bridges.json')) ? JSON.parse(fs.readFileSync(path.join(path.dirname(file), 'bridges.json'))).elements.filter(e => e.tags?.aeroway === 'jet_bridge' && e.geometry?.length > 2).map(e => e.geometry.slice(-3).map(p => xy([p.lat, p.lon]))) : [];
  const fits = e => { if (e.type !== 'way') return 1e9; let g = e.geometry.map(p => xy([p.lat, p.lon])); const way = q => Math.min(1e9, ...lines.filter(l => !l.stand).flatMap(l => l.points.map(p => Math.hypot(p[0] - q[0], p[1] - q[1])))); if (doors.length && way(g.at(-1)) < 4 && way(g[0]) > 9) g.reverse(); const [a, b] = [g.at(-2), g.at(-1)], L = Math.hypot(b[0] - a[0], b[1] - a[1]), F = [(b[0] - a[0]) / L, (b[1] - a[1]) / L], at = [b[0] - F[1] * 4.5, b[1] + F[0] * 4.5];
    return Math.min(1e9, ...doors.map(([house, cab, end]) => { const reach = Math.hypot(at[0] - house[0], at[1] - house[1]); return reach > 12 && reach < 37 ? Math.hypot(at[0] - end[0], at[1] - end[1]) : 1e9 })) };
  const order = of('parking_position').map(e => [Math.min(fits(e), 14), e]).sort((a, b) => a[0] - b[0]).map(o => o[1]);
  for (const e of order) {
    if (e.type === 'node') { const q = xy([e.lat, e.lon]), n = nearest(q); if (n[0] < 25 && free(q, 7.5)) spots.push({ q, r: 7.5, way: n[2] }); continue }
    // Lines are drawn in either direction; the end that lies on a taxiway is where aircraft come from.
    const g = e.geometry.map(g => xy([g.lat, g.lon])), way = q => Math.min(1e9, ...lines.filter(l => !l.stand).flatMap(l => l.points.map(p => Math.hypot(p[0] - q[0], p[1] - q[1])))); if (way(g.at(-1)) < 4 && way(g[0]) > 9) g.reverse();
    const [a, b] = [g.at(-2), g.at(-1)], L = Math.hypot(b[0] - a[0], b[1] - a[1]); if (L < 3) continue;
    // Airliners stop with the nose wheel at the end of the line.
    if (big) { const q = [b[0] - (b[0] - a[0]) / L * 13.2, b[1] - (b[1] - a[1]) / L * 13.2]; if (paved(ll(q)) && free(q, 18) && taken.every(t => Math.hypot(t[0] - q[0], t[1] - q[1]) > 37)) spots.push({ q, r: 18, way: Math.atan2(b[0] - a[0], b[1] - a[1]) * 180 / Math.PI }); continue }
    const q = [b[0] - (b[0] - a[0]) / L * Math.min(6, L * .4), b[1] - (b[1] - a[1]) / L * Math.min(6, L * .4)];
    const r = free(q, 10.5) ? 10.5 : 6; if (free(q, r)) spots.push({ q, r, way: Math.atan2(b[0] - a[0], b[1] - a[1]) * 180 / Math.PI });
  }
  if (spots.length < 2) for (const s of f.stands) for (const [dx, dy] of [[-1, 0], [1, 0], [-2, 0], [2, 0], [0, -1.6], [0, 1.6], [-3, 0], [3, 0], [-1, -1.6], [1, -1.6], [-1, 1.6], [1, 1.6]]) {
    if (spots.length >= 5) break; const h = s[2] * Math.PI / 180, o = xy(s), q = [o[0] + Math.cos(h) * dx * 19.5 + Math.sin(h) * dy * 15, o[1] - Math.sin(h) * dx * 19.5 + Math.cos(h) * dy * 15];
    if (paved(ll(q)) && [0, 1, 2, 3, 4, 5].every(k => paved(ll([q[0] + 5 * Math.cos(k), q[1] + 5 * Math.sin(k)]))) && nearest(q)[0] > 9 && free(q, 6)) spots.push({ q, r: 6, way: s[2] });
  }
  // Boarding bridges, if `bridges.json` (OpenStreetMap's aeroway=jet_bridge) lies beside the taxiways: terminal, round house, cab, door; those without a fixed part begin at the house.
  const more = path.join(path.dirname(file), 'bridges.json'), bridges = fs.existsSync(more) ? JSON.parse(fs.readFileSync(more)).elements.filter(e => e.tags?.aeroway === 'jet_bridge' && e.geometry?.length > 2 && Math.abs(e.geometry[0].lat - f.lat) < ra && Math.abs(e.geometry[0].lon - f.lon) < ro).map(e => { const g = e.geometry.map(p => xy([p.lat, p.lon])), house = g.at(-3), cab = g.at(-2), from = g.length > 3 ? g[0] : null, a = from ?? house, b = from ? house : cab; return [...ll(house), round((Math.atan2(b[0] - a[0], b[1] - a[1]) * 180 / Math.PI + 360) % 360), ...ll(cab)] }) : [];
  out.push({ icao: f.icao, ...(bridges.length && { bridges }), lines: lines.map(l => l.points.filter((_, i, a) => i === 0 || i === a.length - 1 || i % 2 === 0).map(ll)), holds, spots: spots.map(s => [...ll(s.q), round((s.way + 360) % 360), s.r]) });
  console.log(`${f.icao}: ${lines.length} lines, ${Math.round(lines.reduce((s, l) => s + l.points.length * 3, 0))} m, ${holds.length} holding points, ${spots.length} spots (${spots.filter(s => s.r > 10).length} large), ${house.length} buildings`);
}
fs.writeFileSync(target, '[\n' + out.map(a => JSON.stringify(a)).join(',\n') + '\n]\n');
