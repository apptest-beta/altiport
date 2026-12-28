//! The weather as a cut through the mountains from west to east, with its clouds, fog and snow at their real heights.
use crate::{act::{Desk, airfield}, chart::Atlas};
use bevy::{prelude::*, render::render_resource::{AsBindGroup, ShaderType}, shader::ShaderRef};
use common::{Cloud, Weather};

/// Metres from the bottom to the top of the picture.
pub const TOP: f32 = 6_500.0;
const SAMPLES: usize = 128;
/// Degrees of longitude from the airfield to either side.
const REACH: f64 = 0.30;

#[derive(Clone, Copy, ShaderType, PartialEq, Debug)]
pub struct Cut { ground: [Vec4; SAMPLES / 4], /// Kind, base, top, cover.
    layers: [Vec4; 4], /// Snow line, top of the fog, top of the picture, visibility in kilometres.
    air: Vec4, /// Rain, snowfall, lightning.
    falling: Vec4 }
impl Default for Cut { fn default() -> Self { Self { ground: [Vec4::ZERO; SAMPLES / 4], layers: [Vec4::ZERO; 4], air: Vec4::ZERO, falling: Vec4::ZERO } } }
#[derive(AsBindGroup, Asset, TypePath, Clone, Default)] pub struct SectionMaterial { #[uniform(0)] cut: Cut }
impl UiMaterial for SectionMaterial { fn fragment_shader() -> ShaderRef { "shaders/ui/section.wesl".into() } }

pub fn keep(nodes: Query<&MaterialNode<SectionMaterial>>, mut materials: ResMut<Assets<SectionMaterial>>, atlas: Res<Atlas>, weather: Res<Weather>, desk: Res<Desk>) {
    for node in &nodes {
        let (lat, lon) = airfield(&desk.airfield).map_or((45.3967, 6.6347), |(_, a)| (a.lat, a.lon));
        let mut cut = Cut::default();
        for i in 0..SAMPLES { cut.ground[i / 4][i % 4] = atlas.height(lat, lon + REACH * (i as f64 / (SAMPLES - 1) as f64 * 2.0 - 1.0)).unwrap_or(0.0) }
        for (to, l) in cut.layers.iter_mut().zip(&weather.layers) { *to = Vec4::new(match l.kind { Cloud::Cumulus => 1.0, Cloud::Stratus => 2.0, Cloud::Storm => 3.0, Cloud::Cirrus => 4.0 }, l.base_m, l.top_m, l.cover) }
        cut.air = Vec4::new(weather.snow_line_m, weather.fog_top_m, TOP, weather.visibility_km); cut.falling = Vec4::new(weather.rain, weather.snowfall, weather.lightning, 0.0);
        if materials.get(&node.0).is_some_and(|m| m.cut != cut) && let Some(mut m) = materials.get_mut(&node.0) { m.cut = cut }
    }
}
