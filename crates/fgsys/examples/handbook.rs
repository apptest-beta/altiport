//! Flies the Cessna through the figures in its handbook and prints both. `cargo run -p fgsys --example handbook [ground|takeoff|climb|cruise|stall]`
use fdm::Ground;
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Pilot, Placement};
struct Flat(f64);
impl Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (self.0, [0.0, 0.0, 1.0]) } }
struct Rig { a: Aircraft, p: Pilot, t: f64 }
impl Rig {
    fn new(at: Placement) -> Self {
        let m = sim::aircraft("c172p"); let t = std::time::Instant::now();
        let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat(0.0))).unwrap(); let loaded = t.elapsed();
        a.place(&at).unwrap(); let v = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok()); if let (Some(ct), Some(cp)) = (v("CT"), v("CP")) { a.physics().tune_propeller(0, ct, cp) } if let Some(m) = v("MIX") { a.props.node("/controls/engines/current-engine/mixture").set(m) }
        println!("loaded in {loaded:.1?}, placed in {:.1?}", t.elapsed() - loaded);
        Self { a, p: Pilot { inside: true, ..Default::default() }, t: 0.0 }
    }
    fn run(&mut self, seconds: f64, mut hands: impl FnMut(&sim::Flight, &mut Pilot)) { for _ in 0..(seconds * 60.0) as usize { let f = self.a.flight().clone(); hands(&f, &mut self.p); self.a.update(&self.p, &Air::default(), &Clock::default(), 1.0 / 60.0); self.t += 1.0 / 60.0 } }
    fn say(&self, what: &str) { let f = self.a.flight(); let e = f.engines[0]; println!("{what}: t {:.0} s, {:.0} kt indicated, {:.0} true, {:.0} fpm, {:.0} ft (wheels {:.1} ft), pitch {:.1}, roll {:.1}, alpha {:.1}, {:.0} rpm {}, {:.0} kg, fuel {:.0} l, g {:.2}, stall {}", self.t, f.ias_kt, f.tas_kt, f.vs_fpm, f.alt_ft, f.agl_ft, f.pitch, f.roll, f.alpha, e.rpm, if e.running { "running" } else { "stopped" }, f.mass_kg, f.fuel_l, f.g.y, f.stall) }
}
fn at(on_ground: bool, alt_m: f64, kt: f64) -> Placement { Placement { lat: 45.7, lon: 6.5, alt_m, heading: 40.0, airspeed_kt: kt, on_ground, engines_running: true, fuel: 1.0 } }
/// Wings level, a wanted pitch, feet on the ball.
fn hold(f: &sim::Flight, p: &mut Pilot, pitch: f64) { p.pitch = ((pitch - f.pitch) * 0.05 - f.spin.x * 0.35).clamp(-1.0, 1.0); p.roll = (-f.roll * 0.03 + f.spin.z * 0.2).clamp(-1.0, 1.0); p.yaw = (f.beta * 0.04).clamp(-0.6, 0.6) }
/// Handbook weight: 2,400 lb.
fn load_up(r: &Rig) { let w = r.a.props.node("/fdm/jsbsim/inertia/weight-lbs").get(); r.a.props.set("/fdm/jsbsim/inertia/pointmass-weight-lbs[1]", 170.0); r.a.props.set("/fdm/jsbsim/inertia/pointmass-weight-lbs[2]", (2400.0 - w - 170.0).max(0.0)) }
/// What pushes and what holds back.
fn why(r: &Rig) {
    for (i, e) in r.a.flight().engines.iter().enumerate() { println!("  engine {i}: {} {:.0} rpm {:.0} hp, blade {:.1}, {:.0} l/h", e.running, e.rpm, e.power, e.blade_deg, e.fuel_lph) }
    for n in ["/fdm/jsbsim/propulsion/engine[0]/thrust-lbs", "/fdm/jsbsim/propulsion/engine[1]/thrust-lbs", "/fdm/jsbsim/forces/fwx-aero-lbs", "/fdm/jsbsim/forces/fwz-aero-lbs", "/fdm/jsbsim/propulsion/engine[0]/power-hp", "/fdm/jsbsim/propulsion/engine[0]/air-intake-impedance-factor", "/fdm/jsbsim/propulsion/engine[0]/volumetric-efficiency", "/fdm/jsbsim/propulsion/engine[0]/friction-hp", "/fdm/jsbsim/propulsion/engine[0]/AFR", "/controls/engines/engine[0]/mixture", "/fdm/jsbsim/engine/auto-mixture", "/engines/active-engine/carb_ice", "/controls/engines/current-engine/carb-heat", "/engines/engine[0]/mp-inhg", "/fdm/jsbsim/ice/wing", "/fdm/jsbsim/bushkit", "/fdm/jsbsim/fcs/flap-pos-deg", "/environment/relative-humidity", "/environment/temperature-degc", "/environment/density-altitude-ft"] { print!("  {}={}", n.trim_start_matches("/fdm/jsbsim/"), r.a.props.node(n).str()) }
    println!();
    let mut c = vec![]; fn walk(n: &fdm::Node, out: &mut Vec<(String, f64)>) { for k in n.children() { if k.get().abs() > 0.5 && k.children().is_empty() { out.push((k.name(), k.get())) } walk(&k, out) } } walk(&r.a.props.node("/fdm/jsbsim/aero/coefficient"), &mut c); walk(&r.a.props.node("/fdm/jsbsim/aero/force"), &mut c); println!("  {:.0?}", c);
}
fn main() {
    #[cfg(windows)] fault::report();
    let which = std::env::args().nth(1).unwrap_or("ground".into());
    match which.as_str() {
        "ground" => {
            let mut r = Rig::new(at(true, 0.0, 0.0)); r.say("ready"); for p in r.a.problems() { println!("  ! {p}") } println!("notices {:?}\nviews {:?}\nmodel {} sounds {:?} liveries {}", r.a.notices(), r.a.views().iter().map(|v| v.name.clone()).collect::<Vec<_>>(), r.a.model(), r.a.sounds(), r.a.liveries().len());
            for n in ["/orientation/heading-deg", "/controls/switches/master-bat", "/controls/switches/starter", "/controls/switches/magnetos", "/controls/engines/engine[0]/magnetos", "/controls/engines/engine[0]/starter", "/controls/engines/engine[0]/mixture", "/systems/electrical/outputs/starter", "/engines/engine[0]/cranking", "/engines/active-engine/out-of-fuel", "/engines/active-engine/killed", "/fdm/jsbsim/propulsion/tank[0]/priority", "/fdm/jsbsim/fcs/mixture-cmd-norm", "/fdm/jsbsim/propulsion/engine[0]/set-running", "/systems/electrical/volts", "/systems/electrical/amps", "/instrumentation/altimeter/indicated-altitude-ft", "/instrumentation/airspeed-indicator/indicated-speed-kt", "/instrumentation/heading-indicator/indicated-heading-deg", "/instrumentation/attitude-indicator/indicated-pitch-deg", "/instrumentation/attitude-indicator/indicated-roll-deg", "/systems/vacuum/suction-inhg", "/instrumentation/magnetic-compass/indicated-heading-deg", "/instrumentation/comm[0]/frequencies/selected-mhz-fmt", "/engines/active-engine/oil-pressure-psi"] { println!("  {n} = {}", r.a.props.node(n).str()) }
            r.run(5.0, |_, _| {}); r.say("idle, brakes on"); r.a.command(Command::ThrottleTo(1.0)); let t = std::time::Instant::now(); r.run(12.0, |_, _| {}); r.say("full power on the brakes (handbook 2300-2420 rpm)"); println!("12 s of flight took {:.0?}", t.elapsed());
        }
        "takeoff" => {
            let mut r = Rig::new(at(true, 0.0, 0.0)); load_up(&r); r.a.command(Command::Flaps(1)); r.a.command(Command::ThrottleTo(1.0)); r.run(6.0, |_, _| {}); r.say("full power"); r.a.command(Command::ParkingBrake);
            let from = r.a.flight().pos; let (mut roll, mut over) = (None, None);
            for _ in 0..60 { r.run(0.5, |f, p| { let heading = (40.0 - f.heading) * 0.05; hold(f, p, if f.ias_kt < 50.0 { 1.0 } else { 9.5 }); if f.on_ground { p.yaw = heading.clamp(-0.4, 0.4) } }); let f = r.a.flight(); let d = f.pos.distance(from); if roll.is_none() && !f.on_ground { roll = Some((d, f.ias_kt)) } if over.is_none() && f.agl_ft > 50.0 { over = Some(d); break } }
            println!("ground roll {roll:.0?} (handbook 271 m, 51 kt), over 50 ft {over:.0?} (handbook 497 m)"); r.say("away"); println!("problems {:?}", r.a.problems());
        }
        "climb" | "cruise" | "glide" => {
            let (alt, speed) = if which == "climb" { (60.0, 76.0) } else { (600.0, if which == "glide" { 65.0 } else { 110.0 }) };
            let mut r = Rig::new(at(false, alt, speed)); r.say("placed"); load_up(&r); r.a.command(Command::ThrottleTo(if which == "glide" { 0.0 } else { 1.0 }));
            let (mut pitch, mut base) = (r.a.flight().pitch, 0.0); let start = r.a.flight().alt_ft; let mut mark = (0.0, 0.0);
            for i in 0..90 { r.run(1.0, |f, p| { if which == "cruise" { pitch += ((start - f.alt_ft) * 0.02 - f.vs_fpm * 0.005).clamp(-1.5, 1.5) / 60.0; } else { base += (f.ias_kt - speed) / 60.0 * 0.02; pitch = (6.0 * (which == "climb") as u8 as f64 - 1.0 + (f.ias_kt - speed) * 0.4 + base).clamp(-12.0, 14.0) } hold(f, p, pitch) }); if i == 49 { mark = (r.a.flight().alt_ft, r.a.flight().pos.length()) } }
            let f = r.a.flight(); println!("mean climb over the last 40 s {:.0} fpm", (f.alt_ft - mark.0) * 1.5); r.say(match which.as_str() { "climb" => "climbing at 76 kt (handbook 700 fpm)", "cruise" => "level at full power (handbook 123 kt true)", _ => "gliding at 65 kt" }); why(&r); println!("problems {:?}", r.a.problems());
        }
        _ => for flaps in [0, 3] {
            let mut r = Rig::new(at(false, 1500.0, 70.0)); load_up(&r); r.a.command(Command::ThrottleTo(0.0)); r.a.command(Command::Flaps(flaps)); let start = r.a.flight().alt_ft; let (mut pitch, mut slowest, mut real, mut horn) = (2.0, 99.0f64, 99.0f64, None);
            for _ in 0..90 { r.run(0.5, |f, p| { let sink = -f.vs_fpm; pitch += ((sink - 200.0) * 0.0008).clamp(-0.5, 1.2) / 60.0 * 3.0; hold(f, p, pitch.min(25.0)) }); let f = r.a.flight(); if f.g.y > 0.3 { slowest = slowest.min(f.ias_kt / f.g.y.sqrt()); real = real.min(f.tas_kt * (1.0 - 6.8756e-6 * f.alt_ft).powf(2.128) / f.g.y.sqrt()) } if horn.is_none() && f.stall > 0.0 { horn = Some(f.ias_kt) } if f.alpha > 17.0 || f.pitch < -8.0 { break } }
            r.say(&format!("flaps {flaps}: stalls at {slowest:.0} kt indicated, {real:.0} calibrated, horn {horn:.0?} (handbook {}), from {start:.0} ft", if flaps == 0 { "44 and 51" } else { "33 and 46" }));
        },
    }
}

