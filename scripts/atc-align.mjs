// Finds where every word of the radio recordings begins and ends: a small set of sound models (hidden Markov models) is learnt from the recordings and their transcripts and then laid along each of them.
// It only listens and measures. Nothing here makes a voice.
//   node scripts/atc-align.mjs            learns, writes assets-src/voices/work/atc/model.json and words.json; about half an hour on two slow threads
import fs from 'node:fs'; import path from 'node:path'; import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads'; import { spoken, SOUNDS } from './atc-lexicon.mjs'; import { read } from './voices-tools.mjs'; import { RAW, OUT } from './atc-inventory.mjs';
export const HOP = 80, WIN = 200, DIM = 39; const NF = 256, BANDS = 23, CEP = 13, S = 3;

// --- features: 13 cepstra and how they change, 100 times a second
const hz = m => 700 * (10 ** (m / 2595) - 1), mel = f => 2595 * Math.log10(1 + f / 700);
const banks = (() => { const lo = mel(200), hi = mel(3700), p = Array.from({ length: BANDS + 2 }, (_, i) => hz(lo + (hi - lo) * i / (BANDS + 1)) / 8000 * NF); return Array.from({ length: BANDS }, (_, b) => { const w = []; for (let k = Math.ceil(p[b]); k < p[b + 2]; k++) w.push([k, k < p[b + 1] ? (k - p[b]) / (p[b + 1] - p[b]) : (p[b + 2] - k) / (p[b + 2] - p[b + 1])]); return w }) })();
const ham = Float64Array.from({ length: WIN }, (_, i) => 0.54 - 0.46 * Math.cos(2 * Math.PI * i / (WIN - 1))), dct = Array.from({ length: 20 }, (_, c) => Float64Array.from({ length: BANDS }, (_, b) => Math.cos(Math.PI * c * (b + 0.5) / BANDS) * Math.sqrt(2 / BANDS)));
export function fft(re, im) { const n = re.length; for (let i = 1, j = 0; i < n; i++) { let b = n >> 1; for (; j & b; b >>= 1) j ^= b; j ^= b; if (i < j) { let t = re[i]; re[i] = re[j]; re[j] = t; t = im[i]; im[i] = im[j]; im[j] = t } } for (let l = 2; l <= n; l <<= 1) { const a = -2 * Math.PI / l, h = l >> 1; for (let k = 0; k < h; k++) { const c = Math.cos(a * k), s = Math.sin(a * k); for (let i = k; i < n; i += l) { const u = i + h, x = re[u] * c - im[u] * s, y = re[u] * s + im[u] * c; re[u] = re[i] - x; im[u] = im[i] - y; re[i] += x; im[i] += y } } } }
/** Cepstra of a stretch of sound (8 kHz), `count` of them per frame, not yet evened. */
export function cepstra(x, count = CEP) {
  const n = Math.max(1, Math.floor((x.length - WIN) / HOP) + 1), out = new Float32Array(n * count), re = new Float64Array(NF), im = new Float64Array(NF), e = new Float64Array(BANDS);
  for (let t = 0; t < n; t++) { re.fill(0); im.fill(0); for (let i = 0; i < WIN; i++) { const a = x[t * HOP + i] ?? 0, b = x[t * HOP + i - 1] ?? 0; re[i] = (a - 0.97 * b) * ham[i] } fft(re, im); for (let b = 0; b < BANDS; b++) { let s = 1e-8; for (const [k, w] of banks[b]) s += w * (re[k] * re[k] + im[k] * im[k]); e[b] = Math.log(s) } for (let c = 0; c < count; c++) { let s = 0; for (let b = 0; b < BANDS; b++) s += e[b] * dct[c][b]; out[t * count + c] = s } } return { n, c: out, count };
}
/** What the models see: cepstra evened over the turn, with first and second differences. */
export function features(x) {
  const { n, c } = cepstra(x), f = new Float32Array(n * DIM), top = Math.max(...Array.from({ length: n }, (_, t) => c[t * CEP])); const mean = new Float64Array(CEP), v = new Float64Array(CEP); let k = 0;
  for (let t = 0; t < n; t++) if (c[t * CEP] > top - 18) { k++; for (let d = 0; d < CEP; d++) { mean[d] += c[t * CEP + d]; v[d] += c[t * CEP + d] ** 2 } } for (let d = 0; d < CEP; d++) { mean[d] /= k; v[d] = Math.sqrt(Math.max(0.3, v[d] / k - mean[d] ** 2)) }
  for (let t = 0; t < n; t++) for (let d = 0; d < CEP; d++) f[t * DIM + d] = (c[t * CEP + d] - mean[d]) / v[d];
  for (const [from, to] of [[0, CEP], [CEP, 2 * CEP]]) for (let t = 0; t < n; t++) for (let d = 0; d < CEP; d++) { const g = u => f[Math.max(0, Math.min(n - 1, u)) * DIM + from + d]; f[t * DIM + to + d] = (g(t + 1) - g(t - 1) + 2 * (g(t + 2) - g(t - 2))) / 4 } return { n, f };
}

