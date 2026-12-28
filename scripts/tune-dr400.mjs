// Makes FlightGear's DR400 start and fly like the DR400/140B flight manual (160 hp, 1,000 kg). Safe to run again: it always starts
// from the untouched copies (*.orig).   node scripts/tune-dr400.mjs   apply      node scripts/tune-dr400.mjs undo   back to the authors' files
// The files are the PAF team's DR400 (GPL-2.0); each change carries a comment, as that licence asks.
import fs from 'node:fs'; import path from 'node:path';
const dir = path.resolve(import.meta.dirname, '../assets-src/aircraft/x-DR400-dauphin/DR400-dauphin'), undo = process.argv[2] === 'undo';
// Ground effect takes away induced drag, not the drag of wheels and flaps, so the factor moves from those two to CDi.
const GE = /\s*<property>aero\/function\/kCDge<\/property>/;
// Advance ratio, power. Static 2,130 rpm against the manual's 2,200 or more, and climb 5 % short. Above 0.6 the author's table stays.
const POWER = [[0, .0620], [0.1, .0612], [0.2, .0604], [0.3, .0592], [0.4, .0574], [0.5, .0562]];
// Advance ratio, thrust. A cruise-pitch blade is partly stalled at low speed; the author's figures took off 10 % short of the chart.
const THRUST = [[0, .0870], [0.1, .0870], [0.2, .0875], [0.3, .0885], [0.4, .0895]];
const rows = t => t.map(([j, v]) => `      ${j}   ${v.toFixed(4)}`).join('\n');
const files = {
  // The author scaled both by 0.62 for 8.5 US gal/h at 75 %; the manual says 38 to 39 l/h. Scaled together, the power stays.
  'Engines/Lycoming_O-320.xml': [
    [/<bsfc unit="LBS\/HP\*HR">\s*0\.31 <\/bsfc>/, '<bsfc unit="LBS/HP*HR">     0.39 </bsfc> <!-- Altiport: was 0.31 -->'],
    [/<volumetric-efficiency>\s*0\.62 <\/volumetric-efficiency>/, '<volumetric-efficiency>     0.78 </volumetric-efficiency> <!-- Altiport: was 0.62 -->'],
  ],
  'dr400-dauphin.xml': [
    [new RegExp('(name="aero/coefficient/CD0">[\\s\\S]{0,250}?)' + GE.source), '$1'],
    [new RegExp('(name="aero/coefficient/CDflap">[\\s\\S]{0,250}?)' + GE.source), '$1'],
    [/(name="aero\/coefficient\/CDi">[\s\S]{0,250}?<property>aero\/cl-squared<\/property>)/, `$1
          <!-- Altiport: ground effect acts here -->
          <property>aero/function/kCDge</property>`],
    // The wing's stall angle, without which JSBSim never sounds the warning horn.
    [/<aerodynamics>/, `$&
    <!-- Altiport: the warning starts at 85 % of max, set to sound about 9 km/h before the stall -->
    <alphalimits unit="RAD"> <min> -0.30 </min> <max> 0.20 </max> </alphalimits>`],
    // JSBSim meters fuel as if the mixture grew richer in step with the falling air pressure, and lost 40 % of the power at 8,000 ft.
    // A carburettor's venturi enriches only with the square root of it.
    [/<channel name="Pitch">/, `<!-- Altiport -->
    <channel name="Carburettor">
      <fcs_function name="Mixture Metering">
        <function>
          <product>
            <property>fcs/mixture-cmd-norm</property>
            <pow> <property>atmosphere/delta</property> <value>0.5</value> </pow>
          </product>
        </function>
        <output>fcs/mixture-pos-norm</output>
      </fcs_function>
    </channel>

    $&`],
  ],
  'Engines/prop76_EM8_S5-0-64.xml': [
    [/(<table name="C_POWER" type="internal">\s*<tableData>)([\s\S]*?)(\s*0\.6\s)/, (_, a, __, b) => `<!-- Altiport: the low-speed end lowered to the manual's static rpm and climb -->
  ${a}
` + rows(POWER) + b],
    [/(<table name="C_THRUST" type="internal">\s*<tableData>)([\s\S]*?)(\s*0\.5\s)/, (_, a, __, b) => `<!-- Altiport: static and low-speed thrust lowered to the manual's take-off distance -->
  ${a}
` + rows(THRUST) + b],
  ],
  'dr400-dauphin-set.xml': [
    // electrical.nas reads these and nothing sets them, so its whole bus stopped at the first pass.
    [/<movement-scale>0\.025<\/movement-scale>/, `$&
    <!-- Altiport: panel light knobs, read by electrical.nas -->
    <lighting>
      <instruments-norm n="0">0</instruments-norm>
      <instruments-norm n="1">0</instruments-norm>
      <instruments-norm n="2">0</instruments-norm>
    </lighting>`],
  ],
  'Nasal/dr400.nas': [
    [/  gui\.popupTip\("Now press \\"s\\" to start engine", 8\);\r?\n/, ''],
    [/var Shutdown = func\{/, `# Altiport: the whole start in one call, starter included, and the whole stop.
var Autostart = func {
  Startup();
  setprop("/controls/lighting/nav-lights", 1);
  setprop("/controls/lighting/strobe-lights", 1);
  setprop("/controls/engines/engine[0]/starter_cmd", 1);
  # the fuel pressure the engine waits for takes its first three seconds
  settimer(func setprop("/controls/engines/engine[0]/starter_cmd", 0), 7);
}
var Autostop = func {
  Shutdown();
  foreach (var name; ["nav-lights", "strobe-lights", "landing-lights", "taxi-lights"])
    setprop("/controls/lighting/" ~ name, 0);
  setprop("/controls/engines/engine[0]/starter_cmd", 0);
}

$&`],
  ],
};
for (const [name, edits] of Object.entries(files)) {
  const f = path.join(dir, name), o = f + '.orig'; if (!fs.existsSync(o)) fs.copyFileSync(f, o);
  // latin1 keeps the authors' French comments byte for byte.
  let s = fs.readFileSync(o, 'latin1'); if (!undo) for (const [find, put] of edits) { if (!find.test(s)) throw new Error(`${name}: ${find} not found, the author changed this file`); s = s.replace(find, put) }
  fs.writeFileSync(f, s, 'latin1'); console.log(`${name}: ${undo ? 'original' : edits.length + ' changes'}`);
}
