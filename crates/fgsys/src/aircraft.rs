use crate::{rules::Rules, switches::{self, Act}, wire::{self, Wire}};
use avionics::Avionics;
use fdm::{EngineInput, Fdm, Ground, Kind, Node, Props, plist::{self, Paths}};
use geo::compass;
use glam::{DQuat, DVec3};
use nasal::Nasal;
use sim::{Air, Autopilot, Clock, Command, Engine, Flight, Help, Light, Pilot, Placement, View, Wheel};
use std::path::{Path, PathBuf};

const FT: f64 = 0.3048;
const KT_PER_FPS: f64 = 0.592484;
const G_FPS2: f64 = 32.174;
/// Physics steps per second, as FlightGear.
const RATE: f64 = 120.0;
/// Compass north against true north in the western Alps, winter 2026.
const VARIATION: f64 = 3.3;

macro_rules! nodes {
    ($name:ident { $($field:ident: $path:literal),* $(,)? }) => {
        struct $name { $($field: Node),* }
        impl $name {
            fn new(p: &Props) -> Self { Self { $($field: p.node($path)),* } }
            /// Gives every property that has no value yet a zero, since scripts read them while they load.
            #[allow(dead_code)] fn zero(&self) { $(if !self.$field.has_value() { self.$field.set(0.0) })* }
        }
    };
}
nodes!(Jsb {
    aileron: "/fdm/jsbsim/fcs/aileron-cmd-norm", aileron_trim: "/fdm/jsbsim/fcs/roll-trim-cmd-norm", elevator: "/fdm/jsbsim/fcs/elevator-cmd-norm", pitch_trim: "/fdm/jsbsim/fcs/pitch-trim-cmd-norm",
    rudder: "/fdm/jsbsim/fcs/rudder-cmd-norm", steer: "/fdm/jsbsim/fcs/steer-cmd-norm", rudder_trim: "/fdm/jsbsim/fcs/yaw-trim-cmd-norm", flaps: "/fdm/jsbsim/fcs/flap-cmd-norm", speedbrake: "/fdm/jsbsim/fcs/speedbrake-cmd-norm",
    left_brake: "/fdm/jsbsim/fcs/left-brake-cmd-norm", right_brake: "/fdm/jsbsim/fcs/right-brake-cmd-norm", gear: "/fdm/jsbsim/gear/gear-cmd-norm",
    wind_n: "/fdm/jsbsim/atmosphere/wind-north-fps", wind_e: "/fdm/jsbsim/atmosphere/wind-east-fps", wind_d: "/fdm/jsbsim/atmosphere/wind-down-fps",
    warmer: "/fdm/jsbsim/atmosphere/delta-T", sea_pressure: "/fdm/jsbsim/atmosphere/P-sl-psf", humidity: "/fdm/jsbsim/atmosphere/RH",
    wake: "/fdm/jsbsim/atmosphere/wake-p-rad_sec", bumps: "/fdm/jsbsim/atmosphere/turb-type", bump_wind: "/fdm/jsbsim/atmosphere/turbulence/milspec/windspeed_at_20ft_AGL-fps", bump_size: "/fdm/jsbsim/atmosphere/turbulence/milspec/severity",
    temperature_r: "/fdm/jsbsim/atmosphere/T-R", pressure_psf: "/fdm/jsbsim/atmosphere/P-psf", density: "/fdm/jsbsim/atmosphere/rho-slugs_ft3",
    vrp_lat: "/fdm/jsbsim/position/vrp-gc-latitude_deg", vrp_lon: "/fdm/jsbsim/position/vrp-longitude_deg", vrp_radius: "/fdm/jsbsim/position/vrp-radius-ft", agl: "/fdm/jsbsim/position/h-agl-ft",
    phi: "/fdm/jsbsim/attitude/phi-deg", theta: "/fdm/jsbsim/attitude/theta-deg", psi: "/fdm/jsbsim/attitude/psi-deg",
    p: "/fdm/jsbsim/velocities/p-rad_sec", q: "/fdm/jsbsim/velocities/q-rad_sec", r: "/fdm/jsbsim/velocities/r-rad_sec",
    vn: "/fdm/jsbsim/velocities/v-north-fps", ve: "/fdm/jsbsim/velocities/v-east-fps", vd: "/fdm/jsbsim/velocities/v-down-fps",
    u: "/fdm/jsbsim/velocities/u-fps", v: "/fdm/jsbsim/velocities/v-fps", w: "/fdm/jsbsim/velocities/w-fps",
    vc: "/fdm/jsbsim/velocities/vc-kts", vias: "/fdm/jsbsim/velocities/vias-kts", vt: "/fdm/jsbsim/velocities/vtrue-kts", ve_kt: "/fdm/jsbsim/velocities/ve-kts", mach: "/fdm/jsbsim/velocities/mach",
    alpha: "/fdm/jsbsim/aero/alpha-deg", beta: "/fdm/jsbsim/aero/beta-deg", nlf: "/fdm/jsbsim/forces/load-factor",
    ax: "/fdm/jsbsim/accelerations/a-pilot-x-ft_sec2", ay: "/fdm/jsbsim/accelerations/a-pilot-y-ft_sec2", az: "/fdm/jsbsim/accelerations/a-pilot-z-ft_sec2",
    grip: "/fdm/jsbsim/ground/static-friction-factor", drag: "/fdm/jsbsim/ground/rolling_friction-factor", bumps_ground: "/fdm/jsbsim/ground/bumpiness", breaks: "/fdm/jsbsim/settings/damage",
    weight: "/fdm/jsbsim/inertia/weight-lbs", cg_z: "/fdm/jsbsim/inertia/cg-z-in", crash: "/fdm/jsbsim/crash",
});
nodes!(Fg {
    aileron: "/controls/flight/aileron", aileron_trim: "/controls/flight/aileron-trim", elevator: "/controls/flight/elevator", elevator_trim: "/controls/flight/elevator-trim",
    rudder: "/controls/flight/rudder", rudder_trim: "/controls/flight/rudder-trim", flaps: "/controls/flight/flaps", speedbrake: "/controls/flight/speedbrake",
    left_brake: "/controls/gear/brake-left", right_brake: "/controls/gear/brake-right", parking: "/controls/gear/brake-parking", gear_down: "/controls/gear/gear-down",
    elapsed: "/sim/time/elapsed-sec", delta: "/sim/time/delta-sec", inside: "/sim/current-view/internal", view: "/sim/current-view/view-number",
    lat: "/position/latitude-deg", lon: "/position/longitude-deg", alt: "/position/altitude-ft", agl_ft: "/position/altitude-agl-ft", agl_m: "/position/altitude-agl-m", ground_ft: "/position/ground-elev-ft", ground_m: "/position/ground-elev-m",
    roll: "/orientation/roll-deg", pitch: "/orientation/pitch-deg", heading: "/orientation/heading-deg", heading_mag: "/orientation/heading-magnetic-deg", track: "/orientation/track-deg", track_mag: "/orientation/track-magnetic-deg",
    alpha: "/orientation/alpha-deg", beta: "/orientation/side-slip-deg", beta_rad: "/orientation/side-slip-rad", p: "/orientation/roll-rate-degps", q: "/orientation/pitch-rate-degps", r: "/orientation/yaw-rate-degps",
    airspeed: "/velocities/airspeed-kt", ground: "/velocities/groundspeed-kt", equivalent: "/velocities/equivalent-kt", mach: "/velocities/mach", climb: "/velocities/vertical-speed-fps",
    north: "/velocities/speed-north-fps", east: "/velocities/speed-east-fps", down: "/velocities/speed-down-fps", u: "/velocities/uBody-fps", v: "/velocities/vBody-fps", w: "/velocities/wBody-fps",
    g: "/accelerations/pilot-g", damped: "/accelerations/pilot-gdamped", nlf: "/accelerations/nlf", ax: "/accelerations/pilot/x-accel-fps_sec", ay: "/accelerations/pilot/y-accel-fps_sec", az: "/accelerations/pilot/z-accel-fps_sec",
    s_elevator: "/surface-positions/elevator-pos-norm", s_left: "/surface-positions/left-aileron-pos-norm", s_right: "/surface-positions/right-aileron-pos-norm", s_rudder: "/surface-positions/rudder-pos-norm", s_flap: "/surface-positions/flap-pos-norm",
    stall: "/sim/alarms/stall-warning", fuel_gal: "/consumables/fuel/total-fuel-gals", fuel_lb: "/consumables/fuel/total-fuel-lbs", fuel_norm: "/consumables/fuel/total-fuel-norm",
    temperature: "/environment/temperature-degc", temperature_f: "/environment/temperature-degf", dewpoint: "/environment/dewpoint-degc", pressure: "/environment/pressure-inhg", pressure_sl: "/environment/pressure-sea-level-inhg", temperature_sl: "/environment/temperature-sea-level-degc",
    density: "/environment/density-slugft3", humidity: "/environment/relative-humidity", visibility: "/environment/visibility-m", rain: "/environment/rain-norm", snow: "/environment/snow-norm", metar_rain: "/environment/metar/rain-norm",
    wind_n: "/environment/wind-from-north-fps", wind_e: "/environment/wind-from-east-fps", wind_d: "/environment/wind-from-down-fps", wind_kt: "/environment/wind-speed-kt", wind_deg: "/environment/wind-from-heading-deg",
    metar_t: "/environment/metar/temperature-degc", metar_dew: "/environment/metar/dewpoint-degc", snow_level: "/environment/snow-level-m", density_alt: "/environment/density-altitude-ft", sun: "/sim/time/sun-angle-rad", light: "/rendering/scene/diffuse/red", light_g: "/rendering/scene/diffuse/green", light_b: "/rendering/scene/diffuse/blue",
    utc_hour: "/sim/time/utc/hour", utc_minute: "/sim/time/utc/minute", utc_second: "/sim/time/utc/second", utc_day: "/sim/time/utc/day", utc_month: "/sim/time/utc/month", utc_year: "/sim/time/utc/year", day_seconds: "/sim/time/utc/day-seconds",
});
struct EngineNodes { throttle: Node, mixture: Node, prop: Node, feather: Node, starter: Node, magnetos: Node, cutoff: Node, reverse: Node, condition: Node, generator: Node, jsb_throttle: Node, jsb_mixture: Node, jsb_prop: Node, jsb_feather: Node, out: [Node; 22] }
/// Fuel can be set by the aircraft's scripts in gallons, pounds or as a share, so the last known values tell which one changed.
struct TankNodes { gallons: Node, pounds: Node, kilos: Node, share: Node, selected: Node, density: Node, capacity: f64, last: [f64; 3] }
struct WheelNodes { wow: Node, speed: Node, norm: Node, position: Node, feet: Node, metres: Node, steer: Node, most: f64, z: Node }

/// Side and brake grip, rolling drag and roughness of a surface, against dry asphalt. After FAA AC 25-32 and the soft-field factors of light aircraft handbooks:
/// braking halves on wet grass and falls to a third on packed snow; long rolls on grass take about 15 % more ground, in fresh snow half as much again.
fn grip(on: fdm::Footing, rain: f64, snow_m: f64) -> (f64, f64, f64) {
    use fdm::Footing::*;
    let wet = (rain * 4.0).clamp(0.0, 1.0); let (dry, soaked, drag, bumps) = match on { Hard => (1.0, 0.7, 1.0, 0.0), Gravel => (0.7, 0.6, 1.8, 0.06), Grass => (0.65, 0.45, 2.8, 0.1), Rough => (0.6, 0.45, 6.0, 0.3), Snow => (0.33, 0.28, 3.5, 0.04) };
    // Airfields are cleared, which leaves a packed layer.
    if snow_m > 0.02 { return if on == Hard { (0.4, 1.6, 0.02) } else { (0.33, 3.5 + snow_m * 4.0, bumps * 0.5) } }
    (dry + (soaked - dry) * wet, drag * (1.0 + 0.2 * wet), bumps)
}

/// The share of the nose wheel's travel that a small aircraft can use at so many metres a second. With all of it, they turn round in about nine metres.
fn sharp(v: f64) -> f64 { (13.5 / (v * v).max(1e-3)).min(4.0 / v.max(1e-3)).clamp(0.05, 1.0) }
/// One aircraft, alive: property tree, flight model, electrics, instruments and scripts. Lives on the main thread.
/// The ground, or a level floor at one height of it for as long as an airliner warms up before a start in the air: on a mountainside it would tip over.
struct Floor { real: Box<dyn Ground>, level: std::rc::Rc<std::cell::Cell<Option<f64>>> }
impl Ground for Floor {
    fn sample(&self, lat: f64, lon: f64) -> (f64, [f64; 3]) {
        let Some(h) = self.level.get() else { return self.real.sample(lat, lon) }; if h.is_finite() { return (h, [0.0, 0.0, 1.0]) }
        let h = self.real.sample(lat, lon).0; self.level.set(Some(h)); (h, [0.0, 0.0, 1.0])
    }
    fn footing(&self, lat: f64, lon: f64) -> fdm::Footing { if self.level.get().is_some() { fdm::Footing::Hard } else { self.real.footing(lat, lon) } }
}
pub struct Aircraft {
    /// Holds a height while the ground is to be level; not a number until it is first asked for.
    level: std::rc::Rc<std::cell::Cell<Option<f64>>>,
    pub props: Props, pub vm: Nasal, pub paths: Paths,
    set: String, /// What the pilot moves for the flaps. Mostly the flap property itself.
    flap_lever: Node, /// Position, height, speed and track as an airliner's satellite receiver gives them, and the true airspeed.
    gps: Option<[Node; 6]>, /// When the power levers were last pulled, so that reverse needs a second pull.
    pulled: f64, /// When they were last moved at all, and when a notch last stopped them.
    pushed: f64, caught: f64, /// Where a hand is moving the levers to, and where it has them now.
    goal: Option<f64>, grip: f64, /// Seconds until the navigator looks again where the aircraft is on its route.
    follow: f64, /// Seconds an airliner's stick has been left alone.
    /// Seconds until the approach button goes in: the radio must hear the beam first.
    arming: f64, calm: f64, rotate_kt: f64, fdm: Fdm, rules: Rules, avionics: Avionics, problems: Vec<String>,
    jsb: Jsb, fg: Fg, engines: Vec<EngineNodes>, tanks: Vec<TankNodes>, wheels: Vec<WheelNodes>, flap_stops: Vec<f64>, liveries: Vec<(String, PathBuf)>,
    /// What the pilot's hands did last, to tell a moved lever from one left alone.
    hands: Pilot, air: Air, clock: Clock, help: Help, /// Set by the Porter's own script when its wing breaks.
    wing: Node, /// Autothrust and the two autopilots, then the airliner's guard against flying too slowly: whether it holds the nose down, the angle of the air and where it lets go.
    jet: [Node; 6],
    /// Buttons to let go of, with the seconds left.
    held: Vec<(Node, f64)>, /// The tug, and the steady pull it has found to need, in g.
    /// The big jets' engines still to be started, and how long the first ones have been at it.
    cranks: Vec<usize>, cranked: f64,
    tow: Option<sim::Tow>, pull: f64, /// Where the pedals have the nose or tail wheel now, -1 to 1.
    nose: f64, /// What is broken, a clock for engines that run roughly, and where the gear lever stood when it jammed.
    wire: Option<Wired>, faults: Vec<sim::Fault>, rough: f64, /// Which engine is the one that suffers.
    hurt: usize, /// Seconds until the generators of a repaired airliner are switched on again: their guards only forget a fault while they are off.
    rest_gen: f64,
    flight: Flight, start: Option<Placement>, elapsed: f64, left: f64, sink: f64, awake: bool, broken: bool, fresh: bool,
}

