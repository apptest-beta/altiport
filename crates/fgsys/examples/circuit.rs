//! A whole flight on the real ground: take-off, a circuit and a landing on the same runway, flown by a simple script pilot.
//! `node scripts/q.mjs run fgsys circuit [c172p|dr400|dhc6] [LFLP] [22] [left|right|off|final]`; `off` ends after the climb-out, `final` begins a mile out.
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Flight, Pilot, Placement};
struct Wheels(world::World);
impl fdm::Ground for Wheels { fn sample(&self, lat: f64, lon: f64) -> (f64, [f64; 3]) { let s = self.0.ground(lat, lon); (s.height, s.normal) } }
const DT: f64 = 1.0 / 60.0;
/// Rotation, climb, downwind and approach speed, knots, and the notches of flap for take-off and landing.
fn numbers(id: &str) -> ([f64; 4], u32, u32) { match id { "dr400" => ([54.0, 76.0, 90.0, 68.0], 1, 2), "dhc6" => ([70.0, 90.0, 110.0, 80.0], 1, 3), _ => ([55.0, 76.0, 90.0, 65.0], 0, 3) } }
#[derive(Default)] struct Hands { pitch: f64, throttle: f64, speed: f64, thrust: f64 }
impl Hands {
    fn nose(&mut self, f: &Flight, p: &mut Pilot, want: f64) { p.pitch = ((want - f.pitch) * 0.05 - f.spin.x * 0.35).clamp(-1.0, 1.0) }
    fn wings(f: &Flight, p: &mut Pilot, bank: f64) { p.roll = ((bank - f.roll) * 0.03 + f.spin.z * 0.2).clamp(-1.0, 1.0); p.yaw = (f.beta * 0.04).clamp(-0.6, 0.6) }
    /// Climbs or sinks at a rate, feet a minute.
    fn rate(&mut self, f: &Flight, p: &mut Pilot, fpm: f64) { let off = fpm - f.vs_fpm; self.pitch = (self.pitch + (off * 0.006).clamp(-2.5, 2.5) * DT).clamp(-12.0, 14.0); let want = (self.pitch + (off * 0.004).clamp(-4.0, 4.0)).clamp(-12.0, 14.0); self.nose(f, p, want) }
    fn power(&mut self, f: &Flight, kt: f64) { let gain = (f.ias_kt - self.speed) / DT; self.speed = f.ias_kt; self.thrust += (gain - self.thrust) * 0.03; self.throttle = (self.throttle + ((kt - f.ias_kt) * 0.02 - self.thrust * 0.12) * DT).clamp(0.0, 1.0) }
}
fn turn(from: f64, to: f64) -> f64 { (to - from + 540.0).rem_euclid(360.0) - 180.0 }
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let arg = |i: usize, d: &str| a.get(i).cloned().unwrap_or(d.into());
    let (id, icao, name) = (arg(0, "c172p"), arg(1, "LFLP"), arg(2, "22")); let how = arg(3, "right"); let side = if how == "left" { -1.0 } else { 1.0 };
    let land = world::World::open(&sim::cache(), true);
    let airport = world::airports().iter().find(|x| x.icao == icao).unwrap(); let (lat, lon, heading) = world::runway_start(airport, &name).unwrap();
    land.prepare(lat, lon, 3000.0, &|_| ()).unwrap();
    let (rw, end) = airport.runways.iter().find_map(|r| if r.names.0 == name { Some((r, 0)) } else if r.names.1 == name { Some((r, 1)) } else { None }).unwrap();
    // Metres from the threshold along the runway, and to the right of it, as the pilot sees them.
    let place = |f: &Flight| { let (x, y) = rw.along_right(f.lat, f.lon); if end == 0 { (x, y) } else { (rw.length_m() - x, -y) } };
    let field = rw.ends[end].2; let shift = rw.displaced_m[end];
    let m = sim::aircraft(&id); let mut plane = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Wheels(land.clone()))).unwrap();
    let ([vr, vy, vd, vapp], up, down) = numbers(&id);
    // As the simulator itself sets up a landing: uphill strips are approached more steeply.
    let climb = (rw.ends[1 - end].2 - field) / rw.length_m(); let glide = if how == "final" { (3.0 + climb.atan().to_degrees().max(0.0) * 0.45).min(7.0) } else { 3.5f64 }.to_radians().tan();
    let ground = |x: f64| rw.height(if end == 0 { x } else { rw.length_m() - x });
    // Nose up and feet a minute that follow the slope of the runway under and just ahead of the wheels.
    let slope = |x: f64| { let l = rw.length_m(); let x = x.clamp(0.0, l - 40.0); (ground(x + 40.0) - ground(x)) / 40.0 };
    let aim = (rw.length_m() * 0.15).min(150.0);
    if how == "final" { let far = 1852.0; let (lat, lon) = geo::offset(rw.ends[end].0, rw.ends[end].1, heading + 180.0, far);
        plane.place(&Placement { lat, lon, alt_m: field + 15.0 + far * glide, heading, airspeed_kt: vapp + 10.0, on_ground: false, engines_running: true, fuel: 0.6 }).unwrap()
    } else { plane.place(&Placement { lat, lon, alt_m: land.ground(lat, lon).height, heading, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.6 }).unwrap() }
    let (mut h, mut p, mut leg, mut t, mut told, mut low, mut lift, mut touch, mut bounces) = (Hands::default(), Pilot { inside: true, ..Default::default() }, 0, 0.0f64, -1, f64::MAX, 0.0, None::<(f64, f64, f64, f64, f64)>, 0);
    let start = place(plane.flight()).0; let mut air = Air::default(); air.qnh_hpa = 1021.0; air.sea_level_c = 8.0;
    println!("{} at {} runway {name}: {:.0} m long, {:.0} m up, begins {start:.0} m in, heading {heading:.0}", m.name, airport.name, rw.length_m(), field);
    if how == "final" { leg = 5; h.throttle = plane.flight().throttle; plane.command(Command::Flaps(down as i32)) } else { plane.command(Command::Flaps(up as i32)); plane.command(Command::ParkingBrake) } let mut worst = 0.0f64; let mut high = true;
    while t < 900.0 {
        let f = plane.flight().clone(); let ((x, y), above) = (place(&f), f.alt_ft * 0.3048 - field);
        if std::env::var("LOOK").is_ok() && leg == 7 && (t * 60.0).round() as u64 % 6 == 0 { let g = land.ground(f.lat, f.lon); let up = f.vs_fpm / 101.27; println!("  x {x:.1} v {:.1} kt pitch {:.1} vs {:.0} ground {:.2} m, runway {:.2} m, normal along {:.3} up {:.3}, runway slope {:.3}, true climb ratio {:.3}, wheels {:?}", f.gs_kt, f.pitch, f.vs_fpm, g.height, ground(x), g.normal[0] * heading.to_radians().sin() + g.normal[1] * heading.to_radians().cos(), g.normal[2], (ground(x + 2.0) - ground(x - 2.0)) / 4.0, up / f.gs_kt.max(1.0), f.wheels.iter().map(|w| w.on_ground as u8).collect::<Vec<_>>()) }
        if let Some(why) = &f.crashed { println!("CRASHED at {t:.0} s, leg {leg}: {why}. Along {x:.0} m, right {y:.0} m, {:.1} ft up, {:.0} kt, {:.0} ft/min, pitch {:.1}, slope {:.1} degrees", f.agl_ft, f.ias_kt, f.vs_fpm, f.pitch, slope(x).atan().to_degrees()); std::process::exit(1) }
        if leg != told { println!("{t:5.0} s leg {leg}: along {x:6.0} m, right {y:6.0} m, {:4.0} m above the field, {:3.0} kt, {:5.0} ft/min, heading {:3.0}, throttle {:.2}, pitch {:.1}", above, f.ias_kt, f.vs_fpm, f.heading, h.throttle, f.pitch); told = leg; h.pitch = f.pitch; h.speed = f.ias_kt }
        if (2..=5).contains(&leg) && above > 60.0 { low = low.min(f.agl_ft * 0.3048) }
        // Follows a line parallel to the runway, `at` metres right of it.
        let line = |course: f64, off: f64| (turn(f.track, course + (off * 0.06).clamp(-35.0, 35.0)) * 1.2).clamp(-25.0, 25.0);
        match leg {
            0 => { h.throttle = (h.throttle + DT / 3.0).min(1.0); p.yaw = (turn(f.heading, heading - y * 1.5) * 0.08 + f.spin.y * 0.8).clamp(-1.0, 1.0); p.roll = (-f.roll * 0.03).clamp(-1.0, 1.0); worst = worst.max(y.abs()); if f.ias_kt > vr { h.nose(&f, &mut p, 8.0 + slope(x).atan().to_degrees()) } else { p.pitch = 0.02 } if !f.on_ground && f.agl_ft > 8.0 { lift = x - start; leg = 1; println!("lifted off after {lift:.0} m, at most {worst:.1} m off the centre line") } }
            1 => { h.throttle = 1.0; let w = (h.pitch + (f.ias_kt - vy) * 0.25).clamp(2.0, 13.0); h.pitch = (h.pitch + (f.ias_kt - vy) * 0.03 * DT).clamp(3.0, 11.0); h.nose(&f, &mut p, w); Hands::wings(&f, &mut p, line(heading, -y)); if how == "off" && f.agl_ft > 500.0 { println!("GOOD: 500 ft above the ground after {t:.0} s, {x:.0} m from the start of the runway"); return } if above > 200.0 { plane.command(Command::Flaps(-9)); leg = 2 } }
            2 => { h.throttle = 1.0; let w = (h.pitch + (f.ias_kt - vy) * 0.25).clamp(1.0, 12.0); h.pitch = (h.pitch + (f.ias_kt - vy) * 0.03 * DT).clamp(2.0, 10.0); h.nose(&f, &mut p, w); Hands::wings(&f, &mut p, (turn(f.track, heading + 90.0 * side) * 1.2).clamp(-20.0, 20.0)); if y * side > 1100.0 { leg = 3 } }
            3 => { h.rate(&f, &mut p, ((305.0 - above) * 12.0).clamp(-500.0, 500.0)); h.power(&f, vd); Hands::wings(&f, &mut p, line(heading + 180.0, y - side * 1500.0)); if x < shift - 1900.0 { plane.command(Command::Flaps(1)); leg = 4 } }
            4 => { h.rate(&f, &mut p, ((250.0 - above) * 8.0).clamp(-450.0, 300.0)); h.power(&f, vapp + 12.0); Hands::wings(&f, &mut p, (turn(f.track, heading - 90.0 * side) * 1.2).clamp(-25.0, 25.0)); if y * side < 620.0 { plane.command(Command::Flaps(down as i32 - 1)); leg = 5 } }
            5 => {
                // A straight path to a point just past the threshold.
                let to_go = shift + aim - x; let path = to_go * glide + ground(shift + aim) - field; let sink = -f.gs_kt * 101.27 * glide;
                let mut want = sink + ((path - above) * 3.281 * 12.0).clamp(-500.0, 400.0); if want > -50.0 && high { want = -50.0 }
                h.rate(&f, &mut p, want); h.power(&f, vapp); Hands::wings(&f, &mut p, (turn(f.track, heading - (y * 0.10).clamp(-40.0, 40.0)) * 1.5).clamp(-25.0, 25.0)); high = path < above; let over = (above + field - ground(x)) * 3.281; if f.agl_ft < 22.0 || (x > -60.0 && f.gs_kt * 101.27 * slope(x) - f.vs_fpm > 80.0 + over * 13.0 && climb > 0.03) { leg = 6 }
            }
            6 => { h.throttle = (h.throttle - DT / 2.0).max(0.0); let over = (f.agl_ft).max(0.0); if climb > 0.03 && over > 14.0 { h.throttle = (h.throttle + DT * 0.5).min(0.7) } let want = f.gs_kt * 101.27 * slope(x + 20.0) - (80.0 + over * if climb > 0.03 { 13.0 } else { 22.0 }); if climb > 0.03 { let off = want - f.vs_fpm; h.pitch = (h.pitch + (off * 0.012).clamp(-3.0, 6.0) * DT).clamp(-12.0, 16.0); let nose = (h.pitch + (off * 0.004).clamp(-3.0, 5.0)).min(16.0); h.nose(&f, &mut p, nose) } else { h.rate(&f, &mut p, want) } Hands::wings(&f, &mut p, (turn(f.track, heading - y * 0.3) * 1.0).clamp(-6.0, 6.0)); p.yaw = (turn(f.heading, f.track) * 0.05).clamp(-0.4, 0.4); if f.on_ground { touch = Some((x, y, f.vs_fpm - f.gs_kt * 101.27 * slope(x), f.ias_kt, f.pitch)); leg = 7; h.throttle = 0.0; worst = 0.0 } }
            _ => { if !f.on_ground && f.agl_ft > 1.5 && bounces == 0 { bounces = 1 } let lean = slope(x).atan().to_degrees(); if f.gs_kt > 35.0 { h.nose(&f, &mut p, lean + if f.on_ground { 1.0 } else { 4.0 }) } else { p.pitch = (p.pitch - DT * 0.3).max(0.0) } p.roll = (-f.roll * 0.03).clamp(-1.0, 1.0); p.yaw = (turn(f.heading, heading - y * 1.5) * 0.08 + f.spin.y * 0.8).clamp(-1.0, 1.0); worst = worst.max(y.abs()); if f.gs_kt < 45.0 { p.brake_left = 0.5; p.brake_right = 0.5 } if f.gs_kt < 1.0 {
                let (tx, ty, vs, kt, pitch) = touch.unwrap(); let ok = rw.contains(f.lat, f.lon) && tx > shift && vs > -400.0 && worst < rw.width_m / 2.0;
                println!("touched down {:.0} m past the threshold, {ty:.1} m off centre, {vs:.0} ft/min, {kt:.0} kt, nose {pitch:.1} up{}", tx - shift, if bounces > 0 { ", bounced" } else { "" });
                println!("stopped {:.0} m later, at most {worst:.1} m off centre. {t:.0} s in all, never closer than {low:.0} m to the hills.\n{}", x - tx, if ok { "GOOD" } else { "POOR" }); std::process::exit(!ok as i32) } }
        }
        // The aircraft only takes a control that moved, so hands held still tremble a little.
        let d = if ((t * 60.0).round() as u64).is_multiple_of(2) { 2e-4 } else { -2e-4 }; for c in [&mut p.pitch, &mut p.roll, &mut p.yaw] { *c += d }
        p.throttle = Some(h.throttle); plane.update(&p, &air, &Clock::default(), DT); t += DT;
    }
    println!("still flying after 15 minutes, leg {leg}"); std::process::exit(1)
}
