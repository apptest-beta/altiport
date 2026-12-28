//! Flies the Twin Otter (Series 300, two PT6A-27) through its published figures at 12,500 lb.
//! `node scripts/q.mjs run fgsys dhc6 [ground|cold|takeoff|climb|single|vmc|cruise|glide|stall|landing|trim|handling|taxi]`
use fdm::Ground;
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Flight, Light, Pilot, Placement};

struct Flat;
impl Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (0.0, [0.0, 0.0, 1.0]) } }

const HEADING: f64 = 40.0;
const MAX_LB: f64 = 12_500.0;
/// As good as sea level, with room below.
const LOW: f64 = 300.0;

struct Rig { a: Aircraft, p: Pilot, t: f64 }
impl Rig {
    fn new(at: Placement) -> Self {
        let m = sim::aircraft("dhc6");
        let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
        a.place(&at).unwrap();
        Self { a, p: Pilot { inside: true, ..Default::default() }, t: 0.0 }
    }
    /// At maximum weight, the missing pounds in the forward seats.
    fn heavy(at: Placement) -> Self {
        let r = Self::new(at);
        let seats = "/fdm/jsbsim/inertia/pointmass-weight-lbs[1]";
        r.a.props.set(seats, r.get(seats) + MAX_LB - r.get("/fdm/jsbsim/inertia/weight-lbs"));
        r
    }
    fn run(&mut self, seconds: f64, mut hands: impl FnMut(&Flight, &mut Pilot)) {
        for _ in 0..(seconds * 60.0).round() as usize { let f = self.a.flight().clone(); hands(&f, &mut self.p); self.a.update(&self.p, &Air::default(), &Clock::default(), 1.0 / 60.0); self.t += 1.0 / 60.0 }
    }
    fn wait(&mut self, seconds: f64) { self.run(seconds, |_, _| {}) }
    fn f(&self) -> &Flight { self.a.flight() }
    fn get(&self, n: &str) -> f64 { self.a.props.node(n).get() }
    fn cas(&self) -> f64 { self.get("/fdm/jsbsim/velocities/vc-kts") }
    fn say(&self, what: &str) {
        let f = self.f();
        println!("{what}: stick {:.2}, pedal {:.2}, t {:.0} s, {:.0} KIAS ({:.0} KCAS, {:.0} KTAS), {:.0} fpm, {:.0} ft (wheels {:.1}), pitch {:.1}, roll {:.1}, heading {:.1}, alpha {:.1}, beta {:.1}, g {:.2}, {:.0} lb", self.p.pitch, self.p.yaw, self.t, f.ias_kt, self.cas(), f.tas_kt, f.vs_fpm, f.alt_ft, f.agl_ft, f.pitch, f.roll, f.heading, f.alpha, f.beta, f.g.y, f.mass_kg * 2.2046);
        for (i, e) in f.engines.iter().enumerate() { println!("    engine {}: {}, Ng {:.1} %, {:.0} rpm, {:.0} hp, {:.0} lb thrust, blade {:.1}, T5 {:.0} C, {:.0} lb/h", i + 1, if e.running { "running" } else { "stopped" }, e.n1, e.prop_rpm, e.power, self.get(&format!("/engines/engine[{i}]/thrust_lb")), e.blade_deg, e.egt_c, self.get(&format!("/fdm/jsbsim/propulsion/engine[{i}]/fuel_pph"))) }
    }
    fn watch(&self, names: &[&str]) { for n in names { println!("  {n} = {}", self.a.props.node(n).str()) } }
    fn problems(&self) { for p in self.a.problems() { println!("  ! {p}") } }
    /// Shuts one engine down the way a failure does: no fuel. The automatic feathering does the rest.
    fn fail(&self, engine: usize) { self.a.props.set(&format!("/controls/engines/engine[{engine}]/condition"), 0.0) }
}
fn at(on_ground: bool, alt_ft: f64, airspeed_kt: f64) -> Placement { Placement { lat: 45.7, lon: 6.5, alt_m: alt_ft * 0.3048, heading: HEADING, airspeed_kt, on_ground, engines_running: true, fuel: 1.0 } }

