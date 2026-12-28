//! An aircraft just put on the runway shows an aircraft at rest.
use fgsys::Aircraft;
struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (460.0, [0.0, 0.0, 1.0]) } }

#[test]
fn climb_needle_rests_on_the_runway() {
    let kind = sim::aircraft("c172p");
    let mut a = Aircraft::load(&sim::root().join(kind.dir), kind.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    let mut worst = 0.0f64;
    for (running, alt) in [(true, 460.0), (false, 460.0)] {
        a.place(&sim::Placement { lat: 45.93, lon: 6.1, alt_m: alt, heading: 220.0, airspeed_kt: 0.0, on_ground: true, engines_running: running, fuel: 0.6 }).unwrap();
        let read = |a: &Aircraft| a.props.get("/instrumentation/vertical-speed-indicator/indicated-speed-fpm");
        print!("running {running}: at once {:.0}", read(&a)); worst = worst.max(read(&a).abs());
        for s in 1..=10 {
            for _ in 0..60 { a.update(&sim::Pilot::default(), &sim::Air::default(), &sim::Clock::default(), 1.0 / 60.0) }
            print!(", {s} s {:.0} (static {:.4} true climb {:.1})", read(&a), a.props.get("/systems/static/pressure-inhg"), a.flight().vs_fpm); worst = worst.max(read(&a).abs());
        }
        println!();
    }
    assert!(worst < 40.0, "the needle showed {worst:.0} ft/min");
}

/// The weather of the place comes with the first moment of flight, after the needles were set.
#[test]
fn new_weather_does_not_shake_the_needles() {
    let kind = sim::aircraft("c172p");
    let mut a = Aircraft::load(&sim::root().join(kind.dir), kind.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&sim::Placement { lat: 45.93, lon: 6.1, alt_m: 460.0, heading: 220.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.6 }).unwrap();
    let air = sim::Air { qnh_hpa: 1024.0, sea_level_c: 4.0, ..Default::default() };
    let (mut worst, mut height) = (0.0f64, 0.0);
    for s in 0..=5 {
        for _ in 0..60 { a.update(&sim::Pilot::default(), &air, &sim::Clock::default(), 1.0 / 60.0); worst = worst.max(a.props.get("/instrumentation/vertical-speed-indicator/indicated-speed-fpm").abs()) }
        height = a.props.get("/instrumentation/altimeter/indicated-altitude-ft");
        println!("{s} s: worst {worst:.0} ft/min, altimeter {height:.0} ft set to {:.2}", a.props.get("/instrumentation/altimeter/setting-inhg"));
    }
    assert!(worst < 60.0, "the climb needle showed {worst:.0} ft/min"); assert!((height - 460.0 / 0.3048).abs() < 90.0, "the altimeter showed {height:.0} ft");
}
