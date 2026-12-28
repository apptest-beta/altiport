//! Sun, air, weather and every camera effect. See docs/PLAN.md.
mod air;
mod clouds;
mod fall;
mod grade;
mod polish;
mod shade;
mod stars;
mod sun;
use bevy::{
    camera::Exposure, core_pipeline::tonemapping::Tonemapping, light::{DirectionalLightShadowMap, Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfigBuilder, SunDisk, atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm}}, math::DVec3, pbr::AtmosphereSettings, post_process::bloom::Bloom, prelude::*, render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection},
};
use common::{Clock, Eye, Frame, Loading, MainCamera, Origin, Quality, Settings, Stage, Sun, Weather};

pub struct SkyPlugin;
impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((clouds::CloudPlugin, stars::StarPlugin, fall::FallPlugin, grade::GradePlugin)).insert_resource(sun::Shine::default()).init_resource::<clouds::Jump>().add_observer(clouds::jump).init_resource::<shade::Overhead>().insert_resource(GlobalAmbientLight::NONE)
            // The air is drawn over this colour. Space is black; the engine's grey would shine through the night sky as brown.
            .insert_resource(ClearColor(Color::BLACK)).add_systems(Startup, make).add_systems(Update, (clear_view, dress_camera, polish::finish, polish::soften, haze, light, grade::develop, fall::lightning, clouds::describe, stars::describe, shade::shade, air::blow, fall::fall).chain().in_set(Frame::View))
            .add_systems(Update, (|mut l: ResMut<Loading>| l.report("sky", 1.0, "Weather")).in_set(Frame::View).run_if(in_state(Stage::Loading)));
    }
}
#[derive(Component)] struct SunLight;
/// Lights the hour between the last of the sun and the moon or the stars. Once the sun is out of it, `SunLight` takes this one's place and casts its shadows.
#[derive(Component)] struct DuskLight;
const MOONLIGHT: Color = Color::linear_rgb(0.78, 0.87, 1.0);