/// The flight computer of a big jet with the instruments it reads and the windows of the panel it shows itself in.
struct Wired { wire: Wire, out: wire::Out, read: [Node; 9], loc: [Node; 6], windows: [Node; 4], lamps: [Node; 2], words: bool, shown: ([f64; 3], [bool; 2]), tail: Vec<(Node, f64)>, wings: Vec<Node>, nose: Option<Node>, /// The angle each engine blows at, and how far its reverser is out.
    doors: Vec<(Node, Node)> }
impl Wired {
    fn new(p: &Props, set: &str) -> Option<Self> {
        let (windows, lamps, words) = switches::panel(set)?; let j = |s: &str| p.node(&format!("/fdm/jsbsim/{s}")); let nav = |s: &str| p.node(&format!("/instrumentation/nav[0]/{s}"));
        // The Superjumbo's surfaces are moved one by one.
        let many = |v: &[&str]| if set.starts_with("A380") { v.iter().map(|s| j(&format!("fcs/{s}"))).collect() } else { vec![] };
        Some(Self { doors: (0..5).map(|i| (p.node(&format!("/fdm/jsbsim/propulsion/engine[{i}]/reverser-angle-rad")), p.node(&format!("/engines/engine[{i}]/reverser-pos-norm")))).collect(), nose: set.starts_with("787-").then(|| p.node("/controls/gear/steering-cmd-norm")), wire: Wire::new(wire::kind(set)?), out: wire::Out::default(), read: ["aero/qbar-psf", "metrics/Sw-sqft", "metrics/cbarw-ft", "metrics/bw-ft", "inertia/iyy-slugs_ft2", "inertia/ixx-slugs_ft2", "accelerations/qdot-rad_sec2", "accelerations/pdot-rad_sec2", "fcs/flap-pos-norm"].map(j),
            loc: ["in-range", "nav-loc", "crosstrack-error-m", "radials/target-radial-deg", "nav-distance", "gs-rate-of-climb-fpm"].map(nav), windows: windows.map(|s| p.node(s)), lamps: lamps.map(|s| p.node(s)), words, shown: Default::default(),
            tail: many(&["elev-lob-output", "elev-lib-output", "elev-rob-output", "elev-rib-output"]).into_iter().map(|n| (n, 1.0)).collect(), wings: many(&["alrn-lob-fbw-output", "alrn-lmd-fbw-output", "alrn-lib-fbw-output", "alrn-rob-fbw-output", "alrn-rmd-fbw-output", "alrn-rib-fbw-output", "alrn-ob-diff-norm", "alrn-md-diff-norm", "alrn-ib-diff-norm"]) })
    }
    fn lamp(&self, i: usize) -> bool { if self.words { self.lamps[i].str() == "eng" } else { self.lamps[i].bool() } }
}
impl Aircraft {
    /// Reads `<dir>/<set>-set.xml` and everything it names, and starts the scripts. `shared` is FlightGear's shared data.
    pub fn load(dir: &Path, set: &str, shared: &Path, ground: Box<dyn Ground>) -> Result<Self, String> {
        let props = Props::new();
        let paths = Paths { aircraft: dir.into(), name: dir.file_name().unwrap_or_default().to_string_lossy().into(), shared: shared.into() };
        let mut problems = vec![];
        for (path, value) in [("/sim/rendering/shaders/skydome", 0.0), ("/sim/speed-up", 1.0), ("/sim/time/elapsed-sec", 0.0), ("/sim/time/delta-sec", 0.0), ("/environment/magnetic-variation-deg", VARIATION), ("/environment/magnetic-dip-deg", 61.4), ("/rendering/scene/diffuse/red", 1.0), ("/controls/flight/speedbrake", 0.0), ("/sim/current-view/view-number", 0.0), ("/sim/current-view/x-offset-m", 0.0), ("/sim/current-view/y-offset-m", 0.0), ("/sim/current-view/z-offset-m", 0.0), ("/autopilot/route-manager/current-wp", 0.0), ("/autopilot/route-manager/route/num", 0.0), ("/position/altitude-agl-ft", 0.0), ("/position/altitude-agl-m", 0.0), ("/devices/status/mice/mouse/x", 0.0), ("/devices/status/mice/mouse/y", 0.0)] { props.set(path, value) }
        for (path, value) in [("/systems/electrical/serviceable", true), ("/instrumentation/comm[0]/ptt", false), ("/instrumentation/comm[1]/ptt", false), ("/sim/freeze/replay-state", false), ("/sim/freeze/fuel", false), ("/sim/freeze/master", false), ("/sim/signals/fdm-initialized", false), ("/sim/signals/reinit", false), ("/sim/presets/onground", true), ("/controls/gear/gear-down", true), ("/sim/current-view/internal", true), ("/sim/rendering/shaders/quality-level", true), ("/sim/crashed", false)] { props.node(path).set_bool(value) }
        for (path, value) in [("/sim/version/flightgear", "2024.1.1"), ("/sim/multiplay/callsign", "F-ALPS"), ("/sim/startup/season", "summer"), ("/sim/presets/airport-id", ""), ("/sim/fg-home", ""), ("/sim/aircraft", set), ("/sim/aircraft-dir", &*dir.to_string_lossy().replace(char::from(92), "/")), ("/sim/flight-model", "jsb"), ("/sim/fg-root", &*shared.to_string_lossy().replace(char::from(92), "/"))] { props.node(path).set_str(value) }
        let file = dir.join(format!("{set}-set.xml"));
        if !file.is_file() { return Err(format!("{} is missing", file.display())) }
        if switches::glass(set) { for (path, value) in switches::AIRLINER { props.set(path, *value) } }
        plist::load(&props, &props.node("/"), &file, &paths, &mut problems);

        let model = Some(props.node("/sim/aero").str()).filter(|s| !s.is_empty()).unwrap_or(set.to_string());
        let level = std::rc::Rc::new(std::cell::Cell::new(None)); let ground: Box<dyn Ground> = Box::new(Floor { real: ground, level: level.clone() });
        let fdm = Fdm::load(props.clone(), dir, &shared.join("Aircraft/Generic/JSBSim/Systems"), &model, 1.0 / RATE, ground).map_err(|e| format!("flight model {model}: {e}"))?;
        // After loading, because a property that exists keeps its value and the files' own starting values would be lost.
        for name in outside(dir) { props.node(&name); }

        let tune = switches::tune(set);
        for (i, &(thrust, power)) in tune.iter().enumerate() { fdm.tune_propeller(i, thrust, power) }

        let mut one = |path: &str| -> Node {
            let name = props.node(path).str();
            match paths.find(&name, None) { Some(f) => plist::load_private(&props, &f, &paths, &mut problems), None => { if !name.is_empty() { problems.push(format!("{name} is missing")) } props.node("/altiport/none") } }
        };
        let (instruments, systems) = (one("/sim/instrumentation/path"), one("/sim/systems/path"));
        let avionics = Avionics::load(&props, &instruments, &systems, &mut problems);
        let mut rules = Rules::default();
        for tag in ["autopilot", "property-rule"] {
            for n in props.node("/sim/systems").children_named(tag) {
                let name = n.child("path").str();
                match paths.find(&name, None) { Some(f) => rules.load(&props, &f, &paths), None => problems.push(format!("{name} is missing")) }
            }
        }

        let engines = (0..fdm.engines()).map(|i| {
            let c = |k: &str| props.node(&format!("/controls/engines/engine[{i}]/{k}")); let j = |k: &str| props.node(&format!("/fdm/jsbsim/fcs/{k}[{i}]")); let e = |k: &str| props.node(&format!("/engines/engine[{i}]/{k}"));
            EngineNodes {
                throttle: c("throttle"), mixture: c("mixture"), prop: c("propeller-pitch"), feather: c("propeller-feather"), starter: c("starter"), magnetos: c("magnetos"), cutoff: c("cutoff"), reverse: if switches::airliner(set) && i < 2 { props.node(&format!("/systems/fadec/reverse-{}/engage", i + 1)) } else { c("reverser") }, condition: c("condition"), generator: props.node(&format!("/controls/electric/engine[{i}]/generator")),
                jsb_throttle: j("throttle-cmd-norm"), jsb_mixture: j("mixture-cmd-norm"), jsb_prop: j("advance-cmd-norm"), jsb_feather: j("feather-cmd-norm"),
                out: ["rpm", "running", "cranking", "egt-degf", "oil-temperature-degf", "oil-pressure-psi", "mp-osi", "mp-inhg", "cht-degf", "fuel-flow-gph", "fuel-flow_pph", "thrust_lb", "thruster/rpm", "thruster/pitch", "thruster/torque", "n1", "itt_degf", "starter", "rpm-prop", "power-hp", "n2", "thruster/feathered"].map(e),
            }
        }).collect();
        let tanks = (0..fdm.tanks()).map(|i| {
            let n = props.node(&format!("/consumables/fuel/tank[{i}]")); let t = fdm.tank(i);
            n.child("capacity-gal_us").set(t.capacity_gal);
            TankNodes { gallons: n.child("level-gal_us"), pounds: n.child("level-lbs"), kilos: n.child("level-kg"), share: n.child("level-norm"), selected: n.child("selected"), density: n.child("density-ppg"), capacity: t.capacity_gal.max(1e-6), last: [f64::NAN; 3] }
        }).collect();
        let wheels = (0..fdm.wheels()).map(|i| {
            let n = props.node(&format!("/gear/gear[{i}]"));
            let most = match (n.child("max-compression-ft").get(), n.child("max-compression-m").get()) { (f, _) if f > 1e-5 => f, (_, m) if m > 1e-5 => m / FT, _ => 1.0 };
            n.child("has-brake").set_bool(i == 1 || i == 2);
            WheelNodes { wow: n.child("wow"), speed: n.child("rollspeed-ms"), norm: n.child("compression-norm"), position: n.child("position-norm"), feet: n.child("compression-ft"), metres: n.child("compression-m"), steer: n.child("steering-norm"), most, z: props.node(&format!("/fdm/jsbsim/{}/unit[{i}]/z-position", if fdm.wheel(i).is_wheel { "gear" } else { "contact" })) }
        }).collect();
        let mut flap_stops: Vec<f64> = props.node("/sim/flaps").children_named("setting").iter().map(Node::get).collect();
        if switches::airliner(set) { flap_stops = vec![0.0, 0.2, 0.4, 0.6, 0.8] }
        if flap_stops.len() < 2 { flap_stops = vec![0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] }

        let vm = Nasal::new(props.clone(), paths.clone());
        let mut fg = Fg::new(&props);
        fg.parking = props.node(switches::parking_lever(set));
        let mut me = Self { level,
            jsb: Jsb::new(&props), cranks: vec![], cranked: 0.0, tow: None, pull: 0.0, nose: 0.0, faults: vec![], rough: 0.0, hurt: 0, rest_gen: 0.0, arming: 0.0, fg, set: set.into(), flap_lever: props.node(switches::flap_lever(set)), pulled: 0.0, pushed: -1.0, caught: -1.0, goal: None, follow: 0.0, grip: 0.0, calm: 0.0, rotate_kt: 0.0,
            gps: switches::glass(set).then(|| ["gps/indicated-latitude-deg", "gps/indicated-longitude-deg", "gps/indicated-altitude-ft", "gps/indicated-ground-speed-kt", "gps/indicated-track-magnetic-deg", "airspeed-indicator/true-speed-kt"].map(|k| props.node(&format!("/instrumentation/{k}")))), fdm, rules, avionics, problems, engines, tanks, wheels, flap_stops, liveries: vec![], hands: Pilot::default(), air: Air::default(), clock: Clock::default(), held: vec![],
            wire: Wired::new(&props, set), wing: props.node("/controls/flight/wing_destroyed"), jet: ["/it-autoflight/output/athr", "/it-autoflight/output/ap1", "/it-autoflight/output/ap2", "/systems/fbw/protections/alpha", "/fdm/jsbsim/aero/alpha-deg-damped", "/systems/fbw/alpha-prot-deg"].map(|p| props.node(p)), flight: Flight::default(), start: None, help: Help::default(), elapsed: 0.0, left: 0.0, sink: 0.0, awake: false, broken: false, fresh: false, props, vm, paths,
        };
        me.find_liveries();
        if switches::glass(set) { me.vm.airliner(shared); me.charts() }
        // Scripts read weather and time while they load.
        me.weather(); me.fg.zero();
        for path in ["/instrumentation/gps/wp/wp[1]/bearing-mag-deg", "/instrumentation/gps/indicated-track-magnetic-deg", "/instrumentation/comm[0]/volume", "/instrumentation/comm[1]/volume"] { let n = me.props.node(path); if !n.has_value() { n.set(0.0) } }
        if switches::jet(set) {
            let give = |path: &str, v: f64| { let n = me.props.node(path); if !n.has_value() { n.set(v) } }; for (path, v) in switches::EARLY { give(path, v) } if set.starts_with("787-") { for i in 1..4 { me.props.node(&format!("/controls/mfd{i}/page")).set_str("nav") } } if set.starts_with("A380") { for name in switches::SUPPLIED { give(&format!("/systems/electrical/outputs/{name}"), 24.0) } }
            for i in 0..5 { for part in ["elevation-ft", "thickness-ft"] { give(&format!("/environment/metar/clouds/layer[{i}]/{part}"), if part == "elevation-ft" { -9_999.0 } else { 0.0 }) } }
        }
        for module in me.props.node("/nasal").children() {
            for f in module.children_named("file") {
                let name = f.str();
                match me.paths.find(&name, None) { Some(path) => { me.vm.load(&module.name(), &path); } None => me.problems.push(format!("{name} is missing")) }
            }
            for s in module.children_named("script") { me.vm.run(&module.name(), &s.str(), &module.name()); }
        }
        if switches::airliner(set) && let Err(e) = me.vm.eval("notifications", "frameNotification.fetchvars = _fetch;") { me.note(e) }
        me.props.node("/sim/signals/nasal-dir-initialized").set_bool(true);
        Ok(me)
    }