// --- models: per sound three states, each a mixture of bells
export const NS = SOUNDS.length * S;
export class Model {
  constructor(o) { Object.assign(this, o) }
  static flat(mean, vari) { const mix = 1; return new Model({ mix: Array(NS).fill(mix), mu: Array.from({ length: NS }, () => [Float64Array.from(mean)]), va: Array.from({ length: NS }, () => [Float64Array.from(vari)]), w: Array.from({ length: NS }, () => [1]) }).ready() }
  ready() { this.g = this.va.map((s, i) => s.map((v, m) => { let l = Math.log(this.w[i][m] + 1e-10) - DIM / 2 * Math.log(2 * Math.PI); for (const x of v) l -= Math.log(x) / 2; return l })); this.iv = this.va.map(s => s.map(v => v.map(x => 0.5 / x))); return this }
  like(s, f, t, post) { let best = -1e30, sum = 0; const o = t * DIM, n = this.mu[s].length; for (let m = 0; m < n; m++) { let l = this.g[s][m]; const mu = this.mu[s][m], iv = this.iv[s][m]; for (let d = 0; d < DIM; d++) { const x = f[o + d] - mu[d]; l -= x * x * iv[d] } if (post) post[m] = l; if (l > best) best = l } if (!post) { if (n === 1) return best; for (let m = 0; m < n; m++); return best } for (let m = 0; m < n; m++) sum += post[m] = Math.exp(post[m] - best); for (let m = 0; m < n; m++) post[m] /= sum; return best + Math.log(sum) }
  split(limit) { for (let s = 0; s < NS; s++) { const n = this.mu[s].length; if (this.count && this.count[s] < 60 * 2 * n || n * 2 > limit) continue; for (let m = 0; m < n; m++) { const e = this.va[s][m].map(v => 0.2 * Math.sqrt(v)); this.mu[s].push(this.mu[s][m].map((x, d) => x + e[d])); this.mu[s][m] = this.mu[s][m].map((x, d) => x - e[d]); this.va[s].push(Float64Array.from(this.va[s][m])); this.w[s][m] /= 2; this.w[s].push(this.w[s][m]) } } return this.ready() }
}
/** A net of states for a turn: words one after the other, each in one of its ways, with room for silence between. */
export function net(words) {
  const st = [], from = []; const put = (sound, word, way, prev) => { const b = SOUNDS.indexOf(sound) * S; const ids = []; for (let k = 0; k < S; k++) { st.push({ s: b + k, word, way, k }); from.push(k === 0 ? [...prev] : k === 1 ? [st.length - 2] : [st.length - 2, st.length - 3]); ids.push(st.length - 1) } return ids };
  let open = [-1]; const quiet = () => { const i = put('SIL', -1, 0, open); open = [...open, i[2], i[1]] }; quiet();
  words.forEach((w, i) => { const ends = []; w.ways.forEach((way, k) => { if (!way.length) { ends.push(...open); return } let prev = open, last; for (const p of way) { last = put(p, i, k, prev); prev = [last[2]] } ends.push(last[2]) }); open = ends; quiet() }); return { st, from, ends: open };
}
/** The best path: for each frame the place in the net. */
export function lay(model, { n, f }, { st, from, ends }) {
  const N = st.length, back = new Int16Array(n * N); let a = new Float64Array(N).fill(-1e30), b = new Float64Array(N); const l = new Float64Array(NS), seen = new Int32Array(NS).fill(-1);
  for (let t = 0; t < n; t++) { for (let j = 0; j < N; j++) { let best = t ? a[j] - 0.3 : -1e30, who = j; for (const p of from[j]) { const v = p < 0 ? (t ? -1e30 : 0) : t ? a[p] - 1.3 : -1e30; if (v > best) { best = v; who = p } } if (best < -1e29) { b[j] = -1e30; continue } const s = st[j].s; if (seen[s] !== t) { seen[s] = t; l[s] = model.like(s, f, t) } b[j] = best + l[s]; back[t * N + j] = who } [a, b] = [b, a] }
  let at = -1, best = -1e29; for (const e of ends) if (e >= 0 && a[e] > best) { best = a[e]; at = e } if (at < 0) return null; const path = new Int16Array(n); for (let t = n - 1; t >= 0; t--) { path[t] = at; at = back[t * N + at] } return { path, score: best / n };
}
export const cut = (cache => (t, margin = 0.05) => { let s = cache.get(t.file); if (!s) { s = read(path.join(RAW, `${t.file}.wav`)); cache.set(t.file, s); if (cache.size > 8) cache.delete(cache.keys().next().value) } const a = Math.max(0, Math.round((t.from - margin) * 8000)); return { x: s.x.subarray(a, Math.min(s.x.length, Math.round((t.to + margin) * 8000))), at: a / 8000 } })(new Map());

