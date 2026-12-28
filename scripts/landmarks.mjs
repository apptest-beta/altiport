// Lists the hand-made models that stand in the Dutch landscape, from assets-src/scenery/nl/places.json: windmills, wind turbines, buoys, ships at anchor,
// lighthouses, and every building that no airport already has. Written to assets/scenery/landmarks-nl.json as [file, latitude, longitude, heading, height above sea or null].
import fs from 'node:fs'; import path from 'node:path';
const root = path.resolve(import.meta.dirname, '..'), at = p => path.join(root, p), places = JSON.parse(fs.readFileSync(at('assets-src/scenery/nl/places.json'))), fields = JSON.parse(fs.readFileSync(at('crates/world/src/airfields-nl.json')));
const [S, W, N, E] = [51.75, 3.95, 52.8, 5.8], built = new Set(fields.flatMap(f => f.models.map(m => m[0]))), out = [], n = {}, left = {};
for (const p of places) {
  if (p.lat < S || p.lat > N || p.lon < W || p.lon > E) continue; const name = path.basename(p.file).replace(/\.(ac|xml)$/, ''); let to = null;
  if (p.own) { if (built.has(name) || /KLM|VisualCircuit|trafficsign|reclame/.test(name)) continue; to = `buildings/${name}` } else if (/^(Molen_|Wipwatermolen|V126|Siemens|Enercon|windturbine$|Buoy-|GreenBuoy|RedBuoy|left_bank|right_bank|contaiship1|CruiseShip|River_Amb|Lighthouse|ContainerBruecke|EHAM_)/.test(name)) to = `land/${name}`;
  if (!to || !fs.existsSync(at(`assets/scenery/${to}.bin`))) { left[name] = (left[name] ?? 0) + 1; continue }
  // The files count headings the other way round.
  out.push([to, +p.lat.toFixed(6), +p.lon.toFixed(6), +((360 - p.turn) % 360).toFixed(1), name.startsWith('V126') ? p.z : null]); const k = to.split('_')[0]; n[k] = (n[k] ?? 0) + 1;
}
fs.writeFileSync(at('assets/scenery/landmarks-nl.json'), '[\n' + out.map(a => JSON.stringify(a)).join(',\n') + '\n]\n'); console.log(out.length, n); console.log('left out:', Object.entries(left).sort((a, b) => b[1] - a[1]).slice(0, 14).map(e => e.join(' ')).join(', '));
