// Makes crates/world/src/airfields-ch.json: the Swiss airfields with their runways, painted lines, pavement and parking.
//   node crates/world/tools/swiss.mjs <folder for downloads, with aeroways.json and houses.json from OpenStreetMap> [codes of the only fields to make again]
// Runway ends, displaced thresholds, taxiways, stands, pavement and fences: OpenStreetMap (ODbL). Heights: swissALTI3D by swisstopo (free use, source to be named).
// Paint follows ICAO Annex 14 for each length and width. It also puts the buildings of each field where aprons.mjs looks for them:
//   COUNTRY=ch node crates/world/tools/aprons.mjs <folder>/aeroways.json <folder>/houses
import fs from 'node:fs'; import path from 'node:path'; import { pave, choose } from './kit.mjs';
const dir = process.argv[2], only = process.argv.slice(3), here = import.meta.dirname, UA = { 'user-agent': 'flight-sim/0.1' }, round = (v, n = 7) => +v.toFixed(n);
const osm = JSON.parse(fs.readFileSync(path.join(dir, 'aeroways.json'))).elements, houses = JSON.parse(fs.readFileSync(path.join(dir, 'houses.json'))).elements;
async function get(name, url) { const f = path.join(dir, name); if (fs.existsSync(f)) return fs.readFileSync(f); for (let go = 1; ; go++) try { const r = await fetch(url, { headers: UA, signal: AbortSignal.timeout(60e3) }); if (!r.ok) throw Error(`${name}: ${r.status}`); const b = Buffer.from(await r.arrayBuffer()); fs.writeFileSync(f, b); return b } catch (e) { if (go > 4) throw e; await new Promise(r => setTimeout(r, go * 4e3)) } }
const paint = (L, w, off = 0) => { const n = w >= 60 ? 8 : w >= 45 ? 6 : w >= 40 ? 5 : 3;
  if (L < 1000) return { ...(off && { bar: off }), stripes: [off + 5, 30, w >= 23 ? 4 : 3], digits: [off + 47, 9] };
  const z = L > 2400 ? [[150, 3], [300, 3], [600, 2], [750, 1], [900, 1]] : [[150, 2], [300, 2], [600, 1]], far = L > 2400 ? 400 : 300;
  return { ...(off && { bar: off, arrows: Array.from({ length: Math.max(0, Math.floor((off - 40) / 60)) }, (_, i) => round(off - 45 - i * 60, 1)).filter(x => x > 5).reverse() }), stripes: [off + 6, 30, n], digits: [off + 48, 18], aim: [off + far, L > 2400 ? 60 : 45, 13.4, 9], zones: z.filter(q => Math.abs(q[0] - far) > 60).map(q => [off + q[0], q[1]]) } };