/// A wanted pitch and bank, feet on the ball.
fn hold(f: &Flight, p: &mut Pilot, pitch: f64, bank: f64) {
    p.pitch = ((pitch - f.pitch) * 0.05 - f.spin.x * 0.35).clamp(-1.0, 1.0);
    p.roll = ((bank - f.roll) * 0.08 + f.spin.z * 0.4).clamp(-1.0, 1.0);
    p.yaw = (p.yaw + (f.beta * 0.01 + f.spin.y * 0.1) / 60.0 * 2.0).clamp(-1.0, 1.0);
}
/// With one engine dead: a fixed bank, and the feet hold the heading.
fn limp(f: &Flight, p: &mut Pilot, pitch: f64, bank: f64) {
    let yaw = p.yaw; hold(f, p, pitch, bank);
    p.yaw = (yaw - (-f.spin.y.to_degrees() * 0.08 + (f.heading - HEADING) * 0.02) / 60.0 * 3.0).clamp(-1.0, 1.0);
}
/// Holds a speed with the elevator; the aim moves slowly so that the aircraft settles.
struct Speed { kt: f64, base: f64 }
impl Speed {
    fn pitch(&mut self, f: &Flight) -> f64 { let off = f.ias_kt - self.kt; self.base = (self.base + off.clamp(-5.0, 5.0) * 0.0004).clamp(-20.0, 20.0); (self.base + off * 0.6).clamp(-20.0, 22.0) }
}
/// Climb rate, averaged over 20 seconds after half a minute of settling.
fn climb(kt: f64, flaps: i32, alt_ft: f64, failed: Option<usize>, power: f64) -> Rig {
    let mut r = Rig::heavy(at(false, alt_ft, kt)); r.a.command(Command::Flaps(flaps)); r.a.command(Command::ThrottleTo(power));
    let bank = match failed { Some(0) => 4.0, Some(_) => -4.0, None => 0.0 };
    if let Some(e) = failed { r.fail(e) }
    let mut s = Speed { kt, base: 5.0 };
    let mut hands = |f: &Flight, p: &mut Pilot| { let pitch = s.pitch(f); if failed.is_some() { limp(f, p, pitch, bank) } else { hold(f, p, pitch, bank) } };
    r.run(30.0, &mut hands); let from = r.f().alt_ft; r.run(20.0, &mut hands);
    println!("{kt:.0} KIAS, flaps step {flaps}, from {alt_ft:.0} ft{}: {:.0} fpm", failed.map_or(String::new(), |e| format!(", engine {} out", e + 1)), (r.f().alt_ft - from) * 3.0);
    r
}
/// Level flight at a power setting.
fn level(alt_ft: f64, power: f64) {
    let mut r = Rig::heavy(at(false, alt_ft, 140.0)); r.a.command(Command::ThrottleTo(power));
    let start = r.f().alt_ft; let mut pitch = r.f().pitch;
    r.run(120.0, |f, p| { pitch += ((start - f.alt_ft) * 0.02 - f.vs_fpm * 0.005).clamp(-1.5, 1.5) / 60.0; hold(f, p, pitch, 0.0) });
    r.say(&format!("level at {alt_ft:.0} ft, power lever {power:.2}"));
}
const GAUGES: &[&str] = &["/systems/electrical/volts", "/systems/electrical/outputs/auto-feather", "/systems/hydraulic/indicated-pressure", "/consumables/fuel/tank[0]/boost-pump-main-fwd-psi", "/consumables/fuel/tank[1]/boost-pump-main-aft-psi", "/instrumentation/engine-instruments/torque[0]/indicated-torque-ftlb", "/instrumentation/engine-instruments/torque[1]/indicated-torque-ftlb", "/instrumentation/engine-instruments/t5[0]/indicated-t5-degc", "/engines/engine[0]/generator-rpm", "/engines/engine[0]/rpm", "/fdm/jsbsim/propulsion/engine[0]/fuel_pph", "/engines/engine[0]/oil-temp-degc", "/engines/engine[0]/oil-pressure-psi", "/instrumentation/altimeter/indicated-altitude-ft", "/instrumentation/airspeed-indicator/indicated-speed-kt", "/instrumentation/attitude-indicator/indicated-pitch-deg", "/instrumentation/heading-indicator/indicated-heading-deg", "/controls/engines/engine[0]/cutoff", "/controls/engines/engine[0]/condition", "/controls/engines/engine[0]/propeller-feather", "/controls/gear/brake-parking", "/controls/flight/flaps"];