/// Says where in the program a memory error happened, which tells a mistake in the code (always the same place) from a fault of the machine (anywhere).
#[cfg(windows)]
mod fault {
    use std::ffi::c_void;
    #[repr(C)] struct Record { code: u32, flags: u32, next: *mut Record, address: *mut c_void, count: u32, info: [usize; 15] }
    #[repr(C)] struct Pointers { record: *mut Record, context: *mut c_void }
    unsafe extern "system" { fn SetUnhandledExceptionFilter(f: extern "system" fn(*mut Pointers) -> i32) -> *mut c_void; fn GetModuleHandleW(name: *const u16) -> *mut c_void; fn GetCurrentProcessorNumber() -> u32; }
    extern "system" fn caught(p: *mut Pointers) -> i32 {
        let (r, base, core) = unsafe { (&*(*p).record, GetModuleHandleW(std::ptr::null()) as usize, GetCurrentProcessorNumber()) };
        println!("FAULT {:x} at +{:x} touching {:x} on processor {core}", r.code, (r.address as usize).wrapping_sub(base), r.info[1]);
        for l in std::backtrace::Backtrace::force_capture().to_string().lines().filter(|l| !l.trim_start().starts_with("at ")).take(24) { println!("FAULT  {}", l.trim()) }
        1
    }
    pub fn report() { unsafe { SetUnhandledExceptionFilter(caught); } }
}
