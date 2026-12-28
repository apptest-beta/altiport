// Makes FlightGear's Twin Otter start properly and fly to the published figures of the Series 300 (two PT6A-27, 12,500 lb).
// Safe to run again: it always starts from the untouched copies (*.orig).
//   node scripts/tune-dhc6.mjs          apply      node scripts/tune-dhc6.mjs undo      back to the authors' files
// The files are the dhc6 team's (GPL-2.0); each change carries a comment, as that licence asks. The figures aimed at
// (12,500 lb, standard day, sea level) and where they come from:
//   Limits: 1,536 ft-lb, T5 725 C, Ng 101.5 %, 2,110 rpm; minimum control speed 66 KCAS with flaps 10    EASA type certificate IM.A.575, issue 6
//   Over 50 ft in 1,200 ft (short field) or 1,490 ft; cruise 170, 181 and 182 KTAS at sea level, 5,000 and 10,000 ft    De Havilland Classic 300-G brochure
//   Climb 1,600 fpm on two engines    aerospaceweb.org/aircraft/commuter/dhc6      300 fpm on one    globalair.com
//   Best climb at 100 KIAS, on one engine 80 KIAS with flaps 10    pprune.org/tech-log/372165-number-twin-otter.html
//   Stall at 75, 68 and 58 KCAS with flaps 0, 10 and 37.5    pprune.org/4916627-post4.html (indicated; calibrated is 2 knots more)
import fs from 'node:fs'; import path from 'node:path';
const dir = path.resolve(import.meta.dirname, '../assets-src/aircraft/x-dhc6/dhc6'), undo = process.argv[2] === 'undo';
const E = (k, usual) => process.env[k] !== undefined ? +process.env[k] : usual;
const DEG = Math.PI / 180;

// --- Propeller: Hartzell T10282, three blades, 102 inches, worked out from its shape (blade elements and momentum theory). ---
// The generic tables were 73 % efficient in the cruise and gave no reverse thrust to speak of.
const D = 8.5;
const chord = x => x < .5 ? .5 + (x - .2) : x < .75 ? .8 - (x - .5) * .16 : .76 - (x - .75) * 1.1;
const twist = x => (Math.atan(.262 / x) - Math.atan(.262 / (30 / 51))) / DEG; // blade angles are quoted at 30 inches
function section(deg) { // lift and drag, attached below about 14 degrees and a flat plate beyond
  const attached = 1 / (1 + Math.exp((Math.abs(deg + 3) - 17) / 1.5)), lift = .1 * (deg + 3), a = deg * DEG;
  return [attached * lift + (1 - attached) * 1.1 * Math.sin(2 * a), attached * (.014 + .008 * lift * lift) + (1 - attached) * 1.8 * Math.sin(a) ** 2];
}
function propeller(blade, J) { // thrust and power coefficients, at one turn a second in air of density 1
  const V = J * D, parts = 40, dr = .4 * D / parts; let thrust = 0, torque = 0;
  for (let i = 0; i < parts; i++) {
    const x = .2 + .8 * (i + .5) / parts, r = x * D / 2, U = 2 * Math.PI * r;
    const at = w => { // forces for an induced speed w, and what the air stream can give for it, with the tip loss
      const phi = Math.atan2(V + w, U), W2 = (V + w) ** 2 + U * U, [cl, cd] = section(blade + twist(x) - phi / DEG), c = Math.cos(phi), s = Math.sin(phi), q = 1.5 * chord(x) * W2;
      const tip = Math.max(.05, 2 / Math.PI * Math.acos(Math.min(1, Math.exp(-1.5 * (1 - x) / (x * Math.max(.03, Math.abs(s)))))));
      return [q * (cl * c - cd * s), q * (cl * s + cd * c) * r, 4 * Math.PI * r * tip * Math.abs(V + w) * w];
    };
    let low = -3 * V - 60, high = 60; for (let k = 0; k < 60; k++) { const w = (low + high) / 2, [t, , air] = at(w); if (air > t) high = w; else low = w }
    const [t, q] = at((low + high) / 2); thrust += t * dr; torque += q * dr;
  }
  return [thrust / D ** 4, torque * 2 * Math.PI / D ** 5];
}
const BLADES = [-15, -8, 0, 8, 14, 18, 22, 26, 30, 35, 45, 60, 75, 87], ADVANCE = [0, .1, .2, .3, .4, .5, .6, .7, .8, .9, 1, 1.1, 1.2, 1.4, 1.6, 2, 3, 5, 10, 25, 60];
const prop = ADVANCE.map(J => BLADES.map(b => propeller(b, J)));
const propTable = k => '\n        ' + ' '.repeat(6) + BLADES.map(b => String(b).padStart(10)).join('') + '\n' + ADVANCE.map((J, i) => '        ' + J.toFixed(2).padStart(6) + prop[i].map(v => v[k].toFixed(4).padStart(10)).join('')).join('\n') + '\n        ';

