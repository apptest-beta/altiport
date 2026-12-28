// Fetches what OpenStreetMap (ODbL) knows of Europe's large airports: runways, taxiways, stands, holding points, boarding bridges, pavement and buildings.
//   node crates/world/tools/europe-fetch.mjs <folder> [codes of the only airports to fetch]
// One airport at a time and never twice; it stops before the folder grows past LIMIT.
import fs from 'node:fs'; import path from 'node:path';
const [dir, ...only] = process.argv.slice(2), LIMIT = 150e6; fs.mkdirSync(dir, { recursive: true });
export const CODES = `EDDF EDDM EDDB EDDH EDDL EDDK EDDS EDDP EDDN EDDV LOWW LOWI LOWS LOWG LOWK LIRF LIMC LIML LIPZ LIPE LIRN LICC LICJ LIMF LIEO EBBR EBCI EBAW EBOS EGLL EGKK EGSS EGCC EGPH EGPF EGBB EGGW EIDW EICK EINN
 EKCH ESSA ESGG ENGM ENBR ENTC EFHK EFRO BIKF LEMD LEBL LEMG LEAL LEZL LPPT LPPR LPFR LPMA GCTS GCLP EPWA EPKK LKPR LZIB LHBP LROP LBSF LJLJ LDZA LDDU LDSP LYBE EETN EVRA EYVI UKBB LGAV LGTS LGSR LGKR LCLK LMML LATI LYTV`.split(/\s+/);
const wait = s => new Promise(r => setTimeout(r, s * 1e3)), HOSTS = ['https://overpass-api.de/api/interpreter', 'https://overpass.private.coffee/api/interpreter'];
async function ask(q) { for (let go = 0; go < 8; go++) { try { const r = await fetch(HOSTS[go % 2], { method: 'POST', headers: { 'user-agent': 'flight-sim/0.1' }, body: new URLSearchParams({ data: q }), signal: AbortSignal.timeout(120e3) }), t = r.ok ? await r.text() : ''; if (r.ok) { const j = JSON.parse(t); if (!j.remark) return j; console.log('  remark', j.remark.slice(0, 120)) } else console.log('  ', r.status) } catch (e) { console.log('  ', e.message) } await wait(6 + 6 * go) } throw Error('no answer') }
const at = path.join(dir, 'where.json'); let where = fs.existsSync(at) ? JSON.parse(fs.readFileSync(at)) : {};
const lost = CODES.filter(c => !where[c]); if (lost.length) { const j = await ask(`[out:json][timeout:110];nwr["aeroway"="aerodrome"]["icao"~"^(${lost.join('|')})$"];out tags bb;`); for (const e of j.elements) if (e.bounds) where[e.tags.icao] = { name: e.tags['name:en'] ?? e.tags.name, b: e.bounds }; fs.writeFileSync(at, JSON.stringify(where, null, 1)) }
console.log('found', Object.keys(where).length, 'of', CODES.length, '| not found:', CODES.filter(c => !where[c]).join(' ') || 'none');
const size = () => fs.readdirSync(dir).reduce((s, f) => s + fs.statSync(path.join(dir, f)).size, 0);
for (const c of only.length ? only : CODES) { const w = where[c], f = path.join(dir, `${c}.json`); if (!w || fs.existsSync(f)) continue; if (size() > LIMIT) { console.log('LIMIT reached, stopped before', c); break }
  const p = .002, b = [w.b.minlat - p, w.b.minlon - p * 1.5, w.b.maxlat + p, w.b.maxlon + p * 1.5].map(v => v.toFixed(5)).join(',');
  try { const j = await ask(`[out:json][timeout:110];nwr["aeroway"](${b})->.a;nwr["area:aeroway"](${b})->.s;nwr["aeroway"~"^(apron|terminal|hangar|parking_position|gate|tower|control_tower)$"](${b})->.n;(way["building"](around.n:70)(${b});relation["building"](around.n:70)(${b}););(._;.a;.s;);out body geom qt;`), n = k => j.elements.filter(e => e.tags?.aeroway === k).length;
    if (!n('runway')) { console.log(c, 'has no runway, not kept'); continue } fs.writeFileSync(f + '.part', JSON.stringify(j)); fs.renameSync(f + '.part', f);
    console.log(c, w.name, '|', n('runway'), 'runways,', n('taxiway') + n('taxilane'), 'taxiways,', n('parking_position'), 'stands,', n('jet_bridge'), 'bridges,', j.elements.filter(e => e.tags?.building).length, 'buildings,', (fs.statSync(f).size / 1e6).toFixed(1), 'MB') } catch (e) { console.log(c, 'failed:', e.message) } await wait(2) }
console.log('total', (size() / 1e6).toFixed(1), 'MB,', fs.readdirSync(dir).filter(f => /^[A-Z]{4}\.json$/.test(f)).length, 'airports');
