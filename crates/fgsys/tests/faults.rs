//! Things break, are felt, and can be repaired.
use fgsys::Aircraft; use sim::{Air, Clock, Command, Fault, Pilot, Placement};
struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (0.0, [0.0, 0.0, 1.0]) } }
fn up(id: &str, kt: f64) -> Aircraft { let m = sim::aircraft(id); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(); a.place(&Placement { lat: 45.5, lon: 6.5, alt_m: 2_000.0, heading: 0.0, airspeed_kt: kt, on_ground: false, engines_running: true, fuel: 0.5 }).unwrap(); a.command(Command::ThrottleTo(0.75)); a }
fn go(a: &mut Aircraft, s: f64) { for _ in 0..(s * 30.0) as u32 { a.update(&Pilot::default(), &Air::default(), &Clock::default(), 1.0 / 30.0) } }
fn says(a: &Aircraft, w: &str) { let f = a.flight(); println!("{w}: {:?}, engines {:?}, fuel {:.0} l, roll {:.0}, {:.0} kt, {:?}", f.engines.iter().map(|e| e.running).collect::<Vec<_>>(), f.engines.iter().map(|e| (e.rpm.round(), (e.power * 100.0).round() / 100.0)).collect::<Vec<_>>(), f.fuel_l, f.roll, f.ias_kt, f.faults) }
#[test] fn the_cessna_breaks_and_is_mended() {
    let mut a = up("c172p", 100.0); go(&mut a, 3.0); says(&a, "before"); assert!(a.flight().engines[0].running); let power = a.flight().engines[0].power;
    a.command(Command::Fail(Fault::Birds)); go(&mut a, 4.0); says(&a, "birds"); let hit = a.flight().engines[0].power; assert!(a.flight().engines[0].running && hit < power * 0.85 && hit > 0.05);
    a.command(Command::Fail(Fault::Engine)); a.command(Command::Fail(Fault::Gear)); go(&mut a, 4.0); says(&a, "engine"); assert!(!a.flight().engines[0].running); assert_eq!(a.flight().faults, [Fault::Birds, Fault::Engine], "its wheels are fixed");
    a.command(Command::Fail(Fault::Leak)); let had = a.flight().fuel_l; go(&mut a, 6.0); says(&a, "leak"); assert!(a.flight().fuel_l < had - 0.3);
    a.command(Command::Repair); go(&mut a, 8.0); says(&a, "mended"); assert!(a.flight().engines[0].running && a.flight().faults.is_empty()); let f = a.flight().fuel_l; go(&mut a, 3.0); assert!(a.flight().fuel_l > f - 0.2);
}
#[test] fn the_airliner_loses_an_engine_and_its_current() {
    let mut a = up("a320", 250.0); go(&mut a, 2.0); says(&a, "before"); a.command(Command::Fail(Fault::Fire)); a.command(Command::Fail(Fault::Electrics)); a.command(Command::Fail(Fault::Gear)); go(&mut a, 12.0); says(&a, "after"); let e = &a.flight().engines; assert!(e[0].running && !e[1].running && e[1].rpm < e[0].rpm * 0.7); assert_eq!(a.props.node("/systems/failures/electrical/idg-1").get(), 1.0);
    let ac = a.props.node("/systems/electrical/bus/ac-1").get(); println!("ac 1: {ac}, warning light {}", a.props.node("/systems/fire/engine2/warning-active").get()); a.command(Command::Repair); go(&mut a, 6.0); says(&a, "mended"); assert!(a.flight().faults.is_empty()); assert!(a.flight().engines.iter().take(2).all(|e| e.running), "a repair must not stop an engine"); assert_eq!(a.props.node("/systems/failures/electrical/idg-1").get(), 0.0);
}
/// The crew is told of a fire, with the list of what to do, and a repair leaves nothing behind.
#[test] fn a_fire_is_announced_and_put_out() {
    let mut a = up("a320", 250.0); go(&mut a, 2.0); let g = |a: &Aircraft, p: &str| a.props.node(p).get(); let lines = |a: &Aircraft| (1..=8).map(|i| a.props.node(&format!("/ECAM/msg/line{i}")).str()).collect::<Vec<_>>(); assert_eq!(g(&a, "/ECAM/warning-phase"), 6.0, "it flies, and knows it");
    a.command(Command::Fail(Fault::Fire)); go(&mut a, 14.0); println!("{:?}", lines(&a)); assert_eq!(g(&a, "/ECAM/warnings/master-warning-light"), 1.0); assert!(lines(&a).iter().any(|l| l.contains("ENG 2 FIRE")));
    a.command(Command::Repair); go(&mut a, 45.0); says(&a, "mended"); println!("{:?}", lines(&a)); let e = &a.flight().engines; assert!(e[0].running && e[1].running && e[1].rpm > e[0].rpm * 0.9); assert_eq!(g(&a, "/ECAM/warnings/master-warning-light"), 0.0); assert!(!lines(&a).iter().any(|l| l.contains("FIRE") || l.contains("FAULT") || l.contains("FAIL")), "{:?}", lines(&a));
}
