//! Loads any jet by folder and settings file and tells what our systems make of it.      node scripts/q.mjs run fgsys jet <dir> <set> [stand|fly|air] [property ...]
use fdm::Ground;
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Pilot, Placement};

struct Flat;
impl Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }

fn main() {
    let mut args = std::env::args().skip(1); let (dir, set) = (args.next().expect("folder"), args.next().expect("settings file")); let what = args.next().unwrap_or("stand".into()); let watch: Vec<String> = args.collect();
    let from = std::time::Instant::now(); let mut a = match Aircraft::load(&sim::root().join("assets-src/aircraft").join(dir), &set, &sim::fgdata(), Box::new(Flat)) { Ok(a) => a, Err(e) => { println!("cannot load: {e}"); return } };
    println!("loaded in {:.1} s", from.elapsed().as_secs_f64());
    let air = matches!(what.as_str(), "air" | "auto" | "hand" | "land" | "screens"); let at = Placement { lat: 46.238, lon: 6.109, alt_m: if air { 1930.0 } else { 430.0 }, heading: 44.0, airspeed_kt: if air { 250.0 } else { 0.0 }, on_ground: !air, engines_running: true, fuel: 0.4 };
    if let Err(e) = a.place(&at) { println!("cannot place: {e}") } println!("placed after {:.1} s", from.elapsed().as_secs_f64());
    let mut costs = vec![]; let mut run = |a: &mut Aircraft, p: &Pilot, s: f64| for _ in 0..(s * 60.0) as usize { let t = std::time::Instant::now(); a.update(p, &Air::default(), &Clock::default(), 1.0 / 60.0); costs.push(t.elapsed().as_secs_f64() * 1e3) };
    let say = |a: &Aircraft, t: usize| { let f = a.flight(); println!("  # {t:3} s: {:.0} kt, {:.0} ft up, {:+.0} fpm, pitch {:.1}, alpha {:.1}, roll {:.1}, heading {:.0}, n1 {}, lever {:.2}, flaps {:.2}, gear {:.0}, ground {}, crashed {:?} {}", f.ias_kt, f.agl_ft, f.vs_fpm, f.pitch, f.alpha, f.roll, f.heading, f.engines.iter().map(|e| format!("{:.0}{}", e.n1, if e.running { "" } else { "-" })).collect::<Vec<_>>().join(" "), a.lever(0), f.flaps, f.gear, f.on_ground, f.crashed, watch.iter().map(|w| format!("{w}={}", a.props.node(w).str())).collect::<Vec<_>>().join(" ")) };
    let mut hands = Pilot { inside: true, ..Default::default() }; say(&a, 0);
    if what == "auto" {
        // The autopilot: level off, a turn, a climb and a descent to the height in the window.
        use sim::Autopilot as Ap; for t in 1..=2 { run(&mut a, &hands, 5.0); say(&a, t * 5) } a.command(Command::Autopilot(Ap::Toggle)); a.command(Command::Autopilot(Ap::Altitude)); run(&mut a, &hands, 15.0); say(&a, 25);
        let knob = |a: &Aircraft, i: usize, v: f64| a.props.set(fgsys::switches::panel(&set).unwrap().0[i], v); println!("turn to 120"); knob(&a, 0, 120.0); for t in 1..=6 { run(&mut a, &hands, 10.0); say(&a, 25 + t * 10) }
        println!("climb to 11000"); a.dial_height(11_000.0); for t in 1..=12 { run(&mut a, &hands, 10.0); say(&a, 85 + t * 10) } println!("slow to 210"); knob(&a, 2, 210.0); for t in 1..=6 { run(&mut a, &hands, 10.0); say(&a, 205 + t * 10) }
        println!("down to 8000"); a.dial_height(8_000.0); for t in 1..=12 { run(&mut a, &hands, 10.0); say(&a, 265 + t * 10) }
    } else if what == "ground" {
        a.command(Command::ParkingBrake);
        // Turns at walking pace, then a tug that pushes it straight back and round.
        for _ in 0..12 { a.command(Command::ThrottleSet(if a.flight().gs_kt < 12.0 { 0.35 } else { 0.0 })); run(&mut a, &hands, 1.0) } say(&a, 12); hands.yaw = 1.0; for i in 0..4 { run(&mut a, &hands, 3.0); say(&a, i * 3) } hands.yaw = 0.0; a.command(Command::ThrottleSet(0.0));
        while a.flight().gs_kt > 0.5 { hands.brake_left = 0.6; hands.brake_right = 0.6; run(&mut a, &hands, 1.0) } hands.brake_left = 0.0; hands.brake_right = 0.0; say(&a, 0); println!("tug");
        for i in 0..14 { a.tow(Some(sim::Tow { speed: -1.5, steer: if i < 5 { 0.0 } else { 45.0 } })); run(&mut a, &hands, 4.0); if i % 2 == 0 { say(&a, i * 4) } } a.tow(None); run(&mut a, &hands, 2.0); say(&a, 60);
    } else if what == "screens" {
        // Every screen drawn into target/probe/jets/scr, in the air with a plan and the autopilot on it.
        let e = |h: f64, m: f64| { let q = geo::offset(46.238, 6.109, h, m); (q.0, q.1) }; let (one, two) = (e(40.0, 20_000.0), e(75.0, 55_000.0)); a.enter("LSGG", "04", "LFLL", 11_000.0, "KLM12", &[("ONE".into(), one.0, one.1), ("TWO".into(), two.0, two.1)]);
        run(&mut a, &hands, 2.0); a.command(Command::Autopilot(sim::Autopilot::Toggle)); a.command(Command::Autopilot(sim::Autopilot::Navigation)); run(&mut a, &hands, 12.0); say(&a, 14);
        let out = sim::root().join("target/probe/jets/scr"); std::fs::create_dir_all(&out).unwrap();
        for (k, c) in a.vm.screens.borrow().iter().enumerate() { let name = c.places.borrow().first().cloned().unwrap_or_default(); let l = c.list(1.0); let (w, h) = c.size(); let px = canvas::Painter::default().paint(&l).to_vec(); let flat: Vec<u8> = px.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect(); image::save_buffer(out.join(format!("{set}-{k:02}-{name}.png")), &flat, w, h, image::ColorType::Rgba8).unwrap(); println!("screen {k}: {name} {w}x{h}") }
    } else if what == "cold" {
        a.place(&Placement { engines_running: false, ..at }).unwrap(); run(&mut a, &hands, 5.0); say(&a, 5); a.command(Command::ReadyToFly); for i in 0..6 { run(&mut a, &hands, 8.0); say(&a, i * 8 + 8) } a.command(Command::ThrottleSet(0.6)); a.command(Command::ParkingBrake); run(&mut a, &hands, 10.0); say(&a, 60);
    } else if what == "land" {
        // Twelve miles out, a little to the side: the approach button, wheels and flaps as a crew would, and hands off.
        let n = avionics::navaids().iter().find(|n| n.kind == avionics::Kind::Localizer && n.name.contains("LSGG") && n.name.contains("22")).expect("Geneva has one"); let spot = geo::offset(n.lat, n.lon, n.course + 180.0 + 1.5, 26_000.0); println!("{} {} course {:.1}", n.ident, n.name, n.course);
        a = Aircraft::load(&sim::root().join("assets-src/aircraft").join(std::env::args().nth(1).unwrap()), &set, &sim::fgdata(), Box::new(Flat)).unwrap(); a.place(&Placement { lat: spot.0, lon: spot.1, alt_m: 430.0 + 900.0, heading: (n.course + 20.0) % 360.0, airspeed_kt: 215.0, ..at }).unwrap(); say(&a, 0);
        use sim::Autopilot as Ap; a.command(Command::Autopilot(Ap::Toggle)); a.command(Command::Autopilot(Ap::Altitude)); a.command(Command::Autopilot(Ap::Approach)); a.command(Command::Flaps(2)); let mut down = 0; let mut hard = 0f64;
        for i in 0..280 { if i == 40 { a.command(Command::Flaps(2)); a.command(Command::Gear) } if i == 60 { a.command(Command::Flaps(9)) } let before = a.flight().vs_fpm; run(&mut a, &hands, 1.0); if a.flight().on_ground && down == 0 { down = i; hard = before; println!("down at {before:.0} fpm, {:.0} m from the antenna, {:.0} m aside", geo::distance_bearing((a.flight().lat, a.flight().lon), (n.lat, n.lon)).0, a.props.get("/instrumentation/nav[0]/crosstrack-error-m")); a.props.set("/controls/gear/brake-left", 0.4); a.props.set("/controls/gear/brake-right", 0.4) } if i % 12 == 0 || down > 0 && i < down + 10 { say(&a, i + 1) } if down > 0 && a.flight().gs_kt < 5.0 { break } } println!("touched down at {hard:.0} fpm: {:?}", a.notices());
    } else if what == "hand" {
        // By hand: pull, let go, roll, let go.
        run(&mut a, &hands, 5.0); say(&a, 5); for (w, p, r, s) in [("pull", 0.4, 0.0, 3), ("let go", 0.0, 0.0, 12), ("roll right", 0.0, 0.6, 3), ("let go", 0.0, 0.0, 12), ("roll back", 0.0, -0.6, 3), ("let go", 0.0, 0.0, 8), ("full pull", 1.0, 0.0, 10), ("let go", 0.0, 0.0, 10)] { println!("{w}"); for i in 1..=s { run(&mut a, &Pilot { pitch: p, roll: r, ..hands }, 1.0); if i % 3 == 0 { say(&a, i) } } }
    } else if what != "fly" { for t in 1..=6 { run(&mut a, &hands, 5.0); say(&a, t * 5) } } else {
        for c in [Command::Flaps(3), Command::ParkingBrake, Command::ThrottleTo(1.0)] { a.command(c) } let mut up = 0;
        for i in 0..90 * 4 { let f = a.flight().clone(); let want = if f.on_ground && f.ias_kt < 150.0 { f.pitch } else { 11.0 }; let p = Pilot { pitch: ((want - f.pitch) * 0.06 - f.spin.x * 0.5).clamp(-0.5, 0.6), roll: (-f.roll * 0.02).clamp(-0.3, 0.3), yaw: if f.on_ground { ((44.0 - f.heading) * 0.05).clamp(-0.4, 0.4) } else { 0.0 }, inside: true, ..Default::default() };
            if i % std::env::var("STEP").ok().and_then(|s| s.parse().ok()).unwrap_or(12) == 0 { say(&a, i / 4) } if f.agl_ft > 200.0 && up == 0 { up = i; a.command(Command::Gear) } if up > 0 && i == up + 60 { a.command(Command::Flaps(-9)) } run(&mut a, &p, 0.25) }
    }
    costs.sort_by(f64::total_cmp); println!("flown: middle frame {:.2} ms, slowest of twenty {:.2} ms, worst {:.2} ms", costs[costs.len() / 2], costs[costs.len() * 19 / 20], costs[costs.len() - 1]);
    let mut seen = std::collections::BTreeMap::<String, usize>::new(); for p in a.problems() { *seen.entry(p.to_string()).or_default() += 1 } for (p, n) in &seen { println!("  ! {n}x {}", p.chars().take(220).collect::<String>()) } for n in a.notices() { println!("  ? {n}") }
}
