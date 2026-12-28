// Makes crates/world/src/airfields-isles.json: airfields on the French islands, with their runways, painted lines, pavement and parking.
//   node crates/world/tools/isles.mjs <folder for downloads, with aeroways.json from OpenStreetMap> [codes of the only fields to make again]
// Runway ends, taxiways and stands: OpenStreetMap (ODbL). Pavement, boundaries and heights: IGN, BD TOPO and RGE ALTI (Licence Ouverte 2.0).
// Paint follows ICAO Annex 14 for each length and width; it was not measured, as that of the Alpine fields was.
import fs from 'node:fs'; import path from 'node:path';
const dir = process.argv[2], only = process.argv.slice(3), here = import.meta.dirname, UA = { 'user-agent': 'flight-sim/0.1' }, round = (v, n = 7) => +v.toFixed(n);
const osm = JSON.parse(fs.readFileSync(path.join(dir, 'aeroways.json'))).elements;
async function get(name, url) { const f = path.join(dir, name); if (fs.existsSync(f)) return fs.readFileSync(f); for (let go = 1; ; go++) try { const r = await fetch(url, { headers: UA, signal: AbortSignal.timeout(60e3) }); if (!r.ok) throw Error(`${name}: ${r.status}`); const b = Buffer.from(await r.arrayBuffer()); fs.writeFileSync(f, b); return b } catch (e) { if (go > 4) throw e; await new Promise(r => setTimeout(r, go * 3e3)) } }
const paint = (L, w, off = 0) => {
  if (L < 1000) return { ...(off && { bar: off }), stripes: [off + 5, 30, w >= 23 ? 4 : 3], digits: [off + 47, 9] };
  const z = L > 2400 ? [[150, 3], [300, 3], [600, 2], [750, 1], [900, 1]] : [[150, 2], [300, 2], [600, 1]], far = L > 2400 ? 400 : 300;
  return { ...(off && { bar: off, arrows: Array.from({ length: Math.max(0, Math.floor((off - 40) / 60)) }, (_, i) => round(off - 45 - i * 60, 1)).filter(x => x > 5).reverse() }), stripes: [off + 6, 30, 6], digits: [off + 48, 18], aim: [off + far, L > 2400 ? 60 : 45, 13.4, 9], zones: z.filter(q => Math.abs(q[0] - far) > 60).map(q => [off + q[0], q[1]]) } };
