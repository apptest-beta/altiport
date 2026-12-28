// Makes crates/world/src/airfields-es.json: Barcelona and the airfields of the Balearic islands, with their runways, painted lines, pavement and parking.
//   node scripts/turn.mjs osm node crates/world/tools/spain.mjs <folder for downloads> [codes of the only fields to make again]
//   then COUNTRY=es node crates/world/tools/aprons.mjs <folder>/aeroways.json <folder>/houses, and node crates/world/tools/spain.mjs <folder> check
// Runways, taxiways, aprons, stands, holding points and buildings: OpenStreetMap (ODbL). Heights: IGN Spain, MDT05 by WCS (CC BY 4.0 scne.es).
// Taxiways are lines on the map: their width with shoulders was measured on the PNOA aerial photo, as were the threshold bars of Son Bonet and the stands of Menorca, which the map lacks.
// Paint follows ICAO Annex 14 for each length and width.
import fs from 'node:fs'; import path from 'node:path'; import { plane, apart, inside, on, mid, rings, pave, choose } from './kit.mjs';
const dir = process.argv[2], only = process.argv.slice(3), here = import.meta.dirname, UA = { 'user-agent': 'flight-sim/0.1' }, round = (v, n = 7) => +v.toFixed(n), src = f => path.join(here, '../src', f), read = f => JSON.parse(fs.readFileSync(f));
const wait = s => new Promise(r => setTimeout(r, s * 1e3));
// Published: runway lengths and displaced thresholds in metres, threshold heights in feet (OurAirports, CC0; SkyVector for Ibiza, Menorca's 19 and the thresholds of Son Bonet).
// `ends` are nodes of the map: the end of the hard runway on each side, and the threshold where it is further in.
const FIELDS = [
  { icao: 'LEPA', name: 'Palma de Mallorca', reach: [.028, .042], wide: 38, freq: 118.305, about: 'Two parallel runways on the plain beside the bay of Palma, with the terminal between them. The mountains of the Tramuntana, higher than 1,400 metres, stand to the north-west.',
    // The map puts the end of 24R 32 m too far out: the published 3,270 m and 70 m before the threshold agree with the photo.
    runways: [{ names: ['06L', '24R'], ends: [[39.5471492, 2.7107641], [39.5626636, 2.7435443]], thr: [null, [39.5621721, 2.742511]], width: 45, length: 3270, cut: [0, 1], feet: [15, 8], shift: [0, 70] },
      { names: ['06R', '24L'], ends: [[39.5412598, 2.7317543], [39.5553474, 2.7615252]], thr: [[39.5431822, 2.7358181], null], width: 45, length: 3000, feet: [24, 8], shift: [410, 0] }] },
  { icao: 'LESB', name: 'Son Bonet', reach: [.012, .018], wide: 10, freq: 122.705, back: 5, about: 'The old airport of Palma, from before the airliners moved to Son Sant Joan. Small aircraft have it to themselves now, about five kilometres north of the runways of the big one.',
    runways: [{ names: ['05', '23'], ends: [[39.5946988, 2.6958731], [39.603128, 2.7094117]], bar: [[39.5962, 2.6983, -16.7, -11.3], [39.6016, 2.7070, 13.3, 14.7]], width: 23, length: 1200, feet: [114, 146], shift: [120, 84] }] },
  { icao: 'LEMH', name: 'Menorca', reach: [.018, .015], wide: 42, freq: 118.2, about: 'One runway on the low plateau of Menorca, a few kilometres from the long harbour of Maó. The north wind, the Tramuntana, blows hard here, above all in winter.',
    runways: [{ names: ['01', '19'], ends: [[39.8512358, 4.2163189], [39.8739408, 4.220982]], thr: [null, [39.8721805, 4.220621]], width: 45, length: 2550, feet: [278, 299], shift: [0, 200] }],
    // Where airliners stand on the photo: its middle, metres east and north of it, heading.
    seen: [[39.865, 4.2241, 3.5, 31.5, 98], [39.865, 4.2241, -25.9, -140, 98], [39.8622, 4.2241, -19.6, 45.5, 98], [39.8622, 4.2241, -26.6, -26.6, 98], [39.865, 4.2241, 15.4, 134.4, 98], [39.865, 4.2241, -139, -58.8, 30], [39.865, 4.2241, -149, -126, 27]] },
  { icao: 'LEIB', name: 'Ibiza', reach: [.016, .03], wide: 38, freq: 118.5, about: 'One runway across the flat south of Ibiza, with the salt pans of Ses Salines beside it. The beach of Es Codolar begins just beyond the western end.',
    runways: [{ names: ['06', '24'], ends: [[38.8669712, 1.3589301], [38.8787223, 1.3873124]], width: 45, length: 2800, cut: [-1, -1], feet: [17, 19], shift: [0, 0] }] },
  { icao: 'LEBL', name: 'Barcelona Josep Tarradellas El Prat', reach: [.026, .036], wide: 50, freq: 118.1, about: 'Three runways in the delta of the Llobregat, between the city and the Mediterranean. Airliners mostly land on the runway further inland and take off from the one by the sea.',
    runways: [{ names: ['06L', '24R'], ends: [[41.2932326, 2.0672594], [41.3057267, 2.1037573]], thr: [[41.2948389, 2.0719314], null], width: 60, length: 3352, feet: [8, 10], shift: [430, 0] },
      { names: ['06R', '24L'], ends: [[41.2822971, 2.0743423], [41.2922249, 2.1032959]], width: 60, length: 2660, feet: [8, 8], shift: [0, 0] },
      { names: ['02', '20'], ends: [[41.2877822, 2.0848517], [41.3092834, 2.0946558]], width: 45, length: 2528, feet: [7, 12], shift: [0, 0] }] },
];
if (only[0] === 'check') { check(); process.exit() }

