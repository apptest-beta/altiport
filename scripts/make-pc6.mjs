// Gives FlightGear's Pilatus PC-6/B2-H4 Turbo Porter (Detlef Faber, Jean-Pierre Cheney, GPL-2.0) a JSBSim flight model and a real turbine.
// Safe to run again: it always starts from the untouched copies (*.orig).      node scripts/make-pc6.mjs [undo]
// Places of wheels, seats, tanks and surfaces come from the authors' own files. The figures aimed at (2,800 kg, standard day, sea level):
//   Wing 30.15 m2, span 15.87 m; empty 1,270 kg; 550 shp at 2,000 rpm; stall 52 KCAS with full flaps, 58 clean; climb 1,010 fpm; cruise 125 KTAS at
//   10,000 ft; take-off roll 197 m, 440 m over 50 ft; landing roll 127 m, 315 m over 50 ft; never above 151 KCAS, flaps 95      Pilatus PC-6 brochure
// Climb and cruise each give the drag, and both say 0.07 at no lift: a square fuselage, struts and big wheels.
import fs from 'node:fs'; import path from 'node:path';
const root = path.resolve(import.meta.dirname, '../assets-src/aircraft'), dir = path.join(root, 'x-PC-6/PC-6'), otter = path.join(root, 'x-dhc6/dhc6/Engines'), undo = process.argv[2] === 'undo';
const E = (k, usual) => process.env[k] !== undefined ? +process.env[k] : usual;
const put = (f, s) => { f = path.join(dir, f); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, s) };
const at = (x, y, z) => `<location unit="M"><x> ${x} </x><y> ${y} </y><z> ${z} </z></location>`; // metres behind, right of and above the authors' zero

// --- Lift against angle of attack for each flap setting ---
const FLAPS = [0, 14, 28, 38], START = [.45, .85, 1.2, 1.4], MOST = [E('CL0', 1.75), E('CL14', 1.98), E('CL28', 2.15), E('CL38', 2.27)], BREAK = [.29, .265, .245, .23], SLOPE = 5, SOFT = .06;
function lift(a, f) {
  if (Math.abs(a) > 1.5) return 0;
  const line = START[f] + SLOPE * a, top = MOST[f] - SOFT * Math.log(1 + Math.exp((MOST[f] - line) / SOFT)), low = -.8 + SOFT * Math.log(1 + Math.exp((line + .8) / SOFT));
  const past = Math.min(1, Math.max(0, (a - BREAK[f]) / .2)), fade = Math.max(0, (a - BREAK[f] - .2) * .55);
  return a > -.05 ? top * (1 - .28 * past * past * (3 - 2 * past)) * (1 - Math.min(1, fade)) : low;
}
const ANGLES = [-1.57, -.5, -.35, -.26, -.2, -.15, -.1, -.05, 0, .05, .1, .13, .16, .18, .2, .22, .24, .26, .28, .3, .33, .36, .4, .45, .5, .6, .8, 1.2, 1.57];
const wing = '\n        ' + FLAPS.map(f => f.toFixed(1).padStart(9)).join('') + '\n' + ANGLES.map(a => a.toFixed(3).padStart(8) + FLAPS.map((_, f) => lift(a, f).toFixed(4).padStart(9)).join('')).join('\n') + '\n';

const p = n => `<property>${n}</property>`, v = n => `<value>${n}</value>`, table = (x, rows) => `<table><independentVar>${x}</independentVar><tableData>\n${rows.map(r => r.join(' ')).join('\n')}\n</tableData></table>`;
const f = (name, ...parts) => `    <function name="aero/coefficient/${name}"><product>${parts.join('')}</product></function>\n`;
const Q = p('aero/qbar-psf') + p('metrics/Sw-sqft'), TAIL = p('aero/qtail-psf') + p('metrics/Sw-sqft'), C = p('metrics/cbarw-ft'), B = p('metrics/bw-ft'), HALF_C = p('aero/ci2vel'), HALF_B = p('aero/bi2vel');
const wheel = (name, place, spring, damp, grip, steer, brake) => `    <contact type="BOGEY" name="${name}">${at(...place)}<static_friction> ${grip} </static_friction><dynamic_friction> ${(grip * .85).toFixed(2)} </dynamic_friction><rolling_friction> 0.03 </rolling_friction>
      <spring_coeff unit="LBS/FT"> ${spring} </spring_coeff><damping_coeff unit="LBS/FT/SEC"> ${damp} </damping_coeff><max_steer unit="DEG"> ${steer} </max_steer><brake_group> ${brake} </brake_group><retractable> 0 </retractable></contact>\n`;
