//! Loads the real Turbo Porter with its systems running and checks that the model follows them.
mod kit;
use kit::Plane;
use sim::Command;

#[test]
fn loads_everything() {
    let p = Plane::load("pc6", false);
    let had = p.a.liveries(); for (name, _) in sim::aircraft("pc6").paints { assert!(had.iter().any(|h| h.contains(name)), "no livery '{name}' in {had:?}") }
    // The authors' wing is 16.8 m wide with its lamps, a metre more than the real one. The height is from the lowest wheel to the fin with the aircraft level.
    p.sound(16.86, 4.2, 10.95);
    assert!(p.m.controls.len() > 120 && p.m.lamps.len() == 2 && p.m.glows.len() == 6);
}

#[test]
fn follows_the_aircraft() {
    let mut p = Plane::load("pc6", true);
    p.run(1.0);
    for (command, wanted) in [(Command::Flaps(2), &["flap.L", "flap.R"][..]), (Command::ThrottleTo(0.6), &["tige_throttle"])] { p.expect(&format!("{command:?}"), wanted, 4.0, |p| { p.a.command(command); }) }
    p.expect("the stick", &["aileron.L", "aileron.R", "elevator.L", "rudder", "yoke_tige", "tailwheel"], 0.3, |p| p.pilot = sim::Pilot { roll: 1.0, pitch: 1.0, yaw: 1.0, ..p.pilot.clone() });
}
