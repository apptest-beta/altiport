//! Windsocks: a mast and five rings of cloth that hang in a calm and stand out in fifteen knots of wind.
use crate::{look::Paints, shape::Sheet};
use bevy::{math::DVec3, prelude::*};
use common::{Air, MapPos, Weather};

const RINGS: usize = 5; const LONG: f32 = 0.72; const MAST: f32 = 6.0;
/// The sock as a whole, which turns with the wind; and one ring, counted from the mast.
#[derive(Component)] pub struct Sock; #[derive(Component)] pub struct Ring(usize);

/// The mast's foot is `at`. Returns the one entity that everything else hangs from.
pub fn raise(commands: &mut Commands, meshes: &mut Assets<Mesh>, paints: &Paints, at: DVec3) -> Entity {
    let mut mast = Sheet::default(); mast.block(Vec3::Y * MAST / 2.0, Vec3::X * 0.045, Vec3::Y * MAST / 2.0, Vec3::Z * 0.045, Vec4::new(0.75, 0.75, 0.75, 1.0)); mast.block(Vec3::Y * 0.1, Vec3::X * 0.4, Vec3::Y * 0.1, Vec3::Z * 0.4, Vec4::new(0.35, 0.35, 0.33, 1.0));
    let cloth: Vec<Handle<Mesh>> = (0..RINGS).map(|k| { let wide = |k: usize| 0.45 - 0.05 * k as f32; let mut s = Sheet::default(); const N: usize = 12;
        let color = if k % 2 == 0 { Vec4::new(0.72, 0.05, 0.02, 1.0) } else { Vec4::new(0.80, 0.78, 0.74, 1.0) };
        for i in 0..N { let rim = |i: usize| { let a = i as f32 / N as f32 * std::f32::consts::TAU; Vec3::new(a.cos(), a.sin(), 0.0) }; let (p, q) = (rim(i), rim(i + 1)); let end = Vec3::Z * LONG; for (at, n) in [(p * wide(k), p), (q * wide(k), q), (q * wide(k + 1) + end, q), (p * wide(k + 1) + end, p)] { s.vertex(at, n, Vec2::ZERO, Vec2::ZERO, color); } s.fan(4) }
        meshes.add(s.mesh()) }).collect();
    commands.spawn((Name::new("windsock"), Mesh3d(meshes.add(mast.mesh())), MeshMaterial3d(paints.plain.clone()), MapPos(at))).with_children(|p| {
        p.spawn((Sock, Transform::from_translation(Vec3::Y * (MAST - 0.4)), Visibility::default())).with_children(|p| { for (k, m) in cloth.into_iter().enumerate() { p.spawn((Ring(k), Mesh3d(m), MeshMaterial3d(paints.plain.clone()))); } });
    }).id()
}
/// The cloth points where the wind goes, each ring hanging a little more than the one before.
pub fn blow(time: Res<Time>, air: Res<Air>, weather: Res<Weather>, mut socks: Query<(&mut Transform, &Children), With<Sock>>, mut rings: Query<(&Ring, &mut Transform), Without<Sock>>) {
    let wind = Vec2::new(air.wind.x as f32, air.wind.z as f32); let t = time.elapsed_secs(); let gust = 1.0 + (weather.gust_kt - weather.wind_kt).max(0.0) / weather.wind_kt.max(4.0) * 0.5 * (t * 0.9).sin(); let knots = wind.length() * 1.944 * gust; let stand = (knots / 15.0).clamp(0.0, 1.0);
    let turn = if knots > 0.5 { wind.x.atan2(wind.y) } else { 0.6 } + (t * 1.7).sin() * 0.10 * stand; let mut place = [Transform::IDENTITY; RINGS]; let mut at = Vec3::Z * 0.1;
    for (k, p) in place.iter_mut().enumerate() { let hang = 1.45 * (1.0 - stand).powf(1.3) * (0.55 + 0.45 * k as f32 / 2.0).min(1.0) + 0.05 + 0.07 * stand * (t * 9.0 - k as f32 * 1.1).sin(); let r = Quat::from_rotation_x(hang); *p = Transform { translation: at, rotation: r, scale: Vec3::ONE }; at += r * Vec3::Z * LONG }
    for (mut sock, children) in &mut socks { sock.rotation = Quat::from_rotation_y(turn); for c in children { if let Ok((ring, mut t)) = rings.get_mut(*c) { *t = place[ring.0] } } }
}