const middle = f => { const p = f.runways.flatMap(r => r.ends); return [0, 1].map(k => round(p.reduce((s, e) => s + e[k], 0) / p.length, 4)) };
async function map() {
  const f = path.join(dir, 'all.json'); if (fs.existsSync(f)) return read(f).elements;
  const q = FIELDS.map(f => { const [a, o] = middle(f), b = [a - f.reach[0], o - f.reach[1], a + f.reach[0], o + f.reach[1]]; return `nwr["aeroway"](${b});way["building"](${b});relation["building"](${b});` }).join('');
  for (let go = 1; ; go++) { const r = await fetch('https://overpass-api.de/api/interpreter', { method: 'POST', headers: { ...UA, 'content-type': 'application/x-www-form-urlencoded' }, body: 'data=' + encodeURIComponent(`[out:json][timeout:120];(${q});out body geom qt;`) }); if (r.ok) { fs.writeFileSync(f, await r.text()); return read(f).elements } if (go > 6) throw Error(`map: ${r.status}`); await wait(15) }
}
/** Heights every 5 m along a runway. The survey is in whole metres, so of all profiles that stay within half a metre of it the one that bends least is taken: a runway has no steps. */
async function profile(name, a, b, width) {
  const pad = .0006, s = [Math.min(a[0], b[0]) - pad, Math.max(a[0], b[0]) + pad].map(v => round(v, 5)), w = [Math.min(a[1], b[1]) - pad, Math.max(a[1], b[1]) + pad].map(v => round(v, 5)), f = path.join(dir, `profile-${name}.asc`);
  for (let go = 1; !fs.existsSync(f); go++) { const r = await fetch(`https://servicios.idee.es/wcs-inspire/mdt?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&COVERAGEID=Elevacion4258_5&SUBSET=Lat(${s})&SUBSET=Long(${w})&FORMAT=application/asc`, { headers: UA, signal: AbortSignal.timeout(90e3) }).catch(() => ({})), t = r.ok ? await r.text() : ''; if (/ncols/.test(t)) fs.writeFileSync(f, t); else if (go > 4) throw Error(`${name}: ${r.status} ${t.slice(0, 200)}`); else await wait(go * 3) }
  const text = fs.readFileSync(f, 'latin1').split(/\r?\n/), head = k => +text.find(l => l.startsWith(k)).split(/\s+/)[1], W = head('ncols'), H = head('nrows'), one = text.some(l => l.startsWith('cellsize')), dx = head(one ? 'cellsize' : 'dx'), dy = head(one ? 'cellsize' : 'dy'), X = head('xllcorner'), Y = head('yllcorner'), rows = text.slice(text.findIndex(l => l.startsWith(one ? 'cellsize' : 'dy')) + 1).join(' ').split('--wcs')[0].trim().split(/\s+/).map(Number); if (rows.length < W * H) throw Error(`${name}: ${rows.length} heights of ${W * H}`);
  const at = (la, lo) => rows[Math.max(0, Math.min(H - 1, Math.floor((Y + H * dy - la) / dy))) * W + Math.max(0, Math.min(W - 1, Math.floor((lo - X) / dx)))], p = plane(...a), e = p.to(...b), L = Math.hypot(...e), u = [e[0] / L, e[1] / L], n = Math.round(L / 5), half = v => v.sort((x, y) => x - y)[v.length >> 1];
  const line = Array.from({ length: n + 1 }, (_, i) => { const d = L * i / n, v = []; for (let c = -.4; c <= .41; c += .1) v.push(at(...p.from(u[0] * d + u[1] * c * width, u[1] * d - u[0] * c * width))); return half(v.filter(h => h > -5 && h < 900)) }), raw = line.map((_, i) => half(line.slice(Math.max(0, i - 6), i + 7)));
  // Alternating projections (ADMM): bend as little as possible, then back into the band.
  const K = 6e4, N = n + 1, D = Array.from({ length: N }, () => [0, 0, 0]); for (let i = 0; i < N; i++) D[i][0] = 1; for (let i = 0; i + 2 < N; i++) { const c = [1, -2, 1]; for (let q = 0; q < 3; q++) for (let r = q; r < 3; r++) D[i + q][r - q] += K * c[q] * c[r] }
  for (let i = 0; i < N; i++) for (let q = 1; q < 3 && i + q < N; q++) { const m = D[i][q] / D[i][0]; for (let r = q; r < 3; r++) D[i + q][r - q] -= m * D[i][r] }
  const solve = v => { v = v.slice(); for (let i = 0; i < N; i++) for (let q = 1; q < 3 && i + q < N; q++) v[i + q] -= D[i][q] / D[i][0] * v[i]; for (let i = N - 1; i >= 0; i--) { for (let q = 1; q < 3 && i + q < N; q++) v[i] -= D[i][q] * v[i + q]; v[i] /= D[i][0] } return v };
  let x = raw.slice(), z = raw.slice(), y = raw.map(() => 0); for (let k = 0; k < 4000; k++) { x = solve(z.map((v, i) => v - y[i])); z = x.map((v, i) => Math.max(raw[i] - .5, Math.min(raw[i] + .5, v + y[i]))); y = y.map((v, i) => v + x[i] - z[i]) }
  console.log(`${name}: ${L.toFixed(0)} m, ${x[0].toFixed(1)} to ${x[n].toFixed(1)} m, at most ${Math.max(...x.map((v, i) => Math.abs(v - raw[i]))).toFixed(2)} m from the survey, steepest ${(Math.max(...x.slice(1).map((v, i) => Math.abs(v - x[i]))) / L * n * 100).toFixed(2)} %`); return x.map(v => round(v, 2));
}
const paint = (L, w, letter, off, small) => {
  const arrows = off && { bar: off, arrows: Array.from({ length: Math.max(0, Math.floor((off - 40) / 60)) }, (_, i) => round(off - 45 - i * 60, 1)).filter(x => x > 5).reverse() }; if (small) return { ...arrows, stripes: [off + 5, 30, 4], digits: [off + 47, 9] };
  const d = letter ? 79 : 48, z = L > 2400 ? [[150, 3], [300, 3], [600, 2], [750, 1], [900, 1]] : [[150, 2], [300, 2], [600, 1]], far = L > 2400 ? 400 : 300;
  return { ...arrows, stripes: [round(off + 6, 1), 30, w >= 60 ? 8 : 6], ...(letter && { letter: [round(off + 48, 1), 18] }), digits: [round(off + d, 1), 18], aim: [round(off + far, 1), L > 2400 ? 60 : 45, 13.4, 9], zones: z.filter(q => Math.abs(q[0] - far) > 60).map(q => [round(off + q[0], 1), q[1]]) } };