if (!isMainThread && workerData?.job === 'align') {
  const { turns } = workerData, data = []; for (const t of turns) { const w = spoken(t.words); if (!w?.length) continue; const { x, at } = cut(t); if (x.length < 1200) continue; const f = features(x); data.push({ t, w, f, at, net: net(w) }) } parentPort.postMessage({ ready: data.length });
  parentPort.on('message', m => {
    const model = m.model && new Model(m.model).ready();
    if (m.do === 'sum') { const a = new Float64Array(DIM), b = new Float64Array(DIM); let n = 0; for (const { f } of data) for (let t = 0; t < f.n; t++) { n++; for (let d = 0; d < DIM; d++) { const x = f.f[t * DIM + d]; a[d] += x; b[d] += x * x } } parentPort.postMessage({ n, a, b }); return }
    const acc = Array.from({ length: NS }, (_, s) => (model ? model.mu[s] : [0]).map(() => ({ n: 0, a: new Float64Array(DIM), b: new Float64Array(DIM) }))), post = new Float64Array(64), out = []; let total = 0, frames = 0;
    for (const d of data) {
      if (m.part && (d.key ??= Math.random()) > m.part) continue; let path; const { f, net: N } = d;
      if (m.do === 'flat') { // Loud frames shared evenly among the sounds of the first way, quiet ones to silence.
        const seq = []; let prev = -1; N.st.forEach((s, j) => { if (s.word >= 0 && s.way === 0) seq.push(j) }); if (!seq.length) continue; const top = f.f[0 * DIM]; const loud = []; let max = -99; for (let t = 0; t < f.n; t++) max = Math.max(max, f.f[t * DIM]); for (let t = 0; t < f.n; t++) if (f.f[t * DIM] > max - 2.2) loud.push(t); const a = loud[0], b = loud.at(-1) + 1; path = new Int16Array(f.n); for (let t = 0; t < f.n; t++) path[t] = t < a || t >= b ? t % S : seq[Math.min(seq.length - 1, Math.floor((t - a) / (b - a) * seq.length))] }
      else { const r = lay(model, f, N); if (!r) continue; path = r.path; total += r.score * f.n; frames += f.n; if (m.do === 'write') { const words = []; let k = 0; while (k < f.n) { const w = N.st[path[k]].word, way = N.st[path[k]].way; let e = k, sum = 0; const per = []; while (e < f.n && N.st[path[e]].word === w) { const s = N.st[path[e]].s; if (per.at(-1)?.[0] !== s) per.push([s, e, 0]); per.at(-1)[2] = e + 1; sum += model.like(s, f.f, e); e++ } if (w >= 0) words.push({ w: d.w[w].word, icao: d.w[w].letter === undefined ? undefined : way < d.w[w].letter, way, from: +(d.at + (k * HOP + WIN / 2 - HOP / 2) / 8000).toFixed(3), to: +(d.at + (e * HOP + WIN / 2 - HOP / 2) / 8000).toFixed(3), like: +(sum / (e - k)).toFixed(2), sounds: per }); k = e } out.push({ file: d.t.file, side: d.t.side, from: d.t.from, to: d.t.to, clean: d.t.clean, score: +r.score.toFixed(2), words }); continue } }
      for (let t = 0; t < f.n; t++) { const s = N.st[path[t]].s, g = acc[s]; if (g.length > 1) model.like(s, f.f, t, post); else post[0] = 1; for (let i = 0; i < g.length; i++) { const p = post[i]; if (p < 1e-4) continue; const q = g[i]; q.n += p; for (let k = 0; k < DIM; k++) { const x = f.f[t * DIM + k]; q.a[k] += p * x; q.b[k] += p * x * x } } }
    }
    parentPort.postMessage(m.do === 'write' ? { out } : { acc, total, frames });
  });
}
if (isMainThread && process.argv[1]?.endsWith('atc-align.mjs')) {
  const all = JSON.parse(fs.readFileSync(path.join(OUT, 'turns.json'))).filter(t => t.side !== 'both' && t.to - t.from < 20 && t.words.some(w => !w.startsWith('<'))); const half = [0, 1].map(k => all.filter((_, i) => (i >> 5) % 2 === k));
  const teams = half.map(turns => new Worker(new URL(import.meta.url), { workerData: { job: 'align', turns } })); const once = w => new Promise((y, n) => { w.once('message', y); w.once('error', n) }); console.log(all.length, 'turns,', (await Promise.all(teams.map(once))).map(r => r.ready).join(' + '), 'usable');
  const ask = m => Promise.all(teams.map(w => { const p = once(w); w.postMessage(m); return p })); const pack = m => ({ mu: m.mu, va: m.va, w: m.w });
  const sums = await ask({ do: 'sum' }); const N = sums[0].n + sums[1].n, mean = sums[0].a.map((x, d) => (x + sums[1].a[d]) / N), vari = sums[0].b.map((x, d) => (x + sums[1].b[d]) / N - mean[d] ** 2), floor = vari.map(v => v * 0.02);
  let model = null; const learn = async (what, share, limit) => { const t0 = Date.now(), r = await ask({ do: what, part: share, model: model && pack(model) }); const mu = [], va = [], w = [], count = [];
    for (let s = 0; s < NS; s++) { const g = r[0].acc[s].map((q, i) => { const p = r[1].acc[s][i]; return { n: q.n + p.n, a: q.a.map((x, d) => x + p.a[d]), b: q.b.map((x, d) => x + p.b[d]) } }), n = g.reduce((a, q) => a + q.n, 0); count.push(n); const keep = g.filter(q => q.n > 8); if (!keep.length) { mu.push(model ? model.mu[s] : [mean]); va.push(model ? model.va[s] : [vari]); w.push(model ? model.w[s] : [1]); continue } mu.push(keep.map(q => q.a.map(x => x / q.n))); va.push(keep.map((q, i) => q.b.map((x, d) => Math.max(floor[d], x / q.n - (q.a[d] / q.n) ** 2)))); w.push(keep.map(q => q.n / n)) }
    model = new Model({ mu, va, w, count }).ready(); const f = r[0].frames + r[1].frames; console.log(`${what} ${share}: ${f ? ((r[0].total + r[1].total) / f).toFixed(3) : '-'}, ${mu.reduce((a, m) => a + m.length, 0)} bells, ${((Date.now() - t0) / 1000).toFixed(0)} s`) };
  await learn('flat', 0.4); for (let i = 0; i < 6; i++) await learn('fit', 0.4); for (const [limit, times, share] of [[2, 3, 0.4], [4, 3, 0.4], [8, 3, 0.6], [16, 4, 1]]) { model.split(limit); for (let i = 0; i < times; i++) await learn('fit', share) }
  fs.writeFileSync(path.join(OUT, 'model.json'), JSON.stringify({ mu: model.mu.map(s => s.map(m => [...m])), va: model.va.map(s => s.map(m => [...m])), w: model.w }));
  const done = await ask({ do: 'write', model: pack(model) }); const out = done.flatMap(r => r.out); fs.writeFileSync(path.join(OUT, 'words.json'), JSON.stringify(out)); console.log(out.length, 'turns laid out'); for (const w of teams) w.terminate();
}
