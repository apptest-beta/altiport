//! How each aircraft answers its controls, measured like a test pilot would, to set beside what is known of the real ones.
//! `node scripts/q.mjs test fgsys measure --ignored` prints everything.
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Flight, Help, Pilot, Placement};
struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (100.0, [0.0, 0.0, 1.0]) } }
const DT: f64 = 1.0 / 60.0;
struct Test { a: Aircraft, id: &'static str }
impl Test {
    fn new(id: &'static str) -> Self { let m = sim::aircraft(id); Self { a: Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(), id } }
    fn air(&mut self, up: f64, kt: f64) { self.a.place(&Placement { lat: 45.9, lon: 6.1, alt_m: 100.0 + up, heading: 90.0, airspeed_kt: kt, on_ground: false, engines_running: true, fuel: 0.5 }).unwrap(); self.a.help(Help::default()); }
    fn ground(&mut self) { self.a.place(&Placement { lat: 45.9, lon: 6.1, alt_m: 100.0, heading: 90.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.5 }).unwrap(); if self.a.flight().parking_brake { self.a.command(Command::ParkingBrake) } }
    fn step(&mut self, p: Pilot) -> &Flight { self.a.update(&Pilot { inside: true, ..p }, &Air::default(), &Clock::default(), DT); self.a.flight() }
    fn run(&mut self, s: f64, p: Pilot) { for _ in 0..(s / DT) as usize { self.step(p); } }
}
/// Fast, slow, best climb.
fn speeds(id: &str) -> (f64, f64, f64) { match id { "c172p" => (105.0, 65.0, 76.0), "dr400" => (110.0, 70.0, 81.0), "dhc6" => (150.0, 80.0, 100.0), "pc6" => (115.0, 65.0, 80.0), _ => (250.0, 150.0, 250.0) } }

/// Written down at once, so that a run cut short has not been for nothing.
fn note(id: &str, all: &mut String, line: String) { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(sim::root().join(format!("target/logs/manners-{id}.txt"))) { let _ = f.write_all(line.as_bytes()); } all.push_str(&line) }
fn measure(id: &'static str) -> String {
    let _ = std::fs::remove_file(sim::root().join(format!("target/logs/manners-{id}.txt"))); let mut t = Test::new(id); let mut out = format!("@@ {id}\n"); let (fast, slow, climb) = speeds(id); let jet = id == "a320"; let height = if jet { 3000.0 } else { 900.0 };
    for kt in [fast, slow] {
        for stick in [1.0, 0.3] {
            t.air(height, kt); t.run(2.0, Pilot::default()); let from = t.a.flight().roll; let (mut most, mut at30, mut quick) = (0.0f64, f64::NAN, f64::NAN); let mut rates = vec![];
            for k in 0..240 { let f = t.step(Pilot { roll: stick, ..Default::default() }); let r = -f.spin.z.to_degrees(); rates.push(r); if at30.is_nan() && f.roll - from > 30.0 { at30 = k as f64 * DT } if f.roll > 60.0 { break } }
            for r in &rates { most = most.max(*r) } if let Some(k) = rates.iter().position(|r| *r > most * 0.63) { quick = k as f64 * DT }
            // Let go: how long it goes on, and what the bank does later.
            let b0 = t.a.flight().roll; t.run(1.0, Pilot::default()); let b1 = t.a.flight().roll; let beta = t.a.flight().beta; t.run(8.0, Pilot::default()); let b9 = t.a.flight().roll;
            note(id, &mut out, format!("  {kt:.0} kt, stick {stick}: rolls {most:.0}°/s, there after {quick:.2} s, 30° of bank after {at30:.1} s; let go at {b0:.0}°: {b1:.0}° after 1 s (slip {beta:.1}°), {b9:.0}° after 9 s\n"));
        }
        t.air(height, kt); t.run(2.0, Pilot::default()); let p0 = t.a.flight().pitch; let (mut g, mut rate) = (0.0f64, 0.0f64); let mut half = f64::NAN; for k in 0..90 { let f = t.step(Pilot { pitch: 0.3, ..Default::default() }); g = g.max(f.g.y); rate = rate.max(f.spin.x.to_degrees()); if half.is_nan() && f.pitch - p0 > 5.0 { half = k as f64 * DT } } let p1 = t.a.flight().pitch; t.run(1.0, Pilot::default()); let p2 = t.a.flight().pitch;
        note(id, &mut out, format!("  {kt:.0} kt, pull 0.3 for 1.5 s: {g:.2} g, {rate:.0}°/s, 5° after {half:.2} s, nose {p0:.1} -> {p1:.1} -> {p2:.1} after letting go\n"));
        t.air(height, kt); t.run(2.0, Pilot::default()); t.run(0.7, Pilot { yaw: 0.6, ..Default::default() }); let mut beta = vec![]; for _ in 0..720 { beta.push(t.step(Pilot::default()).beta) }
        let rest = beta[600..].iter().sum::<f64>() / 120.0; let mut peaks: Vec<(usize, f64)> = vec![]; for k in 1..beta.len() - 1 { let (a, b, c) = (beta[k - 1] - rest, beta[k] - rest, beta[k + 1] - rest); if b.abs() > a.abs() && b.abs() >= c.abs() && b.abs() > 0.05 { peaks.push((k, b)) } }
        note(id, &mut out, format!("  {kt:.0} kt, pedal kick: slip swings {}, turns are {:.1} s apart\n", peaks.iter().take(5).map(|p| format!("{:.1}", p.1)).collect::<Vec<_>>().join(" "), if peaks.len() > 2 { (peaks[2].0 - peaks[0].0) as f64 * DT } else { 0.0 }));
    }
    // Climb, speed and glide.
    t.air(300.0, climb); let full = if jet { 0.63 } else { 1.0 }; t.a.command(Command::ThrottleTo(full)); let (mut vs, mut n, mut hold, mut base) = (0.0, 0.0, 0.0f64, 4.0f64);
    for k in 0..3600 { let f = t.a.flight(); let want = (base + (f.ias_kt - climb) * 0.5).clamp(-12.0, 18.0); base = (base + (f.ias_kt - climb) * 0.04 * DT).clamp(-8.0, 15.0); let e = want - f.pitch; hold = (hold + e * 0.03 * DT).clamp(-0.6, 0.6); let p = Pilot { pitch: (e * 0.04 + hold - f.spin.x * 0.5).clamp(-0.6, 0.8), roll: (-f.roll * 0.03).clamp(-0.4, 0.4), yaw: (-f.g.x * 2.0).clamp(-0.8, 0.8), ..Default::default() }; let f = t.step(p); if k > 1800 { vs += f.vs_fpm; n += 1.0 } } let kt = t.a.flight().ias_kt;
    note(id, &mut out, format!("  climbs {:.0} fpm at {kt:.0} kt\n", vs / n));
    if !jet {
        t.air(900.0, climb); t.a.command(Command::ThrottleTo(0.0)); let (mut hold, mut base, mut sink, mut n) = (0.0f64, -1.0f64, 0.0, 0.0); for k in 0..2400 { let f = t.a.flight(); let want = (base + (f.ias_kt - climb) * 0.5).clamp(-12.0, 18.0); base = (base + (f.ias_kt - climb) * 0.04 * DT).clamp(-8.0, 15.0); let e = want - f.pitch; hold = (hold + e * 0.03 * DT).clamp(-0.6, 0.6); let p = Pilot { pitch: (e * 0.04 + hold - f.spin.x * 0.5).clamp(-0.6, 0.8), roll: (-f.roll * 0.03).clamp(-0.4, 0.4), yaw: (-f.g.x * 2.0).clamp(-0.8, 0.8), ..Default::default() }; let f = t.step(p); if f.agl_ft < 60.0 { break } if k > 1200 { sink += f.vs_fpm; n += 1.0 } } let f = t.a.flight();
        note(id, &mut out, format!("  idle at {:.0} kt it sinks {:.0} fpm, 1 to {:.1}\n", f.ias_kt, sink / n, f.gs_kt * 101.27 / -(sink / n)));
        t.air(300.0, fast); t.a.command(Command::ThrottleTo(1.0)); let mut hold = 0.0f64; for _ in 0..5400 { let f = t.a.flight(); let off = (-f.vs_fpm * 0.0006 + (1300.0 - f.alt_ft) * 0.0006).clamp(-0.5, 0.5) - f.spin.x * 0.8; hold = (hold + off * 0.3 * DT).clamp(-0.6, 0.6); let p = Pilot { pitch: (off + hold).clamp(-0.6, 0.6), roll: (-f.roll * 0.03).clamp(-0.4, 0.4), yaw: (-f.g.x * 2.0).clamp(-0.8, 0.8), ..Default::default() }; t.step(p); } let f = t.a.flight(); note(id, &mut out, format!("  level with full power {:.0} kt true ({:+.0} fpm)\n", f.tas_kt, f.vs_fpm));
        t.air(1500.0, slow + 10.0); t.a.command(Command::ThrottleTo(0.0)); let (mut least, mut horn, mut drop) = (999.0f64, 0.0, 0.0f64); let mut hold = 0.0f64; for _ in 0..2400 { let f = t.a.flight(); hold = (hold + 0.05 * DT).min(1.0); let p = Pilot { pitch: (hold + (-300.0 - f.vs_fpm).clamp(-600.0, 600.0) * 0.0006 + 0.1).clamp(-0.3, 1.0), roll: (-f.roll * 0.03).clamp(-0.4, 0.4), yaw: (-f.g.x * 2.0).clamp(-0.8, 0.8), ..Default::default() }; let f = t.step(p); if horn == 0.0 && f.stall > 0.5 { horn = f.ias_kt } if f.ias_kt < least { least = f.ias_kt } drop = drop.max(f.roll.abs()); if f.pitch < -12.0 { break } } note(id, &mut out, format!("  clean, no power: slowest {least:.0} kt, horn at {horn:.0}, wing drops to {drop:.0}°\n"));
    }
    // On the ground.
    for kt in [8.0, 18.0, 35.0] {
        t.ground(); let mut p = Pilot::default(); let mut power = 0.0f64; for _ in 0..5400 { let f = t.a.flight(); if (f.gs_kt - kt).abs() < 0.4 { break } power = (power + (kt - f.gs_kt).clamp(-3.0, 3.0) * 0.12 * DT).clamp(0.0, if jet { 0.5 } else { 0.8 }); p.throttle = Some(power); p.yaw = (((90.0 - f.heading + 540.0) % 360.0) - 180.0) * 0.05; t.step(p); }
        let was = t.a.flight().gs_kt; let steer = if jet { 1.0 } else { 1.0 }; let mut turned = vec![]; let mut lean = 0.0f64; let h0 = t.a.flight().heading; for _ in 0..180 { let f = t.step(Pilot { yaw: steer, ..p }); turned.push(f.spin.y.to_degrees().abs()); lean = lean.max(f.roll.abs()) } let f = t.a.flight(); let w = turned[60..].iter().sum::<f64>() / 120.0; let v = f.gs_kt * 0.5144;
        note(id, &mut out, format!("  taxi {was:.0} kt, full pedal: {w:.1}°/s, radius {:.0} m, half of it after {:.2} s, leans {lean:.1}°, now {:.0} kt, turned {:.0}°, {}\n", v / w.to_radians().max(1e-4), turned.iter().position(|x| *x > w * 0.5).unwrap_or(0) as f64 * DT, f.gs_kt, (f.heading - h0 + 540.0).rem_euclid(360.0) - 180.0, f.crashed.clone().unwrap_or_default()));
    }
    // Take-off run with hands off, to see how it wanders.
    t.ground(); t.a.command(Command::ThrottleTo(1.0)); let mut s = 0.0; while t.a.flight().ias_kt < (if jet { 120.0 } else { slow * 0.75 }) && s < 60.0 { t.step(Pilot::default()); s += DT } let f = t.a.flight(); note(id, &mut out, format!("  full power, hands off: {:.0} kt after {s:.0} s, heading {:.0} (began 90)\n", f.ias_kt, f.heading)); let _ = t.id; out
}
macro_rules! all { ($($name:ident $id:literal),*) => { $(#[test] #[ignore] fn $name() { println!("{}", measure($id)) })* } }
all!(measure_cessna "c172p", measure_robin "dr400", measure_otter "dhc6", measure_porter "pc6", measure_airbus "a320");
