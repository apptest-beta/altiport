// Fetches the ground around every airfield, and what the pictures of `look` and the tour need, into the same cache the program uses: node scripts/prefetch.mjs
import fs from 'node:fs'; import path from 'node:path';
/** Where the challenges and tours begin, and the way from there. The runway's name gives its direction well enough. */
function deeds() {
  const src = fs.readFileSync(path.resolve(import.meta.dirname, '../crates/ui/src/deeds.rs'), 'utf8'), fields = JSON.parse(fs.readFileSync(path.resolve(import.meta.dirname, '../crates/world/src/airfields.json'), 'utf8')), rad = Math.PI / 180, all = [];
  const from = (la, lo, to, nm) => [la + nm / 60 * Math.cos(to * rad), lo + nm / 60 * Math.sin(to * rad) / Math.cos(la * rad)];
  for (const [, id, end, nm] of src.matchAll(/From::Final\("(\w+)", "(\d+)", ([\d.]+)\)/g)) { const a = fields.find(a => (a.icao ?? a.id) === id); if (!a) { if (id.startsWith('EH')) continue; throw Error('no ' + id) } for (let d = +nm; d > 0.5; d -= 1) all.push(from(a.lat, a.lon, end * 10 + 180, d)) }
  for (const [, la, lo, , to] of src.matchAll(/From::Air\(([\d.]+), ([\d.]+), ([\d_.]+), ([\d.]+)\)/g)) for (let d = 0; d < 4; d++) all.push(from(+la, +lo, +to, d));
  return all;
}
const cache = path.resolve(import.meta.dirname, '../data/cache'), HALF = 20037508.342789244, C = 64, N = 65;
const views = [[45.945, 6.80, 3300], [45.412, 6.648, 2350], [45.80, 6.23, 1900], [45.3990, 6.6372, 1990], [45.905, 6.78], [45.83, 6.21],
  ...JSON.parse(fs.readFileSync(path.resolve(import.meta.dirname, "../crates/world/src/airfields.json"), "utf8")).map(a => [a.lat, a.lon]), ...deeds()], REACH = 1.5 + 0.7;
const jobs = new Map(), add = (f, u) => { if (!fs.existsSync(path.join(cache, f))) jobs.set(f, u) };
const units = (la, lo, z) => { const n = 2 ** z; return [(lo + 180) / 360 * n, (1 - Math.asinh(Math.tan(la * Math.PI / 180)) / Math.PI) / 2 * n] };
const photo = (z, x, y) => add(`photo/${z}/${x}/${y}.jpg`, `https://data.geopf.fr/wmts?SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=ORTHOIMAGERY.ORTHOPHOTOS&STYLE=normal&FORMAT=image/jpeg&TILEMATRIXSET=PM&TILEMATRIX=${z}&TILEROW=${y}&TILECOL=${x}`);
function tile(z, x, y) {
  for (let i = 0; i < 4; i++) photo(z + 1, x * 2 + (i & 1), y * 2 + (i >> 1));
  if (z < 12) return add(`terrarium/${z}/${x}/${y}.png`, `https://s3.amazonaws.com/elevation-tiles-prod/terrarium/${z}/${x}/${y}.png`);
  const w = 2 * HALF / 2 ** z, c = w / C / 2, X = -HALF + x * w, Y = HALF - y * w;
  add(`survey/${z}/${x}/${y}.bil`, `https://data.geopf.fr/wms-r/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&STYLES=&CRS=EPSG:3857&LAYERS=ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES&FORMAT=image/x-bil;bits=32&WIDTH=${N}&HEIGHT=${N}&BBOX=${X - c},${Y - w - c},${X + w + c},${Y + c}`);
}
const [ax, ay] = units(46.0, 5.85, 10).map(Math.floor), [bx, by] = units(45.35, 7.05, 10).map(Math.floor);
for (let x = ax - 2; x <= bx + 2; x++) for (let y = ay - 2; y <= by + 2; y++) tile(10, x, y);
for (const [la, lo] of views) for (let z = 11; z <= 16; z++) { const [x, y] = units(la, lo, z).map(v => v / 2), r = REACH; for (let i = Math.floor(x - r); i <= x + r; i++) for (let j = Math.floor(y - r); j <= y + r; j++) if (Math.hypot(i + .5 - x, j + .5 - y) < r) for (let k = 0; k < 4; k++) tile(z, i * 2 + (k & 1), j * 2 + (k >> 1)); }
const list = [...jobs]; let done = 0, bytes = 0; const bad = {}, total = list.length; console.log(total, 'tiles to fetch');
await Promise.all(Array.from({ length: 8 }, async () => { while (list.length) { const [f, u] = list.shift(); let ok = false;
  for (let t = 0; t < 3 && !ok; t++) try { const r = await fetch(u, { signal: AbortSignal.timeout(20000) }); if (!r.ok) { if (r.status < 500 && r.status !== 429) { bad[r.status] = (bad[r.status] ?? 0) + 1; break } throw 0 } const b = Buffer.from(await r.arrayBuffer()), p = path.join(cache, f); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p + '.tmp', b); fs.renameSync(p + '.tmp', p); bytes += b.length; ok = true } catch { await new Promise(r => setTimeout(r, 1000 * (t + 1))) }
  if (!ok) bad.failed = (bad.failed ?? 0) + 1; if (++done % 500 === 0) console.log(done, 'of', total, (bytes / 1e6).toFixed(0), 'MB') } }));
console.log('done', total, (bytes / 1e6).toFixed(0), 'MB', JSON.stringify(bad));