const body = (name, ...place) => `    <contact type="STRUCTURE" name="${name}">${at(...place)}<static_friction> 0.6 </static_friction><dynamic_friction> 0.5 </dynamic_friction><spring_coeff unit="LBS/FT"> 12000 </spring_coeff><damping_coeff unit="LBS/FT/SEC"> 2000 </damping_coeff></contact>\n`;
const person = (name, lb, ...place) => `    <pointmass name="${name}"><weight unit="LBS"> ${lb} </weight>${at(...place).replace('<location', '<location name="POINTMASS"')}</pointmass>\n`;
const tank = (n, y) => `    <tank type="FUEL" number="${n}">${at(4.15, y, .82)}<capacity unit="LBS"> 567.7 </capacity><contents unit="LBS"> 380 </contents><density unit="LBS/GAL"> 6.74 </density><type> JET-A1 </type></tank>\n`;

const model = `<?xml version="1.0"?>
<!-- Altiport: written by scripts/make-pc6.mjs, which also says where the figures come from. GPL-2.0 like the aircraft it belongs to. -->
<fdm_config name="PC-6/B2-H4" version="2.0" release="BETA">
  <fileheader><author> Altiport </author><filecreationdate> 2026-12-26 </filecreationdate><version> 1 </version><description> Pilatus PC-6/B2-H4 Turbo Porter </description></fileheader>
  <metrics>
    <wingarea unit="M2"> 30.15 </wingarea><wingspan unit="M"> 15.87 </wingspan><chord unit="M"> 1.90 </chord>
    <htailarea unit="M2"> 6.1 </htailarea><htailarm unit="M"> 5.7 </htailarm><vtailarea unit="M2"> 2.6 </vtailarea><vtailarm unit="M"> 5.2 </vtailarm>
    ${at(4.0, 0, .5).replace('<location', '<location name="AERORP"')}${at(3.7, -.265, .69).replace('<location', '<location name="EYEPOINT"')}${at(0, 0, 0).replace('<location', '<location name="VRP"')}
  </metrics>
  <mass_balance>
    <ixx unit="SLUG*FT2"> 3700 </ixx><iyy unit="SLUG*FT2"> 4600 </iyy><izz unit="SLUG*FT2"> 7600 </izz><emptywt unit="LBS"> 2800 </emptywt>
    ${at(3.78, 0, .05).replace('<location', '<location name="CG"')}
${person('Pilot', 190, 3.54, -.28, 0)}${person('Front seat', 0, 3.54, .28, 0)}${person('Cabin', 520, 4.7, 0, -.1)}${person('Baggage', 0, 5.9, 0, -.1)}  </mass_balance>
  <ground_reactions>
${wheel('LEFT_MAIN', [3.195, -1.5, -1.65], 9600, 1100, .5, 0, 'LEFT')}${wheel('RIGHT_MAIN', [3.195, 1.5, -1.65], 9600, 1100, .5, 0, 'RIGHT')}${wheel('TAIL', [10.75, 0, -.47], 4000, 300, .6, 45, 'NONE')}${body('LEFT_TIP', 4.4, -7.9, .95)}${body('RIGHT_TIP', 4.4, 7.9, .95)}${body('PROPELLER', .1, 0, -1.2)}${body('BELLY', 5.5, 0, -.85)}${body('FIN', 10.6, 0, 2.0)}${body('CABIN_ROOF', 4.2, 0, 1.1)}  </ground_reactions>
  <propulsion>
    <engine file="PT6A-27-B2H4">${at(.6, 0, 0)}<orient unit="DEG"><roll> 0 </roll><pitch> 0 </pitch><yaw> 0 </yaw></orient><feed> 0 </feed><feed> 1 </feed>
      <thruster file="HARTZELL-T10178C">${at(.1, 0, 0)}<orient unit="DEG"><roll> 0 </roll><pitch> -2 </pitch><yaw> 0 </yaw></orient><p_factor> 8 </p_factor><sense> 1 </sense></thruster></engine>
${tank(0, -3.4)}${tank(1, 3.4)}  </propulsion>
  <flight_control name="FCS: PC-6">
    <channel name="Pitch">
      <!-- The real stick grows heavy as it is moved; keys and light joysticks do not, so the first part of the travel moves the elevator less. -->
      <fcs_function name="fcs/elevator-control"><function>${table('fcs/elevator-cmd-norm', [[-1, -.45], [-.6, -.2], [-.3, -.08], [0, 0], [.3, .06], [.6, .14], [1, .3]])}</function><output>fcs/elevator-pos-rad</output></fcs_function>
      <pure_gain name="fcs/elevator-pos-norm"><input>fcs/elevator-cmd-norm</input><gain> 1 </gain><clipto><min> -1 </min><max> 1 </max></clipto></pure_gain>
    </channel>
    <channel name="Roll">
      <summer name="fcs/roll-sum"><input>fcs/aileron-cmd-norm</input><input>fcs/roll-trim-cmd-norm</input><clipto><min> -1 </min><max> 1 </max></clipto></summer>
      <aerosurface_scale name="fcs/left-aileron-control"><input>fcs/roll-sum</input><range><min> -0.35 </min><max> 0.35 </max></range><output>fcs/left-aileron-pos-rad</output></aerosurface_scale>
      <aerosurface_scale name="fcs/right-aileron-control"><input>-fcs/roll-sum</input><range><min> -0.35 </min><max> 0.35 </max></range><output>fcs/right-aileron-pos-rad</output></aerosurface_scale>
      <pure_gain name="fcs/left-aileron-pos-norm"><input>fcs/roll-sum</input><gain> 1 </gain></pure_gain>
      <pure_gain name="fcs/right-aileron-pos-norm"><input>-fcs/roll-sum</input><gain> 1 </gain></pure_gain>
    </channel>
    <channel name="Yaw">
      <summer name="fcs/yaw-sum"><input>fcs/rudder-cmd-norm</input><input>fcs/yaw-trim-cmd-norm</input><clipto><min> -1 </min><max> 1 </max></clipto></summer>
      <aerosurface_scale name="fcs/rudder-control"><input>fcs/yaw-sum</input><range><min> -0.5 </min><max> 0.5 </max></range><output>fcs/rudder-pos-rad</output></aerosurface_scale>
      <pure_gain name="fcs/rudder-pos-norm"><input>fcs/yaw-sum</input><gain> 1 </gain></pure_gain>
      <!-- The tail wheel follows the pedals through springs: far when taxiing, hardly at speed. It swings the tail, so it turns the other way. -->
      <fcs_function name="fcs/tail-wheel"><function><product><value> -1 </value><property>fcs/steer-cmd-norm</property>${table('velocities/vg-fps', [[0, 45], [15, 35], [35, 14], [60, 6], [120, 3]])}</product></function><output>fcs/steer-pos-deg[2]</output></fcs_function>
    </channel>
    <channel name="Flaps">
      <kinematic name="fcs/flaps-control"><input>fcs/flap-cmd-norm</input><traverse><setting><position> 0 </position><time> 0 </time></setting><setting><position> 38 </position><time> 8 </time></setting></traverse><output>fcs/flap-pos-deg</output></kinematic>
      <aerosurface_scale name="fcs/flap-norm"><input>fcs/flap-pos-deg</input><domain><min> 0 </min><max> 38 </max></domain><range><min> 0 </min><max> 1 </max></range><output>fcs/flap-pos-norm</output></aerosurface_scale>
    </channel>
    <!-- The horn sounds some six knots before the stall with any flap. -->
    <channel name="Stall warning"><fcs_function name="aero/stall-warning-angle"><function>${table('fcs/flap-pos-deg', [[0, .215], [14, .185], [28, .163], [38, .148]])}</function><output>aero/alpha-max-rad</output></fcs_function></channel>
  </flight_control>
  <aerodynamics>
    <alphalimits unit="RAD"><min> -0.20 </min><max> 0.215 </max></alphalimits>
    <!-- Elevator and rudder stand in the propeller's stream, so they work before the aircraft moves. -->
    <function name="aero/qtail-psf"><sum><product>${v(.4)}${p('aero/qbar-psf')}</product><product>${v(.3)}${p('atmosphere/rho-slugs_ft3')}<pow><max><value> 0 </value><sum>${p('velocities/vt-fps')}<product>${v(1.6)}${p('propulsion/engine/prop-induced-velocity_fps')}</product></sum></max>${v(2)}</pow></product></sum></function>
    <function name="aero/ground-effect">${table('aero/h_b-mac-ft', [[0, .5], [.1, .6], [.2, .74], [.4, .88], [.7, .96], [1.1, 1]])}</function>
   <axis name="DRAG">
${f('CD0', Q, table('aero/alpha-rad', [[-1.57, 1.6], [-.26, E('CD0', .07) + .02], [0, E('CD0', .07)], [.2, E('CD0', .07) + .004], [.28, .11], [.36, .2], [.52, .42], [1.57, 1.6]]))}${f('CDi', Q, p('aero/cl-squared'), p('aero/ground-effect'), v(E('CDI', .05)))}${f('CDflap', Q, table('fcs/flap-pos-deg', [[0, 0], [14, .012], [28, .04], [38, E('CDF', .08)]]))}${f('CDbeta', Q, table('aero/beta-rad', [[-1.57, 1.2], [-.26, .05], [0, 0], [.26, .05], [1.57, 1.2]]))}   </axis>
   <axis name="SIDE">
${f('CYb', Q, p('aero/beta-rad'), v(-.6))}${f('CYdr', TAIL, p('fcs/rudder-pos-rad'), v(.16))}   </axis>
   <axis name="LIFT">
${f('CLalpha', Q, `<table><independentVar lookup="row">aero/alpha-rad</independentVar><independentVar lookup="column">fcs/flap-pos-deg</independentVar><tableData>${wing}</tableData></table>`)}${f('CLq', Q, HALF_C, p('velocities/q-aero-rad_sec'), v(4))}${f('CLde', TAIL, p('fcs/elevator-pos-rad'), v(.35))}   </axis>
   <axis name="ROLL">
${f('Clb', Q, B, p('aero/beta-rad'), v(-.08))}${f('Clp', Q, B, HALF_B, p('velocities/p-aero-rad_sec'), v(-.5))}${f('Clr', Q, B, HALF_B, p('velocities/r-aero-rad_sec'), v(.18))}${f('Clda', Q, B, p('fcs/left-aileron-pos-rad'), v(.15))}${f('Cldr', TAIL, B, p('fcs/rudder-pos-rad'), v(.008))}   </axis>
   <axis name="PITCH">
${f('Cm0', Q, C, v(E('CM0', 0)))}${f('Cmalpha', Q, C, `<sin>${p('aero/alpha-rad')}</sin>`, v(E('CMA', -1.05)))}${f('Cmq', Q, C, HALF_C, p('velocities/q-aero-rad_sec'), v(-15))}${f('Cmadot', Q, C, HALF_C, p('aero/alphadot-rad_sec'), v(-5))}${f('Cmde', TAIL, C, p('fcs/elevator-pos-rad'), v(-1.15))}${f('Cmtrim', Q, C, p('fcs/pitch-trim-cmd-norm'), v(-.45))}${f('Cmflap', Q, C, table('fcs/flap-pos-deg', [[0, 0], [14, -.05], [28, -.1], [38, E('CMF', -.13)]]))}   </axis>
   <axis name="YAW">
${f('Cnb', Q, B, p('aero/beta-rad'), v(.065))}${f('Cnr', Q, B, HALF_B, p('velocities/r-aero-rad_sec'), v(-.09))}${f('Cnp', Q, B, HALF_B, p('velocities/p-aero-rad_sec'), v(-.03))}${f('Cnda', Q, B, p('fcs/left-aileron-pos-rad'), v(-.012))}${f('Cndr', TAIL, B, p('fcs/rudder-pos-rad'), v(-.055))}    <!-- In reverse the air is blown forward and never meets the fin. Otherwise the stream turns with the propeller and pushes the fin to the right: the nose goes left at low speed and high power. -->
    <function name="aero/moment/swirl"><product>${v(-.5)}<max><value> 0 </value>${p('propulsion/engine/thrust-lbs')}</max>${table('velocities/vt-fps', [[0, 1], [200, .2], [300, .05]])}</product></function>
   </axis>
  </aerodynamics>
</fdm_config>
`;

