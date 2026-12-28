//! Which parts of the three aircraft count as glass, and how large they are: rain falls on windows, not on dials.
mod kit;
#[test]
fn windows_and_dials() {
    for id in ["c172p", "dr400", "dhc6"] {
        let p = kit::Plane::load(id, true);
        for q in p.m.parts.iter().filter(|q| q.text.is_none() && q.material.effect.as_ref().is_some_and(|e| e.contains("glass"))) {
            let (mut lo, mut hi) = (glam::Vec3::MAX, glam::Vec3::MIN); for v in &p.m.meshes[q.mesh].positions { let v = glam::Vec3::from(*v); lo = lo.min(v); hi = hi.max(v) }
            println!("GLASS {id} {:30} {:.2} m {:?} at {:.1}", q.name, (hi - lo).max_element(), q.material.effect.as_ref().unwrap(), (hi + lo) * 0.5);
        }
    }
}
