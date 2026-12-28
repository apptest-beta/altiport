// The only way to compile, test or draw in this project. This laptop crashes under load, so at most two compilers run at any time,
// below normal priority on the efficiency cores, and at most one program uses the graphics card.
//   node scripts/q.mjs check <crate...>               type-check, print only what is wrong. Waiting checks share one run.
//   node scripts/q.mjs test <crate> [filter...]       run a crate's tests
//   node scripts/q.mjs run <crate> <example> [args..] build an example and run it (`run app altiport` is the simulator itself)
//   node scripts/q.mjs raw <command...>               any other heavy command
//   node scripts/q.mjs engine                         compile all libraries in the background, at half speed while others work
//   node scripts/q.mjs status
import { spawn, spawnSync, execFileSync } from 'node:child_process'; import crypto from 'node:crypto';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path';
const root = path.resolve(import.meta.dirname, '..'), Q = path.join(root, 'target/.q'), T = path.join(Q, 'tickets'), R = path.join(Q, 'results'), H = path.join(Q, 'held'), S = path.join(Q, 'slots');
for (const d of [T, R, H, S]) fs.mkdirSync(d, { recursive: true });
const [kind, ...args] = process.argv.slice(2), WAIT = 7 * 60e3, born = Date.now(), sleep = ms => new Promise(r => setTimeout(r, ms));
const log = s => fs.appendFileSync(path.join(Q, 'log.txt'), `${new Date().toTimeString().slice(0, 8)} ${s}\n`), read = f => { try { return JSON.parse(fs.readFileSync(f, 'utf8')) } catch { return null } };
const alive = pid => { try { process.kill(pid, 0); return true } catch (e) { return e.code === 'EPERM' } }, tail = (s, n) => s.length > n ? '…' + s.slice(-n) : s, pkg = c => c === 'app' ? 'altiport' : c;

// Three lanes with a build folder each, so that work on flight code, type checks of drawing code, and pictures do not wait for each other.
const FLIGHT = ['geo', 'sim', 'jsbsim', 'fdm', 'nasal', 'canvas', 'avionics', 'fgsys', 'fgmodel', 'world'], FOLDER = { flight: 'target/flight', check: 'target/check', draw: 'target' };
const named = kind === 'check' ? args : kind === 'raw' ? args.filter((_, i) => args[i - 1] === '-p') : args.slice(0, 1);
let lane = kind === 'engine' ? 'check' : named.length && named.every(c => FLIGHT.includes(c)) ? 'flight' : kind === 'check' ? 'check' : 'draw';

// A place in the queue survives a time-out: the same command asked again within five minutes stands where it stood.
const key = crypto.createHash('sha1').update([kind, ...args].join(' ')).digest('hex').slice(0, 16), held = path.join(H, `${key}.json`), old = read(held); fs.rmSync(held, { force: true });
const id = `${old && old.until > born ? old.since : born}-${process.pid}`, mine = path.join(T, `${id}.json`), result = path.join(R, `${id}.txt`);
const tickets = () => fs.readdirSync(T).map(f => ({ id: f.slice(0, -5), ...read(path.join(T, f)) })).filter(t => t.pid && (alive(t.pid) || (fs.rmSync(path.join(T, `${t.id}.json`), { force: true }), false)))
  .sort((a, b) => (a.kind === 'engine') - (b.kind === 'engine') || parseInt(a.id) - parseInt(b.id) || a.pid - b.pid);
const engine = () => tickets().find(t => t.kind === 'engine');
let slot; const bye = c => { fs.rmSync(mine, { force: true }); if (slot) fs.rmSync(slot, { force: true }); process.exit(c) }; process.on('SIGINT', () => bye(130)); process.on('SIGTERM', () => bye(143));
/** One of two places for compiling; only one while the engine is being built, which then runs one compiler itself. */
function take() {
  for (const n of engine() ? [0] : [0, 1]) { const f = path.join(S, String(n)); const p = read(f); if (p && !alive(p)) fs.rmSync(f, { force: true }); try { fs.writeFileSync(f, String(process.pid), { flag: 'wx' }); slot = f; return true } catch {} } return false;
}
const busy = () => fs.readdirSync(S).some(f => { const p = read(path.join(S, f)); return p && alive(p) });

