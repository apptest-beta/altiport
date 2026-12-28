// Draws the sheets of the chart in the menus and on the pilot's knee: relief.png, cover.png, lines.png and places.json in assets/ui, or a folder of it.
//   node crates/ui/tools/chart.mjs <work folder> <sheet, one of SHEETS> [fetch]
// The work folder holds rivers.json, roads.json and names.json from OpenStreetMap (Overpass, "out geom"), fetched if they are missing, and keeps the downloads.
// "fetch" stops after OpenStreetMap, so that only this part waits for its turn: node scripts/turn.mjs osm node crates/ui/tools/chart.mjs <work folder> <sheet> fetch
// Every pixel is 1/64 of a zoom 13 map tile, about 53 m, or 1/per of one. The overviews of the whole map have pixels eight times as wide or more, and rivers, borders and cities from Natural Earth.
import fs from 'node:fs'; import path from 'node:path'; import zlib from 'node:zlib'; import { decode, encode } from './png.mjs';
// zoom: of the height tiles; per: pixels along a zoom 13 tile, if not those of the heights; snap: the sheet ends on multiples of so many tiles; tops: peaks and passes too; isles: names of inhabited islands too.
const SHEETS = { alps: { to: '.', area: [45.35, 4.92, 46.0, 7.05], towns: 310 }, nl: { to: 'nl', area: [51.82, 4.05, 52.72, 5.68], towns: 390 }, corsica: { to: 'corsica', area: [41.33, 8.50, 43.05, 9.62], towns: 270 }, whole: { to: 'whole', area: [41.2, -5.4, 53.7, 10.6], zoom: 8, whole: true },
  brittany: { to: 'brittany', area: [47.2, -5.2, 48.7, -2.6], towns: 330, zoom: 10, snap: 1, isles: true }, riviera: { to: 'riviera', area: [43.05, 6.35, 43.9, 7.6], towns: 330, snap: 1, tops: true }, ch: { to: 'ch', area: [45.95, 5.9, 47.7, 8.9], towns: 370, zoom: 10, snap: 1, tops: true, own: true },
  be: { to: 'be', area: [49.4, 2.5, 51.55, 6.55], towns: 400, zoom: 10, snap: 1, own: true }, rhine: { to: 'rhine', area: [49.85, 6.5, 51.45, 8.9], towns: 410, zoom: 10, snap: 1, own: true }, balearics: { to: 'balearics', area: [38.55, 1.1, 40.15, 4.4], towns: 330, zoom: 10, snap: 1, isles: true, own: true },
  // The overview grown south to the Balearics and beyond; it would take the place of `whole`.
  wide: { to: 'wide', area: [38.4, -5.4, 53.7, 10.6], zoom: 8, per: 6, snap: 16, whole: true },
  // All of Europe, from the Algarve to beyond Kyiv and from Crete to Trondheim, coarser still; `wide` lies on top of it.
  europe: { to: 'europe', area: [34, -12.5, 64, 33], zoom: 7, per: 3, snap: 32, whole: true } };
const work = process.argv[2], name = process.argv[3], sheet = SHEETS[name], whole = !!sheet.whole, to = path.resolve(import.meta.dirname, '../../../assets/ui', sheet.to), UA = { 'User-Agent': 'flight-sim/0.1' };
const HZ = sheet.zoom ?? 11, SPAN = 2 ** (13 - HZ), FINE = 256 / SPAN, PER = sheet.per ?? FINE, SNAP = sheet.snap ?? SPAN;
const [south, west, north, east] = sheet.area, N = 2 ** 13; fs.mkdirSync(to, { recursive: true });
const tx = lon => (lon + 180) / 360 * N, ty = lat => (1 - Math.asinh(Math.tan(lat * Math.PI / 180)) / Math.PI) / 2 * N;
const lonOf = x => x / N * 360 - 180, latOf = y => Math.atan(Math.sinh(Math.PI * (1 - 2 * y / N))) * 180 / Math.PI;
// Whole height tiles, which are 256 pixels wide, or cut closer: always a multiple of 32 pixels, which can be halved five times.
const x0 = Math.floor(tx(west) / SNAP) * SNAP, y0 = Math.floor(ty(north) / SNAP) * SNAP, x1 = Math.ceil(tx(east) / SNAP) * SNAP, y1 = Math.ceil(ty(south) / SNAP) * SNAP;
const W = (x1 - x0) * PER, H = (y1 - y0) * PER; console.log({ x0, y0, W, H });

