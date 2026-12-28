//! What counts as hitting the ground depends on the ground: mountain strips fall away, and mountainsides rise.
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Pilot, Placement};
/// Rises (or falls) towards the north by this much for each metre, from 1,000 m at 45.7 degrees.
struct Slope(f64);
impl fdm::Ground for Slope { fn sample(&self, lat: f64, _: f64) -> (f64, [f64; 3]) { let l = (1.0 + self.0 * self.0).sqrt(); (1000.0 + (lat - 45.7) * 111_130.0 * self.0, [0.0, -self.0 / l, 1.0 / l]) } }
fn put(slope: f64, at: Placement) -> Aircraft { let k = sim::aircraft("c172p"); let mut a = Aircraft::load(&sim::root().join(k.dir), k.set, &sim::fgdata(), Box::new(Slope(slope))).unwrap(); a.place(&at).unwrap(); a }
const NORTH: Placement = Placement { lat: 45.7, lon: 6.5, alt_m: 1000.0, heading: 0.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.6 };

#[test]
fn rolling_fast_down_a_steep_strip_is_no_wreck() {
    let mut a = put(-0.186, NORTH); a.command(Command::ParkingBrake);
    let mut p = Pilot { inside: true, throttle: Some(1.0), ..Default::default() }; let (mut fastest, mut rolled) = (0.0f64, false);
    for i in 0..60 * 40 {
        // Hands and feet keep it straight and the wheels down.
        let f = a.flight().clone(); let want = -10.5 - f.pitch; p.pitch = (want * 0.05 - f.spin.x * 0.35).clamp(-1.0, 1.0) + if i % 2 == 0 { 2e-4 } else { -2e-4 };
        let off = if f.heading > 180.0 { 360.0 - f.heading } else { -f.heading }; p.yaw = (off * 0.08 + f.spin.y * 0.8).clamp(-1.0, 1.0); p.roll = (-f.roll * 0.03).clamp(-1.0, 1.0);
        a.update(&p, &Air::default(), &Clock::default(), 1.0 / 60.0);
        let f = a.flight(); assert!(f.crashed.is_none(), "{:?} at {:.0} kt after {:.1} s, sinking {:.1} ft/s", f.crashed, f.gs_kt, i as f64 / 60.0, f.vs_fpm / -60.0);
        if f.on_ground { fastest = fastest.max(f.gs_kt); rolled = true }
        if fastest > 90.0 { break }
    }
    println!("rolled up to {fastest:.0} kt"); assert!(rolled && fastest > 85.0, "only {fastest:.0} kt");
}
#[test]
fn flying_level_into_a_mountainside_is_a_wreck() {
    // The slope begins 300 m ahead of an aircraft 150 m above the ground below it.
    let mut a = put(0.7, Placement { alt_m: 1000.0 + 150.0, airspeed_kt: 100.0, on_ground: false, ..NORTH });
    for i in 0..60 * 20 { a.update(&Pilot { inside: true, ..Default::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0); if let Some(why) = &a.flight().crashed { println!("{why} after {:.1} s", i as f64 / 60.0); return } }
    panic!("flew through the mountain, {:.0} ft above it", a.flight().agl_ft);
}
