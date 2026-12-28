//! Beams that show in the air: haze, rain and snow scatter the light of floodlights and landing lights. Each is a cone drawn round its lamp; `ray.wesl` adds up the light inside it.
use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, mesh::{Indices, MeshTag, MeshVertexBufferLayoutRef, PrimitiveTopology}, pbr::{MaterialPipeline, MaterialPipelineKey, MaterialPlugin}, prelude::*, render::render_resource::{AsBindGroup, CompareFunction, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError}, shader::ShaderRef};
use common::{Frame, Sun, Weather};

/// `thick` is the share of light that a metre of air scatters.
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Air { colour: Vec3, thick: f32 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Ray { #[uniform(0)] air: Air }
impl Material for Ray {
    fn fragment_shader() -> ShaderRef { "shaders/scenery/ray.wesl".into() } fn alpha_mode(&self) -> AlphaMode { AlphaMode::Add } fn enable_prepass() -> bool { false } fn enable_shadows() -> bool { false }
    /// Only the far side of the cone is drawn, whatever stands before it: the camera may be inside, and the shader itself stops at the first solid thing.
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.primitive.cull_mode = Some(Face::Front); if let Some(z) = &mut d.depth_stencil { z.depth_compare = Some(CompareFunction::Always); z.depth_write_enabled = Some(false) } Ok(())
    }
}
#[derive(Component)] pub struct Beam;
#[derive(Resource)] struct Kit { cone: Handle<Mesh>, paint: Handle<Ray> }
pub struct RayPlugin;
impl Plugin for RayPlugin { fn build(&self, app: &mut App) { app.add_plugins(MaterialPlugin::<Ray>::default()).add_systems(Startup, make).add_systems(Update, (fit, burn).chain().after(crate::parked::flood).in_set(Frame::View)); } }

const SIDES: u32 = 28;
/// The tip at the lamp, one metre long and one metre round at its end, closed, and a little too wide so that its flat sides lie outside.
fn cone() -> Mesh {
    let wide = 1.0 / (std::f32::consts::PI / SIDES as f32).cos(); let mut at = vec![[0.0, 0.0, 0.0], [0.0, 0.0, -1.0]]; let mut tri = vec![];
    for k in 0..SIDES { let a = k as f32 / SIDES as f32 * std::f32::consts::TAU; at.push([a.cos() * wide, a.sin() * wide, -1.0]); let (p, q) = (2 + k, 2 + (k + 1) % SIDES); tri.extend([0, p, q, 1, q, p]) }
    let n = at.len(); Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n]).with_inserted_indices(Indices::U32(tri))
}
fn make(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<Ray>>) { commands.insert_resource(Kit { cone: meshes.add(cone()), paint: paints.add(Ray { air: default() }) }) }
fn fit(kit: Res<Kit>, new: Query<Entity, Added<SpotLight>>, mut commands: Commands) { for e in &new { commands.spawn((Beam, ChildOf(e), Mesh3d(kit.cone.clone()), MeshMaterial3d(kit.paint.clone()), MeshTag::new(0u32), NotShadowCaster, Transform::default(), Visibility::Hidden)); } }
/// The light lost to haze and drops on a metre of the way. A camera that is set for the night shows more of it than eyes in clear air do.
pub fn thickness(w: &Weather) -> f32 { (3.0 / (w.visibility_km.max(0.3) * 1000.0)).max(1.6e-4) + 7.0e-4 * w.rain + 1.4e-3 * w.snowfall + 1.5e-4 * w.puddles }
fn burn(kit: Res<Kit>, weather: Res<Weather>, sun: Res<Sun>, mut paints: ResMut<Assets<Ray>>, lights: Query<&SpotLight>, mut beams: Query<(&ChildOf, &mut MeshTag, &mut Transform, &mut Visibility), With<Beam>>) {
    let thick = thickness(&weather); if paints.get(&kit.paint).is_some_and(|p| (p.air.thick / thick - 1.0).abs() > 0.02) && let Some(mut p) = paints.get_mut(&kit.paint) { p.air = Air { colour: Vec3::new(1.0, 0.90, 0.74), thick } }
    // What a white sheet of paper gives back at this exposure; a lamp that is weak beside it leaves no beam.
    let white = sun.ev100.exp2();
    for (of, mut tag, mut at, mut seen) in &mut beams {
        let Ok(l) = lights.get(of.parent()) else { continue }; let candela = l.intensity / (4.0 * std::f32::consts::PI); let on = candela > 1_000.0 && candela > white * 12.0;
        seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden }); if !on { continue }
        let long = if l.range > 300.0 { 160.0 } else { 34.0 }; let round = long * l.outer_angle.min(1.25).tan(); let size = Vec3::new(round, round, long); if at.scale != size { at.scale = size }
        let bits = candela.to_bits(); if tag.value != bits { tag.value = bits }
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn wet_air_shows_more_of_a_beam() { let p = Weather::presets(); assert!(thickness(&p[6]) > 3.0 * thickness(&p[0]) && thickness(&p[5]) > thickness(&p[6])) }
}
