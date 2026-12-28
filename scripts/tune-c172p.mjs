// Corrects the Cessna's flight model to its handbook figures. Safe to run again: it always starts from the untouched copies (*.orig).
//   node scripts/tune-c172p.mjs          apply      node scripts/tune-c172p.mjs undo      back to the authors' files
// The files are FlightGear's c172p (GPL-2.0); each change carries a comment, as that licence asks.
import fs from 'node:fs'; import path from 'node:path';
const dir = path.resolve(import.meta.dirname, '../assets-src/aircraft/c172p'), undo = process.argv[2] === 'undo';
const E = k => process.env[k] !== undefined ? +process.env[k] : undefined;
// Full rich at sea level burnt 61 l/h at 132 hp: 8.7 kg of air to 1 of fuel, 28 % of the power lost. This gives about 11 to 1.
const RICH = E('RICH') ?? 0.99, CD0 = E('CD0') ?? 0.030;
// Advance ratio, thrust, power. Worked back from the handbook: static 2300-2420 rpm, 700 fpm at 76 kt, 123 kt at 2700 rpm.
// The original table is 92 % efficient at high speed and weak at climb speed; this one peaks at 81 %.
const PROP = [[0, .088, .0565], [.1, .088, .057], [.2, .087, .0565], [.3, .085, .0555], [.4, .082, .054], [.5, .077, .0518], [.6, .065, .0482], [.7, .05, .0430], [.8, .035, .0372], [.9, .021, .0292], [1, .008, .0202], [1.1, -.003, .006], [1.2, -.011, -.0075], [1.3, -.018, -.0125], [1.4, -.026, -.0202], [1.5, -.034, -.028], [1.6, -.042, -.0346], [1.7, -.05, -.0389], [1.8, -.057, -.0421], [2, -.064, -.0445], [2.3, -.068, -.0431], [5, -.068, -.0413]];
// With the mixture right the engine gives its full power, so the propeller takes a little more of it at cruising speed: 125 kt at 2735 rpm.
const GRIP = E('GRIP') ?? 0.07;
for (const r of PROP) if (r[0] >= .5 && r[0] <= .9) { const k = (r[0] - .4) / .3; r[2] *= 1 + GRIP * Math.min(k, 1); r[1] *= 1 - (E('SLIP') ?? 0) * Math.min(k, 1) }
const table = k => '\n' + PROP.map(r => `            ${r[0].toFixed(1)}   ${r[k].toFixed(4)}`).join('\n') + '\n        ';
const files = {
  'c172p.xml': [
    [/<value>1\.27<\/value> <!-- 1\.65 \/ 1\.3 -->/, `<value>${RICH}</value> <!-- Altiport: was 1.27, far too rich -->`],
    [/(name="aero\/coefficient\/CDo">[\s\S]{0,260}?)<value>0\.027<\/value>/, `$1<value>${CD0}</value> <!-- Altiport: was 0.027 -->`],
  ],
  // The autostart leans by this table. Best power at full throttle, measured with \`run fgsys mixture <metres>\` after the change of RICH above.
  'Systems/c172p-engine.xml': [
    // Density altitude is reckoned from the pressure at sea level; with the pressure outside, height counted twice.
    [/<property>\/environment\/pressure-inhg<\/property>/g, '<property>/environment/pressure-sea-level-inhg</property>'],
    [/(<independentVar>\/environment\/density-altitude-ft<\/independentVar>\s*<tableData>)[\s\S]*?(<\/tableData>)/, (_, a, b) => `${a}\n                0       1.00\n                3000    1.00\n                5000    0.90\n                7500    0.76\n                10000   0.62\n                12000   0.54\n                15000   0.44\n              ${b} <!-- Altiport: refitted, the engine burns less than it did -->`],
  ],
  'Engines/prop_75in2f.xml': [
    [/(<table name="C_THRUST" type="internal">\s*<tableData>)[\s\S]*?(<\/tableData>)/, (_, a, b) => `<!-- Altiport: both tables refitted to the C172P handbook -->\n    ${a}${table(1)}${b}`],
    [/(<table name="C_POWER" type="internal">\s*<tableData>)[\s\S]*?(<\/tableData>)/, (_, a, b) => a + table(2) + b],
  ],
};
for (const [name, edits] of Object.entries(files)) {
  const f = path.join(dir, name), o = f + '.orig'; if (!fs.existsSync(o)) fs.copyFileSync(f, o);
  let s = fs.readFileSync(o, 'utf8'); if (!undo) for (const [find, put] of edits) { if (!find.test(s)) throw new Error(`${name}: ${find} not found, the author changed this file`); s = s.replace(find, put) }
  fs.writeFileSync(f, s); console.log(`${name}: ${undo ? 'original' : edits.length + ' changes'}`);
}
