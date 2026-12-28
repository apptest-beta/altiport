//! Loads the A320 and tells what our systems make of it.      node scripts/q.mjs run fgsys a320 [seconds] [property ...]
use fdm::Ground;
use fgsys::Aircraft;
use sim::{Air, Clock, Pilot, Placement};

struct Flat;
impl Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }

fn main() {
    let mut args = std::env::args().skip(1); let seconds: f64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(5.0); let watch: Vec<String> = args.collect();
    let m = sim::aircraft("a320"); let from = std::time::Instant::now();
    let mut a = match Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)) { Ok(a) => a, Err(e) => { println!("cannot load: {e:#}"); return } };
    println!("loaded in {:.1} s", from.elapsed().as_secs_f64());
    if let Err(e) = a.place(&Placement { lat: 46.238, lon: 6.109, alt_m: 430.0, heading: 44.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.4 }) { println!("cannot place: {e:#}") }
    println!("placed after {:.1} s", from.elapsed().as_secs_f64());
    let p = Pilot { inside: true, ..Default::default() }; let from = std::time::Instant::now();
    let half = (seconds * 30.0) as usize; let mut worst = vec![]; for i in 0..half * 2 { if i == half { *a.vm.costs.borrow_mut() = Some(Default::default()) } let t = std::time::Instant::now(); a.update(&p, &Air::default(), &Clock::default(), 1.0 / 60.0); worst.push(t.elapsed().as_secs_f64() * 1e3) }
    let mut late = worst[..half].to_vec(); late.sort_by(f64::total_cmp); println!("flown: middle frame {:.2} ms, slowest of twenty {:.2} ms, worst {:.2} ms", late[half / 2], late[half * 19 / 20], late[half - 1]);
    if let Some(c) = a.vm.costs.borrow_mut().take() { let mut c: Vec<_> = c.into_iter().collect(); c.sort_by(|a, b| b.1.0.total_cmp(&a.1.0)); println!("  # scripts {:.2} ms a frame", c.iter().map(|c| c.1.0).sum::<f64>() * 1e3 / half as f64); for ((f, l), (s, n)) in c.iter().take(28) { println!("  # {:.3} ms, {:.1} calls a frame  {f}:{l}", s * 1e3 / half as f64, *n as f64 / half as f64) } }
    println!("{seconds} s flown in {:.2} s", from.elapsed().as_secs_f64());
    if std::env::var_os("FLY").is_some() {
        use sim::Command::*; a.vm.budget.set(0.003); for c in [Flaps(1), Flaps(1), ParkingBrake, ThrottleTo(1.0)] { a.command(c) } let mut p = Pilot { inside: true, ..Default::default() }; let mut slow = vec![];
        let air = std::env::var("FLY").is_ok_and(|v| v == "air"); for i in 0..if air { 60 } else { 60 * 80 } {
            let f = a.flight().clone(); let t = i as f64 / 60.0; let want = if f.ias_kt < 140.0 && f.on_ground { 0.0 } else if f.agl_ft < 1500.0 { 15.0 } else { 10.0 }; p.pitch = if want == 0.0 { 0.0 } else { ((want - f.pitch) * 0.06 - f.spin.x * 0.6).clamp(-0.6, 0.6) }; p.roll = (-f.roll * 0.02).clamp(-0.3, 0.3); p.yaw = if f.on_ground { ((44.0 - f.heading) * 0.05).clamp(-0.4, 0.4) } else { 0.0 };
            if i % 300 == 0 { println!("  # {t:3.0} s: {:.0} kt, {:.0} ft, {:+.0} fpm, pitch {:.1}, roll {:.1}, heading {:.0}, n1 {:.0} {:.0}, flaps {:.2}, gear {:.0}, {:.2} g, stick {:.2}, parked {}", f.ias_kt, f.agl_ft, f.vs_fpm, f.pitch, f.roll, f.heading, f.engines[0].n1, f.engines[1].n1, f.flaps, f.gear, f.g.y, p.pitch, a.props.node("/controls/gear/brake-parking").get()) }
            if f.agl_ft > 300.0 && f.gear > 0.9 && i % 60 == 0 { a.command(Gear) } if f.ias_kt > 210.0 && i % 120 == 0 { a.command(Flaps(-1)) }
            let t = std::time::Instant::now(); a.update(&p, &Air::default(), &Clock::default(), 1.0 / 60.0); slow.push(t.elapsed().as_secs_f64() * 1e3);
        }
        // Then the autopilot with thrust left to the computer, speed brakes, and a rejected take-off with reverse.
        use sim::Autopilot as Ap; let mut watch = |a: &mut Aircraft, p: &Pilot, what: &str, s: usize| { for i in 0..s * 60 { a.update(p, &Air::default(), &Clock::default(), 1.0 / 60.0); if i % 600 == 599 { let f = a.flight(); println!("  # {what} {:2} s: {:.0} kt, {:.0} ft, {:+.0} fpm, pitch {:.1}, roll {:.1}, heading {:.0}, n1 {:.0}, ap {}, spoilers {:.2}, reverse {:.2}", i / 60 + 1, f.ias_kt, f.agl_ft, f.vs_fpm, f.pitch, f.roll, f.heading, f.engines[0].n1, a.props.node("/it-autoflight/output/ap1").get(), a.props.node("/systems/fcs/spoiler-l3/final-deg").get(), a.props.node("/engines/engine[0]/reverser-pos-norm").get()) } } }; let hands = Pilot { inside: true, ..Default::default() };
        let start = Placement { lat: 46.238, lon: 6.109, alt_m: 430.0, heading: 44.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.4 };
        if !air { a.command(Autopilot(Ap::Toggle)); watch(&mut a, &hands, "autopilot", 30); a.command(ThrottleTo(0.63)); a.command(Autopilot(Ap::Heading)); watch(&mut a, &hands, "heading", 30); a.command(Autopilot(Ap::Altitude)); watch(&mut a, &hands, "altitude", 30); a.command(SpeedBrake); watch(&mut a, &hands, "brakes out", 20);
        a.place(&start).unwrap(); a.command(ParkingBrake); a.command(ThrottleTo(1.0)); watch(&mut a, &hands, "rolling", 30); a.command(ThrottleTo(0.0)); watch(&mut a, &hands, "idle", 10); for _ in 0..12 { a.command(Throttle(-0.1)); for _ in 0..20 { a.update(&hands, &Air::default(), &Clock::default(), 1.0 / 60.0); } } watch(&mut a, &hands, "reverse", 20); }
        for (what, kt, up) in [("cruise", 250.0, 1500.0), ("final", 158.0, 300.0)] { let from = std::time::Instant::now(); a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(); a.vm.budget.set(0.003); a.place(&Placement { airspeed_kt: kt, on_ground: false, alt_m: 430.0 + up, ..start }).unwrap(); println!("  # {what}: placed in {:.1} s, throttle {:.2}, flaps {:.2}, gear {:.2}, armed {}", from.elapsed().as_secs_f64(), a.flight().throttle, a.flight().flaps, a.flight().gear, a.props.node("/controls/flight/speedbrake-arm").get()); watch(&mut a, &hands, what, 20); }
        a.command(Gear); watch(&mut a, &hands, "gear up", 20);
        slow.sort_by(f64::total_cmp); println!("flown: middle frame {:.2} ms, slowest of twenty {:.2} ms, worst {:.2} ms", slow[slow.len() / 2], slow[slow.len() * 19 / 20], slow[slow.len() - 1]);
    }
    let mut seen = std::collections::BTreeMap::<String, usize>::new(); for p in a.problems() { *seen.entry(p.to_string()).or_default() += 1 }
    for (p, n) in &seen { println!("  ! {n}x {p}") } for n in a.notices() { println!("  ? {n}") }
    let f = a.flight(); println!("ias {:.0}, agl {:.1} ft, pitch {:.2}, roll {:.2}, engines {:?}", f.ias_kt, f.agl_ft, f.pitch, f.roll, f.engines.iter().map(|e| (e.running, e.n1)).collect::<Vec<_>>());
    let out = sim::root().join("target/canvas/live"); let _ = std::fs::remove_dir_all(&out); let _ = std::fs::create_dir_all(&out); let mut seen = std::collections::BTreeSet::new();
    for c in a.vm.screens.borrow().iter() {
        let name = c.places.borrow().first().cloned().unwrap_or("none".into()); if !seen.insert(name.clone()) { continue } let l = c.list(1.0); let (w, h) = c.size(); let t = std::time::Instant::now(); let px = canvas::Painter::default().paint(&l).to_vec();
        println!("  # {name} {w}x{h}: {} shapes, {:.0} ms", l.items.len(), t.elapsed().as_secs_f64() * 1e3); let flat: Vec<u8> = px.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect(); image::save_buffer(out.join(format!("{name}.png")), &flat, w, h, image::ColorType::Rgba8).unwrap();
    }
    for w in watch { println!("{w} = {}", a.props.node(&w).get()) }
}
