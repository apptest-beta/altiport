//! Loads the real DR400 with its systems running and checks that the model follows them.
mod kit;
use kit::Plane;
use sim::Command;

#[test]
fn loads_everything() {
    let p = Plane::load("dr400", false);
    p.sound(8.72, 2.3, 6.96);
    assert!(p.m.controls.len() > 80 && p.m.lamps.len() == 9 && p.m.glows.len() == 5);
}

#[test]
fn follows_the_aircraft() {
    let mut p = Plane::load("dr400", true);
    p.run(1.0);
    p.expect("the running engine", &["cone-propeller"], 0.08, |_| ());
    for (command, wanted) in [
        (Command::Flaps(2), &["flapsL", "flapsR", "flaps-command"][..]), (Command::ThrottleTo(0.6), &["throttle"]),
        (Command::MixtureTo(0.6), &["mixture"]), (Command::TrimPitch(0.4), &["trim-elevator", "trim-wheel", "trimindicator"]),
    ] { p.expect(&format!("{command:?}"), wanted, 4.0, |p| { p.a.command(command); }) }
    p.expect("the stick", &["aileronL", "aileronR", "elevator", "rudder", "manche", "left-pedals", "front-wheel"], 0.3, |p| p.pilot = sim::Pilot { roll: 1.0, pitch: 1.0, yaw: 1.0, ..p.pilot.clone() });
}

#[test]
fn takes_clicks() {
    let mut p = Plane::load("dr400", true);
    p.run(1.0);
    for (label, property) in [("Landing light", "/controls/lighting/landing-lights"), ("Nav light", "/controls/lighting/nav-lights"), ("Fuel pump", "/controls/fuel/tank/boost-pump"), ("Brake parking", "/controls/gear/brake-parking"), ("Tank", "/controls/fuel/selected-tank")] { p.click(label, property) }
    p.wheel("Altimeter QNH", "/instrumentation/altimeter/setting-hpa");
}

#[test]
fn both_halves_of_the_magneto_switch() {
    let mut p = Plane::load("dr400", true); p.run(1.0);
    let node = p.a.props.node("/controls/engines/engine/magnetos"); let mut went = vec![];
    for c in 0..p.m.controls.len() { if !p.m.describe(&p.a.vm, c).is_some_and(|d| d.starts_with("Magnetos")) { continue }
        node.set(1.0); p.m.press(&p.a.vm, c, fgmodel::Button::Left, false); p.m.release(&p.a.vm, c, fgmodel::Button::Left); went.push(node.get()) }
    assert_eq!(went, [2.0, 0.0]);
}
