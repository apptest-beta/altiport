//! The A320's autopilot does what the keys promise.
use fgsys::Aircraft;
use sim::{Air, Autopilot, Clock, Command, Pilot, Placement};
struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }

/// "Altitude hold" stays where the aircraft is; it once climbed on to the 10,000 ft in the window.
#[test] fn altitude_hold_levels_off_here() {
    let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&Placement { lat: 46.238, lon: 6.109, alt_m: 1930.0, heading: 44.0, airspeed_kt: 250.0, on_ground: false, engines_running: true, fuel: 0.4 }).unwrap();
    let run = |a: &mut Aircraft, pitch: f64, s: usize| for _ in 0..s * 60 { a.update(&Pilot { inside: true, pitch, ..Default::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0) };
    run(&mut a, 0.0, 3); a.command(Command::ThrottleTo(0.63)); run(&mut a, 0.25, 3); a.command(Command::Autopilot(Autopilot::Toggle)); run(&mut a, 0.0, 6); let climbing = a.flight().vs_fpm;
    a.command(Command::Autopilot(Autopilot::Altitude)); let asked = a.flight().alt_ft; run(&mut a, 0.0, 35); let notes = a.notices(); let (f, on) = (a.flight(), a.props.node("/it-autoflight/output/ap1").get());
    println!("climbing at {climbing:.0} fpm, asked at {asked:.0} ft, half a minute later {:.0} ft at {:+.0} fpm, {:.0} kt, autopilot {on}, {:?}", f.alt_ft, f.vs_fpm, f.ias_kt, notes);
    assert!(climbing > 700.0 && on == 1.0); assert!(f.vs_fpm.abs() < 200.0 && (f.alt_ft - asked).abs() < 700.0);
}

fn at(kt: f64, up: f64) -> Aircraft {
    let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&Placement { lat: 46.238, lon: 6.109, alt_m: 430.0 + up, heading: 44.0, airspeed_kt: kt, on_ground: up == 0.0, engines_running: true, fuel: 0.4 }).unwrap(); a
}
fn hold(a: &mut Aircraft, p: Pilot, s: f64) { for _ in 0..(s * 60.0) as usize { a.update(&Pilot { inside: true, ..p }, &Air::default(), &Clock::default(), 1.0 / 60.0) } }