fn main() {
    match std::env::args().nth(1).as_deref().unwrap_or("ground") {
        "ground" => {
            let mut r = Rig::new(at(true, 0.0, 0.0)); r.say("ready"); r.problems();
            println!("notices {:?}\nviews {:?}\nmodel {} sounds {:?} liveries {}", r.a.notices(), r.a.views().iter().map(|v| v.name.clone()).collect::<Vec<_>>(), r.a.model(), r.a.sounds(), r.a.liveries().len());
            println!("centre of gravity {:.1} in", r.get("/fdm/jsbsim/inertia/cg-x-in")); r.watch(GAUGES);
            let from = r.f().pos; r.wait(30.0); r.say("idle, brake on, 30 s"); println!("  moved {:.2} m", r.f().pos.distance(from));
            r.a.command(Command::ThrottleTo(1.0)); r.wait(12.0); r.say("full power on the brakes (limits 1536 ft-lb, 2110 rpm, 725 C, Ng 101.5 %)"); println!("  moved {:.2} m", r.f().pos.distance(from)); r.watch(&GAUGES[5..11]);
            r.a.command(Command::ThrottleTo(0.0)); r.wait(8.0);
            // Moving to a new place must leave everything as it was.
            r.a.command(Command::Reset); r.wait(5.0); r.say("placed a second time"); r.watch(&GAUGES[..11]); r.problems();
        }
        "cold" => {
            let mut r = Rig::new(Placement { engines_running: false, ..at(true, 0.0, 0.0) }); r.wait(3.0); r.say("cold"); r.watch(GAUGES);
            for c in [Command::Battery, Command::FuelPump, Command::PropellerTo(1.0), Command::MixtureTo(1.0)] { r.a.command(c) }
            r.wait(6.0); r.say("switches on"); r.watch(&GAUGES[..5]);
            for engine in 1..=2 { r.a.command(Command::Starter(true)); r.wait(3.0); r.say(&format!("turning engine {engine}")); r.wait(17.0); r.a.command(Command::Starter(false)); r.wait(10.0); r.say(&format!("engine {engine} left alone")) }
            r.a.command(Command::Alternator); r.a.command(Command::Avionics); r.wait(5.0); r.watch(GAUGES);
            for l in [Light::Beacon, Light::Strobe, Light::Navigation, Light::Landing, Light::Taxi, Light::Panel, Light::Dome] { r.a.command(Command::Light(l)) }
            r.a.command(Command::PitotHeat); r.a.command(Command::Flaps(2)); r.a.command(Command::TrimPitch(0.2)); r.wait(8.0);
            r.watch(&["/systems/electrical/outputs/beacon", "/controls/lighting/beacon/state", "/controls/lighting/strobe/state", "/controls/lighting/nav-lights", "/controls/lighting/landing-light[0]", "/controls/lighting/landing-light[1]", "/controls/lighting/taxi-light", "/controls/lighting/instrument-lights", "/controls/lighting/flight-comp", "/controls/anti-ice/pitot-heat"]);
            println!("  flaps {:.2}, trim {:.2}, parking brake {}", r.f().flaps, r.f().trim, r.f().parking_brake);
            r.a.command(Command::ShutDown); r.wait(20.0); r.say("shut down"); r.a.command(Command::ReadyToFly); r.wait(20.0); r.say("ready to fly again"); r.problems();
        }
        // Short-field: twenty degrees, lift off at the first safe speed. Normal: ten degrees and an engine-failure margin.
        "takeoff" => for (name, flaps, rotate, climb_at) in [("short field", 4, 55.0, 68.0), ("normal", 2, 64.0, 80.0)] {
            let mut r = Rig::heavy(at(true, 0.0, 0.0)); let now = (r.f().flaps * 8.0).round() as i32; r.a.command(Command::Flaps(flaps - now)); r.wait(6.0);
            r.a.command(Command::ThrottleTo(1.0)); r.wait(6.0); r.say(&format!("{name}, flaps {:.0} deg, on the brakes", r.f().flaps * 37.5)); r.a.command(Command::ParkingBrake);
            let from = r.f().pos; let (mut roll, mut over) = (None, None); let mut s = Speed { kt: climb_at, base: 9.0 };
            for _ in 0..600 {
                r.run(0.1, |f, p| { let pitch = if f.ias_kt < rotate { 1.0 } else { s.pitch(f).clamp(6.0, 14.0) }; hold(f, p, pitch, 0.0); if f.on_ground { if f.ias_kt >= rotate { p.pitch = ((12.0 - f.pitch) * 0.15 - f.spin.x * 0.35).clamp(-1.0, 1.0) } p.yaw = ((HEADING - f.heading) * 0.08 + f.spin.y * 0.5).clamp(-0.6, 0.6) } });
                let (f, cas) = (r.f(), r.cas()); let feet = f.pos.distance(from) / 0.3048;
                if f.on_ground { roll = None } else if roll.is_none() { roll = Some((feet, cas)) }
                if f.agl_ft > 50.0 { over = Some((feet, cas)); break }
            }
            println!("{name}: ground roll (ft, KCAS) {roll:.0?}, over 50 ft {over:.0?}"); r.say("  away"); r.problems();
        },
        "climb" => { for kt in [90.0, 100.0, 110.0] { climb(kt, 0, LOW, None, 1.0).say("  climbing"); } climb(80.0, 2, LOW, None, 1.0); climb(95.0, 0, 10_000.0, None, 1.0).say("  climbing"); }
        "single" => { climb(75.0, 2, 1500.0, Some(0), 1.0); climb(80.0, 2, 1500.0, Some(0), 1.0).say("  left out"); climb(85.0, 2, 1500.0, Some(0), 1.0); climb(80.0, 2, 1500.0, Some(1), 1.0).say("  right out"); climb(85.0, 0, 5_000.0, Some(0), 1.0).say("  flaps up"); }
        // Slows down with the left engine dead and the right one at full power until the heading can no longer be held.
        "vmc" => for (engine, bank) in [(0, 5.0), (1, -5.0), (0, 0.0)] {
            let mut r = Rig::heavy(at(false, 3000.0, 95.0)); r.a.command(Command::Flaps(2)); r.a.command(Command::ThrottleTo(1.0)); let mut s = Speed { kt: 95.0, base: 6.0 };
            r.run(8.0, |f, p| { let pitch = s.pitch(f); hold(f, p, pitch, 0.0) });
            r.fail(engine); let before = r.f().clone(); let stick = r.p; r.run(2.0, |_, p| *p = stick); println!("engine {} fails, hands and feet still, 2 s: heading {:+.1}, roll {:+.1}, beta {:+.1}", engine + 1, r.f().heading - before.heading, r.f().roll - before.roll, r.f().beta);
            let mut found = None;
            for _ in 0..900 {
                r.run(0.1, |f, p| { if s.kt > 45.0 { s.kt -= 0.6 / 60.0 } let pitch = s.pitch(f); limp(f, p, pitch, bank) });
                let f = r.f(); if r.p.yaw.abs() > 0.99 && (f.heading - HEADING).abs() > 6.0 { found = Some((r.cas(), f.beta, f.roll)); break }
                if f.alpha > 18.0 { println!("  stalls first at {:.0} KCAS, pedal {:.2}", r.cas(), r.p.yaw); break }
            }
            println!("  bank {bank:.0}: directional control lost at (KCAS, beta, roll) {found:.0?}"); r.say("  then");
        },
        "cruise" => for (alt, power) in [(LOW, 1.0), (5_000.0, 1.0), (10_000.0, 1.0), (10_000.0, 0.8)] { level(alt, power) },
        "glide" => for kt in [80.0, 95.0, 110.0] {
            let mut r = Rig::heavy(at(false, 8000.0, kt)); r.fail(0); r.fail(1); let mut s = Speed { kt, base: -4.0 };
            r.run(40.0, |f, p| { let pitch = s.pitch(f); hold(f, p, pitch, 0.0) }); let (h, x) = (r.f().alt_ft, r.f().pos);
            r.run(40.0, |f, p| { let pitch = s.pitch(f); hold(f, p, pitch, 0.0) }); let down = (h - r.f().alt_ft) * 0.3048; let along = r.f().pos.distance(x);
            println!("feathered glide at {kt:.0} KIAS: {:.1} to 1, {:.0} fpm down, propellers {:.0} rpm", (along * along - down * down).max(0.0).sqrt() / down, down / 40.0 * 196.85, r.f().engines[0].prop_rpm);
        },
        "stall" => for (flaps, power) in [(0, 0.0), (2, 0.0), (8, 0.0), (0, 0.6)] {
            let mut r = Rig::heavy(at(false, 5000.0, 100.0)); r.a.command(Command::ThrottleTo(power)); r.a.command(Command::Flaps(flaps)); let mut s = Speed { kt: 90.0, base: 3.0 };
            r.run(20.0, |f, p| { let pitch = s.pitch(f); hold(f, p, pitch, 0.0) });
            // One knot a second, as for certification; the slowest steady speed counts.
            let (mut slowest, mut horn, mut full_back, mut worst_roll) = (999.0f64, None, false, 0.0f64); let mut pitch = r.f().pitch; let mut want = r.f().ias_kt;
            for _ in 0..500 {
                r.run(0.1, |f, p| { want -= 1.0 / 60.0; pitch = (pitch + (f.ias_kt - want).clamp(-1.0, 2.0) * 0.02).min(30.0); hold(f, p, pitch, 0.0) });
                let g = r.f().g.y; if g > 0.9 { slowest = slowest.min(r.cas() / g.sqrt()) } if horn.is_none() && r.f().stall > 0.0 { horn = Some(r.cas()) }
                full_back |= r.p.pitch > 0.99; worst_roll = worst_roll.max(r.f().roll.abs()); if r.f().alpha > 19.0 { break }
            }
            println!("flaps {:.0} deg, power {power}: slowest {slowest:.1} KCAS, warning {horn:.0?}, stick fully back {full_back}, worst bank {worst_roll:.0}", r.f().flaps * 37.5); r.say("  after");
            r.run(6.0, |f, p| { hold(f, p, -8.0, 0.0) }); r.say("  6 s after pushing");
        },
        // Five degrees and full flaps at 1.2 times the stall, then reverse and brakes.
        "landing" => for reverse in [true, false] {
            let mut r = Rig::heavy(at(false, 700.0, 80.0)); r.a.command(Command::Flaps(8)); let mut power = r.f().throttle; let (mut pitch, mut over, mut speed) = (0.0, None, 80.0);
            for _ in 0..1200 {
                let f = r.f().clone();
                if f.agl_ft < 50.0 && over.is_none() { over = Some(f.pos); println!("over 50 ft at {:.0} KCAS, {:.0} fpm, power {power:.2}, pitch {:.1}", r.cas(), f.vs_fpm, f.pitch) }
                if f.on_ground { break }
                // Five degrees down at 70 knots is 620 feet a minute; the flare starts at 30 feet.
                let sink = -620.0 * (f.agl_ft / 30.0).clamp(0.2, 1.0); let quick = if f.agl_ft < 30.0 { 4.0 } else { 1.0 };
                power = if f.agl_ft < 15.0 { power - 0.03 } else { power + ((70.0 - f.ias_kt) * 0.02 - (f.ias_kt - speed)) * 0.1 }.clamp(0.0, 1.0); speed = f.ias_kt; r.a.command(Command::ThrottleTo(power));
                r.run(0.1, |f, p| { pitch = (pitch + ((sink - f.vs_fpm) * 0.0025 * quick).clamp(-1.5 * quick, 1.5 * quick) / 60.0f64).clamp(-12.0, 12.0); hold(f, p, pitch, 0.0) });
            }
            r.say("touchdown"); let down = r.f().pos; r.a.command(Command::ThrottleTo(0.0));
            for i in 0..600 {
                if reverse && i > 3 && r.f().ias_kt > 20.0 { r.a.command(Command::Throttle(-0.1)) } else if reverse { r.a.command(Command::ThrottleTo(0.0)) }
                r.run(0.1, |f, p| { p.pitch = 0.0; p.roll = 0.0; p.yaw = ((HEADING - f.heading) * 0.05 + f.spin.y * 0.4).clamp(-0.5, 0.5); p.brake_left = 0.7; p.brake_right = 0.7 });
                if i == 20 { r.say("  2 s later"); println!("  Flight.throttle {:.2}", r.f().throttle) }
                if r.f().gs_kt < 1.0 { break }
            }
            println!("reverse {reverse}: over 50 ft to stop {:.0} ft, ground roll {:.0} ft", over.map_or(0.0, |o| r.f().pos.distance(o)) / 0.3048, r.f().pos.distance(down) / 0.3048); r.say("  stopped");
            if reverse { r.p.brake_left = 0.0; r.p.brake_right = 0.0; for _ in 0..20 { r.a.command(Command::Throttle(-0.1)); r.wait(0.3) } r.wait(5.0); println!("  backs up at {:.1} kt", r.f().vel.length() * 1.944); r.say("  reversing"); r.a.command(Command::Throttle(0.1)); r.a.command(Command::ThrottleTo(0.0)); r.wait(3.0); r.say("  back to idle") }
            r.problems();
        },
        "trim" => {
            let mut r = Rig::new(at(false, 5000.0, 140.0)); let lever = r.f().throttle; r.say("trimmed, hands off"); println!("  power lever {lever:.2}, trim {:.2}", r.f().trim);
            for _ in 0..5 { r.wait(15.0); let f = r.f(); println!("  {:.0} s: {:.0} KIAS, {:.0} fpm, pitch {:.1}, roll {:.1}, heading {:.1}, beta {:.1}, alpha {:.1}", r.t, f.ias_kt, f.vs_fpm, f.pitch, f.roll, f.heading, f.beta, f.alpha) }
            r.problems();
        }
        "handling" => {
            for (name, pitch, yaw, roll) in [("stick back", 0.2, 0.0, 0.0), ("stick right", 0.0, 0.0, 0.3), ("right pedal", 0.0, 0.3, 0.0)] {
                let mut r = Rig::heavy(at(false, 5000.0, 120.0)); let before = r.f().clone(); let trimmed = r.p; r.run(1.5, |_, p| { p.pitch = pitch; p.yaw = yaw; p.roll = roll }); let f = r.f();
                println!("{name}: pitch {:+.1}, roll {:+.1}, heading {:+.1}, beta {:+.1}", f.pitch - before.pitch, f.roll - before.roll, f.heading - before.heading, f.beta);
                r.run(20.0, |_, p| *p = trimmed); r.say("  20 s after letting go");
            }
            let mut r = Rig::heavy(at(false, 5000.0, 110.0)); for _ in 0..2 { r.a.command(Command::Flaps(2)); r.wait(12.0); r.say("two more steps of flap, hands off, 12 s") }
        }
        "taxi" => {
            let mut r = Rig::heavy(at(true, 0.0, 0.0)); r.wait(3.0); r.a.command(Command::ParkingBrake); let from = r.f().pos; r.a.command(Command::ThrottleTo(0.15)); r.wait(15.0); r.say("taxi, brake off, 15 % power"); println!("  moved {:.0} m", r.f().pos.distance(from));
            r.a.command(Command::ThrottleTo(0.0)); r.run(6.0, |_, p| p.yaw = 0.6); r.say("right pedal while rolling (turns right)");
            r.run(10.0, |_, p| { p.yaw = 0.0; p.brake_left = 1.0; p.brake_right = 1.0 }); let held = r.f().pos; r.wait(5.0); r.say("toe brakes"); println!("  crept {:.2} m", r.f().pos.distance(held)); r.problems();
        }
        other => println!("no part called {other}"),
    }
}
