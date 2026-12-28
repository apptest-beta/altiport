// Writes a few whole transmissions, as they sound in the game, to shots/voices/*.wav, and lets whisper write down what it understands: a check of how clear they are.
//   node scripts/voices-demo.mjs [heard] [beginning of a role]     "heard" only listens again to what is there
import fs from 'node:fs'; import path from 'node:path'; import { spawnSync } from 'node:child_process'; import { root, listen, plain } from './voices-tools.mjs';
const LINES = [
  ['information', 'information-bravo', 'information bravo runway in use three five wind two four zero degrees one two gusting two five knots visibility one zero kilometers or more'],
  ['information', 'information-bravo-2', 'few three thousand five hundred feet broken six thousand feet temperature one six dew point one one qnh one zero one three end of information bravo'],
  ['information', 'information-kilo', 'information kilo runway in use zero four wind calm visibility eight hundred meters fog overcast three hundred feet temperature minus three dew point minus four qnh nine nine eight end of information kilo'],
  ['crew', 'crew-morning', 'good morning connected'], ['crew', 'crew-wait', 'please wait a moment'], ['crew', 'crew-minutes', 'five minutes'], ['crew', 'crew-off', 'disconnected thank you goodbye'], ['crew', 'crew-there', 'are you still there'],
  ['ground', 'ground-push', 'speedbird four five one start up and push back approved'],
  ['ground', 'ground-taxi', 'swiss nine zero seven taxi to holding point runway three one'],
  ['ground', 'ground-stand', 'austrian three two eight taxi to stand two three'],
  ['ground', 'ground-continue', 'speedbird seven one four continue taxi'],
  ['ground', 'ground-qnh', 'scandinavian four five one good day start up approved qnh one zero one three'],
  ['ground', 'ground-hold', 'swiss nine zero seven hold position'],
  ['ground', 'ground-taxi-2', 'speedbird four five one taxi to holding point runway zero four'],
  ['tower', 'tower-line-up', 'speedbird four five one runway three five left line up and wait'],
  ['tower', 'tower-takeoff', 'swiss nine zero seven wind two four zero degrees one two knots runway three five left cleared for takeoff'],
  ['tower', 'tower-land', 'austrian three two eight wind zero seven zero degrees eight knots runway one three cleared to land'],
  ['tower', 'tower-continue', 'speedbird seven one four continue approach runway one seven right'],
  ['tower', 'tower-departure', 'swiss nine zero seven contact departure goodbye'],
  ['tower', 'tower-cross', 'austrian three two eight cross runway three five right'],
  ['tower', 'tower-traffic', 'swiss four five one continue approach traffic on the runway'],
  ['tower', 'tower-vacate', 'speedbird four five one vacate left when able contact ground'],
  ['tower', 'tower-hold', 'austrian six one six hold position'],
  ['tower', 'tower-calm', 'speedbird seven one four wind calm runway two two cleared to land'],
  ['approach', 'approach-radar', 'speedbird four five one good day radar contact climb four thousand feet'],
  ['approach', 'approach-turn', 'swiss nine zero seven turn left heading zero five zero descend four thousand feet'],
  ['approach', 'approach-ils', 'austrian three two eight turn right heading two nine zero cleared ils approach runway three one'],
  ['approach', 'approach-level', 'speedbird four five one good day radar contact climb flight level one two zero'],
  ['approach', 'approach-tower', 'swiss nine zero seven contact tower one one eight decimal one'],
  ['approach', 'approach-expect', 'austrian three two eight good day radar contact qnh one zero one three expect ils approach runway three five left'],
  ['pilot-1', 'pilot-1-land', 'cleared to land runway three five left speedbird four five one'],
  ['pilot-1', 'pilot-1-ready', 'swiss four five one ready for departure'],
  ['pilot-1', 'pilot-1-takeoff', 'cleared for takeoff runway one three austrian four five one'],
  ['pilot-2', 'pilot-2-land', 'cleared to land runway three five left speedbird nine zero seven'],
  ['pilot-2', 'pilot-2-ready', 'swiss nine zero seven ready for departure'],
  ['pilot-2', 'pilot-2-takeoff', 'cleared for takeoff runway one three austrian nine zero seven'],
  ['pilot-3', 'pilot-3-land', 'cleared to land runway three five left speedbird three two eight'],
  ['pilot-3', 'pilot-3-ready', 'swiss three two eight ready for departure'],
  ['pilot-3', 'pilot-3-takeoff', 'cleared for takeoff runway one three austrian three two eight'],
  ['pilot-4', 'pilot-4-land', 'cleared to land runway three five left speedbird six one six'],
  ['pilot-4', 'pilot-4-ready', 'swiss six one six ready for departure'],
  ['pilot-4', 'pilot-4-takeoff', 'cleared for takeoff runway one three austrian six one six'],
  ['pilot-5', 'pilot-5-land', 'cleared to land runway three five left speedbird seven one four'],
  ['pilot-5', 'pilot-5-ready', 'swiss seven one four ready for departure'],
  ['pilot-5', 'pilot-5-takeoff', 'cleared for takeoff runway one three austrian seven one four'],
  ['pilot-6', 'pilot-6-land', 'cleared to land runway three five left speedbird two eight zero'],
  ['pilot-6', 'pilot-6-ready', 'swiss two eight zero ready for departure'],
  ['pilot-6', 'pilot-6-takeoff', 'cleared for takeoff runway one three austrian two eight zero'],
  ['pilot-1', 'pilot-1-push', 'good day speedbird four five one request start up and push back'],
  ['pilot-2', 'pilot-2-lineup', 'line up and wait runway three five left swiss nine zero seven'],
  ['pilot-3', 'pilot-3-taxi', 'taxi to holding point runway one seven right austrian three two eight'],
  ['pilot-5', 'pilot-5-established', 'good day swiss seven one four established runway three five left'],
  ['pilot-6', 'pilot-6-continue', 'continue approach austrian two eight zero'],
  ['pilot-4', 'pilot-4-short', 'speedbird six one six holding short runway two two'],
];
const want = process.argv.slice(2).find(a => a !== 'heard') ?? ''; for (let i = LINES.length; i--;) if (!LINES[i][0].startsWith(want)) LINES.splice(i, 1);
const file = n => path.join(root, `shots/voices/${n}.wav`);
if (!process.argv.includes('heard')) { for (const [, n] of LINES) fs.rmSync(file(n), { force: true }); fs.writeFileSync(path.join(root, 'target/voices-demo.txt'), LINES.map(l => l.join('\t')).join('\n')); const r = spawnSync('node', ['scripts/q.mjs', 'test', 'sound', 'write_a_few', '--ignored'], { cwd: root, encoding: 'utf8' }); console.log((r.stdout + r.stderr).split('\n').filter(l => /(SILENT|WRITTEN) |^error|queued/.test(l)).join('\n')) }
/** Share of the wanted words that were heard in their order. */
const share = (want, got) => { const t = Array.from({ length: want.length + 1 }, () => new Int32Array(got.length + 1)); for (let i = 1; i <= want.length; i++) for (let j = 1; j <= got.length; j++) t[i][j] = want[i - 1] === got[j - 1] ? t[i - 1][j - 1] + 1 : Math.max(t[i - 1][j], t[i][j - 1]); return t[want.length][got.length] / want.length };
const there = LINES.filter(([, n]) => fs.existsSync(file(n)));
for (const h of listen(there.map(([, n]) => file(n)))) { const l = there.find(([, n]) => file(n) === h.file); console.log(`${l[1]}: ${Math.round(100 * share(plain(l[2]), plain(h.text)))} % of the written words\n   written: ${l[2]}\n   heard:   ${h.text}`) }
