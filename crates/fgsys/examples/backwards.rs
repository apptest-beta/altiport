//! Whether an airliner can roll back from its stand with reverse thrust.   node scripts/q.mjs run fgsys backwards
use sim::{Air, Clock, Command, Pilot, Placement};
struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }
fn main() {
    let m = sim::aircraft("a320"); let mut a = fgsys::Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(); a.place(&Placement { lat: 46.238, lon: 6.109, alt_m: 430.0, heading: 44.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.4 }).unwrap();
    let step = |a: &mut fgsys::Aircraft, s: f64| for _ in 0..(s * 60.0) as usize { a.update(&Pilot { inside: true, ..Default::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0) }; step(&mut a, 1.0); if a.flight().parking_brake { a.command(Command::ParkingBrake) } let from = a.flight().pos; step(&mut a, 1.0);
    for t in 0..80 { a.command(Command::Throttle(-0.02)); step(&mut a, if t < 1 { 0.3 } else { 0.05 }) } 
    for i in 1..=8 { step(&mut a, 5.0); let f = a.flight(); let back = -(f.pos - from).dot(f.rot * glam::DVec3::NEG_Z); println!("{} s: {} levers {:.2}, {back:.1} m back, {:.1} kt, brake {}", i * 5, f.notch, a.lever(0), f.gs_kt, f.parking_brake) }
}
