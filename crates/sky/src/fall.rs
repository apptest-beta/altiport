//! What falls from the clouds, and lightning.
use bevy::{
    core_pipeline::{Core3d, Core3dSystems, prepass::ViewPrepassTextures}, math::DVec3, prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems, diagnostic::RecordDiagnostics,
        extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin},
        render_resource::{binding_types::{texture_depth_2d, uniform_buffer}, *}, renderer::{RenderContext, RenderDevice, ViewQuery}, view::ViewTarget,
    },
};
use common::{Air, Cloud, Eye, Flash, Flight, MainCamera, Paused, Stage, Strike, Sun, Weather};

/// Mirrors `Fall` in the shader.
#[derive(Component, ShaderType, ExtractComponent, Clone, Copy, Default, Debug)]
#[extract_app(RenderApp)]
pub struct Fall { right: Vec4, up: Vec4, forward: Vec4, aft: Vec4, shift: Vec3, side: f32, speed: Vec3, amount: f32, snow: f32, clear: f32, day: f32, time: f32, high: f32 }
const DROPS: f32 = 24_000.0;

pub struct FallPlugin;
impl Plugin for FallPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ExtractComponentPlugin::<Fall>::default(), UniformComponentPlugin::<Fall>::default()));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        // The smoothing over time is in the first of the two sets, everything that belongs to the lens in the second.
        render.add_systems(RenderStartup, make_pipeline).add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups)).add_systems(Core3d, draw.after(Core3dSystems::EarlyPostProcess).before(Core3dSystems::PostProcess));
    }
}
#[derive(Resource)] struct Pipeline { layout: BindGroupLayoutDescriptor, id: CachedRenderPipelineId }
#[derive(Component)] struct Group(BindGroup);
fn make_pipeline(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new("fall", &BindGroupLayoutEntries::sequential(ShaderStages::VERTEX_FRAGMENT, (uniform_buffer::<Fall>(true), texture_depth_2d()))); let shader = assets.load("shaders/sky/fall.wesl");
    let blend = BlendState { color: BlendComponent { src_factor: BlendFactor::SrcAlpha, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add }, alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add } };
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor { label: Some("fall".into()), layout: vec![layout.clone()], vertex: VertexState { shader: shader.clone(), entry_point: Some("vertex".into()), ..default() },
        fragment: Some(FragmentState { shader, entry_point: Some("fragment".into()), targets: vec![Some(ColorTargetState { format: TextureFormat::Rgba16Float, blend: Some(blend), write_mask: ColorWrites::ALL })], ..default() }), ..default() });
    commands.insert_resource(Pipeline { layout, id });
}
fn prepare(mut commands: Commands, device: Res<RenderDevice>, cache: Res<PipelineCache>, pipeline: Option<Res<Pipeline>>, uniforms: Res<ComponentUniforms<Fall>>, views: Query<(Entity, &ViewPrepassTextures), With<Fall>>) {
    let (Some(p), Some(uniform)) = (pipeline, uniforms.uniforms().binding()) else { return };
    for (id, prepass) in &views { let Some(depth) = prepass.depth_only_view() else { continue }; commands.entity(id).insert(Group(device.create_bind_group("fall", &cache.get_bind_group_layout(&p.layout), &BindGroupEntries::sequential((uniform.clone(), depth))))); }
}
fn draw(view: ViewQuery<(&ViewTarget, &Fall, &DynamicUniformIndex<Fall>, &Group)>, pipeline: Option<Res<Pipeline>>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let (target, fall, at, group) = view.into_inner(); let Some(pipeline) = pipeline.and_then(|p| cache.get_render_pipeline(p.id)) else { return };
    let drops = (DROPS * fall.amount) as u32; if drops == 0 || target.main_texture_format() != TextureFormat::Rgba16Float { return }
    let recorder = ctx.diagnostic_recorder(); let recorder = recorder.as_deref();
    let to = Some(RenderPassColorAttachment { view: target.main_texture_view(), depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Load, store: StoreOp::Store } });
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor { label: Some("fall"), color_attachments: &[to], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
    let span = recorder.pass_span(&mut pass, "fall");
    pass.set_pipeline(pipeline); pass.set_bind_group(0, &group.0, &[at.index()]); pass.draw(0..drops * 6, 0..1);
    span.end(&mut pass);
}