// --- The turbine: the Twin Otter's PT6A-27, held to 550 hp here, on nearly the same propeller, one inch smaller and slower. ---
const swap = (s, pairs) => { for (const [a, b] of pairs) { if (!(a instanceof RegExp ? a.test(s) : s.includes(a))) throw new Error(`${a} not found`); s = s.replace(a, b) } return s };
const engine = () => swap(fs.readFileSync(path.join(otter, 'PT6A-27.xml'), 'utf8'), [['<turboprop_engine name="PT6A-27">', '<!-- Altiport: copied by scripts/make-pc6.mjs, held to 550 hp at 2,000 rpm -->\n<turboprop_engine name="PT6A-27-B2H4">'], [/<maxpower unit="HP">\s*620\.0/, '<maxpower unit="HP"> 550.0'], [/<ielumaxtorque unit="FT\*LB"> 1536\.0/, '<ielumaxtorque unit="FT*LB"> 1500.0']]);
const propeller = () => swap(fs.readFileSync(path.join(otter, 'HARTZELL-T10282H.xml'), 'utf8'), [['name="HARTZELL-T10282H">', 'name="HARTZELL-T10178C">'], [/<diameter unit="IN"> 102/, '<diameter unit="IN"> 101'], [/<minrpm>\s*1650/, '<minrpm> 1500'], [/<maxrpm>\s*2110/, '<maxrpm> 2000']]);

