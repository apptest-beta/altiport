//! What pavement mirrors, sharply where it is wet and as a soft gleam where it is dry: everything that stands on an airfield, seen once more from below the ground. Only things on `common::MIRRORED` are drawn again,
//! without shadows and at a share of the picture's size; the sky comes from the engine's own picture of it.
use crate::look::{Pavement, Pool, With as Skin};
use bevy::{asset::RenderAssetUsages, camera::{ClearColorConfig, Exposure, Hdr, RenderTarget, visibility::RenderLayers}, core_pipeline::tonemapping::{DebandDither, Tonemapping}, image::ImageSampler, light::EnvironmentMapLight, math::DVec3, prelude::*, render::{render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages}, view::NoIndirectDrawing}};
use common::{Eye, Flight, Land, MainCamera, Origin, Quality, Settings, Sun, Weather, geo, world::airports};

/// The picture that the pavement looks into.
#[derive(Resource)] pub struct Mirror { pub picture: Handle<Image>, size: UVec2 }
#[derive(Component)] pub struct Below;
#[derive(Component)] pub struct BelowSun;
fn picture(size: UVec2) -> Image {
    let mut i = Image::new_fill(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 }, TextureDimension::D2, &[0; 8], TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT; i.sampler = ImageSampler::linear(); i
}
impl FromWorld for Mirror { fn from_world(w: &mut World) -> Self { let size = UVec2::splat(4); Self { picture: w.resource_mut::<Assets<Image>>().add(picture(size)), size } } }
pub fn hang(mut commands: Commands, mirror: Res<Mirror>) {
    commands.spawn((Below, Camera3d::default(), Camera { order: -1, invert_culling: true, is_active: false, clear_color: ClearColorConfig::Custom(Color::NONE), ..default() }, RenderTarget::Image(mirror.picture.clone().into()), NoIndirectDrawing, Hdr, Msaa::Off, Tonemapping::None, DebandDither::Disabled, RenderLayers::layer(common::MIRRORED), Projection::Perspective(PerspectiveProjection { near: 0.05, far: 6_000.0, ..default() })));
    commands.spawn((BelowSun, DirectionalLight { shadow_maps_enabled: false, illuminance: 0.0, ..default() }, RenderLayers::layer(common::MIRRORED), Transform::default()));
}
/// How far from an airport and how high above it the ground is worth a second picture.
const FAR: f64 = 4_500.0; const HIGH: f64 = 450.0;
/// The mirror lies in the ground below the aircraft; where the airfield rises or falls from there, `pavement.wesl` makes up for it.
fn height(at: (f64, f64), above: f64, land: &Land) -> Option<f64> {
    let a = airports().iter().find(|a| geo::distance_bearing(at, (a.lat, a.lon)).0 < FAR)?; if above - a.elevation_m > HIGH { return None } Some(land.ground(at.0, at.1).height)
}
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn look(land: Res<Land>, eye: Res<Eye>, flight: Res<Flight>, weather: Res<Weather>, settings: Res<Settings>, sun: Res<Sun>, origin: Res<Origin>, mut mirror: ResMut<Mirror>, mut images: ResMut<Assets<Image>>, mut skins: ResMut<Assets<Skin<Pavement>>>, mut last: Local<(Pool, usize)>, mut kept: Local<Option<DVec3>>, mut commands: Commands,
    main: Query<(&Camera, &Transform, &Projection, &Exposure, Option<&EnvironmentMapLight>), (With<MainCamera>, Without<Below>)>, mut below: Query<(Entity, &mut Camera, &mut Transform, &mut Projection, &mut Exposure, Has<EnvironmentMapLight>), With<Below>>,
    mut lamp: Query<(&mut Transform, &mut DirectionalLight), (With<BelowSun>, Without<Below>, Without<MainCamera>)>) {
    let (Ok((camera, from, lens, exposure, sky)), Ok((id, mut twin, mut to, mut glass, mut exposed, has_sky)), Ok((mut turn, mut light))) = (main.single(), below.single_mut(), lamp.single_mut()) else { return };
    let share = match settings.mirrors { Quality::Low => 0.0, Quality::Medium => 0.34, Quality::High => 0.5, Quality::Ultra => 0.75 }; let wet = weather.standing();
    let (lat, lon, _) = geo::from_map(eye.pos); let near = (flight.lat, flight.lon); let close = geo::distance_bearing((lat, lon), near).0 < 800.0; let at = if close { near } else { (lat, lon) };
    /* Dry ground blurs so much that a smaller picture does, and on Medium it goes without. */ let share = if wet > 0.03 { share } else if settings.mirrors == Quality::Medium { 0.0 } else { share * 0.6 }; let ground = (share > 0.0).then(|| height(at, geo::from_map(eye.pos).2, &land)).flatten(); twin.is_active = ground.is_some();
    let mut pool = Pool { rain: (weather.rain * 1.4).min(1.0), wet, ..default() };
    if let (Some(h), Some(size)) = (ground, camera.physical_target_size()) {
        // Rolling over uneven ground must not make every reflection creep.
        let foot = geo::to_map(at.0, at.1, h); let foot = match *kept { Some(k) if (k - foot).dot(geo::up_at(foot)).abs() < 0.04 && k.distance(foot) < 300.0 => k, _ => { *kept = Some(foot); foot } };
        let up = geo::up_at(foot).as_vec3(); let foot = origin.render(foot); pool.plane = up.extend(-up.dot(foot)); pool.on = 1.0;
        let flip = Mat4::from_translation(foot) * Mat4::from_mat3(Mat3::from_cols(Vec3::X - 2.0 * up.x * up, Vec3::Y - 2.0 * up.y * up, Vec3::Z - 2.0 * up.z * up)) * Mat4::from_translation(-foot);
        *to = Transform::from_matrix(flip * from.to_matrix()); if let (Projection::Perspective(l), Projection::Perspective(g)) = (lens, &mut *glass) { g.fov = l.fov; /* A soft gleam holds nothing that stands far off, and all that is left out need not be drawn twice. */ g.far = if wet > 0.03 { 4_000.0 } else { 900.0 } }
        exposed.ev100 = exposure.ev100; if !has_sky && let Some(s) = sky { commands.entity(id).insert(s.clone()); }
        // The light that arrives here, with the colour the air has left it.
        let red = (1.0 - sun.height / 25.0).clamp(0.0, 1.0).powi(2); turn.look_to(-sun.dir, Vec3::Y); light.illuminance = sun.lux; light.color = Color::linear_rgb(1.0, 1.0 - 0.35 * red, 1.0 - 0.72 * red);
        let size = (size.as_vec2() * share).as_uvec2().max(UVec2::splat(16)); if size != mirror.size { mirror.size = size; let _ = images.insert(mirror.picture.id(), picture(size)); }
    } else { *kept = None }
    let count = skins.len(); if last.1 == count && last.0 == pool { return } *last = (pool, count);
    let all: Vec<_> = skins.ids().collect(); for id in all { if let Some(mut s) = skins.get_mut(id) { s.extension.pool = pool } }
}
