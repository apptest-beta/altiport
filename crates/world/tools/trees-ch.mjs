// Makes crates/world/src/trees-ch.bin: which years' laser surveys of Swiss trees hold each square kilometre.
//   node crates/world/tools/trees-ch.mjs
// The national forest inventory (BAFU/WSL, by geo.admin.ch, free use with the source named) keeps one file a year with only what was flown then.
// For 352 x 225 squares of 1,024 m from 2480000/1300000 (LV95), row by row: two bytes each, bit 0 for 2017 and bit 8 for 2025. Then, year by year, for each square it has:
// where its picture begins in the file, less where the one before ended (8 bytes, signed; the first of a year counts from nothing), and all their lengths (4 bytes). Deflated.
import fs from 'node:fs'; import path from 'node:path'; import zlib from 'node:zlib'; import { execFileSync } from 'node:child_process';
const N = 352 * 225, base = 'https://data.geo.admin.ch/ch.bafu.landesforstinventar-vegetationshoehenmodell_lidar/landesforstinventar-vegetationshoehenmodell_lidar_', all = new Uint16Array(N), rest = [];
const range = (u, a, n) => execFileSync('curl', ['-4', '-s', '--retry', '4', '--retry-all-errors', '-m', '50', '-A', 'flight-sim/0.1', '-r', `${a}-${a + n - 1}`, u], { maxBuffer: 1 << 28 });
for (let y = 2017; y <= 2025; y++) {
  const u = `${base}${y}/landesforstinventar-vegetationshoehenmodell_lidar_${y}_2056.tif`; let at = Number(range(u, 0, 16).readBigUInt64LE(8)), t;
  for (let level = 0; level < 3; level++) { const b = range(u, at, 2000), n = Number(b.readBigUInt64LE(0)); t = {}; for (let k = 0; k < n; k++) { const e = 8 + k * 20, kind = b.readUInt16LE(e + 2); t[b.readUInt16LE(e)] = kind === 16 ? Number(b.readBigUInt64LE(e + 12)) : kind === 4 ? b.readUInt32LE(e + 12) : b.readUInt16LE(e + 12) } at = Number(b.readBigUInt64LE(8 + n * 20)) }
  if (t[256] !== 180000 || t[257] !== 115000 || t[322] !== 512 || t[259] !== 8) throw Error(`${y}: another layout`); const lens = range(u, t[325], N * 4), offs = range(u, t[324], N * 8), gaps = [], sizes = []; let some = 0, end = 0; for (let k = 0; k < N; k++) { const n = lens.readUInt32LE(k * 4); if (!n) continue; const at = Number(offs.readBigUInt64LE(k * 8)), gap = Buffer.alloc(8); gap.writeBigInt64LE(BigInt(at - end)); gaps.push(gap); const size = Buffer.alloc(4); size.writeUInt32LE(n); sizes.push(size); end = at + n; all[k] |= 1 << y - 2017; some++ } rest.push(...gaps, ...sizes); console.log(y, some);
}
const z = zlib.deflateRawSync(Buffer.concat([Buffer.from(all.buffer), ...rest]), { level: 9 }); fs.writeFileSync(path.join(import.meta.dirname, '../src/trees-ch.bin'), z); console.log(z.length, 'bytes,', all.filter(v => v).length, 'squares');
