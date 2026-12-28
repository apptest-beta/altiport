//! Loads the real Twin Otter with its systems running and checks that the model follows them.
mod kit;
use kit::Plane;
use sim::Command;

#[test]
fn loads_everything() {
    let mut p = Plane::load("dhc6", false);
    // Each paint brings the nose of its own aircraft; the long one of the 300 series is what the usual paint has.
    let paints = sim::aircraft("dhc6").paints; let had = p.a.liveries();
    for (name, _) in paints { assert!(had.iter().any(|h| h == name), "no paint {name}") }
    p.a.paint(paints[0].0); p.run(0.5);
    p.sound(19.8, 5.9, 15.77);
    assert!(p.m.controls.len() > 300 && p.m.lamps.len() == 50 && p.m.glows.len() == 18);
}

#[test]
fn follows_the_aircraft() {
    let mut p = Plane::load("dhc6", true);
    p.run(1.0);
    println!("engines: {:?}", p.moved(0.08, |_| ()));
    for (command, wanted) in [
        (Command::Flaps(2), &["L.flap", "R.flap", "flaplever"][..]), (Command::ThrottleTo(0.6), &["LHthrottle", "RHthrottle", "ggRPMneedle", "TQneedle"]),
        (Command::MixtureTo(0.6), &["LHcondition", "RHcondition"]), (Command::TrimPitch(0.4), &["trimind-elevator", "trimwheel-elevator"]),
    ] { p.expect(&format!("{command:?}"), wanted, 4.0, |p| { p.a.command(command); }) }
    p.expect("the yoke", &["L.aileron", "R.aileron", "Elevator", "rudder", "Yoke", "Yoke1", "LHpedal", "RHpedal"], 0.3, |p| p.pilot = sim::Pilot { roll: 1.0, pitch: 1.0, yaw: 1.0, ..p.pilot.clone() });
}

#[test]
fn takes_clicks() {
    let mut p = Plane::load("dhc6", true);
    p.run(1.0);
    for (label, property) in [("Landing light", "/controls/lighting/landing-light"), ("Bus Tie", "/controls/electric/bus-tie"), ("Fwd boost pump", "/controls/electric/fwd-boost-pump"), ("Brake-parking", "/controls/gear/brake-parking")] { p.click(label, property) }
    p.wheel("Altimeter QNH", "/instrumentation/altimeter/setting-hpa");
    // The radios are off at first and show nothing until they are switched on.
    let c = p.control("Comm1 · OFF"); let lit = |p: &Plane| p.m.parts.iter().zip(&p.m.now).filter(|(q, n)| q.text.is_some() && n.visible && !n.text.is_empty()).map(|(_, n)| n.text.clone()).collect::<Vec<_>>();
    let before = lit(&p);
    p.m.press(&p.a.vm, c, fgmodel::Button::Left, false); p.m.release(&p.a.vm, c, fgmodel::Button::Left); p.run(6.0);
    println!("{before:?} then {:?}, {:?}", lit(&p), p.m.describe(&p.a.vm, c));
}
#[test]
fn probe() {
    let mut p = Plane::load("dhc6", true); p.run(2.0); p.a.command(Command::Flaps(2)); 
    for _ in 0..3 { p.run(3.0);
    for q in ["/sim/aero", "/sim/multiplay/generic/string", "/engines/engine/thruster/rpm", "/engines/engine[1]/thruster/rpm", "/systems/hydraulic/indicated-pressure", "/controls/flight/flaps", "/controls/flight/flaplever", "/surface-positions/flap-pos-norm", "/fdm/jsbsim/fcs/flap-pos-norm", "/controls/flight/flaps-serviceable"] { print!("{q}={} ", p.a.props.node(q).str()) } println!(); }
    println!("P {:?}", p.m.parts.iter().zip(&p.m.now).filter(|(q, _)| q.name.contains("prop.") || q.name.contains("Spinner")).map(|(q, n)| (&q.name, n.visible)).collect::<Vec<_>>());
}