// Runways: names, ends, width, displaced thresholds, approach angles, surface. Stands by their reference.
const FIELDS = [
  { icao: 'LSGG', name: 'Genève Cointrin', lat: 46.2381, lon: 6.1090, freq: 118.7, r: [.026, .036], about: 'One runway of 3,900 metres between the Jura and Lake Geneva, right beside the French border. In winter, skiers bound for the Alps fill its stands.',
    runways: [['04', '22', [46.2256501, 6.090765], [46.2504045, 6.1270817], 50, 330, 0, [3, 3]]], stands: [] },
  { icao: 'LSGS', wide: 18,
    // Where the painted lines of the big apron end on the aerial photo: the nose wheel, metres from there to the middle of the aircraft, heading.
    seen: [[46.2176378,7.3258252,-3.9,12.6,163],[46.2177154,7.3251421,12.6,3.9,253],[46.2179474,7.326468,-12.6,-3.9,73],[46.2182529,7.3290126,-3.9,12.6,163],[46.2183174,7.3282447,12.6,3.9,253],[46.2186051,7.3296324,-12.6,-3.9,73]], name: 'Sion', lat: 46.2193, lon: 7.3269, freq: 118.275, r: [.013, .03], about: 'In the valley of the Rhône, between mountains over 3,000 metres high on both sides. Airliners come in from the east and more steeply than elsewhere.',
    runways: [['07', '25', [46.2166901, 7.3145956], [46.2219806, 7.3393703], 40, 66, 50, [3, 3]], ['07L', '25R', [46.2185378, 7.3210357], [46.2202844, 7.3291983], 30, 0, 100, [0, 0], 'Grass']], stands: [] },
  { icao: 'LSZH', wide: 40, name: 'Zürich', lat: 47.4581, lon: 8.5481, freq: 118.1, r: [.036, .05], about: 'The largest airport in Switzerland, with three long runways, two of which cross. Its noise rules change the landing runway with the time of day.',
    runways: [['14', '32', [47.4830753, 8.5347226], [47.4612909, 8.5644609], 60, 150, 0, [3, 0]], ['16', '34', [47.4757133, 8.5359369], [47.4455617, 8.5566994], 60, 0, 470, [3, 3]], ['10', '28', [47.4589387, 8.5374791], [47.4565986, 8.5704525], 60, 0, 0, [0, 3.3]]], stands: [] },
  { icao: 'LSGL', wide: 9, back: 5, name: 'Lausanne Blécherette', lat: 46.5451, lon: 6.6166, freq: 123.205, r: [.009, .012], about: 'A short runway on a plateau above Lausanne, with houses close by on three sides. It has been an airfield since 1910.',
    runways: [['18', '36', [46.5490553, 6.6170321], [46.5412006, 6.6162697], 23, 0, 0, [0, 0]]], stands: [] },
];
const plane = (lat, lon) => { const s = Math.sin(lat * Math.PI / 180), w = 1 - .00669437999014 * s * s, n = 6378137 * (1 - .00669437999014) / w ** 1.5 * Math.PI / 180, e = 6378137 / Math.sqrt(w) * Math.cos(lat * Math.PI / 180) * Math.PI / 180; return { to: (a, o) => [(o - lon) * e, (a - lat) * n], from: (x, y) => [lat + y / n, lon + x / e] } };
/** Swiss coordinates LV95, by swisstopo's own approximation, good to about a metre. */
const lv95 = (lat, lon) => { const p = (lat * 3600 - 169028.66) / 1e4, l = (lon * 3600 - 26782.5) / 1e4; return [2600072.37 + 211455.93 * l - 10938.51 * l * p - .36 * l * p * p - 44.54 * l ** 3, 1200147.07 + 308807.95 * p + 3745.25 * l * l + 76.63 * p * p - 194.56 * l * l * p + 119.79 * p ** 3] };
/** Heights every 5 m along a runway: the middle value of five lines, then smoothed, so that wheels roll without steps. */
async function profile(name, a, b, width) {
  const t = plane(...a), [x, y] = t.to(...b), L = Math.hypot(x, y), n = Math.round(L / 5), rows = [];
  for (const c of [-.36, -.18, 0, .18, .36]) { const o = [y / L * c * width, -x / L * c * width], ends = [t.from(...o), t.from(x + o[0], y + o[1])].map(p => lv95(...p).map(v => round(v, 2)));
    const j = JSON.parse(await get(`profile-${name}-${c}.json`, `https://api3.geo.admin.ch/rest/services/profile.json?geom=${encodeURIComponent(JSON.stringify({ type: 'LineString', coordinates: ends }))}&sr=2056&nb_points=${n + 1}&offset=0`));
    if (j.length !== n + 1) throw Error(`${name}: ${j.length} heights instead of ${n + 1}`); rows.push(j.map(p => p.alts.DTM2 ?? p.alts.COMB)) }
  const raw = rows[0].map((_, i) => { const f = rows.map(r => r[i]).sort((p, q) => p - q); return (f[1] + f[2] + f[3]) / 3 });
  const ext = i => i < 0 ? 2 * raw[0] - raw[Math.min(-i, n)] : i > n ? 2 * raw[n] - raw[Math.max(2 * n - i, 0)] : raw[i], soft = raw.map((_, i) => { let t = 0, w = 0; for (let d = -10; d <= 10; d++) { const e = Math.exp(-d * d / 24); t += e * ext(i + d); w += e } return t / w });
  console.log(`${name}: ${L.toFixed(0)} m, ${soft[0].toFixed(1)} to ${soft[n].toFixed(1)} m, between ${Math.min(...soft).toFixed(1)} and ${Math.max(...soft).toFixed(1)}, moved by at most ${Math.max(...raw.map((v, i) => Math.abs(v - soft[i]))).toFixed(2)} m`); return soft.map(v => round(v, 2));
}
const inside = (ring, [a, o]) => { let c = false; for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) if (ring[i][0] > a !== ring[j][0] > a && o < (ring[j][1] - ring[i][1]) * (a - ring[i][0]) / (ring[j][0] - ring[i][0]) + ring[i][1]) c = !c; return c };
const mid = e => { const g = e.geometry ?? [e]; return [g.reduce((s, p) => s + p.lat, 0) / g.length, g.reduce((s, p) => s + p.lon, 0) / g.length] };
/** Outlines with their holes. The outline of a relation comes in pieces that join end to end. */
function faces(e) {
  const open = r => r.slice(0, -1).map(p => [round(p.lat), round(p.lon)]), same = (p, q) => p.lat === q.lat && p.lon === q.lon; if (e.type === 'way') return e.geometry.length > 3 && same(e.geometry[0], e.geometry.at(-1)) ? [[open(e.geometry)]] : [];
  const join = role => { const left = e.members.filter(m => m.geometry && (m.role || 'outer') === role).map(m => m.geometry), out = []; while (left.length) { let r = left.pop().slice(); while (!same(r[0], r.at(-1))) { const k = left.findIndex(g => same(g[0], r.at(-1)) || same(g.at(-1), r.at(-1))); if (k < 0) break; const g = left.splice(k, 1)[0]; r.push(...(same(g[0], r.at(-1)) ? g : g.slice().reverse()).slice(1)) } if (same(r[0], r.at(-1)) && r.length > 3) out.push(open(r)); else console.log(`  relation ${e.id}: an outline does not close`) } return out };
  const holes = join('inner'); return join('outer').map(o => [o, ...holes.filter(h => inside(o, h[0]))]);
}
const target = path.join(here, '../src/airfields-ch.json'), before = only.length ? JSON.parse(fs.readFileSync(target)) : [], out = []; fs.mkdirSync(path.join(dir, 'houses'), { recursive: true });
for (const f of FIELDS) {
  if (only.length && !only.includes(f.icao)) { out.push(before.find(a => a.icao === f.icao)); continue }
  const near = p => Math.abs(p[0] - f.lat) < f.r[0] && Math.abs(p[1] - f.lon) < f.r[1], first = e => { const p = (e.geometry ?? e.members?.find(m => m.geometry)?.geometry ?? [e])[0]; return [p.lat, p.lon] }, all = osm.filter(e => e.tags && first(e)[0] && near(first(e))), mine = all.filter(e => e.type !== 'relation');
  fs.writeFileSync(path.join(dir, 'houses', `${f.icao}.json`), JSON.stringify({ features: houses.filter(e => near(first(e))).flatMap(faces).map(p => ({ geometry: { coordinates: [p.map(r => [...r, r[0]].map(q => [q[1], q[0]]))] } })) }));
  const grass = e => /grass|ground/.test(e.tags.surface ?? ''), pavement = all.filter(e => e.type !== 'node' && !grass(e) && (e.tags.aeroway === 'apron' || /^(runway|taxiway|stopway|apron)$/.test(e.tags['area:aeroway'] ?? '')) && !f.skip?.includes(e.id)).flatMap(faces);
  const flat = houses.filter(e => near(first(e))).flatMap(faces).map(p => p.map(r => [...r, r[0]]));
  const runways = []; for (const [n0, n1, a, b, width, d0, d1, papi, surface] of f.runways) { const [x, y] = plane(...a).to(...b), L = Math.hypot(x, y), big = L > 1000, m = big ? 78 : 66, hard = !surface;
    runways.push({ names: [n0, n1], ends: [a, b], width, surface: surface ?? 'Asphalt', lights: hard && big ? 'Full' : 'None', land_only: null, displaced: [d0, d1], papi, paint: hard ? { ends: [paint(L - d0 - d1, width, d0), paint(L - d0 - d1, width, d1)], centre: [d0 + m, 30, 60, round(L - d1 - m, 1)], edge: [width / 2 - 1.2, .9, d0, round(L - d1, 1)] } : { ends: [{}, {}], centre: null, edge: null }, profile: await profile(`${f.icao}-${n0}`, a, b, width) }) }
  // The aircraft stops with its nose wheel near the end of a stand's line; lines are drawn in either direction, and the end on a taxiway is where one comes from.
  const ways = mine.filter(e => /^taxi(way|lane)$/.test(e.tags.aeroway) && e.geometry).flatMap(e => e.geometry), k = plane(f.lat, f.lon), far = p => { const q = k.to(p.lat, p.lon); return Math.min(...ways.map(w => { const v = k.to(w.lat, w.lon); return Math.hypot(v[0] - q[0], v[1] - q[1]) })) }, back = runways[0].profile.length > 300 ? 13.2 : 6;
  const place = e => { const g = e.geometry.slice(); if (far(g.at(-1)) < far(g[0])) g.reverse(); const [p, q] = [g.at(-2), g.at(-1)], t = plane(q.lat, q.lon), [x, y] = t.to(p.lat, p.lon), L = Math.hypot(x, y); return [...t.from(x / L * back, y / L * back).map(v => round(v)), round((Math.atan2(-x, -y) * 180 / Math.PI + 360) % 360, 1)] };
  // Where the map has taxiways only as lines, they are widened and joined with the aprons.
  const home = plane(f.lat, f.lon); if (f.wide) pavement.splice(0, 1e9, ...pave(f, home, all, runways)); if (!f.stands.length) f.stands = choose({ icao: f.icao, back: f.back, seen: f.seen }, home, mine, flat, pavement);
  const paved = s => pavement.some(p => inside(p[0], s) && !p.slice(1).some(h => inside(h, s))), lines = mine.filter(e => e.tags.aeroway === 'parking_position' && e.geometry?.length > 1), stands = [];
  for (const s of f.stands) { if (Array.isArray(s)) { stands.push(s); continue } const e = lines.find(e => e.tags.ref === s); if (e) stands.push(place(e)); else console.log(`  ${f.icao} has no stand ${s}`) }
  for (const s of stands) if (!paved(s)) console.log(`  ${f.icao}: the stand at ${s} is not on pavement`);
  const fence = all.filter(e => e.tags.aeroway === 'aerodrome').flatMap(faces).map(p => p[0]).sort((a, b) => b.length - a.length)[0] ?? [];
  const bad = ways.filter(w => !paved([w.lat, w.lon])).length; const o = { icao: f.icao, name: f.name, lat: f.lat, lon: f.lon, elevation: round(Math.max(...runways.flatMap(r => r.profile)), 1), frequency: f.freq, about: f.about, runways, stands, windsocks: mine.filter(e => e.tags.aeroway === 'windsock').map(e => mid(e).map(v => round(v))), hangars: mine.filter(e => e.tags.aeroway === 'hangar').map(e => mid(e).map(v => round(v, 6))), pavement, boundary: fence };
  out.push(o); console.log(`${o.icao}: ${stands.length} stands, ${o.windsocks.length} windsocks, ${o.hangars.length} hangars, ${pavement.length} paved areas, boundary of ${o.boundary.length} points; ${bad} of ${ways.length} taxiway points lie off the pavement`);
}
fs.writeFileSync(target, '[\n' + out.map(a => JSON.stringify(a)).join(',\n') + '\n]\n');