const osm = await map(), target = src('airfields-es.json'), before = only.length ? read(target) : [], out = [], extra = []; fs.mkdirSync(path.join(dir, 'houses'), { recursive: true });
for (const f of FIELDS) {
  const [lat, lon] = middle(f), home = plane(lat, lon), near = p => Math.abs(p[0] - lat) < f.reach[0] && Math.abs(p[1] - lon) < f.reach[1], all = osm.filter(e => (e.lat || e.geometry || e.members) && near(mid(e))), mine = all.filter(e => e.tags?.aeroway);
  const houses = all.filter(e => e.tags?.building && !/roof|carport|^no$/.test(e.tags.building)).flatMap(rings); fs.writeFileSync(path.join(dir, 'houses', `${f.icao}.json`), JSON.stringify({ features: houses.map(r => ({ geometry: { coordinates: [r.map(q => q.map(p => [p[1], p[0]]))] } })) }));
  const spot = ([a, o, x, y, h]) => [...plane(a, o).from(x, y).map(v => round(v)), h];
  // The stands that only the photo shows go to aprons.mjs as lines like those of the map.
  if (f.seen) for (const s of f.seen.map(spot)) { const p = plane(s[0], s[1]), h = s[2] * Math.PI / 180, end = d => { const [la, lo] = p.from(Math.sin(h) * d, Math.cos(h) * d); return { lat: la, lon: lo } }; extra.push({ type: 'way', tags: { aeroway: 'parking_position' }, geometry: [end(-13), end(13.2)] }) }
  if (only.length && !only.includes(f.icao)) { out.push(before.find(a => a.icao === f.icao)); continue }
  const runways = []; for (const r of f.runways) {
    let [a, b] = r.ends; const q = plane(...a), [x, y] = q.to(...b), L0 = Math.hypot(x, y), go = d => q.from(x / L0 * d, y / L0 * d).map(v => round(v));
    if (r.cut) { const more = r.length - L0, share = r.cut[0] && r.cut[1] ? .5 : 0; b = go(L0 + more * (1 - share)); a = go(-more * share) }
    const L = apart(a, b), axis = plane(...a), [ex, ey] = axis.to(...b), along = p => { const [px, py] = axis.to(...p); return (px * ex + py * ey) / Math.hypot(ex, ey) }, marks = r.bar ? r.bar.map(m => plane(m[0], m[1]).from(m[2], m[3])) : r.thr ?? [null, null], d0 = marks[0] ? round(along(marks[0]), 0) : 0, d1 = marks[1] ? round(L - along(marks[1]), 0) : 0, letter = /[LRC]$/.test(r.names[0]), small = r.width < 30, m = small ? 66 : letter ? 109 : 78;
    runways.push({ names: r.names, ends: [a, b], width: r.width, surface: 'Asphalt', lights: small ? 'None' : 'Full', land_only: null, displaced: [d0, d1], papi: small ? [0, 0] : [3, 3], paint: { ends: [paint(L - d0 - d1, r.width, letter, d0, small), paint(L - d0 - d1, r.width, letter, d1, small)], centre: [d0 + m, 30, 60, round(L - d1 - m, 1)], edge: [r.width / 2 - 1.2, .9, d0, round(L - d1, 1)] }, profile: await profile(`${f.icao}-${r.names[0]}`, a, b, r.width) }) }
  const pavement = pave(f, home, mine, runways);
  const stands = choose(f, home, mine, houses, pavement);
  const fence = mine.filter(e => e.tags.aeroway === 'aerodrome' && e.tags.icao === f.icao).flatMap(rings).sort((a, b) => b[0].length - a[0].length)[0]?.[0] ?? [];
  const o = { icao: f.icao, name: f.name, lat, lon, elevation: round(Math.max(...runways.flatMap(r => r.profile)), 1), frequency: f.freq, about: f.about, runways, stands, windsocks: mine.filter(e => e.tags.aeroway === 'windsock').map(e => mid(e).map(v => round(v))), hangars: all.filter(e => e.tags?.aeroway === 'hangar' || e.tags?.building === 'hangar').map(e => mid(e).map(v => round(v, 6))), pavement, boundary: fence.slice(0, -1).map(p => p.map(v => round(v))) };
  out.push(o); console.log(`${o.icao}: ${stands.length} stands, ${o.windsocks.length} windsocks, ${o.hangars.length} hangars, ${pavement.length} paved areas with ${pavement.flat().length - pavement.length} holes and ${pavement.flat(2).length} points, boundary of ${o.boundary.length} points, ${houses.length} buildings`);
}
fs.writeFileSync(target, '[\n' + out.map(a => JSON.stringify(a)).join(',\n') + '\n]\n');
// For aprons.mjs: lines before the points that mark the same stand, else small aircraft would take the places of airliners; bridges only where the map has house, cab and door.
const parks = osm.filter(e => e.tags?.aeroway === 'parking_position'), lines = parks.filter(e => e.type === 'way'), lone = parks.filter(e => e.type === 'node' && !lines.some(l => l.geometry.some(g => apart([g.lat, g.lon], [e.lat, e.lon]) < 45)));
fs.writeFileSync(path.join(dir, 'aeroways.json'), JSON.stringify({ elements: [...osm.filter(e => e.tags?.aeroway && !/parking_position|navigationaid|jet_bridge/.test(e.tags.aeroway) && e.type !== 'relation'), ...lines, ...extra, ...lone] }));
fs.writeFileSync(path.join(dir, 'bridges.json'), JSON.stringify({ elements: osm.filter(e => e.tags?.aeroway === 'jet_bridge' && e.geometry?.length > 2) }));

