//! Models leave out their own pilot by the name of the view, so the name has to follow the camera.
use fgsys::Aircraft;
use sim::{Air, Clock, Pilot};
struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (0.0, [0.0, 0.0, 1.0]) } }
#[test]
fn the_view_has_a_name() {
    let m = sim::aircraft("c172p");
    let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    let name = a.props.node("/sim/current-view/name");
    for (inside, want) in [(true, "Cockpit View"), (false, "Chase View"), (true, "Cockpit View")] {
        a.update(&Pilot { inside, ..Default::default() }, &Air::default(), &Clock::default(), 0.0);
        assert_eq!(name.str(), want);
    }
}
/// A flight that begins in the air begins with power to spare, also high up, and also when it is not the first one of the session.
#[test]
fn the_engine_runs_when_starting_in_the_air() {
    let m = sim::aircraft("c172p");
    let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    for (alt_m, kt) in [(1_676.0, 100.0), (3_048.0, 80.0), (1_676.0, 90.0)] {
        a.place(&sim::Placement { lat: 45.9, lon: 6.78, alt_m, heading: 140.0, airspeed_kt: kt, on_ground: false, engines_running: true, fuel: 0.6 }).unwrap();
        for _ in 0..300 { a.update(&Pilot { inside: true, ..Default::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0) }
        let f = a.flight(); let said = format!("{alt_m} m: {:.0} rpm, {:.0} hp, throttle {:.2}, mixture {:.2}, {:.0} kt, {:.0} fpm, density altitude {:.0} ft", f.engines[0].rpm, f.engines[0].power, f.throttle, f.mixture, f.ias_kt, f.vs_fpm, a.props.node("/environment/density-altitude-ft").get()); println!("{said}");
        assert!(f.engines[0].rpm > 2_000.0 && f.throttle < 0.85 && (f.mixture - if alt_m > 2_000.0 { 0.62 } else { 0.87 }).abs() < 0.06 && (f.ias_kt - kt).abs() < 4.0 && f.vs_fpm.abs() < 150.0, "{said}");
    }
}
