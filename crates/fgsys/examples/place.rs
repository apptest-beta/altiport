//! Sets the airliner into the air as a film scene does: lat lon feet heading knots fuel ground-m.
use sim::{Air, Clock, Pilot, Placement};
struct Flat(f64); impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (self.0, [0.0, 0.0, 1.0]) } }
fn main() {
    let v: Vec<f64> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect(); let m = sim::aircraft("a320");
    let mut a = fgsys::Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat(v[6]))).unwrap();
    a.place(&Placement { lat: v[0], lon: v[1], alt_m: v[2] * 0.3048, heading: v[3], airspeed_kt: v[4], on_ground: false, engines_running: true, fuel: v[5] }).unwrap();
    for s in 0..4 { let f = a.flight(); println!("after {s} s: {:.0} kt, {:+.0} fpm, pitch {:.1}", f.ias_kt, f.vs_fpm, f.pitch); for _ in 0..60 { a.update(&Pilot { inside: true, ..Default::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0) } }
}
