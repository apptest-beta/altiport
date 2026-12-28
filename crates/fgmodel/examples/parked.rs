//! Makes light copies of the aircraft for the aprons: what can be seen from outside, engine off, in one file with its pictures.
//!   node scripts/q.mjs run fgmodel parked [aircraft [paint number]]
//!   … parked buildings <airport>   and   … parked ramp   for what FlightGear's scenery library has: buildings, and vehicles for the apron.
//! Everything still comes from the FlightGear authors' own models; nothing is drawn anew. Files go to assets/scenery/parked.
#[path = "../tests/kit/mod.rs"] mod kit;
use fgmodel::{Material, ac3d};
use glam::{Mat3, Quat, Vec2, Vec3};
use image::{RgbaImage, imageops::{self, FilterType}};
use std::{collections::HashMap, io::Write};

/// Aircraft and paint scheme, by its place in the list of `sim`.
const FLEET: &[(&str, usize)] = &[("c172p", 0), ("c172p", 1), ("c172p", 3), ("c172p", 5), ("dr400", 0), ("pc6", 0), ("pc6", 1), ("dhc6", 0), ("dhc6", 1), ("a320", 0), ("a320", 1), ("a320", 2), ("a320", 3)];
const TWO_SIDED: u32 = 1; const HOLES: u32 = 2; const GLASS: u32 = 4;
#[derive(Clone, Copy)] struct Corner { at: Vec3, normal: Vec3, uv: Vec2 }
struct Piece { mat: Material, holes: bool, two_sided: bool, corners: Vec<Corner>, tri: Vec<[u32; 3]>, seen: Vec<bool> }
#[derive(Default)] struct Group { flags: u32, texture: u32, corners: Vec<(Corner, Vec3)>, tri: Vec<u32> }

fn alpha(t: &RgbaImage, uv: Vec2) -> u8 { let at = |v: f32, n: u32| ((v.rem_euclid(1.0) * n as f32) as u32).min(n - 1); t.get_pixel(at(uv.x, t.width()), at(uv.y, t.height()))[3] }
fn linear(c: Vec3) -> Vec3 { Vec3::from_array(c.to_array().map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) })) }

/// Calls `f` with place and depth for every pixel of a triangle, seen along z.
fn pixels(p: [Vec3; 3], size: usize, mut f: impl FnMut(usize, f32, Vec3)) {
    let area = (p[1] - p[0]).truncate().perp_dot((p[2] - p[0]).truncate()); if area.abs() < 1e-9 { return }
    let lo = p[0].min(p[1]).min(p[2]).max(Vec3::ZERO); let hi = p[0].max(p[1]).max(p[2]);
    for y in lo.y as usize..=(hi.y as usize).min(size - 1) { for x in lo.x as usize..=(hi.x as usize).min(size - 1) {
        let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5); let e = |a: Vec3, b: Vec3| (b.truncate() - a.truncate()).perp_dot(q - a.truncate()) / area;
        let w = Vec3::new(e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1])); if w.min_element() >= 0.0 { f(y * size + x, w.x * p[0].z + w.y * p[1].z + w.z * p[2].z, w) }
    } }
}

