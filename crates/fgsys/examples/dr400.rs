//! Flies the DR400 (160 hp) through the figures in its handbook. `node scripts/q.mjs run fgsys dr400 [ground|cold|takeoff|climb|cruise|glide|stall|handling]`
use fdm::Ground;
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Pilot, Placement};
struct Flat(f64);
impl Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (self.0, [0.0, 0.0, 1.0]) } }
struct Rig { a: Aircraft, p: Pilot, t: f64 }
impl Rig {
    fn new(at: Placement) -> Self {
        let m = sim::aircraft("dr400");
        let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat(0.0))).unwrap();
        a.place(&at).unwrap();
        Self { a, p: Pilot { inside: true, ..Default::default() }, t: 0.0 }
    }
    fn run(&mut self, seconds: f64, mut hands: impl FnMut(&sim::Flight, &mut Pilot)) { for _ in 0..(seconds * 60.0).round() as usize { let f = self.a.flight().clone(); hands(&f, &mut self.p); self.shake(); self.a.update(&self.p, &Air::default(), &Clock::default(), 1.0 / 60.0); self.t += 1.0 / 60.0 } }
    /// The simulator only takes a control that moved since the last frame, so hands held still or easing very slowly tremble a little.
    fn shake(&mut self) { let d = if ((self.t * 60.0).round() as u64).is_multiple_of(2) { 2e-4 } else { -2e-4 }; for c in [&mut self.p.pitch, &mut self.p.roll, &mut self.p.yaw] { if *c != 0.0 { *c += d } } }
    fn get(&self, n: &str) -> f64 { self.a.props.node(n).get() }
    fn say(&self, what: &str) { let f = self.a.flight(); let e = f.engines[0]; println!("{what}: t {:.0} s, {:.0} km/h indicated, {:.0} true, {:.0} fpm, {:.0} ft (wheels {:.1} ft), pitch {:.1}, roll {:.1}, alpha {:.1}, {:.0} rpm {}, {:.0} hp, {:.0} l/h, {:.0} kg, fuel {:.0} l, g {:.2}, stall {}", self.t, f.ias_kt * KMH, f.tas_kt * KMH, f.vs_fpm, f.alt_ft, f.agl_ft, f.pitch, f.roll, f.alpha, e.rpm, if e.running { "running" } else { "stopped" }, e.power, e.fuel_lph, f.mass_kg, f.fuel_l, f.g.y, f.stall) }
    fn problems(&self) { for p in self.a.problems() { println!("  ! {p}") } }
}
const KMH: f64 = 1.852;
fn at(on_ground: bool, alt_m: f64, kmh: f64) -> Placement { Placement { lat: 45.7, lon: 6.5, alt_m, heading: 40.0, airspeed_kt: kmh / KMH, on_ground, engines_running: true, fuel: 1.0 } }
/// Wings level, a wanted pitch, feet on the ball.
fn hold(f: &sim::Flight, p: &mut Pilot, pitch: f64) { p.pitch = ((pitch - f.pitch) * 0.05 - f.spin.x * 0.35).clamp(-1.0, 1.0); p.roll = (-f.roll * 0.03 + f.spin.z * 0.2).clamp(-1.0, 1.0); p.yaw = (f.beta * 0.04).clamp(-0.6, 0.6) }
/// Maximum weight, 1,000 kg.
fn load_up(r: &Rig) {
    let w = r.get("/fdm/jsbsim/inertia/weight-lbs") - r.get("/fdm/jsbsim/inertia/pointmass-weight-lbs[2]") - r.get("/fdm/jsbsim/inertia/pointmass-weight-lbs[3]");
    for i in [2, 3] { r.a.props.set(&format!("/fdm/jsbsim/inertia/pointmass-weight-lbs[{i}]"), (2204.6 - w).max(0.0) / 2.0) }
}
const WATCH: [&str; 24] = ["/controls/electric/battery-switch", "/controls/engines/engine[0]/master-alt", "/controls/switches/master-avionics", "/controls/fuel/selected-tank", "/controls/fuel/tank/boost-pump", "/controls/engines/engine[0]/magnetos", "/controls/engines/engine[0]/starter_cmd", "/controls/engines/engine[0]/starter", "/controls/engines/engine[0]/mixture", "/systems/electrical/volts", "/systems/electrical/outputs/starter", "/systems/electrical/outputs/fuel-pump", "/engines/engine[0]/fuel-pressure-psi", "/engines/engine[0]/oil-pressure-psi", "/fdm/jsbsim/propulsion/tank[1]/priority", "/instrumentation/altimeter/indicated-altitude-ft", "/instrumentation/airspeed-indicator/indicated-speed-kt", "/instrumentation/heading-indicator/indicated-heading-deg", "/instrumentation/attitude-indicator/indicated-pitch-deg", "/systems/vacuum/suction-inhg", "/instrumentation/magnetic-compass/indicated-heading-deg", "/instrumentation/comm[0]/frequencies/selected-mhz", "/sim/model/lights/strobe-lights/state", "/engines/engine[0]/oil-temp-c"];
fn watch(r: &Rig) { for n in WATCH { println!("  {n} = {}", r.a.props.node(n).str()) } }
/// The speed is held with the elevator; the aim moves slowly so the aircraft settles.
struct Speed { kt: f64, pitch: f64, base: f64 }
impl Speed {
    fn new(kmh: f64, pitch: f64) -> Self { Self { kt: kmh / KMH, pitch, base: pitch } }
    fn hold(&mut self, f: &sim::Flight, p: &mut Pilot) { self.base = (self.base + (f.ias_kt - self.kt) / 60.0 * 0.06).clamp(-15.0, 15.0); self.pitch = (self.base + (f.ias_kt - self.kt) * 0.4).clamp(-15.0, 16.0); hold(f, p, self.pitch) }
}
fn climb(kmh: f64) {
    let mut r = Rig::new(at(false, 100.0, kmh)); load_up(&r); r.a.command(Command::ThrottleTo(1.0)); let mut s = Speed::new(kmh, 7.0);
    r.run(50.0, |f, p| s.hold(f, p)); let from = r.a.flight().alt_ft; r.run(40.0, |f, p| s.hold(f, p));
    println!("climb at {kmh:.0} km/h: {:.0} fpm ({:.2} m/s)", (r.a.flight().alt_ft - from) * 1.5, (r.a.flight().alt_ft - from) * 0.3048 / 40.0); r.say("  climbing");
}
/// Level flight at full throttle, or at a throttle that keeps `rpm`.
fn level(alt_m: f64, rpm: Option<f64>, mixture: f64) {
    let mut r = Rig::new(at(false, alt_m, 215.0)); load_up(&r); let mut throttle = 1.0; r.a.command(Command::ThrottleTo(throttle)); r.a.command(Command::MixtureTo(mixture));
    let start = r.a.flight().alt_ft; let mut pitch = r.a.flight().pitch;
    for _ in 0..200 {
        r.run(1.0, |f, p| { pitch += ((start - f.alt_ft) * 0.02 - f.vs_fpm * 0.005).clamp(-1.5, 1.5) / 60.0; hold(f, p, pitch) });
        if let Some(want) = rpm { throttle = (throttle + (want - r.a.flight().engines[0].rpm) * 0.0002).clamp(0.0, 1.0); r.a.command(Command::ThrottleTo(throttle)) }
    }
    r.say(&format!("level at {alt_m:.0} m, {}, throttle {throttle:.2}, mixture {mixture:.2}", rpm.map_or("full throttle".into(), |v| format!("{v:.0} rpm"))));
}
fn main() {
    let which = std::env::args().nth(1).unwrap_or("ground".into());
    match which.as_str() {
        "ground" => {
            let mut r = Rig::new(at(true, 0.0, 0.0)); r.say("ready"); r.problems(); println!("notices {:?}\nviews {:?}\nmodel {} sounds {:?} liveries {:?}", r.a.notices(), r.a.views().iter().map(|v| v.name.clone()).collect::<Vec<_>>(), r.a.model(), r.a.sounds(), r.a.liveries());
            watch(&r);
            let from = r.a.flight().pos; r.run(30.0, |_, _| {}); r.say("idle, brake on, 30 s"); println!("  moved {:.2} m", r.a.flight().pos.distance(from));
            r.a.command(Command::ThrottleTo(1.0)); r.run(12.0, |_, _| {}); r.say("full power on the brakes (handbook about 2200-2350 rpm)"); println!("  moved {:.2} m", r.a.flight().pos.distance(from)); r.problems();
        }
        "cold" => {
            let mut r = Rig::new(Placement { engines_running: false, ..at(true, 0.0, 0.0) }); r.say("cold"); watch(&r);
            r.run(3.0, |_, _| {});
            r.a.props.set("/controls/fuel/selected-tank", 1.0); r.a.command(Command::Battery); r.a.command(Command::Alternator); r.a.command(Command::Avionics); r.a.command(Command::FuelPump);
            r.a.command(Command::MixtureTo(1.0)); r.a.command(Command::ThrottleTo(0.1)); r.a.command(Command::Magnetos(3)); r.run(3.0, |_, _| {}); r.say("switches on");
            r.a.command(Command::Starter(true)); r.run(2.0, |_, _| {}); r.say("cranking 2 s"); r.run(3.0, |_, _| {}); r.a.command(Command::Starter(false)); r.run(20.0, |_, _| {}); r.say("started by hand"); watch(&r);
            for l in [sim::Light::Strobe, sim::Light::Navigation, sim::Light::Landing, sim::Light::Taxi, sim::Light::Panel] { r.a.command(Command::Light(l)) } r.a.command(Command::Flaps(1)); r.a.command(Command::TrimPitch(0.2)); r.run(4.0, |_, _| {});
            for n in ["strobe-lights", "nav-lights", "landing-lights", "taxi-lights", "instruments-norm[0]"] { println!("  {n} = {}", r.a.props.node(&format!("/controls/lighting/{n}")).str()) }
            let f = r.a.flight(); println!("  flaps {:.2} trim {:.2} parking {}", f.flaps, f.trim, f.parking_brake);
            r.a.command(Command::ShutDown); r.run(10.0, |_, _| {}); r.say("shut down"); r.a.command(Command::ReadyToFly); r.run(12.0, |_, _| {}); r.say("ready to fly again"); r.a.command(Command::Reset); r.say("reset"); r.problems();
        }
        "takeoff" => {
            let mut r = Rig::new(at(true, 0.0, 0.0)); load_up(&r); r.a.command(Command::Flaps(1)); r.run(3.0, |_, _| {}); r.a.command(Command::ThrottleTo(1.0)); r.run(6.0, |_, _| {}); r.say("full power on the brakes"); r.a.command(Command::ParkingBrake);
            let from = r.a.flight().pos; let (mut roll, mut over) = (None, None);
            for _ in 0..600 { r.run(0.1, |f, p| { let heading = (40.0 - f.heading) * 0.05; hold(f, p, if f.ias_kt * KMH < 75.0 { 1.0 } else if f.agl_ft < 3.0 { 11.0 } else { (10.0 + (f.ias_kt * KMH - 120.0) * 0.5).clamp(6.0, 15.0) }); if f.on_ground { p.yaw = heading.clamp(-0.4, 0.4) } }); let f = r.a.flight(); let d = f.pos.distance(from); if f.on_ground { roll = None } else if roll.is_none() { roll = Some((d, f.ias_kt * KMH)) } if f.agl_ft > 49.2 { over = Some((d, f.ias_kt * KMH)); break } }
            println!("ground roll (m, km/h) {roll:.0?}, over 15 m {over:.0?}"); r.say("away"); r.problems();
        }
        "climb" => for kmh in [130.0, 145.0, 160.0] { climb(kmh) },
        "cruise" => { level(150.0, None, 1.0); for rpm in [2700.0, 2600.0, 2500.0] { level(150.0, Some(rpm), 1.0) } for m in [1.0, 0.85] { level(2400.0, None, m) } }
        "glide" => for kmh in [130.0, 150.0, 170.0] {
            let mut r = Rig::new(at(false, 2000.0, kmh)); load_up(&r); r.a.command(Command::ThrottleTo(0.0)); let mut s = Speed::new(kmh, -3.0);
            r.run(40.0, |f, p| s.hold(f, p)); let (h, x) = (r.a.flight().alt_ft, r.a.flight().pos); r.run(40.0, |f, p| s.hold(f, p)); let f = r.a.flight(); let down = (h - f.alt_ft) * 0.3048; let along = (f.pos - x).length();
            println!("glide at {kmh:.0} km/h: {:.1} to 1, sink {:.0} fpm, {:.0} rpm", (along * along - down * down).max(0.0).sqrt() / down, down / 40.0 * 196.85, f.engines[0].rpm);
        },
        "stall" => for (flaps, power) in [(0, 0.0), (1, 0.0), (2, 0.0), (0, 0.6)] {
            let mut r = Rig::new(at(false, 1500.0, 140.0)); load_up(&r); r.a.command(Command::ThrottleTo(power)); r.a.command(Command::Flaps(flaps));
            let (mut pitch, mut slowest, mut horn, mut brk) = (r.a.flight().pitch, 999.0f64, None, None);
            for i in 0..300 { r.run(0.2, |f, p| { pitch += if i < 25 { 0.0 } else { ((1.8 - (slowest - f.ias_kt * KMH).max(0.0) * 0.0) * 0.5) / 60.0 }; hold(f, p, pitch.min(22.0)) }); let f = r.a.flight(); if f.g.y > 0.85 && i > 25 { slowest = slowest.min(f.ias_kt * KMH / f.g.y.sqrt()) } if horn.is_none() && f.stall > 0.0 { horn = Some(f.ias_kt * KMH) } if brk.is_none() && i > 25 && (f.alpha > 18.0 || f.g.y < 0.75) { brk = Some((f.ias_kt * KMH, f.alpha, f.roll)); break } }
            println!("flaps {flaps}, throttle {power}: slowest {slowest:.0} km/h, warning at {horn:.0?}, break (km/h, alpha, roll) {brk:.0?}"); r.say("  after");
        },
        _ => {
            // Trimmed and left alone.
            let mut r = Rig::new(at(false, 1500.0, 210.0)); r.a.command(Command::ThrottleTo(r.a.flight().throttle)); r.say("trimmed, hands off");
            for _ in 0..4 { r.run(15.0, |_, _| {}); r.say("  hands off") }
            for (name, stick, pedal, aileron) in [("stick back", 0.3, 0.0, 0.0), ("stick right", 0.0, 0.0, 0.3), ("right pedal", 0.0, 0.3, 0.0)] {
                let mut r = Rig::new(at(false, 1500.0, 190.0)); let before = r.a.flight().clone(); r.run(1.5, |_, p| { p.pitch = stick; p.yaw = pedal; p.roll = aileron }); let f = r.a.flight();
                println!("{name}: pitch {:+.1}, roll {:+.1}, heading {:+.1}, beta {:+.1}", f.pitch - before.pitch, f.roll - before.roll, f.heading - before.heading, f.beta);
                r.run(20.0, |_, p| { p.pitch = 0.0; p.yaw = 0.0; p.roll = 0.0 }); r.say("  20 s after letting go");
            }
            let mut r = Rig::new(at(false, 1500.0, 170.0)); r.a.command(Command::TrimPitch(0.15)); r.run(40.0, |_, _| {}); r.say("nose-up trim, 40 s (slower, climbing)");
            let mut r = Rig::new(at(true, 0.0, 0.0)); r.run(3.0, |_, _| {}); r.a.command(Command::ParkingBrake); let from = r.a.flight().pos; r.a.command(Command::ThrottleTo(0.35)); r.run(10.0, |_, _| {}); r.say("taxi, brake off, 35 %"); println!("  moved {:.0} m, heading {:.1}", r.a.flight().pos.distance(from), r.a.flight().heading);
            r.a.command(Command::ThrottleTo(0.0)); r.run(5.0, |_, p| p.yaw = 0.5); r.say("right pedal while rolling"); println!("  heading {:.1} (was about 40; more is right)", r.a.flight().heading);
            r.run(10.0, |_, p| { p.yaw = 0.0; p.brake_left = 1.0; p.brake_right = 1.0 }); let held = r.a.flight().pos; r.run(5.0, |_, _| {}); r.say("toe brakes"); println!("  crept {:.2} m", r.a.flight().pos.distance(held)); r.problems();
        }
    }
}
