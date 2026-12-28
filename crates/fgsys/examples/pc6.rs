//! Flies the Turbo Porter through its published figures at 2,800 kg.      node scripts/q.mjs run fgsys pc6 [ground|stall|climb|cruise|takeoff|landing|trim|handling|taxi|cold]
use fdm::Ground;
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Flight, Pilot, Placement};

struct Flat;
impl Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (0.0, [0.0, 0.0, 1.0]) } }
const HEADING: f64 = 40.0;
const MAX_LB: f64 = 6173.0;

struct Rig { a: Aircraft, p: Pilot, t: f64 }
impl Rig {
    fn new(at: Placement) -> Self {
        let m = sim::aircraft("pc6"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(); a.place(&at).unwrap();
        Self { a, p: Pilot { inside: true, ..Default::default() }, t: 0.0 }
    }
    fn heavy(at: Placement) -> Self { let r = Self::new(at); let seats = "/fdm/jsbsim/inertia/pointmass-weight-lbs[2]"; r.a.props.set(seats, r.get(seats) + MAX_LB - r.get("/fdm/jsbsim/inertia/weight-lbs")); r }
    fn run(&mut self, seconds: f64, mut hands: impl FnMut(&Flight, &mut Pilot)) { for _ in 0..(seconds * 60.0).round() as usize { let f = self.a.flight().clone(); hands(&f, &mut self.p); self.a.update(&self.p, &Air::default(), &Clock::default(), 1.0 / 60.0); self.t += 1.0 / 60.0 } }
    fn f(&self) -> &Flight { self.a.flight() }
    fn get(&self, n: &str) -> f64 { self.a.props.node(n).get() }
    fn cas(&self) -> f64 { self.get("/fdm/jsbsim/velocities/vc-kts") }
    fn say(&self, what: &str) {
        let f = self.f(); let e = &f.engines[0];
        println!("{what}: t {:.0} s, {:.0} KCAS, {:.0} KTAS, {:.0} fpm, {:.0} ft (wheels {:.1}), pitch {:.1}, roll {:.1}, heading {:.1}, alpha {:.1}, beta {:.1}, g {:.2}, {:.0} lb, cg {:.2} m, trim {:.2}, stick {:.2} {:.2} {:.2}", self.t, self.cas(), self.get("/fdm/jsbsim/velocities/vtrue-kts"), f.vs_fpm, f.alt_ft, f.agl_ft, f.pitch, f.roll, f.heading, f.alpha, f.beta, f.g.y, self.get("/fdm/jsbsim/inertia/weight-lbs"), self.get("/fdm/jsbsim/inertia/cg-x-in") * 0.0254, f.trim, self.p.pitch, self.p.roll, self.p.yaw);
        println!("    engine {}, Ng {:.1} %, {:.0} rpm, {:.0} hp, {:.0} lb thrust, blade {:.1}, torque {:.1} psi, T5 {:.0} C, {:.0} lb/h{}", if e.running { "running" } else { "stopped" }, e.n1, e.prop_rpm, e.power, self.get("/fdm/jsbsim/propulsion/engine[0]/thrust-lbs"), e.blade_deg, self.get("/engines/pt6a/prop_torque"), self.get("/engines/pt6a/turbine_itt"), self.get("/engines/pt6a/fuel_flow"), f.crashed.as_ref().map_or(String::new(), |c| format!(", CRASHED: {c}")));
    }
    fn problems(&mut self) { for p in self.a.problems() { println!("  ! {p}") } for n in self.a.notices() { println!("  ? {n}") } }
}
fn at(on_ground: bool, alt_ft: f64, kt: f64) -> Placement { Placement { lat: 45.7, lon: 6.5, alt_m: alt_ft * 0.3048, heading: HEADING, airspeed_kt: kt, on_ground, engines_running: true, fuel: 0.8 } }
/// A wanted pitch and bank, feet on the ball.
fn hold(f: &Flight, p: &mut Pilot, pitch: f64, bank: f64) {
    p.pitch = ((pitch - f.pitch) * 0.05 - f.spin.x * 0.35).clamp(-1.0, 1.0); p.roll = ((bank - f.roll) * 0.05 + f.spin.z * 0.3).clamp(-1.0, 1.0); p.yaw = (p.yaw + (f.beta * 0.01 + f.spin.y * 0.1) / 30.0).clamp(-1.0, 1.0);
}
struct Speed { kt: f64, base: f64 }
impl Speed { fn pitch(&mut self, f: &Flight) -> f64 { let off = f.ias_kt - self.kt; self.base = (self.base + off.clamp(-5.0, 5.0) * 0.0004).clamp(-25.0, 20.0); (self.base + off * 0.6).clamp(-25.0, 22.0) } }
/// The bank that brings the nose back to the runway's heading.
fn towards(f: &Flight) -> f64 { let off = (HEADING - f.heading + 540.0).rem_euclid(360.0) - 180.0; (off * 0.7).clamp(-8.0, 8.0) * (f.agl_ft / 40.0).clamp(0.0, 1.0) }
/// On the wheels: straight along the runway.
fn along(f: &Flight, p: &mut Pilot) { let off = (HEADING - f.heading + 540.0).rem_euclid(360.0) - 180.0; p.yaw = (off * 0.06 + f.spin.y * 0.8).clamp(-1.0, 1.0); p.roll = (-f.roll * 0.05).clamp(-1.0, 1.0) }

fn part(name: &str) {
    match name {
        "ground" => { let mut r = Rig::new(at(true, 0.0, 0.0)); r.say("ready"); r.problems(); r.run(8.0, |_, _| {}); r.say("idle, brake on"); r.a.command(Command::ThrottleTo(1.0)); let from = r.f().pos; r.run(6.0, |_, p| p.pitch = 1.0); r.say("full power on the brakes, stick back (limits 47 psi, 2000 rpm, 725 C)"); println!("  moved {:.2} m", r.f().pos.distance(from)); r.a.command(Command::Reset); r.run(5.0, |_, p| p.pitch = 0.0); r.say("placed a second time"); r.problems(); }
        "stall" => for (flaps, power) in [(0, 0.0), (2, 0.0), (3, 0.0), (3, 0.5)] {
            let mut r = Rig::heavy(at(false, 5000.0, 85.0)); r.a.command(Command::ThrottleTo(power)); r.a.command(Command::Flaps(flaps)); let mut s = Speed { kt: 75.0, base: 0.0 }; r.run(18.0, |f, p| { let a = s.pitch(f); hold(f, p, a, 0.0) });
            let (mut slowest, mut horn, mut back, mut bank, mut pitch, mut want) = (999.0f64, None, false, 0.0f64, r.f().pitch, r.f().ias_kt);
            for _ in 0..450 { r.run(0.1, |f, p| { want -= 1.0 / 60.0; pitch = (pitch + (f.ias_kt - want).clamp(-1.0, 2.0) * 0.02).min(30.0); hold(f, p, pitch, 0.0) }); let g = r.f().g.y; if g > 0.9 { slowest = slowest.min(r.cas() / g.sqrt()) } if horn.is_none() && r.f().stall > 0.0 { horn = Some(r.cas()) } back |= r.p.pitch > 0.99; bank = bank.max(r.f().roll.abs()); if r.f().alpha > 19.0 { break } }
            println!("stall, flaps {:.0} deg, power {power}: slowest {slowest:.1} KCAS (want 58 clean, 52 full), warning {horn:.0?}, stick fully back {back}, worst bank {bank:.0}", r.f().flaps * 38.0);
        },
        "climb" => for kt in [70.0, 78.0, 86.0] { let mut r = Rig::heavy(at(false, 300.0, kt)); r.a.command(Command::ThrottleTo(1.0)); let mut s = Speed { kt, base: 5.0 }; r.run(25.0, |f, p| { let a = s.pitch(f); hold(f, p, a, 0.0) }); let from = r.f().alt_ft; r.run(20.0, |f, p| { let a = s.pitch(f); hold(f, p, a, 0.0) }); println!("climb at {kt} KIAS: {:.0} fpm (want 1010)", (r.f().alt_ft - from) * 3.0); if kt == 78.0 { r.say("  climbing") } },
        "cruise" => for alt in [300.0, 10_000.0] { let mut r = Rig::heavy(at(false, alt, 105.0)); r.a.command(Command::ThrottleTo(1.0)); let start = r.f().alt_ft; let mut pitch = r.f().pitch; r.run(80.0, |f, p| { pitch += ((start - f.alt_ft) * 0.02 - f.vs_fpm * 0.005).clamp(-1.5, 1.5) / 60.0; hold(f, p, pitch, 0.0) }); r.say(&format!("level at {alt:.0} ft, all the power (want 125 KTAS at 10,000)")) },
        "takeoff" => {
            let mut r = Rig::heavy(at(true, 0.0, 0.0)); let now = (r.f().flaps * 3.0).round() as i32; r.a.command(Command::Flaps(2 - now)); r.a.command(Command::ThrottleTo(0.6)); r.run(9.0, |_, p| p.pitch = 1.0); r.a.command(Command::ThrottleTo(1.0)); r.run(2.0, |_, p| p.pitch = 1.0); r.a.command(Command::ParkingBrake);
            let from = r.f().pos; let (mut roll, mut over, mut worst) = (None, None, 0.0f64); let mut s = Speed { kt: 64.0, base: 8.0 };
            for _ in 0..500 { r.run(0.1, |f, p| if f.on_ground { let pitch = if f.ias_kt < 25.0 { 12.0 } else if f.ias_kt < 52.0 { 3.0 } else { 10.0 }; p.pitch = ((pitch - f.pitch) * 0.12 - f.spin.x * 0.35).clamp(-1.0, 1.0); along(f, p) } else { let a = s.pitch(f).clamp(2.0, 14.0); hold(f, p, a, 0.0) });
                let feet = r.f().pos.distance(from); worst = worst.max((r.f().heading - HEADING).abs()); if r.f().on_ground { roll = None } else if roll.is_none() { roll = Some((feet, r.cas())) } if r.f().agl_ft > 50.0 { over = Some((feet, r.cas())); break } }
            println!("take-off: roll {roll:.0?} (m, KCAS; want 197), over 50 ft {over:.0?} (want 440), worst swing {worst:.1} deg"); r.say("  away");
        }
        "landing" => {
            let mut r = Rig::heavy(at(false, 600.0, 75.0)); r.a.command(Command::Flaps(3)); let (mut power, mut pitch, mut over, mut speed) = (r.f().throttle, 0.0, None, 75.0);
            for _ in 0..900 { let f = r.f().clone(); if f.agl_ft < 50.0 && over.is_none() { over = Some(f.pos); println!("over 50 ft at {:.0} KCAS, {:.0} fpm, power {power:.2}, pitch {:.1}", r.cas(), f.vs_fpm, f.pitch) } if f.on_ground || f.crashed.is_some() { break }
                let sink = -600.0 * (f.agl_ft / 40.0).clamp(0.2, 1.0); let quick = if f.agl_ft < 45.0 { 5.0 } else { 1.0 }; power = if f.agl_ft < 8.0 { power - 0.04 } else { power + ((64.0 - f.ias_kt) * 0.02 - (f.ias_kt - speed)) * 0.1 }.clamp(0.0, 1.0); speed = f.ias_kt; r.a.command(Command::ThrottleTo(power));
                r.run(0.1, |f, p| { pitch = (pitch + ((sink - f.vs_fpm) * 0.0025 * quick).clamp(-1.5 * quick, 1.5 * quick) / 60.0f64).clamp(-14.0, 11.0); hold(f, p, pitch, towards(f)) }) }
            r.say("touchdown"); let down = r.f().pos; r.a.command(Command::ThrottleTo(0.0)); let mut worst = 0.0f64;
            for i in 0..400 { if r.f().ias_kt < 20.0 { r.a.command(Command::ThrottleTo(0.0)) } else if i > 8 && i % 3 == 0 { r.a.command(Command::Throttle(-0.25)) } r.run(0.1, |f, p| { p.pitch = ((56.0 - f.ias_kt) * 0.05).clamp(0.0, 0.6); along(f, p); p.brake_left = 0.5; p.brake_right = 0.5 }); worst = worst.max((r.f().heading - HEADING).abs()); if i % 5 == 0 && std::env::var("SAY").is_ok() { let f = r.f(); println!("    {:.1} s: {:.0} kt, heading {:.1}, spin {:.2}, pedal {:.2}, pitch {:.1}, roll {:.1}, thrust {:.0}, beta {:.1}", i as f64 * 0.1, f.gs_kt, f.heading, f.spin.y, r.p.yaw, f.pitch, f.roll, r.get("/fdm/jsbsim/propulsion/engine[0]/thrust-lbs"), f.beta) } if r.f().gs_kt < 1.0 { break } }
            println!("landing: roll {:.0} m (want 127), from 50 ft {:.0} m (want 315), worst swing {worst:.1} deg", r.f().pos.distance(down), over.map_or(0.0, |o| r.f().pos.distance(o))); r.say("  stopped");
        }
        "trim" => { let mut r = Rig::new(at(false, 4000.0, 105.0)); println!("power lever {:.2}", r.f().throttle); r.say("trimmed, hands off"); for _ in 0..3 { r.run(20.0, |_, _| {}); r.say("  20 s later") } r.problems() }
        "handling" => for (name, pitch, yaw, roll) in [("stick back", 0.2, 0.0, 0.0), ("stick right", 0.0, 0.0, 0.5), ("right pedal", 0.0, 0.3, 0.0)] { let mut r = Rig::heavy(at(false, 5000.0, 100.0)); let b = r.f().clone(); r.run(1.5, |_, p| { p.pitch = pitch; p.yaw = yaw; p.roll = roll }); let f = r.f(); println!("{name}, 1.5 s: pitch {:+.1}, roll {:+.1}, heading {:+.1}, beta {:+.1}", f.pitch - b.pitch, f.roll - b.roll, f.heading - b.heading, f.beta); r.run(15.0, |_, p| *p = Pilot::default()); r.say("  15 s after letting go") },
        "taxi" => { let mut r = Rig::new(at(true, 0.0, 0.0)); r.run(2.0, |_, _| {}); r.a.command(Command::ParkingBrake); r.a.command(Command::ThrottleTo(0.2)); r.run(8.0, |_, p| p.pitch = 0.5); r.say("taxi, 20 % power, 8 s"); r.a.command(Command::ThrottleTo(0.05)); let b = r.f().heading; r.run(5.0, |_, p| p.yaw = 0.6); println!("right pedal, 5 s: heading {:+.0}", r.f().heading - b); r.run(8.0, |_, p| { p.yaw = 0.0; p.brake_left = 1.0; p.brake_right = 1.0 }); r.say("full brakes"); }
        "cold" => { let mut r = Rig::new(Placement { engines_running: false, ..at(true, 0.0, 0.0) }); r.run(3.0, |_, _| {}); r.say("cold"); r.a.command(Command::Battery); r.a.command(Command::FuelPump); r.a.props.set("/consumables/fuel/switch-position", 1.0); r.run(3.0, |_, _| {}); r.a.command(Command::Starter(true)); r.run(12.0, |_, _| {}); r.say("starter"); r.a.command(Command::MixtureTo(1.0)); r.a.command(Command::PropellerTo(1.0)); r.run(20.0, |_, _| {}); r.a.command(Command::Starter(false)); r.run(4.0, |_, _| {}); r.say("lit"); r.a.command(Command::ShutDown); r.run(15.0, |_, _| {}); r.say("shut down"); r.a.command(Command::ReadyToFly); r.run(15.0, |_, _| {}); r.say("ready to fly again"); r.problems() }
        other => println!("no part called {other}"),
    }
}
fn main() { let parts: Vec<String> = std::env::args().skip(1).collect(); for p in &parts { part(p) } }
