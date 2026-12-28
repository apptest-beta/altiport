//! What a hand meets on the pedestal of the A320: a map of the controls under a grid of rays from the captain's eye, with the levers at several places, and what each says.   node scripts/q.mjs run fgmodel reach
#[path = "../tests/kit/mod.rs"] mod kit;
use glam::Vec3;
use sim::Command::*;
use std::collections::BTreeMap;

fn hit(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (e1, e2) = (b - a, c - a); let p = d.cross(e2); let det = e1.dot(p); if det.abs() < 1e-14 { return None } let s = o - a; let u = s.dot(p) / det; let q = s.cross(e1); let v = d.dot(q) / det; let t = e2.dot(q) / det; (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}
fn main() {
    let mut p = kit::Plane::load("a320", true); p.pilot = sim::Pilot { inside: true, ..Default::default() }; p.run(3.0); let eye = p.a.views().first().map(|v| v.eye.as_vec3()).unwrap();
    for (t, flaps) in [(0.0, 0), (0.625, 1), (1.0, 2)] {
        p.a.command(ThrottleTo(t)); p.a.command(Flaps(flaps)); p.run(2.0); println!("# throttle {t}: levers {:.3} {:.3}, flaps {:.2}", p.a.lever(0), p.a.lever(1), p.a.props.node("/controls/flight/flaps").get());
        let mut seen: BTreeMap<String, (char, usize)> = BTreeMap::new();
        for j in 0..34 { let mut line = String::new(); for i in 0..90 {
            let at = eye + Vec3::new(0.30 + i as f32 * 0.005, -0.50, -0.62 + j as f32 * 0.016); let d = (at - eye).normalize(); let mut best = (3.0f32, None);
            for (part, now) in p.m.parts.iter().zip(&p.m.now) { if !now.visible { continue } let back = now.place.inverse(); if !back.is_finite() { continue } let (o, d) = (back.transform_point3(eye), back.transform_vector3(d)); let mesh = &p.m.meshes[part.mesh]; if mesh.lines { continue }
                for t in mesh.indices.as_chunks::<3>().0 { if let Some(far) = hit(o, d, t.map(|i| Vec3::from(mesh.positions[i as usize]))) && far < best.0 { best = (far, Some((part.name.clone(), if now.clickable { part.control } else { None }))) } } }
            let name = match best.1 { Some((_, Some(c))) => format!("{} = {:?}", p.m.controls[c].name, p.m.describe(&p.a.vm, c)), Some((n, None)) => format!("({n})"), None => "nothing".into() };
            let n = seen.len(); let e = seen.entry(name.clone()).or_insert((if name.starts_with('(') || name == "nothing" { '.' } else { (b'A' + (n % 58) as u8) as char }, 0)); e.1 += 1; line.push(e.0);
        } println!("{line}") }
        for (n, (c, k)) in seen { if c != '.' { println!("  {c} {k:4} {n}") } }
    }
}
