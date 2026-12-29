//! Smoke of tyres that meet the runway, and what wheels throw up on grass, gravel, snow and wet asphalt.
use bevy::{asset::RenderAssetUsages, camera::visibility::NoFrustumCulling, light::NotShadowCaster, math::DVec3, mesh::{Indices, PrimitiveTopology}, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use common::{Moved, Replay, Air, Dust, Eye, Flight, Land, MapPos, Paused, Puff, Setup, Stage, Sun, geo, world::Surface};

const MOST: usize = 420;
pub struct Cloud { at: DVec3, vel: Vec3, age: f32, kind: Dust, size: f32, turn: f32 }
#[derive(Resource, Default)] pub struct Smoke { dice: u32, was: Vec<bool>, next: f32, burn: f32, clouds: Vec<Cloud> }
/// The map frame has moved, and the smoke goes with it.
pub fn turn(m: On<Moved>, mut s: ResMut<Smoke>) { let r = m.turn.rot.as_quat(); for c in &mut s.clouds { c.at = m.turn.point(c.at); c.vel = r * c.vel } }
fn dice(n: &mut u32) -> f32 { if *n == 0 { *n = 0x2545_F491 } *n ^= *n << 13; *n ^= *n >> 17; *n ^= *n << 5; (*n >> 8) as f32 / 16_777_216.0 }
/// A soft ball with uneven edges.
fn ball() -> Image {
    const N: usize = 96; let mut d = Vec::with_capacity(N * N * 4); let grain = |x: f32, y: f32| ((x * 1.7 + y * 0.6).sin() + (y * 2.3 - x * 0.9).sin() + 0.6 * (x * 4.1 + y * 3.3).sin() + 0.5 * (y * 6.2 - x * 5.1).cos()) / 3.1;
    for j in 0..N { for i in 0..N { let (x, y) = ((i as f32 + 0.5) / N as f32 * 2.0 - 1.0, (j as f32 + 0.5) / N as f32 * 2.0 - 1.0); let r = x.hypot(y) * (1.0 + 0.16 * grain(x * 3.0, y * 3.0)); let a = (1.0 - r).clamp(0.0, 1.0); let a = a * a * (3.0 - 2.0 * a) * (0.82 + 0.18 * grain(x * 5.0 + 2.0, y * 5.0)); let light = (0.90 - 0.14 * y + 0.06 * grain(y * 6.0, x * 6.0)).clamp(0.0, 1.0); let l = (light * 255.0) as u8; d.extend([l, l, l, (a.clamp(0.0, 1.0) * 255.0) as u8]) } }
    Image::new(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, d, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}
/// What the player's own wheels do.
pub fn kick(time: Res<Time>, (paused, replay): (Res<Paused>, Res<Replay>), stage: Res<State<Stage>>, flight: Res<Flight>, setup: Res<Setup>, air: Res<Air>, land: Option<Res<Land>>, mut s: ResMut<Smoke>, mut puffs: MessageWriter<Puff>) {
    let Some(land) = land else { return }; if *stage.get() != Stage::Flying || if replay.on { !replay.playing } else { paused.0 } { return } let now: Vec<bool> = flight.wheels.iter().map(|w| w.on_ground).collect(); let was = std::mem::replace(&mut s.was, now.clone()); let speed = flight.vel.length(); if was.len() != now.len() || speed < 6.0 { return }
    let liner = common::liner::flown(&setup.aircraft); let half = match setup.aircraft.as_str() { _ if liner.is_some() => liner.unwrap().0.track, "dhc6" => 1.9, "pc6" => 1.5, _ => 1.25 }; let big = match liner { Some((f, _)) if f.size > 0 => 1.35, Some(_) => 1.0, None => 0.45 }; let feet = liner.map_or(0.0, |l| l.1);
    let foot = |x: f64, z: f64| { let p = flight.pos + flight.rot * DVec3::new(x, 0.0, z); let (lat, lon, _) = geo::from_map(p); let g = land.ground(lat, lon); (geo::to_map(lat, lon, g.height + 0.15 + 0.25 * big), g.surface) };
    let met = now.iter().zip(&was).any(|(n, w)| *n && !*w); let ahead = flight.vel.as_vec3();
    if met && speed > 20.0 && foot(0.0, 0.3 + feet).1 == Surface::Asphalt && air.rain < 0.05 { for x in [-half, half] { for k in 0..14 { let (at, _) = foot(x + (dice(&mut s.dice) as f64 - 0.5) * 0.8, 0.3 + feet + k as f64 * 0.6); puffs.write(Puff { at, vel: ahead * (0.05 + 0.3 * dice(&mut s.dice)) + Vec3::Y * 0.6, kind: Dust::Rubber, size: big as f32 }); } } }
    if !now.iter().any(|n| *n) { return } s.next -= if replay.on { replay.step(time.delta_secs_f64()) as f32 } else { time.delta_secs() }; if s.next > 0.0 { return } s.next = (0.9 / speed as f32).clamp(0.02, 0.12);
    let x = if dice(&mut s.dice) < 0.5 { -half } else { half }; let (at, on) = foot(x, 0.6 + feet); let share = (speed as f32 / 30.0).min(1.0);
    let kind = if air.snow_cover_m > 0.02 || on == Surface::Snow { Dust::Snow } else if air.rain > 0.1 && on == Surface::Asphalt { Dust::Water } else { match on { Surface::Gravel => Dust::Dirt, Surface::Grass if air.rain < 0.05 && speed > 14.0 => Dust::Dirt, _ => return } };
    puffs.write(Puff { at, vel: ahead * 0.25 + Vec3::Y * (0.8 + 1.4 * share) + Vec3::new(dice(&mut s.dice) - 0.5, 0.0, dice(&mut s.dice) - 0.5) * 1.4, kind, size: (0.35 + 0.5 * big as f32) * (0.4 + 0.6 * share) });
}
/// An engine on fire: flames at its end and a black trail that hangs in the air. One that has only stopped smokes a little.
pub fn burn(time: Res<Time>, (paused, replay): (Res<Paused>, Res<Replay>), stage: Res<State<Stage>>, flight: Res<Flight>, setup: Res<Setup>, mut s: ResMut<Smoke>, mut puffs: MessageWriter<Puff>) {
    let fire = flight.faults.contains(&common::sim::Fault::Fire); if !(fire || flight.faults.contains(&common::sim::Fault::Engine)) || *stage.get() != Stage::Flying || if replay.on { !replay.playing } else { paused.0 } { return }
    let dt = if replay.on { replay.step(time.delta_secs_f64()) as f32 } else { time.delta_secs() }.min(0.1); let count = match setup.aircraft.as_str() { "a388" => 4, "dhc6" => 2, a if common::liner::flown(a).is_some() => 2, _ => 1 }; let dead = flight.engines.iter().take(count).rposition(|e| !e.running).unwrap_or(count - 1); let side = if dead == 0 { -1.0 } else { 1.0 };
    let at = match setup.aircraft.as_str() { "a320" => DVec3::new(5.75 * side, -1.55, -0.6), "b789" | "b78x" => DVec3::new(9.9 * side, -1.6, -3.0), "a359" => DVec3::new(10.5 * side, -1.5, -4.6), "a388" => DVec3::new([-25.7, -14.9, 14.9, 25.7][dead.min(3)], [-2.4, -4.0, -4.0, -2.4][dead.min(3)], [1.5, -3.0, -3.0, 1.5][dead.min(3)]), "dhc6" => DVec3::new(2.8 * side, 1.0, -1.5), _ => DVec3::new(0.0, -0.3, -1.6) }; let gap = if fire { 0.012 } else { 0.05 };
    s.burn += dt; while s.burn > gap { s.burn -= gap; let ago = s.burn as f64; let odd = |s: &mut Smoke| Vec3::new(dice(&mut s.dice) - 0.5, dice(&mut s.dice) - 0.5, dice(&mut s.dice) - 0.5); let o = odd(&mut s); let here = flight.pos + flight.rot * (at + o.as_dvec3() * 0.6) - flight.vel * ago; let v = flight.vel.as_vec3();
        puffs.write(Puff { at: here, vel: v * 0.06 + o * 3.0, kind: Dust::Soot, size: if fire { 1.0 } else { 0.45 } }); if fire { puffs.write(Puff { at: here, vel: v * 0.72 + o * 2.0, kind: Dust::Flame, size: 1.0 }); }
    }
}
/// All smoke is one mesh of squares that face the eye, made anew for every picture: a thousandfold cheaper than a thing and a paint for each, and nothing that changes every moment has to be prepared again.
#[derive(Component)] pub struct Drawn;
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drift(time: Res<Time>, (paused, replay): (Res<Paused>, Res<Replay>), eye: Res<Eye>, sun: Res<Sun>, air: Res<Air>, mut s: ResMut<Smoke>, mut puffs: MessageReader<Puff>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut paints: ResMut<Assets<StandardMaterial>>, mut drawn: Query<(&mut MapPos, &mut Visibility, &Mesh3d), With<Drawn>>) {
    let dt = if replay.on { replay.step(time.delta_secs_f64().min(0.1)) as f32 } else if paused.0 { 0.0 } else { time.delta_secs().min(0.1) }; let day = (0.03 + 0.97 * (1.0 - sun.night)) * (0.35 + 0.65 * (sun.height / 25.0).clamp(0.0, 1.0)); let (right, up) = (eye.rot * DVec3::X, eye.rot * DVec3::Y);
    let Ok((mut sheet, mut seen, mesh)) = drawn.single_mut() else {
        let picture = images.add(ball()); let flat = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3]).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; 3]).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 3]).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3]).with_inserted_indices(Indices::U32(vec![0, 1, 2]));
        commands.spawn((Name::new("smoke"), Drawn, Mesh3d(meshes.add(flat)), MeshMaterial3d(paints.add(StandardMaterial { base_color: Color::WHITE, base_color_texture: Some(picture), unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() })), MapPos(eye.pos), Visibility::Hidden, NotShadowCaster, NoFrustumCulling)); return
    };
    let mut all: Vec<(f32, [Vec3; 4], Vec4)> = vec![]; let s = &mut *s; for c in &mut s.clouds { c.age += dt }
    // What is new is drawn at once, where it came from: a picture later the aircraft would be metres ahead of it.
    let mut fresh = s.clouds.len();
    for p in puffs.read() { if s.clouds.len() >= MOST || p.at.distance(eye.pos) > 2_500.0 { continue } let turn = dice(&mut s.dice) * 6.3; let size = p.size * (0.75 + 0.5 * dice(&mut s.dice)); s.clouds.push(Cloud { at: p.at, vel: p.vel, age: 0.0, kind: p.kind, size, turn }) }
    s.clouds.retain_mut(|c| {
        let new = fresh == 0; fresh = fresh.saturating_sub(1); let dt = if new { 0.0 } else { dt }; let (life, first, last, thick) = match c.kind { Dust::Rubber => (3.2, 0.9, 6.5, 0.17), Dust::Dirt => (2.2, 0.5, 3.6, 0.20), Dust::Snow => (1.7, 0.5, 4.0, 0.34), Dust::Water => (0.9, 0.4, 2.4, 0.20), Dust::Soot => (3.6, 1.3, 11.0, 0.95), Dust::Flame => (0.16, 1.3, 0.6, 0.95) }; let u = c.age / life; if u >= 1.0 { return false }
        // It is stopped by the air at once and then goes where the wind goes.
        let slow = (-dt * if c.kind == Dust::Flame { 0.5 } else { 2.6 }).exp(); let wind = Vec3::new(air.wind.x as f32, 0.0, air.wind.z as f32) * 0.6; c.vel = wind + (c.vel - wind) * slow; c.at += (c.vel * dt).as_dvec3(); let wide = c.size * (first + (last - first) * u.powf(0.55));
        let away = (c.at - eye.pos).length() as f32; let near = ((away - 1.5) / 4.0).clamp(0.0, 1.0); let tone = match c.kind { Dust::Rubber => Vec3::new(0.80, 0.81, 0.84), Dust::Dirt => Vec3::new(0.52, 0.45, 0.35), Dust::Snow => Vec3::new(0.95, 0.97, 1.0), Dust::Water => Vec3::new(0.84, 0.88, 0.92), Dust::Soot => Vec3::splat(0.012 + 0.07 * u), /* its own light, whatever the hour */ Dust::Flame => Vec3::new(5.0, 1.5, 0.25) * (1.0 - 0.6 * u) / day.max(0.02) } * day * 0.8;
        let (sin, cos) = ((c.turn + c.age * 0.25) as f64).sin_cos(); let (a, b) = ((right * cos + up * sin) * wide as f64 * 0.5, (up * cos - right * sin) * wide as f64 * 0.5); let mid = c.at - sheet.0; let come = match c.kind { Dust::Soot => 0.3 + u * 25.0, Dust::Flame => 0.5 + u * 9.0, _ => u * 9.0 }.min(1.0); all.push((away, [mid - a - b, mid + a - b, mid + a + b, mid - a + b].map(|p| p.as_vec3()), tone.extend(thick * come * (1.0 - u).powf(1.4) * near))); true
    });
    let show = if all.is_empty() { Visibility::Hidden } else { Visibility::Inherited }; if *seen != show { *seen = show }
    if !all.is_empty() && let Some(mut m) = meshes.get_mut(&mesh.0) {
        // What is farthest is drawn first.
        all.sort_by(|a, b| b.0.total_cmp(&a.0)); let front = (eye.rot * DVec3::Z).as_vec3().to_array();
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, all.iter().flat_map(|q| q.1.map(|p| p.to_array())).collect::<Vec<_>>()); m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![front; all.len() * 4]); m.insert_attribute(Mesh::ATTRIBUTE_UV_0, all.iter().flat_map(|_| [[0.0f32, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]).collect::<Vec<_>>());
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, all.iter().flat_map(|q| [q.2.to_array(); 4]).collect::<Vec<_>>()); m.insert_indices(Indices::U32((0..all.len() as u32).flat_map(|k| [0, 1, 2, 0, 2, 3].map(|c| k * 4 + c)).collect()));
    }
    // The mesh counts from a place that stays where it is for a while, so that it is always drawn where it was meant.
    if sheet.0.distance(eye.pos) > 1_500.0 { sheet.0 = eye.pos }
}
