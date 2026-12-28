//! Whoever started the engine in the dark has also lit the instruments.
use fgsys::Aircraft;
struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (460.0, [0.0, 0.0, 1.0]) } }

/// The panel lamps and navigation lights a moment after the start: how many are on, and how many there are.
fn lamps(kind: &str, sun_height: f64, running: bool) -> (usize, usize) {
    let kind = sim::aircraft(kind);
    let mut a = Aircraft::load(&sim::root().join(kind.dir), kind.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&sim::Placement { lat: 45.93, lon: 6.1, alt_m: 460.0, heading: 220.0, airspeed_kt: 0.0, on_ground: true, engines_running: running, fuel: 0.6 }).unwrap();
    let air = sim::Air { sun_height, ..Default::default() };
    for _ in 0..60 { a.update(&sim::Pilot::default(), &air, &sim::Clock::default(), 1.0 / 60.0) }
    let all: Vec<_> = [fgsys::switches::Act::Panel, fgsys::switches::Act::Navigation].iter().flat_map(|act| fgsys::switches::paths(kind.set, act)).collect();
    (all.iter().filter(|p| a.props.get(p) > 0.0 || a.props.node(p).bool()).count(), all.len())
}
#[test] fn cessna_lamps() { let (on, all) = lamps("c172p", -25.0, true); assert_eq!(on, all); assert_eq!(lamps("c172p", -25.0, false).0, 0) }
#[test] fn robin_lamps() { let (on, all) = lamps("dr400", -25.0, true); assert_eq!(on, all) }
#[test] fn otter_lamps() { let (on, all) = lamps("dhc6", -25.0, true); assert_eq!(on, all) }

/// The Robin's own script holds the starter for seven seconds, which nobody does with an engine that turns already.
#[test]
fn robin_flies_with_the_starter_released() {
    let kind = sim::aircraft("dr400");
    let mut a = Aircraft::load(&sim::root().join(kind.dir), kind.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&sim::Placement { lat: 45.93, lon: 6.1, alt_m: 1700.0, heading: 160.0, airspeed_kt: 100.0, on_ground: false, engines_running: true, fuel: 0.6 }).unwrap();
    for s in 0..10 {
        for _ in 0..60 { a.update(&sim::Pilot::default(), &sim::Air::default(), &sim::Clock::default(), 1.0 / 60.0) }
        if s > 0 { assert!(a.props.get("/systems/electrical/outputs/starter") < 1.0, "starter still in after {s} s") }
        assert!(a.flight().engines[0].running, "engine stopped after {s} s");
    }
}
