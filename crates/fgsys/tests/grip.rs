//! The ground matters: stopping on snow takes far longer than on dry asphalt. And what the settings promise holds.
use fdm::Footing;
use fgsys::Aircraft;
use sim::{Air, Clock, Command, Help, Pilot, Placement};
struct On(Footing);
impl fdm::Ground for On { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (460.0, [0.0, 0.0, 1.0]) } fn footing(&self, _: f64, _: f64) -> Footing { self.0 } }
const AT: Placement = Placement { lat: 45.93, lon: 6.1, alt_m: 460.0, heading: 220.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.6 };
fn cessna(on: Footing) -> Aircraft { let k = sim::aircraft("c172p"); let mut a = Aircraft::load(&sim::root().join(k.dir), k.set, &sim::fgdata(), Box::new(On(on))).unwrap(); a.place(&AT).unwrap(); a }
/// Metres to stop from 40 knots with full brakes, and seconds to get to 40 knots.
fn stop(on: Footing, air: Air) -> (f64, f64) {
    let mut a = cessna(on); a.command(Command::ParkingBrake); let (mut p, dt, clock) = (Pilot { throttle: Some(1.0), ..Default::default() }, 1.0 / 60.0, Clock::default()); let mut rush = 0.0;
    while a.flight().gs_kt < 40.0 && rush < 60.0 { p.yaw = (((220.0 - a.flight().heading + 540.0) % 360.0) - 180.0) * 0.05; a.update(&p, &air, &clock, dt); rush += dt }
    p.throttle = Some(0.0); p.brake_left = 1.0; p.brake_right = 1.0; let (mut way, mut t) = (0.0, 0.0);
    while a.flight().gs_kt > 1.0 && t < 90.0 { a.update(&p, &air, &clock, dt); way += a.flight().gs_kt * 0.5144 * dt; t += dt }
    assert_eq!(a.flight().crashed, None); println!("@@ {on:?}, rain {}, snow {}: {way:.0} m to stop, {rush:.1} s to 40 kt", air.rain, air.snow_cover_m); (way, rush)
}
#[test] fn asphalt_grips_snow_slides() {
    let dry = Air::default();
    let s = std::thread::scope(|s| { let all = [(Footing::Hard, dry), (Footing::Hard, Air { rain: 0.8, ..dry }), (Footing::Grass, dry), (Footing::Hard, Air { snow_cover_m: 0.3, ..dry })].map(|(f, a)| s.spawn(move || stop(f, a))); all.map(|t| t.join().unwrap()) });
    let [hard, wet, grass, snow] = s;
    assert!(hard.0 < 90.0, "dry {:.0}", hard.0); assert!(wet.0 > hard.0 * 1.15 && snow.0 > hard.0 * 1.6 && snow.0 < 400.0); assert!(grass.1 > hard.1 * 1.03, "grass slows the take-off");
}
#[test] fn help_does_what_it_says() {
    let mut a = cessna(Footing::Hard); let (p, clock) = (Pilot { throttle: Some(0.9), ..Default::default() }, Clock::default()); let high = Air { sea_level_c: 25.0, ..Default::default() };
    let fuel = |a: &Aircraft| a.props.get("/consumables/fuel/total-fuel-gals"); let run = |a: &mut Aircraft, s: u32| for _ in 0..s * 60 { a.update(&p, &high, &clock, 1.0 / 60.0) };
    let start = fuel(&a); run(&mut a, 20); let used = start - fuel(&a); a.help(Help { burns: false, lean: true, breaks: false, ice: false }); run(&mut a, 1); let now = fuel(&a); run(&mut a, 20);
    println!("@@ burnt {used:.4} gal, then {:.4}; mixture {:.2}", now - fuel(&a), a.flight().mixture); assert!(used > 0.01 && (now - fuel(&a)).abs() < 1e-3);
    let sky = |a: &mut Aircraft, up: f64, kt: f64| { a.place(&Placement { alt_m: 460.0 + up, airspeed_kt: kt, on_ground: false, ..AT }).unwrap(); a.command(Command::ThrottleTo(0.0)); a.update(&Pilot::default(), &high, &clock, 1.0 / 60.0); let dive = Pilot { pitch: -1.0, throttle: Some(0.0), ..Default::default() }; let mut sink = 0.0f64; for _ in 0..900 { a.update(&dive, &high, &clock, 1.0 / 60.0); sink = sink.min(a.flight().vs_fpm) } println!("@@ fastest {sink:.0} ft/min, now {:.0} ft up, damage {}", a.flight().agl_ft, a.props.get("/fdm/jsbsim/settings/damage")); a.flight().crashed.clone() };
    let kind = sky(&mut a, 20.0, 60.0); let mountain = sky(&mut a, 120.0, 80.0); a.help(Help::default()); let hard = sky(&mut a, 20.0, 60.0); assert!(mountain.is_some(), "nothing survives that, and the program must"); println!("@@ dive: {kind:?} with the harm off, {hard:?} with it on"); assert!(kind.is_none() && hard.is_some());
}