async function kept(name, get) { const f = path.join(work, name); if (!fs.existsSync(f)) { const b = Buffer.from(await get()); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, b) } return fs.readFileSync(f) }
async function bytes(url, range) { const r = await fetch(url, { headers: range ? { ...UA, Range: `bytes=${range[0]}-${range[0] + range[1] - 1}` } : UA }); if (!r.ok) throw new Error(`${r.status} ${url}`); return r.arrayBuffer() }

const box = `(${south},${west},${north},${east})`, wait = s => new Promise(r => setTimeout(r, s * 1000));
const names = ['node["place"~"^(city|town|village)$"]', ...(sheet.tops ? ['node["natural"="peak"]["name"]["ele"]["wikipedia"]', 'node["mountain_pass"="yes"]["name"]["ele"]["wikipedia"]'] : []), ...(sheet.isles ? ['nwr["place"="island"]["name"]["population"]'] : [])];
if (!whole) for (const [f, q] of [['rivers.json', `way["waterway"~"^(river|canal)$"]["name"]${box};out tags geom qt;`], ['roads.json', `way["highway"~"^(motorway|trunk|primary)$"]${box};out tags geom qt;`], ['names.json', `(${names.map(n => n + box + ';').join('')});out tags center qt;`]]) await kept(f, async () => {
  for (let i = 0; ; i++) {
    let why; try {
      const r = await fetch('https://overpass-api.de/api/interpreter', { method: 'POST', headers: UA, body: new URLSearchParams({ data: `[out:json][timeout:170];${q}` }) }); why = r.status;
      if (r.ok) { const b = Buffer.from(await r.arrayBuffer()), j = JSON.parse(b); if (!j.remark && j.elements.length) return b; why = j.remark ?? 'nothing found' }
    } catch (e) { why = String(e) }
    if (i === 5) throw Error(`${f}: ${why}`); console.log(f, why, 'again in a while'); await wait(30 + i * 30);
  }
});
if (process.argv[4] === 'fetch') process.exit();

// Heights.
const FW = (x1 - x0) * FINE, FH = (y1 - y0) * FINE; let height = new Float32Array(FW * FH);
for (let y = Math.floor(y0 / SPAN); y < y1 / SPAN; y++) for (let x = Math.floor(x0 / SPAN); x < x1 / SPAN; x++) {
  const p = decode(await kept(`terrarium/${x}-${y}.png`, () => bytes(`https://s3.amazonaws.com/elevation-tiles-prod/terrarium/${HZ}/${x}/${y}.png`))), l = (x * SPAN - x0) * FINE, t = (y * SPAN - y0) * FINE;
  for (let j = Math.max(0, -t); j < Math.min(256, FH - t); j++) for (let i = Math.max(0, -l); i < Math.min(256, FW - l); i++) { const s = (j * 256 + i) * p.c; height[(t + j) * FW + l + i] = p.data[s] * 256 + p.data[s + 1] + p.data[s + 2] / 256 - 32768 }
}
// Coarser pixels than those of the heights take the mean of what they cover.
function shrink(a, w, h, W, H) {
  const parts = (n, N) => Array.from({ length: N }, (_, i) => { const f = i * n / N, t = (i + 1) * n / N, out = []; for (let k = Math.floor(f); k < t - 1e-9; k++) out.push([k, (Math.min(k + 1, t) - Math.max(k, f)) * N / n]); return out });
  const xs = parts(w, W), ys = parts(h, H), out = new Float32Array(W * H);
  for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) { let v = 0; for (const [y, q] of ys[j]) for (const [x, p] of xs[i]) v += a[y * w + x] * p * q; out[j * W + i] = v }
  return out;
}
if (PER !== FINE) { for (let i = 0; i < height.length; i++) height[i] = Math.max(0, height[i]); height = shrink(height, FW, FH, W, H) }
const relief = Buffer.alloc(W * H * 3);
for (let i = 0; i < W * H; i++) { const v = Math.max(0, Math.round(height[i] * 10)); relief[i * 3] = v >> 8; relief[i * 3 + 1] = v & 255 }
fs.writeFileSync(path.join(to, 'relief.png'), encode(W, H, 3, relief));

