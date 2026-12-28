//! Draws the pedestal of an aircraft without the graphics card and says where its levers stand.   node scripts/q.mjs run fgmodel levers [part of a name ...]
#[path = "../tests/kit/mod.rs"] mod kit;
use glam::{Mat3, Vec2, Vec3};
use sim::Command::*;
use std::collections::HashMap;

const W: usize = 720; const H: usize = 640;
fn draw(p: &kit::Plane, target: Vec3, from: Vec3, pictures: &mut HashMap<usize, image::RgbaImage>) -> image::RgbImage {
    let m = &p.m; let f = (target - from).normalize(); let r = f.cross(Vec3::Y).normalize(); let u = r.cross(f); let mut z = vec![f32::MAX; W * H]; let mut out = image::RgbImage::from_pixel(W as u32, H as u32, image::Rgb([90, 110, 130])); let k = H as f32 * 1.35;
    for (part, now) in m.parts.iter().zip(&m.now) {
        let mesh = &m.meshes[part.mesh]; if !now.visible || part.text.is_some() || mesh.lines { continue } let mat = now.material.as_ref().unwrap_or(&part.material); if mat.alpha < 0.5 { continue } let turn = Mat3::from(now.place.matrix3);
        let at: Vec<Vec3> = mesh.positions.iter().map(|&q| { let d = now.place.transform_point3(q.into()) - from; Vec3::new(d.dot(r), d.dot(u), d.dot(f)) }).collect(); if at.iter().all(|q| q.z < 0.05 || q.z > 2.5) { continue }
        if let Some(t) = mat.texture { pictures.entry(t).or_insert_with(|| image::ImageReader::open(&m.textures[t]).unwrap().with_guessed_format().unwrap().decode().unwrap().into_rgba8()); } let picture = mat.texture.map(|t| &pictures[&t]);
        for t in mesh.indices.as_chunks::<3>().0 { let q = t.map(|i| at[i as usize]); if q.iter().any(|q| q.z < 0.05) { continue } let s = q.map(|q| Vec2::new(W as f32 / 2.0 + q.x / q.z * k, H as f32 / 2.0 - q.y / q.z * k)); let area = (s[1] - s[0]).perp_dot(s[2] - s[0]); if area.abs() < 1e-6 { continue }
            let lo = s[0].min(s[1]).min(s[2]).max(Vec2::ZERO); let hi = s[0].max(s[1]).max(s[2]); let n = t.map(|i| turn * Vec3::from(mesh.normals[i as usize])); let uv = t.map(|i| mesh.uvs.get(i as usize).map_or(Vec2::ZERO, |u| now.uv.transform_point2(Vec2::from(*u))));
            for y in lo.y as usize..=(hi.y.max(0.0) as usize).min(H - 1) { for x in lo.x as usize..=(hi.x.max(0.0) as usize).min(W - 1) { let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5); let e = |a: Vec2, b: Vec2| (b - a).perp_dot(c - a) / area; let w = [e(s[1], s[2]), e(s[2], s[0]), e(s[0], s[1])]; if w.iter().any(|&w| w < 0.0) { continue }
                let iz = w[0] / q[0].z + w[1] / q[1].z + w[2] / q[2].z; let d = 1.0 / iz; if d >= z[y * W + x] { continue } let v = (uv[0] * w[0] / q[0].z + uv[1] * w[1] / q[1].z + uv[2] * w[2] / q[2].z) * d; let mut colour = mat.diffuse;
                if let Some(t) = picture { let g = |v: f32, n: u32| ((v.rem_euclid(1.0) * n as f32) as u32).min(n - 1); let px = t.get_pixel(g(v.x, t.width()), g(1.0 - (1.0 - v.y), t.height())); if px[3] < 100 { continue } colour = Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32) / 255.0 }
                z[y * W + x] = d; let n = (n[0] * w[0] + n[1] * w[1] + n[2] * w[2]).normalize_or(Vec3::Y); let l = 0.45 + 0.55 * n.dot(Vec3::new(-0.3, 0.8, 0.5).normalize()).abs(); let c = colour * l * 1.5; out.put_pixel(x as u32, y as u32, image::Rgb(c.to_array().map(|c| (c * 255.0).min(255.0) as u8))) } } }
    } out
}
/// Every panel once, from about where the pilots' eyes are. The numbers are body axes, metres from the captain's eye.
fn panels(p: &mut kit::Plane) {
    let eye = p.a.views().first().map(|v| v.eye.as_vec3()).unwrap(); println!("# eye {eye:?}"); let mut pictures = HashMap::new(); let mut all = image::RgbImage::new(W as u32 * 4, H as u32 * 2);
    for (i, (t, f)) in [([0.52, -0.22, -0.72], [0.30, 0.02, -0.25]), ([0.80, -0.22, -0.72], [0.62, 0.02, -0.25]), ([0.0, -0.42, -0.70], [0.0, -0.10, 0.0]), ([0.50, -0.45, -0.70], [0.42, -0.10, -0.05]), ([0.53, 0.55, -0.15], [0.53, -0.15, 0.25]), ([0.53, 0.55, 0.30], [0.53, -0.15, 0.35]), ([-0.35, -0.45, -0.35], [0.0, 0.0, 0.15]), ([0.53, -0.55, 0.15], [0.45, 0.10, 0.45])].into_iter().enumerate() {
        let s = draw(p, eye + Vec3::from(t), eye + Vec3::from(f), &mut pictures); image::imageops::replace(&mut all, &s, (i % 4 * W) as i64, (i / 4 * H) as i64) }
    all.save("target/small/panels.png").unwrap();
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("panels") { let mut p = kit::Plane::load("a320", true); p.pilot = sim::Pilot { inside: true, ..Default::default() }; p.run(6.0); for q in &p.m.problems { println!("# problem {q}") } panels(&mut p); return }
    let mut names: Vec<String> = std::env::args().skip(1).collect(); if names.is_empty() { names = ["thr_l_body", "thr_r_body", "rev_l", "FlapsLever", "FlapsLever_low", "SpdBrk"].map(String::from).to_vec() }
    let mut p = kit::Plane::load("a320", true); p.pilot = sim::Pilot { inside: true, ..Default::default() }; p.run(3.0);
    let middle = |p: &kit::Plane, name: &str| { let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for (part, now) in p.m.parts.iter().zip(&p.m.now).filter(|(q, _)| q.name == name) { for v in &p.m.meshes[part.mesh].positions { let v = now.place.transform_point3((*v).into()); lo = lo.min(v); hi = hi.max(v) } } ((lo + hi) / 2.0, hi) };
    let target = middle(&p, "thr_l_body").0 + Vec3::new(0.02, -0.02, 0.12); let mut pictures = HashMap::new(); let mut shots = vec![];
    let show = |p: &mut kit::Plane, what: &str, shots: &mut Vec<image::RgbImage>, pictures: &mut HashMap<usize, image::RgbaImage>| { p.run(1.5); println!("# {what}"); for w in ["/controls/engines/engine[0]/throttle", "/systems/fadec/control-1/lever/angle", "/controls/cockpit/throttle-lever[0]", "/controls/cockpit/reverse-lever[0]", "/controls/flight/flaps", "/controls/flight/flaps-input", "/controls/cockpit/flaps-lever-rotate", "/controls/cockpit/flaps-lever-translate-pos"] { print!("  {} {:.3}", w.rsplit('/').next().unwrap(), p.a.props.node(w).get()) } println!();
        for n in &names { let (mid, top) = middle(p, n); println!("  {n:16} middle {:6.3} {:6.3} {:6.3}   top {:6.3}", mid.x, mid.y, mid.z, top.y) } shots.push(draw(p, target, target + Vec3::new(-0.38, 0.42, 0.42), pictures)) };
    show(&mut p, "as placed", &mut shots, &mut pictures);
    for (t, f) in [(0.5, 1), (0.8, 1), (1.0, 1), (0.0, 1)] { p.a.command(ThrottleTo(t)); p.a.command(Flaps(f)); show(&mut p, &format!("throttle {t}, flaps one further"), &mut shots, &mut pictures) }
    let mut all = image::RgbImage::new(W as u32 * 3, H as u32 * 2); for (i, s) in shots.iter().take(6).enumerate() { image::imageops::replace(&mut all, s, (i % 3 * W) as i64, (i / 3 * H) as i64) } all.save("target/small/levers.png").unwrap();
}