// --- What the cockpit reads and moves, joined to that turbine. It takes the place of the authors' own engine script. ---
const script = `# Altiport: joins the cockpit's own engine properties to the JSBSim turbine. Written by scripts/make-pc6.mjs.
var N = func(path, value = 0) { props.globals.initNode(path, value, "DOUBLE") };
var T = "/engines/pt6a/"; var J = "/engines/engine[0]/"; var K = "/controls/engines/engine[0]/";
var engine = {
	condition: N(T ~ "condition"), lever: N(T ~ "propeller-pitch-lever"), pitch: N(T ~ "propeller-pitch"), press: N(T ~ "fuel_press"), flow: N(T ~ "fuel_flow"), rpm: N(T ~ "prop_rpm"), torque: N(T ~ "prop_torque"),
	turbine: N(T ~ "turbine_rpm"), percent: N(T ~ "turbine_percent_rpm"), itt: N(T ~ "turbine_itt"), psi: N(T ~ "oil_psi"), temp: N(T ~ "oil_temp"), power: N(T ~ "power-lever", 0.42), power_reverse: N(T ~ "power_reverse"),
	running: props.globals.getNode(T ~ "running", 1), starting: props.globals.getNode(T ~ "starting", 1), ignition: props.globals.getNode(T ~ "ignition", 1),
	autostart: func {
		setprop("/consumables/fuel/switch-position", 1); setprop("/controls/flight/wing_destroyed", 0);
		foreach (var s; ["battery", "generator", "bat_bus", "gen_bus", "light_beacon", "light_position", "light_strobe"]) setprop("/controls/switches/" ~ s ~ "-click", 1);
		foreach (var s; ["starter", "ignition", "aux_fuel_pump"]) setprop("/controls/switches/" ~ s ~ "-click", 0);
		me.condition.setValue(2); me.lever.setValue(1); setprop(K ~ "throttle", 0); setprop(K ~ "reverser", 0);
		setprop(K ~ "cutoff", 0); setprop(K ~ "propeller-pitch", 1); setprop(K ~ "propeller-feather", 0);
		setprop("/fdm/jsbsim/propulsion/set-running", 0);
	},
	shutdown: func {
		setprop(K ~ "throttle", 0); me.condition.setValue(0); setprop("/consumables/fuel/switch-position", 0);
		foreach (var s; ["battery", "generator", "bat_bus", "gen_bus", "light_beacon", "light_position", "light_strobe", "light_landing_L", "light_landing_R", "light_instr", "light_cabin", "starter", "ignition", "aux_fuel_pump"]) setprop("/controls/switches/" ~ s ~ "-click", 0);
	},
	update: func {
		var on = getprop("/fdm/jsbsim/propulsion/engine[0]/set-running") or 0; var valve = getprop("/consumables/fuel/switch-position") or 0; var thr = getprop(K ~ "throttle") or 0; var ng = getprop(J ~ "n1") or 0;
		var spark = getprop("/instrumentation/ignition/serviceable") or 0; var turn = getprop("/instrumentation/starter/serviceable") or 0;
		setprop("/controls/electric/engine[0]/generator", (getprop("/systems/electrical/outputs/annunciators") or 0) > 12);
		setprop(K ~ "starter", turn); setprop(K ~ "cutoff", !(me.condition.getValue() > 0.5 and valve and (on or spark)));
		setprop(K ~ "propeller-pitch", me.lever.getValue()); setprop(K ~ "propeller-feather", me.lever.getValue() < 0.1);
		me.pitch.setValue(me.lever.getValue()); me.starting.setBoolValue(turn); me.ignition.setBoolValue(spark); me.running.setBoolValue(on);
		# Behind the idle stop the lever stands at 0.42 of its way; reverse is further back.
		me.power_reverse.setValue(getprop(K ~ "reverser") ? thr : 0);
		me.power.setValue(getprop(K ~ "reverser") ? 0.3 * (1 - thr) : 0.42 + 0.58 * thr);
		me.percent.setValue(ng); me.turbine.setValue(ng * 375); me.rpm.setValue(getprop(J ~ "thruster/rpm") or 0);
		me.torque.setValue(math.max(0, (getprop(J ~ "power-hp") or 0) * 5252 / math.max(300, getprop(J ~ "thruster/rpm") or 0) / 30.57)); me.flow.setValue(getprop(J ~ "fuel-flow_pph") or 0);
		me.itt.setValue(((getprop(J ~ "itt_degf") or 59) - 32) / 1.8);
		me.press.setValue(ng > 35 or getprop("/instrumentation/aux_fuel_pump/serviceable") ? 1 : 0);
		me.psi.setValue(math.min(90, ng * 1.3)); me.temp.setValue(((getprop(J ~ "oil-temperature-degf") or 59) - 32) / 1.8);
		settimer(func engine.update(), 0);
	},
};
var begun = 0;
setlistener("/sim/signals/fdm-initialized", func { if (!begun) { begun = 1; engine.update(); } });
`;