// Land cover, from the overviews of ESA WorldCover with 40 m pixels, or 270 m for the whole map. Its files are three degrees wide.
const SIDE = whole ? 1125 : 9000, CELL = 3 / SIDE, WIDE = Math.ceil(SIDE / 1024), tiles = new Map(), files = new Map();
const deg = (v, a, b, n) => (v < 0 ? b : a) + String(Math.abs(v)).padStart(n, '0');
async function file(la, lo) {
  const url = `https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_${deg(la, 'N', 'S', 2)}${deg(lo, 'E', 'W', 3)}_Map.tif`, id = `${la}_${lo}`;
  // Where there is only sea, there is no file.
  let head; try { head = await kept(`cover/${id}-head`, () => bytes(url, [0, 65536])) } catch (e) { if (!/^40[34]/.test(e.message)) throw e; return null }
  for (let o = head.readUInt32LE(4); o; o = head.readUInt32LE(o + 2 + head.readUInt16LE(o) * 12)) {
    const t = {}; for (let i = 0; i < head.readUInt16LE(o); i++) { const p = o + 2 + i * 12; t[head.readUInt16LE(p)] = head.readUInt16LE(p + 2) === 3 ? head.readUInt16LE(p + 8) : head.readUInt32LE(p + 8) }
    if (t[256] === SIDE) return { url, id, head, at: t };
  }
  throw new Error('no such overview in ' + url);
}
async function block(la, lo, cx, cy) {
  const k = `${la}_${lo}`; if (!files.has(k)) files.set(k, await file(la, lo)); const f = files.get(k); if (!f) return null;
  const i = cy * WIDE + cx; return zlib.inflateSync(await kept(`cover/${k}-${SIDE}-${cx}-${cy}`, () => bytes(f.url, [f.head.readUInt32LE(f.at[324] + i * 4), f.head.readUInt32LE(f.at[325] + i * 4)])));
}
const share = { 10: new Float32Array(W * H), 50: new Float32Array(W * H), 70: new Float32Array(W * H), 80: new Float32Array(W * H) };
for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) for (let s = 0; s < 4; s++) {
  const lon = lonOf(x0 + (i + 0.25 + (s & 1) * 0.5) / PER), lat = latOf(y0 + (j + 0.25 + (s >> 1) * 0.5) / PER), lo = Math.floor(lon / 3) * 3, la = Math.floor(lat / 3) * 3;
  const u = Math.min(SIDE - 1, Math.floor((lon - lo) / CELL)), v = Math.min(SIDE - 1, Math.floor((la + 3 - lat) / CELL)), k = (((la + 90) * 1000 + lo + 180) * 16 + (u >> 10)) * 16 + (v >> 10);
  let t = tiles.get(k); if (t === undefined) { t = await block(la, lo, u >> 10, v >> 10); tiles.set(k, t) } const c = share[t && t[(v & 1023) * 1024 + (u & 1023)] || 80];
  if (c) c[j * W + i] += 0.25;
}
function blur(a, r) {
  const k = Array.from({ length: r * 2 + 1 }, (_, i) => Math.exp(-((i - r) ** 2) / (r * r / 2))), sum = k.reduce((x, y) => x + y);
  for (const [n, m, step, line] of [[W, H, 1, W], [H, W, W, 1]]) { const t = new Float32Array(n); for (let j = 0; j < m; j++) { for (let i = 0; i < n; i++) { let v = 0; for (let q = -r; q <= r; q++) v += k[q + r] * a[j * line + Math.min(n - 1, Math.max(0, i + q)) * step]; t[i] = v / sum } for (let i = 0; i < n; i++) a[j * line + i * step] = t[i] } }
  return a;
}
const soft = whole ? 1 : 2;
// Glaciers and lakes: small specks go first, and what is left is a soft edge that the shader cuts sharp at one half.
const [forest, built, ice, water] = [blur(share[10], 1), blur(share[50], soft), blur(share[70], soft), blur(share[80], soft)];
const cover = Buffer.alloc(W * H * 4); for (let i = 0; i < W * H; i++) [forest, built, ice, water].forEach((a, c) => { cover[i * 4 + c] = Math.round(a[i] * 255) });
fs.writeFileSync(path.join(to, 'cover.png'), encode(W, H, 4, cover));

