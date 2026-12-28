//! The last hand on the picture, as a colourist would lay it: cool shade against warm light, a gold evening, a blue night. And how far lamps bleed.
use bevy::{
    core_pipeline::{Core3dSystems, fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin}, tonemapping::tonemapping}, ecs::{schedule::ScheduleConfigs, system::BoxedSystem}, post_process::bloom::Bloom, prelude::*,
    render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType}, shader::ShaderRef,
};
use common::{Eye, MainCamera, Settings, Sun, Weather};

/// Mirrors `Grade` in the shader. Colours are what the shade and the light are multiplied by.
#[derive(Component, ShaderType, ExtractComponent, Clone, Copy, Default, Debug, PartialEq)]
#[extract_app(RenderApp)]
pub struct Grade { shade: Vec3, /// How strongly the middle is steepened, 0 to 1.
    curve: f32, light: Vec3, /// Extra colour for what has little.
    vibrance: f32, /// How much the corners darken.
    corners: f32, night: f32, frame: f32, /// How much of the strong print of a clear day goes on top.
    day: f32, /// 1 for the strong colours of a postcard, 0 for those one would see.
    vivid: f32 }
impl FullscreenMaterial for Grade {
    fn fragment_shader() -> ShaderRef { "shaders/sky/grade.wesl".into() }
    // After the tone curve and before the instruments and menus are drawn on top. Never at the same time as the sharpening: both swap the two pictures the camera works on, and one of them was lost now and then, a pale flash.
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> { system.in_set(Core3dSystems::PostProcess).after(tonemapping).before(bevy::anti_alias::fxaa::fxaa).before(bevy::anti_alias::smaa::smaa).before(bevy::anti_alias::contrast_adaptive_sharpening::cas) }
}
pub struct GradePlugin;
impl Plugin for GradePlugin { fn build(&self, app: &mut App) { app.add_plugins(FullscreenMaterialPlugin::<Grade>::default()); } }

fn ramp(from: f32, to: f32, v: f32) -> f32 { let t = ((v - from) / (to - from)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// The colours for a height of the sun (degrees), its light in lux and how far night has come.
pub fn grade(sun: &Sun) -> Grade {
    // Gold only while the sun itself gets through; under cloud and after sunset the hour is blue.
    let low = ramp(17.0, 5.0, sun.height) * ramp(-3.0, 0.5, sun.height); let gold = low * ramp(100.0, 4_000.0, sun.lux); let dusk = ramp(6.0, -2.0, sun.height) * (1.0 - sun.night) * (1.0 - gold);
    let shade = Vec3::new(0.955, 0.995, 1.055).lerp(Vec3::new(0.93, 0.975, 1.09), gold.max(dusk)).lerp(Vec3::new(0.86, 0.97, 1.16), sun.night);
    let light = Vec3::new(1.018, 1.003, 0.972).lerp(Vec3::new(1.06, 1.005, 0.90), gold).lerp(Vec3::new(1.02, 0.985, 1.01), dusk).lerp(Vec3::new(1.02, 1.0, 0.97), sun.night);
    Grade { shade, light, curve: 0.15 + 0.07 * gold - 0.13 * sun.night, vibrance: 0.16 + 0.08 * gold.max(dusk), corners: 0.09, night: sun.night, day: (1.0 - 0.35 * gold - 0.45 * dusk) * (1.0 - sun.night), ..default() }
}
/// The share of the light a lens spreads. Against the dark, and in wet air, lamps and screens grow a halo; by day it would only be a veil over snow.
pub fn glow(sun: &Sun, weather: &Weather, alt: f64) -> f32 {
    let dusk = ramp(6.0, -4.0, sun.height); let fog = if weather.fog_top_m as f64 > alt { 1.0 } else { ramp(12.0, 1.5, weather.visibility_km) }; let wet = fog.max(0.5 * weather.rain.clamp(0.0, 1.0)).max(0.5 * weather.snowfall.clamp(0.0, 1.0));
    (0.045 + 0.035 * dusk + 0.10 * sun.night) * (1.0 + 0.5 * wet * dusk.max(sun.night))
}
pub fn develop(settings: Res<Settings>, sun: Res<Sun>, weather: Res<Weather>, eye: Res<Eye>, mut frame: Local<u32>, mut camera: Query<(&mut Grade, &mut Bloom), With<MainCamera>>) {
    *frame = (*frame + 1) % 64; let g = Grade { frame: *frame as f32, vivid: settings.vivid as u8 as f32, ..grade(&sun) }; let lens = if settings.glow { glow(&sun, &weather, eye.pos.y) } else { 0.0 };
    for (mut now, mut b) in &mut camera { *now = g; if (b.intensity - lens).abs() > 0.0005 { b.intensity = lens } }
}
#[cfg(test)] mod tests {
    use super::*;
    fn at(height: f32, lux: f32, night: f32) -> Sun { Sun { height, lux, night, ..default() } }
    #[test] fn evening_is_gold_and_night_is_blue() {
        let (noon, evening, grey, dark) = (grade(&at(45.0, 100_000.0, 0.0)), grade(&at(4.0, 9_000.0, 0.0)), grade(&at(4.0, 0.0, 0.0)), grade(&at(-20.0, 0.0, 1.0)));
        let warm = |g: &Grade| g.light.x / g.light.z; assert!(warm(&evening) > warm(&noon) + 0.05 && warm(&grey) < warm(&evening), "{evening:?} {grey:?}");
        assert!(dark.shade.z / dark.shade.x > noon.shade.z / noon.shade.x + 0.1); for g in [noon, evening, grey, dark] { assert!(g.shade.min_element() > 0.8 && g.light.max_element() < 1.1) }
    }
    #[test] fn lamps_bleed_most_in_fog_at_night() {
        let clear = Weather { visibility_km: 80.0, fog_top_m: 0.0, rain: 0.0, snowfall: 0.0, ..default() }; let thick = Weather { visibility_km: 1.0, ..clear.clone() }; let (day, dark) = (at(45.0, 1e5, 0.0), at(-20.0, 0.0, 1.0));
        assert!(glow(&day, &clear, 500.0) < 0.05 && glow(&day, &thick, 500.0) < 0.05); assert!(glow(&dark, &clear, 500.0) > 0.12 && glow(&dark, &thick, 500.0) > glow(&dark, &clear, 500.0) && glow(&dark, &thick, 500.0) < 0.3);
    }
}
