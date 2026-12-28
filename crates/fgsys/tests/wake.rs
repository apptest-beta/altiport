//! Air that turns takes the aircraft with it, and lets go of it again.
use fgsys::Aircraft;
use sim::{Air, Clock, Pilot, Placement};
struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (200.0, [0.0, 0.0, 1.0]) } }
#[test] fn a_wake_rolls_a_small_aircraft() {
    let roll = |turn: f64| { let m = sim::aircraft("c172p"); let mut p = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
        p.place(&Placement { lat: 45.73, lon: 5.08, alt_m: 900.0, heading: 175.0, airspeed_kt: 95.0, on_ground: false, engines_running: true, fuel: 0.6 }).unwrap();
        let pilot = Pilot { throttle: Some(0.7), ..Default::default() }; let mut out = vec![];
        for (air, frames) in [(0.0, 60), (turn, 90), (0.0, 60)] { let air = Air { roll: air, ..Default::default() }; for _ in 0..frames { p.update(&pilot, &air, &Clock::default(), 1.0 / 60.0) } out.push(p.flight().roll) } println!("turning air {turn}: bank {out:.1?}"); out };
    let (none, right, left) = (roll(0.0), roll(0.8), roll(-0.8));
    assert!(none[1].abs() < 8.0 && right[1] - none[1] > 20.0 && none[1] - left[1] > 20.0, "{none:?} {right:?} {left:?}");
    assert!((right[2] - right[1]).abs() < 25.0, "it goes on turning by itself: {right:?}");
}
