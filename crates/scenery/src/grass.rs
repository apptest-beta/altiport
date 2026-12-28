//! Grass beside runways and taxiways: one patch of blades, drawn many times round the camera. Each takes the colour that the aerial photo has where it stands.
use crate::{got, shape::linear};
use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, math::DVec3, mesh::{Indices, MeshTag, PrimitiveTopology}, pbr::{MaterialExtension, MaterialPlugin}, platform::collections::HashMap, prelude::*, render::render_resource::{AsBindGroup, ShaderType}, shader::ShaderRef};
use common::{Air, Eye, Frame, Land, MapPos, Quality, Settings, Weather, geo::{self, Tile}, world::{Airport, GROUND_ZOOM, Job, Photo, airports, inside}};

#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Lawn { blow: Vec2, wind: f32, reach: f32, wet: f32, snow_line: f32, spare: Vec2 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Blades { #[uniform(100)] lawn: Lawn }
impl MaterialExtension for Blades { fn vertex_shader() -> ShaderRef { "shaders/scenery/grass.wesl".into() } fn fragment_shader() -> ShaderRef { "shaders/scenery/grass.wesl".into() } fn enable_prepass() -> bool { false } fn enable_shadows() -> bool { false } }
type Paint = crate::look::With<Blades>;
#[derive(Resource)] struct Kit { patches: Vec<Handle<Mesh>>, paint: Handle<Paint> }
#[derive(Resource, Default)] pub struct Lawns { up: HashMap<(usize, i32, i32), Option<Entity>>, photos: HashMap<Tile, Job<Photo>>, at: DVec3 }
pub struct GrassPlugin;
impl Plugin for GrassPlugin { fn build(&self, app: &mut App) { app.add_plugins(MaterialPlugin::<Paint>::default()).init_resource::<Lawns>().add_systems(Startup, make).add_systems(Update, (grow, stir).chain().run_if(resource_exists::<Land>).in_set(Frame::View)); } }

