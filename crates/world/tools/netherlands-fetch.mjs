// Fetches what OpenStreetMap knows of the Dutch airfields into a folder: taxiways, stands, holding points, windsocks, hangars, boarding bridges.
import fs from 'node:fs'; import path from 'node:path';
const dir = process.argv[2]; fs.mkdirSync(dir, { recursive: true });
const boxes = { EHAM: [52.27, 4.68, 52.38, 4.83], EHRD: [51.94, 4.41, 51.97, 4.47], EHLE: [52.44, 5.49, 52.475, 5.56], EHHV: [52.183, 5.13, 52.199, 5.157] };
const box = b => b.join(','); const q = `[out:json][timeout:90];(${Object.values(boxes).map(b => `nwr["aeroway"](${box(b)});`).join('')});out geom;`;
for (const host of ['https://overpass-api.de/api/interpreter', 'https://overpass.private.coffee/api/interpreter']) try {
  const r = await fetch(host, { method: 'POST', headers: { 'user-agent': 'flight-sim/0.1' }, body: new URLSearchParams({ data: q }), signal: AbortSignal.timeout(120e3) }); if (!r.ok) throw Error(r.status);
  const j = JSON.parse(await r.text()); fs.writeFileSync(path.join(dir, 'aeroways.json'), JSON.stringify(j)); const n = {}; for (const e of j.elements) n[e.tags?.aeroway] = (n[e.tags?.aeroway] ?? 0) + 1; console.log(n); break;
} catch (e) { console.log(host, e.message) }
