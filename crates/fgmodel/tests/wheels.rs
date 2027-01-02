//! What a big jet looks like once it flies: its wheels are away and its flaps come out when asked for.
mod kit;
use kit::Plane;
use std::sync::Mutex;
static ALONE: Mutex<()> = Mutex::new(());
fn fly(p: &mut Plane, kt: f64) { p.a.place(&sim::Placement { lat: 45.7, lon: 6.5, alt_m: 5_000.0, heading: 40.0, airspeed_kt: kt, on_ground: false, engines_running: true, fuel: 0.6 }).unwrap(); p.run(1.0) }
fn fold(id: &str) {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner()); let mut p = Plane::load(id, true); fly(&mut p, 160.0); let down = p.survey().0.y; fly(&mut p, 280.0); let up = p.survey().0.y;
    assert!(up > down + 1.0, "{id}: with its wheels up it reaches {up:.1}, with its wheels down {down:.1}")
}
#[test] fn the_787_9_folds_its_wheels() { fold("b789") }
#[test] fn the_787_10_folds_its_wheels() { fold("b78x") }
#[test] fn the_a350_folds_its_wheels() { fold("a359") }
#[test] fn the_a380_folds_its_wheels() { fold("a388") }
#[test] fn the_787_shows_its_flaps() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner()); let mut p = Plane::load("b789", true); fly(&mut p, 280.0);
    let moved = p.moved(20.0, |p| p.a.command(sim::Command::Flaps(5))); assert!(moved.iter().any(|n| n.contains("flap")), "only these moved: {moved:?}")
}
