//! Rough pictures of an aircraft from places on it, drawn without a graphics card: grey by how a face is turned, tinted by part.   node scripts/q.mjs run fgmodel look <aircraft> <out folder> "x y z heading pitch fov" …
#[path = "../tests/kit/mod.rs"] mod kit;
use glam::{Mat3, Vec3};
const W: usize = 640; const H: usize = 360;
/// Says where the program was when it touched memory it must not touch.
#[cfg(windows)] fn watch() {
    #[repr(C)] struct Record { code: u32, flags: u32, next: *const Record, at: *const u8, count: u32, info: [usize; 15] }
    unsafe extern "system" { fn AddVectoredExceptionHandler(first: u32, f: unsafe extern "system" fn(*const *const Record) -> i32) -> *mut u8; }
    unsafe extern "system" fn told(p: *const *const Record) -> i32 { let r = unsafe { &**p }; if r.code == 0xC000_0005 { eprintln!("CRASH at {:p}, {} address {:#x}\n{}", r.at, ["reading", "writing"].get(r.info[0]).unwrap_or(&"running"), r.info[1], std::backtrace::Backtrace::force_capture()); std::process::exit(139) } 0 }
    unsafe { AddVectoredExceptionHandler(1, told); }
}
#[cfg(not(windows))] fn watch() {}
fn main() {
    watch();
    let a: Vec<String> = std::env::args().skip(1).collect(); let mut p = kit::Plane::load(&a[0], true); p.pilot = sim::Pilot { inside: true, ..Default::default() }; p.run(3.0); let f = p.a.flight().clone(); println!("{}: ground is {:.2} m below", a[0], f.agl_ft * 0.3048);
    for v in p.a.views() { println!("  {} {:.2} {:.0} {:.0}", v.name, v.eye, v.heading, v.pitch) }
    // With "list" instead of a folder: every visible part, where it is and how big.
    // With AIR set: as it looks in flight.
    if std::env::var_os("AIR").is_some() { p.a.place(&sim::Placement { lat: 45.7, lon: 6.5, alt_m: 5000.0, heading: 40.0, airspeed_kt: 280.0, on_ground: false, engines_running: true, fuel: 0.6 }).unwrap(); p.run(1.0) }
    if a.get(2).is_some_and(|x| x == "lights") { use sim::Light::*; for l in [Beacon, Strobe, Navigation, Landing, Taxi] { p.a.command(sim::Command::Light(l)) } p.run(1.0) }
    if a[1] == "list" { for (part, now) in p.m.parts.iter().zip(&p.m.now) { let mesh = &p.m.meshes[part.mesh]; if !now.visible || part.text.is_some() || mesh.lines || mesh.positions.is_empty() { continue } let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for v in &mesh.positions { let v = now.place.transform_point3(Vec3::from(*v)); lo = lo.min(v); hi = hi.max(v) } println!("PART {} at {:.1} size {:.1}", part.name, (lo + hi) / 2.0, hi - lo) }
        for l in &p.m.lamps { println!("LAMP {} at {:.1} level {:.2} range {:.1} cone {:?} colour {:.1}", l.name, l.place.translation, l.level, l.range_m, l.cone, l.colour) }
        for g in &p.m.glows { println!("GLOW at {:.1} level {:.2} candela {:.0} {:?} cone {:.0}", g.place.translation, g.level, g.candela, g.direction, g.cone_deg) } return }
    for (n, s) in a[2..].iter().enumerate() {
        let v: Vec<f32> = s.split_whitespace().map(|v| v.parse().unwrap()).collect(); let eye = Vec3::new(v[0], v[1], v[2]); let turn = Mat3::from_rotation_y(-v[3].to_radians()) * Mat3::from_rotation_x(v[4].to_radians()); let back = turn.transpose(); let scale = W as f32 / 2.0 / ((v[5].to_radians() / 2.0).tan() * W as f32 / H as f32);
        let mut far = vec![f32::MAX; W * H]; let mut px = vec![[150u8, 185, 225]; W * H];
        for (part, now) in p.m.parts.iter().zip(&p.m.now) { if !now.visible || part.text.is_some() { continue } let mesh = &p.m.meshes[part.mesh]; if mesh.lines { continue } let hue = part.name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)); let tint = Vec3::new((hue % 5) as f32, (hue / 5 % 5) as f32, (hue / 25 % 5) as f32) * 0.06 + 0.7;
            for t in mesh.indices.as_chunks::<3>().0 { let c = t.map(|i| back * (now.place.transform_point3(Vec3::from(mesh.positions[i as usize])) - eye)); let mut poly: Vec<Vec3> = vec![]; const NEAR: f32 = 0.05;
                for i in 0..3 { let (a, b) = (c[i], c[(i + 1) % 3]); if -a.z > NEAR { poly.push(a) } if (-a.z > NEAR) != (-b.z > NEAR) { poly.push(a.lerp(b, (NEAR + a.z) / (a.z - b.z))) } } if poly.len() < 3 { continue }
                let normal = (c[1] - c[0]).cross(c[2] - c[0]).normalize_or_zero(); let light = 0.35 + 0.6 * (back * Vec3::new(0.3, 0.85, 0.2)).normalize().dot(normal).abs(); let col = (tint * light * 255.0).to_array().map(|v| v.clamp(0.0, 255.0) as u8); let q: Vec<Vec3> = poly.iter().map(|p| Vec3::new(W as f32 / 2.0 + p.x / -p.z * scale, H as f32 / 2.0 - p.y / -p.z * scale, 1.0 / -p.z)).collect();
                for k in 1..q.len() - 1 { let (a, b, c) = (q[0], q[k], q[k + 1]); let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x); if area.abs() < 1e-6 { continue } let lo = |f: fn(&Vec3) -> f32, m: usize| [a, b, c].iter().map(f).fold(f32::MAX, f32::min).clamp(0.0, m as f32) as usize; let hi = |f: fn(&Vec3) -> f32, m: usize| (([a, b, c].iter().map(f).fold(f32::MIN, f32::max) + 1.0).clamp(0.0, m as f32)) as usize;
                    for y in lo(|p| p.y, H)..hi(|p| p.y, H) { for x in lo(|p| p.x, W)..hi(|p| p.x, W) { let (u, w) = (x as f32 + 0.5, y as f32 + 0.5); let e = |p: Vec3, q: Vec3| ((q.x - p.x) * (w - p.y) - (q.y - p.y) * (u - p.x)) / area; let (r, s, t) = (e(b, c), e(c, a), e(a, b)); if r < 0.0 || s < 0.0 || t < 0.0 { continue } let d = 1.0 / (r * a.z + s * b.z + t * c.z); if d < far[y * W + x] { far[y * W + x] = d; px[y * W + x] = col } } } } } }
        let mut out = format!("P6\n{W} {H}\n255\n").into_bytes(); out.extend(px.iter().flatten()); std::fs::write(format!("{}/{}-{n}.ppm", a[1], a[0]), out).unwrap();
    }
}
