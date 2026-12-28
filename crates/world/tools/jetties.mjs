// Boarding bridges where the map has terminals and stands but not the bridges between them: from the wall to the front left door of the aircraft.
//   node crates/world/tools/jetties.mjs <folder of europe-fetch.mjs> <land>      run after aprons.mjs, whose file it adds to; bridges that are mapped stay as they are
import fs from 'node:fs'; import path from 'node:path'; import { plane, inside, rings } from './kit.mjs';
const [dir, land] = process.argv.slice(2), src = path.join(import.meta.dirname, '../src'), file = path.join(src, `aprons-${land}.json`), all = JSON.parse(fs.readFileSync(file)), fields = JSON.parse(fs.readFileSync(path.join(src, `airfields-${land}.json`))), r7 = v => +v.toFixed(7);
const seg = (p, a, b) => { const u = [b[0] - a[0], b[1] - a[1]], t = Math.max(0, Math.min(1, ((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]) / (u[0] ** 2 + u[1] ** 2 || 1))), q = [a[0] + u[0] * t, a[1] + u[1] * t]; return [Math.hypot(q[0] - p[0], q[1] - p[1]), q] };
const cross = (a, b, c, d) => { const s = (p, q, r) => Math.sign((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])); return s(a, b, c) !== s(a, b, d) && s(c, d, a) !== s(c, d, b) };
// Small airports where one walks to the aircraft.
const WALK = ['LOWI', 'LOWS', 'LOWG', 'LOWK', 'LSGS', 'LSGL', 'LESB', /* mapped in full */ 'LSGG', 'LEPA'];
for (const a of all) {
  if (WALK.includes(a.icao)) { console.log(`${a.icao}: on foot`); continue }
  const f = fields.find(f => f.icao === a.icao), home = plane(f.lat, f.lon), xy = p => home.to(p[0], p[1]), osm = JSON.parse(fs.readFileSync(path.join(dir, `${a.icao}.json`))).elements, gates = osm.filter(e => e.tags?.aeroway === 'gate' && e.lat).map(e => xy([e.lat, e.lon]));
  const sizeOf = l => Math.abs(l.reduce((s, p, i) => { const q = l[(i + 1) % l.length]; return s + p[0] * q[1] - q[0] * p[1] }, 0) / 2), walls = osm.filter(e => e.tags?.building || e.tags?.aeroway === 'terminal').flatMap(e => rings(e).map(r => ({ tags: e.tags, ring: r[0].map(xy) }))), dist = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);
  // A terminal says so, or has gates along its walls.
  const terminal = walls.filter(w => sizeOf(w.ring) > 700 && !/hangar|cargo|freight|warehouse|industrial/i.test(`${w.tags.aeroway} ${w.tags.building} ${w.tags.name ?? ''}`) && (w.tags.aeroway === 'terminal' || /terminal|transportation|airport/.test(w.tags.building) || gates.filter(g => inside(w.ring, g) || w.ring.some((p, i) => i && seg(g, w.ring[i - 1], p)[0] < 12)).length > 1));
  // `spots` are parked aircraft and `stands` those where the player may start; both are the middle of an airliner.
  const places = [...a.spots.filter(s => s[3] >= 18), ...f.stands].map(s => { const c = xy(s), h = s[2] * Math.PI / 180, u = [Math.sin(h), Math.cos(h)], left = [-u[1], u[0]]; return { c, u, left, door: [c[0] + u[0] * 12.9 + left[0] * 2, c[1] + u[1] * 12.9 + left[1] * 2] } });
  const kept = a.bridges ?? [], had = kept.map(b => [xy([b[0], b[1]]), xy([b[3], b[4]])]), made = [];
  for (const p of places) {
    if (had.some(b => dist(b[1], p.door) < 14)) continue; let best = null;
    for (const w of terminal) { if (dist(w.ring[0], p.door) > 1200) continue; for (let i = 1; i < w.ring.length; i++) { const [s, e] = [w.ring[i - 1], w.ring[i]], L = dist(s, e); if (seg(p.door, s, e)[0] > 44 || L < 4) continue; let n = [(e[1] - s[1]) / L, -(e[0] - s[0]) / L]; const mid = [(s[0] + e[0]) / 2 + n[0], (s[1] + e[1]) / 2 + n[1]]; if (inside(w.ring, mid)) n = [-n[0], -n[1]];
      for (let d = 2; d < L - 1; d += 2) { const wall = [s[0] + (e[0] - s[0]) * d / L, s[1] + (e[1] - s[1]) * d / L], house = [wall[0] + n[0] * 5, wall[1] + n[1] * 5], v = [house[0] - p.door[0], house[1] - p.door[1]], long = Math.hypot(...v), side = v[0] * p.left[0] + v[1] * p.left[1], ahead = v[0] * p.u[0] + v[1] * p.u[1];
        // It comes from the left and not from behind, where the wing is, and is as long as such bridges are.
        if (long < 13 || long > 34 || side < 5 || ahead < -4) continue; const bad = places.some(q => q !== p && seg(q.c, house, p.door)[0] < 21) || walls.some(o => inside(o.ring, house) || o.ring.some((k, j) => j && cross(house, p.door, o.ring[j - 1], k))) || [...had, ...made.map(m => m.line)].some(b => cross(house, p.door, ...b) || dist(b[0], house) < 7); if (bad) continue;
        const cost = Math.abs(long - 21) + Math.max(0, 9 - side); if (!best || cost < best.cost) best = { cost, line: [house, p.door], n } } } }
    if (best) made.push(best);
  }
  const ll = p => home.from(...p).map(r7); const bridges = [...kept, ...made.map(m => [...ll(m.line[0]), r7((Math.atan2(m.n[0], m.n[1]) * 180 / Math.PI + 360) % 360), ...ll(m.line[1])])]; if (bridges.length) { const { icao, bridges: _, ...rest } = a; for (const k in a) delete a[k]; Object.assign(a, { icao, bridges, ...rest }) }
  console.log(`${a.icao}: ${kept.length} bridges mapped, ${made.length} added; ${terminal.length} terminals, ${gates.length} gates, ${places.length} places for airliners`);
}
fs.writeFileSync(file, '[\n' + all.map(a => JSON.stringify(a)).join(',\n') + '\n]\n');
