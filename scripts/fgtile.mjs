// Fetches FlightGear's hand-made buildings (GPL-2.0) that stand in one map square, with their pictures, and lists where each stands.
//   node scripts/fgtile.mjs <set> <e000n50/e004n52> ...
import fs from 'node:fs'; import path from 'node:path';
const base = 'https://flightgear.sourceforge.net/scenery/Objects/', [set, ...tiles] = process.argv.slice(2), root = path.resolve(import.meta.dirname, '../assets-src/scenery', set); fs.mkdirSync(root, { recursive: true });
async function get(url) { for (let i = 1; ; i++) try { const r = await fetch(url, { headers: { 'user-agent': 'flight-sim/0.1' }, signal: AbortSignal.timeout(40e3) }); if (r.status === 404) return null; if (r.ok) return Buffer.from(await r.arrayBuffer()); throw Error(r.status) } catch (e) { if (i > 3) throw e; await new Promise(r => setTimeout(r, 1200 * i)) } }
const all = [], bad = []; let bytes = 0;
for (const t of tiles) {
  const names = [...(await get(base + t + '/')).toString().matchAll(/href="([\w.\- ]+\.(?:stg|ac|png|xml|rgb))"/g)].map(m => m[1]), dir = path.join(root, t.replace('/', '-')); fs.mkdirSync(dir, { recursive: true }); const q = [...names];
  await Promise.all(Array.from({ length: 6 }, async () => { for (let n; (n = q.shift());) { const to = path.join(dir, n); if (fs.existsSync(to)) continue; try { const b = await get(base + t + '/' + encodeURIComponent(n)); if (b?.length) { fs.writeFileSync(to, b); bytes += b.length } else bad.push(n) } catch (e) { bad.push(`${n}: ${e.message}`) } } }));
  for (const s of names.filter(n => n.endsWith('.stg'))) { const f = path.join(dir, s); if (!fs.existsSync(f)) continue; for (const l of fs.readFileSync(f, 'latin1').split(/\r?\n/)) { const m = l.trim().split(/\s+/); if (/^OBJECT_(STATIC|SHARED)$/.test(m[0])) all.push({ tile: t, own: m[0] === 'OBJECT_STATIC', file: m[1], lon: +m[2], lat: +m[3], z: +m[4], turn: +m[5] }) } }
}
fs.writeFileSync(path.join(root, 'places.json'), '[\n' + all.map(a => JSON.stringify(a)).join(',\n') + '\n]\n');
console.log(`${all.length} places, ${(bytes / 1e6).toFixed(1)} MB${bad.length ? '; missing ' + bad.join(', ') : ''}`);