/** Same keys and types as the French islands' files; lengths and heights as published; stands on pavement and clear of the runways. */
function check() {
  let bad = 0; const say = (ok, t) => { if (!ok) bad++; console.log(`${ok ? 'ok ' : 'BAD'} ${t}`) };
  // A type is a word, a list the set of what it holds, so that lists of any length agree.
  const kind = v => v === null ? 'null' : Array.isArray(v) ? `[${[...new Set(v.map(kind))].sort().join('|')}]` : typeof v === 'object' ? `{${Object.keys(v).map(k => k + ':' + kind(v[k])).join(',')}}` : Number.isFinite(v) ? 'number' : typeof v;
  const walk = (v, p, m) => { if (Array.isArray(v)) { if (!v.length) return m; v.forEach(q => walk(q, p + '[]', m)) } else if (v && typeof v === 'object') for (const k in v) walk(v[k], `${p}.${k}`, m); (m[p] ??= new Set()).add(Array.isArray(v) ? 'list' : v === null ? 'null' : typeof v === 'number' && !Number.isFinite(v) ? 'NaN' : typeof v); return m };
  for (const [mine, his] of [['airfields-es.json', ['airfields-isles.json', 'airfields-nl.json']], ['aprons-es.json', ['aprons-isles.json', 'aprons-nl.json']]]) { const a = read(src(mine)), b = read(src(his[0])), A = walk(a, '', {}), R = walk([...b, ...read(src(his[1]))], '', {}), odd = Object.keys(A).filter(k => !R[k] || [...A[k]].some(t => !R[k].has(t)));
    say(!odd.length, `${mine}: ${Object.keys(A).length} kinds of value, unknown or of another type: ${odd.join(' ') || 'none'}`);
    const keys = b.map(f => Object.keys(f).join()); say(a.every(f => keys.includes(Object.keys(f).filter(k => k !== 'bridges').join())), `${mine}: fields in the same order: ${Object.keys(a[0])}`); if (a[0].runways) say(a.every(f => f.runways.every(r => Object.keys(r).join() === Object.keys(b[0].runways[0]).join() && kind(r.paint.centre) === '[number]' && r.paint.centre.length === 4 && r.paint.edge.length === 4)), 'runways: keys in the same order'); }
  const fields = read(src('airfields-es.json')), aprons = read(src('aprons-es.json'));
  for (const F of FIELDS) { const f = fields.find(a => a.icao === F.icao), p = aprons.find(a => a.icao === F.icao); if (!f || !p) { say(false, `${F.icao} is missing`); continue }
    F.runways.forEach((r, i) => { const q = f.runways[i], L = apart(...q.ends), n = q.profile.length - 1, h = [0, 1].map(e => q.profile[Math.round((e ? L - q.displaced[1] : q.displaced[0]) / L * n)]), H = r.feet.map(v => v * .3048);
      say(Math.abs(L - r.length) < 8, `${F.icao} ${q.names.join('/')}: ${L.toFixed(1)} m, published ${r.length}`); say(q.displaced.every((d, e) => Math.abs(d - r.shift[e]) < 6), `${F.icao} ${q.names.join('/')}: thresholds ${q.displaced} m in, published ${r.shift}`);
      h.forEach((v, e) => say(Math.abs(v - H[e]) < 1.5, `${F.icao} threshold ${q.names[e]}: ${v.toFixed(1)} m, published ${H[e].toFixed(1)}`)); say(Math.abs(n * 5 - L) < 5, `${F.icao} ${q.names[0]}: a height every ${(L / n).toFixed(2)} m`) });
    const strip = s => f.runways.some(r => { const q = plane(...r.ends[0]), [x, y] = q.to(...r.ends[1]), L = Math.hypot(x, y), [a, b] = q.to(s[0], s[1]), t = (a * x + b * y) / L, o = Math.abs(a * y - b * x) / L; return t > -60 && t < L + 60 && o < r.width / 2 + 20 });
    say(f.stands.every(s => on(f.pavement, s) && !strip(s)), `${F.icao}: ${f.stands.length} stands, all on pavement and off the runways`); say(p.spots.every(s => on(f.pavement, s) && !strip(s)), `${F.icao}: ${p.spots.length} places for parked aircraft, all on pavement`); let least = 1e9; f.stands.forEach((s, i) => f.stands.slice(i + 1).forEach(t => least = Math.min(least, apart(s, t)))); console.log(`    nearest two stands ${least.toFixed(0)} m apart; ${p.lines.length} lines, ${p.holds.length} holding points, ${p.bridges?.length ?? 0} bridges, ${f.about.split(/\. /).length} sentences`); }
  console.log(bad ? `${bad} BAD` : 'all good'); process.exitCode = bad ? 1 : 0;
}
