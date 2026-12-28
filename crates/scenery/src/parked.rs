//! Aircraft that stand about on the aprons, and the large buildings of airports: light copies of models by the FlightGear community, made by `fgmodel`'s example `parked`.
use bevy::{asset::RenderAssetUsages, camera::visibility::VisibilityRange, image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor}, mesh::{Indices, PrimitiveTopology}, platform::collections::HashMap, prelude::*, render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat}, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};

/// The numbers that `field.rs` chooses from: five small ones, then the Porters and the Twin Otters, then airliners.
pub const FLEET: [&str; 13] = ["c172p-0", "c172p-1", "c172p-3", "c172p-5", "dr400-0", "pc6-0", "pc6-1", "dhc6-0", "dhc6-1", "a320-0", "a320-1", "a320-2", "a320-3"];
/// Beyond this they are a few pixels at most.
const REACH: f32 = 3_000.0; const FAR: f32 = 16_000.0;
const TWO_SIDED: u32 = 1; const HOLES: u32 = 2; const GLASS: u32 = 4;
/// The name of a file below `assets/scenery`, without its ending.
#[derive(Component)] pub struct Parked(pub String);
/// The mesh, a plainer one for further away if it has one (`Some(None)`: nothing is left of it there), and the material.
type Dress = Vec<(Handle<Mesh>, Option<Option<Handle<Mesh>>>, Handle<Skin>)>;
type Skin = crate::look::With<crate::look::Hull>;
/// Large models lose their small parts beyond this.
const DETAIL: f32 = 260.0;
enum Shape { Coming(Task<Option<Model>>), Ready(Dress) }
/// Each is read from disk when the first one of its kind is needed, and kept.
#[derive(Resource, Default)] pub struct Fleet { shapes: HashMap<String, Shape>, pictures: HashMap<u64, Handle<Image>>, /// Materials with lit windows, and how brightly they shine now.
    lit: Vec<Handle<Skin>>, shine: f32 }
