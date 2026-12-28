// Tools for cutting recordings of real voices: reading, trimming, evening out, and finding words with whisper (which only listens here, it never speaks).
import fs from 'node:fs'; import path from 'node:path'; import { spawnSync } from 'node:child_process';
export const root = path.resolve(import.meta.dirname, '..'), work = path.join(root, 'assets-src/voices/work');
const WHISPER = 'C:/claudecode/video-captioned/whisper.cpp';

/** Sound as numbers from -1 to 1: raw 16 kHz telephone recordings (.sln16) or 16-bit wav of one channel. */
export function read(file) {
  const b = fs.readFileSync(file), pcm = (from, to) => { const n = (to - from) >> 1, x = new Float32Array(n); for (let i = 0; i < n; i++) x[i] = b.readInt16LE(from + 2 * i) / 32768; return x };
  if (file.endsWith('.sln16')) return { rate: 16000, x: pcm(0, b.length) };
  let at = 12, rate = 0; while (at + 8 <= b.length) { const id = b.toString('latin1', at, at + 4), n = b.readUInt32LE(at + 4); if (id === 'fmt ') { if (b.readUInt16LE(at + 8) !== 1 || b.readUInt16LE(at + 10) !== 1 || b.readUInt16LE(at + 22) !== 16) throw Error(`${file}: not 16 bit, one channel`); rate = b.readUInt32LE(at + 12) } if (id === 'data') return { rate, x: pcm(at + 8, Math.min(b.length, at + 8 + n)) }; at += 8 + n + (n & 1) }
  throw Error(`${file}: no sound in it`);
}
export function write(file, { rate, x }) {
  const b = Buffer.alloc(44 + 2 * x.length); b.write('RIFF', 0); b.writeUInt32LE(36 + 2 * x.length, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(rate, 24); b.writeUInt32LE(2 * rate, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(2 * x.length, 40);
  for (let i = 0; i < x.length; i++) b.writeInt16LE(Math.round(Math.max(-1, Math.min(1, x[i])) * 32767), 44 + 2 * i); fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, b);
}
/** Loudness of each 5 ms. */
export function levels({ rate, x }) { const n = rate / 200 | 0, out = []; for (let i = 0; i + n <= x.length; i += n) { let s = 0; for (let k = i; k < i + n; k++) s += x[k] * x[k]; out.push(Math.sqrt(s / n)) } return out }
export const part = (s, from, to) => ({ rate: s.rate, x: s.x.slice(Math.max(0, Math.round(from * s.rate)), Math.min(s.x.length, Math.round(to * s.rate))) });
/** The quietest moment within `reach` seconds of a time: cutting there is not heard. */
export function quietest(s, at, reach = 0.05) { const l = levels(s); let best = Math.max(0, Math.min(l.length - 1, Math.round(at * 200))), low = Infinity; for (let i = Math.max(1, Math.round((at - reach) * 200)); i <= Math.min(l.length - 2, Math.round((at + reach) * 200)); i++) { const v = l[i - 1] + 2 * l[i] + l[i + 1] + 1e-4 * Math.abs(i / 200 - at); if (v < low) { low = v; best = i } } return (best + 0.5) / 200 }
/** Takes away silence at both ends, leaving `keep` seconds of it, and softens the edges. */
export function trim(s, { keep = 0.015, floor = 0.005, fade = 0.005 } = {}) {
  const l = levels(s), top = Math.max(...l), loud = l.map(v => v > top * floor), a = loud.indexOf(true), b = loud.lastIndexOf(true); const t = part(s, a / 200 - keep, (b + 1) / 200 + keep * 1.7), n = Math.round(fade * t.rate);
  for (let i = 0; i < n && i < t.x.length; i++) { const g = 0.5 - 0.5 * Math.cos(Math.PI * i / n); t.x[i] *= g; t.x[t.x.length - 1 - i] *= g } return t;
}
/** Brings speech to one loudness, measured where somebody speaks, and holds peaks below full scale. */
export function even(s, level = 0.1) { const l = levels(s), top = Math.max(...l), v = l.filter(x => x > top * 0.15), rms = Math.sqrt(v.reduce((a, x) => a + x * x, 0) / v.length); let g = level / rms, peak = 0; for (const x of s.x) peak = Math.max(peak, Math.abs(x)); g = Math.min(g, 0.95 / peak); return { rate: s.rate, x: s.x.map(x => x * g) } }
/** One after the other; `gap` seconds of silence between, or an overlap that melts them together if negative. */
export function join(list, gap = 0) {
  const rate = list[0].rate, n = Math.round(gap * rate); let out = Float32Array.from(list[0].x);
  for (const s of list.slice(1)) { const at = Math.max(0, out.length + n), y = new Float32Array(at + s.x.length); y.set(out); if (n >= 0) y.set(s.x, at); else { const k = out.length - at; for (let i = 0; i < k; i++) y[at + i] = out[at + i] * Math.cos(Math.PI / 2 * i / k) + s.x[i] * Math.sin(Math.PI / 2 * i / k); y.set(s.x.subarray(k), at + k) } out = y } return { rate, x: out };
}
export function resample(s, rate) { if (s.rate === rate) return s; const n = Math.floor(s.x.length * rate / s.rate), x = new Float32Array(n); for (let i = 0; i < n; i++) { const p = i * s.rate / rate, k = p | 0, f = p - k; x[i] = s.x[k] * (1 - f) + (s.x[Math.min(k + 1, s.x.length - 1)]) * f } return { rate, x } }

const NUMBERS = { 0: 'zero', 1: 'one', 2: 'two', 3: 'three', 4: 'four', 5: 'five', 6: 'six', 7: 'seven', 8: 'eight', 9: 'nine' };
/** Words as they are compared: small, without signs, digits one by one. */
export const plain = t => t.toLowerCase().replace(/\[[^\]]*\]|\([^)]*\)/g, ' ').replace(/\d/g, d => ` ${NUMBERS[d]} `).replace(/'/g, '').replace(/[^a-z ]/g, ' ').trim().split(/\s+/).filter(Boolean);
/** What whisper hears in each file, with the time of every word in seconds. A few threads on the slow cores, below everything else. */
export function listen(files, { prompt = '', threads = 4 } = {}) {
  const dir = path.join(work, `heard-${process.pid}`); fs.mkdirSync(dir, { recursive: true }); const out = [];
  for (let i = 0; i < files.length; i += 40) {
    const some = files.slice(i, i + 40), tmp = some.map((f, k) => { const s = resample(read(f), 16000), to = path.join(dir, `${i + k}.wav`), pad = new Float32Array(s.x.length + 16000 * 0.8); pad.set(s.x, 16000 * 0.3); write(to, { rate: 16000, x: pad.length < 17600 ? Float32Array.from({ length: 17600 }, (_, j) => pad[j] ?? 0) : pad }); return to });
    // It need not listen to thirty seconds if there are only two.
    const ac = Math.min(1500, Math.max(256, Math.ceil((Math.max(...tmp.map(t => fs.statSync(t).size)) / 32000 + 1) * 50)));
    const args = ['-t', threads, '-ac', ac, '-bs', 1, '-bo', 1, '-nf', '-m', `${WHISPER}/ggml-small.en.bin`, '-ml', 1, '-sow', '-oj', '-np', ...(prompt ? ['--prompt', prompt] : []), ...tmp].map(String);
    const r = spawnSync('cmd', ['/d', '/s', '/c', `"start "" /b /wait /low /affinity FFFF0000 "${WHISPER}/main.exe" ${args.map(a => `"${a}"`).join(' ')}"`], { windowsVerbatimArguments: true, encoding: 'utf8', maxBuffer: 1e8 });
    for (const [k, t] of tmp.entries()) { const j = `${t}.json`; if (!fs.existsSync(j)) throw Error(`whisper heard nothing: ${r.stderr?.slice(-400)}`); const w = JSON.parse(fs.readFileSync(j, 'utf8')).transcription.map(s => ({ text: s.text.trim(), from: s.offsets.from / 1000 - 0.3, to: s.offsets.to / 1000 - 0.3 })).filter(s => s.text); out.push({ file: some[k], words: w, text: w.map(s => s.text).join(' ') }); fs.rmSync(j); fs.rmSync(t) }
  } fs.rmSync(dir, { recursive: true, force: true }); return out;
}