/// It once took every turn for a climb and dived out of it: 4,000 feet a minute down at 28 degrees of bank.
#[test] fn a_turn_keeps_its_height() {
    let mut a = at(250.0, 1500.0); a.command(Command::ThrottleTo(0.5)); hold(&mut a, Pilot::default(), 3.0); let from = (a.flight().alt_ft, a.flight().pitch);
    hold(&mut a, Pilot { roll: 0.5, ..Default::default() }, 4.0); hold(&mut a, Pilot::default(), 4.0); let (h0, f0) = (a.flight().heading, a.flight().alt_ft); hold(&mut a, Pilot::default(), 10.0); let f = a.flight();
    let turned = (f.heading - h0 + 360.0) % 360.0; let due = (9.81 * f.roll.to_radians().tan() / (f.tas_kt * 0.5144)).to_degrees() * 10.0;
    println!("bank {:.1}, turned {turned:.1} of {due:.1} degrees in 10 s, slip {:.2}, nose from {:.1} to {:.1}, height from {:.0} to {:.0}, {:+.0} fpm", f.roll, f.beta, from.1, f.pitch, from.0, f.alt_ft, f.vs_fpm);
    assert!(f.roll > 20.0 && f.roll < 33.5); assert!((turned / due - 1.0).abs() < 0.1); assert!(f.beta.abs() < 1.0); assert!((f.pitch - from.1).abs() < 1.5); assert!((f.alt_ft - f0).abs() < 250.0);
}
/// Full stick into the steepest bank and out again: the guard against slow flight lets go, and it does not stand on its tail.
#[test] fn a_steep_turn_ends_well() {
    let mut a = at(250.0, 2500.0); a.command(Command::ThrottleTo(0.5)); hold(&mut a, Pilot::default(), 2.0);
    hold(&mut a, Pilot { roll: 1.0, ..Default::default() }, 8.0); let steep = a.flight().roll; let (mut top, mut low) = (-90f64, 90f64); for _ in 0..12 { hold(&mut a, Pilot::default(), 1.0); let p = a.flight().pitch; top = top.max(p); low = low.min(p) }
    let f = a.flight(); println!("steepest {steep:.1}, back to {:.1}, nose between {low:.1} and {top:.1}, {:+.0} fpm, {:.0} kt", f.roll, f.vs_fpm, f.ias_kt); assert!(steep > 60.0 && steep < 70.0); assert!(f.roll > 30.0 && f.roll < 34.5); assert!(top < 10.0 && low > -8.0);
}
/// The levers stop at their notches, both together, and a take-off goes as in the book.
#[test] fn thrust_goes_by_notches() {
    let mut a = at(0.0, 0.0); let say = |a: &Aircraft| { a.vm.eval("fmgc", "setprop('/test/fma', Modes.PFD.FMA.athrMode ~ '|' ~ Modes.PFD.FMA.throttleMode ~ '|' ~ Modes.PFD.FMA.pitchMode ~ '|' ~ Modes.PFD.FMA.rollMode);").unwrap(); let f = a.flight(); let t = |p: &str| a.props.node(p).str(); format!("{:.0} kt, {:.0} ft up, {:+.0} fpm, pitch {:.1}, levers {} {:.3} {:.3}, N1 {:.0}, limit {}, autothrust {} [{}] lever call {}", f.ias_kt, f.agl_ft, f.vs_fpm, f.pitch, f.notch, a.lever(0), a.lever(1), f.engines[0].n1, t("/systems/fadec/limit/active-mode"), f.autothrust, t("/test/fma"), t("/systems/fadec/lvrclb")) };
    println!("ready: {}, rotate at {}, flaps {:.2}", say(&a), a.flight().rotate_kt, a.flight().flaps); assert_eq!(a.flight().notch, "IDLE"); assert!(a.flight().rotate_kt > 115.0);
    let same = |a: &Aircraft| assert_eq!(a.lever(0), a.lever(1), "the levers part");
    // A held key rests in every notch and then goes on, all the way to TOGA.
    let mut seen = vec![]; let mut rests = 0; for _ in 0..300 { a.command(Command::Throttle(0.01)); hold(&mut a, Pilot::default(), 0.02); same(&a); let n = a.flight().notch; if seen.last() != Some(&n) { seen.push(n) } rests += (n == "CL") as i32; } assert_eq!(seen, ["IDLE", "MAN", "CL", "MAN", "FLX MCT", "MAN", "TOGA"]); assert!(rests > 15, "{rests}");
    a.command(Command::ThrottleTo(0.0)); let mut way = vec![]; for _ in 0..60 { hold(&mut a, Pilot::default(), 0.02); same(&a); way.push(a.lever(0)) } assert_eq!(a.flight().notch, "IDLE"); assert!(way[5] > 0.5 && way[5] < 0.95, "levers have weight: {}", way[5]);
    // A short press leaves the notch.
    a.command(Command::ThrottleNotch(1)); hold(&mut a, Pilot::default(), 1.0); a.command(Command::Throttle(0.02)); hold(&mut a, Pilot::default(), 0.4); assert_eq!((a.flight().notch, a.flight().thrust_word().as_str()), ("MAN", "66 %"));
    a.command(Command::ThrottleTo(0.0)); hold(&mut a, Pilot::default(), 1.0);
    for (want, words) in [("CL", "CL  62 %"), ("FLX MCT", "FLX MCT  80 %"), ("TOGA", "TOGA  100 %"), ("TOGA", "TOGA  100 %")] { a.command(Command::ThrottleNotch(1)); hold(&mut a, Pilot::default(), 0.6); assert_eq!((a.flight().notch, a.flight().thrust_word().as_str()), (want, words)); same(&a) }
    a.command(Command::ThrottleSet(-0.3)); hold(&mut a, Pilot::default(), 1.5); assert_eq!(a.flight().notch, "REV"); same(&a); a.command(Command::ThrottleSet(0.0)); hold(&mut a, Pilot::default(), 1.0); assert_eq!(a.flight().notch, "IDLE");
    // Whatever moves only one, the other goes with it.
    a.props.set("/controls/engines/engine[0]/throttle", 0.4); hold(&mut a, Pilot::default(), 0.05); assert_eq!((a.lever(0), a.lever(1)), (0.4, 0.4)); a.command(Command::ThrottleTo(0.0));
    let from = a.flight().flap_stop; a.command(Command::Flaps(9)); hold(&mut a, Pilot::default(), 1.0); assert_eq!((a.flight().flap_word().as_str(), a.flight().flap_last), ("FULL", 4)); a.command(Command::Flaps(from as i32 - 4)); hold(&mut a, Pilot::default(), 1.0); assert_eq!(a.flight().flap_stop, from);
    hold(&mut a, Pilot::default(), 3.0); a.command(Command::ParkingBrake); a.command(Command::ThrottleTo(1.0)); let vr = a.flight().rotate_kt; let mut n = 0;
    while a.flight().ias_kt < vr && n < 90 { hold(&mut a, Pilot::default(), 1.0); n += 1; if n % 6 == 0 { println!("  roll {n} s: {}", say(&a)) } }
    for i in 0..60 { let f = a.flight(); let pitch = if f.agl_ft < 400.0 { ((15.0 - f.pitch) * 0.06).clamp(-0.2, 0.65) } else { 0.0 }; if i == 6 { a.command(Command::Gear) } hold(&mut a, Pilot { pitch, ..Default::default() }, 1.0); if i % 5 == 0 || i < 6 { println!("  climb {i} s: {}", say(&a)) } if a.flight().agl_ft > 1700.0 { break } }
    println!("1700 ft: {}", say(&a)); a.command(Command::ThrottleClimb); hold(&mut a, Pilot::default(), 1.0); a.command(Command::Autopilot(Autopilot::Toggle)); hold(&mut a, Pilot::default(), 12.0); println!("climb thrust: {}", say(&a)); println!("{:?}", a.notices());
    let f = a.flight(); assert!(f.crashed.is_none() && f.vs_fpm > 300.0); assert_eq!(f.notch, "CL"); assert!(f.autothrust && f.autopilot);
}
/// Numbers dialled on the panel at the top are flown once their knob is pulled.
#[test] fn it_flies_what_is_dialled() {
    let mut a = at(250.0, 1500.0); let none = Pilot::default(); hold(&mut a, none, 3.0); a.command(Command::ThrottleClimb); hold(&mut a, Pilot { pitch: 0.15, ..none }, 3.0); a.command(Command::Autopilot(Autopilot::Toggle)); hold(&mut a, none, 5.0);
    let panel = |a: &Aircraft, s: &str| a.vm.eval("fcu", s).map(|_| ()).unwrap(); let start = a.flight().clone(); let get = |a: &Aircraft, p: &str| a.props.node(p).get();
    panel(&a, "FCUController.HDGPull();"); hold(&mut a, none, 0.5); let from = get(&a, "/it-autoflight/input/hdg"); for _ in 0..40 { panel(&a, "FCUController.HDGAdjust(1);") } panel(&a, "FCUController.HDGPull();");
    while get(&a, "/it-autoflight/input/alt") > 5_000.0 { panel(&a, "FCUController.ALTAdjust(-10);"); hold(&mut a, none, 0.05) } while get(&a, "/it-autoflight/input/alt") < 5_000.0 { panel(&a, "FCUController.ALTAdjust(1);"); hold(&mut a, none, 0.05) } panel(&a, "FCUController.ALTPull();");
    let want = get(&a, "/it-autoflight/input/hdg"); println!("from {:.0} deg and {:.0} ft at {:.0} kt; dialled {from:.0} to {want:.0} deg, {:.0} ft", start.heading, start.alt_ft, start.ias_kt, get(&a, "/it-autoflight/input/alt"));
    for i in 1..=10 { hold(&mut a, none, 12.0); let f = a.flight(); println!("  {} s: {:.0} deg, {:.0} ft, {:+.0} fpm, {:.0} kt, bank {:.0}, {}", i * 12, f.heading, f.alt_ft, f.vs_fpm, f.ias_kt, f.roll, f.autopilot) } println!("{:?}", a.notices());
    // The compass on the panel is magnetic.
    let f = a.flight(); let turned = (f.heading - start.heading + 540.0).rem_euclid(360.0) - 180.0; assert!(f.autopilot && f.crashed.is_none()); assert!((turned - 40.0).abs() < 8.0, "turned {turned:.0}"); assert!((f.alt_ft - 5_000.0).abs() < 150.0 && f.vs_fpm.abs() < 300.0, "{:.0} ft", f.alt_ft);
}
struct Low; impl fdm::Ground for Low { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (247.0, [0.0, 0.0, 1.0]) } }
/// The approach key alone finds Lyon's beam, and the autopilot turns onto it and follows it down.
#[test] fn it_follows_the_beam_into_lyon() {
    let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Low)).unwrap(); let n = avionics::navaids().iter().find(|n| n.kind == avionics::Kind::Localizer && n.name.starts_with("LFLL 18L")).unwrap();
    let (la, lo) = geo::offset(n.lat, n.lon, n.course + 180.0, 24_000.0); let (la, lo) = geo::offset(la, lo, n.course - 90.0, 2_000.0); a.place(&Placement { lat: la, lon: lo, alt_m: 1_160.0, heading: n.course + 25.0, airspeed_kt: 200.0, on_ground: false, engines_running: true, fuel: 0.3 }).unwrap();
    let none = Pilot::default(); hold(&mut a, none, 2.0); a.command(Command::ThrottleClimb); a.command(Command::Flaps(1)); hold(&mut a, none, 1.0); a.command(Command::Autopilot(Autopilot::Toggle)); a.command(Command::Autopilot(Autopilot::Altitude)); hold(&mut a, none, 3.0); a.command(Command::Autopilot(Autopilot::Approach)); println!("{:?}", a.notices());
    let side = |a: &Aircraft| { let f = a.flight(); let (far, way) = geo::distance_bearing((n.lat, n.lon), (f.lat, f.lon)); let t = (way - n.course - 180.0).to_radians(); (far * t.cos(), far * t.sin()) }; let mut near = vec![];
    hold(&mut a, none, 2.0); println!("{:?} {} MHz, hears {}", a.notices(), a.props.node("/instrumentation/nav[0]/frequencies/selected-mhz").get(), a.props.node("/instrumentation/nav[0]/nav-id").str());
    for i in 1..=60 { hold(&mut a, none, 6.0); if i == 10 { a.command(Command::Flaps(1)) } if i == 14 { a.command(Command::Gear); a.command(Command::Flaps(1)) } if i == 17 { a.command(Command::Flaps(1)) }
        for _ in 0..3 { if (10..30).contains(&i) && a.props.node("/it-autoflight/input/kts").get() > 140.0 { a.vm.eval("fcu", "FCUController.SPDAdjust(-1);").unwrap(); } }
        a.vm.eval("fmgc", "setprop('/test/fma', Modes.PFD.FMA.athrMode ~ '|' ~ Modes.PFD.FMA.throttleMode ~ '|' ~ Modes.PFD.FMA.pitchMode ~ '|' ~ Modes.PFD.FMA.rollMode ~ '|' ~ Modes.PFD.FMA.pitchModeArmed ~ '|' ~ Modes.PFD.FMA.rollModeArmed);").unwrap(); let f = a.flight(); let (far, off) = side(&a);
        println!("{:3} s: {:.1} km out, {off:+.0} m aside, {:.0} ft up, {:+.0} fpm, {:.0} kt, {} flaps {} ap {} [{}]", i * 6, far / 1000.0, f.agl_ft, f.vs_fpm, f.ias_kt, f.thrust_word(), f.flap_word(), f.autopilot, a.props.node("/test/fma").str()); if f.agl_ft < 1_500.0 && f.agl_ft > 150.0 { near.push(off.abs()) } if f.agl_ft < 150.0 { break } }
    println!("{:?}", a.notices()); let f = a.flight(); assert!(f.crashed.is_none() && f.autopilot && f.agl_ft < 200.0 && near.len() > 4); assert!(near.iter().all(|o| *o < 40.0), "{near:.0?}");
}
struct Slope; impl fdm::Ground for Slope { fn sample(&self, lat: f64, _: f64) -> (f64, [f64; 3]) { (1_800.0 + (lat - 45.92) * 111_000.0 * 0.8, [0.0, -0.62, 0.78]) } }
/// Over mountains too: it once warmed its engines up on the mountainside below, fell over and began in a dive with dead engines.
#[test] fn it_starts_level_over_a_mountainside() {
    let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Slope)).unwrap();
    a.place(&Placement { lat: 45.92, lon: 6.50, alt_m: 4_115.0, heading: 125.0, airspeed_kt: 260.0, on_ground: false, engines_running: true, fuel: 0.5 }).unwrap(); hold(&mut a, Pilot::default(), 5.0);
    let f = a.flight(); println!("{:.0} kt, {:+.0} fpm, pitch {:.1}, running {}", f.ias_kt, f.vs_fpm, f.pitch, f.engines.iter().take(2).all(|e| e.running)); assert!((f.ias_kt - 260.0).abs() < 15.0 && f.vs_fpm.abs() < 900.0 && f.engines.iter().take(2).all(|e| e.running)); assert!(f.agl_ft > 7_000.0, "{:.0}", f.agl_ft);
}
/// Wherever it is set into the air, it flies level at the speed asked for. At 13,500 feet and 260 knots it once began in a dive of 24 degrees.
#[test] fn it_starts_level_anywhere() {
    let mut bad = vec![]; for (kt, ft) in [(260.0, 13_500.0), (250.0, 13_500.0), (250.0, 3_000.0), (250.0, 9_500.0), (280.0, 20_000.0), (250.0, 30_000.0)] {
        let mut a = at(kt, ft * 0.3048 - 430.0); let f = a.flight().clone(); hold(&mut a, Pilot::default(), 5.0); let g = a.flight(); println!("{kt:.0} kt at {ft:.0} ft: {:.0} kt, {:+.0} fpm, pitch {:.1}; 5 s later {:.0} kt, {:+.0} fpm, pitch {:.1}", f.ias_kt, f.vs_fpm, f.pitch, g.ias_kt, g.vs_fpm, g.pitch);
        if (f.ias_kt - kt).abs() > 15.0 || f.vs_fpm.abs() > 500.0 || g.vs_fpm.abs() > 900.0 { bad.push((kt, ft)) } }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Without engines, from standing: back in a straight line, then round to the right, then let go.
