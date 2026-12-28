//! What the outside of the Cessna is painted with, and whether another scheme changes it.
mod kit;

fn worn(p: &kit::Plane, part: &str) -> String {
    let i = (0..p.m.parts.len()).find(|&i| p.m.parts[i].name == part && p.m.now[i].visible).unwrap_or_else(|| panic!("no {part}"));
    let m = p.m.now[i].material.as_ref().unwrap_or(&p.m.parts[i].material);
    let file = m.texture.map(|t| p.m.textures[t].to_string_lossy().replace('\\', "/")).unwrap_or_default();
    println!("{part}: {file}\n    alpha {} diffuse {:?} emission {:?} specular {:?} {} effect {:?} maps {:?} cutout {:?} glow {:?}", m.alpha, m.diffuse, m.emission, m.specular, m.shininess, m.effect, m.maps.iter().map(|x| (x.0.clone(), p.m.textures[x.1].file_name().unwrap().to_owned())).collect::<Vec<_>>(), m.cutout, m.glow);
    file
}
#[test]
fn another_scheme_changes_the_paint() {
    let mut p = kit::Plane::load("c172p", true); p.run(1.0);
    for part in ["fuselage", "wing_left", "LeftWheel"] { worn(&p, part); }
    p.a.paint("OH-CTL (HD livery)"); p.run(1.0);
    for part in ["fuselage", "wing_left"] { let f = worn(&p, part); assert!(f.contains("OH-CTL"), "{part} wears {f}"); }
}

/// Prints whatever is drawn at least two metres long: a second skin over the paint would show up here.
#[test]
fn large_parts() {
    let mut p = kit::Plane::load("c172p", true); p.run(1.0);
    for (q, n) in p.m.parts.iter().zip(&p.m.now).filter(|(q, n)| n.visible && q.text.is_none()) {
        let (mut lo, mut hi) = (glam::Vec3::MAX, glam::Vec3::MIN); for v in &p.m.meshes[q.mesh].positions { let v = glam::Vec3::from(*v); lo = lo.min(v); hi = hi.max(v) }
        if (hi - lo).max_element() < 1.2 && !q.name.contains("Wheel") { continue }
        let m = n.material.as_ref().unwrap_or(&q.material); let mesh = &p.m.meshes[q.mesh];
        let near = mesh.uvs.iter().fold((f32::MAX, f32::MIN), |a, u| (a.0.min(u[0]), a.1.max(u[0])));
        println!("{:28} {:.1} m, alpha {:.2}, no shadow {}, {} of {} uv, u {:.2}..{:.2}, {:?}, {:?}", q.name, (hi - lo).max_element(), m.alpha, m.no_shadow, mesh.uvs.len(), mesh.positions.len(), near.0, near.1, m.texture.map(|t| p.m.textures[t].file_name().unwrap().to_owned()), m.effect);
    }
}

/// Windows seen from outside are clear glass, not green paint.
#[test]
fn windows_are_glass() {
    let mut p = kit::Plane::load("c172p", true); p.m.update(1.0 / 60.0, glam::Vec3::new(0.0, 3.0, 12.0));
    for (q, n) in p.m.parts.iter().zip(&p.m.now).filter(|(q, _)| q.name.contains("glas") || q.name.contains("window")) { let m = n.material.as_ref().unwrap_or(&q.material); println!("{:32} shown {} alpha {:.2} diffuse {:.2} two-sided {} {:?}", q.name, n.visible, m.alpha, m.diffuse, m.two_sided, m.effect); }
    for part in ["glas", "leftwindow", "rightwindow"] { let i = p.m.parts.iter().position(|q| q.name == part).unwrap(); let m = p.m.now[i].material.as_ref().unwrap_or(&p.m.parts[i].material); assert!(m.effect.as_ref().is_some_and(|e| e.contains("glass")), "{part} is {:?}", m.effect); }
}
