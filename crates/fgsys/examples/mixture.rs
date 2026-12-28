//! Power against mixture at a few heights, held level at full throttle: `node scripts/q.mjs run fgsys mixture 600` (metres; one height at a time)
use fgsys::Aircraft;
use sim::{Air, Clock, Pilot, Placement};
struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (0.0, [0.0, 0.0, 1.0]) } }
fn main() {
    let m = sim::aircraft("c172p");
    let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    for alt_m in std::env::args().skip(1).filter_map(|a| a.parse::<f64>().ok()) {
        a.place(&Placement { lat: 45.9, lon: 6.78, alt_m, heading: 140.0, airspeed_kt: 90.0, on_ground: false, engines_running: true, fuel: 0.6 }).unwrap();
        let auto = a.flight().mixture;
        for mix in [1.0, 0.92, 0.85, 0.78, 0.7, 0.62, 0.55, 0.45] {
            a.props.node("/controls/engines/engine[0]/throttle").set(1.0); a.props.node("/controls/engines/current-engine/throttle").set(1.0); a.props.node("/controls/engines/current-engine/mixture").set(mix);
            for _ in 0..180 { a.update(&Pilot { inside: true, ..Default::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0) }
            let f = a.flight(); println!("{alt_m} m, mixture {mix:.2} (set by the aircraft {auto:.2}): {:.0} rpm, {:.0} hp, {:.0} l/h, {:.0} kt, throttle {:.2}", f.engines[0].rpm, f.engines[0].power, f.engines[0].fuel_lph, f.ias_kt, f.throttle);
        }
    }
}
