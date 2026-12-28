//! Loads the real A320neo with its systems running and checks that the model follows them.
mod kit;
use kit::Plane;
use sim::Command;

#[test]
fn loads_everything() {
    let mut p = Plane::load("a320", false); p.run(0.5);
    // Rain, smoke, spotlight and fire engine come from FlightGear's own library; the game draws its own or does without.
    let library = ["Aircraft/Generic/Effects/rain-", "Aircraft/Generic/Effects/tyre-smoke-", "Aircraft/Generic/spotlight.xml", "Models/Airport/Vehicle/"];
    p.m.problems.retain(|s| !library.iter().any(|l| s.contains(l)));
    // Span over the sharklets and length, as Airbus gives them. The wheels hang free here, so it stands a little taller than the 11.76 m on the ground.
    p.sound(35.8, 12.08, 37.57);
    // Each paint covers the fuselage with a picture of its own.
    let names = p.a.liveries(); assert_eq!(names.len(), 6, "{names:?}"); let mut seen = std::collections::HashSet::new();
    for n in &names { p.a.paint(n); p.run(0.1); let used: Vec<_> = p.m.now.iter().filter_map(|w| w.material.as_ref()?.texture).map(|t| p.m.textures[t].file_name().unwrap().to_string_lossy().into_owned()).filter(|t| t.contains("fuselage")).collect(); println!("{n}: {} parts with {:?}", used.len(), used.first()); assert!(used.len() >= 5); seen.insert(used[0].clone()); }
    assert_eq!(seen.len(), 6); assert!(p.m.problems.is_empty(), "{:?}", p.m.problems);
}

#[test]
fn follows_the_aircraft() {
    let mut p = Plane::load("a320", true); p.run(1.0);
    println!("engines: {:?}", p.moved(0.08, |_| ()));
    let strut = |p: &Plane| p.m.parts.iter().zip(&p.m.now).find(|(q, _)| q.name.starts_with("NLGDragStrutAssembly2")).map(|(_, n)| n.place.transform_point3(glam::Vec3::ZERO)); println!("nose strut {:?}", strut(&p));
    println!("flaps: {:?}", p.moved(8.0, |p| p.a.command(Command::Flaps(2))));
    println!("levers: {:?}", p.moved(1.0, |p| p.a.command(Command::ThrottleTo(0.4))));
    println!("stick: {:?}", p.moved(0.6, |p| p.pilot = sim::Pilot { roll: 1.0, pitch: 1.0, yaw: 1.0, ..p.pilot.clone() }));
}

/// Each lever goes the way the real one does. FlightGear sorts the ends of a hinge by where they lie; taken as written, thrust and flap levers sank into the pedestal.
#[test]
fn levers_go_the_right_way() {
    use glam::Vec3; let mut p = Plane::load("a320", true); p.run(4.0);
    let middle = |p: &Plane, name: &str| { let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for (part, now) in p.m.parts.iter().zip(&p.m.now).filter(|(q, _)| q.name == name) { for v in &p.m.meshes[part.mesh].positions { let v = now.place.transform_point3((*v).into()); lo = lo.min(v); hi = hi.max(v) } } assert!(lo.x < hi.x, "no {name}"); (lo + hi) / 2.0 };
    // Right, up and back, in centimetres.
    let mut goes = |what: &str, part: &str, way: Vec3, least: f32, seconds: f64, act: &dyn Fn(&mut Plane)| { let before = middle(&p, part); act(&mut p); p.run(seconds); let by = (middle(&p, part) - before) * 100.0; println!("{what:28} {part:16} right {:5.1} up {:5.1} back {:5.1}", by.x, by.y, by.z); assert!(by.dot(way) > least, "{what}: {part} moved {by:?}") };
    goes("full thrust", "thr_l_body", Vec3::NEG_Z, 6.0, 1.0, &|p| p.a.command(Command::ThrottleTo(1.0))); goes("idle", "thr_r_body", Vec3::Z, 6.0, 1.0, &|p| p.a.command(Command::ThrottleTo(0.0)));
    goes("flaps full", "FlapsLever", Vec3::Z, 5.0, 1.0, &|p| p.a.command(Command::Flaps(9))); goes("flaps in", "FlapsLever", Vec3::NEG_Z, 5.0, 1.0, &|p| p.a.command(Command::Flaps(-9)));
    // Lined up for take-off the lever stands pulled up, armed. The first press pushes it down, the second pulls it back.
    goes("speed brakes disarmed", "SpdBrk", Vec3::NEG_Y, 0.3, 1.0, &|p| p.a.command(Command::SpeedBrake)); goes("speed brakes out", "SpdBrk", Vec3::Z, 2.0, 1.0, &|p| p.a.command(Command::SpeedBrake));
    goes("pull", "sidestick_1", Vec3::Z, 0.5, 0.6, &|p| p.pilot.pitch = 1.0); goes("let go", "sidestick_1", Vec3::NEG_Z, 0.5, 0.6, &|p| p.pilot.pitch = 0.0); goes("right", "sidestick_1", Vec3::X, 0.5, 0.6, &|p| p.pilot.roll = 1.0); p.pilot.roll = 0.0;
    let mut set = |what: &str, part: &str, prop: &str, to: f64, way: Vec3| { let before = middle(&p, part); let n = p.a.props.node(prop); n.set(to); p.run(0.3); let by = (middle(&p, part) - before) * 100.0; println!("{what:28} {part:16} right {:5.1} up {:5.1} back {:5.1}   {prop} {:.2}", by.x, by.y, by.z, n.get()); assert!(by.dot(way) > 0.2, "{what}: {part} moved {by:?}") };
    // Covers over the pilots' heads open downwards, and toes push the tops of the pedals forward.
    set("open the fire cover", "Eng1FireCover", "/controls/engines/engine[0]/fire-btn-cover", 1.0, Vec3::NEG_Y); set("open the other", "Eng2FireCover", "/controls/engines/engine[1]/fire-btn-cover", 1.0, Vec3::NEG_Y);
}
