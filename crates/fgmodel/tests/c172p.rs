//! Loads the real Cessna with its systems running and checks that the model follows them.
use fgmodel::{Button, Model, Now};
use fgsys::Aircraft;
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (400.0, [0.0, 0.0, 1.0]) } }

fn cessna(running: bool) -> (Aircraft, Model) {
    let kind = sim::aircraft("c172p");
    let mut a = Aircraft::load(&sim::root().join(kind.dir), kind.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&sim::Placement { lat: 45.7, lon: 6.5, alt_m: 400.0, heading: 40.0, airspeed_kt: 0.0, on_ground: true, engines_running: running, fuel: 0.6 }).unwrap();
    let start = std::time::Instant::now();
    let m = Model::load(&a.props, &a.paths, &a.model()).unwrap();
    println!("model loaded in {:?}", start.elapsed());
    (a, m)
}

#[test]
fn loads_everything() {
    let (_, m) = cessna(false);
    let visible = m.now.iter().filter(|n| n.visible).count();
    let triangles = |all: bool| m.parts.iter().zip(&m.now).filter(|(p, n)| p.text.is_none() && (all || n.visible)).map(|(p, _)| m.meshes[p.mesh].indices.len() / 3).sum::<usize>();
    println!("{} parts ({visible} shown), {} meshes, {} triangles ({} shown), {} textures, {} controls, {} lamps, {} glows", m.parts.len(), m.meshes.len(), triangles(true), triangles(false), m.textures.len(), m.controls.len(), m.lamps.len(), m.glows.len());
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for (p, n) in m.parts.iter().zip(&m.now).filter(|(p, n)| n.visible && p.text.is_none()) {
        for v in &m.meshes[p.mesh].positions { let v = n.place.transform_point3(Vec3::from(*v)); lo = lo.min(v); hi = hi.max(v) }
    }
    println!("from {lo:.2} to {hi:.2}");
    let mut effects = BTreeMap::new();
    for p in &m.parts { *effects.entry(p.material.effect.clone().unwrap_or("-".into())).or_insert(0) += 1 }
    println!("{effects:?}");
    for p in &m.problems { println!("  {p}") }
    // Wingspan 11.0 m, length 8.3 m, height 2.7 m.
    let size = hi - lo;
    assert!((size.x - 11.0).abs() < 0.4 && (size.z - 8.3).abs() < 0.8, "{size}");
    assert!(m.parts.len() > 500 && m.textures.len() > 40 && m.controls.len() > 80);
}

#[test]
fn follows_the_aircraft() {
    let (mut a, mut m) = cessna(true);
    let eye = Vec3::new(-0.2, 0.6, 0.3);
    let (pilot, air, clock) = (sim::Pilot { inside: true, ..Default::default() }, sim::Air::default(), sim::Clock::default());
    let step = |a: &mut Aircraft, m: &mut Model, pilot: &sim::Pilot, seconds: f64| for _ in 0..(seconds * 60.0) as u32 { a.update(pilot, &air, &clock, 1.0 / 60.0); m.update(1.0 / 60.0, eye) };
    step(&mut a, &mut m, &pilot, 1.0);
    let check = |m: &Model, before: &[Now], what: &str, wanted: &[&str]| {
        let moved: BTreeSet<&str> = m.parts.iter().zip(&m.now).zip(before).filter(|((_, n), b)| n.visible && !n.place.abs_diff_eq(b.place, 2e-3)).map(|((p, _), _)| p.name.as_str()).collect();
        for w in wanted { assert!(moved.contains(w), "{what} did not move {w}, only {moved:?}") }
    };
    let before = m.now.clone();
    step(&mut a, &mut m, &pilot, 0.1);
    check(&m, &before, "the running engine", &["Propeller.Fast", "Spinner"]);
    for (command, wanted) in [
        (sim::Command::Flaps(2), &["flaps", "FlapSwitch", "FlapPos"][..]),
        (sim::Command::ThrottleTo(1.0), &["Throttle", "Needle", "NoseWheelStrut"]),
        (sim::Command::MixtureTo(0.5), &["Mixture"]),
        (sim::Command::TrimPitch(0.5), &["elevatortrim", "ElevatorTrimPos"]),
    ] {
        let before = m.now.clone();
        a.command(command);
        step(&mut a, &mut m, &pilot, 4.0);
        check(&m, &before, &format!("{command:?}"), wanted);
    }
    let before = m.now.clone();
    step(&mut a, &mut m, &sim::Pilot { roll: 1.0, pitch: 1.0, yaw: 1.0, ..pilot }, 0.2);
    check(&m, &before, "the yoke", &["LeftYoke", "RightYoke", "elevatorleft", "leftaileron", "rightaileron", "rudder_1", "LeftPedal"]);
    let start = std::time::Instant::now();
    for _ in 0..200 { m.update(1.0 / 60.0, eye) }
    println!("update takes {:?}", start.elapsed() / 200);
}

#[test]
fn takes_clicks() {
    let (a, mut m) = cessna(true);
    let find = |m: &Model, name: &str| m.controls.iter().position(|c| c.name == name).unwrap_or_else(|| panic!("no control '{name}'"));
    let light = find(&m, "Landing light switch");
    let on = a.props.node("/controls/lighting/landing-lights");
    let before = on.bool();
    m.press(&a.vm, light, Button::Left, false);
    m.release(&a.vm, light, Button::Left);
    assert_ne!(before, on.bool());
    println!("{:?}", m.describe(&a.vm, light));
    // The altimeter's setting knob turns with the wheel, both ways.
    let setting = a.props.node("/instrumentation/altimeter/setting-inhg");
    let knob = (0..m.controls.len()).find(|&i| m.describe(&a.vm, i).is_some_and(|d| d.starts_with("Altimeter"))).unwrap();
    let start = setting.get();
    m.turn(&a.vm, knob, 5.0, false);
    let up = setting.get();
    m.turn(&a.vm, knob, -5.0, false);
    println!("{start:.2} {up:.2} {:.2}", setting.get());
    assert!((up - start).abs() > 0.03 && (setting.get() - start).abs() < 1e-6);
}
