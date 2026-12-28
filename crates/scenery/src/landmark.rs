//! Hand-made models that stand alone in the landscape: windmills whose sails turn, wind turbines, buoys, lighthouses, and the buildings a city is known by.
//! Where each stands is listed in `assets/scenery/landmarks-<country>.json`, made by `scripts/landmarks.mjs`.
use crate::parked::Parked;
use bevy::{math::DVec3, prelude::*};
use common::*;
use std::sync::LazyLock;

pub struct Mark { pub file: String, pub lat: f64, pub lon: f64, pub heading: f64, /// Height above the sea; on the ground if there is none.
    height: Option<f64> }
pub static MARKS: LazyLock<Vec<Mark>> = LazyLock::new(|| geo::Country::ALL.iter().filter_map(|c| std::fs::read(sim::root().join(format!("assets/scenery/landmarks-{}.json", c.code()))).ok()).filter_map(|b| serde_json::from_slice::<Vec<(String, f64, f64, f64, Option<f64>)>>(&b).ok()).flatten().map(|(file, lat, lon, heading, height)| Mark { file, lat, lon, heading, height }).collect());
/// Where the axle of each kind is, how far its front looks up, and how many turns a minute it makes at most.
const AXLES: [(&str, [f32; 3], f32, f32); 12] = [("V126-200m", [-7.476, 0.544, 0.826], 0.0600, 11.0), ("Siemens_3-0DD-108", [-7.838, 93.580, 0.0], 0.0872, 13.0), ("Enercon_E-126", [-7.378, 85.646, 0.0], 0.0872, 11.0), ("windturbine", [0.0, 81.0, 0.0], 0.0, 13.0),
    ("Molen_Achtkante_Grondzeiler", LOW, 0.1736, 16.0), ("Molen_Achtkante_Stellingmolen", HIGH, 0.1736, 16.0), ("Molen_Grondzeiler", LOW, 0.1736, 16.0), ("Molen_Grondzeiler_Wit", LOW, 0.1736, 16.0), ("Molen_Stellingmolen", HIGH, 0.1736, 16.0), ("Wipwatermolen", LOW, 0.1736, 16.0), ("Wipwatermolen_rood", LOW, 0.1736, 16.0), ("Wipwatermolen_zwart", LOW, 0.1736, 16.0)];
const LOW: [f32; 3] = [-3.586, 14.482, 0.0]; const HIGH: [f32; 3] = [-3.586, 23.482, 0.0];
/// How far away each is worth drawing, metres.
fn reach(file: &str) -> f64 { let n = file.split('/').next_back().unwrap_or(""); if file.starts_with("buildings/") { 14_000.0 } else if n.contains("uoy") || n.contains("bank") { 2_200.0 } else if n.starts_with("Molen") || n.starts_with("Wip") { 6_500.0 } else if n.starts_with("EHAM_") { 5_000.0 } else { 15_000.0 } }

struct Standing { parts: Vec<Entity>, level: Quat, axle: Option<(Vec3, f32, f32)>, turned: f32, sure: bool }
#[derive(Resource, Default)] pub struct Landmarks { up: std::collections::HashMap<usize, Standing>, wait: f32 }