    /// Gives the flight computer the stations and airfields around.
    fn charts(&mut self) {
        if let Some((windows, _, _)) = switches::panel(&self.set) { for (module, src) in [("_jetmap", format!("globals._bug = '{}';", windows[0])), ("_jetmap", include_str!("jetmap.nas").to_string())] { if let Err(e) = self.vm.eval(module, &src) { self.note(format!("map: {e}")) } } }
        use avionics::navdata::{Kind, navaids}; let vm = &self.vm;
        for n in navaids() { let kind = match n.kind { Kind::Airport => "airport", Kind::Vor => "VOR", Kind::Ndb => "NDB", Kind::Dme => "DME", _ => continue }; let _ = vm.call_global("_place", &[kind.into(), n.ident.into(), n.name.into(), n.lat.into(), n.lon.into(), (n.elevation_ft * FT).into(), (n.frequency * 100.0).into(), n.range_nm.into()]).inspect_err(|e| vm.error(e.clone())); }
    }
    /// The runways an airliner's flight computer knows: airport, name, latitude, longitude, true heading, length and width in metres.
    pub fn runways<'a>(&mut self, all: impl Iterator<Item = (&'a str, &'a str, f64, f64, f64, f64, f64)>) {
        if !switches::glass(&self.set) { return } let vm = &self.vm; for (field, name, lat, lon, heading, long, wide) in all { let _ = vm.call_global("_runway", &[field.into(), name.into(), lat.into(), lon.into(), heading.into(), long.into(), wide.into()]).inspect_err(|e| vm.error(e.clone())); }
    }
    /// Whether there is a flight computer on board, with a screen and a keyboard.
    pub fn computer(&self) -> bool { switches::airliner(&self.set) }
    /// A key of the captain's flight computer: a letter or figure, "SLASH", "DOT", "SP", "PLUSMINUS", "CLR", "OVFY", "L1" to "R6" beside the screen, "up", "down", "left", "right", or a page such as "init" or "f-pln".
    pub fn computer_key(&mut self, key: &str) {
        if !self.computer() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return } let side = |c: char| key.len() == 2 && key.starts_with(c) && key.ends_with(|c: char| ('1'..='6').contains(&c));
        let what = if side('L') { format!("lskbutton(\"{}\", 0);", &key[1..]) } else if side('R') { format!("rskbutton(\"{}\", 0);", &key[1..]) } else if ["up", "down", "left", "right"].contains(&key) { format!("arrowbutton(\"{key}\", 0);") } else if key.starts_with(|c: char| c.is_ascii_lowercase()) { format!("pagebutton(\"{key}\", 0);") } else { format!("button(\"{key}\", 0);") };
        if let Err(e) = self.vm.eval("mcdu", &what) { self.note(format!("flight computer, {key}: {e}")) }
    }
    /// The plan in the flight computer: from, to, height in feet and the points between. Nothing if none was entered.
    #[allow(clippy::type_complexity)]
    pub fn plan(&self) -> Option<(String, String, f64, Vec<(String, f64, f64)>)> {
        if let Some(w) = &self.wire { return w.wire.filed.clone().map(|(from, to, high)| { let mut via = w.wire.route.clone(); via.retain(|p| p.0 != to); (from, to, high, via) }) }
        if !self.computer() { return None } let s = self.vm.call_global("_filed", &[]).ok()?.text(); let mut p = s.split('|'); let (from, to) = (p.next().filter(|s| s.len() == 4)?.to_string(), p.next()?.to_string());
        let high = p.next()?.parse().unwrap_or(0.0); Some((from, to, high, p.next()?.split(';').filter_map(|w| { let mut w = w.split(','); Some((w.next().filter(|n| !n.is_empty())?.to_string(), w.next()?.parse().ok()?, w.next()?.parse().ok()?)) }).collect()))
    }
    /// The co-pilot turns the knob for the height in the window above the screens, as is done after every clearance.
    pub fn dial_height(&mut self, ft: f64) {
        if let Some(mut w) = self.wire.take() { let n = self.now(&w, 1.0 / 60.0); w.wire.height = (ft / 100.0).round().clamp(1.0, 430.0) * 100.0; if w.wire.ap && !matches!(w.wire.up, wire::Up::Slope | wire::Up::Flare | wire::Up::Rollout) { w.wire.go(&n) } self.wire = Some(w); return }
        if !self.computer() { return } self.props.set("/it-autoflight/input/alt", (ft / 100.0).round().clamp(1.0, 490.0) * 100.0);
        // A climb that has begun keeps its old goal until the knob is pulled. Not on the ground, in the first moments after it, nor on a landing beam.
        let pull = "if (Position.gearAglFt.getValue() > 1400 and Output.vert.getValue() != 2 and Output.vert.getValue() != 6 and Output.vert.getValue() != 7 and (Output.ap1.getBoolValue() or Output.ap2.getBoolValue())) ITAF.setVertMode(4);"; if let Err(e) = self.vm.eval("fmgc", pull) { self.note(format!("height window: {e}")) }
    }
    /// A big jet with a plain autopilot, which follows a route without a keyboard for it.
    pub fn wired(&self) -> bool { self.wire.is_some() }
    /// Enters a whole plan, as a crew would before the doors close.
    pub fn enter(&mut self, from: &str, runway: &str, to: &str, high_ft: f64, number: &str, via: &[(String, f64, f64)]) {
        if self.wire.is_some() {
            let list: Vec<nasal::Val> = via.iter().flat_map(|v| [v.0.as_str().into(), v.1.into(), v.2.into()]).collect(); let end = self.vm.call_global("_plan_jet", &[from.into(), runway.into(), to.into(), high_ft.into(), nasal::Val::vec(list)]).inspect_err(|e| self.vm.error(e.clone())).map_or(String::new(), |v| v.text());
            // The destination itself is the last point to fly to.
            let last = end.split_once(',').and_then(|(a, b)| Some((to.to_string(), a.parse().ok()?, b.parse().ok()?))); if let Some(w) = &mut self.wire { w.wire.route = via.iter().cloned().chain(last).collect(); w.wire.leg = 0; w.wire.filed = Some((from.into(), to.into(), high_ft)) } return
        }
        if !self.computer() { return } let via: Vec<nasal::Val> = via.iter().flat_map(|v| [v.0.as_str().into(), v.1.into(), v.2.into()]).collect(); let _ = self.vm.call_global("_file", &[from.into(), runway.into(), to.into(), (high_ft / 100.0).round().into(), number.into(), nasal::Val::vec(via)]).inspect_err(|e| self.vm.error(e.clone()));
    }
    /// Puts the aircraft somewhere, repaired, with the engine running or everything cold.
    pub fn place(&mut self, at: &Placement) -> Result<(), String> {
        self.start = Some(*at); self.vm.budget.set(0.0);
        self.broken = false; self.goal = None; self.left = 0.0; self.sink = 0.0; self.flight.crashed = None;
        self.held.clear(); self.arming = 0.0; self.rest_gen = 0.0; self.mend(); self.nose = 0.0; if let Some(w) = &mut self.wire { w.wire.fresh(); w.out = wire::Out::default() }
        for n in ["/controls/flight/aileron", "/controls/flight/elevator", "/controls/flight/rudder", "/controls/gear/brake-left", "/controls/gear/brake-right"] { self.props.set(n, 0.0) }
        self.fg.parking.set_bool(true);
        self.props.node("/sim/crashed").set_bool(false);
        self.props.node("/sim/presets/airspeed-kt").set(at.airspeed_kt.max(1.0));
        self.weather();
        // Setting the wheels down presses them harder than any landing. The model forgives that only in the first moment of its own clock, which runs on through every later flight.
        self.spare(true);
        // An airliner wakes up on its wheels wherever it is going: its generators, pumps and computers need the whole procedure.
        let jet = switches::airliner(&self.set); let ground = Placement { on_ground: true, airspeed_kt: 0.0, ..*at }; let first = if jet { &ground } else { at };
        if jet { self.gear_lever(true); self.flap_lever.set(0.0); self.props.set("/controls/flight/speedbrake", 0.0); self.forward(); for n in self.nodes(&Act::Throttle) { n.set(0.0) } }
        self.level.set((jet && !at.on_ground).then_some(f64::NAN));
        self.begin(first)?;
        self.publish(0.0);
        if self.awake { self.pulse("/sim/signals/reinit") }
        self.awake = true;
        // Some aircraft only wake their systems on this signal, so it is given again after every move.
        self.pulse("/sim/signals/fdm-initialized");
        // The Dreamliner jams its wheels for good when they are out above 270 knots, which every start in the air would do, and its wide map sleeps until a button is pressed.
        if self.set.starts_with("787-") && let Err(e) = self.vm.eval("b787", "gears.update = func {}; if (getprop('/controls/navigation/init') != 1) { nav.init(); nd.init(); setprop('/controls/navigation/init', 1); }") { self.note(format!("787 map: {e}")) }
        self.repair();
        self.idle(0.5);
        self.fill(at.fuel);
        self.cranks.clear(); if at.engines_running { self.start_up(first) } else { self.stop() }
        self.fg.parking.set_bool(at.on_ground);
        if jet { self.brief(at.on_ground && at.engines_running) } else if let Some(w) = &self.wire { self.rotate_kt = (w.wire.landing(self.jsb.weight.get()) * 1.1).round() }
        if !at.on_ground {
            // The start script may still have its hand on the starter.
            for n in self.nodes(&Act::Starter) { assign(&n, 0.0) }
            if jet { self.fold(at.airspeed_kt < 200.0) } self.level.set(None); self.begin(at)?; if jet { self.cruise(at) } else { self.trim(at) }
        }
        self.idle(0.1);
        self.publish(0.0);
        self.rest();
        self.spare(false);
        self.fresh = true;
        self.vm.popups.borrow_mut().clear();
        // From here on its many scripts take turns, so that no single picture waits for all of them.
        if switches::glass(&self.set) { self.vm.budget.set(0.003) }
        Ok(())
    }
    /// The handle of an airliner's wheels rests down at 3 and up at 0. Crews arm the spoilers with the wheels, so that they come up by themselves at touchdown.
    fn gear_lever(&self, down: bool) { self.props.set("/controls/gear/lever-cockpit", if down { 3.0 } else { 0.0 }); self.arm(down && !self.flight.on_ground) }
    fn arm(&self, on: bool) { self.props.node("/controls/flight/speedbrake-arm").set_bool(on) }
    /// Wheels and flaps as they are in the air, at once: while an airliner's own start procedure runs on the ground, they move without delay.
    fn fold(&mut self, slow: bool) {
        self.gear_lever(slow); self.arm(false); self.flap_lever.set(if slow { self.flap_stops[3] } else { 0.0 }); for n in self.nodes(&Act::Throttle) { n.set(if slow { 0.5 } else { 0.55 }) }
        // The engines take their time to speed up, so they do that here, with the brakes on.
        for _ in 0..330 { self.advance(1.0 / 30.0) } let busy = self.props.node("/systems/acconfig/autoconfig-running"); busy.set_bool(true);
        for _ in 0..6 { self.advance(1.0 / 30.0) } busy.set_bool(false); self.broken = false; self.flight.crashed = None;
    }
    /// Flies an airliner on the spot until power and speed are as a crew would have them. Its computers do the trimming.
    fn cruise(&mut self, at: &Placement) {
        const DT: f64 = 1.0 / 30.0; let slow = at.airspeed_kt < 200.0; self.flight.on_ground = false; self.fg.parking.set_bool(false); self.vm.budget.set(0.003); let trace = std::env::var_os("TRACE").is_some();
        let spot = ["lat-gc-deg", "long-gc-deg", "h-sl-ft"].map(|n| self.props.node(&format!("/fdm/jsbsim/position/{n}"))); let start = spot.each_ref().map(|n| n.get());
        // An approach begins on the way down: three degrees, at the speed it is flown at.
        let aim = if slow { at.airspeed_kt * -5.3 } else { 0.0 };
        let (mut climb, mut power, mut speed, mut steady) = (0.0f64, if slow { 0.5f64 } else { 0.55 }, at.airspeed_kt, 0); let wheel = self.props.node("/fdm/jsbsim/gear/unit[1]/pos-norm");
        for i in 0..600 {
            if trace && i % 30 == 0 { let f = &self.flight; println!("  #   settling {i}: {:.0} kt, {:+.0} fpm, pitch {:.1}, alpha {:.1}, roll {:.1}, heading {:.0}, n1 {:.0}, power {power:.2}, gear {:.2}, flaps {:.2}, floor {}, law {}, elevator {:.2}", f.ias_kt, f.vs_fpm, f.pitch, f.alpha, f.roll, f.heading, f.engines[0].n1, wheel.get(), f.flaps, self.props.node("/systems/fadec/alpha-floor-switch").get(), self.props.node("/it-fbw/law").get(), self.fg.elevator.get()) }
            self.advance(DT); for (n, v) in spot.iter().zip(start) { n.set(v) } let f = &self.flight;
            let (faster, wrong) = ((f.ias_kt - speed) / DT, at.airspeed_kt - f.ias_kt); speed = f.ias_kt; let rising = (f.vs_fpm - climb) / DT; climb = f.vs_fpm;
            // The stick asks for more or less than one g, so it is the way up and down that it steers.
            let pull = ((climb - aim) * -3e-4 - rising * 2e-4).clamp(-0.4, 0.4); power = (power + (wrong * 0.01 - faster * 0.08).clamp(-0.3, 0.3) * DT).clamp(0.0, 0.95); let roll = (f.roll * -0.02).clamp(-0.3, 0.3);
            let c = &self.fg; c.elevator.set(-pull); c.aileron.set(roll); for e in self.engines.iter().take(2) { e.throttle.set(power) }
            steady = if wrong.abs() < 2.0 && faster.abs() < 0.4 && (f.vs_fpm - aim).abs() < 150.0 && (wheel.get() - slow as u8 as f64).abs() < 0.01 { steady + 1 } else { 0 }; if steady > 45 { break }
        }
        for n in [&self.fg.elevator, &self.fg.aileron, &self.fg.rudder] { n.set(0.0) } self.arm(slow); self.push(); self.hand_over();
    }
    /// Hands the flight model its first position and speed.
    fn begin(&mut self, at: &Placement) -> Result<(), String> {
        let ic = |k: &str, v: f64| self.props.set(&format!("/fdm/jsbsim/ic/{k}"), v);
        // Airflow angles first: at rest JSBSim works the heading out from the direction of travel when they are set.
        let nose = if at.on_ground || !switches::airliner(&self.set) { 0.0 } else if at.airspeed_kt < 200.0 { 5.0 } else { 3.5 };
        ic("alpha-deg", nose); ic("beta-deg", 0.0); ic("lat-geod-deg", at.lat); ic("long-gc-deg", at.lon); ic("phi-deg", 0.0); ic("theta-deg", nose); ic("psi-true-deg", at.heading);
        ic("p-rad_sec", 0.0); ic("q-rad_sec", 0.0); ic("r-rad_sec", 0.0);
        if at.on_ground { ic("vg-kts", 0.0); ic("vc-kts", 0.0); ic("h-agl-ft", 6.0) } else { ic("h-sl-ft", at.alt_m / FT); ic("vc-kts", at.airspeed_kt); ic("gamma-deg", 0.0) }
        // Systems inside the flight model read these in the very first step and divide by them.
        let f = &self.fg; f.lat.set(at.lat); f.lon.set(at.lon); f.alt.set(at.alt_m / FT); f.heading.set(at.heading);
        // Wheels that were folded on the ground would go on saying that they stand on it.
        if !at.on_ground { for i in 0..self.wheels.len() { if let Some(n) = self.props.find(&format!("/fdm/jsbsim/gear/unit[{i}]/WOW")) { n.set(0.0) } } }
        self.fdm.run_ic()?;
        // JSBSim's trim writes outside its memory when a force is not a number.
        // Now and then the first moment of a turboprop is one of these; asked again, it starts from clean numbers.
        for go in 0..4 {
            if self.jsb.az.get().is_finite() { break }
            if std::env::var_os("TRACE").is_some() { for n in ["forces/fbz-aero-lbs", "forces/fbz-gear-lbs", "forces/fbz-prop-lbs", "forces/fbz-external-lbs", "forces/fbx-prop-lbs", "moments/l-prop-lbsft", "inertia/weight-lbs", "aero/alpha-rad", "aero/qbar-psf", "propulsion/engine[0]/thrust-lbs", "propulsion/engine[1]/thrust-lbs", "propulsion/engine[0]/propeller-rpm", "propulsion/engine[0]/advance-ratio", "propulsion/engine[0]/blade-angle", "propulsion/engine[0]/power-hp", "propulsion/engine[0]/n1", "propulsion/engine[0]/itt-c", "atmosphere/density-altitude", "atmosphere/rho-slugs_ft3", "atmosphere/T-R", "velocities/vt-fps", "velocities/p-rad_sec"] { println!("@@ try {go}: {n} {}", self.props.node(&format!("/fdm/jsbsim/{n}")).get()) } }
            for e in 0..self.engines.len() { for p in ["set-running", "propeller-rpm"] { if let Some(n) = self.props.find(&format!("/fdm/jsbsim/propulsion/engine[{e}]/{p}")) { n.set(0.0) } } } self.fdm.run_ic()?;
        }
        if !self.jsb.az.get().is_finite() { return Err(format!("{} starts with forces that are not numbers", self.set)) }
        if at.on_ground { if let Err(e) = self.fdm.trim(2) { self.note(format!("ground trim: {e}")) } }
        self.hand_over();
        Ok(())
    }
    /// Starts the engines of a big jet the way its computers do: air turns them, fuel comes at a fifth of their speed, and the starter lets go once they run by themselves. Two at a time.
    fn crank(&mut self) {
        self.cranks = (0..self.engines.len()).rev().filter(|&i| !self.fdm.engine(i).running).collect(); self.cranked = 0.0;
        for &i in &self.cranks { let e = &self.engines[i]; e.cutoff.set_bool(true); e.throttle.set(0.0) }
    }
    fn cranking(&mut self, dt: f64) {
        if self.cranks.is_empty() { return } self.cranked += dt; let pair: Vec<usize> = self.cranks.iter().copied().take(if self.engines.len() > 2 { 2 } else { 1 }).collect();
        for i in pair { let now = self.fdm.engine(i); let e = &self.engines[i]; if self.cranked > 90.0 || now.running && now.n2 > 52.0 { e.starter.set_bool(false); self.cranks.retain(|k| *k != i); if self.cranks.len() % 2 == 0 || self.engines.len() < 3 { self.cranked = 0.0 } continue } e.starter.set_bool(true); if now.n2 > 20.0 { e.cutoff.set_bool(false) } }
    }
    /// The checklist, then the engine: with the starter on the ground, already turning in the air.
    fn start_up(&mut self, at: &Placement) {
        if let Some((module, src)) = switches::start_script(&self.set) { if let Err(e) = self.vm.eval(module, src) { self.note(format!("start: {e}")) } } else { self.checklist() }
        self.fg.parking.set_bool(true);
        if switches::jet(&self.set) { self.light(); for act in [Act::Beacon, Act::Navigation, Act::Strobe, Act::Landing, Act::Taxi] { for n in self.nodes(&act) { assign(&n, 1.0) } } }
        if !at.on_ground { self.idle(switches::wake(&self.set)); return }
        // An airliner's own procedure first runs the small engine in the tail, which then starts the big ones.
        let busy = self.props.find("/systems/acconfig/autoconfig-running").filter(|_| switches::airliner(&self.set));
        for i in 0..if busy.is_some() { 3600 } else { 450 } {
            self.advance(1.0 / 30.0);
            if i % 60 == 0 && std::env::var_os("TRACE").is_some() { println!("  #   waking {i}: busy {}, small engine {:.0}, n1 {:.0} {:.0}, wow {}, notes {:?}", busy.as_ref().is_some_and(|b| b.bool()), self.props.node("/engines/engine[2]/n1").get(), self.props.node("/engines/engine[0]/n1").get(), self.props.node("/engines/engine[1]/n1").get(), self.props.node("/fdm/jsbsim/position/wow").get(), self.vm.popups.borrow()) }
            if let Some(b) = &busy { if i > 30 && !b.bool() { break } } else if (0..self.fdm.engines()).any(|i| self.fdm.engine(i).running) && self.elapsed > 6.0 { break }
        }
        // Let the engine find its idle and the gyros theirs.
        for _ in 0..90 { self.advance(1.0 / 30.0) }
    }
    /// A big jet's engines, turning at once.
    fn light(&mut self) {
        for e in &self.engines { e.cutoff.set_bool(false); e.starter.set_bool(false); e.throttle.set(0.0) } self.push(); self.props.set("/fdm/jsbsim/propulsion/set-running", -1.0);
    }
    /// A plain start for aircraft without a script of their own.
    fn checklist(&mut self) {
        for (act, value) in [(Act::Battery, 1.0), (Act::Alternator, 1.0), (Act::Avionics, 1.0), (Act::Magnetos, 3.0), (Act::Mixture, 1.0), (Act::Propeller, 1.0), (Act::Throttle, 0.15), (Act::FuelPump, 1.0), (Act::Beacon, 1.0), (Act::Navigation, 1.0), (Act::Strobe, 1.0)] { for n in self.nodes(&act) { assign(&n, value) } }
        for e in &self.engines { e.cutoff.set_bool(false); e.condition.set(1.0) }
        for n in self.nodes(&Act::Starter) { n.set_bool(true); self.held.push((n, 4.0)) }
    }
    /// Steady level flight at the wanted speed.
    fn trim(&mut self, at: &Placement) {
        self.flap_lever.set(0.0); self.fg.flaps.set(0.0);
        self.push();
        if at.engines_running { self.props.set("/fdm/jsbsim/propulsion/set-running", -1.0) }
        if self.wire.is_some() { return self.level_off(at) } if switches::settles(&self.set) { return self.settle(at) }
        for e in &self.engines { e.jsb_throttle.set(0.6) }
        if let Err(e) = self.fdm.trim(1) { self.note(format!("trim: {e}")) }
        self.fg.elevator_trim.set(self.jsb.pitch_trim.get());
        self.fg.aileron.set(self.jsb.aileron.get());
        self.fg.rudder.set(-self.jsb.rudder.get());
        for e in &self.engines { e.throttle.set(e.jsb_throttle.get()) }
        self.hand_over();
    }
    /// The same for a big jet: its own computer flies it on the spot, with wheels and flaps as they belong to the speed.
    fn level_off(&mut self, at: &Placement) {
        const DT: f64 = 1.0 / 30.0; let slow = at.airspeed_kt < 200.0; self.fg.gear_down.set_bool(slow); self.props.set("/fdm/jsbsim/gear/gear-pos-norm", slow as u8 as f64); self.flap_lever.set(if slow { *self.flap_stops.last().unwrap_or(&1.0) } else { 0.0 }); self.flight.on_ground = false;
        let spot = ["lat-gc-deg", "long-gc-deg", "h-sl-ft"].map(|n| self.props.node(&format!("/fdm/jsbsim/position/{n}"))); let start = spot.each_ref().map(|n| n.get()); for e in &self.engines { e.throttle.set(0.5) }
        let aim = if slow { at.airspeed_kt * -5.3 } else { 0.0 }; let mut steady = 0; let mut power = 0.5f64; let mut speed = at.airspeed_kt;
        for i in 0..1500 {
            if let Some(w) = &mut self.wire { let x = &mut w.wire; x.ap = true; x.athr = false; x.up = wire::Up::Rate(aim); x.side = wire::Side::Heading; x.heading = at.heading; w.shown.1 = [true, false]; w.lamps[0].set_bool(true); if w.words { w.lamps[0].set_str("eng") } }
            self.advance(DT); for (n, v) in spot.iter().zip(start) { n.set(v) } let f = &self.flight;
            let (faster, wrong) = ((f.ias_kt - speed) / DT, at.airspeed_kt - f.ias_kt); speed = f.ias_kt; power = (power + (wrong * 0.012 - faster * 0.09).clamp(-0.2, 0.2) * DT).clamp(0.0, 1.0); for e in &self.engines { e.throttle.set(power) }
            steady = if i > 300 && wrong.abs() < 1.5 && faster.abs() < 0.3 && (f.vs_fpm - aim).abs() < 80.0 && f.roll.abs() < 1.0 { steady + 1 } else { 0 }; if steady > 45 { break }
        }
        if let Some(w) = &mut self.wire { w.wire.hold(aim, self.flight.tas_kt); w.shown.1 = [false; 2]; for n in &w.lamps { if w.words { n.set_str("off") } else { n.set_bool(false) } } } self.push(); self.hand_over();
    }
    /// Flies on the spot, hands on the controls, until power, speed and trim agree.
    fn settle(&mut self, at: &Placement) {
        const DT: f64 = 1.0 / 30.0;
        let spot = ["lat-gc-deg", "long-gc-deg", "h-sl-ft"].map(|n| self.props.node(&format!("/fdm/jsbsim/position/{n}")));
        let start = spot.each_ref().map(|n| n.get());
        // The start script leaned the engine by the air of the last place, so the lever follows the new air until it is right.
        let rich = switches::best_mixture(&self.set).map(|p| (self.props.node(p), self.nodes(&Act::Mixture)[0].clone()));
        let (mut pitch, mut trim, mut lean, mut pedal, mut power, mut speed, mut steady) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.6f64, at.airspeed_kt, 0);
        for _ in 0..1800 {
            self.advance(DT);
            for (n, v) in spot.iter().zip(start) { n.set(v) }
            let f = &self.flight;
            let (faster, wrong) = ((f.ias_kt - speed) / DT, at.airspeed_kt - f.ias_kt); speed = f.ias_kt;
            pitch = (pitch + (f.vs_fpm * -0.003).clamp(-2.0, 2.0) * DT).clamp(-15.0, 15.0);
            let pull = (pitch - f.pitch) * 0.05 - f.spin.x * 0.35;
            trim = (trim + pull * DT).clamp(-1.0, 1.0);
            power = (power + (wrong * 0.01 - faster * 0.1) * DT).clamp(0.0, 1.0);
            let off = (at.heading - f.heading + 540.0).rem_euclid(360.0) - 180.0;
            let (roll, yaw) = ((off.clamp(-10.0, 10.0) - f.roll) * 0.03 + f.spin.z * 0.2, f.beta * 0.02);
            lean = (lean + roll * 0.3 * DT).clamp(-0.5, 0.5); pedal = (pedal + yaw * 0.3 * DT).clamp(-0.5, 0.5);
            let c = &self.fg;
            c.elevator.set(-pull); c.elevator_trim.set(-trim); c.aileron.set(roll); c.aileron_trim.set(lean); c.rudder.set(yaw); c.rudder_trim.set(pedal);
            for e in &self.engines { e.throttle.set(power) }
            if let Some((best, lever)) = &rich { lever.set(best.get()) }
            steady = if wrong.abs() < 0.5 && faster.abs() < 0.1 && f.vs_fpm.abs() < 30.0 && pull.abs() < 0.01 && roll.abs() < 0.01 && yaw.abs() < 0.002 { steady + 1 } else { 0 };
            if steady > 60 { break }
        }
        for n in [&self.fg.elevator, &self.fg.aileron, &self.fg.rudder] { n.set(0.0) }
        self.push();
        self.hand_over();
    }
    /// Undoes damage the way the aircraft's own repair does.
    /// Nothing breaks while the aircraft is being set down.
    fn spare(&self, on: bool) { if let Some(n) = self.props.find("/fdm/jsbsim/damage/repairing") { n.set_bool(on) } }
    fn repair(&mut self) {
        for i in 0..self.wheels.len() { for b in ["gear", "contact"] { if let Some(n) = self.props.find(&format!("/fdm/jsbsim/{b}/unit[{i}]/broken")) { n.set_bool(false) } } }
        self.wing.set(0.0);
        if self.set == "c172p" && let Err(e) = self.vm.eval("c172p", "reset_all_damage(); reset_system();") { self.note(format!("repair: {e}")) }
    }
    fn stop(&mut self) {
        if let Some((module, src)) = switches::stop_script(&self.set) { if let Err(e) = self.vm.eval(module, src) { self.note(format!("shut down: {e}")) } }
        else { for act in [Act::Magnetos, Act::Mixture, Act::Throttle, Act::Battery, Act::Alternator, Act::Avionics, Act::FuelPump, Act::Beacon, Act::Strobe, Act::Navigation, Act::Landing, Act::Taxi] { for n in self.nodes(&act) { assign(&n, 0.0) } } for e in &self.engines { e.cutoff.set_bool(true) } }
        if let Some(at) = self.start { self.fill(at.fuel) }
    }
    fn fill(&mut self, share: f64) {
        // In the DR400 "selected" means the tank feeding the engine, not the only one with fuel in it.
        let any = self.set != "dr400-dauphin" && self.tanks.iter().any(|t| t.selected.bool() && t.capacity > 1.0);
        for t in &mut self.tanks { if t.capacity > 1.0 { t.share.set(if !any || t.selected.bool() { share.clamp(0.0, 1.0) } else { 0.0 }) } else { t.share.set(1.0) } }
        self.fuel();
    }
    /// Rules and scripts run, the aircraft does not move.
    fn idle(&mut self, seconds: f64) { let n = (seconds * 30.0).ceil() as usize; for _ in 0..n { self.think(1.0 / 30.0); self.push() } }
    fn pulse(&mut self, path: &str) { let n = self.props.node(path); n.set_bool(false); self.vm.tick(0.0); n.set_bool(true); self.vm.tick(0.0) }
    fn note(&mut self, s: String) { if !self.problems.contains(&s) { self.problems.push(s) } }
    fn nodes(&self, act: &Act) -> Vec<Node> {
        switches::paths(&self.set, act).iter().flat_map(|p| if p.contains("[*]") { (0..self.engines.len().max(1)).map(|i| p.replace("[*]", &format!("[{i}]"))).collect() } else { vec![p.to_string()] }).map(|p| self.props.node(&p)).collect()
    }

    /// What is done for the pilot from now on.
    pub fn help(&mut self, help: Help) {
        self.help = help; self.jsb.breaks.set(help.breaks as u8 as f64);
        if let Some(n) = self.props.find("/engines/active-engine/carb_icing_allowed") { n.set_bool(help.ice) }
    }
    /// Sets the mixture for the most power in the air of the moment. A lever pulled all the way back stops the engine and stays there.
    fn lean(&mut self) {
        if self.engines.is_empty() || !self.fdm.engine(0).running || self.fdm.engine(0).turboprop || self.fdm.engine(0).jet { return }
        // The flight model burns a mixture 1.3 times the lever's place, richer as the air gets thinner; the most power is at about 1.15.
        let best = switches::best_mixture(&self.set).map_or(0.885 * self.jsb.pressure_psf.get() / 2116.2, |p| self.props.get(p)).clamp(0.2, 1.0);
        for n in self.nodes(&Act::Mixture) { if n.get() > 0.05 { n.set(best) } }
    }
    /// Moves everything on by one frame.
    pub fn update(&mut self, pilot: &Pilot, air: &Air, clock: &Clock, dt: f64) {
        self.air = *air; self.clock = *clock;
        if self.help.lean { self.lean() }
        self.fg.inside.set_bool(pilot.inside);
        // Models leave out their own pilot in the captain's view, which some know by its number and others by its name.
        self.fg.view.set(!pilot.inside as u32 as f64);
        self.props.node("/sim/current-view/name").set_str(if pilot.inside { "Cockpit View" } else { "Chase View" });
        self.hands_on(pilot); self.glide(dt.min(0.1));
        // After a long hitch the flight slows down for a moment instead of leaping ahead.
        if dt > 0.0 {
            self.advance(dt.min(0.1).max(if self.fresh { 2.0 / RATE } else { 0.0 }));
            // The weather of the place comes with this first step; needles set before it would take the change for a dive.
            // Between the static ports and the needles some aircraft have a valve of their own in the flight model, which takes a step to pass it on.
            if std::mem::take(&mut self.fresh) { self.weather(); self.avionics.settle(); self.advance(2.0 / RATE); self.weather(); self.rest(); self.light_up() }
        }
    }
    /// Whoever started the engine in the dark also lit the instruments and the navigation lights.
    fn light_up(&mut self) {
        if self.air.sun_height > -3.0 || !self.start.is_some_and(|s| s.engines_running) { return }
        for act in [Act::Panel, Act::Navigation] { for n in self.nodes(&act) { assign(&n, 1.0) } }
    }
    /// Needles and drums as a long quiet moment here would leave them. A pilot with the engine running has also set the altimeter.
    fn rest(&mut self) {
        self.avionics.settle();
        if !self.start.is_some_and(|s| s.engines_running) { return }
        let setting = self.fg.pressure_sl.get();
        for i in 0..2 { if let Some(n) = self.props.find(&format!("/instrumentation/altimeter[{i}]/setting-inhg")) { n.set(setting) } }
        self.avionics.settle();
    }
    fn advance(&mut self, dt: f64) {
        // Its guard against slow flight takes over the stick. The real one hands it back half a second after the stick is let go and the air meets the wing at a safe angle again; this one held on and stood the aircraft on its tail.
        if switches::airliner(&self.set) { let [.., held, angle, safe] = &self.jet; self.calm = if self.fg.elevator.get().abs() < 0.08 && angle.get() < safe.get() { self.calm + dt } else { 0.0 }; if self.calm > 0.5 && held.get() > 0.0 { held.set(0.0) } }
        self.weather();
        self.think(dt);
        self.steer(dt); self.push(); if self.tow.is_some() { self.tug(dt) }
        self.left += dt;
        let full: Vec<f64> = if self.help.burns { vec![] } else { (0..self.tanks.len()).map(|i| self.fdm.tank(i).gallons).collect() };
        self.stand();
        while self.left >= 1.0 / RATE {
            self.left -= 1.0 / RATE;
            if self.broken { continue }
            // How fast the aircraft and the ground close in, feet a second. Mountain strips fall away under the wheels, and mountainsides rise.
            let (j, (_, up)) = (&self.jsb, self.fdm.ground(self.flight.lat, self.flight.lon));
            self.sink = j.vd.get() * up[2] - j.ve.get() * up[0] - j.vn.get() * up[1];
            if let Err(e) = self.fdm.step() { self.note(format!("flight model: {e}")); self.broken = true }
            // A very hard blow can throw the flight model out of all bounds, and one step further on it would end the whole program.
            let j = &self.jsb; let sane = |n: &Node, most: f64| n.get().abs() < most;
            if !j.phi.get().is_finite() || !sane(&j.vrp_radius, 2.2e7) || ![&j.vn, &j.ve, &j.vd].iter().all(|v| sane(v, 1200.0)) || ![&j.p, &j.q, &j.r].iter().all(|v| sane(v, 60.0)) { self.broken = true; self.flight.crashed.get_or_insert("The aircraft broke apart".into()); }
        }
        for (i, g) in full.into_iter().enumerate() { self.fdm.set_tank(i, g) }
        if !self.broken { self.publish(dt) }
        self.avionics.update(dt);
    }
    /// Turns the wheel under the nose of a small aircraft. A real one is pushed over by springs and skids or tips long before it bites, so the faster it rolls the less of the
    /// turn is left: about a sixth of a g sideways, and at walking pace never faster round than 25 degrees a second. An airliner's tiller has its own computer for this.
    fn steer(&mut self, dt: f64) {
        self.rough += dt; if self.rest_gen > 0.0 { self.rest_gen -= dt; if self.rest_gen <= 0.0 { for k in 1..3 { self.props.node(&format!("/controls/electrical/switches/gen-{k}")).set_bool(true) } } }
        if self.faults.contains(&sim::Fault::Leak) { let all: f64 = self.tanks.iter().map(|t| t.capacity).sum(); for i in 0..self.tanks.len() { let now = self.fdm.tank(i).gallons; if now > 0.0 { self.fdm.set_tank(i, (now - self.tanks[i].capacity.max(all * 0.02) / 720.0 * dt).max(0.0)) } } self.tell_fuel() }
        if self.faults.contains(&sim::Fault::Electrics) && !switches::airliner(&self.set) { for act in [Act::Battery, Act::Alternator] { for n in self.nodes(&act) { if n.get() != 0.0 { assign(&n, 0.0) } } } }
        let v = self.flight.gs_kt * 0.5144; let want = self.fg.rudder.get().clamp(-1.0, 1.0) * sharp(v); self.nose += (want - self.nose).clamp(-1.8 * dt, 1.8 * dt); self.fly(dt);
    }
    /// What the big jet's own computer makes of the stick, the panel and the instruments.
    fn now(&self, w: &Wired, dt: f64) -> wire::Now {
        let (f, c, g) = (&self.flight, &self.fg, |i: usize| w.read[i].get()); let loc = w.loc[0].bool() && w.loc[1].bool(); let aside = w.loc[2].get(); let far = w.loc[4].get();
        wire::Now { dt, qbar: g(0), area: g(1), chord: g(2), span: g(3), iyy: g(4), ixx: g(5), qdot: g(6), pdot: g(7), flaps: g(8), q: self.jsb.q.get(), p: self.jsb.p.get(), alpha: f.alpha, beta: f.beta, pitch: f.pitch, roll: f.roll, heading: f.heading, track: if f.gs_kt > 30.0 { f.track } else { f.heading }, gs: f.gs_kt, tas: f.tas_kt, ias: f.ias_kt, alt: f.alt_ft, vs: f.vs_fpm, agl: f.agl_ft, ground: f.on_ground, lat: f.lat, lon: f.lon, weight: self.jsb.weight.get(),
            stick: [-c.elevator.get().clamp(-1.0, 1.0), c.aileron.get().clamp(-1.0, 1.0), c.rudder.get().clamp(-1.0, 1.0)], lever: self.engines.first().map_or(0.0, |e| e.throttle.get()), beam: loc.then(|| ((aside / far.max(1.0)).clamp(-1.0, 1.0).asin().to_degrees(), aside, w.loc[3].get())), slope: (loc && self.props.node("/instrumentation/nav[0]/gs-in-range").bool()).then(|| w.loc[5].get()) }
    }
    fn fly(&mut self, dt: f64) {
        let Some(mut w) = self.wire.take() else { return }; let n = self.now(&w, dt); let c = &self.fg;
        // Its own autopilot may have had a hand on these; the stick belongs to the pilot.
        c.elevator.set(-self.hands.pitch); c.aileron.set(self.hands.roll); c.rudder.set(self.hands.yaw); let n = wire::Now { stick: [self.hands.pitch, self.hands.roll, self.hands.yaw], ..n };
        // Knobs and buttons turned on the panel itself.
        let seen = [0, 1, 2].map(|i| w.windows[i].get()); let ((was, lit), on) = (w.shown, [w.lamp(0), w.lamp(1)]);
        if seen[0] != was[0] { w.wire.heading = (seen[0] + VARIATION).rem_euclid(360.0) } if seen[1] != was[1] && seen[1] > 0.0 { w.wire.height = seen[1]; if w.wire.ap && matches!(w.wire.up, wire::Up::Level(_) | wire::Up::Change) && !n.ground { w.wire.go(&n) } } if seen[2] != was[2] && seen[2] > 60.0 { w.wire.speed = seen[2] }
        if on[0] != lit[0] { if on[0] { w.wire.engage(&n); } else { w.wire.release() } } if on[1] != lit[1] { w.wire.athr = on[1] && !n.ground }
        // The Dreamliner's recordings are as loud at idle as at full power; they follow the engines instead, and its cabin is a quiet one.
        if self.set.starts_with("787-") { let power = self.engines.iter().map(|e| e.out[15].get()).fold(0.0, f64::max); let p = ((power - 20.0) / 80.0).clamp(0.0, 1.0); self.props.set("/sim/sound/volume", if self.fg.inside.bool() { 0.14 + 0.4 * p } else { 0.7 + 1.3 * p }) }
        let before = w.wire.ap; w.out = w.wire.update(&n); if !w.wire.route.is_empty() { let at = (w.wire.leg + 1).min(w.wire.route.len()) as f64; self.props.set("/autopilot/route-manager/current-wp", at); self.props.set("/flight-management/flightplan/currentWpt", at); if let Some(p) = w.wire.route.get(w.wire.leg) { let (far, way) = geo::distance_bearing((n.lat, n.lon), (p.1, p.2)); self.props.set("/instrumentation/gps/wp/leg-distance-nm", far / 1852.0); self.props.set("/instrumentation/gps/wp/leg-mag-course-deg", way) } } if before && !w.wire.ap && !n.ground { self.vm.popups.borrow_mut().push("Autopilot off".into()) }
        if let Some(p) = w.out.power { for e in &self.engines { e.throttle.set(p) } }
        let x = &w.wire; let show = [((x.heading - VARIATION).round() + 360.0) % 360.0, (x.height / 10.0).round() * 10.0, x.speed.round()]; if x.ap || x.athr { for (n, v) in w.windows.iter().zip(show) { if n.get() != v { n.set(v) } } } w.shown.0 = [0, 1, 2].map(|i| w.windows[i].get());
        for (i, v) in [x.ap, x.athr].into_iter().enumerate() { if w.lamp(i) != v { if w.words { w.lamps[i].set_str(if v { "eng" } else { "off" }) } else { w.lamps[i].set_bool(v) } } w.shown.1[i] = v }
        self.wire = Some(w);
    }
    /// The airliner's own model knows many faults by name.
    fn deep(&self, f: sim::Fault, on: bool) {
        if !switches::airliner(&self.set) { if f == sim::Fault::Electrics { if let Some(n) = self.props.find("/systems/electrical/serviceable") { n.set_bool(!on) } } return }
        let names: &[&str] = match f { sim::Fault::Fire => &["fire/engine-right-fire"], sim::Fault::Gear => &["gear/right-actuator"], sim::Fault::Electrics => &["electrical/idg-1", "electrical/idg-2"], _ => &[] }; for n in names { self.props.node(&format!("/systems/failures/{n}")).set(on as u8 as f64) }
    }
    fn mend(&mut self) { for f in std::mem::take(&mut self.faults) { self.deep(f, false); if f == sim::Fault::Electrics && !switches::airliner(&self.set) { for act in [Act::Battery, Act::Alternator] { for n in self.nodes(&act) { assign(&n, 1.0) } } } } self.flight.faults.clear() }
    /// Gives the nose wheel to a tug, or takes it away again. Only the airliner has a place for one.
    pub fn tow(&mut self, tow: Option<sim::Tow>) {
        if !switches::glass(&self.set) || tow.is_none() && self.tow.is_none() { return }
        if tow.is_some() != self.tow.is_some() { self.pull = 0.0; self.props.node("/sim/model/autopush/connected").set_bool(tow.is_some()); if tow.is_some() { self.props.node("/services/chocks/enable").set_bool(false) } }
        self.tow = tow; if tow.is_none() { self.tug(0.0); if switches::hook(&self.set) == "pushback" { self.props.set("/sim/model/pushback/position-norm", 0.0); self.props.set("/sim/model/pushback/target-speed-fps", 0.0) } }
    }
    /// The tug pulls along the way the nose wheel points, no harder than it can without shaking anybody.
    fn tug(&mut self, dt: f64) {
        let force = |me: &Self, lbf: f64, x: f64, y: f64| for (n, v) in [("magnitude", lbf), ("x", x), ("y", y)] { me.props.node(&format!("/fdm/jsbsim/external_reactions/{}/{n}", switches::hook(&me.set))).set(v) };
        let cmd = self.props.node("/systems/fcs/tiller/autopush-cmd"); let Some(t) = self.tow else { force(self, 0.0, 1.0, 0.0); return cmd.set(0.0) };
        // Against set brakes it does not even try.
        let held = self.fg.parking.bool();
        // The big Airbuses have a rule of their own that pushes them, at the speed it is told.
        if switches::hook(&self.set) == "pushback" { let v = if held { 0.0 } else { self.pull + (t.speed / FT - self.pull).clamp(-0.6 * dt, 0.6 * dt) }; self.pull = v; self.props.set("/sim/model/pushback/position-norm", if held { 0.0 } else { 1.0 }); self.props.set("/sim/model/pushback/target-speed-fps", v); let w = self.jsb.weight.get(); self.props.set("/sim/model/pushback/kp", w * 0.04); self.props.set("/sim/model/pushback/ki", w * 0.002); return }
        let steer = t.steer.clamp(-65.0, 65.0); cmd.set(steer / 75.0); let miss = if held { 0.0 } else { t.speed - self.jsb.u.get() * FT };
        self.pull = if held { 0.0 } else { (self.pull + miss * 0.03 * dt).clamp(-0.05, 0.05) }; let g = if held { 0.0 } else { (miss * 0.06).clamp(-0.03, 0.03) + self.pull }; let (s, c) = steer.to_radians().sin_cos(); force(self, g * self.jsb.weight.get(), c, s)
    }
    /// How the ground under the wheels holds, slows and shakes them, against dry asphalt. Only near it, where it matters.
    fn stand(&self) {
        if self.jsb.agl.get() > 30.0 { return }
        let (grip, drag, bumps) = grip(self.fdm.footing(self.flight.lat, self.flight.lon), self.air.rain, self.air.snow_cover_m);
        self.jsb.grip.set(grip); self.jsb.drag.set(drag); self.jsb.bumps_ground.set(bumps);
    }
    /// Rules, scripts and buttons being let go.
    fn think(&mut self, dt: f64) {
        self.elapsed += dt;
        self.fg.elapsed.set(self.elapsed); self.fg.delta.set(dt);
        if self.arming > 0.0 { self.arming -= dt; if self.arming <= 0.0 { self.arming = 1e-9; self.autopilot(Autopilot::Approach); self.arming = 0.0 } }
        self.held.retain_mut(|(n, t)| { *t -= dt; if *t <= 0.0 { assign(n, 0.0) } *t > 0.0 });
        self.cranking(dt);
        self.rules.update(&self.vm, dt);
        self.vm.tick(dt); self.follow -= dt; if self.follow <= 0.0 && switches::glass(&self.set) { self.follow = 0.1; let off = self.props.get("/environment/magnetic-variation-deg"); let _ = self.vm.call_global("_follow", &[self.flight.lat.into(), self.flight.lon.into(), off.into()]).inspect_err(|e| self.vm.error(e.clone())); }
        // Dialogs and the like, which this simulator has no use for.
        self.vm.commands.borrow_mut().clear();
    }
    /// Controls and levers follow the hands only when these move, so that the autopilot, scripts and the mouse can move them too.
    fn hands_on(&mut self, p: &Pilot) {
        let (h, f) = (self.hands, &self.fg);
        let moved = |a: f64, b: f64| (a - b).abs() > 1e-4;
        if moved(p.roll, h.roll) { f.aileron.set(p.roll) }
        if moved(p.pitch, h.pitch) { f.elevator.set(-p.pitch) }
        if moved(p.yaw, h.yaw) { f.rudder.set(p.yaw) }
        if moved(p.brake_left, h.brake_left) { f.left_brake.set(p.brake_left) }
        if moved(p.brake_right, h.brake_right) { f.right_brake.set(p.brake_right) }
        for (act, now, before) in [(Act::Throttle, p.throttle, h.throttle), (Act::Mixture, p.mixture, h.mixture), (Act::Propeller, p.propeller, h.propeller)] {
            if let Some(v) = now && before.is_none_or(|b| moved(v, b)) { if matches!(act, Act::Throttle) { self.goal = None; self.forward() } for n in self.nodes(&act) { n.set(v) } }
        }
        if let Some(v) = p.flaps && h.flaps.is_none_or(|b| moved(v, b)) { self.flap_lever.set(self.stop_near(v)) }
        self.hands = *p;
    }
    fn stop_near(&self, v: f64) -> f64 { self.flap_stops.iter().copied().min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(v) }

    fn weather(&mut self) {
        let (a, f, j) = (&self.air, &self.fg, &self.jsb);
        let (n, e, d) = (-a.wind.z / FT, a.wind.x / FT, -a.wind.y / FT);
        j.wind_n.set(n); j.wind_e.set(e); j.wind_d.set(d); j.wake.set(a.roll);
        f.wind_n.set(-n); f.wind_e.set(-e); f.wind_d.set(-d);
        f.wind_kt.set(n.hypot(e) * KT_PER_FPS); f.wind_deg.set(compass((-e).atan2(-n).to_degrees()));
        j.warmer.set((a.sea_level_c - 15.0) * 1.8); j.sea_pressure.set(a.qnh_hpa * 2.088_543); j.humidity.set(a.humidity * 100.0);
        j.bumps.set(if a.turbulence > 0.01 { 3.0 } else { 0.0 }); j.bump_wind.set(a.turbulence * 70.0); j.bump_size.set((a.turbulence * 6.0).round());
        let celsius = if self.awake { (j.temperature_r.get() - 491.67) / 1.8 } else { a.sea_level_c };
        // Magnus formula.
        let gamma = (a.humidity.max(0.01)).ln() + 17.62 * celsius / (243.12 + celsius);
        f.temperature.set(celsius); f.temperature_f.set(celsius * 1.8 + 32.0); f.dewpoint.set(243.12 * gamma / (17.62 - gamma)); f.humidity.set(a.humidity * 100.0); f.metar_t.set(a.sea_level_c); f.metar_dew.set(f.dewpoint.get());
        f.pressure.set(if self.awake { j.pressure_psf.get() * 0.014_139 } else { a.qnh_hpa * 0.029_53 }); let density = if self.awake { j.density.get() } else { 0.002_377 };
        f.density.set(density); f.density_alt.set(145_442.16 * (1.0 - (density.max(1e-5) / 0.002_376_9).powf(0.234_97)));
        f.pressure_sl.set(a.qnh_hpa * 0.029_53); f.temperature_sl.set(a.sea_level_c);
        f.visibility.set(a.visibility_m); f.rain.set(a.rain); f.metar_rain.set(a.rain); f.snow.set(a.snowfall); f.snow_level.set(if a.snow_cover_m > 0.02 { 0.0 } else { 9000.0 });
        // How bright the day is, from full night at eight degrees below the horizon.
        let light = ((a.sun_height + 8.0) / 20.0).clamp(0.0, 1.0);
        f.sun.set((90.0 - a.sun_height).to_radians()); f.light.set(light); f.light_g.set(light); f.light_b.set(light);
        let (c, seconds) = (&self.clock, (self.clock.hours * 3600.0) as i32);
        f.utc_hour.set_int(seconds / 3600 % 24); f.utc_minute.set_int(seconds / 60 % 60); f.utc_second.set_int(seconds % 60); f.utc_day.set_int(c.day as i32); f.utc_month.set_int(c.month as i32); f.utc_year.set_int(c.year); f.day_seconds.set_int(seconds); if self.gps.is_some() { self.props.node("/sim/time/gmt-string").set_str(&format!("{:02}:{:02}:{:02}", seconds / 3600 % 24, seconds / 60 % 60, seconds % 60)) }
    }
    /// Controls into the flight model.
    fn push(&mut self) {
        let (f, j) = (&self.fg, &self.jsb);
        j.aileron.set(f.aileron.get().clamp(-1.0, 1.0)); j.aileron_trim.set(f.aileron_trim.get()); j.elevator.set(f.elevator.get().clamp(-1.0, 1.0)); j.pitch_trim.set(f.elevator_trim.get());
        let mut rudder = f.rudder.get().clamp(-1.0, 1.0);
        if let Some(w) = &self.wire { let o = &w.out; j.aileron.set(o.bank); j.elevator.set(-o.nose); j.pitch_trim.set(0.0); j.aileron_trim.set(0.0); rudder = o.turn; for (n, k) in &w.tail { n.set(-o.nose * k) } for n in &w.wings { n.set(o.bank) } }
        j.rudder.set(-rudder); let nose = match &self.wire { Some(w) => { let v = if let Some(t) = self.tow { t.steer / switches::steers(&self.set) } else if w.wire.up == wire::Up::Rollout { rudder } else { self.nose }; if let Some(p) = &w.nose { p.set(v) } v } None if switches::airliner(&self.set) => rudder, None => self.nose }; j.steer.set(nose); j.rudder_trim.set(-f.rudder_trim.get()); j.flaps.set(f.flaps.get()); j.speedbrake.set(f.speedbrake.get());
        let parked = f.parking.bool() as u8 as f64;
        let fails = |x: sim::Fault| self.faults.contains(&x); let grip = if fails(sim::Fault::Brakes) { 0.0 } else { 1.0 };
        j.left_brake.set(f.left_brake.get().max(parked) * grip); j.right_brake.set(f.right_brake.get().max(parked) * grip); j.gear.set(f.gear_down.bool() as u8 as f64);
        for (i, e) in self.engines.iter().enumerate() {
            e.jsb_throttle.set(e.throttle.get()); e.jsb_mixture.set(e.mixture.get()); e.jsb_prop.set(e.prop.get()); e.jsb_feather.set(e.feather.bool() as u8 as f64);
            if i == self.hurt && (fails(sim::Fault::Engine) || fails(sim::Fault::Fire)) {
                e.jsb_throttle.set(0.0); e.jsb_mixture.set(0.0); self.fdm.set_engine(i, EngineInput { magnetos: 0, starter: false, running: false, cutoff: true, reverse: false, condition: e.condition.bool(), generator: false });
                if switches::airliner(&self.set) { let s = self.props.node(&format!("/engines/engine[{i}]/state")); if s.get() != 0.0 { s.set(0.0) } } continue
            }
            // Reversers swing out in a second and a half and send a third of the thrust forwards. The Superjumbo only has them on its inner engines; the outer ones stay at idle.
            if let Some(w) = &self.wire { let (angle, door) = &w.doors[i]; let has = self.engines.len() < 4 || i == 1 || i == 2; let on = e.reverse.bool(); let d = door.get() + ((on && has) as u8 as f64 - door.get()).clamp(-f.delta.get() / 1.5, f.delta.get() / 1.5); door.set(d); if i == 0 { self.props.set("/surface-positions/reverser-norm", d) } angle.set(d * 1.95); if on && (!has || d < 0.9) { e.jsb_throttle.set(0.0) } }
            if i == self.hurt && fails(sim::Fault::Birds) { let t = self.rough; e.jsb_throttle.set(e.throttle.get().min(0.46) * (0.88 + 0.12 * (t * 7.3).sin() * (t * 2.9 + 1.0).sin())) }
            self.fdm.set_engine(i, EngineInput { magnetos: e.magnetos.get() as i32, starter: e.starter.bool(), running: self.fdm.engine(i).running && !(e.out[1].has_value() && !e.out[1].bool()), cutoff: e.cutoff.bool(), reverse: e.reverse.bool(), condition: e.condition.bool(), generator: e.generator.bool() });
        }
        self.fuel();
    }
    fn fuel(&mut self) {
        for (i, t) in self.tanks.iter_mut().enumerate() {
            let now = [t.gallons.get(), t.pounds.get(), t.share.get()];
            let density = Some(self.fdm.tank(i).density_ppg).filter(|&d| d > 0.1).unwrap_or(6.0);
            // On the first pass only values the aircraft files really gave count as a wish.
            if t.last[0].is_nan() { t.last = [0.0; 3] }
            let last = t.last; let changed = |k: usize| (now[k] - last[k]).abs() > 1e-9;
            let gallons = if changed(2) { now[2] * t.capacity } else if changed(0) { now[0] } else if changed(1) { now[1] / density } else { continue };
            if gallons.is_finite() { self.fdm.set_tank(i, gallons.clamp(0.0, t.capacity)) }
        }
        self.tell_fuel();
    }
    fn tell_fuel(&mut self) {
        let (mut gallons, mut pounds, mut room) = (0.0, 0.0, 0.0);
        for (i, t) in self.tanks.iter_mut().enumerate() {
            let s = self.fdm.tank(i);
            t.last = [s.gallons, s.pounds, s.gallons / t.capacity];
            for (n, v) in [&t.gallons, &t.pounds, &t.share].into_iter().zip(t.last) { n.set(v) } if self.wire.is_some() { t.kilos.set(s.pounds * 0.453_592) }
            t.density.set(s.density_ppg);
            gallons += s.gallons; pounds += s.pounds;
            if t.capacity > 1.0 && (t.selected.bool() || s.gallons > 0.01) { room += t.capacity }
        }
        self.fg.fuel_gal.set(gallons); self.fg.fuel_lb.set(pounds); if self.wire.is_some() { self.props.set("/consumables/fuel/total-fuel-kg", pounds * 0.453_592) } self.fg.fuel_norm.set(gallons / f64::max(room, 1e-6));
        self.flight.fuel_l = gallons * 3.785_41; self.flight.fuel_max_l = room * 3.785_41;
    }

    /// Everything the flight model knows, into the property tree and `Flight`.
    fn publish(&mut self, dt: f64) {
        let (f, j) = (&self.fg, &self.jsb);
        let (lat_c, lon, radius) = (j.vrp_lat.get().to_radians(), j.vrp_lon.get().to_radians(), j.vrp_radius.get() * FT);
        let (lat, lon, height) = geo::from_ecef(DVec3::new(lat_c.cos() * lon.cos(), lat_c.cos() * lon.sin(), lat_c.sin()) * radius);
        let (phi, theta, psi) = (j.phi.get(), j.theta.get(), compass(j.psi.get()));
        let (n, e, d) = (j.vn.get(), j.ve.get(), j.vd.get());
        let speed = n.hypot(e);
        let track = if speed > 1.0 { compass(e.atan2(n).to_degrees()) } else { psi };
        let (p, q, r) = (j.p.get(), j.q.get(), j.r.get());
        let (ax, ay, az) = (j.ax.get(), j.ay.get(), j.az.get());
        let agl = j.agl.get();
        f.lat.set(lat); f.lon.set(lon); f.alt.set(height / FT); f.agl_ft.set(agl); f.agl_m.set(agl * FT); f.ground_ft.set(height / FT - agl); f.ground_m.set(height - agl * FT);
        if let Some(g) = &self.gps { for (n, v) in g.iter().zip([lat, lon, height / FT, speed * KT_PER_FPS, compass(track - VARIATION), self.props.get("/fdm/jsbsim/velocities/vtrue-kts")]) { n.set(v) } }
        f.roll.set(phi); f.pitch.set(theta); f.heading.set(psi); f.heading_mag.set(compass(psi - VARIATION)); f.track.set(track); f.track_mag.set(compass(track - VARIATION));
        f.alpha.set(j.alpha.get()); f.beta.set(j.beta.get()); f.beta_rad.set(j.beta.get().to_radians()); 
        // These three are how fast bank, pitch and heading change, not the turning about the aircraft's own axes. An A320 that gets the wrong ones takes every turn for a climb and dives.
        let (sb, cb, sp, cp) = { let (b, t) = (phi.to_radians(), theta.to_radians()); (b.sin(), b.cos(), t.sin(), t.cos().max(0.02)) }; let round = (q * sb + r * cb) / cp;
        f.p.set((p + sp * round).to_degrees()); f.q.set((q * cb - r * sb).to_degrees()); f.r.set(round.to_degrees());
        f.airspeed.set(j.vc.get()); f.ground.set(speed * KT_PER_FPS); f.equivalent.set(j.ve_kt.get()); f.mach.set(j.mach.get()); f.climb.set(-d); f.north.set(n); f.east.set(e); f.down.set(d); f.u.set(j.u.get()); f.v.set(j.v.get()); f.w.set(j.w.get());
        let g = -az / G_FPS2;
        f.g.set(g); f.damped.set(f.damped.get() + (g - f.damped.get()) * (dt * 4.0).min(1.0)); f.nlf.set(j.nlf.get()); f.ax.set(ax); f.ay.set(ay); f.az.set(az);
        let s = self.fdm.surfaces();
        f.s_elevator.set(s.elevator); f.s_left.set(s.left_aileron); f.s_right.set(s.right_aileron); f.s_rudder.set(-s.rudder); f.s_flap.set(s.flaps); f.stall.set(s.stall_warning);

        let engines = self.engines.iter().enumerate().map(|(i, n)| {
            let e = self.fdm.engine(i);
            let on = |b: bool| b as u8 as f64;
            let values = [e.rpm, on(e.running), on(e.cranking), e.egt_f, e.oil_f, e.oil_psi, e.manifold_inhg, e.manifold_inhg, e.cht_f, e.fuel_gph, e.fuel_pph, e.thrust_lb, e.prop_rpm, e.blade_deg, e.torque_ftlb, e.n1, e.itt_c * 1.8 + 32.0, on(n.starter.bool()), e.prop_rpm, e.power_hp, if e.jet { e.n2 } else { e.n1 }, on(n.feather.bool())];
            for (k, (n, v)) in n.out.iter().zip(values).enumerate() { if matches!(k, 1 | 2 | 17 | 21) { n.set_bool(v != 0.0) } else if !(matches!(k, 15 | 16 | 20) && !e.turboprop && !e.jet) { n.set(v) } }
            let celsius = |f: f64| (f - 32.0) / 1.8;
            Engine { running: e.running, cranking: e.cranking, rpm: e.rpm, prop_rpm: e.prop_rpm, power: e.power_hp, blade_deg: e.blade_deg, fuel_lph: e.fuel_gph * 3.785_41, oil_c: celsius(e.oil_f), oil_psi: e.oil_psi, egt_c: if e.turboprop || e.jet { e.itt_c } else { celsius(e.egt_f) }, cht_c: celsius(e.cht_f), n1: e.n1 }
        }).collect();
        let (mut on_ground, mut hit, mut lowest, mut touching) = (false, false, f64::MAX, false);
        let mut wheels = vec![];
        for (i, n) in self.wheels.iter().enumerate() {
            let mut w = self.fdm.wheel(i);
            // A wheel that was folded away keeps the squeeze of its last landing in mind, and then the airliner thinks for the whole flight that it is still rolling out.
            if !w.on_ground { w.compression_ft = 0.0 }
            n.wow.set_bool(w.on_ground); n.speed.set(w.roll_fps * FT); n.norm.set(w.compression_ft / n.most); n.position.set(w.extended); n.feet.set(w.compression_ft); n.metres.set(w.compression_ft * FT); n.steer.set(w.steer);
            on_ground |= w.on_ground; touching |= w.on_ground;
            if w.is_wheel { lowest = lowest.min(n.z.get()); wheels.push(Wheel { on_ground: w.on_ground, compression_m: w.compression_ft * FT, speed_ms: w.roll_fps * FT, slip_ms: w.side_fps * FT }) }
            else if w.on_ground && self.sink > 12.0 { hit = true }
        }
        let level = geo::level(lat, lon);
        // The pilot's own weight never shows as more than a few g in smooth air; far beyond that something hit the ground.
        // Spared from harm, it still cannot go through a mountain.
        let wrecked = if self.flight.crashed.is_some() { None } else if !self.help.breaks { (touching && self.sink > 70.0).then_some("The aircraft hit the ground") } else if hit || self.jsb.crash.bool() || (on_ground && self.sink > 25.0) { Some("The aircraft hit the ground") } else { None };
        // The Porter's own script watches its wing.
        let wrecked = wrecked.or_else(|| (self.wing.get() > 0.5).then_some("The wing broke off: too fast, or pulled too hard"));
        let crashed = self.flight.crashed.take().or(wrecked.map(String::from));
        if crashed.is_some() { self.props.node("/sim/crashed").set_bool(true) }
        let vias = j.vias.get();
        self.flight = Flight { faults: self.faults.clone(),
            pos: geo::to_map(lat, lon, height), rot: geo::attitude(lat, lon, psi, theta, phi), vel: level * DVec3::new(e, -d, -n) * FT, spin: DVec3::new(q, -r, -p), g: DVec3::new(ay, -az, -ax) / G_FPS2,
            lat, lon, alt_ft: height / FT, agl_ft: (agl - if lowest < f64::MAX { (j.cg_z.get() - lowest) / 12.0 } else { 0.0 }).max(0.0),
            heading: psi, heading_mag: compass(psi - VARIATION), pitch: theta, roll: phi, track,
            ias_kt: if vias > 0.0 { vias } else { j.vc.get() }, tas_kt: j.vt.get(), gs_kt: speed * KT_PER_FPS, vs_fpm: -d * 60.0, alpha: j.alpha.get(), beta: j.beta.get(), on_ground, stall: s.stall_warning, engines, wheels, crashed,
            throttle: self.engines.first().map_or(0.0, |e| e.throttle.get()) * if self.reversed() { -1.0 } else { 1.0 }, mixture: self.nodes(&Act::Mixture)[0].get(), propeller: self.engines.first().map_or(1.0, |e| e.prop.get()), flaps: s.flaps, flap_stop: { let v = self.stop_near(self.flap_lever.get()); self.flap_stops.iter().position(|&x| x == v).unwrap_or(0) as u8 }, flap_last: self.flap_stops.len() as u8 - 1, gear: self.wheels.first().map_or(1.0, |w| w.position.get()), trim: -f.elevator_trim.get(), parking_brake: f.parking.bool(),
            notch: if !switches::airliner(&self.set) { "" } else if self.reversed() { "REV" } else { switches::notch(self.lever(0)).unwrap_or("MAN") },
            autothrust: self.wire.as_ref().map_or(self.jet[0].get() > 0.0, |w| w.wire.athr), autopilot: self.wire.as_ref().map_or(self.jet[1].get() + self.jet[2].get() > 0.0, |w| w.wire.ap), rotate_kt: self.rotate_kt,
            fuel_l: 0.0, fuel_max_l: 0.0, mass_kg: j.weight.get() * 0.453_592,
        };
        self.tell_fuel();
        self.hand_over();
    }
    /// Physics runs in fixed steps; the part of a step not flown yet is bridged by gliding on.
    fn hand_over(&mut self) {
        let f = &mut self.flight;
        if self.left <= 0.0 || self.broken { return }
        f.pos += f.vel * self.left;
        f.rot = (f.rot * DQuat::from_scaled_axis(f.spin * self.left)).normalize();
    }

    pub fn command(&mut self, c: Command) {
        let nudge = |me: &Self, act: Act, by: f64| for n in me.nodes(&act) { n.set((n.get() + by).clamp(0.0, 1.0)) };
        let to = |me: &Self, act: Act, v: f64| for n in me.nodes(&act) { n.set(v.clamp(0.0, 1.0)) };
        let flip = |me: &Self, act: Act| { let all = me.nodes(&act); let on = all.iter().any(|n| n.get() > 0.0 || n.bool()); for n in all { assign(&n, !on as u8 as f64) } };
        match c {
            Command::Throttle(v) => self.power(v), Command::ThrottleTo(v) if switches::airliner(&self.set) => self.aim(v.clamp(0.0, 1.0)), Command::ThrottleTo(v) => { self.forward(); to(self, Act::Throttle, v) }
            Command::ThrottleClimb if switches::airliner(&self.set) => self.aim(switches::NOTCHES[1].0), Command::ThrottleClimb => { self.forward(); to(self, Act::Throttle, 0.9) }
            Command::ThrottleNotch(by) if switches::airliner(&self.set) => {
                let at = self.goal.unwrap_or_else(|| self.lever(0)); if at < 0.0 { if by > 0 { self.aim(0.0) } return }
                let all = switches::NOTCHES.map(|n| n.0); let next = if by > 0 { all.into_iter().find(|&n| n > at + 0.011) } else { all.into_iter().rev().find(|&n| n < at - 0.011) }; if let Some(v) = next { self.aim(v) }
            }
            Command::ThrottleNotch(by) => self.power(by as f64 * 0.1), Command::ThrottleSet(v) => self.aim(v),
            Command::Mixture(v) => nudge(self, Act::Mixture, v), Command::MixtureTo(v) => to(self, Act::Mixture, v),
            Command::Propeller(v) => nudge(self, Act::Propeller, v), Command::PropellerTo(v) => to(self, Act::Propeller, v),
            Command::Flaps(steps) => { let at = self.stop_near(self.flap_lever.get()); let i = self.flap_stops.iter().position(|&s| s == at).unwrap_or(0) as i32 + steps; self.flap_lever.set(self.flap_stops[i.clamp(0, self.flap_stops.len() as i32 - 1) as usize]) }
            // Locked while there is weight on the wheels.
            Command::Gear if switches::airliner(&self.set) => { let up = self.props.node("/controls/gear/lever-cockpit").get() < 1.5; self.gear_lever(self.flight.on_ground || up) }
            Command::Gear => { let retracts = self.props.find("/fdm/jsbsim/gear/unit[0]/pos-norm").is_some() && (self.set.starts_with("dhc6") || switches::jet(&self.set) && !self.flight.on_ground); if retracts { self.fg.gear_down.set_bool(!self.fg.gear_down.bool()) } }
            Command::SpeedBrake => if switches::airliner(&self.set) { if let Err(e) = self.vm.eval("core", "speedbrakeKey();") { self.note(format!("speed brakes: {e}")) } },
            Command::ParkingBrake => self.fg.parking.set_bool(!self.fg.parking.bool()),
            Command::TrimPitch(v) => self.fg.elevator_trim.set((self.fg.elevator_trim.get() - v).clamp(-1.0, 1.0)),
            Command::TrimYaw(v) => self.fg.rudder_trim.set((self.fg.rudder_trim.get() + v).clamp(-1.0, 1.0)),
            Command::TrimCentre => self.fg.elevator_trim.set(0.0),
            // One switch for two engines: left first, then right.
            Command::Starter(on) if self.set == "dhc6jsb" => for n in self.nodes(&Act::Starter) { n.set(if !on { 0.0 } else if self.flight.engines.first().is_some_and(|e| e.running) { -1.0 } else { 1.0 }) },
            Command::Starter(on) => for n in self.nodes(&Act::Starter) { n.set_bool(on) },
            Command::Magnetos(v) => for n in self.nodes(&Act::Magnetos) { n.set_int(v.clamp(0, 3)) },
            Command::Battery => flip(self, Act::Battery), Command::Alternator => flip(self, Act::Alternator), Command::Avionics => flip(self, Act::Avionics), Command::FuelPump => flip(self, Act::FuelPump),
            Command::CarbHeat => flip(self, Act::CarbHeat), Command::PitotHeat => flip(self, Act::PitotHeat), Command::Primer => flip(self, Act::Primer),
            Command::Light(l) => flip(self, match l { Light::Beacon => Act::Beacon, Light::Strobe => Act::Strobe, Light::Navigation => Act::Navigation, Light::Landing => Act::Landing, Light::Taxi => Act::Taxi, Light::Panel => Act::Panel, Light::Dome => Act::Dome }),
            Command::Autopilot(a) => self.autopilot(a),
            Command::Fail(f) => if f.fits(if switches::airliner(&self.set) { "a320" } else { "" }) && !self.faults.contains(&f) {
                // Some models list engines that are not fitted, and the airliner its small one in the tail.
                if !self.faults.iter().any(|f| matches!(f, sim::Fault::Engine | sim::Fault::Fire | sim::Fault::Birds)) { let n = if switches::airliner(&self.set) { 2 } else { self.engines.len() }; self.hurt = (0..n.min(self.engines.len())).rev().find(|&i| self.fdm.engine(i).running).unwrap_or(0) }
                self.faults.push(f); self.deep(f, true); self.flight.faults.clone_from(&self.faults) },
            Command::Repair => { let off = self.faults.iter().any(|f| matches!(f, sim::Fault::Engine | sim::Fault::Fire | sim::Fault::Electrics)); self.mend();
                // The airliner's procedure stops both engines first and needs the ground: its engine is lit again directly, and its fire detectors forget what they saw.
                if off && switches::airliner(&self.set) {
                    for k in 1..3 { if self.hurt == k - 1 || self.props.node(&format!("/systems/electrical/sources/idg-{k}/gcu-{k}-fault")).bool() { self.props.node(&format!("/controls/electrical/switches/gen-{k}")).set_bool(false) } } self.rest_gen = 5.0;
                    self.props.set("/systems/fire/engine2/temperature", 0.0); self.props.set("/systems/fire/engine1/temperature", 0.0);
                    let words = format!("foreach (var u; engFireDetectorUnits.vector) {{ u.loopOne = 0; u.loopTwo = 0; }} IGNITION.fastStart({});", self.hurt); if let Err(e) = self.vm.eval("systems", &words) { self.note(format!("repair: {e}")) }
                } else if off { self.command(Command::ReadyToFly) } }
            Command::ReadyToFly => match switches::start_script(&self.set) { Some((m, s)) => { let brake = self.fg.parking.bool(); if let Err(e) = self.vm.eval(m, s) { self.note(format!("start: {e}")) } self.fg.parking.set_bool(brake); if switches::jet(&self.set) { self.crank() } } None => self.checklist() },
            Command::ShutDown => { self.cranks.clear(); for e in &self.engines { if self.wire.is_some() { e.starter.set_bool(false) } } self.stop() }
            Command::Fuel(share) => self.fill(share),
            Command::Chocks(on) => if let Some(n) = self.props.find("/services/chocks/enable") { n.set_bool(on) },
            Command::GroundPower(on) => if let Some(n) = self.props.find("/controls/electrical/switches/ground-cart") { n.set_bool(on) },
            Command::Reset => if let Some(at) = self.start && let Err(e) = self.place(&at) { self.note(e) },
        }
    }
    /// Moves the power levers by a little. On the ground a second pull at idle takes them on into reverse, where aircraft have it.
    fn power(&mut self, by: f64) {
        if switches::airliner(&self.set) { return self.step_levers(by) }
        let levers = self.nodes(&Act::Throttle);
        let idle = levers.iter().all(|n| n.get() <= 0.0);
        if by < 0.0 && idle && !self.reversed() && switches::reverses(&self.set) && self.flight.on_ground && self.elapsed - self.pulled > 0.25 { for e in &self.engines { e.reverse.set_bool(true) } }
        else if by > 0.0 && idle { self.forward() }
        if by < 0.0 { self.pulled = self.elapsed }
        let by = if self.reversed() { -by } else { by };
        for n in levers { n.set((n.get() + by).clamp(0.0, 1.0)) }
    }
    /// Keys on an airliner's levers: they rest in every notch for a moment and go on if the key stays down. Behind idle only with a new press, on the ground.
    fn step_levers(&mut self, by: f64) {
        let on = self.elapsed - self.pushed < 0.15; self.pushed = self.elapsed; if on && self.elapsed - self.caught < 0.35 { return }
        let at = self.goal.unwrap_or_else(|| self.lever(0)); let last = -Self::GATE - 0.5;
        if at < 0.0 { let v = at + by; if v > -Self::GATE { self.caught = self.elapsed; return self.aim(0.0) } return self.aim(v.max(last)) }
        if at <= 0.0 && by < 0.0 { if !on && self.flight.on_ground { self.aim(-Self::GATE - 0.02) } return }
        let notches = switches::NOTCHES.map(|n| n.0); let by = if notches.contains(&at) && !on { by.signum() * by.abs().max(0.03) } else { by }; let v = at + by;
        let stop = if by > 0.0 { notches.into_iter().find(|&n| at < n - 1e-6 && v >= n) } else { notches.into_iter().rev().find(|&n| at > n + 1e-6 && v <= n) };
        if stop.is_some() { self.caught = self.elapsed } self.aim(stop.unwrap_or(v.clamp(0.0, 1.0)))
    }
    /// Where a thrust lever stands, below nothing in reverse.
    pub fn lever(&self, i: usize) -> f64 { self.engines.get(i).map_or(0.0, |e| if switches::reverses(&self.set) && e.reverse.bool() { -Self::GATE - e.throttle.get() * 0.5 } else { e.throttle.get() }) }
    /// How far behind idle the levers have to be pulled before the reversers open.
    const GATE: f64 = 0.08;
    /// Where the hand wants the levers. They have weight and take a moment to get there.
    fn aim(&mut self, v: f64) {
        if self.goal.is_none() { self.grip = self.lever(0) }
        let back = switches::reverses(&self.set) && self.flight.on_ground; self.goal = Some(v.clamp(if back { -Self::GATE - 0.5 } else { 0.0 }, 1.0));
    }
    /// Both levers go together, always.
    fn glide(&mut self, dt: f64) {
        let Some(goal) = self.goal else {
            if switches::airliner(&self.set) && let [a, rest @ ..] = &self.engines[..] { for e in rest { if e.throttle.get() != a.throttle.get() { e.throttle.set(a.throttle.get()) } if e.reverse.bool() != a.reverse.bool() { e.reverse.set_bool(a.reverse.bool()) } } } return
        };
        // Somebody else moved them meanwhile: a script, a joystick, a new flight.
        let shown = if self.grip > -Self::GATE { self.grip.max(0.0) } else { self.grip }; if (self.lever(0) - shown).abs() > 0.02 { self.goal = None; return }
        let most = 1.8 * dt; self.grip += ((goal - self.grip) * (1.0 - (-dt / 0.055).exp())).clamp(-most, most); if (goal - self.grip).abs() < 0.002 { self.grip = goal; self.goal = None }
        let back = self.grip < -Self::GATE; let v = if back { ((-self.grip - Self::GATE) * 2.0).min(1.0) } else { self.grip.max(0.0) };
        for e in &self.engines { if switches::reverses(&self.set) { e.reverse.set_bool(back) } e.throttle.set(v) }
    }
    /// The speeds a crew works out before it leaves, the flaps for it, and brakes and spoilers ready for a take-off that goes wrong.
    fn brief(&mut self, leaving: bool) {
        let field = (self.fg.alt.get() / 10.0).round() * 10.0; let tonnes = self.jsb.weight.get() * 0.453_592e-3; let vr = (137.0 + 1.15 * (tonnes - 64.0)).clamp(118.0, 160.0).round(); self.rotate_kt = vr;
        let on = leaving as u8; let words = format!("FMGCInternal.v1 = {}; FMGCInternal.vr = {vr}; FMGCInternal.v2 = {}; FMGCInternal.v1set = {on}; FMGCInternal.vrset = {on}; FMGCInternal.v2set = {on}; FMGCNodes.v1.setValue({}); FMGCNodes.v1set.setValue({on});", vr - 3.0, vr + 5.0, vr - 3.0);
        if let Err(e) = self.vm.eval("fmgc", &words) { self.note(format!("speeds: {e}")) }
        for path in ["/FMGC/internal/accel-agl-ft", "/systems/fadec/clbreduc-ft"] { self.props.set(path, field + 1500.0) }
        if leaving { self.flap_lever.set(self.flap_stops[1]); self.arm(true); if let Err(e) = self.vm.eval("systems", "Autobrake.arm_autobrake(3);") { self.note(format!("brakes: {e}")) } }
    }
    fn reversed(&self) -> bool { switches::reverses(&self.set) && self.engines.iter().any(|e| e.reverse.bool()) }
    fn forward(&self) { if self.reversed() { for e in &self.engines { e.reverse.set_bool(false) } } }
    /// Tunes the landing beam of the runway ahead, unless one is being received already. Without a flight plan nobody else would.
    fn tune_ahead(&mut self) -> bool {
        let nav = |p: &str| self.props.node(&format!("/instrumentation/nav[0]/{p}")); if nav("in-range").bool() && nav("nav-loc").bool() { return false } let here = (self.flight.lat, self.flight.lon); let off = |a: f64, b: f64| ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs();
        let best = avionics::navaids().iter().filter(|n| n.kind == avionics::Kind::Localizer).map(|n| { let (far, way) = geo::distance_bearing(here, (n.lat, n.lon)); (far, off(way, n.course), n) }).filter(|(far, side, n)| *far < 55_000.0 && *side < 50.0 && off(self.flight.heading, n.course) < 100.0).min_by(|a, b| (a.0 * (1.0 + a.1 / 30.0)).total_cmp(&(b.0 * (1.0 + b.1 / 30.0))));
        let tell = |s: String| self.vm.popups.borrow_mut().push(s);
        let Some((_, _, n)) = best else { tell("No runway with a landing beam ahead".into()); return false }; for p in ["/modes/pfd/ILS1", "/modes/pfd/ILS2"] { self.props.node(p).set_bool(true) } nav("frequencies/selected-mhz").set(n.frequency); nav("radials/selected-deg").set((n.course - VARIATION).rem_euclid(360.0)); tell(format!("ILS {} tuned, {:.2}", n.name, n.frequency)); true
    }
    /// Presses the buttons of the KAP 140 on the panel, as a finger would.
    fn autopilot(&mut self, a: Autopilot) {
        // The airliner's own panel under the windscreen: pushing a knob leaves the task to the computer, pulling it takes the number in the window.
        if switches::airliner(&self.set) {
            let what = match a { /* a flight that began in the air has never armed its autothrust */ Autopilot::Toggle => "SPDPull(); if (!fmgc.Output.ap1.getBoolValue() and !fmgc.Output.ap2.getBoolValue() and !fmgc.Output.athr.getBoolValue()) FCUController.ATHR(); FCUController.AP1()", Autopilot::Disconnect => "APDisc()", Autopilot::Heading => "HDGPull()", Autopilot::Navigation => "HDGPush()", Autopilot::Approach => "APPRButton()", /* pulling the altitude knob would climb to the number in the window */ Autopilot::Altitude => "FCUworking and fmgc.Input.vert.setValue(0)", Autopilot::VerticalSpeed(v) => if v > 0.0 { "VSAdjust(1)" } else { "VSAdjust(-1)" } };
            if a == Autopilot::Approach && self.arming <= 0.0 && self.tune_ahead() { self.arming = 1.5; return }
            // Taking over, it keeps the speed of the moment, not the one last seen in the window.
            if a == Autopilot::Toggle && let Err(e) = self.vm.eval("fcu", "fmgc.Custom.showSpd.setBoolValue(0);") { self.note(format!("autopilot: {e}")) }
            if let Err(e) = self.vm.eval("fcu", &format!("FCUController.{what};")) { self.note(format!("autopilot: {e}")) } return
        }
        if let Some(mut w) = self.wire.take() {
            use wire::{Side, Up}; let n = self.now(&w, 1.0 / 60.0); let x = &mut w.wire; let mut say = None;
            if a != Autopilot::Disconnect && !x.ap && !x.engage(&n) { say = Some("The autopilot needs a hundred feet of air below".to_string()) } else { match a {
                Autopilot::Toggle => if self.flight.autopilot { x.release() }, Autopilot::Disconnect => x.release(), Autopilot::Heading => { x.side = Side::Heading; x.armed = false }
                Autopilot::Navigation => if x.leg < x.route.len() { x.side = Side::Route } else { say = Some("There is no route to follow".into()) }, Autopilot::Altitude => x.up = Up::Level((n.alt / 10.0).round() * 10.0),
                Autopilot::VerticalSpeed(v) => { let now = if let Up::Rate(r) = x.up { r } else { (n.vs / 100.0).round() * 100.0 }; x.up = Up::Rate((now + if v > 0.0 { 200.0 } else { -200.0 }).clamp(-4_000.0, 4_000.0)) }
                Autopilot::Approach => x.armed = !x.armed || x.side != Side::Beam } }
            let armed = x.armed; self.wire = Some(w); if a == Autopilot::Approach && armed { self.tune_ahead(); } if let Some(s) = say { self.vm.popups.borrow_mut().push(s) } return
        }
        if self.props.find("/autopilot/kap140/panel").is_none() { return }
        let button = match a { Autopilot::Toggle | Autopilot::Disconnect => "ap", Autopilot::Heading => "hdg", Autopilot::Navigation => "nav", Autopilot::Approach => "apr", Autopilot::Altitude => "alt", Autopilot::VerticalSpeed(v) => if v > 0.0 { "up" } else { "down" } };
        if a == Autopilot::Disconnect { let n = self.props.node("/autopilot/kap140/settings/ap-disc"); n.set_bool(true); self.held.push((n, 0.3)); return }
        let n = self.props.node(&format!("/autopilot/kap140/panel/button-{button}"));
        n.set(1.0); self.held.push((n, if a == Autopilot::Toggle { 0.4 } else { 0.2 }));
    }
    /// An airliner's computers cannot be brought back to the beginning: each flight needs one that has not flown.
    pub fn spent(&self) -> bool { self.awake && switches::glass(&self.set) }
    pub fn physics(&self) -> &Fdm { &self.fdm }
    pub fn flight(&self) -> &Flight { &self.flight }
    /// Messages the aircraft's scripts want the pilot to read.
    pub fn notices(&mut self) -> Vec<String> { std::mem::take(&mut *self.vm.popups.borrow_mut()) }
    pub fn views(&self) -> Vec<View> {
        self.props.node("/sim").children_named("view").iter().filter(|v| v.find("internal").is_some_and(|n| n.bool()) && v.find("config/x-offset-m").is_some()).map(|v| {
            let c = v.child("config"); let or = |k: &str, d: f64| c.find(k).filter(|n| n.has_value()).map_or(d, |n| n.get());
            View { name: Some(v.child("name").str()).filter(|s| !s.is_empty()).unwrap_or("Captain".into()), inside: true, eye: DVec3::new(or("x-offset-m", 0.0), or("y-offset-m", 0.0), or("z-offset-m", 0.0)), heading: or("heading-offset-deg", 0.0), pitch: or("pitch-offset-deg", 0.0), fov: or("default-field-of-view-deg", 70.0) }
        }).collect()
    }
    /// The model file, as the property `/sim/model/path` names it.
    pub fn model(&self) -> String { self.props.node("/sim/model/path").str() }
    /// The sound description, if the aircraft has one.
    pub fn sounds(&self) -> Option<PathBuf> { self.paths.find(&self.props.node("/sim/sound/path").str(), None) }
    fn find_liveries(&mut self) {
        // Where the aircraft says they are, and a few more of our own.
        let asked = switches::paints(&self.set).map_or_else(|| self.props.node("/sim/model/livery-dir").str(), String::from); let own = asked.split_once("/Models/").map_or("Models/Liveries".into(), |(_, p)| format!("Models/{p}")); let more = if asked.contains("A320-family") { "assets/aircraft/a320/liveries" } else { "assets/aircraft/none" };
        let mut files: Vec<PathBuf> = [self.paths.aircraft.join(own), sim::root().join(more)].iter().flat_map(|d| { let mut f: Vec<PathBuf> = std::fs::read_dir(d).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "xml")).collect()).unwrap_or_default(); f.sort(); f }).collect();
        for f in files.drain(..) {
            let mut missing = vec![]; let doc = plist::load_private(&self.props, &f, &self.paths, &mut missing);
            let name = doc.find("sim/model/livery/name").map(|n| n.str()).filter(|s| !s.is_empty());
            if let Some(name) = name { self.liveries.push((name, f)) }
        }
    }
    /// Names of the paint schemes, and a way to choose one.
    pub fn liveries(&self) -> Vec<String> { self.liveries.iter().map(|l| l.0.clone()).collect() }
    pub fn paint(&mut self, livery: &str) {
        let Some((_, file)) = self.liveries.iter().find(|l| l.0 == livery) else { return };
        plist::load(&self.props, &self.props.node("/"), file, &self.paths, &mut self.problems);
        self.vm.tick(0.0);
    }
    /// Everything that went wrong while loading or running, each once.
    pub fn problems(&self) -> Vec<String> {
        let mut all = self.problems.clone(); all.retain(|p| !p.contains("flightrecorder") && !p.contains("walker-include")); all.extend(self.rules.errors.iter().cloned()); all.extend(self.vm.errors.borrow().iter().cloned()); all.sort(); all.dedup(); all
    }
}
/// Properties outside JSBSim that the flight model files read. JSBSim stops when one of them does not exist yet.
fn outside(dir: &Path) -> Vec<String> {
    let mut found = vec![];
    for folder in [dir.into(), dir.join("Systems"), dir.join("Engines"), dir.join("Engine")] {
        for file in std::fs::read_dir::<PathBuf>(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "xml")) {
            let text = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            if !text.contains("<fdm_config") && !text.contains("<system") && !text.contains("_engine") && !text.contains("<propeller") { continue }
            found.extend(text.split(|c: char| c.is_whitespace() || "<>\"".contains(c)).map(|s| s.trim_start_matches('-')).filter(|s| s.starts_with('/') && s[1..].contains('/') && s[1..].starts_with(|c: char| c.is_ascii_lowercase()) && !s.ends_with('/') && s.chars().all(|c| c.is_ascii_alphanumeric() || "/_-[].".contains(c))).map(String::from));
        }
    }
    found.sort(); found.dedup(); found
}
/// Sets a property without changing what kind of value it holds.
fn assign(n: &Node, v: f64) { match n.kind() { Kind::Bool => n.set_bool(v != 0.0), Kind::Int => n.set_int(v as i32), _ => n.set(v) } }
