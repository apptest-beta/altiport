//! The aircraft's own lamps: beams that light the ground and the cabin, and bulbs that are seen from far away.
use crate::{Body, Hangar};
use bevy::prelude::*;
use common::*;

#[derive(Component)] pub struct Beam(usize);
#[derive(Component)] pub struct Bulb(usize);

/// Brightness of a lamp in the middle of its beam, in candela, after what is fitted to light aircraft of these years.
fn candela(lamp: &fgmodel::Lamp) -> f32 {
    let name = lamp.name.to_lowercase();
    if name.contains("landing") { 110_000.0 } else if name.contains("taxi") { 45_000.0 } else if name.contains("strobe") { 400.0 } else if name.contains("beacon") { 100.0 } else if name.contains("nav") || name.contains("tail") { 20.0 }
        // Cabin and instrument lamps: the smaller the space they are meant to fill, the weaker.
        else { (30.0 * lamp.range_m * lamp.range_m).clamp(0.1, 5.0) }
}
/// From the lamp to well clear of the blades, in metres.
const PAST_THE_PROPELLER: f32 = 2.5;
/// How much of a searchlight the picture shows. The night picture is set for stars and town lights, where a landing light would burn the ground white;
/// the pilot's eyes close down for it instead.
fn dazzle(candela: f32, ev100: f32) -> f32 { if candela > 1000.0 { (ev100 - 6.0).min(0.0).exp2() } else { 1.0 } }
/// Makes one entity for each lamp and bulb.
pub fn fit(commands: &mut Commands, body: Entity, model: &fgmodel::Model, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
    for (i, l) in model.lamps.iter().enumerate() {
        let bright = candela(l); let colour = Color::srgb(l.colour.x, l.colour.y, l.colour.z);
        let range = if bright > 10_000.0 { 700.0 } else { l.range_m.min(30.0) };
        let e = commands.spawn((Beam(i), ChildOf(body), Transform::default(), Visibility::Hidden)).id();
        match l.cone {
            Some(c) if c <= 90.0 => { let c = c.clamp(3.0, 85.0).to_radians(); commands.entity(e).insert(SpotLight { color: colour, intensity: 0.0, range, outer_angle: c, inner_angle: c * 0.5, radius: 0.02, ..default() }); }
            _ => { commands.entity(e).insert(PointLight { color: colour, intensity: 0.0, range, radius: 0.02, ..default() }); }
        }
    }
    let ball = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    for i in 0..model.glows.len() {
        let m = materials.add(StandardMaterial { base_color: Color::BLACK, emissive_exposure_weight: 1.0, reflectance: 0.0, ..default() });
        commands.spawn((Bulb(i), ChildOf(body), Mesh3d(ball.clone()), MeshMaterial3d(m), Transform::default(), Visibility::Hidden, mirrored(), bevy::light::NotShadowCaster));
    }
}
pub fn shine(hangar: NonSend<Hangar>, eye: Res<Eye>, flight: Res<Flight>, sun: Res<Sun>, canvas: Option<Res<Canvas>>, images: Res<Assets<Image>>, windows: Query<&Window>, mut materials: ResMut<Assets<StandardMaterial>>,
    mut beams: Query<(&Beam, &mut Transform, &mut Visibility, Option<&mut SpotLight>, Option<&mut PointLight>), Without<Bulb>>, mut bulbs: Query<(&Bulb, &mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), Without<Beam>>, bodies: Query<(), With<Body>>) {
    let (Some(plane), false) = (&hangar.0, bodies.is_empty()) else { return };
    for (Beam(i), mut at, mut seen, spot, point) in &mut beams {
        let Some(l) = plane.model.lamps.get(*i) else { continue };
        seen.set_if_neq(if l.level > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        if l.level <= 0.0 { continue }
        let mut place = Transform::from_matrix(l.place.into());
        // A turning propeller is drawn as a thin veil that would light up like a lampshade. Searchlights start ahead of it, as blades let nearly all of the beam through.
        if candela(l) > 1000.0 { let ahead = place.forward() * PAST_THE_PROPELLER; place.translation += ahead }
        at.set_if_neq(place);
        let bright = candela(l); let power = bright * dazzle(bright, sun.ev100) * l.level * 4.0 * std::f32::consts::PI;
        if let Some(mut s) = spot && s.intensity != power { s.intensity = power }
        if let Some(mut p) = point && p.intensity != power { p.intensity = power }
    }
    let rows = canvas.and_then(|c| images.get(&c.0).map(|i| i.height())).or(windows.iter().next().map(|w| w.physical_height())).unwrap_or(1080) as f32;
    let pixel = 2.0 * (eye.fov.to_radians() * 0.5).tan() / rows; let from = plane.eye(&eye, &flight);
    let exposure = 1.0 / (sun.ev100.exp2() * 1.2);
    for (Bulb(i), mut at, mut seen, material) in &mut bulbs {
        let Some(g) = plane.model.glows.get(*i) else { continue };
        let centre = Vec3::from(g.place.translation); let away = from - centre; let far = away.length();
        // Fades towards the edge of where the bulb can be seen from.
        let facing = g.direction.map_or(1.0, |d| { let off = g.place.transform_vector3(d).angle_between(away).to_degrees(); 1.0 - ((off - g.cone_deg * 0.85) / (g.cone_deg * 0.15).max(0.1)).clamp(0.0, 1.0) });
        let level = g.level * facing;
        seen.set_if_neq(if level > 0.001 { Visibility::Inherited } else { Visibility::Hidden });
        if level <= 0.001 { continue }
        // From afar the bulb is smaller than a pixel. Drawn a pixel wide and dimmer by as much, the same light arrives and nothing flickers.
        let radius = (g.size_m * 0.5).max(far * pixel * 0.7).max(0.002);
        at.set_if_neq(Transform::from_translation(centre).with_scale(Vec3::splat(radius)));
        let nits = (g.candela * level / (std::f32::consts::PI * radius * radius)).min(2000.0 / exposure);
        let c = Color::srgb(g.colour.x, g.colour.y, g.colour.z).to_linear(); let light = LinearRgba::rgb(c.red * nits, c.green * nits, c.blue * nits);
        if materials.get(&material.0).is_some_and(|m| (m.emissive.red - light.red).abs() + (m.emissive.green - light.green).abs() > 0.02 * (light.red + light.green)) && let Some(mut m) = materials.get_mut(&material.0) { m.emissive = light }
    }
}