impl Fleet {
    /// Has a shape read from disk now that will be needed soon.
    pub fn fetch(&mut self, name: &str) { if !self.shapes.contains_key(name) { let n = name.to_string(); self.shapes.insert(n.clone(), Shape::Coming(AsyncComputeTaskPool::get().spawn(async move { let f = common::sim::root().join(format!("assets/scenery/{n}.bin")); let m = std::fs::read(&f).ok().and_then(|b| read(&b)); if m.is_none() { warn!("{} cannot be read; its place stays empty", f.display()) } m }))); } }
    /// It can be drawn at once.
    pub fn ready(&self, name: &str) -> bool { match self.shapes.get(name) { Some(Shape::Coming(t)) => t.is_finished(), Some(Shape::Ready(_)) => true, None => false } }
}
struct Model { parts: Vec<(Mesh, Option<Option<Mesh>>, u32, u32)>, pictures: Vec<(u64, Image)>, /// What shines at night, for buildings.
    glow: Vec<Option<(u64, Image)>> }

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let (a, b) = self.0.split_at_checked(n)?; self.0 = b; Some(a) }
    fn int(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
}
fn read(b: &[u8]) -> Option<Model> {
    let mut r = Reader(b); let building = match r.take(8)? { b"PARKED01" => false, b"PARKED02" => true, _ => return None }; r.take(24)?; let (mut parts, mut shapes) = (vec![], vec![]);
    for _ in 0..r.int()? {
        let (flags, texture, corners, n) = (r.int()?, r.int()?, r.int()? as usize, r.int()? as usize); let raw = r.take(corners * 44)?; let (mut at, mut normal, mut uv, mut colour) = (vec![], vec![], vec![], vec![]);
        for c in raw.as_chunks::<44>().0 { let f = |k: usize| f32::from_le_bytes([c[k * 4], c[k * 4 + 1], c[k * 4 + 2], c[k * 4 + 3]]); at.push([f(0), f(1), f(2)]); normal.push([f(3), f(4), f(5)]); uv.push([f(6), f(7)]); colour.push([f(8), f(9), f(10), 1.0]) }
        let tri: Vec<u32> = r.take(n * 4)?.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect(); shapes.push((at, normal, uv, colour, tri, flags, texture));
    }
    let large = shapes.iter().map(|s| s.4.len() / 3).sum::<usize>() > 60_000;
    for (at, normal, uv, colour, tri, flags, texture) in shapes {
        let make = |at, normal, uv, colour, tri| Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colour).with_inserted_indices(Indices::U32(tri));
        let far = large.then(|| { let (keep, tri) = plain(&at, &tri); fn few<T: Copy>(v: &[T], keep: &[u32]) -> Vec<T> { keep.iter().map(|&i| v[i as usize]).collect() } (!tri.is_empty()).then(|| make(few(&at, &keep), few(&normal, &keep), few(&uv, &keep), few(&colour, &keep), tri)) });
        parts.push((make(at, normal, uv, colour, tri), far, flags, texture));
    }
    let key = |file: &[u8]| file.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)); let count = r.int()?;
    let mut pictures = vec![]; for _ in 0..count { let n = r.int()? as usize; let file = r.take(n)?; pictures.push((key(file), picture(file, true)?)) }
    let mut glow = vec![]; if building { for _ in 0..count { let n = r.int()? as usize; let file = r.take(n)?; glow.push(if n == 0 { None } else { let mut p = picture(file, false)?; warm(&mut p); Some((key(file), p)) }) } }
    Some(Model { parts, pictures, glow })
}
/// The one mesh of a small figure and its picture, to be bent into poses.
pub fn figure(name: &str) -> Option<(Mesh, Option<Image>)> { let m = read(&std::fs::read(common::sim::root().join(format!("assets/scenery/{name}.bin"))).ok()?)?; Some((m.parts.into_iter().next()?.0, m.pictures.into_iter().next().map(|p| p.1))) }
/// The ground that a building's model covers: least and greatest x and z, metres from its middle.
pub fn plot(name: &str) -> Option<[f32; 4]> {
    use std::io::Read; let mut b = [0u8; 32]; std::fs::File::open(common::sim::root().join(format!("assets/scenery/buildings/{name}.bin"))).ok()?.read_exact(&mut b).ok()?; let f = |k: usize| f32::from_le_bytes([b[8 + k * 4], b[9 + k * 4], b[10 + k * 4], b[11 + k * 4]]); Some([f(0), f(2), f(3), f(5)])
}
/// Leaves out everything that hangs together and is smaller than a metre and a half: rivets, blades, hoses. Returns the corners to keep and the triangles between them.
fn plain(at: &[[f32; 3]], tri: &[u32]) -> (Vec<u32>, Vec<u32>) {
    // Corners at one place belong together even if their pictures or normals differ.
    let mut first: HashMap<[i32; 3], u32> = default(); let mut up: Vec<u32> = at.iter().enumerate().map(|(i, p)| *first.entry(p.map(|v| (v * 500.0).round() as i32)).or_insert(i as u32)).collect();
    fn top(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { let n = up[up[i as usize] as usize]; up[i as usize] = n; i = n } i }
    for t in tri.as_chunks::<3>().0 { let a = top(&mut up, t[0]); for &k in &t[1..] { let b = top(&mut up, k); up[b as usize] = a } }
    let mut size: HashMap<u32, (Vec3, Vec3)> = default(); for i in 0..at.len() { let k = top(&mut up, i as u32); let p = Vec3::from(at[i]); let s = size.entry(k).or_insert((p, p)); *s = (s.0.min(p), s.1.max(p)) }
    let (mut keep, mut new, mut out) = (vec![], vec![u32::MAX; at.len()], vec![]);
    for t in tri.as_chunks::<3>().0 { let s = size[&top(&mut up, t[0])]; if s.0.distance(s.1) < 1.5 { continue } for &i in t { if new[i as usize] == u32::MAX { new[i as usize] = keep.len() as u32; keep.push(i) } out.push(new[i as usize]) } }
    (keep, out)
}
/// Halls are lit warm white inside; the pictures of the night have the colour of their glass, far too strong.
fn warm(p: &mut Image) { if let Some(d) = &mut p.data { for c in d.as_chunks_mut::<4>().0 { let top = c[0].max(c[1]).max(c[2]) as f32; for (v, w) in c.iter_mut().zip([1.0, 0.86, 0.66]) { *v = (*v as f32 * 0.25 + top * w * 0.75) as u8 } } } }
/// A light on a mast beside the large stands.
#[derive(Component)] pub struct Flood;
/// Metres from the ground to the light.
pub const MAST: f32 = 17.0;
/// Turns the nearest lights on at night. The picture of the night is set for stars and towns, so they get what looks right beside those, never more than real ones give.
pub fn flood(sun: Res<common::Sun>, eye: Res<common::Eye>, mut lights: Query<(Entity, &common::MapPos, &mut SpotLight, &mut Visibility), With<Flood>>, mut grounds: ResMut<Assets<crate::look::With<crate::look::Pavement>>>, mut hulls: ResMut<Assets<Skin>>, mut was: Local<(f32, usize)>) {
    if sun.night < 0.02 { for (_, _, _, mut v) in &mut lights { v.set_if_neq(Visibility::Hidden); } return }
    let mut near: Vec<_> = lights.iter().map(|(e, p, ..)| (p.0.distance_squared(eye.pos), e)).collect(); near.sort_by(|a, b| a.0.total_cmp(&b.0)); near.truncate(14);
    // Further away the light on the ground is painted. In steps, because every change costs a new set of materials.
    let edge = if near.len() < 14 { 1e6 } else { (near[13].0.sqrt() as f32 / 40.0).ceil().min(37.0) * 40.0 }; let count = grounds.len() + hulls.len(); if *was != (edge, count) { *was = (edge, count); let ids: Vec<_> = grounds.ids().collect(); for id in ids { if grounds.get(id).is_some_and(|m| m.extension.floods.on > 0.0 && m.extension.floods.near != edge) && let Some(mut m) = grounds.get_mut(id) { m.extension.floods.near = edge } }
        let ids: Vec<_> = hulls.ids().collect(); for id in ids { if hulls.get(id).is_some_and(|m| m.extension.cover.lit > 0.0 && m.extension.cover.near != edge) && let Some(mut m) = hulls.get_mut(id) { m.extension.cover.near = edge } } }
    let candela = (3_800.0 * sun.ev100.exp2()).min(60_000.0) * sun.night.min(1.0);
    for (e, _, mut l, mut v) in &mut lights { let on = near.iter().any(|n| n.1 == e && n.0 < 1_500.0f64.powi(2)); v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden }); let power = candela * 4.0 * std::f32::consts::PI; if on && (l.intensity - power).abs() > power * 0.02 { l.intensity = power } }
}
/// Four by four pixels as two colours and, for each pixel, how far it lies between them: an eighth of the memory, which the graphics card reads as it is.
/// `px` holds the pixels row by row; the picture must not be transparent anywhere.
fn block(px: &[[f32; 3]; 16]) -> [u8; 8] {
    let v = px.map(Vec3::from); let mean = v.iter().sum::<Vec3>() / 16.0; let far = v.iter().map(|p| *p - mean).fold(Vec3::ZERO, |a, d| if d.length_squared() > a.length_squared() { d } else { a });
    // The line through the colours along which they differ most.
    let mut way = far; for _ in 0..4 { let next = v.iter().map(|p| { let d = *p - mean; d * d.dot(way) }).sum::<Vec3>(); if next.length_squared() < 1e-6 { break } way = next.normalize() }
    let way = way.normalize_or_zero(); let (lo, hi) = v.iter().map(|p| (*p - mean).dot(way)).fold((0.0f32, 0.0f32), |(a, b), d| (a.min(d), b.max(d)));
    let pack = |c: Vec3| { let c = c.clamp(Vec3::ZERO, Vec3::splat(255.0)); (((c.x * 31.0 / 255.0).round() as u16) << 11) | (((c.y * 63.0 / 255.0).round() as u16) << 5) | (c.z * 31.0 / 255.0).round() as u16 };
    let open = |c: u16| Vec3::new((c >> 11) as f32 * 255.0 / 31.0, (c >> 5 & 63) as f32 * 255.0 / 63.0, (c & 31) as f32 * 255.0 / 31.0);
    let place = |a: u16, b: u16| { let (p, q) = (open(a), open(b)); let all = [p, q, (p * 2.0 + q) / 3.0, (p + q * 2.0) / 3.0]; let mut bits = 0u32; let mut off = 0.0; for (k, c) in v.iter().enumerate() { let (n, d) = all.iter().enumerate().map(|(n, o)| (n as u32, o.distance_squared(*c))).fold((0, f32::MAX), |m, x| if x.1 < m.1 { x } else { m }); bits |= n << (2 * k); off += d } (bits, off) };
    let (mut a, mut b) = (pack(mean + way * hi), pack(mean + way * lo)); if a < b { std::mem::swap(&mut a, &mut b) } let (mut bits, mut off) = place(a, b);
    // With the places known, the two colours that fit them best; kept if they are better.
    if a != b { let (mut aa, mut ab, mut bb, mut ax, mut bx) = (0.0f32, 0.0f32, 0.0f32, Vec3::ZERO, Vec3::ZERO); for (k, c) in v.iter().enumerate() { let s = [1.0, 0.0, 2.0 / 3.0, 1.0 / 3.0][(bits >> (2 * k) & 3) as usize]; let t = 1.0 - s; aa += s * s; ab += s * t; bb += t * t; ax += *c * s; bx += *c * t }
        let whole = aa * bb - ab * ab; if whole.abs() > 1e-4 { let (mut p, mut q) = (pack((ax * bb - bx * ab) / whole), pack((bx * aa - ax * ab) / whole)); if p < q { std::mem::swap(&mut p, &mut q) } if p != q { let (n, o) = place(p, q); if o < off { (a, b, bits, off) = (p, q, n, o) } } } } let _ = off;
    if a == b { bits = 0 } let mut out = [0; 8]; out[..2].copy_from_slice(&a.to_le_bytes()); out[2..4].copy_from_slice(&b.to_le_bytes()); out[4..].copy_from_slice(&bits.to_le_bytes()); out
}
/// A whole picture in such blocks.
fn squeeze(px: &[u8], w: usize, h: usize, out: &mut Vec<u8>) { for y in (0..h).step_by(4) { for x in (0..w).step_by(4) { let mut b = [[0.0; 3]; 16]; for (k, p) in b.iter_mut().enumerate() { let i = ((y + k / 4).min(h - 1) * w + (x + k % 4).min(w - 1)) * 4; *p = [px[i] as f32, px[i + 1] as f32, px[i + 2] as f32] } out.extend(block(&b)) } } }
/// Unpacks a picture and adds its smaller versions.
fn picture(file: &[u8], squeezed: bool) -> Option<Image> {
    let p = image::load_from_memory(file).ok()?.into_rgba8(); let (w, h) = p.dimensions(); let mut data = vec![]; let (mut level, mut a, mut b) = (p.into_raw(), w as usize, h as usize); let mut levels = 1;
    let small = squeezed && w % 4 == 0 && h % 4 == 0 && w * h >= 256 * 256 && level.iter().skip(3).step_by(4).all(|&a| a == 255);
    loop {
        if small { squeeze(&level, a, b, &mut data) } else { data.extend_from_slice(&level) } if a.max(b) == 1 { break } let (na, nb) = ((a / 2).max(1), (b / 2).max(1)); let mut next = vec![0u8; na * nb * 4];
        for y in 0..nb { for x in 0..na { for c in 0..4 { let v = |i: usize, j: usize| level[((y * 2 + j).min(b - 1) * a + (x * 2 + i).min(a - 1)) * 4 + c] as u32; next[(y * na + x) * 4 + c] = ((v(0, 0) + v(1, 0) + v(0, 1) + v(1, 1) + 2) / 4) as u8 } } }
        (level, a, b) = (next, na, nb); levels += 1;
    }
    let mut i = Image::new_uninit(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, if small { TextureFormat::Bc1RgbaUnormSrgb } else { TextureFormat::Rgba8UnormSrgb }, RenderAssetUsages::RENDER_WORLD); i.texture_descriptor.mip_level_count = levels; i.data = Some(data);
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, anisotropy_clamp: 4, ..ImageSamplerDescriptor::linear() }); Some(i)
}