// --- Wing: lift against angle of attack for each flap setting, from the published stall speeds. ---
// 75, 68 and 58 knots calibrated at 12,500 lb need 1.56, 1.90 and 2.61 of the whole aircraft; the tail pushes down a little.
const SLOPE = 5.5, FLAPS = [0, 10, 20, 30, 40], START = [.44, .82, 1.18, 1.5, 1.72], MOST = [E('CL0', 1.68), E('CL10', 2.02), E('CL20', 2.32), E('CL30', 2.58), E('CL40', 2.80)], BREAK = [.275, .26, .245, .23, .22];
const SOFT = .06;
function lift(a, f) {
  if (a > 1.5) return 0;
  const line = START[f] + SLOPE * a, top = MOST[f] - SOFT * Math.log(1 + Math.exp((MOST[f] - line) / SOFT)), low = -.8 + SOFT * Math.log(1 + Math.exp((line + .8) / SOFT));
  const past = Math.min(1, Math.max(0, (a - BREAK[f]) / .2)), fade = Math.max(0, (a - BREAK[f] - .2) * .55);
  return a > -.05 ? top * (1 - .3 * past * past * (3 - 2 * past)) * (1 - Math.min(1, fade)) : low;
}
const ANGLES = [-1.57, -.5, -.35, -.26, -.2, -.15, -.1, -.05, 0, .05, .1, .13, .16, .18, .2, .22, .24, .26, .28, .3, .33, .36, .4, .45, .5, .6, .8, 1.2, 1.57];
const wing = '\n' + ' '.repeat(40) + FLAPS.map(f => f.toFixed(1).padStart(8)).join('') + '\n' + ANGLES.map(a => ' '.repeat(32) + a.toFixed(4).padStart(8) + FLAPS.map((_, f) => (a < -1 ? 0 : lift(a, f)).toFixed(4).padStart(8)).join('')).join('\n') + '\n' + ' '.repeat(28);

const CD0 = E('CD0', .037), CDI = E('CDI', .0395), CNB = E('CNB', .1), CLB = E('CLB', -.08);
const FUEL = `
                                     0  10000  20000  30000
                        0            0      0      0      0
                        12           0      0      0      0
                        52       .0306  .0245  .0190  .0140
                        75       .0417  .0333  .0250  .0180
                        90       .0625  .0500  .0375  .0265
                        96       .0833  .0667  .0500  .0355
                        101.5    .1036  .0840  .0640  .0450
                        `;
const oilTemperature = n => `
    <!-- Altiport: nothing drove the oil temperature gauges. 75 C at full power, some minutes to warm up. -->
    <filter>
        <name>Oil temperature ${n + 1}</name>
        <type>exponential</type>
        <filter-time>60</filter-time>
        <input>
            <expression>
                <table>
                    <property>engines/engine[${n}]/n1</property>
                    <entry><ind>  0</ind><dep>15</dep></entry>
                    <entry><ind> 52</ind><dep>60</dep></entry>
                    <entry><ind>102</ind><dep>75</dep></entry>
                </table>
            </expression>
        </input>
        <output>instrumentation/engine-instruments/oil-temp[${n}]/indicated-temp-degc</output>
    </filter>`;

