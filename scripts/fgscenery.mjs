// Fetches models of FlightGear's scenery library (GPL-2.0) with their pictures into assets-src/scenery/<set>.
//   node scripts/fgscenery.mjs <set> <folder>/<name> ...
import fs from 'node:fs'; import path from 'node:path';
const base = 'https://flightgear.sourceforge.net/scenery/Models/'; const [set, ...names] = process.argv.slice(2); const root = path.resolve(import.meta.dirname, '../assets-src/scenery', set); fs.mkdirSync(root, { recursive: true });
async function get(url) { for (let i = 1; ; i++) { try { const r = await fetch(url, { headers: { 'user-agent': 'flight-sim/0.1' }, signal: AbortSignal.timeout(40e3) }); if (r.status === 404) return null; if (r.ok) return Buffer.from(await r.arrayBuffer()); throw Error(r.status) } catch (e) { if (i > 3) throw e; await new Promise(r => setTimeout(r, 1200 * i)) } } }
const bad = []; let n = 0, bytes = 0; const q = [...names];
async function keep(dir, file) { const to = path.join(root, path.basename(file)); if (fs.existsSync(to)) return fs.readFileSync(to); const b = await get(base + dir + '/' + encodeURIComponent(file)); if (!b?.length) { bad.push(dir + '/' + file); return null } fs.writeFileSync(to, b); n++; bytes += b.length; return b }
await Promise.all([0, 1, 2, 3].map(async () => { for (let p; (p = q.shift());) { const dir = path.dirname(p); try { const b = await keep(dir, path.basename(p) + '.ac'); if (!b) continue; const pics = new Set([...b.toString('latin1').matchAll(/^texture "?([^"\r\n]+)"?/gm)].map(m => m[1].trim())); for (const t of pics) await keep(dir, t.split(/[\\/]/).pop()) } catch (e) { bad.push(`${p}: ${e.message}`) } } }));
console.log(`${set}: ${n} files, ${(bytes / 1e6).toFixed(1)} MB${bad.length ? '; missing ' + bad.join(', ') : ''}`);