/// Gives newly placed aircraft their shape as soon as it has been read.
pub fn dress(mut fleet: ResMut<Fleet>, new: Query<(Entity, &Parked), Without<Children>>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut paints: ResMut<Assets<Skin>>, look: Res<crate::look::Paints>) {
    if new.is_empty() { return }
    let fleet = &mut *fleet;
    for (e, Parked(name)) in &new {
        fleet.fetch(name); let shape = fleet.shapes.get_mut(name).unwrap();
        if let Shape::Coming(task) = shape { let Some(m) = block_on(poll_once(task)) else { continue }; let known = &mut fleet.pictures;
            *shape = Shape::Ready(m.map_or(vec![], |m| {
                let mut keep = |(key, i): (u64, Image)| known.entry(key).or_insert_with(|| images.add(i)).clone(); let pictures: Vec<_> = m.pictures.into_iter().map(&mut keep).collect(); let glow: Vec<_> = m.glow.into_iter().map(|g| g.map(&mut keep)).collect(); let building = !glow.is_empty();
                m.parts.into_iter().map(|(mesh, far, flags, texture)| { let glass = flags & GLASS != 0; let both = flags & TWO_SIDED != 0; let shines = glow.get(texture as usize).cloned().flatten(); let lit = shines.is_some();
                    let kind = if glass { 3.0 } else if building { 1.0 } else if name.starts_with("ramp/") || name.starts_with("crew/") || name.starts_with("cars/") { 2.0 } else { 0.0 };
                    let base = StandardMaterial { base_color_texture: pictures.get(texture as usize).cloned(), emissive: if lit { LinearRgba::rgb(fleet.shine, fleet.shine, fleet.shine) } else { LinearRgba::BLACK }, emissive_texture: shines, perceptual_roughness: if glass { 0.06 } else if building { 0.7 } else { 0.32 }, reflectance: if building && !glass { 0.3 } else { 0.5 }, /* no lacquer: the engine leaves its normal empty after a prepass, and it then mirrors the whole sky */ alpha_mode: if flags & HOLES != 0 { AlphaMode::Mask(if building { 0.2 } else { 0.5 }) } else { AlphaMode::Opaque }, double_sided: both, cull_mode: if both { None } else { Some(Face::Back) }, ..default() };
                    let paint = paints.add(Skin { base, extension: crate::look::Hull { cover: crate::look::Cover { kind, make: if name == "bridge/cab" { 1.25 } else if name.starts_with("bridge/") { 1.0 } else if name.ends_with("TECH-TOWER-open") { 2.5 } else if name.contains("TECH-TOWER") { 2.0 } /* How high the row of cabin windows is above the ground. */ else if name.contains("/a320") { 4.45 } else if name.contains("/b78") { 6.02 } else if name.contains("/a35") { 6.56 } else if name.contains("/a38") { 5.95 } else { 0.0 }, lit: if name.starts_with("flying/") { 0.0 } else if ["/a320", "/b78", "/a35", "/a38"].iter().any(|n| name.contains(n)) || name.starts_with("bridge/") || name.starts_with("ramp/") { 1.0 } else if name.starts_with("buildings/") { 0.5 } else { 0.0 }, near: 1e6, ..default() }, stuff: look.stuff.clone(), relief: look.relief.clone() } });
                    if lit { fleet.lit.push(paint.clone()) } (meshes.add(mesh), far.map(|f| f.map(|f| meshes.add(f))), paint) }).collect() })); }
        let Shape::Ready(dress) = shape else { continue }; let reach = if name.starts_with("buildings/") { FAR } else if name.contains("/a320") { REACH * 2.0 } else if name.contains("/b78") || name.contains("/a35") || name.contains("/a38") { REACH * 3.0 } else if name.starts_with("ramp/") || name.starts_with("crew/") { 1_200.0 } else if name.starts_with("boats/") || name.starts_with("trains/") { 9_000.0 } else if name.starts_with("animals/") { 1_000.0 } else { REACH };
        // An empty one still gets a child, so that it is not asked about again.
        commands.entity(e).with_children(|c| { if dress.is_empty() { c.spawn(Transform::default()); } for (mesh, far, paint) in dress { let near = if far.is_some() { DETAIL } else { reach }; c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(paint.clone()), common::mirrored(), VisibilityRange::abrupt(0.0, near))); if let Some(Some(far)) = far { c.spawn((Mesh3d(far.clone()), MeshMaterial3d(paint.clone()), common::mirrored(), VisibilityRange::abrupt(near, reach))); } } });
    }
}
/// Windows light up at dusk.
pub fn shine(mut fleet: ResMut<Fleet>, sun: Res<common::Sun>, mut paints: ResMut<Assets<Skin>>) {
    let now = sun.night * 2.4; if (now - fleet.shine).abs() < 0.02 { return } fleet.shine = now; for h in &fleet.lit { if let Some(mut m) = paints.get_mut(h) { m.base.emissive = LinearRgba::rgb(now, now, now) } }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// What the graphics card makes of the blocks looks like the picture they were made from.
    #[test] fn squeezed_paint_keeps_its_colours() {
        let t0 = std::time::Instant::now(); let (w, h) = (256usize, 256usize); let mut px = vec![255u8; w * h * 4]; for y in 0..h { for x in 0..w { let i = (y * w + x) * 4; let c = if y % 64 > 48 { [20, 40, 110] } else if (x / 16 + y / 16) % 7 == 0 { [200, 30, 40] } else { [225 + (x / 16) as u8, 226 + (y / 16) as u8, 235] }; px[i..i + 3].copy_from_slice(&c) } }
        let mut out = vec![]; squeeze(&px, w, h, &mut out); assert_eq!(out.len(), w * h / 2); let mut off = 0.0f64; let mut worst = 0.0f32;
        for (n, b) in out.chunks(8).enumerate() { let (c0, c1) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]])); assert!(c0 >= c1); let open = |c: u16| Vec3::new((c >> 11) as f32 * 255.0 / 31.0, (c >> 5 & 63) as f32 * 255.0 / 63.0, (c & 31) as f32 * 255.0 / 31.0); let (p, q) = (open(c0), open(c1)); let all = [p, q, (p * 2.0 + q) / 3.0, (p + q * 2.0) / 3.0]; let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            for k in 0..16 { let (x, y) = (n % (w / 4) * 4 + k % 4, n / (w / 4) * 4 + k / 4); let i = (y * w + x) * 4; let d = all[(bits >> (2 * k) & 3) as usize] - Vec3::new(px[i] as f32, px[i + 1] as f32, px[i + 2] as f32); off += d.length_squared() as f64 / 3.0; worst = worst.max(d.abs().max_element()) } }
        let mean = (off / (w * h) as f64).sqrt(); println!("off by {mean:.2} of 255 on average, {worst:.0} at worst, {:.0?}", t0.elapsed()); assert!(mean < 3.0 && worst < 24.0);
    }
    #[test] fn every_model_can_be_read() { let built = common::world::airports().iter().flat_map(|a| &a.models).map(|m| format!("buildings/{}", m.0)).chain(std::fs::read_dir(common::sim::root().join("assets/scenery/ramp")).unwrap().map(|f| format!("ramp/{}", f.unwrap().path().file_stem().unwrap().to_str().unwrap()))); for n in FLEET.iter().map(|n| format!("parked/{n}")).chain(built) { let m = read(&std::fs::read(common::sim::root().join(format!("assets/scenery/{n}.bin"))).unwrap()).unwrap(); let (tri, mb) = (m.parts.iter().map(|p| p.0.indices().unwrap().len() / 3).sum::<usize>(), m.pictures.iter().map(|p| p.1.data.as_ref().unwrap().len()).sum::<usize>() as f64 / 1e6); println!("{n}: {tri} triangles in {} parts, {mb:.1} MB of pictures", m.parts.len()); let far = m.parts.iter().filter_map(|p| p.1.as_ref()?.as_ref()).map(|f| f.indices().unwrap().len() / 3).sum::<usize>(); if far > 0 { println!("   {far} from afar"); assert!(far * 2 < tri) }
        assert!((if n.starts_with("parked/") { 8_000..140_000 } else { 10..60_000 }).contains(&tri) && m.parts.iter().all(|p| p.3 == u32::MAX || (p.3 as usize) < m.pictures.len())) } }
}