// Runways: names, ends, width, displaced thresholds, approach angles. Stands by their reference, or as place and heading.
const FIELDS = [
  { icao: 'LFKJ', name: 'Ajaccio Napoléon Bonaparte', lat: 41.9236, lon: 8.8029, freq: 118.075, about: 'On the edge of the gulf of Ajaccio, with 2,400 metre mountains behind it. In summer the sea breeze sets in before noon and blows until evening.',
    runways: [['02', '20', [41.911915, 8.7949796], [41.9315604, 8.8072109], 45, 0, 229]] },
  { icao: 'LFKB', name: 'Bastia Poretta', lat: 42.5527, lon: 9.4837, freq: 118.0, about: 'On the plain between the mountains of the north-east and the Tyrrhenian Sea. Saint-Exupéry took off from near here on his last flight.',
    runways: [['16', '34', [42.5635615, 9.4791516], [42.5417711, 9.4883121], 45, 0, 0]] },
  { icao: 'LFKC', name: 'Calvi Sainte-Catherine', lat: 42.5306, lon: 8.7930, freq: 120.8, about: 'A bay in the north and a wall of mountains in the south: airliners land on 18 towards the mountains and take off on 36 out to sea.',
    runways: [['18', '36', [42.5411845, 8.792945], [42.5203402, 8.7930205], 45, 0, 204]] },
  { icao: 'LFKF', name: 'Figari Sud Corse', lat: 41.5006, lon: 9.0978, freq: 120.3, about: 'At the southern tip of Corsica, between granite hills and a long narrow bay. The wind of the Strait of Bonifacio makes many approaches rough.',
    runways: [['05', '23', [41.4947148, 9.0860022], [41.5098048, 9.1079344], 45, 63, 0]] },
  { icao: 'LFEA', name: 'Belle-Île', lat: 47.3267, lon: -3.1983, freq: 123.5, about: 'A short runway on the largest island of Brittany, with cliffs and the Atlantic on three sides.',
    runways: [['06', '24', [47.3238268, -3.2050236], [47.3267784, -3.1973734], 25, 0, 0]] },
  { icao: 'LFEC', name: 'Ouessant', lat: 48.4632, lon: -5.0636, freq: 123.5, about: 'The last island before America. Five lighthouses stand round it, and fog and gales are never far.',
    runways: [['05', '23', [48.4605735, -5.0685103], [48.4652542, -5.0597685], 24, 84, 101]] },
];
const M = 6378137 * Math.PI / 180, mx = lon => lon * M, my = lat => Math.log(Math.tan(Math.PI / 4 + lat * Math.PI / 360)) * 6378137;
const plane = (lat, lon) => { const s = Math.sin(lat * Math.PI / 180), w = 1 - .00669437999014 * s * s, n = 6378137 * (1 - .00669437999014) / w ** 1.5 * Math.PI / 180, e = 6378137 / Math.sqrt(w) * Math.cos(lat * Math.PI / 180) * Math.PI / 180; return { to: (a, o) => [(o - lon) * e, (a - lat) * n], from: (x, y) => [lat + y / n, lon + x / e] } };
/** Heights every 5 m along a runway: the middle value across its width, then smoothed, so that wheels roll without steps. */
async function profile(name, a, b, width) {
  const s = 1 / Math.cos(a[0] * Math.PI / 180), P = [a, b].map(p => [mx(p[1]), my(p[0])]), pad = 60, x0 = Math.min(P[0][0], P[1][0]) - pad, y0 = Math.min(P[0][1], P[1][1]) - pad, x1 = Math.max(P[0][0], P[1][0]) + pad, y1 = Math.max(P[0][1], P[1][1]) + pad;
  const k = Math.max((x1 - x0) / 1000, (y1 - y0) / 1000, 1), W = Math.ceil((x1 - x0) / k), H = Math.ceil((y1 - y0) / k), b0 = await get(`profile-${name}.bil`, `https://data.geopf.fr/wms-r/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&STYLES=&CRS=EPSG:3857&LAYERS=ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES&FORMAT=image/x-bil;bits=32&WIDTH=${W}&HEIGHT=${H}&BBOX=${x0},${y0},${x0 + W * k},${y0 + H * k}`);
  const g = new Float32Array(b0.buffer.slice(b0.byteOffset, b0.byteOffset + W * H * 4)), at = (x, y) => g[Math.min(H - 1, Math.floor((y0 + H * k - y) / k)) * W + Math.floor((x - x0) / k)];
  const L = Math.hypot(P[1][0] - P[0][0], P[1][1] - P[0][1]), u = [(P[1][0] - P[0][0]) / L, (P[1][1] - P[0][1]) / L], metres = L / s, n = Math.round(metres / 5);
  const raw = Array.from({ length: n + 1 }, (_, i) => { const d = L * i / n, v = []; for (let c = -.4; c <= .41; c += .1) v.push(at(P[0][0] + u[0] * d + u[1] * c * width * s, P[0][1] + u[1] * d - u[0] * c * width * s)); const f = v.filter(h => h > -5).sort((a, b) => a - b); return f[f.length >> 1] ?? NaN }); raw.forEach((v, i) => { if (!(v > -5)) raw[i] = raw.slice(0, i).findLast(v => v > -5) ?? raw.find(v => v > -5) });
  // The survey has the ground under bridges: a dip narrower than 160 m that comes up again is one of those.
  { const R = 32, N = raw.length - 1, long = Array.from({ length: N + 1 + 2 * R }, (_, k) => { const i = k - R; return i < 0 ? 2 * raw[0] - raw[-i] : i > N ? 2 * raw[N] - raw[2 * N - i] : raw[i] }), f = (v, g) => v.map((_, i) => g(...v.slice(Math.max(0, i - 16), i + 17))), full = f(f(long, Math.max), Math.min).slice(R); raw.forEach((v, i) => { if (full[i] - v > .4) raw[i] = full[i] }) }
  const ext = i => i < 0 ? 2 * raw[0] - raw[Math.min(-i, n)] : i > n ? 2 * raw[n] - raw[Math.max(2 * n - i, 0)] : raw[i], soft = raw.map((_, i) => { let t = 0, w = 0; for (let d = -8; d <= 8; d++) { const e = Math.exp(-d * d / 16); t += e * ext(i + d); w += e } return t / w });
  console.log(`${name}: ${metres.toFixed(0)} m, ${soft[0].toFixed(1)} to ${soft[n].toFixed(1)} m, moved by at most ${Math.max(...raw.map((v, i) => Math.abs(v - soft[i]))).toFixed(2)} m`); return soft.map(v => round(v, 2));
}
const inside = (ring, [a, o]) => { let c = false; for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) if (ring[i][0] > a !== ring[j][0] > a && o < (ring[j][1] - ring[i][1]) * (a - ring[i][0]) / (ring[j][0] - ring[i][0]) + ring[i][1]) c = !c; return c };
const mid = e => { const g = e.geometry ?? [e]; return [g.reduce((s, p) => s + p.lat, 0) / g.length, g.reduce((s, p) => s + p.lon, 0) / g.length] };
const target = path.join(here, '../src/airfields-isles.json'), before = only.length ? JSON.parse(fs.readFileSync(target)) : [], out = [];
for (const f of FIELDS) {
  if (only.length && !only.includes(f.icao)) { out.push(before.find(a => a.icao === f.icao)); continue }
  const near = p => Math.abs(p[0] - f.lat) < .018 && Math.abs(p[1] - f.lon) < .022, mine = osm.filter(e => e.tags?.aeroway && (e.lat || e.geometry) && near(mid(e)));
  const topo = async type => JSON.parse(await get(`${f.icao}-${type}.json`, `https://data.geopf.fr/wfs/ows?SERVICE=WFS&VERSION=2.0.0&REQUEST=GetFeature&TYPENAMES=BDTOPO_V3:${type}&OUTPUTFORMAT=application/json&COUNT=1000&SRSNAME=EPSG:4326&BBOX=${f.lat - .02},${f.lon - .025},${f.lat + .02},${f.lon + .025},urn:ogc:def:crs:EPSG::4326`)).features;
  const ring = r => r.slice(0, -1).map(p => [round(p[1]), round(p[0])]), faces = await topo('piste_d_aerodrome'), grounds = await topo('aerodrome');
  let pavement = faces.flatMap(p => p.geometry.coordinates.map(c => ({ kind: p.properties.nature, rings: c.map(ring) }))).filter(p => p.kind === 'Piste en dur' && p.rings[0].length > 2).map(p => p.rings);
  // Small fields have their aprons only in OpenStreetMap.
  for (const e of mine) if (e.tags.aeroway === 'apron' && e.geometry && !/grass/.test(e.tags.surface ?? '')) { const r = e.geometry.slice(0, -1).map(p => [round(p.lat), round(p.lon)]); const c = mid(e); if (!pavement.some(p => inside(p[0], c))) pavement.push([r]) }
  const runways = []; for (const [n0, n1, a, b, width, d0, d1] of f.runways) { const [x, y] = plane(...a).to(...b), L = Math.hypot(x, y), big = L > 1000, m = big ? 78 : 66;
    runways.push({ names: [n0, n1], ends: [a, b], width, surface: 'Asphalt', lights: big ? 'Full' : 'Edge', land_only: null, displaced: [d0, d1], papi: big ? [3, 3] : [0, 0], paint: { ends: [paint(L - d0 - d1, width, d0), paint(L - d0 - d1, width, d1)], centre: [d0 + m, 30, 60, round(L - d1 - m, 1)], edge: [width / 2 - 1.2, .9, d0, round(L - d1, 1)] }, profile: await profile(`${f.icao}-${n0}`, a, b, width) }) }
  // The aircraft stops with its nose wheel near the end of a stand's line; lines are drawn in either direction, and the end on a taxiway is where one comes from.
  const ways = mine.filter(e => /^taxi(way|lane)$/.test(e.tags.aeroway) && e.geometry).flatMap(e => e.geometry), far = p => Math.min(...ways.map(w => Math.hypot((w.lat - p.lat) * 111200, (w.lon - p.lon) * 82000)));
  const back = runways[0].profile.length > 300 ? 13.2 : 6; let stands = mine.filter(e => e.tags.aeroway === 'parking_position' && e.geometry?.length > 1).map(e => { const g = e.geometry.slice(); if (far(g.at(-1)) < far(g[0])) g.reverse(); const [p, q] = [g.at(-2), g.at(-1)], t = plane(q.lat, q.lon), [x, y] = t.to(p.lat, p.lon), L = Math.hypot(x, y); return [...t.from(x / L * back, y / L * back).map(v => round(v)), round((Math.atan2(-x, -y) * 180 / Math.PI + 360) % 360, 1)] })
    .filter(s => pavement.some(p => inside(p[0], s))); const free = []; for (const s of stands) if (free.length < 8 && free.every(t => { const [x, y] = plane(...t).to(...s); return Math.hypot(x, y) > 45 })) free.push(s); stands = free;
  if (!stands.length) for (const e of mine.filter(e => e.tags.aeroway === 'apron' && e.geometry)) { const c = mid(e), r = runways[0], [x, y] = plane(...c).to(...r.ends[0]), [x1, y1] = plane(...c).to(...r.ends[1]), h = Math.atan2(x1 - x, y1 - y) * 180 / Math.PI; const t = plane(...c); for (const d of [0, 14, -14]) { const p = t.from(Math.sin(h * Math.PI / 180) * d, Math.cos(h * Math.PI / 180) * d).map(v => round(v)); if (pavement.some(q => inside(q[0], p))) stands.push([...p, round((h + 90 + 360) % 360, 1)]) } }
  const fence = grounds.filter(b => b.properties.code_icao === f.icao)[0]?.geometry.coordinates[0]?.[0]; const o = { icao: f.icao, name: f.name, lat: f.lat, lon: f.lon, elevation: round(Math.max(...runways.flatMap(r => r.profile)), 1), frequency: f.freq, about: f.about, runways, stands, windsocks: mine.filter(e => e.tags.aeroway === 'windsock').map(e => mid(e).map(v => round(v))), hangars: mine.filter(e => e.tags.aeroway === 'hangar').map(e => mid(e).map(v => round(v, 6))), pavement, boundary: fence ? ring(fence) : [] };
  out.push(o); console.log(`${o.icao}: ${stands.length} stands, ${o.windsocks.length} windsocks, ${o.hangars.length} hangars, ${pavement.length} paved areas, boundary of ${o.boundary.length} points`);
}
fs.writeFileSync(target, '[\n' + out.map(a => JSON.stringify(a)).join(',\n') + '\n]\n');