/// Metres along the side of a patch, and how many tufts and blades are in it.
const SIDE: f64 = 5.0; const TUFTS: usize = 150; const EACH: usize = 5; const KINDS: usize = 3;
fn patch(seed: u32) -> Mesh {
    let mut n = seed * 7919 + 17; let mut d = || { n ^= n << 13; n ^= n >> 17; n ^= n << 5; (n >> 8) as f32 / 16_777_216.0 };
    let (mut at, mut normal, mut colour, mut uv, mut tri) = (vec![], vec![], vec![], vec![], vec![]);
    for _ in 0..TUFTS { let foot = Vec3::new(d() - 0.5, 0.0, d() - 0.5) * SIDE as f32 * 1.06; let tall = 0.07 + 0.17 * d() * d() + if d() < 0.06 { 0.14 } else { 0.0 }; let tone = 0.75 + 0.5 * d(); let dry = d();
        for _ in 0..EACH { let a = d() * std::f32::consts::TAU; let out = Vec3::new(a.cos(), 0.0, a.sin()); let side = Vec3::new(-out.z, 0.0, out.x) * (0.010 + 0.012 * d()); let foot = foot + out * 0.10 * d(); let tip = foot + Vec3::Y * tall * (0.7 + 0.6 * d()) + out * tall * (0.2 + 0.7 * d()); let mid = foot.lerp(tip, 0.55) + Vec3::Y * tall * 0.12; let first = at.len() as u32;
            // Lit like the ground it covers, not like a thousand separate leaves.
            for (p, up) in [(foot - side, 0.0), (foot + side, 0.0), (mid - side * 0.8, 0.55), (mid + side * 0.8, 0.55), (tip, 1.0)] { at.push(p.to_array()); normal.push((Vec3::Y + out * 0.35).normalize().to_array()); colour.push([tone, dry, up, 1.0]); uv.push([up, tall]) }
            tri.extend([first, first + 1, first + 2, first + 2, first + 1, first + 3, first + 2, first + 3, first + 4]) } }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colour).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv).with_inserted_indices(Indices::U32(tri))
}
fn make(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<Paint>>) {
    let paint = paints.add(Paint { base: StandardMaterial { double_sided: true, cull_mode: None, perceptual_roughness: 0.85, reflectance: 0.25, ..default() }, extension: Blades { lawn: default() } }); commands.insert_resource(Kit { patches: (0..KINDS).map(|k| meshes.add(patch(k as u32 + 1))).collect(), paint })
}
fn reach(s: &Settings) -> f64 { match s.shadows { Quality::Low => 0.0, Quality::Medium => 55.0, Quality::High => 85.0, Quality::Ultra => 130.0 } }
/// Not on concrete and not on a runway of any kind, nor so near that blades hang over the edge.
fn green(a: &Airport, lat: f64, lon: f64) -> bool {
    a.runways.iter().all(|r| { let (x, y) = r.along_right(lat, lon); x < -3.0 || x > r.length_m() + 3.0 || y.abs() > r.width_m / 2.0 + 2.8 }) && !a.pavement.iter().any(|p| inside(&p[0], lat, lon) && !p[1..].iter().any(|h| inside(h, lat, lon)))
}
fn grow(land: Res<Land>, eye: Res<Eye>, kit: Res<Kit>, settings: Res<Settings>, mut l: ResMut<Lawns>, mut commands: Commands) {
    let far = reach(&settings); let (lat, lon, alt) = geo::from_map(eye.pos); let l = &mut *l;
    let here = airports().iter().enumerate().find(|(_, a)| (a.lat - lat).abs() < a.reach.0 + 0.004 && (a.lon - lon).abs() < a.reach.1 + 0.006 && alt - land.ground(lat, lon).height < 70.0).filter(|_| far > 0.0);
    let Some((k, a)) = here else { if !l.up.is_empty() { for (_, e) in l.up.drain() { if let Some(e) = e { commands.entity(e).try_despawn(); } } l.photos.clear() } return };
    let (north, east) = (111_150.0, 111_320.0 * a.lat.to_radians().cos()); let (x, y) = ((lon - a.lon) * east / SIDE, (lat - a.lat) * north / SIDE); let n = (far / SIDE).ceil() as i32; let (cx, cy) = (x.round() as i32, y.round() as i32);
    let away = |i: i32, j: i32| ((i as f64 - x).powi(2) + (j as f64 - y).powi(2)).sqrt() * SIDE;
    l.up.retain(|&(f, i, j), e| { let keep = f == k && away(i, j) < far + 12.0; if !keep && let Some(e) = e { commands.entity(*e).try_despawn(); } keep });
    // The nearest first, a few in every picture.
    let mut left = 220; let mut order: Vec<_> = (-n..=n).flat_map(|j| (-n..=n).map(move |i| (cx + i, cy + j))).filter(|&(i, j)| away(i, j) < far && !l.up.contains_key(&(k, i, j))).collect(); if order.len() > left { order.sort_by(|p, q| away(p.0, p.1).total_cmp(&away(q.0, q.1))) }
    for (i, j) in order {
        if left == 0 { break } left -= 1; let at = |i: f64, j: f64| (a.lat + j * SIDE / north, a.lon + i * SIDE / east); let (la, lo) = at(i as f64, j as f64);
        let clear = [(0.0, 0.0), (-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].iter().all(|&(di, dj)| { let q = at(i as f64 + di, j as f64 + dj); green(a, q.0, q.1) }); if !clear { l.up.insert((k, i, j), None); continue }
        let t = Tile::at(la, lo, GROUND_ZOOM); let job = l.photos.entry(t).or_insert_with(|| land.photo(t, 1, 50.0)); let Some(photo) = got(job) else { continue }; let Some(photo) = photo else { l.up.insert((k, i, j), None); continue };
        let (u, v) = Tile::units(la, lo, GROUND_ZOOM); let s = photo.size as i32; let (px, py) = ((u.fract() * s as f64) as i32, (v.fract() * s as f64) as i32); let mut sum = Vec3::ZERO; for b in -1..=1 { for c in -1..=1 { let q = (((py + b * 3).clamp(0, s - 1) * s + (px + c * 3).clamp(0, s - 1)) * 4) as usize; sum += linear([photo.rgba[q], photo.rgba[q + 1], photo.rgba[q + 2]]) } } let c = sum / 9.0;
        // Grey is a road, a roof or gravel; nearly black is water or a deep shadow.
        let (top, low) = (c.max_element(), c.min_element()); if top < 0.012 || (top - low) / top < 0.16 || c.z > c.y { l.up.insert((k, i, j), None); continue }
        let spot = land.ground(la, lo); let pos = geo::to_map(la, lo, spot.height); let dice = (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663)) as u32; let q = |v: f32| (v.clamp(0.0, 1.0).sqrt() * 255.0) as u32;
        // Lies on the slope of the ground.
        let h = |di: f64, dj: f64| { let q = at(i as f64 + di, j as f64 + dj); geo::to_map(q.0, q.1, land.ground(q.0, q.1).height) }; let (ex, sz) = ((h(0.5, 0.0) - h(-0.5, 0.0)).as_vec3().normalize(), (h(0.0, -0.5) - h(0.0, 0.5)).as_vec3().normalize()); let up = sz.cross(ex).normalize(); let turn = Quat::from_mat3(&Mat3::from_cols(ex, up, ex.cross(up))).normalize();
        let e = commands.spawn((Name::new("grass"), Mesh3d(kit.patches[dice as usize % KINDS].clone()), MeshMaterial3d(kit.paint.clone()), MeshTag::new(q(c.x) | q(c.y) << 8 | q(c.z) << 16), NotShadowCaster, MapPos(pos), Transform::from_rotation(turn * Quat::from_rotation_y((dice / 7 % 4) as f32 * std::f32::consts::FRAC_PI_2)))).id(); l.up.insert((k, i, j), Some(e));
    }
    l.at = eye.pos; if l.photos.len() > 40 { l.photos.clear() }
}
fn stir(kit: Res<Kit>, air: Res<Air>, weather: Res<Weather>, settings: Res<Settings>, mut paints: ResMut<Assets<Paint>>) {
    let w = Vec2::new(air.wind.x as f32, air.wind.z as f32); let now = Lawn { blow: w.normalize_or_zero(), wind: (w.length() / 14.0).clamp(0.05, 1.6), reach: reach(&settings) as f32, wet: weather.standing(), snow_line: weather.snow_line_m, spare: Vec2::ZERO };
    if let Some(p) = paints.get(&kit.paint) { let o = p.extension.lawn; if (o.wind - now.wind).abs() < 0.05 && o.blow.distance(now.blow) < 0.1 && o.reach == now.reach && (o.wet - now.wet).abs() < 0.02 && o.snow_line == now.snow_line { return } } if let Some(mut p) = paints.get_mut(&kit.paint) { p.extension.lawn = now }
}
#[cfg(test)] mod tests { use super::*;
    #[test] fn no_grass_grows_on_a_runway() { for a in airports() { for r in a.runways.iter().filter(|r| r.length_m() > 800.0) { let (lat, lon) = r.at(r.length_m() / 2.0, 3.0); assert!(!green(a, lat, lon), "{}", a.icao); } } }
}