const CRASH = /0xc0000005|0xc000001d|0xc0000374|0xc0000409|0xc000012d|ACCESS_VIOLATION|ILLEGAL_INSTRUCTION|HEAP_CORRUPTION|STACK_BUFFER_OVERRUN|internal compiler error|compiler unexpectedly panicked|C1001|C1060|LNK1000|found invalid metadata|failed to mmap|memory allocation of/i;
const quote = a => /[\s&|<>^"]/.test(a) ? `"${a.replaceAll('"', '\\"')}"` : a;
/** Runs a command gently. Resolves to its exit code and everything it printed. */
function gently(cmd, { limit = 0, env = {}, line } = {}) {
  return new Promise(done => {
    const p = spawn('cmd', ['/v:on', '/d', '/s', '/c', `"start "" /b /wait /belownormal ${os.cpus().length === 32 ? '/affinity FFFF0000 ' : ''}${cmd.map(quote).join(' ')} & exit !errorlevel!"`], { cwd: root, windowsVerbatimArguments: true, env: { ...process.env, CARGO_TERM_COLOR: 'never', RUST_BACKTRACE: '1', BEVY_ASSET_ROOT: root, CARGO_TARGET_DIR: path.join(root, FOLDER[lane]), ...env } });
    let out = '', err = '', late = false; p.stdout.on('data', d => { out += d; line?.(String(d)) }); p.stderr.on('data', d => { err += d });
    const t = limit && setTimeout(() => { late = true; try { execFileSync('taskkill', ['/pid', String(p.pid), '/t', '/f'], { stdio: 'ignore' }) } catch {} }, limit);
    p.on('close', code => { clearTimeout(t); done({ code: late ? 124 : code, out, err, late }) });
  });
}
async function cargo(a, o) { for (let i = 1; ; i++) { const r = await gently(['cargo', ...a], o); if (r.code === 0 || i > 6 || !CRASH.test(r.out + r.err)) return r; log(`retry ${i}: a tool crashed, not the code`); await sleep(2000) } }
// One at a time: two compilers at once were running at most of the blue screens.
const jobs = () => ['-j', '1'];
/** Half-written files are what a blue screen leaves behind, so the sources are copied aside every few minutes. */
function backup() {
  const B = path.join(root, 'backup'); fs.mkdirSync(B, { recursive: true }); const old = fs.readdirSync(B).filter(d => /^\d{8}-\d{4}$/.test(d)).sort(), d = new Date(), two = n => String(n).padStart(2, '0');
  if (old.length && Date.now() - fs.statSync(path.join(B, old.at(-1))).mtimeMs < 8 * 60e3) return;
  const to = path.join(B, `${d.getFullYear()}${two(d.getMonth() + 1)}${two(d.getDate())}-${two(d.getHours())}${two(d.getMinutes())}`);
  for (const p of ['crates', 'scripts', 'docs', 'assets/shaders', 'Cargo.toml', 'Cargo.lock']) if (fs.existsSync(path.join(root, p))) fs.cpSync(path.join(root, p), path.join(to, p), { recursive: true });
  for (const o of old.slice(0, -14)) fs.rmSync(path.join(B, o), { recursive: true, force: true });
}
/** Reads cargo's messages into errors and warnings by crate. */
function sort(out) {
  const by = {};
  for (const l of out.split('\n')) {
    if (!l.startsWith('{')) continue; let m; try { m = JSON.parse(l) } catch { continue }
    const c = m.manifest_path?.replaceAll('\\', '/').match(/\/crates\/(\w+)\/Cargo.toml$/)?.[1]; if (!c) continue; const b = by[c] ??= { errors: [], warnings: [], built: false };
    if (m.reason === 'compiler-artifact' && !m.target.kind.includes('custom-build')) b.built = true;
    if (m.reason !== 'compiler-message') continue; const e = m.message;
    if (e.level.startsWith('error')) { if (!/^aborting due/.test(e.message) && !b.errors.includes(e.rendered)) b.errors.push(e.rendered) } else if (e.level === 'warning' && e.spans.length) { const w = `${e.spans[0].file_name}:${e.spans[0].line_start}: ${e.message}`; if (!b.warnings.includes(w)) b.warnings.push(w) }
  }
  return by;
}
async function check(batch) {
  const crates = [...new Set(batch.flatMap(t => t.args))]; log(`check ${crates.join(' ')}`);
  // Drawing crates are always checked as part of the program: chosen alone, cargo gives the engine other options and compiles it again.
  const what = lane === 'flight' ? ['--lib', '--examples', '--tests', ...crates.flatMap(c => ['-p', pkg(c)])] : ['--bins', '--examples', '-p', 'altiport'];
  const r = await cargo(['check', ...jobs(), '--keep-going', '--message-format=json', ...what]), by = sort(r.out);
  for (const t of batch) {
    let s = '';
    for (const c of t.args) {
      const b = by[c] ?? { errors: [], warnings: [] };
      if (b.errors.length) s += `✗ ${c}: ${b.errors.length} error(s)\n${tail(b.errors.slice(0, 14).join('\n'), 14000)}\n${b.errors.length > 14 ? `(+${b.errors.length - 14} more after these)\n` : ''}`;
      else if (b.built) s += `✓ ${c} compiles${b.warnings.length ? `, ${b.warnings.length} warning(s):\n  ${b.warnings.slice(0, 12).join('\n  ')}` : ''}\n`;
      else { const bad = Object.entries(by).filter(([, v]) => v.errors.length); s += bad.length && c === 'app' ? bad.map(([k, v]) => `✗ ${k}: ${v.errors.length} error(s)\n${tail(v.errors.slice(0, 14).join('\n'), 14000)}\n`).join('') : bad.length ? `… ${c} was not reached: it depends on ${bad.map(([k, v]) => `${k} (${v.errors[0].split('\n').slice(0, 2).join(' ').trim()})`).join(', ')}, which does not compile right now. Not your code; check again in a minute or two.\n` : `? ${c}: ${tail(r.err, 3000)}\n` }
    }
    if (t.id === id) console.log(s); else fs.writeFileSync(path.join(R, `${t.id}.txt`), s);
  }
}
/** Waits until the graphics card has room. While the player is in a game, our frames get long pauses in between instead. */
async function card() {
  const ask = () => { try { return execFileSync('nvidia-smi', ['--query-gpu=utilization.gpu,memory.free', '--format=csv,noheader,nounits'], { encoding: 'utf8' }).trim().split(/[,\n]+/).map(Number) } catch { return [0, 8000] } };
  const game = () => { try { return /VALORANT-Win64|cs2\.exe|Fortnite|RobloxPlayer|GTA5|r5apex/i.test(execFileSync('tasklist', ['/fo', 'csv', '/nh'], { encoding: 'utf8' })) } catch { return false } };
  for (let i = 0; i < 20; i++) { const [use, free] = ask(); if (free > 2600 && (game() || use < 60)) return game() || use > 25 ? 70 : 0; await sleep(9000) } return null;
}
const ENGINE = path.join(Q, 'engine.json');
if (kind === 'status' || !kind) { for (const t of tickets()) console.log(t.lane, t.kind, t.args.join(' ')); console.log(tail(fs.readFileSync(path.join(Q, 'log.txt'), 'utf8'), 1200)); process.exit() }
const queue = () => fs.writeFileSync(mine, JSON.stringify({ pid: process.pid, kind, args, lane })); queue();

if (kind === 'engine') {
  for (const [name, l, a] of [['type check', 'check', ['check']], ['build', 'draw', ['build']]]) {
    // Macros and build scripts are the same for checking and building, so the build starts from the copies that exist.
    if (l === 'draw' && !fs.existsSync(path.join(root, 'target/debug/deps'))) spawnSync('robocopy', [path.join(root, 'target/check/debug'), path.join(root, 'target/debug'), '/E', '/COPY:DAT', '/DCOPY:DAT', '/MT:4', '/XD', 'incremental', '/NFL', '/NDL', '/NJH', '/NJS', '/NP'], { stdio: 'ignore' });
    lane = l; queue(); while (tickets().filter(t => t.lane === lane)[0]?.id !== id) await sleep(700);
    log(`engine ${name}`); let n = 0; const pace = setInterval(() => fs.writeFileSync(path.join(Q, 'pace.txt'), busy() ? '1' : '99'), 700);
    const hold = spawn('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(root, 'scripts/pace.ps1'), '-Owner', String(process.pid), '-Folder', path.join(root, FOLDER[lane], 'debug') + '\\'], { stdio: 'ignore', windowsHide: true });
    const r = await cargo([...a, '-j', '2', '--keep-going', '--message-format=json', '-p', 'altiport'], { line: d => { n += d.split('"compiler-artifact"').length - 1; fs.writeFileSync(ENGINE, JSON.stringify({ name, n })) } });
    clearInterval(pace); hold.kill(); log(`engine ${name} ended with ${r.code} after ${n} parts`); const by = sort(r.out); console.log(`engine ${name}: exit ${r.code}, ${n} parts; broken: ${Object.entries(by).filter(([, v]) => v.errors.length).map(([k, v]) => `${k} ${v.errors.length}`).join(', ') || 'none'}`); if (r.code && !Object.values(by).some(v => v.errors.length)) console.log(tail(r.err, 4000));
  }
  fs.rmSync(ENGINE, { force: true }); bye(0);
}
for (;;) {
  if (fs.existsSync(result)) { console.log(fs.readFileSync(result, 'utf8')); fs.rmSync(result); bye(0) }
  const l = tickets().filter(t => t.lane === lane && t.kind !== 'engine'), e = engine(); if (l[0]?.id === id && e?.lane !== lane && take()) break;
  if (Date.now() - born > WAIT) {
    fs.writeFileSync(held, JSON.stringify({ since: parseInt(id), until: Date.now() + 5 * 60e3 })); const g = e?.lane === lane && read(ENGINE);
    console.log(g ? `The graphics engine is still being compiled for the first time (${g.name}, ${g.n} parts so far)${lane === 'draw' ? '; pictures and graphics tests have to wait for it, but `check` works' : ''}. Keep writing and ask again later.` : `Still queued after 7 minutes, behind: ${l[0]?.kind} ${l[0]?.args?.join(' ')}. Nothing is wrong with your code. Keep writing, then run the same command again: it keeps its place in the queue for five minutes.`); bye(75);
  }
  await sleep(500);
}
for (let i = 0; i < 40 && os.freemem() < 0.6e9; i++) await sleep(3000);
try { backup() } catch (e) { log(`backup: ${e.message}`) }
const quiet = s => s.replace(/^\s*(Compiling|Checking|Blocking|Finished|Running|Dirty|Fresh).*\n/gm, '');
if (kind === 'check') { await sleep(300); await check(tickets().filter(t => t.kind === 'check' && t.lane === lane)); bye(0) }
if (kind === 'test') { const [c, ...f] = args; log(`test ${args.join(' ')}`); const r = await cargo(['test', ...jobs(), ...(lane === 'flight' ? ['-p', c, '--lib', '--tests'] : c === 'app' ? ['-p', 'altiport', '--bins'] : ['-p', c, '-p', 'altiport', '--lib']), '--', '--test-threads=2', '--nocapture', ...f]); console.log(tail((r.code ? quiet(r.err) : '') + r.out, 16000)); bye(r.code ?? 1) }
if (kind === 'run') {
  const [c, ex, ...a] = args; if (lane === 'draw' && c !== 'app') { console.log(`Put the example in crates/app/examples/${c}.rs and use: run app ${c}. An example inside ${c} would compile the engine again.`); bye(2) }
  log(`run ${args.join(' ')}`); const b = await cargo(['build', ...jobs(), '-p', pkg(c), ex === 'altiport' ? '--bin' : '--example', ex]);
  if (b.code) { console.log(tail(quiet(b.err), 14000)); bye(b.code) }
  const rest = lane === 'draw' ? await card() : 0; if (rest === null) { console.log('The player needs the graphics card right now. Do something else and try again later.'); bye(75) }
  const r = await gently([path.join(root, FOLDER[lane], 'debug', ex === 'altiport' ? '' : 'examples', `${ex}.exe`), ...a], { limit: ex === 'altiport' ? 420e3 : 170e3, env: rest ? { ALTIPORT_GENTLE: String(rest) } : {} }); console.log(tail(r.out + r.err, 9000) + (r.late ? '\n(stopped after 170 s)' : `\nexit ${r.code}`)); bye(r.code ?? 1);
}
log(`raw ${args.join(' ')}`); { const r = await (args[0] === 'cargo' ? cargo(args.slice(1)) : gently(args)); console.log(tail(r.out + r.err, 9000) + `\nexit ${r.code}`); bye(r.code ?? 1) }
