// Reads the transcripts of the radio recordings (assets-src/voices/raw/zcu-atc/files, Transcriber XML in CP1250) into one list of who said what and when.
//   node scripts/atc-inventory.mjs        writes assets-src/voices/work/atc/turns.json and words.txt
import fs from 'node:fs'; import path from 'node:path'; import { work, root } from './voices-tools.mjs';
export const RAW = path.join(root, 'assets-src/voices/raw/zcu-atc/files'), OUT = path.join(work, 'atc');
const cp = new TextDecoder('windows-1250');
/** One file as pieces { file, from, to, side: ground|air, words, clean }: `clean` is false where something in it is noise, not understood, cut off or not English. */
export function turns(file) {
  const t = cp.decode(fs.readFileSync(path.join(RAW, file))), out = [], sync = [...t.matchAll(/<Sync time="([\d.]+)"\/>\s*([^<]*)/g)].map(m => [Number(m[1]), m[2].replace(/\s+/g, ' ').trim()]), end = Number(t.match(/<Turn[^>]*endTime="([\d.]+)"/)?.[1] ?? 0);
  sync.forEach(([from, text], i) => {
    const to = sync[i + 1]?.[0] ?? end; if (!/\[(ground|air)/.test(text) || to - from < 0.2) return;
    // More than one speaker inside one piece: the times of the change are not known.
    const many = /\[(ground|air)_\|\]/.test(text), sides = [...text.matchAll(/\[(?:(ground|air)(?:_\|)?\])/g)].map(m => m[1]);
    const odd = /\[(\|_)?(no_eng|czech|unintelligible|background_speech|comment)/.test(text) || /\w\+|\+\w/.test(text);
    const words = text.replace(/\[(czech|no_eng|unintelligible|background_speech|comment)_\|\].*?\[\|_\1\]/g, ' <?> ').replace(/\[unintelligible\]|\[no_eng\]|\[background_speech\]/g, ' <?> ').replace(/\[ehm_\?\?\]/g, ' <uh> ').replace(/\[[^\]]*\]/g, ' ').trim().split(/\s+/).filter(Boolean);
    out.push({ file: file.slice(0, -4), from, to, side: many ? 'both' : sides[0], words, clean: !odd && !many });
  }); return out;
}
if (process.argv[1]?.endsWith('atc-inventory.mjs')) {
  const all = fs.readdirSync(RAW).filter(f => f.endsWith('.trs')).flatMap(turns); fs.mkdirSync(OUT, { recursive: true }); fs.writeFileSync(path.join(OUT, 'turns.json'), JSON.stringify(all));
  const kinds = {}; for (const t of all) { const k = `${t.file.split('-')[0]} ${t.side}`; const c = kinds[k] ??= { turns: 0, clean: 0, secs: 0, words: 0 }; c.turns++; c.clean += t.clean; c.secs += t.to - t.from; c.words += t.words.length } console.table(kinds);
  const lines = []; for (const side of ['ground', 'air']) for (let n = 1; n <= 5; n++) { const c = new Map(); for (const t of all) if (t.side === side) for (let i = 0; i + n <= t.words.length; i++) { const p = t.words.slice(i, i + n).join(' '); c.set(p, (c.get(p) ?? 0) + 1) } lines.push(`== ${side}, ${n} words`, ...[...c].filter(x => x[1] > (n > 1 ? 4 : 0)).sort((a, b) => b[1] - a[1]).map(([p, k]) => `${k}\t${p}`)) }
  fs.writeFileSync(path.join(OUT, 'words.txt'), lines.join('\n'));
}
