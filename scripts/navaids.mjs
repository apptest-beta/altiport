// Adds radio stations and landing beams for every airfield of the map that is not covered yet, from FlightGear's nav.dat (GPL-2).
//   node scripts/navaids.mjs
import fs from 'node:fs'; import zlib from 'node:zlib';
const FILE = 'assets/avionics/navaids.txt', MARK = '# Added by scripts/navaids.mjs for the rest of the map.';
const old = fs.readFileSync(FILE, 'utf8').split(MARK)[0].trimEnd(); const have = old.split('\n').filter(l => l && !l.startsWith('#')).map(l => l.split(' '));
const D = Math.PI / 180, R = 6371008.8;
const go = (a, b) => { const [p, q, l] = [a[0] * D, b[0] * D, (b[1] - a[1]) * D]; const h = Math.sin((q - p) / 2) ** 2 + Math.cos(p) * Math.cos(q) * Math.sin(l / 2) ** 2; return [2 * R * Math.asin(Math.sqrt(h)), (Math.atan2(Math.sin(l) * Math.cos(q), Math.cos(p) * Math.sin(q) - Math.sin(p) * Math.cos(q) * Math.cos(l)) / D + 360) % 360] };
const turn = (a, b) => ((a - b + 540) % 360 + 360) % 360 - 180;
const fields = fs.readdirSync('crates/world/src').filter(f => /^airfields.*\.json$/.test(f)).flatMap(f => JSON.parse(fs.readFileSync('crates/world/src/' + f, 'utf8')));
const all = zlib.gunzipSync(fs.readFileSync('assets-src/fgdata/Navaids/nav.dat.gz')).toString('utf8').split('\n').map(l => l.trim().split(/\s+/)).filter(w => +w[0] >= 2 && w.length > 8);
const out = [], near = (lat, lon, m) => fields.some(a => go([a.lat, a.lon], [lat, lon])[0] < m);
const known = (kinds, lat, lon) => have.some(h => kinds.includes(h[0]) && go([+h[3], +h[4]], [lat, lon])[0] < 1500);
let beams = 0, lost = [];
for (const w of all) {
  const [kind, lat, lon, ele, freq, range, extra, ident] = [+w[0], +w[1], +w[2], +w[3], +w[4], +w[5], +w[6], w[7]];
  if (kind === 4 || kind === 5) {
    const a = fields.find(f => f.icao === w[8]); if (!a || known(['LOC'], lat, lon)) continue;
    // The beam belongs to the runway end one lands on along it; the names have changed with the magnetic pole since, the concrete has not.
    let best = null; for (const r of a.runways) for (const e of [0, 1]) { const at = r.ends[e], far = r.ends[1 - e]; const way = go(at, far)[1]; const [d, b] = go(at, [lat, lon]); const side = Math.abs(d * Math.sin(turn(b, way) * D)); if (Math.abs(turn(way, extra)) < 6 && side < 90 && (!best || side < best.side)) best = { side, name: r.names[e], at, d } }
    if (!best) { lost.push(`${w[8]} ${w[9]}`); continue }
    const course = (go([lat, lon], best.at)[1] + 180) % 360, width = Math.min(6, 2 * Math.atan(105 / best.d) / D); beams++;
    out.push(`LOC ${ident} ${(freq / 100).toFixed(2)} ${lat} ${lon} ${ele} ${range} ${course.toFixed(3)} ${width.toFixed(3)} ${a.icao} ${best.name}`);
    const g = all.find(x => +x[0] === 6 && x[8] === w[8] && +x[4] === freq && x[9] === w[9]); if (g) out.push(`GS ${ident} ${(freq / 100).toFixed(2)} ${g[1]} ${g[2]} ${g[3]} ${g[5]} ${course.toFixed(3)} ${(Math.floor(+g[6] / 1000) / 100).toFixed(2)} ${a.icao} ${best.name}`);
    const d = all.find(x => +x[0] === 12 && x[8] === w[8] && +x[4] === freq && x[7] === ident); if (d) out.push(`DME ${ident} ${(freq / 100).toFixed(2)} ${d[1]} ${d[2]} ${d[3]} ${d[5]} ${d[6]} 0 ${a.icao} ${best.name}`);
  } else if ([2, 3].includes(kind) && near(lat, lon, 185000) && !known(kind === 2 ? ['NDB'] : ['VOR'], lat, lon)) {
    const name = w.slice(8).join(' ').replace(/ (NDB|VOR|VOR-DME|VORTAC|DME)$/, ''); out.push(`${kind === 2 ? 'NDB' : 'VOR'} ${ident} ${kind === 2 ? freq : (freq / 100).toFixed(2)} ${lat} ${lon} ${ele} ${range} ${kind === 3 ? extra : 0} 0 ${name}`);
  } else if (kind === 12 && !/DME-ILS$/.test(w.at(-1)) && near(lat, lon, 185000) && !known(['DME'], lat, lon)) out.push(`DME ${ident} ${(freq / 100).toFixed(2)} ${lat} ${lon} ${ele} ${range} ${extra} 0 ${w.slice(8).join(' ').replace(/ (VOR-DME|VORTAC|DME|VOR)$/, '')}`);
}
for (const a of fields) if (!have.some(h => h[0] === 'APT' && h[1] === a.icao)) out.push(`APT ${a.icao} 0 ${a.lat} ${a.lon} ${Math.round(a.elevation / 0.3048)} 0 0 0 ${a.name}`);
fs.writeFileSync(FILE, old + '\n' + MARK + '\n' + [...new Set(out)].join('\n') + '\n'); console.log(`${out.length} lines, ${beams} beams; without a runway here: ${lost.join(', ') || 'none'}`);
for (const a of fields) console.log(a.icao, out.concat(old.split('\n')).filter(l => l.startsWith('LOC ') && l.includes(' ' + a.icao + ' ')).map(l => l.split(' ').at(-1)).join(' ') || '-');
