//! Cloud shadows on the ground: a picture of how much sun comes through, laid over the land along the sun's rays.
use crate::{SunLight, clouds::{Layer, Shares}, sun::Shine};
use bevy::{asset::RenderAssetUsages, light::DirectionalLightTexture, math::DVec3, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}, tasks::{AsyncComputeTaskPool, Task, futures_lite::future}};
use common::{Eye, Land, Origin, geo};
use std::sync::Arc;

/// Half the width of the picture on the ground, and its size in pixels.
const REACH: f32 = 36_000.0; const SIDE: usize = 512;
const EARTH: f32 = 6_371_000.0;

/// The weather picture in memory, read the way the shader reads it.
#[derive(Clone)] pub struct Field { pub side: usize, pub rgba: Arc<Vec<u8>> }
impl Field {
    fn at(&self, p: Vec2, channel: usize) -> f32 {
        let q = p * self.side as f32 - 0.5; let (c, f) = (q.floor(), q.fract_gl()); let n = self.side as i32;
        let v = |i: i32, j: i32| self.rgba[(((c.y as i32 + j).rem_euclid(n) * n + (c.x as i32 + i).rem_euclid(n)) * 4) as usize + channel] as f32 / 255.0;
        (v(0, 0) * (1.0 - f.x) + v(1, 0) * f.x) * (1.0 - f.y) + (v(0, 1) * (1.0 - f.x) + v(1, 1) * f.x) * f.y
    }
}
/// What the clouds look like now; `clouds::describe` keeps it up to date.
#[derive(Resource, Clone, Default)] pub struct Overhead { pub layers: Vec<Layer>, pub drift: Vec2 }
#[derive(Default)] pub struct Work { image: Option<Handle<Image>>, task: Option<(Task<Vec<u8>>, DVec3)>, centre: DVec3, made: Option<(Vec3, Vec2, usize, DVec3)> }

/// The share of sunlight that reaches the ground along one ray, given a point on it. `land` tells the height of the ground under a place:
/// a ray that meets a summit above the clouds never gets to them.
fn through(sky: &Overhead, field: &Field, on_ray: Vec3, sun: Vec3, land: &impl Fn(Vec3) -> f32) -> f32 {
    let mut light = 1.0f32;
    for l in &sky.layers {
        let mid = l.base + (l.top - l.base) * 0.35; let mut p = on_ray;
        for _ in 0..2 { let alt = p.y + (p.x * p.x + p.z * p.z) / (2.0 * EARTH); p += sun * ((mid - alt) / sun.y) }
        let q = Vec2::new(p.x, p.z) + sky.drift;
        let dim = if l.kind > 2.5 { 1.0 - 0.18 * ((field.at(q / 118_000.0, 0) - l.from_value) / 0.5).clamp(0.0, 1.0) } else {
            let (tile, channel, soft) = if l.kind == 1.0 { (71_000.0, 2, 0.22) } else if l.kind == 2.0 { (96_000.0, 3, 0.3) } else { (52_000.0, 3, 0.35) };
            let cover = ((field.at(q / tile, channel) - l.from_value) / soft).clamp(0.0, 1.0);
            0.10 + 0.90 * (-cover * 7.0).exp()
        };
        if dim < 0.99 { let above = ((land(p) - mid) / 200.0).clamp(0.0, 1.0); light *= dim + (1.0 - dim) * above }
    }
    light
}
#[allow(clippy::too_many_arguments)]
pub fn shade(mut commands: Commands, mut work: Local<Work>, eye: Res<Eye>, origin: Res<Origin>, shine: Res<Shine>, sky: Res<Overhead>, shares: Option<Res<Shares>>, land: Option<Res<Land>>, mut images: ResMut<Assets<Image>>, mut lamp: Query<(Entity, &mut Transform), With<SunLight>>) {
    let (Some(shares), Ok((id, mut t))) = (shares, lamp.single_mut()) else { return };
    // Shadows of a very low sun would lie a hundred kilometres away.
    if sky.layers.is_empty() || shine.dir.y < 0.06 { if work.made.take().is_some() { commands.entity(id).remove::<DirectionalLightTexture>(); t.scale = Vec3::ONE; } return }
    let w = &mut *work;
    if let Some((task, centre)) = &mut w.task && let Some(pixels) = future::block_on(future::poll_once(task)) {
        let picture = Image::new(Extent3d { width: SIDE as u32, height: SIDE as u32, depth_or_array_layers: 1 }, TextureDimension::D2, pixels, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
        w.centre = *centre; w.task = None;
        let h = images.add(picture); w.image = Some(h.clone()); commands.entity(id).insert(DirectionalLightTexture { image: h, tiled: true });
    }
    let now = (shine.dir, sky.drift, sky.layers.len(), eye.pos);
    let stale = w.made.is_none_or(|m| m.0.dot(now.0) < 0.99998 || m.1.distance(now.1) > 120.0 || m.2 != now.2 || m.3.distance(now.3) > 6000.0);
    if stale && w.task.is_none() {
        w.made = Some(now);
        let land = land.map(|l| l.0.clone()); let (sky, field, sun, turn, centre) = (sky.clone(), shares.field.clone(), shine.dir, t.rotation, eye.pos.round());
        w.task = Some((AsyncComputeTaskPool::get().spawn(async move {
            let middle = centre.as_vec3(); let (x, y) = (turn * Vec3::X, turn * Vec3::Y);
            let high = |p: Vec3| { let (lat, lon, _) = geo::from_map(p.as_dvec3()); land.as_ref().and_then(|l| l.rough(lat, lon)).unwrap_or(0.0) as f32 };
            (0..SIDE * SIDE).map(|k| { let u = (k % SIDE) as f32 + 0.5; let v = (k / SIDE) as f32 + 0.5; let (lx, ly) = (1.0 - 2.0 * u / SIDE as f32, 2.0 * v / SIDE as f32 - 1.0); (through(&sky, &field, middle + x * (lx * REACH) + y * (ly * REACH), sun, &high) * 255.0) as u8 }).collect()
        }), centre));
    }
    if w.image.is_some() { t.translation = origin.render(w.centre); t.scale = Vec3::new(REACH, REACH, 1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn full_cloud_shades_and_clear_sky_does_not() {
        let field = Field { side: 2, rgba: Arc::new(vec![255; 16]) }; let sun = Vec3::new(0.3, 0.8, 0.2).normalize();
        let sky = |from| Overhead { layers: vec![Layer { base: 2900.0, top: 3900.0, from_value: from, density: 0.05, kind: 0.0, ..default() }], drift: Vec2::ZERO };
        assert!(through(&sky(0.2), &field, Vec3::new(5e3, 800.0, -2e4), sun, &|_| 800.0) < 0.12); assert!(through(&sky(1.2), &field, Vec3::ZERO, sun, &|_| 0.0) > 0.99);
        assert!(through(&sky(0.2), &field, Vec3::new(5e3, 4500.0, -2e4), sun, &|_| 4500.0) > 0.99, "a summit above the clouds stays in the sun");
    }
}
