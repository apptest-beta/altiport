//! Presses, turns and releases every control of a cockpit and tells what it changes.   node scripts/q.mjs run fgmodel audit <aircraft> [all]
//! "dead": nothing at all. "only itself": its own switch moves, but nothing else in the aircraft takes notice. Then the parts that look like controls but cannot be used.
#[path = "../tests/kit/mod.rs"] mod kit;
use fdm::{Kind, Node};
use fgmodel::{Button, Moves};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};
fn walk(n: &Node, out: &mut Vec<Node>) { for c in n.children() { let name = c.name(); if matches!(name.as_str(), "fdm-initialized" | "binding" | "bindings" | "input" | "timers") { continue } if c.has_value() { out.push(c.clone()) } walk(&c, out) } }
fn look(all: &[Node]) -> Vec<(f64, String)> { all.iter().map(|n| if n.kind() == Kind::Text { (0.0, n.str()) } else { (n.get(), String::new()) }).collect() }
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let every = a.iter().any(|s| s == "all"); let mut p = kit::Plane::load(&a[0], true); p.run(6.0);
    let mut all = vec![]; walk(&p.a.props.node("/"), &mut all); all.retain(|n| { let p = n.path(); !p.starts_with("/sim/model") && !p.starts_with("/instrumentation/clock") && !p.starts_with("/environment") });
    // What moves by itself is left out.
    let mut restless = BTreeSet::new(); let mut was = look(&all); for _ in 0..4 { p.run(0.5); let now = look(&all); for (i, (x, y)) in was.iter().zip(&now).enumerate() { if x != y { restless.insert(i); } } was = now }
    println!("{}: {} controls, {} values, {} of them restless", a[0], p.m.controls.len(), all.len(), restless.len()); let (mut dead, mut own, mut good) = (vec![], vec![], 0);
    for c in 0..p.m.controls.len() {
        let about = p.m.describe(&p.a.vm, c).unwrap_or_default().replace('\n', " "); let name = p.m.controls[c].name.clone(); if p.m.controls[c].moves != Moves::Other { good += 1; continue } let mut hit: BTreeMap<usize, String> = BTreeMap::new();
        let shown = p.m.parts.iter().zip(&p.m.now).any(|(q, n)| q.control == Some(c) && n.clickable); let before = look(&all); let seen = |p: &kit::Plane, hit: &mut BTreeMap<usize, String>, before: &[(f64, String)]| { let _ = p; for (i, (x, y)) in before.iter().zip(&look(&all)).enumerate() { if x != y && !restless.contains(&i) { hit.entry(i).or_insert_with(|| if y.1.is_empty() && x.1.is_empty() { format!("{:.4}>{:.4}", x.0, y.0) } else { format!("{}>{}", x.1, y.1) }); } } };
        if p.m.controls[c].turns { p.m.turn(&p.a.vm, c, 2.0, false); p.run(0.2); seen(&p, &mut hit, &before); p.m.turn(&p.a.vm, c, -2.0, false); p.run(0.1) }
        for b in [Button::Left, Button::Middle] { let before = look(&all); p.m.press(&p.a.vm, c, b, false); p.run(0.05); seen(&p, &mut hit, &before); p.m.release(&p.a.vm, c, b); p.run(0.25); seen(&p, &mut hit, &before); if b == Button::Left && !hit.is_empty() && !p.m.controls[c].turns { p.m.press(&p.a.vm, c, b, false); p.m.release(&p.a.vm, c, b); p.run(0.15) } if !hit.is_empty() { break } }
        let what: Vec<String> = hit.iter().take(6).map(|(i, v)| format!("{} {v}", all[*i].path())).collect(); let line = format!("  {name} [{about}]{} {}", if shown { "" } else { " (not showing)" }, what.join(", "));
        if hit.is_empty() { dead.push(line) } else if hit.len() == 1 { own.push(line) } else { good += 1; if every { println!("good {line}") } }
    }
    println!("{good} work, {} only move themselves, {} are dead", own.len(), dead.len()); println!("DEAD"); for l in &dead { println!("{l}") } println!("ONLY THEMSELVES"); for l in &own { println!("{l}") }
    // Small solid parts in the cockpit that nothing can be done with.
    println!("NOT CLICKABLE"); let mut names: BTreeMap<String, usize> = BTreeMap::new(); let eye = p.a.views().first().map(|v| v.eye).unwrap_or_default(); let eye = Vec3::new(eye.x as f32, eye.y as f32, eye.z as f32);
    for (q, n) in p.m.parts.iter().zip(&p.m.now) { let m = &p.m.meshes[q.mesh]; if !n.visible || q.text.is_some() || q.control.is_some() || m.lines || m.positions.is_empty() { continue } let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for v in &m.positions { let v = n.place.transform_point3(Vec3::from(*v)); lo = lo.min(v); hi = hi.max(v) } if (hi - lo).max_element() < 0.09 && ((lo + hi) / 2.0).distance(eye) < 2.2 { *names.entry(q.name.clone()).or_default() += 1 } }
    println!("{} small parts: {}", names.values().sum::<usize>(), names.keys().cloned().collect::<Vec<_>>().join(" "));
}