// The authors' loops start each time the aircraft is placed; every placement added one more of each.
const once = name => [new RegExp(`setlistener\\("/?sim/signals/fdm-initialized", ?${name}\\s*\\);`), `# Altiport: the loop starts once, not at every placement\nsetlistener("/sim/signals/fdm-initialized", (func { var begun = 0; return func { if (!begun) { begun = 1; ${name}(); } } })());`];
const HARM = 'if (!(getprop("/fdm/jsbsim/settings/damage") or 0)) return; # Altiport: a setting of the simulator\n\t';
function plate(card, kind) { return [[`<path>${card}.ac</path>`, `<path>${kind}-plate.ac</path><!-- Altiport: was a glowing card -->`], [/<object-name>Light<\/object-name>/g, `<object-name>${kind}-light-plate</object-name>`]] }
const plateAc = kind => `AC3Db\nMATERIAL "lamp" rgb 1 1 1  amb 1 1 1  emis 1 1 1  spec 0 0 0  shi 10  trans 0\nOBJECT world\nkids 1\nOBJECT poly\nname "${kind}-light-plate"\nnumvert 4\n0 .01 .01\n0 .01 -.01\n0 -.01 -.01\n0 -.01 .01\nnumsurf 1\nSURF 0x20\nmat 0\nrefs 4\n0 0 0\n1 1 0\n2 1 1\n3 0 1\nkids 0\n`;
const BEAM = `<?xml version="1.0"?>
<!-- Altiport: a real beam in place of the authors' drawn cone. It folds out and is switched with the lamp it belongs to. -->
<PropertyList>
	<light><name>landing</name><type>spot</type><position><x-m>0</x-m><y-m>0</y-m><z-m>0</z-m></position><direction><lookat-x-m>-1</lookat-x-m><lookat-y-m>0</lookat-y-m><lookat-z-m>-0.12</lookat-z-m></direction>
		<diffuse><r>1.0</r><g>0.93</g><b>0.8</b></diffuse><spot-cutoff>16</spot-cutoff><range-m>300</range-m></light>
</PropertyList>
`;
const files = {
  'Nasal/pc6-b2h4.nas': [once('init'), [/setlistener\("\/sim\/signals\/fdm-initialized", terrain_loockup\);/, '# Altiport: the simulator looks at the ground itself'],
    [/var check_g_load = func\{\s*/, `$&${HARM}`], [/g_load>3\.58 or g_load<-1\.43/, 'g_load>5.37 or g_load<-2.15'], [/if\(g_dt>5\)/, '# Altiport: half as much again as the limits, as aircraft are built, and long enough to be no bump of the wheels\n\tif(g_dt>15)'],
    [/var check_vne_flaps = func\{\s*/, `$&${HARM}`], [/var\s+check_vne_structure = func\{\s*/, `$&${HARM}`], [/kias>151/, 'kias>175'], [/getprop\("\/instrumentation\/annunciators\/stall-warning\/serviceable"\)/, '$&']],
  'Nasal/electrical.nas': [once('init_electrical'), [/aircraft\.lowpass\.new\(0\.5\)/, '{ v: 0, filter: func(x) { me.v += (x - me.v) * 0.03; return me.v } } # Altiport: a smooth needle without FlightGear\'s helper']], 'Nasal/instruments.nas': [once('init_instruments')], 'Nasal/annunciators.nas': [once('init_annunciator')],
  'Models/PC6-B2H4.xml': [[/(<object-name>throttle<\/object-name>\s*)<property>controls\/engines\/engine\[0\]\/throttle<\/property>/, '$1<property>engines/pt6a/power-lever</property><!-- Altiport: was the throttle, whose idle is now its zero -->'],
    [/Lights\/light-cone\.xml/, 'Lights/landing-beam.xml'], [/Lights\/light-cone\.xml/, 'Lights/landing-beam.xml']],
  // Glowing cards from before there were real lamps: the simulator draws bulbs of the right brightness where these small plates are.
  'Models/Lights/RedNavLight.xml': plate('RedLight', 'red'), 'Models/Lights/GreenNavLight.xml': plate('GreenLight', 'green'), 'Models/Lights/WhiteLight.xml': plate('WhiteLight', 'white'), 'Models/Lights/StrobeLight.xml': plate('WhiteLight', 'white'), 'Models/Lights/LandingLight.xml': plate('WhiteLight', 'lnd'),
};
for (const [name, edits] of Object.entries(files)) {
  const file = path.join(dir, name), o = file + '.orig'; if (!fs.existsSync(o)) fs.copyFileSync(file, o);
  fs.writeFileSync(file, undo ? fs.readFileSync(o) : swap(fs.readFileSync(o, 'utf8'), edits));
}
const made = ['pc6jsb-set.xml', 'pc6jsb.xml', 'Engines/PT6A-27-B2H4.xml', 'Engines/HARTZELL-T10178C.xml', 'Nasal/engine-jsb.nas', 'Models/Lights/landing-beam.xml', ...['red', 'green', 'white', 'lnd'].map(k => `Models/Lights/${k}-plate.ac`)];
if (undo) for (const m of made) fs.rmSync(path.join(dir, m), { force: true });
else {
  const set = swap(fs.readFileSync(path.join(dir, 'PC6-B2H4-set.xml'), 'utf8'), [['<flight-model>yasim</flight-model>', '<flight-model>jsb</flight-model>'], ['<aero>pc6-b2h4-yasim</aero>', '<aero>pc6jsb</aero>'], ['Nasal/engine.nas', 'Nasal/engine-jsb.nas'], ['<throttle>0.4</throttle>', '<throttle>0</throttle>'],
    [/<flaps>[\s\S]*?<\/flaps>/, '<flaps><setting>0.0</setting><setting>0.368</setting><setting>0.737</setting><setting>1.0</setting></flaps>'], [/<PropertyList>/, '<!-- Altiport: PC6-B2H4-set.xml with the JSBSim flight model, by scripts/make-pc6.mjs -->\n<PropertyList>']]);
  put(made[0], set); put(made[1], model); put(made[2], engine()); put(made[3], propeller()); put(made[4], script); put(made[5], BEAM); for (const k of ['red', 'green', 'white', 'lnd']) put(`Models/Lights/${k}-plate.ac`, plateAc(k));
}
console.log(undo ? "the authors' files are back" : `${made.length} files made, ${Object.keys(files).length} changed`);