#[test] fn a_tug_pushes_it_back_and_round() {
    let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(); a.place(&Placement { lat: 45.7, lon: 5.1, alt_m: 430.0, heading: 90.0, airspeed_kt: 0.0, on_ground: true, engines_running: false, fuel: 0.4 }).unwrap(); a.command(Command::Fuel(0.6)); hold(&mut a, Pilot::default(), 2.0);
    let full = a.flight().fuel_l / a.flight().fuel_max_l; assert!((full - 0.6).abs() < 0.05, "fuel {full}"); let from = (a.flight().lat, a.flight().lon); let run = |a: &mut Aircraft, t: Option<sim::Tow>, s: f64| for _ in 0..(s * 60.0) as usize { a.tow(t); a.update(&Pilot { inside: true, ..Pilot::default() }, &Air::default(), &Clock::default(), 1.0 / 60.0) };
    if a.flight().parking_brake { run(&mut a, Some(sim::Tow { speed: -1.5, steer: 0.0 }), 6.0); assert!(geo::distance_bearing(from, (a.flight().lat, a.flight().lon)).0 < 0.3, "it moves against the brake"); a.command(Command::ParkingBrake) }
    run(&mut a, Some(sim::Tow { speed: -1.5, steer: 0.0 }), 25.0); let f = a.flight().clone(); let (d, b) = geo::distance_bearing(from, (f.lat, f.lon)); println!("straight: {d:.1} m towards {b:.0}, heading {:.1}, {:.2} kt, shaken by {:.3} g", f.heading, f.gs_kt, (f.g.length() - 1.0).abs()); assert!(d > 25.0 && (b - 270.0).abs() < 3.0 && (f.heading - 90.0).abs() < 2.0 && (f.gs_kt - 2.9).abs() < 0.5);
    let mut turned = 0.0; for _ in 0..25 { let h = a.flight().heading; run(&mut a, Some(sim::Tow { speed: -1.5, steer: 40.0 }), 1.0); turned += (a.flight().heading - h + 540.0).rem_euclid(360.0) - 180.0 } let f = a.flight(); println!("round: turned {turned:.1} in 25 s, now {:.1}, {:.2} kt, roll {:.2}", f.heading, f.gs_kt, f.roll); assert!(turned.abs() > 45.0 && f.crashed.is_none());
    run(&mut a, Some(sim::Tow::default()), 8.0); println!("stopped: {:.3} kt", a.flight().gs_kt); assert!(a.flight().gs_kt < 0.15); a.command(Command::ParkingBrake); run(&mut a, None, 5.0); assert!(a.flight().gs_kt < 0.05 && a.flight().engines.iter().all(|e| !e.running));
}
/// The flight computer before take-off: the route goes in by the keys beside the screen or all at once, and in the air the autopilot flies along it, round the corners and on.
#[test] fn it_flies_the_route_in_its_computer() {
    let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Low)).unwrap(); let none = Pilot::default(); let lyon = world::airports().iter().find(|f| f.icao == "LFLL").unwrap();
    a.runways(world::airports().iter().flat_map(|f| f.runways.iter().flat_map(move |r| [(0, &r.names.0), (1, &r.names.1)].map(move |(e, n)| (f.icao.as_str(), n.as_str(), r.ends[e].0, r.ends[e].1, r.heading(e), r.length_m(), r.width_m)))));
    let (lat, lon, heading) = world::runway_start(lyon, "35L").unwrap(); a.place(&Placement { lat, lon, alt_m: 247.0, heading, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.3 }).unwrap(); hold(&mut a, none, 5.0); assert!(a.plan().is_none());
    // By hand, as a pilot would type it.
    assert_eq!(a.props.node("/MCDU[0]/page").str(), "INITA", "it starts where the route goes in"); a.computer_key("perf"); hold(&mut a, none, 0.5); a.computer_key("init"); hold(&mut a, none, 0.5); for k in ["L", "F", "L", "L", "SLASH", "L", "S", "G", "G", "R1"] { a.computer_key(k); hold(&mut a, none, 0.05) } hold(&mut a, none, 1.0);
    let p = a.plan().expect("typed in"); assert_eq!((p.0.as_str(), p.1.as_str(), p.3.len()), ("LFLL", "LSGG", 0)); let n = a.problems(); assert!(n.is_empty(), "{n:?}");
    // All at once, as the controllers' clearance does it.
    let via = [("BEACN".to_string(), 45.90, 5.17), ("SECND".to_string(), 46.02, 5.38)]; a.enter("LFLL", "35L", "LSGG", 13_000.0, "SWR482", &via); hold(&mut a, none, 2.0); let p = a.plan().unwrap(); println!("{p:?} {:?}", a.problems()); assert_eq!((p.2, p.3.len()), (13_000.0, 2)); assert_eq!(p.3[1].0, "SECND");
    let say = |a: &Aircraft| { a.vm.eval("fmgc", "setprop('/test/fma', Modes.PFD.FMA.pitchMode ~ '|' ~ Modes.PFD.FMA.rollMode ~ '|' ~ Modes.PFD.FMA.rollModeArmed);").unwrap(); let (f, g) = (a.flight(), |p: &str| a.props.node(p).get()); format!("{:.0} ft, {:.0} kt, heading {:.0}, bank {:.0} [{}] to {} {:.1} nm, {:+.2} nm aside, course {:.0}", f.alt_ft, f.ias_kt, f.heading, f.roll, a.props.node("/test/fma").str(), a.props.node("/autopilot/route-manager/wp[0]/id").str(), g("/autopilot/route-manager/wp[0]/dist"), g("/instrumentation/gps/wp/wp[1]/course-error-nm"), g("/instrumentation/gps/wp/leg-true-course-deg")) };
    a.command(Command::ParkingBrake); a.command(Command::ThrottleTo(1.0)); let vr = a.flight().rotate_kt; let mut n = 0; while a.flight().ias_kt < vr && n < 90 { hold(&mut a, none, 1.0); n += 1 } println!("rotates: {}", say(&a));
    for i in 0..60 { let f = a.flight(); let pitch = if f.agl_ft < 400.0 { ((15.0 - f.pitch) * 0.06).clamp(-0.2, 0.65) } else { 0.0 }; if i == 6 { a.command(Command::Gear) } hold(&mut a, Pilot { pitch, ..none }, 1.0); if a.flight().agl_ft > 1700.0 { break } }
    a.command(Command::ThrottleClimb); a.command(Command::Flaps(-3)); hold(&mut a, none, 1.0); a.command(Command::Autopilot(Autopilot::Toggle)); hold(&mut a, none, 1.0); a.command(Command::Autopilot(Autopilot::Navigation)); a.dial_height(5_000.0); println!("autopilot: {}", say(&a));
    let mut ends = 0; let mut names = vec![]; let mut near = vec![]; let mut first = 0.0; for i in 1..=75 { if i == 28 { first = a.flight().alt_ft; a.dial_height(6_000.0) } hold(&mut a, none, 6.0); let to = a.props.node("/autopilot/route-manager/wp[0]/id").str(); if names.last() != Some(&to) { names.push(to) } if i % 3 == 0 { println!("{:3} s: {}", i * 6, say(&a)) } if names.len() > 1 && i % 5 == 0 { near.push(a.props.node("/instrumentation/gps/wp/wp[1]/course-error-nm").get().abs()) } if names.last().unwrap().starts_with("LSGG") { if ends > 12 { break } ends += 1 } }
    println!("{names:?} {near:.2?} {:?} {:?}", a.notices(), a.problems()); let f = a.flight(); assert!(f.crashed.is_none() && f.autopilot); assert!(names.iter().any(|n| n == "SECND") && names.last().unwrap().starts_with("LSGG"), "{names:?}"); assert!(a.props.node("/instrumentation/gps/wp/wp[1]/course-error-nm").get().abs() < 0.2, "on the line to Geneva"); assert!((first - 5_000.0).abs() < 150.0 && (f.alt_ft - 6_000.0).abs() < 150.0, "holds what was cleared: {first:.0}, then {:.0} ft", f.alt_ft);
}
