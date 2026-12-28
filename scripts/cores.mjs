// Runs one and the same flight again and again, three at a time, and counts the runs that crash or come out different.
// Started under different sets of processor cores it tells a fault in the program from a fault in the processor:
//   cmd /c "start /b /wait /affinity FFFF node scripts\cores.mjs fast 30"        (fast cores of an i9-14900HX)
//   cmd /c "start /b /wait /affinity FFFF0000 node scripts\cores.mjs small 30"   (efficient cores)
import { spawn } from 'node:child_process';
const [name, runs = '30'] = process.argv.slice(2), codes = {}, answers = {}; let left = +runs;
if (name === "each") {
  const tally = Array.from({ length: 8 }, () => [0, 0]); let k = 0;
  const pinned = core => new Promise(done => { const p = spawn("cmd", ["/c", `start /b /wait /affinity ${(3 << core * 2).toString(16)} target\\flight\\debug\\examples\\handbook.exe climb`], { stdio: ["ignore", "pipe", "ignore"], windowsHide: true, windowsVerbatimArguments: true });
    let out = ""; p.stdout.on("data", d => out += d); p.on("close", () => { tally[core][0]++; if (!/mean climb[^]*mean climb|mean climb over the last/.test(out)) tally[core][1]++; done() }) });
  await Promise.all([0, 1, 2].map(async () => { while (k < +runs) await pinned(k++ % 8) }));
  tally.forEach(([n, bad], c) => console.log(`fast core ${c}: ${bad} of ${n} crashed`)); process.exit();
}
const one = () => new Promise(done => { let out = ''; const p = spawn('target/flight/debug/examples/handbook.exe', ['climb'], { stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true });
  p.stdout.on('data', d => out += d); p.on('close', c => { const k = '0x' + (c >>> 0).toString(16); codes[k] = (codes[k] ?? 0) + 1; for (const l of out.match(/^FAULT.*$/gm) ?? []) console.log(l); if (!c) { const a = /mean climb[^\n]*/.exec(out)?.[0]; answers[a] = (answers[a] ?? 0) + 1 } done() }) });
const begun = Date.now(); await Promise.all([0, 1, 2].map(async () => { while (left-- > 0) await one() }));
console.log(name, `${((Date.now() - begun) / 1000).toFixed(0)} s`, 'exit codes', codes, 'answers', answers);

// node scripts/cores.mjs each 96: gives every fast core its share of the runs, to find out whether a single one is to blame.
