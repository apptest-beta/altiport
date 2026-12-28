//! Watches the airliner's autopilot from second to second.   node scripts/q.mjs run fgsys ap <climb|air> "seconds: script" …
use sim::{Air, Autopilot, Clock, Command, Pilot, Placement};
struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); let m = sim::aircraft("a320"); let mut a = fgsys::Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&Placement { lat: 46.238, lon: 6.109, alt_m: 1930.0, heading: 44.0, airspeed_kt: 250.0, on_ground: false, engines_running: true, fuel: 0.4 }).unwrap();
    let go = |a: &mut fgsys::Aircraft, pitch: f64, s: f64| for _ in 0..(s * 60.0) as usize { a.update(&Pilot { inside: true, pitch, ..Default::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0) };
    go(&mut a, 0.0, 2.0); if args[0] == "climb" { a.command(Command::ThrottleClimb) } go(&mut a, 0.0, 1.0); a.command(Command::Autopilot(Autopilot::Toggle));
    let mut now = 0.0; for s in args[1..].iter().map(|s| s.split_once(':').unwrap()) { let until: f64 = s.0.parse().unwrap(); while now < until { go(&mut a, 0.0, 5.0); now += 5.0;
        a.vm.eval("fmgc", "setprop('/test/fma', Modes.PFD.FMA.athrMode ~ '|' ~ Modes.PFD.FMA.throttleMode ~ '|' ~ Modes.PFD.FMA.pitchMode ~ '|' ~ Modes.PFD.FMA.rollMode);").unwrap(); let p = |p: &str| a.props.node(p).str(); let f = a.flight();
        println!("{now:4} s {:.0} deg {:.0} ft {:+.0} fpm {:.0} kt N1 {:.0} {} [{}] athr {} ap {} | input kts {} hdg {} alt {} vert {} | internal alt {} | limit {}", f.heading, f.alt_ft, f.vs_fpm, f.ias_kt, f.engines[0].n1, f.thrust_word(), p("/test/fma"), f.autothrust, f.autopilot, p("/it-autoflight/input/kts"), p("/it-autoflight/input/hdg"), p("/it-autoflight/input/alt"), p("/it-autoflight/input/vert"), p("/it-autoflight/internal/alt"), p("/systems/fadec/limit/active-mode")) }
        println!("     > {}", s.1); if let Err(e) = a.vm.eval("fcu", s.1) { println!("{e}") } } println!("{:?}", a.notices());
}