fn make(mut commands: Commands, mut media: ResMut<Assets<ScatteringMedium>>) {
    commands.spawn(Atmosphere::earth(media.add(air_with(clouds::haze(&Weather::default())))));
    commands.spawn((SunLight, DirectionalLight { shadow_maps_enabled: true, ..default() }, SunDisk::EARTH, Transform::default()));
    commands.spawn((DuskLight, DirectionalLight { shadow_maps_enabled: false, illuminance: 0.0, color: MOONLIGHT, ..default() }, SunDisk { intensity: 0.0, ..SunDisk::EARTH }, Transform::default(), Visibility::Hidden));
}
/// The Earth's air with haze in its lowest kilometres: `haze` is the light lost per metre at sea level.
fn air_with(haze: f32) -> ScatteringMedium {
    // Heights are shares of the 100 km that the engine counts as air. (Its own example divides by 60, which lifts haze and blue two thirds too high.)
    ScatteringMedium::new(256, 256, [
        ScatteringTerm { absorption: Vec3::ZERO, scattering: Vec3::new(5.802e-6, 13.558e-6, 33.1e-6), falloff: Falloff::Exponential { scale: 8.0 / 100.0 }, phase: PhaseFunction::Rayleigh },
        // Droplets and dust scatter nine tenths of what they stop, mostly forwards.
        ScatteringTerm { absorption: Vec3::splat(haze * 0.1), scattering: Vec3::splat(haze * 0.9), falloff: Falloff::Exponential { scale: 1.2 / 100.0 }, phase: PhaseFunction::Mie { asymmetry: 0.76 } },
        ScatteringTerm { absorption: Vec3::new(0.65e-6, 1.881e-6, 0.085e-6), scattering: Vec3::ZERO, falloff: Falloff::Tent { center: 0.75, width: 0.3 }, phase: PhaseFunction::Isotropic },
    ])
}
/// The engine finds how clear the air is as one stored number divided by another. In thick haze both are nearly nothing, each colour giving out at another height,
/// and a coloured stripe lies along the horizon. Here the air on the way is added up instead.
fn clear_view(server: Res<AssetServer>, mut shaders: ResMut<Assets<Shader>>, mut sky: Local<Option<Handle<Shader>>>, mut done: Local<bool>) {
    if *done { return }
    let sky = sky.get_or_insert_with(|| server.load("embedded://bevy_pbr/atmosphere/render_sky.wesl")); let Some(s) = shaders.get(&*sky) else { return }; *done = true;
    match amended(s.source.as_str()) { Some(new) => if let Some(mut s) = shaders.get_mut(&*sky) { s.source = bevy::shader::Source::Wesl(new.into()) }, None => warn!("the engine's sky has changed: haze keeps its stripe") }
}
fn amended(old: &str) -> Option<String> {
    let (call, list) = ("transmittance = sample_transmittance_lut_segment(r, mu, t);", "sample_sun_radiance, ndc_to_camera_dist,"); if old.matches(call).count() != 1 || old.matches(list).count() != 1 { return None }
    Some(old.replace(call, "transmittance = way_through(r, mu, t);").replace(list, "sample_sun_radiance, ndc_to_camera_dist, sample_density_lut,") + "
fn way_through(r: f32, mu: f32, t: f32) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0; i < 8; i++) { let s = t * (f32(i) + 0.5) / 8.0; let at = r + mu * s + (1.0 - mu * mu) * s * s / (2.0 * r); sum += sample_density_lut(at, 0.0) + sample_density_lut(at, 1.0); }
    return exp(-sum * t / 8.0);
}
")
}
/// Follows the weather's visibility. The engine's tables for the air are rebuilt on every change, so small ones wait.
fn haze(weather: Res<Weather>, mut last: Local<f32>, planet: Query<&Atmosphere>, mut media: ResMut<Assets<ScatteringMedium>>) {
    let now = clouds::haze(&weather); if (now / last.max(1e-9) - 1.0).abs() < 0.03 { return }
    let Ok(a) = planet.single() else { return }; if media.insert(a.medium.id(), air_with(now)).is_ok() { *last = now }
}
/// A lens spreads a few hundredths of its light; the engine's usual 15 % lies over snow like a veil. `grade` turns it up after dark.
const GLOW: Bloom = Bloom { intensity: 0.04, ..Bloom::NATURAL };
/// The tone curve is flat on purpose and expects a print to be made from it.
fn print() -> ColorGrading {
    // The engine's own contrast turns on half brightness and cuts every shadow off at black. A power curve that leaves middle grey alone only deepens them.
    const STEEP: f32 = 1.14; const GREY: f32 = 0.18;
    let part = ColorGradingSection { gamma: 1.0 / STEEP, gain: GREY.powf((1.0 - STEEP) / STEEP), ..default() };
    ColorGrading { global: ColorGradingGlobal { post_saturation: 1.12, ..default() }, shadows: part, midtones: part, highlights: part }
}
fn dress_camera(camera: Query<Entity, Added<MainCamera>>, mut commands: Commands) {
    for c in &camera {
        commands.entity(c).insert((AtmosphereSettings { aerial_view_lut_max_distance: 120_000.0, ..default() }, AtmosphereEnvironmentMapLight::default(), Exposure::default(), Tonemapping::AgX, GLOW, print(), grade::Grade::default()));
    }
}
/// Turns the light to the sun or the moon, sets the exposure to suit, and keeps the Earth's centre under the map while the zero point moves.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn light(origin: Res<Origin>, clock: Res<Clock>, eye: Res<Eye>, settings: Res<Settings>, mut sun: ResMut<Sun>, mut bright: ResMut<sun::Shine>, mut commands: Commands, mut exposure: Query<&mut Exposure, With<MainCamera>>,
    mut planet: Query<(&Atmosphere, &mut GlobalTransform), Without<SunLight>>, mut lamp: Query<(Entity, &mut Transform, &mut DirectionalLight, &mut SunDisk), With<SunLight>>, mut dusk: Query<(&mut Transform, &mut DirectionalLight, &mut Visibility), (With<DuskLight>, Without<SunLight>)>) {
    for (a, mut t) in &mut planet { *t = GlobalTransform::from_translation(origin.render(DVec3::new(0.0, -a.inner_radius as f64, 0.0))) }
    let (now, shine) = sun::shine(&clock, &eye); *sun = now; *bright = shine;
    for mut e in &mut exposure { e.ev100 = now.ev100 }
    for (mut t, mut l, mut seen) in &mut dusk {
        let on = !shine.is_moon && shine.night_lux > 0.0; seen.set_if_neq(if on { Visibility::Visible } else { Visibility::Hidden });
        if on { t.look_to(-shine.night_dir, Vec3::Y); l.illuminance = shine.night_lux }
    }
    for (id, mut t, mut l, mut disk) in &mut lamp {
        t.look_to(-shine.dir, Vec3::Y); l.illuminance = shine.lux; l.color = if shine.is_moon { MOONLIGHT } else { Color::WHITE };
        disk.intensity = if shine.is_moon { 0.0 } else { 1.0 };
        if settings.is_changed() {
            // The aircraft's own shadow falls into the first cascade, where a cell is about two centimetres wide.
            commands.insert_resource(DirectionalLightShadowMap { size: if settings.shadows == Quality::Low { 2048 } else { 4096 } });
            let (cascades, far) = match settings.shadows { Quality::Low => (3, 9_000.0), Quality::Medium => (4, 18_000.0), Quality::High => (4, 30_000.0), Quality::Ultra => (4, 45_000.0) };
            commands.entity(id).insert(CascadeShadowConfigBuilder { num_cascades: cascades, minimum_distance: 0.5, first_cascade_far_bound: 45.0, maximum_distance: far, ..default() }.build());
        }
    }
}
