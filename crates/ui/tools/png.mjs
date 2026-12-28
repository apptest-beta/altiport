// Just enough PNG for the chart tools: 8 bits a channel, no interlacing.
import zlib from 'node:zlib';
const CHANNELS = { 0: 1, 2: 3, 4: 2, 6: 4 };
export function decode(b) {
  let o = 8, w, h, c; const parts = [];
  while (o < b.length) {
    const n = b.readUInt32BE(o), type = b.toString('latin1', o + 4, o + 8), d = b.subarray(o + 8, o + 8 + n); o += n + 12;
    if (type === 'IHDR') { w = d.readUInt32BE(0); h = d.readUInt32BE(4); c = CHANNELS[d[9]]; if (d[8] !== 8 || !c || d[12]) throw new Error('unsupported PNG') }
    if (type === 'IDAT') parts.push(d);
  }
  const raw = zlib.inflateSync(Buffer.concat(parts)), row = w * c, out = Buffer.alloc(row * h);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (row + 1)];
    for (let i = 0; i < row; i++) {
      const at = y * row + i, a = i >= c ? out[at - c] : 0, u = y ? out[at - row] : 0, q = i >= c && y ? out[at - row - c] : 0;
      let p = 0;
      if (f === 1) p = a; else if (f === 2) p = u; else if (f === 3) p = (a + u) >> 1;
      else if (f === 4) { const t = a + u - q, da = Math.abs(t - a), du = Math.abs(t - u), dq = Math.abs(t - q); p = da <= du && da <= dq ? a : du <= dq ? u : q }
      out[at] = raw[y * (row + 1) + 1 + i] + p;
    }
  }
  return { w, h, c, data: out };
}
const TABLE = Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n >>> 0 });
const crc = b => { let c = ~0; for (const x of b) c = TABLE[(c ^ x) & 255] ^ (c >>> 8); return ~c >>> 0 };
export function encode(w, h, c, data) {
  const row = w * c, raw = Buffer.alloc((row + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (row + 1)] = 2; for (let i = 0; i < row; i++) raw[y * (row + 1) + 1 + i] = data[y * row + i] - (y ? data[(y - 1) * row + i] : 0) }
  const chunk = (type, d) => { const b = Buffer.alloc(d.length + 12); b.writeUInt32BE(d.length, 0); b.write(type, 4, 'latin1'); d.copy(b, 8); b.writeUInt32BE(crc(b.subarray(4, d.length + 8)), d.length + 8); return b };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = { 1: 0, 2: 4, 3: 2, 4: 6 }[c];
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}
