//! The big jets: each starts its engines, takes off, holds itself, follows a plan and lands by itself.
#[path = "kit/watch.rs"] mod watch;
use fgsys::Aircraft;
use sim::{Air, Autopilot, Clock, Command, Pilot, Placement};
struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }
/// The flight model keeps things that several flights at once would share.
static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); fn alone() -> std::sync::MutexGuard<'static, ()> { watch::watch(); ALONE.lock().unwrap_or_else(|e| e.into_inner()) }
fn new(id: &str, up: f64, kt: f64, running: bool) -> Aircraft {
    let m = sim::aircraft(id); assert_eq!(m.id, id); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&Placement { lat: 46.238, lon: 6.109, alt_m: 430.0 + up, heading: 44.0, airspeed_kt: kt, on_ground: up == 0.0, engines_running: running, fuel: 0.4 }).unwrap(); a
}
fn hold(a: &mut Aircraft, p: Pilot, s: f64) { for _ in 0..(s * 60.0) as usize { a.update(&Pilot { inside: true, ..p }, &Air::default(), &Clock::default(), 1.0 / 60.0) } }

fn cold(id: &str, engines: usize) { let _alone = alone(); let mut a = new(id, 0.0, 0.0, false); hold(&mut a, Pilot::default(), 5.0); assert!(a.flight().engines.iter().take(engines).all(|e| !e.running)); a.command(Command::ReadyToFly); let mut t = 0; while t < 150 && !a.flight().engines.iter().take(engines).all(|e| e.running) { hold(&mut a, Pilot::default(), 1.0); t += 1 } println!("{id}: all {engines} engines after {t} s"); assert!(t > 5 && t < 150); }
fn up(id: &str) { let _alone = alone();
    let mut a = new(id, 0.0, 0.0, true); a.command(Command::ParkingBrake); a.command(Command::Flaps(1)); a.command(Command::Flaps(1)); a.command(Command::ThrottleSet(1.0)); let mut t = 0;
    while a.flight().ias_kt < 150.0 && t < 70 { hold(&mut a, Pilot::default(), 1.0); t += 1 } while a.flight().on_ground && t < 90 { hold(&mut a, Pilot { pitch: 0.5, ..Default::default() }, 1.0); t += 1 } let off = (t, a.flight().ias_kt); hold(&mut a, Pilot::default(), 12.0); let f = a.flight(); println!("{id}: off after {} s at {:.0} kt, then {:.0} ft up at {:+.0} fpm, nose {:.1}", off.0, off.1, f.agl_ft, f.vs_fpm, f.pitch); assert!(off.0 < 75 && f.vs_fpm > 800.0 && f.agl_ft > 200.0 && f.crashed.is_none());
}
fn planned(id: &str) { let _alone = alone();
    let mut a = new(id, 2_000.0, 250.0, true); let (from, east) = ((a.flight().lat, a.flight().lon), geo::offset(46.238, 6.109, 90.0, 30_000.0)); let north = geo::offset(east.0, east.1, 0.0, 40_000.0); let _ = from;
    a.enter("LSGG", "04", "LFLL", 10_000.0, "KLM123", &[("ONE".into(), east.0, east.1), ("TWO".into(), north.0, north.1)]); let p = a.plan().unwrap(); assert_eq!((p.0.as_str(), p.1.as_str(), p.3.len()), ("LSGG", "LFLL", 2));
    a.command(Command::Autopilot(Autopilot::Toggle)); a.command(Command::Autopilot(Autopilot::Navigation)); hold(&mut a, Pilot::default(), 60.0); let f = a.flight(); let to = geo::distance_bearing((f.lat, f.lon), east).1; for q in a.problems() { println!("  ! {q}") } println!("{id}: track {:.0}, the first point bears {to:.0}, next {}", f.track, a.props.node("/autopilot/route-manager/wp[0]/id").str()); assert!(((f.track - to + 540.0).rem_euclid(360.0) - 180.0).abs() < 8.0); assert_eq!(a.props.node("/autopilot/route-manager/wp[0]/id").str(), "ONE");
}
fn tugged(id: &str) { let _alone = alone();
    let mut a = new(id, 0.0, 0.0, true); a.command(Command::ParkingBrake); let from = (a.flight().lat, a.flight().lon); for i in 0..40 { a.tow(Some(sim::Tow { speed: -1.5, steer: if i < 20 { 0.0 } else { 40.0 } })); hold(&mut a, Pilot::default(), 1.0) } let f = a.flight(); let (far, _) = geo::distance_bearing(from, (f.lat, f.lon)); let turned = ((f.heading - 44.0 + 540.0).rem_euclid(360.0) - 180.0).abs(); println!("{id}: pushed {far:.0} m, turned {turned:.0} degrees"); assert!(far > 35.0 && far < 70.0 && turned > 15.0);
    a.tow(None); a.command(Command::ThrottleSet(0.0)); hold(&mut a, Pilot { brake_left: 1.0, brake_right: 1.0, ..Default::default() }, 8.0); assert!(a.flight().gs_kt < 0.5);
}
fn stopped(id: &str) {
    // Reverse thrust alone slows it by a good part of what brakes and air do.
    let _alone = alone(); let mut slowed = vec![]; for reverse in [false, true] { let mut a = new(id, 0.0, 0.0, true); a.command(Command::ParkingBrake); a.command(Command::ThrottleSet(1.0)); let mut t = 0; while a.flight().gs_kt < 100.0 && t < 60 { hold(&mut a, Pilot::default(), 1.0); t += 1 } a.command(Command::ThrottleSet(0.0)); hold(&mut a, Pilot::default(), 6.0); if reverse { a.command(Command::ThrottleSet(-0.58)) } hold(&mut a, Pilot::default(), 4.0); let from = a.flight().gs_kt; hold(&mut a, Pilot::default(), 8.0); slowed.push(from - a.flight().gs_kt) }
    println!("{id}: in 8 s {:.0} kt slower rolling, {:.0} in reverse", slowed[0], slowed[1]); assert!(slowed[1] > slowed[0] + 6.0);
}
#[test] fn the_787_reverses() { stopped("b789") } #[test] fn the_a350_reverses() { stopped("a359") } #[test] fn the_a380_reverses() { stopped("a388") }
#[test] fn wheels_are_up_in_the_air_and_down_on_approach() {
    let _alone = alone(); for id in ["b789", "b78x", "a359", "a388"] { for (kt, out) in [(290.0, 0.0), (160.0, 1.0)] {
        // As the game does it: the aircraft has stood on a runway before it is put into the air.
        let mut a = new(id, 0.0, 0.0, true); hold(&mut a, Pilot::default(), 3.0); let m = sim::aircraft(id); assert_eq!(m.id, id);
        a.place(&Placement { lat: 46.238, lon: 6.109, alt_m: 6_430.0, heading: 44.0, airspeed_kt: kt, on_ground: false, engines_running: true, fuel: 0.5 }).unwrap(); for t in 0..6 { let g = |k: &str| a.props.get(k); println!("  {id} {kt} kt, second {t}: out {:.2} {:.2} {:.2}, lever {}, units {:.2} {:.2}, together {:.2}", g("/gear/gear[0]/position-norm"), g("/gear/gear[1]/position-norm"), g("/gear/gear[2]/position-norm"), g("/controls/gear/gear-down"), g("/fdm/jsbsim/gear/unit[0]/pos-norm"), g("/fdm/jsbsim/gear/unit[1]/pos-norm"), g("/fdm/jsbsim/gear/gear-pos-norm")); hold(&mut a, Pilot::default(), 0.5) }
        for i in 0..3 { let at = a.props.get(&format!("/gear/gear[{i}]/position-norm")); assert!((at - out).abs() < 0.02, "{id} at {kt} kt: wheel {i} is {at} out") }
        if id.starts_with("b78") { assert_eq!(a.props.get("/instrumentation/ndfull/active"), 1.0, "{id}: the wide map sleeps") }
    } }
}
#[test] fn the_787_starts_cold() { cold("b789", 2) } #[test] fn the_a350_starts_cold() { cold("a359", 2) } #[test] fn the_a380_starts_cold() { cold("a388", 4) }
#[test] fn the_787_9_takes_off() { up("b789") } #[test] fn the_787_10_takes_off() { up("b78x") } #[test] fn the_a350_takes_off() { up("a359") } #[test] fn the_a380_takes_off() { up("a388") }
#[test] fn the_787_follows_a_plan() { planned("b789") } #[test] fn the_a350_follows_a_plan() { planned("a359") } #[test] fn the_a380_follows_a_plan() { planned("a388") }
#[test] fn the_787_is_pushed_back() { tugged("b789") } #[test] fn the_a350_is_pushed_back() { tugged("a359") } #[test] fn the_a380_is_pushed_back() { tugged("a388") }
/// What the menu offers can be painted on.
#[test] fn every_paint_is_there() { let _alone = alone(); for m in sim::AIRCRAFT { let a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(); let have = a.liveries(); for p in m.paints { assert!(have.iter().any(|h| h == p.0), "{}: no {} among {have:?}", m.name, p.0) } } }