// The scripts start their endless loops each time the aircraft is placed; every placement added one more of each.
const once = name => [new RegExp(`setlistener\\("/?sim/signals/fdm-initialized", ?${name} ?\\);`), `# Altiport: the loop starts once, not at every placement\nsetlistener("/sim/signals/fdm-initialized", (func { var begun = 0; return func { if (!begun) { begun = 1; ${name}(); } } })());`];
const files = {
  'dhc6jsb.xml': [
    // The moment data (University of Illinois) belong to the quarter chord, station 207.7. The lift acted at 48 % of the chord.
    // They were taken about the centre of gravity's height too, so the drag of the high wing is already in them.
    [/(<location name="AERORP" unit="IN">\s*<x>) 225\.7 (<\/x>[\s\S]*?<z>) {2}47\.0 (<\/z>)/, '$1 207.7 $2   0.0 $3 <!-- Altiport: was 225.7, 48 % of the chord, and 47 -->'],
    // With full tanks the default load was 12,842 lb with the centre of gravity at 228, both outside the certified limits.
    [/<weight unit="LBS"> 800 <\/weight>/, '<weight unit="LBS"> 1400 </weight> <!-- Altiport: was 800 -->'],
    [/<weight unit="LBS"> 1200 <\/weight>/, '<weight unit="LBS"> 500 </weight> <!-- Altiport: was 1200 -->'],
    [/<weight unit="LBS"> 500 <\/weight>(\s*<location name="POINTMASS" unit="IN">\s*<x> 384\.0)/, '<weight unit="LBS"> 0 </weight> <!-- Altiport: was 500 -->$1'],
    [/<aerodynamics>/, `<!-- Altiport: the stall warning sounds at 85 % of the greatest angle, some six knots before the stall with any flap -->
    <system name="Stall warning">
        <channel name="Vane">
            <fcs_function name="aero/stall-warning-angle">
                <function>
                    <table>
                        <independentVar>fcs/flap-pos-deg</independentVar>
                        <tableData>
                             0.0  0.200
                            10.0  0.167
                            20.0  0.145
                            37.5  0.124
                        </tableData>
                    </table>
                </function>
                <output>aero/alpha-max-rad</output>
            </fcs_function>
        </channel>
    </system>

    $&

        <alphalimits unit="RAD">
            <min> -0.20 </min>
            <max>  0.200 </max>
        </alphalimits>`],
    [/-0\.2600\s+0\.0580\s+0\.0000\s+0\.0488\s+0\.2600\s+0\.0580\s+1\.5700\s+1\.6590/, `-0.2600	${(CD0 + .009).toFixed(4)}
                                 0.0000	${CD0}
                                 0.2200	${(CD0 + .006).toFixed(4)}
                                 0.2800	0.0750
                                 0.3500	0.1700
                                 0.5200	0.4200
                                 1.5700	1.6590
                                <!-- Altiport: was 0.0488 at zero, fitted to 170 knots at sea level, and no drag rise in the stall -->`],
    [/<value>0\.0390<\/value>/, `<value>${CDI}</value> <!-- Altiport: was 0.039 -->`],
    [/<property>fcs\/flap-pos-norm<\/property>\s*<value>0\.0350<\/value>/, `<!-- Altiport: was 0.035 for full flaps, little for slotted flaps over the whole span -->
                    <table>
                        <independentVar>fcs/flap-pos-deg</independentVar>
                        <tableData>
                             0.0  0.000
                            10.0  0.008
                            20.0  0.025
                            37.5  ${E('CDF', .075)}
                        </tableData>
                    </table>`],
    [/<property>fcs\/elevator-pos-norm<\/property>(\s*<value>0\.0350)/, '<property>fcs/elevator-pos-norm</property> <!-- Altiport: squared; up elevator pushed the aircraft forward -->\n                    <property>fcs/elevator-pos-norm</property>$1'],
    // JSBSim gives a stopped propeller no force at all; edge on, blades and dead nacelle still have about 1.5 square feet of drag.
    [/<function name="aero\/coefficient\/CDsb">/, `<function name="aero/coefficient/CDfeathered">
                <description>Altiport: drag of feathered propellers</description>
                <product>
                    <property>aero/qbar-psf</property>
                    <property>metrics/Sw-sqft</property>
                    <value>0.0035</value>
                    <sum>${[0, 1].map(n => `
                        <table>
                            <independentVar>propulsion/engine[${n}]/blade-angle</independentVar>
                            <tableData>
                                70  0
                                85  1
                            </tableData>
                        </table>`).join('')}
                    </sum>
                </product>
            </function>
            $&`],
    [/0\.2600 0\.0500(\s*)1\.5700 1\.2300/, '0.0873 0.0060$10.1745 0.0230$10.2600 0.0500$11.5700 1.2300 <!-- Altiport: grows with the square, was a straight line from zero -->'],
    [/(name="aero\/coefficient\/CLalpha">[\s\S]*?<table>\s*)<independentVar>aero\/alpha-rad<\/independentVar>(\s*<tableData>)[\s\S]*?(<\/tableData>)/, (_, a, b, c) => `${a}<!-- Altiport: refitted to the published stall speeds, flaps included; the most it gave was 1.16 -->\n                            <independentVar lookup="row">aero/alpha-rad</independentVar>\n                            <independentVar lookup="column">fcs/flap-pos-deg</independentVar>${b}${wing}${c}`],
    [/<function name="aero\/coefficient\/dCLflap">[\s\S]*?<\/function>/, '<!-- Altiport: the lift of the flaps is part of the table above -->'],
    // The table was symmetric: a sideslip from either side rolled the same way. This is the University of Illinois figure.
    [/<table>\s*<independentVar lookup="row">aero\/beta-rad<\/independentVar>\s*<independentVar lookup="column">aero\/alpha-rad<\/independentVar>[\s\S]*?<\/table>/, `<property>aero/beta-rad</property>\n                    <value>${CLB}</value> <!-- Altiport: was a table with the same sign on both sides -->`],
    // Flap lift acts behind the quarter chord, and the real aircraft's trim tab moves with the flaps. Without either, full flaps and
    // full power lifted the nose against the stick held fully forward.
    [/<function name="aero\/coefficient\/CmT">/, `<function name="aero/coefficient/CmFlaps">
                <description>Altiport: pitching moment of the flaps and their trim tab</description>
                <product>
                    <property>aero/qbar-psf</property>
                    <property>metrics/Sw-sqft</property>
                    <property>metrics/cbarw-ft</property>
                    <table>
                        <independentVar>fcs/flap-pos-deg</independentVar>
                        <tableData>
                             0.0   0.00
                            10.0  -0.06
                            20.0  -0.12
                            37.5  ${E('CMF', -.22)}
                        </tableData>
                    </table>
                </product>
            </function>
            $&`],
    // Ten times what any aircraft has: the rudder could not move the nose.
    [/(name="aero\/coefficient\/Cnb">[\s\S]*?)<table>[\s\S]*?<\/table>/, `$1<value>${CNB}</value> <!-- Altiport: was a table from 0.5 to 3.2 -->`],
  ],
  'Engines/HARTZELL-T10282H.xml': [
    [/<ct_factor>            0\.8 <\/ct_factor>/, '<ct_factor>            1.0 </ct_factor> <!-- Altiport: was 0.8, the tables below are whole -->'],
    [/(<table name="C_THRUST" type="internal">\s*<tableData>)[\s\S]*?(<\/tableData>)/, (_, a, b) => `<!-- Altiport: both tables worked out from the blade's shape, see scripts/tune-dhc6.mjs -->\n    ${a}${propTable(0)}${b}`],
    [/(<table name="C_POWER" type="internal">\s*<tableData>)[\s\S]*?(<\/tableData>)/, (_, a, b) => a + propTable(1) + b],
    // The tips run at Mach 0.84 on the ground and 0.92 in the cruise; the losses began too early for these thin blades.
    [/0\.85   1\.0\s+1\.05   0\.8/, '0.90   1.0\n            1.05   0.85\n            <!-- Altiport: was 0.85 to 1.05 and 0.8 -->'],
    [/0\.85   1\.0\s+1\.05   1\.8/, '0.90   1.0\n            1.05   1.5\n            <!-- Altiport: was 0.85 to 1.05 and 1.8 -->'],
  ],
  'Engines/PT6A-27.xml': [
    [/<maxn1>                        96\.0  <\/maxn1>\s*/, ''],
    // The standard-day pressure at sea level never changes, so the engine kept its power at every height.
    [/atmosphere\/P-sl-psf/, 'atmosphere/P-psf'],
    // The engine is held to 620 hp up to 22 C, so on a standard day it has some seven per cent in hand; that shows in the cruise at height.
    [/(<function name="EnginePowerVC">)(\s*<table>[\s\S]*?<\/table>)/, '$1\n        <product>\n        <value>1.07</value> <!-- Altiport: flat-rated engine -->$2\n        </product>'],
    [/<psfc unit="LBS\/HR\/HP">         0\.74 <\/psfc>/, '<psfc unit="LBS/HR/HP">         0.602 </psfc> <!-- Altiport: was 0.74 -->'],
  ],
  'Systems/Fuel.xml': [0, 1].map(() => [/<tableData>\s*0\s+30000[\s\S]*?0\.12778\s+0\.11712\s*/, `<!-- Altiport: burnt a third of the real fuel at idle and a quarter too much at full power -->\n                        <tableData>${FUEL}`]),
  // With the old tables reverse took hardly any power, so the lever was cut to 37 %. The engine file's own 91 % limit is enough.
  'Systems/Engine.xml': [0, 1].map(() => [/<test value="0\.37">/, '<!-- Altiport: was 0.37 --><test value="1.0">']),
  // Six degrees of nose wheel from the pedals is right at speed and hopeless on a taxiway; there is no tiller to hold here.
  'Systems/Landing_Gear.xml': [
    [/(<property>\/controls\/flight\/rudder<\/property>\s*)<value>6<\/value>/, `$1<!-- Altiport: was 6 degrees at any speed; this stands in for the tiller when taxiing -->
                            <table>
                                <independentVar lookup="row">velocities/vg-fps</independentVar>
                                <tableData>
                                      0  50
                                     12  40
                                     30  15
                                     50   6
                                    120   3
                                </tableData>
                            </table>`],
  ],
  // The coefficient of a stopped propeller has no meaning and grows without end: one engine out put the nose down against full elevator.
  'Systems/Propulsion.xml': ['left', 'right'].map(side => [new RegExp(`<output>systems/propulsion/thrust-coefficient-${side}</output>`), `<clipto><min>0</min><max>0.25</max></clipto> <!-- Altiport: was without limits -->\n            $&`]),
  'Config/dhc6-controls.xml': [[/<tiller-enabled type="bool">1</, '<!-- Altiport: the pedals steer --><tiller-enabled type="bool">0<']],
  'Systems/instruments.xml': [[/\s*<\/PropertyList>\s*$/, `\n${oilTemperature(0)}\n${oilTemperature(1)}\n\n</PropertyList>\n`]],
  // Feathering is the propeller's own business; this also pulled the propeller levers back, during every start.
  'Nasal/auto-feather.nas': [[/\s*interpolate\("controls\/engines\/engine\[0\]\/propeller-pitch",0,2\);/, ''], [/\s*interpolate\("controls\/engines\/engine\[1\]\/propeller-pitch",0,2\);/, ''], once('autoFeather')],
  // The flight model already gives the torque in flight; this added 17 psi on the gauge at full speed.
  'Nasal/torque.nas': [[/var ias_effect = .*;/, 'var ias_effect = 0; # Altiport: the flight model already has it'], once('torque')],
  'Nasal/Electrical.nas': [
    [/settimer\(update_electrical,5\);/, 'if (!running) { running = 1; settimer(update_electrical, 0.3); } # Altiport: once, and without the five dark seconds'],
    [/setlistener\("\/sim\/signals\/fdm-initialized", func \{/, 'var running = 0;\n$&'],
    [/Amps\.setValue\(load, dt\);/, 'Amps.setValue(load);'],
    // One missing value stops the whole loop; the generators' speed is not there in the first moments.
    [/m\.rpm_source =  props\.globals\.getNode\(src,1\);/, 'm.rpm_source =  props.globals.initNode(src, 0, "DOUBLE");'],
  ],
  'Nasal/systems.nas': [
    [/^/, `# Altiport: read by the GPS and the emergency beacon before anything sets them
props.globals.initNode("instrumentation/gps/magnetic-bug-error-deg", 0, "DOUBLE");
props.globals.initNode("instrumentation/gps/indicated-ground-speed-kt", 0, "DOUBLE");
if (getprop("sim/multiplay/callsign") == nil) setprop("sim/multiplay/callsign", "F-ALTI");
`],
    [/settimer\(update_systems, 1\.1\);\s*settimer\(annunciators, 1\.2\);/, `if (!begun) { begun = 1; settimer(update_systems, 1.1); settimer(annunciators, 1.2);
        # Altiport: JSBSim leaves the temperature of a new engine undefined, and the GPS stopped for good when it could not write its file
        for (var i = 0; i < 2; i += 1) { setprop("fdm/jsbsim/propulsion/engine[" ~ i ~ "]/engtemp-c", 15); setprop("fdm/jsbsim/propulsion/engine[" ~ i ~ "]/itt-c", 15); }
        if (contains(globals, "garmin196")) globals["garmin196"].save_parameters = func {};
    } # Altiport: once`],
    [/setlistener\("\/sim\/signals\/fdm-initialized", func \{\s*FDM=/, 'var begun = 0;\n$&'],
    [/initNode\("controls\/electric\/caution-test"\)/, 'initNode("controls/electric/caution-test", 0, "DOUBLE")'],
    [/initNode\("systems\/electrical\/volts"\)/, 'initNode("systems/electrical/volts", 0, "DOUBLE")'],
    [/thisalt = test\.getValue\(\);/, 'thisalt = test.getValue();\n     if (thisalt == nil) return; # Altiport: no value before the first look'],
    [/getprop\("\/instrumentation\/altimeter\/decision-height"\);/, 'getprop("/instrumentation/altimeter/decision-height") or 0;'],
    [/getprop\("velocities\/vertical-speed-fps"\);/, '(getprop("velocities/vertical-speed-fps") or 0.001);'],
  ],
  'Nasal/flightdirector.nas': [[/settimer\(update, 5\);/, 'if (!begun) { begun = 1; settimer(update, 5); } # Altiport: once'], [/setlistener\("sim\/signals\/fdm-initialized", func \{/, 'var begun = 0;\n$&']],
  'Nasal/als-taxi-lights.nas': [once('als_taxi_light')], 'Nasal/beta-range.nas': [once('betaRange')], 'Nasal/cabin-light.nas': [once('cabinLight')], 'Nasal/direction-gyro.nas': [once('gyro')],
  'Nasal/earth-rate.nas': ['earthRate', 'transportWander'].map(once), 'Nasal/failures.nas': ['sands_stones', 'pitot_fail', 'prop_icing', 'apDisable'].map(once), 'Nasal/fltcomp-light.nas': [once('fltcompLight')],
  'Nasal/groundsteering.nas': [once('groundsteering')], 'Nasal/overhead-light.nas': [once('overheadLight')], 'Nasal/printGforce.nas': [once('printGforce')], 'Nasal/smoothAnimate.nas': [once('smoothAnimate')],
  'Nasal/spool-downgrader.nas': [once('spoolDowngrade')], 'Nasal/t5.nas': [once('t5')], 'Nasal/thrust-reverse.nas': ['L_reverse', 'R_reverse'].map(once), 'Nasal/tooltips.nas': ['RadarAlt', 'TorquePressure'].map(once),
  'Nasal/views.nas': [once('birds_eye_view')], 'Nasal/vor-ils-catch.nas': [once('catch')], 'Nasal/weather-effects.nas': ['rain_effects', 'fog_effects', 'isWarmer', 'frost_effects', 'wipers'].map(once),
};
for (const [name, edits] of Object.entries(files)) {
  const f = path.join(dir, name), o = f + '.orig'; if (!fs.existsSync(o)) fs.copyFileSync(f, o);
  let s = fs.readFileSync(o, 'utf8'); if (!undo) for (const [find, put] of edits) { if (!find.test(s)) throw new Error(`${name}: ${find} not found, the author changed this file`); s = s.replace(find, put) }
  fs.writeFileSync(f, s);
}
console.log(undo ? 'the authors\' files are back' : `${Object.keys(files).length} files changed`);