// Rivers and roads as the distance to the nearest one: 40 steps a pixel, so lines stay smooth however far one zooms in.
const read = f => JSON.parse(fs.readFileSync(path.join(work, f), 'utf8')).elements, REACH = 6;
function distances(ways) {
  const out = new Uint8Array(W * H).fill(255);
  for (const w of ways) for (let n = 1; n < w.geometry.length; n++) {
    const [a, b] = [w.geometry[n - 1], w.geometry[n]].map(p => [(tx(p.lon) - x0) * PER - 0.5, (ty(p.lat) - y0) * PER - 0.5]), d = [b[0] - a[0], b[1] - a[1]], l = d[0] ** 2 + d[1] ** 2 || 1e-9;
    for (let y = Math.max(0, Math.floor(Math.min(a[1], b[1]) - REACH)); y <= Math.min(H - 1, Math.max(a[1], b[1]) + REACH); y++) for (let x = Math.max(0, Math.floor(Math.min(a[0], b[0]) - REACH)); x <= Math.min(W - 1, Math.max(a[0], b[0]) + REACH); x++) {
      const t = Math.min(1, Math.max(0, ((x - a[0]) * d[0] + (y - a[1]) * d[1]) / l)), v = Math.round(Math.hypot(x - a[0] - t * d[0], y - a[1] - t * d[1]) * 40); if (v < out[y * W + x]) out[y * W + x] = v;
    }
  }
  return out;
}
const earth = f => JSON.parse(fs.readFileSync(path.join(work, f + '.json'), 'utf8')).features, ways = (all, keep) => all.filter(f => f.geometry && keep(f.properties)).flatMap(f => f.geometry.type === 'LineString' ? [f.geometry.coordinates] : f.geometry.coordinates).map(c => ({ geometry: c.map(([lon, lat]) => ({ lon, lat })) })).filter(w => w.geometry.some(p => p.lat > south - 1 && p.lat < north + 1 && p.lon > west - 1 && p.lon < east + 1));
const roads = whole ? [] : read('roads.json'), big = r => /motorway|trunk/.test(r.tags.highway);
const sets = (whole ? [ways([...earth('ne_10m_rivers_lake_centerlines'), ...earth('ne_10m_rivers_europe')], p => (p.scalerank ?? 9) <= 9), [], ways(earth('ne_10m_admin_0_boundary_lines_land'), () => true)] : [read('rivers.json').filter(r => !r.tags.tunnel), roads.filter(big), roads.filter(r => !big(r))]).map(distances);
const lines = Buffer.alloc(W * H * 3); for (let i = 0; i < W * H; i++) for (let c = 0; c < 3; c++) lines[i * 3 + c] = sets[c][i];
fs.writeFileSync(path.join(to, 'lines.png'), encode(W, H, 3, lines));

// Names, the most important first.
const inside = e => e.lat > south && e.lat < north && e.lon > west && e.lon < east;
const cities = () => earth('ne_10m_populated_places_simple').map(f => ({ name: f.properties.name, kind: 'town', lat: +f.geometry.coordinates[1].toFixed(5), lon: +f.geometry.coordinates[0].toFixed(5), ele: null, rank: Math.log10(f.properties.pop_max + 1) * 100 })).filter(inside);
const places = (whole ? cities() : read('names.json').map(e => ({ ...e, ...e.center })).filter(inside).map(e => {
  const t = e.tags, kind = t.place ? 'town' : t.natural === 'peak' ? 'peak' : 'pass', ele = parseFloat(t.ele) || null, people = parseInt(t.population) || 0;
  return { name: (name === 'nl' || sheet.own ? null : t['name:fr']) ?? t.name, kind, lat: +e.lat.toFixed(5), lon: +e.lon.toFixed(5), ele, rank: kind === 'town' ? Math.log10(people + 1) * 100 + (t.place === 'island' ? 150 : 0) : kind === 'peak' ? ele / 10 : ele / 14 };
}).filter(p => p.name && p.rank > (p.kind === 'town' ? sheet.towns : 120))).sort((a, b) => b.rank - a.rank)
  // An island and its village of the same name.
  .filter((p, i, all) => !sheet.isles || !all.slice(0, i).some(q => q.name === p.name && Math.hypot(q.lat - p.lat, q.lon - p.lon) < 0.2))
  // The lesser tops of one mountain only crowd its name out.
  .filter((p, i, all) => p.kind !== 'peak' || !all.slice(0, i).some(q => q.kind === 'peak' && Math.hypot((q.lat - p.lat) * 111, (q.lon - p.lon) * 78) < 2.5)).map(({ rank, ...p }) => p);
fs.writeFileSync(path.join(to, 'places.json'), JSON.stringify({ x0, y0, width: W, height: H, per: PER, places }, null, 0).replaceAll('},{', '},\n{'));
console.log(places.length, 'names;', places.slice(0, 12).map(p => p.name).join(', '));