pub fn raise(mut l: ResMut<Landmarks>, eye: Res<Eye>, land: Res<Land>, time: Res<Time>, mut commands: Commands, mut placed: Query<&mut MapPos>) {
    l.wait -= time.delta_secs(); if l.wait > 0.0 { return } l.wait = 0.5; let (lat, lon, _) = geo::from_map(eye.pos); let flat = |m: &Mark| ((m.lat - lat) * 111_200.0).hypot((m.lon - lon) * 111_320.0 * lat.to_radians().cos());
    l.up.retain(|&k, s| { let keep = flat(&MARKS[k]) < reach(&MARKS[k].file) * 1.1; if !keep { for &e in &s.parts { commands.entity(e).try_despawn(); } } keep });
    for (k, m) in MARKS.iter().enumerate() {
        let d = flat(m); if d > reach(&m.file) { continue }
        if let Some(s) = l.up.get_mut(&k) {
            // The ground is known better the nearer one comes.
            if !s.sure && d < 4_000.0 && m.height.is_none() { let g = land.ground(m.lat, m.lon); if g.exact { s.sure = true; let at = geo::to_map(m.lat, m.lon, g.height); for (n, &e) in s.parts.iter().enumerate() { if let Ok(mut p) = placed.get_mut(e) { p.0 = at + if n == 2 { s.axle.map_or(DVec3::ZERO, |a| (s.level * Quat::from_rotation_y(s.turned) * a.0).as_dvec3()) } else { DVec3::ZERO } } } } }
            continue
        }
        let height = m.height.or_else(|| land.rough(m.lat, m.lon)); let Some(height) = height else { continue }; let at = geo::to_map(m.lat, m.lon, height); let name = m.file.split('/').next_back().unwrap_or(""); let axle = AXLES.iter().find(|a| a.0 == name);
        // What turns into the wind has no heading of its own.
        let level = geo::level(m.lat, m.lon).as_quat(); let turn = if axle.is_some() { level } else { geo::attitude(m.lat, m.lon, m.heading, 0.0, 0.0).as_quat() };
        let parts = [Some(m.file.clone()), axle.map(|_| format!("{}-head", m.file)), axle.map(|_| format!("{}-rotor", m.file))].into_iter().flatten().map(|f| commands.spawn((Name::new(if axle.is_some() { "mill" } else { "landmark" }), Parked(f), MapPos(at), Transform::from_rotation(turn))).id()).collect();
        l.up.insert(k, Standing { parts, level, axle: axle.map(|a| (Vec3::from(a.1), a.2, a.3)), turned: 0.0, sure: false });
    }
}
/// Mills face the wind and turn with it. There is always some at the height of their sails.
pub fn turn(mut l: ResMut<Landmarks>, air: Res<Air>, time: Res<Time>, mut bodies: Query<(&mut MapPos, &mut Transform)>) {
    let knots = air.wind.x.hypot(air.wind.z) as f32 * 1.944; let from = if knots < 2.0 { Vec3::new(-0.8, 0.0, 0.6) } else { Vec3::new(-air.wind.x as f32, 0.0, -air.wind.z as f32) }; let t = time.elapsed_secs();
    for (&k, s) in &mut l.up { let Some((hub, tilt, most)) = s.axle else { continue }; let [_, head, rotor] = s.parts[..] else { continue }; let foot = { let Ok(b) = bodies.get(s.parts[0]) else { continue }; b.0.0 };
        // The front looks along -x until it is turned.
        let want = from.z.atan2(-from.x); s.turned += (want - s.turned + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU).min(std::f32::consts::TAU) - std::f32::consts::PI; let face = s.level * Quat::from_rotation_y(s.turned); let luck = (k as f32 * 0.618).fract(); let speed = ((knots.max(9.0) - 3.0) * 0.9 * (0.8 + 0.4 * luck)).min(most) / 60.0;
        // Counted in whole turns, so that it stays exact after hours.
        let round = ((t as f64 * speed as f64 + luck as f64).fract() * std::f64::consts::TAU) as f32; let axis = Vec3::new(-(1.0 - tilt * tilt).sqrt(), tilt, 0.0);
        if let Ok((mut p, mut q)) = bodies.get_mut(head) { p.0 = foot; q.rotation = face }
        if let Ok((mut p, mut q)) = bodies.get_mut(rotor) { p.0 = foot + (face * hub).as_dvec3(); q.rotation = face * Quat::from_axis_angle(axis, round) } }
}
#[cfg(test)]
mod tests {
    #[test] fn mills_look_into_the_wind() { use bevy::prelude::*; for from in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::new(0.6, 0.0, -0.8)] { let r = Quat::from_rotation_y(from.z.atan2(-from.x)); assert!((r * Vec3::NEG_X).distance(from) < 1e-5, "{from}: {}", r * Vec3::NEG_X) } }
}