/// How high a parked aircraft's highest point is above its lowest.
fn height(file: &str) -> f32 { let b = std::fs::read(sim::root().join("assets/scenery").join(file)).unwrap(); f32::from_le_bytes(b[24..28].try_into().unwrap()) }
/// `way`: parked, moving (nothing in front of the wheels) or flying, with the wheels away.
fn bake(id: &str, paint: usize, way: &str) {
    let up = way == "flying";
    let begun = std::time::Instant::now(); let kind = sim::aircraft(id); let paint_name = kind.paints.get(paint).map_or("as painted", |p| p.0);
    let mut p = kit::Plane::load(id, false); p.a.paint(paint_name); p.pilot = sim::Pilot { inside: false, ..Default::default() };
    if way == "moving" { p.a.props.node("/services/chocks/enable").set_bool(false) }
    if up {
        p.a.place(&sim::Placement { lat: 45.7, lon: 6.5, alt_m: 3000.0, heading: 40.0, airspeed_kt: 240.0, on_ground: false, engines_running: true, fuel: 0.5 }).unwrap(); p.pilot.throttle = Some(0.6); let gear = p.a.props.node("/gear/gear[0]/position-norm"); p.run(4.0);
        if gear.get() > 0.5 { p.a.command(sim::Command::Gear) } for _ in 0..30 { p.pilot.inside = false; p.run(1.0) } println!("in the air at {:.0} kt, wheels at {:.2}", p.a.flight().ias_kt, gear.get()); assert!(gear.get() < 0.01);
    }
    for _ in 0..240 { p.a.update(&p.pilot, &sim::Air::default(), &sim::Clock::default(), 1.0 / 60.0); p.m.update(1.0 / 60.0, Vec3::new(9.0, 3.0, -14.0)) }
    // A tail-wheel aircraft sits nose up.
    let sit = if up { Quat::IDENTITY } else { Quat::from_rotation_x(p.a.props.node("/orientation/pitch-deg").get().to_radians() as f32) };
    let m = &p.m; let mut pictures: HashMap<usize, RgbaImage> = HashMap::new(); let mut pieces: Vec<Piece> = vec![];
    let look = |i: usize| -> Material { m.now[i].material.clone().unwrap_or_else(|| m.parts[i].material.clone()) };
    for (i, (part, now)) in m.parts.iter().zip(&m.now).enumerate() {
        let mesh = &m.meshes[part.mesh]; if !now.visible || part.text.is_some() || mesh.lines || mesh.indices.is_empty() { continue }
        let mat = look(i); if mat.alpha < 0.06 { continue } let place = now.place; let turn = Mat3::from(place.matrix3);
        if let Some(t) = mat.texture { pictures.entry(t).or_insert_with(|| image::ImageReader::open(&m.textures[t]).unwrap().with_guessed_format().unwrap().decode().unwrap().into_rgba8()); }
        let corners: Vec<Corner> = (0..mesh.positions.len()).map(|k| Corner { at: sit * place.transform_point3(mesh.positions[k].into()), normal: (sit * (turn * Vec3::from(mesh.normals[k]))).normalize_or(Vec3::Y), uv: mesh.uvs.get(k).map_or(Vec2::ZERO, |u| now.uv.transform_point2(Vec2::from(*u))) }).collect();
        let tri: Vec<[u32; 3]> = mesh.indices.as_chunks::<3>().0.to_vec();
        // Letters and grilles are pictures with holes; windows are see-through all over.
        let (mut none, mut half, mut all) = (0, 0, 0);
        if let Some(t) = mat.texture { let t = &pictures[&t]; for q in tri.iter().step_by((tri.len() / 400).max(1)) { let [a, b, c] = q.map(|k| corners[k as usize].uv); for u in 0..8 { for v in 0..8 - u { match alpha(t, a + (b - a) * (u as f32 + 0.33) / 8.0 + (c - a) * (v as f32 + 0.33) / 8.0) { 0..=25 => none += 1, 26..=229 => half += 1, _ => all += 1 } } } } }
        if none > 0 && half + all == 0 { continue }
        let holes = none * 100 > none + half + all && half < (none + all) / 3;
        pieces.push(Piece { holes, two_sided: mat.two_sided, mat, seen: vec![false; tri.len()], corners, tri });
    }
    pack(pieces, pictures, &format!("{id}-{paint} ({paint_name})"), &format!("{way}/{id}-{paint}.bin"), None, begun);
}
/// Leaves out what cannot be seen from outside and writes the rest. Buildings stand on their own zero, everything else on its lowest point.
fn pack(mut pieces: Vec<Piece>, pictures: HashMap<usize, RgbaImage>, title: &str, file: &str, glow: Option<HashMap<usize, RgbaImage>>, begun: std::time::Instant) {
    let building = glow.is_some();
    let glassy = |q: &Piece| { let mat = &q.mat; mat.effect.as_ref().is_some_and(|e| e.contains("glass")) || mat.alpha < 0.95 || !q.holes && mat.texture.is_some_and(|t| { let t = &pictures[&t]; let n = q.tri.len(); q.tri.iter().step_by((n / 200).max(1)).filter(|k| { let u = k.iter().map(|&c| q.corners[c as usize].uv).sum::<Vec2>() / 3.0; alpha(t, u) < 200 }).count() * 2 > n.div_ceil((n / 200).max(1)) }) };
    let glass: Vec<bool> = pieces.iter().map(glassy).collect();
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for q in &pieces { for c in &q.corners { lo = lo.min(c.at); hi = hi.max(c.at) } }
    let before: usize = pieces.iter().map(|q| q.tri.len()).sum();

    // Looked at from all round and from above, whatever is never in front is the cabin, the engine and the linings: it stays at home.
    const SIZE: usize = 1500; const VIEWS: usize = 90; let mid = (lo + hi) / 2.0; let scale = SIZE as f32 * 0.98 / (hi - lo).length();
    let near = if building { 1.6 } else { 0.012 * scale };
    for v in 0..VIEWS {
        let y = 1.0 - 1.35 * (v as f32 + 0.5) / VIEWS as f32; let a = v as f32 * 2.399_963; let r = (1.0 - y * y).max(0.0).sqrt(); let from = Vec3::new(a.cos() * r, y, a.sin() * r);
        let turn = Quat::from_rotation_arc(from, Vec3::Z); let to = |c: &Corner| (turn * (c.at - mid)) * scale + Vec3::new(SIZE as f32 / 2.0, SIZE as f32 / 2.0, 0.0);
        let mut depth = vec![f32::MIN; SIZE * SIZE];
        for pass in 0..2 { for q in &mut pieces {
            let mat = &q.mat; let t = if q.holes { mat.texture.map(|t| &pictures[&t]) } else { None };
            for k in 0..q.tri.len() {
                if pass == 1 && q.seen[k] { continue } let c = q.tri[k].map(|i| q.corners[i as usize]); let s = [to(&c[0]), to(&c[1]), to(&c[2])];
                if !q.two_sided && (s[1] - s[0]).cross(s[2] - s[0]).z <= 0.0 { continue }
                let solid = |w: Vec3| t.is_none_or(|t| alpha(t, c[0].uv * w.x + c[1].uv * w.y + c[2].uv * w.z) > 127); let mut seen = false;
                pixels(s, SIZE, |at, z, w| if pass == 0 { if z > depth[at] && solid(w) { depth[at] = z } } else if z > depth[at] - near && solid(w) { seen = true });
                if pass == 1 { q.seen[k] = seen }
            }
        } }
    }
    // Slivers between the pixels were missed; whatever touches something seen comes along.
    for q in &mut pieces {
        let key = |v: Vec3| (v * 2000.0).as_ivec3().to_array(); let near: std::collections::HashSet<_> = q.tri.iter().zip(&q.seen).filter(|(_, s)| **s).flat_map(|(t, _)| t.map(|i| key(q.corners[i as usize].at))).collect();
        for (t, s) in q.tri.iter().zip(&mut q.seen) { *s = *s || t.iter().any(|&i| near.contains(&key(q.corners[i as usize].at))) }
    }
    // In flight the place of the wheels is counted down from the top of the fin.
    let foot = if building || file.starts_with("boats/") || file.starts_with("land/") { Vec3::ZERO } else if let Some(name) = file.strip_prefix("flying/") { Vec3::Y * (hi.y - height(&format!("parked/{name}"))) } else { Vec3::Y * lo.y }; let mut groups: Vec<Group> = vec![]; let mut used: Vec<usize> = vec![];
    for (q, &glass) in pieces.iter().zip(&glass) {
        if !q.seen.iter().any(|s| *s) { continue } let mat = &q.mat;
        // Seen from the apron a window is a dark mirror; what is behind it has been left out.
        let texture = if glass { u32::MAX } else { mat.texture.map_or(u32::MAX, |t| used.iter().position(|&u| u == t).unwrap_or_else(|| { used.push(t); used.len() - 1 }) as u32) };
        let flags = q.two_sided as u32 * TWO_SIDED + if glass { GLASS } else if q.holes { HOLES } else { 0 }; let colour = if glass { Vec3::new(0.018, 0.022, 0.026) } else { linear(mat.diffuse) };
        let g = groups.iter().position(|g| g.flags == flags && g.texture == texture).unwrap_or_else(|| { groups.push(Group { flags, texture, ..Default::default() }); groups.len() - 1 }); let g = &mut groups[g]; let mut moved = HashMap::new();
        for (t, _) in q.tri.iter().zip(&q.seen).filter(|(_, s)| **s) { for &i in t { let c = q.corners[i as usize]; let n = *moved.entry(i).or_insert_with(|| { g.corners.push((Corner { at: c.at - foot, ..c }, colour)); g.corners.len() as u32 - 1 }); g.tri.push(n) } }
    }
    let mut out: Vec<u8> = vec![]; let int = |o: &mut Vec<u8>, v: u32| o.extend(v.to_le_bytes()); let real = |o: &mut Vec<u8>, v: &[f32]| for f in v { o.extend(f.to_le_bytes()) };
    out.extend(if building { b"PARKED02" } else { b"PARKED01" }); real(&mut out, &(lo - foot).to_array()); real(&mut out, &(hi - foot).to_array()); int(&mut out, groups.len() as u32);
    for g in &groups { for v in [g.flags, g.texture, g.corners.len() as u32, g.tri.len() as u32] { int(&mut out, v) } for (c, k) in &g.corners { real(&mut out, &c.at.to_array()); real(&mut out, &c.normal.to_array()); real(&mut out, &c.uv.to_array()); real(&mut out, &k.to_array()) } for &i in &g.tri { int(&mut out, i) } }
    int(&mut out, used.len() as u32);
    // The more of the aircraft a picture covers, the finer it stays.
    let area = |n: usize| groups.iter().filter(|g| g.texture == n as u32).flat_map(|g| g.tri.as_chunks::<3>().0.iter().map(|t| { let [a, b, c] = t.map(|i| g.corners[i as usize].0.at); (b - a).cross(c - a).length() / 2.0 })).sum::<f32>();
    for (n, &t) in used.iter().enumerate() {
        let full = &pictures[&t]; let most = match area(n) { _ if building => 2048.0, a if a > 1000.0 => 2048.0, a if a > 8.0 => 1024.0, a if a > 1.0 => 512.0, _ => 256.0 }; let k = (most / full.width().max(full.height()) as f32).min(1.0); let small = if k < 1.0 { imageops::resize(full, (full.width() as f32 * k) as u32, (full.height() as f32 * k) as u32, FilterType::Triangle) } else { full.clone() };
        let mut file = std::io::Cursor::new(vec![]); let holes = groups.iter().any(|g| g.texture == n as u32 && g.flags & HOLES != 0);
        if holes { small.write_to(&mut file, image::ImageFormat::Png).unwrap() } else { image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 88).encode_image(&image::DynamicImage::ImageRgba8(small).into_rgb8()).unwrap() }
        let file = file.into_inner(); int(&mut out, file.len() as u32); out.extend(file)
    }
    // The pictures once more, as they shine at night: nothing where nothing shines.
    if let Some(glow) = &glow { for t in &used { let mut file = std::io::Cursor::new(vec![]); if let Some(p) = glow.get(t) { let p = imageops::resize(p, p.width() / 2, p.height() / 2, FilterType::Triangle); image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 85).encode_image(&image::DynamicImage::ImageRgba8(p).into_rgb8()).unwrap() } let file = file.into_inner(); int(&mut out, file.len() as u32); out.extend(file) } }
    let kept: usize = groups.iter().map(|g| g.tri.len() / 3).sum(); let to = sim::root().join("assets/scenery").join(file); std::fs::create_dir_all(to.parent().unwrap()).unwrap(); std::fs::File::create(to).unwrap().write_all(&out).unwrap();
    println!("{title}: {kept} of {before} triangles, {} groups, {} pictures, {:.1} MB, {:.1} x {:.1} x {:.1} m, {:.0?}", groups.len(), used.len(), out.len() as f64 / 1e6, hi.x - lo.x, hi.y - lo.y, hi.z - lo.z, begun.elapsed());
}
/// Ground crew vehicles in the pieces that move against each other: the model, the piece's name, and the parts by name that belong to it; `!` in front: all but these.
const CREW: &[(&str, &str, &[&str])] = &[
    ("Goldhofert", "tug", &["!"]), ("Fuel_Truck_Short_VolvoFM", "fuel", &["!", "fuel_pipe"]), ("Fuel_Truck_Short_VolvoFM", "fuel-hose", &["fuel_pipe"]), ("cargo_ramp", "belt", &["!"]), ("stairs", "stairs", &["!"]),
    ("Catering_Loader_Truck_VolvoFM-stowed", "catering", &["!", "cargo_box", "warning_light_glass", "warning", "platform", "arm_top", "arm_bottom", "Lights_side", "piston_01_left", "piston_02_left", "piston_01_right", "piston_02_right"]),
    ("Catering_Loader_Truck_VolvoFM-stowed", "catering-platform", &["platform"]), ("Catering_Loader_Truck_VolvoFM-stowed", "catering-arm-top", &["arm_top"]), ("Catering_Loader_Truck_VolvoFM-stowed", "catering-arm-bottom", &["arm_bottom"]),
    ("Catering_Loader_Truck_VolvoFM-stowed", "catering-box", &["cargo_box", "warning_light_glass", "warning", "Lights_side"]), ("Catering_Loader_Truck_VolvoFM-stowed", "catering-lift", &["piston_01_left", "piston_02_left", "piston_01_right", "piston_02_right"]),
    ("chock_nose", "chock", &["!"]), ("White_Cone", "cone", &["!"]), ("ext-pwr-box", "power-plug", &["!"]), ("airworkerearmuffs1", "worker", &["!"]), ("wheelchockboy", "chock-pair", &["!"]), ("trafficconeboy", "cone-tall", &["!"])];