/// Numbers that look thrown by dice but are the same every time.
fn dice(n: &mut u32) -> f32 { *n ^= *n << 13; *n ^= *n >> 17; *n ^= *n << 5; (*n >> 8) as f32 / 16_777_216.0 }
/// How much falls at a height: nothing above the clouds it comes from.
pub fn share(w: &Weather, alt: f64) -> f32 {
    let top = w.layers.iter().filter(|l| l.kind != Cloud::Cirrus).map(|l| if l.kind == Cloud::Storm { l.base_m + 1_500.0 } else { l.top_m }).fold(f32::NAN, f32::min); if top.is_nan() { return 1.0 }
    (1.0 - (alt as f32 - top + 300.0) / 300.0).clamp(0.0, 1.0)
}
#[derive(Default)] pub struct Past { eye: DVec3, speed: DVec3, shift: DVec3, time: f32 }
#[allow(clippy::too_many_arguments)]
pub fn fall(mut commands: Commands, time: Res<Time>, paused: Res<Paused>, stage: Res<State<Stage>>, eye: Res<Eye>, air: Res<Air>, flight: Res<Flight>, sun: Res<Sun>, mut past: Local<Past>, camera: Query<(Entity, &Camera), With<MainCamera>>) {
    let Ok((id, camera)) = camera.single() else { return }; let Some(size) = camera.physical_target_size() else { return };
    let dt = if paused.0 { 0.0 } else { time.delta_secs_f64().min(0.1) }; past.time = (past.time + dt as f32) % 3600.0;
    // The camera's own way through the air; when it jumps it has none.
    if dt > 1e-4 { let v = (eye.pos - past.eye) / dt; if !eye.cut && v.length() < 400.0 { let k = 1.0 - (-dt * 8.0).exp(); past.speed = past.speed.lerp(v, k) } } past.eye = eye.pos;
    let snow = air.snowfall > air.rain; let amount = if *stage.get() == Stage::Flying { (air.rain.max(air.snowfall) as f32).sqrt() } else { 0.0 };
    let down = air.wind + DVec3::NEG_Y * if snow { 1.3 } else { 7.5 }; past.shift += down * dt; let side = if snow { 22.0 } else { 26.0 };
    let (tan, aspect, rot) = ((eye.fov.to_radians() / 2.0).tan(), size.x as f32 / size.y.max(1) as f32, eye.rot.as_quat()); let aft = (flight.rot * DVec3::Z).as_vec3();
    commands.entity(id).insert(Fall {
        right: (rot * Vec3::X).extend(tan * aspect), up: (rot * Vec3::Y).extend(tan), forward: (rot * Vec3::NEG_Z).extend(NEAR), aft: aft.extend(if eye.inside { 9.0 } else { 0.0 }),
        shift: ((past.shift - eye.pos) / side).rem_euclid(DVec3::ONE).as_vec3(), side: side as f32, speed: (down - past.speed).as_vec3(), amount: if amount > 0.01 { amount.min(1.0) } else { 0.0 },
        snow: snow as u8 as f32, clear: if eye.inside { 1.9 } else { 1.2 }, day: 1.0 - sun.night, time: past.time, high: size.y as f32,
    });
}
/// The engine's nearest depth, the same that the clouds use.
const NEAR: f32 = 0.05;

#[derive(Default)] pub struct Storm { next: f32, left: f32, bright: f32, dice: u32 }
/// Lightning somewhere in the clouds: a light that flickers for a quarter of a second, and a strike that will be heard later.
pub fn lightning(time: Res<Time>, paused: Res<Paused>, stage: Res<State<Stage>>, weather: Res<Weather>, mut storm: Local<Storm>, mut flash: ResMut<Flash>, mut strikes: MessageWriter<Strike>) {
    let s = &mut *storm; if s.dice == 0 { s.dice = 0x2545_F491; s.next = 3.0 }
    if weather.lightning <= 0.0 || paused.0 || *stage.get() != Stage::Flying { if flash.0 != 0.0 { flash.0 = 0.0 } return }
    let dt = time.delta_secs(); s.next -= dt * weather.lightning; s.left -= dt;
    if s.next < 0.0 { s.next = 3.0 + 11.0 * dice(&mut s.dice); let away = 600.0 + 9_000.0 * dice(&mut s.dice).powf(1.5); s.bright = (2_500.0 / away).clamp(0.25, 1.0); s.left = 0.28; strikes.write(Strike(away)); }
    // Two or three strokes follow each other down the same channel.
    let new = if s.left > 0.0 { let t = 0.28 - s.left; s.bright * [0.0, 0.10, 0.19].iter().map(|b| if t >= *b { (-(t - b) / 0.03).exp() } else { 0.0 }).fold(0.0, f32::max) } else { 0.0 };
    if flash.0 != new { flash.0 = new }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn it_rains_below_the_clouds_only() { let w = Weather::presets().remove(5); assert_eq!((share(&w, 1000.0), share(&w, 5000.0)), (1.0, 0.0)); let storm = Weather::presets().remove(6); assert_eq!((share(&storm, 800.0), share(&storm, 8000.0)), (1.0, 0.0)) }
}