/// A building or a vehicle from FlightGear's scenery library. The right half of some of its pictures is the left half at night.
fn building(field: &str, name: &str) { some(field, name, name, &["!"]) }
fn some(field: &str, name: &str, title: &str, only: &[&str]) {
    let begun = std::time::Instant::now(); let dir = sim::root().join("assets-src/scenery").join(field); let bytes = std::fs::read(dir.join(format!("{name}.ac"))).unwrap(); let ac = ac3d::parse(&String::from_utf8_lossy(&bytes)).unwrap();
    // Those that change by the hour have an animation that moves their pictures.
    let changes = std::fs::read_to_string(dir.join(format!("{name}.xml"))).is_ok_and(|x| x.contains("sun-angle-rad"));
    let (mut names, mut pictures, mut glow, mut pieces) = (vec![], HashMap::new(), HashMap::new(), vec![]); let mut todo = vec![&ac.root];
    while let Some(o) = todo.pop() {
        // Beams of light are drawn as solid cones in some; the real lamps are made elsewhere.
        if ["lightvolume", "lightarea", "ConeLumiere", "Halo"].iter().any(|n| o.name.starts_with(n)) { continue }
        if only[0] == "!" { if only[1..].contains(&o.name.as_str()) { continue } } else if !o.kids.is_empty() && !only.contains(&o.name.as_str()) { todo.extend(&o.kids); if o.geoms.is_empty() { continue } }
        if only[0] != "!" && !only.contains(&o.name.as_str()) { continue } todo.extend(o.kids.iter().filter(|_| only[0] == "!")); let t = o.texture.as_ref().map(|t| names.iter().position(|n| n == t).unwrap_or_else(|| { names.push(t.clone()); names.len() - 1 }));
        if let Some(t) = t && !pictures.contains_key(&t) {
            // Pictures in the old format of Silicon Graphics have a copy that can be read.
            let file = if names[t].ends_with(".rgb") { format!("{}.png", names[t]) } else { names[t].clone() }; let p = image::ImageReader::open(dir.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}")).with_guessed_format().unwrap().decode().unwrap_or_else(|e| panic!("{file}: {e}")).into_rgba8();
            if changes { let half = p.width() / 2; glow.insert(t, RgbaImage::from_fn(p.width(), p.height(), |x, y| { let (day, night) = (p.get_pixel(x, y).0, p.get_pixel((x + half) % p.width(), y).0); let more = (0..3).map(|c| night[c] as i32 - day[c] as i32).max().unwrap(); let k = ((more - 25) as f32 / 40.0).clamp(0.0, 1.0); if x >= half { image::Rgba([0, 0, 0, 255]) } else { image::Rgba([(night[0] as f32 * k) as u8, (night[1] as f32 * k) as u8, (night[2] as f32 * k) as u8, 255]) } })); }
            pictures.insert(t, p);
        }
        for g in &o.geoms {
            if g.mesh.lines || g.mesh.indices.is_empty() { continue } let m = &ac.materials[g.material.min(ac.materials.len() - 1)];
            let corners: Vec<Corner> = (0..g.mesh.positions.len()).map(|k| Corner { at: g.mesh.positions[k].into(), normal: Vec3::from(g.mesh.normals[k]).normalize_or(Vec3::Y), uv: g.mesh.uvs.get(k).map_or(Vec2::ZERO, |&u| u.into()) }).collect();
            // Deep foundations stay below the ground for ever.
            let tri: Vec<[u32; 3]> = g.mesh.indices.as_chunks::<3>().0.iter().copied().filter(|t| (field == "crew" || t.iter().any(|&i| corners[i as usize].at.y > -1.0)) && !(field == "trains" && t.iter().any(|&i| corners[i as usize].at.y > 50.0))).collect(); if tri.is_empty() { continue }
            let holes = t.is_some_and(|t| { let p = &pictures[&t]; tri.iter().any(|q| { let u = q.map(|i| corners[i as usize].uv); [(0.33, 0.33), (0.6, 0.2), (0.2, 0.6), (0.2, 0.2)].iter().any(|&(a, b)| alpha(p, u[0] + (u[1] - u[0]) * a + (u[2] - u[0]) * b) < 128) }) });
            let mat = Material { diffuse: if t.is_some() { Vec3::ONE } else { m.diffuse }, ambient: m.ambient, emission: Vec3::ZERO, specular: Vec3::ZERO, shininess: 0.0, alpha: 1.0, texture: t, two_sided: g.two_sided, effect: None, maps: vec![], cutout: None, no_shadow: false, glow: [Vec3::ZERO; 4], glow_by_channel: false };
            pieces.push(Piece { mat, holes, two_sided: g.two_sided, seen: vec![false; tri.len()], corners, tri });
        }
    }
    // Every author let his models face another way, and some measured in feet. Here everything faces -z and is in metres.
    if matches!(field, "cars" | "trains" | "boats" | "animals" | "people") {
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for q in &pieces { for c in &q.corners { lo = lo.min(c.at); hi = hi.max(c.at) } } let long = hi.x - lo.x > (hi.z - lo.z) * 1.15; let bird = matches!(name, "Kestrel" | "Seagull_Flying");
        let turn = match (field, name) { ("people", _) => -90.0, (_, "cow" | "cow-grazing" | "Swan" | "Binnenschiff" | "Optimist") => 180.0, _ if long && !bird => 90.0, _ => 0f32 }; let scale = if name.starts_with("SailBoatUnder") && !name.ends_with("11m") { 0.3048 } else { 1.0 };
        let r = Mat3::from_rotation_y(turn.to_radians()); let mid = if field == "people" { Vec3::ZERO } else { Vec3::new((lo.x + hi.x) / 2.0, 0.0, (lo.z + hi.z) / 2.0) };
        for q in &mut pieces { for c in &mut q.corners { c.at = r * (c.at - mid) * scale; c.normal = r * c.normal } }
    }
    if matches!(field, "cars" | "trains" | "boats" | "animals" | "people" | "land") { sheet(&pieces, &pictures, field, name); return pack(pieces, pictures, name, &format!("{field}/{name}.bin"), None, begun) }
    if field == "crew" { sheet(&pieces, &pictures, field, title); let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for q in &pieces { for c in &q.corners { lo = lo.min(c.at); hi = hi.max(c.at) } } println!("{title}: from {lo:.2} to {hi:.2}"); return pack(pieces, pictures, title, &format!("crew/{title}.bin"), None, begun) }
    if field == "ramp" { pack(pieces, pictures, name, &format!("ramp/{name}.bin"), None, begun) } else { pack(pieces, pictures, title, &format!("buildings/{title}.bin"), Some(glow), begun) }
}
/// A windmill or wind turbine in three files: what stands, what turns into the wind (`-head`), and what goes round (`-rotor`), measured from its own axle.
/// Which is which is written in the animations that its author made. Prints where the axle is and how it points.
fn mill(name: &str) {
    let begun = std::time::Instant::now(); let dir = sim::root().join("assets-src/scenery/land"); let ac = ac3d::parse(&String::from_utf8_lossy(&std::fs::read(dir.join(format!("{name}.ac"))).unwrap())).unwrap(); let text = String::from_utf8_lossy(&std::fs::read(dir.join(format!("{name}.xml"))).unwrap()).into_owned();
    let (mut head, mut rotor, mut axle) = (vec![], vec![], None); let named = |s: &str| -> Vec<String> { s.split("<object-name>").skip(1).map(|p| p.split('<').next().unwrap().trim().to_string()).collect() };
    for a in text.split("<animation>").skip(1) { let a = a.split("</animation>").next().unwrap(); let num = |t: &str| a.split(&format!("<{t}>")).nth(1).and_then(|p| p.split('<').next()?.trim().parse::<f32>().ok()); if a.contains("wind-from-heading-deg") && head.is_empty() { head = named(a) } if a.contains("<type>spin") && a.contains("wind-speed") && rotor.is_empty() { rotor = named(a);
        // Back, right and up in the file; right, up and back here.
        let at = |x, y, z| Some(Vec3::new(num(y)?, num(z)?, num(x)?)); axle = at("x1-m", "y1-m", "z1-m").zip(at("x2-m", "y2-m", "z2-m")).map(|(p, q)| (p, (q - p).normalize())).or_else(|| Some((at("x-m", "y-m", "z-m")?, at("x", "y", "z")?.normalize()))) } }
    let (mut hub, mut way) = axle.unwrap(); if way.x > 0.0 { way = -way } let mut sets: [Vec<Piece>; 3] = Default::default(); let (mut names, mut pictures) = (vec![], HashMap::new()); let mut todo = vec![(&ac.root, 0usize)];
    while let Some((o, of)) = todo.pop() {
        let of = if rotor.contains(&o.name) { 2 } else if head.contains(&o.name) { 1 } else { of }; todo.extend(o.kids.iter().map(|k| (k, of))); let t = o.texture.as_ref().map(|t| names.iter().position(|n| n == t).unwrap_or_else(|| { names.push(t.clone()); names.len() - 1 })); if let Some(t) = t { pictures.entry(t).or_insert_with(|| image::ImageReader::open(dir.join(&names[t])).unwrap().with_guessed_format().unwrap().decode().unwrap().into_rgba8()); }
        for g in o.geoms.iter().filter(|g| !g.mesh.lines && !g.mesh.indices.is_empty()) { let m = &ac.materials[g.material.min(ac.materials.len() - 1)]; let corners: Vec<Corner> = (0..g.mesh.positions.len()).map(|k| Corner { at: g.mesh.positions[k].into(), normal: Vec3::from(g.mesh.normals[k]).normalize_or(Vec3::Y), uv: g.mesh.uvs.get(k).map_or(Vec2::ZERO, |&u| u.into()) }).collect(); let tri: Vec<[u32; 3]> = g.mesh.indices.as_chunks::<3>().0.to_vec();
            let holes = t.is_some_and(|t| { let p = &pictures[&t]; tri.iter().any(|q| { let u = q.map(|i| corners[i as usize].uv); [(0.33, 0.33), (0.6, 0.2), (0.2, 0.6), (0.2, 0.2)].iter().any(|&(a, b)| alpha(p, u[0] + (u[1] - u[0]) * a + (u[2] - u[0]) * b) < 128) }) });
            let mat = Material { diffuse: if t.is_some() { Vec3::ONE } else { m.diffuse }, ambient: m.ambient, emission: Vec3::ZERO, specular: Vec3::ZERO, shininess: 0.0, alpha: 1.0, texture: t, two_sided: g.two_sided, effect: None, maps: vec![], cutout: None, no_shadow: false, glow: [Vec3::ZERO; 4], glow_by_channel: false };
            sets[of].push(Piece { mat, holes, two_sided: g.two_sided, seen: vec![false; tri.len()], corners, tri }) }
    }
    // Some leave out where the axle is. Blades stand evenly round it.
    if hub.y < 1.0 { let (mut s, mut n) = (Vec3::ZERO, 0.0); for q in &sets[2] { for t in &q.tri { let c = t.map(|i| q.corners[i as usize].at); let a = (c[1] - c[0]).cross(c[2] - c[0]).length(); s += (c[0] + c[1] + c[2]) / 3.0 * a; n += a } } hub = s / n }
    for q in &mut sets[2] { for c in &mut q.corners { c.at -= hub } } println!("AXLE {name} {:.3} {:.3} {:.3} {:.4} {:.4} {:.4}", hub.x, hub.y, hub.z, way.x, way.y, way.z);
    for (set, end) in sets.into_iter().zip(["", "-head", "-rotor"]) { if !set.is_empty() { let pictures = pictures.clone(); pack(set, pictures, &format!("{name}{end}"), &format!("land/{name}{end}.bin"), None, begun) } }
}
/// Draws a model from the side and from the front left, to choose by eye; the red stroke points forward, along -z. Goes to target/life/<set>-<name>.png.
fn sheet(pieces: &[Piece], pictures: &HashMap<usize, RgbaImage>, field: &str, name: &str) {
    const N: usize = 300; let mut out = RgbaImage::from_pixel(N as u32 * 2, N as u32, image::Rgba([120, 150, 180, 255])); let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for q in pieces { for c in &q.corners { lo = lo.min(c.at); hi = hi.max(c.at) } } let mid = (lo + hi) / 2.0; let scale = N as f32 * 0.9 / (hi - lo).length();
    for (v, turn) in [Quat::from_rotation_y(-90f32.to_radians()), Quat::from_rotation_x(0.45) * Quat::from_rotation_y(-215f32.to_radians())].into_iter().enumerate() {
        let to = |p: Vec3| { let q = turn * (p - mid) * scale; Vec3::new(N as f32 / 2.0 + q.x, N as f32 / 2.0 - q.y, q.z) }; let mut depth = vec![f32::MIN; N * N];
        for q in pieces { for t in &q.tri { let c = t.map(|i| q.corners[i as usize]); let light = 0.35 + 0.65 * ((turn * c[0].normal).dot(Vec3::new(-0.4, 0.7, 0.6).normalize())).max(0.0);
            pixels(c.map(|c| to(c.at)), N, |at, z, w| { if z <= depth[at] { return } let uv = c[0].uv * w.x + c[1].uv * w.y + c[2].uv * w.z; let mut k = q.mat.diffuse;
                if let Some(p) = q.mat.texture.map(|t| &pictures[&t]) { if q.holes && alpha(p, uv) < 128 { return } let at = |v: f32, n: u32| ((v.rem_euclid(1.0) * n as f32) as u32).min(n - 1); let p = p.get_pixel(at(uv.x, p.width()), at(uv.y, p.height())).0; k *= Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0 }
                depth[at] = z; let k = (k * light * 255.0).as_uvec3().min(glam::UVec3::splat(255)); out.put_pixel((at % N + v * N) as u32, (at / N) as u32, image::Rgba([k.x as u8, k.y as u8, k.z as u8, 255])) }) } }
        for k in 0..60 { let p = to(mid + Vec3::new(0.0, hi.y - mid.y, -(hi - lo).length() * 0.5 * k as f32 / 60.0)); if p.x >= 0.0 && p.y >= 0.0 && (p.x as usize) < N && (p.y as usize) < N { out.put_pixel((p.x as usize + v * N) as u32, p.y as u32, image::Rgba([255, 0, 0, 255])) } }
    }
    let dir = sim::root().join("target/life"); std::fs::create_dir_all(&dir).unwrap(); out.save(dir.join(format!("{field}-{name}.png"))).unwrap();
}
/// A boarding bridge in the pieces that move against each other. The lower half of its picture is the upper half at night.
fn bridge() {
    let begun = std::time::Instant::now(); let dir = sim::root().join("assets-src/scenery/jetway"); let bytes = std::fs::read(dir.join("glass.ac")).unwrap(); let ac = ac3d::parse(&String::from_utf8_lossy(&bytes)).unwrap();
    let day = image::open(dir.join("generic.png")).unwrap().into_rgba8(); let half = day.height() / 2;
    let glow = RgbaImage::from_fn(day.width(), day.height(), |x, y| { let night = day.get_pixel(x, (y + half) % day.height()).0; image::Rgba(if y >= half { [0, 0, 0, 255] } else { [(night[0] as f32 * 0.55) as u8, (night[1] as f32 * 0.55) as u8, (night[2] as f32 * 0.55) as u8, 255] }) });
    // Its length lies along x, as in the file; the reader turns everything as aircraft are turned.
    let along = |v: Vec3| Vec3::new(v.z, v.y, -v.x);
    for (file, names) in [("house", &["Rotunda1"][..]), ("neck", &["Tunnel1"]), ("tunnel2", &["Tunnel2", "Tunnel2Glass"]), ("tunnel3", &["Tunnel3", "Tunnel3Glass"]), ("tunnel4", &["Tunnel4", "Tunnel4Glass"]), ("joint", &["Rotunda2"]), ("legs", &["Support", "SupportGirder"]), ("cab", &["Entrance", "Hood"])] {
        let mut pieces = vec![]; let mut todo = vec![&ac.root];
        while let Some(o) = todo.pop() { todo.extend(&o.kids); if !names.contains(&o.name.as_str()) { continue }
            for g in o.geoms.iter().filter(|g| !g.mesh.lines && !g.mesh.indices.is_empty()) {
                let corners: Vec<Corner> = (0..g.mesh.positions.len()).map(|k| Corner { at: along(g.mesh.positions[k].into()), normal: along(g.mesh.normals[k].into()).normalize_or(Vec3::Y), uv: g.mesh.uvs.get(k).map_or(Vec2::ZERO, |&u| u.into()) }).collect(); let tri: Vec<[u32; 3]> = g.mesh.indices.as_chunks::<3>().0.to_vec(); let t = o.texture.as_ref().map(|_| 0);
                let holes = t.is_some() && tri.iter().any(|q| { let u = q.map(|i| corners[i as usize].uv); (0..12).any(|a| (0..12 - a).any(|b| alpha(&day, u[0] + (u[1] - u[0]) * (a as f32 + 0.3) / 12.0 + (u[2] - u[0]) * (b as f32 + 0.3) / 12.0) < 128)) }); let m = &ac.materials[g.material.min(ac.materials.len() - 1)];
                let mat = Material { diffuse: if t.is_some() { Vec3::ONE } else { m.diffuse }, ambient: m.ambient, emission: Vec3::ZERO, specular: Vec3::ZERO, shininess: 0.0, alpha: if t.is_some() { 1.0 } else { 0.5 }, texture: t, two_sided: g.two_sided, effect: None, maps: vec![], cutout: None, no_shadow: false, glow: [Vec3::ZERO; 4], glow_by_channel: false };
                pieces.push(Piece { mat, holes, two_sided: g.two_sided, seen: vec![false; tri.len()], corners, tri });
            } }
        assert!(!pieces.is_empty(), "{file}"); pack(pieces, HashMap::from([(0, day.clone())]), file, &format!("bridge/{file}.bin"), Some(HashMap::from([(0, glow.clone())])), begun);
    }
}
/// A wide airliner by FlightGear's authors, for the aprons only: the file's name here, its folder, the models it is put together from, which picture gives way to the airline's, and the middle between its main wheels, metres back in the model.
struct Wide { name: &'static str, dir: &'static str, files: &'static [&'static str], paints: &'static [(&'static str, &'static str)], wheels: f32 }
const B789: &[&str] = &["787-9.ac", "GEnx.ac"]; const B789R: &[&str] = &["787-9.ac", "Trent1000.ac"]; const B78X: &[&str] = &["787-10.ac", "GEnx.ac"]; const B78XR: &[&str] = &["787-10.ac", "Trent1000.ac"]; const A359: &[&str] = &["A350XWB-900.ac"]; const A388: &[&str] = &["a380.ac", "trent900.ac"];
const WIDE: &[Wide] = &[
    Wide { name: "b789-baw", dir: "x-787", files: B789R, paints: &[("787-9.png", "Liveries-9/Trent1000/BAW.png"), ("Trent1000.png", "Liveries-engines/BAW.png")], wheels: 2.15 },
    Wide { name: "b789-klm", dir: "x-787", files: B789, paints: &[("787-9.png", "Liveries-9/GEnx/KLM.png"), ("GEnx.png", "Liveries-engines/KLM.png")], wheels: 2.15 },
    Wide { name: "b789-dlh", dir: "x-787", files: B789, paints: &[("787-9.png", "Liveries-9/GEnx/DLH.png")], wheels: 2.15 },
    Wide { name: "b789-vir", dir: "x-787", files: B789R, paints: &[("787-9.png", "Liveries-9/Trent1000/VIR.png"), ("Trent1000.png", "Liveries-engines/VIR.png")], wheels: 2.15 },
    Wide { name: "b78x-sia", dir: "x-787", files: B78XR, paints: &[("787-10.png", "Liveries-10/Trent1000/SIA.png")], wheels: 0.0 },
    Wide { name: "b78x-etd", dir: "x-787", files: B78X, paints: &[("787-10.png", "Liveries-10/GEnx/ETD.png")], wheels: 0.0 },
    Wide { name: "a359-afr", dir: "x-a350", files: A359, paints: &[("a350xwb.png", "Liveries/AFR.png")], wheels: 33.45 }, Wide { name: "a359-qtr", dir: "x-a350", files: A359, paints: &[("a350xwb.png", "Liveries/QTR.png")], wheels: 33.45 },
    Wide { name: "a359-fin", dir: "x-a350", files: A359, paints: &[("a350xwb.png", "Liveries/FIN.png")], wheels: 33.45 }, Wide { name: "a359-cpa", dir: "x-a350", files: A359, paints: &[("a350xwb.png", "Liveries/CPA.png")], wheels: 33.45 },
    Wide { name: "a388-uae", dir: "x-a380", files: A388, paints: &[("Liveries/F-WWDD.png", "Liveries/A6-EDA.png")], wheels: 42.0 }, Wide { name: "a388-dlh", dir: "x-a380", files: A388, paints: &[("Liveries/F-WWDD.png", "Liveries/D-AIMB.png")], wheels: 42.0 }];
fn wide(w: &Wide, way: &str) {
    let begun = std::time::Instant::now(); let dir = sim::root().join("assets-src/aircraft").join(w.dir).join("Models"); let (mut names, mut pictures, mut pieces): (Vec<String>, HashMap<usize, RgbaImage>, Vec<Piece>) = (vec![], HashMap::new(), vec![]); let mut back = w.wheels; let mut wheels = (f32::MAX, f32::MIN); let mut legs: Vec<Option<usize>> = vec![]; let mut low = [f32::MAX; 3];
    for file in w.files { let ac = ac3d::parse(&String::from_utf8_lossy(&std::fs::read(dir.join(file)).unwrap())).unwrap(); let mut todo = vec![&ac.root];
        while let Some(o) = todo.pop() { todo.extend(&o.kids); let n = o.name.to_lowercase();
            // What only shows at night, what lies deep in the engines, and what belongs to the instruments of whoever flies it.
            if ["windows-bright", "windows-dim", "lhfans", "rhfans", "enginecore", "reversergrid", "lhinside", "rhinside", "lamps", "ftf/x", "rat"].iter().any(|k| n == *k || n.ends_with(k) && k.len() > 6) { continue }
            let leg = ["wheel", "tyre", "strut", "compressor", "scissor", ".arm", "gearbase", "ngear"].iter().any(|k| n.contains(k)) || matches!(n.split('.').next().unwrap(), "lgear" | "rgear" | "l2gear" | "r2gear");
            let ground = n.contains("wheel") && !n.contains("nose") || n.starts_with("tyres.");
            for g in &o.geoms { if g.mesh.lines || g.mesh.indices.is_empty() { continue } if ground { for p in &g.mesh.positions { wheels = (wheels.0.min(p[2]), wheels.1.max(p[2])) } } if leg && way == "flying" { continue }
                let t = o.texture.as_ref().map(|t| w.paints.iter().find(|p| p.0 == t).map_or(t.as_str(), |p| p.1).to_string()).filter(|t| dir.join(t).exists()).map(|t| names.iter().position(|n| *n == t).unwrap_or_else(|| { names.push(t); names.len() - 1 }));
                if let Some(t) = t { pictures.entry(t).or_insert_with(|| image::ImageReader::open(dir.join(&names[t])).unwrap_or_else(|e| panic!("{}: {e}", names[t])).with_guessed_format().unwrap().decode().unwrap().into_rgba8()); }
                let m = &ac.materials[g.material.min(ac.materials.len() - 1)]; let pane = n.contains("windshield") || n.contains("windscreen") || n == "window" || n == "cabin.windows";
                let corners: Vec<Corner> = (0..g.mesh.positions.len()).map(|k| Corner { at: Vec3::from(g.mesh.positions[k]), normal: Vec3::from(g.mesh.normals[k]).normalize_or(Vec3::Y), uv: g.mesh.uvs.get(k).map_or(Vec2::ZERO, |&u| u.into()) }).collect(); let tri = g.mesh.indices.as_chunks::<3>().0.to_vec();
                let mat = Material { diffuse: if t.is_some() { Vec3::ONE } else { m.diffuse }, ambient: m.ambient, emission: Vec3::ZERO, specular: Vec3::ZERO, shininess: 0.0, alpha: if pane { 0.5 } else { 1.0 }, texture: t, two_sided: g.two_sided, effect: None, maps: vec![], cutout: None, no_shadow: false, glow: [Vec3::ZERO; 4], glow_by_channel: false };
                let mid = corners.iter().map(|c| c.at).sum::<Vec3>() / corners.len() as f32; let one = if n.contains("nose") || n.starts_with("ngear") || n.starts_with("front") || n == "tyres" { 0 } else if w.dir == "x-a380" && mid.x.abs() < 4.0 { 2 } else { 1 };
                if leg && (n.contains("wheel") || n.contains("tyre")) { low[one] = low[one].min(corners.iter().map(|c| c.at.y).fold(f32::MAX, f32::min)) } legs.push(leg.then_some(one)); pieces.push(Piece { mat, holes: false, two_sided: g.two_sided, seen: vec![false; tri.len()], corners, tri }) } } }
    // In flight the main legs hang lower than the nose leg; on the ground every wheel carries.
    println!("lowest wheels: nose {:.2}, main {:.2}, body {:.2}", low[0], low[1], low[2]); for (q, l) in pieces.iter_mut().zip(&legs) { if let Some(l) = l { let up = low[0] - low[*l]; for c in &mut q.corners { c.at.y += up } } }
    // It turns and tips about its main wheels, as those do that carry the others.
    if back == 0.0 { back = (wheels.0 + wheels.1) / 2.0 } println!("{}: main wheels from {:.2} to {:.2}, taken as {back:.2}", w.name, wheels.0, wheels.1); for q in &mut pieces { for c in &mut q.corners { c.at.z -= back } }
    // Every place on a picture that counts in letters: paints keep their size.
    pack(pieces, pictures, w.name, &format!("{way}/{}.bin", w.name), None, begun);
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|w| matches!(w.as_str(), "buildings" | "ramp" | "cars" | "trains" | "boats" | "animals" | "people" | "land")) { let field = a.get(1).unwrap_or(&a[0]); let mut all: Vec<String> = std::fs::read_dir(sim::root().join("assets-src/scenery").join(field)).unwrap().filter_map(|f| f.ok()?.file_name().to_str()?.strip_suffix(".ac").map(String::from)).collect(); all.sort(); let only: Vec<&str> = a.get(2).map_or(vec![], |o| o.split(',').collect()); for n in all { if only.is_empty() || only.iter().any(|o| n.starts_with(o)) { building(field, &n) } } return }
    if a.first().is_some_and(|w| w == "crew") { for (model, piece, only) in CREW { if a.get(1).is_none_or(|n| n == piece) { some("crew", model, piece, only) } } return }
    if a.first().is_some_and(|w| w == "wide") { for w in WIDE { if a.get(1).is_none_or(|n| w.name.starts_with(n.as_str())) { for way in ["parked", "flying"] { wide(w, way) } } } return }
    if a.first().is_some_and(|w| w == "bridge") { return bridge() }
    // The tower somebody works in: its windows can be looked through.
    if a.first().is_some_and(|w| w == "open") { return some("LFLL", "LFLL-BAT-TECH-TOWER", "LFLL-BAT-TECH-TOWER-open", &["!", "LFLL-TOWER-VIGIE2-GLASS"]) }
    if a.first().is_some_and(|w| w == "mill") { for n in &a[1..] { mill(n) } return }
    if a.first().is_some_and(|w| w == "flying" || w == "moving") { for n in 0..4 { if a.get(1).is_none_or(|k| k.parse() == Ok(n)) { bake("a320", n, &a[0]) } } return }
    for &(id, paint) in FLEET { if a.first().is_none_or(|w| w == id) && a.get(1).is_none_or(|n| n.parse() == Ok(paint)) { bake(id, paint, "parked") } }
}
