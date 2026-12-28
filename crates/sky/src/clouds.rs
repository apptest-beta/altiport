//! Volumetric clouds. This side works out what the sky should hold and hands it to `assets/shaders/sky/clouds.wesl`, which draws them.
use crate::{shade::{Field, Overhead}, sun::Shine};
use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::{Core3d, Core3dSystems, FullscreenShader, core_3d::{main_opaque_pass_3d, main_transparent_pass_3d}, prepass::ViewPrepassTextures},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{AtmosphereSettings, resources::AtmosphereTextures},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{binding_types::{sampler, texture_2d, texture_3d, texture_depth_2d, uniform_buffer}, *},
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::ViewTarget,
    },
};
use common::{Cloud, Eye, MainCamera, Quality, Settings, Sun, Weather};

#[derive(Clone, Copy, Default, ShaderType)] pub struct Layer { pub base: f32, pub top: f32, pub from_value: f32, pub density: f32, pub kind: f32, pub a: f32, pub b: f32, pub c: f32 }
/// Mirrors `Clouds` in the shader.
#[derive(Component, Clone, Copy, Default, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct CloudView {
    right: Vec4, up: Vec4, forward: Vec4, eye: Vec4, old_right: Vec4, old_up: Vec4, old_forward: Vec4, old_eye: Vec4,
    sun_dir: Vec4, sun: Vec4, sky: Vec4, ground: Vec4, layers: [Layer; 4], drift: Vec2, size: Vec2,
    count: u32, frame: u32, steps: u32, fresh: u32, exposure: f32, near: f32, haze_far: f32, haze: f32,
}
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct CloudNoise { weather: Handle<Image>, shape: Handle<Image>, detail: Handle<Image>, dither: Handle<Image> }
/// For each channel of the weather picture, the values that 0, 1, 2 … 100 percent of it lie above, so that "40 % cover" really covers 40 %.
#[derive(Resource)] pub struct Shares { pub values: [[f32; 101]; 4], pub field: Field }

pub struct CloudPlugin;
impl Plugin for CloudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ExtractComponentPlugin::<CloudView>::default(), UniformComponentPlugin::<CloudView>::default(), ExtractResourcePlugin::<CloudNoise>::default())).add_systems(Startup, read_noise);
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.add_systems(RenderStartup, make_pipelines)
            .add_systems(Render, (prepare_textures.in_set(RenderSystems::PrepareResources), prepare_groups.in_set(RenderSystems::PrepareBindGroups)));
    }
    /// The engine's own sky is a private system that is added in its `finish`. Added after it, with the same place in the order, this runs after it.
    fn finish(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(RenderApp) { render.add_systems(Core3d, draw.after(main_opaque_pass_3d).before(main_transparent_pass_3d).in_set(Core3dSystems::MainPass)); }
    }
}

fn read_noise(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let dir = common::sim::root().join("assets/sky");
    let block = |name: &str, x: u32, y: u32, z: u32| std::fs::read(dir.join(name)).ok().filter(|b| b.len() == (x * y * z) as usize).map(|b| solid(b, x, y, z, TextureFormat::R8Unorm));
    let weather = image::open(dir.join("local_weather.png")).ok().map(|i| i.into_rgba8());
    let (Some(shape), Some(detail), Some(dither), Some(weather)) = (block("shape.bin", 128, 128, 128), block("shape_detail.bin", 32, 32, 32), block("stbn.bin", 128, 128, 64), weather) else { error!("assets/sky is incomplete; the sky stays clear"); return };
    let (w, h) = weather.dimensions();
    commands.insert_resource(Shares { values: shares(&weather), field: Field { side: w as usize, rgba: weather.as_raw().clone().into() } });
    let mut flat = Image::new(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, weather.into_raw(), TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD); flat.sampler = ImageSampler::Default;
    commands.insert_resource(CloudNoise { weather: images.add(flat), shape: images.add(shape), detail: images.add(detail), dither: images.add(dither) });
}
fn solid(b: Vec<u8>, x: u32, y: u32, z: u32, format: TextureFormat) -> Image {
    let mut i = Image::new(Extent3d { width: x, height: y, depth_or_array_layers: z }, TextureDimension::D3, b, format, RenderAssetUsages::RENDER_WORLD);
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, address_mode_w: ImageAddressMode::Repeat, mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, ..default() }); i
}
fn shares(weather: &[u8]) -> [[f32; 101]; 4] {
    std::array::from_fn(|c| {
        let mut all: Vec<u8> = weather.iter().skip(c).step_by(4).copied().collect(); all.sort_unstable_by(|a, b| b.cmp(a));
        std::array::from_fn(|p| if all.is_empty() { 0.0 } else { all[(p * (all.len() - 1)) / 100] as f32 / 255.0 })
    })
}
fn value_for(shares: &[f32; 101], cover: f32) -> f32 { shares[(cover.clamp(0.0, 1.0) * 100.0) as usize] }

/// How many times longer the sun's way through the air is than straight down.
fn slant(sin_height: f32) -> f32 { let deg = sin_height.clamp(-1.0, 1.0).asin().to_degrees().max(-0.8); 1.0 / (deg.to_radians().sin().max(-0.01) + 0.50572 * (deg + 6.07995).powf(-1.6364)).max(0.012) }
/// Sunlight left after passing through the air above `alt` metres, by colour.
pub fn through_air(alt: f32, sin_height: f32, haze: f32) -> Vec3 {
    // Longer paths near the horizon, but never endless, because the Earth is round (Kasten and Young).
    let deg = sin_height.clamp(-1.0, 1.0).asin().to_degrees(); let path = slant(sin_height);
    let depth = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6) * 8000.0 * (-alt / 8000.0).exp() + Vec3::new(0.65e-6, 1.88e-6, 0.085e-6) * 15_000.0 * (1.0 - (alt / 40_000.0).min(1.0)) + Vec3::splat(haze * 1200.0 * (-alt / 1200.0).exp());
    // From up here the sun sets when it sinks behind the edge of the Earth, not at the level horizon; its disc and the bent rays blur the edge.
    let edge = (EARTH / (EARTH + alt.max(0.0))).acos().to_degrees(); let shadow = 1.0 - ((-deg - edge) / 1.8).clamp(0.0, 1.0);
    (-depth * path).exp() * shadow * shadow
}
const EARTH: f32 = 6_371_000.0;

/// How far the map frame has moved under the clouds since they were last drawn.
#[derive(Resource, Default)] pub struct Jump(Vec2);
pub fn jump(m: On<common::Moved>, mut j: ResMut<Jump>) { j.0 += Vec2::new(m.eye.x as f32, m.eye.z as f32) }
#[derive(Default)] pub struct Memory { old: Option<[Vec4; 4]>, frame: u32, drift: Vec2 }
/// Everything the shader needs to know this frame.
#[allow(clippy::too_many_arguments)]
pub fn describe(mut commands: Commands, time: Res<Time>, flash: Res<common::Flash>, eye: Res<Eye>, weather: Res<Weather>, settings: Res<Settings>, sun: Res<Sun>, shine: Res<Shine>, shares: Option<Res<Shares>>, mut overhead: ResMut<Overhead>, mut memory: Local<Memory>, mut jump: ResMut<Jump>, camera: Query<(Entity, &Camera, &AtmosphereSettings), With<MainCamera>>, over: Res<common::Overlook>) {
    let (Some(shares), Ok((id, camera, air))) = (shares, camera.single()) else { return };
    let Some(size) = camera.physical_target_size() else { return };
    let mut layers: Vec<Layer> = weather.layers.iter().filter(|l| /* Nothing may hide an airfield that is being looked at from above. */ over.0.is_none() && l.cover > 0.01 && l.top_m > l.base_m).map(|l| {
        let (kind, channel, density) = match l.kind { Cloud::Cumulus => (0.0, 3, 0.055), Cloud::Stratus => (1.0, 2, 0.03), Cloud::Storm => (2.0, 3, 0.075), Cloud::Cirrus => (3.0, 0, 0.55) };
        // The soft edge of a cloud lies above the threshold, so it has to start a little earlier to cover the same share.
        Layer { base: l.base_m, top: l.top_m, from_value: value_for(&shares.values[channel], l.cover) - 0.06, density, kind, ..default() }
    }).collect();
    // Mountains rise out of valley fog, so its shade is left out.
    overhead.layers = layers.clone();
    if weather.fog_top_m > 0.0 && over.0.is_none() { layers.push(Layer { base: -50.0, top: weather.fog_top_m, from_value: -0.3, density: 0.028, kind: 1.0, ..default() }) }
    if layers.is_empty() { commands.entity(id).remove::<CloudView>(); memory.old = None; return }
    layers.truncate(4); let count = layers.len() as u32; layers.resize(4, Layer::default());

    let m = &mut *memory; m.frame = m.frame.wrapping_add(1);
    let from = weather.wind_from.to_radians(); m.drift += Vec2::new(from.sin(), -from.cos()) * weather.wind_kt * 0.514 * 1.3 * time.delta_secs();
    m.drift += std::mem::take(&mut jump.0); overhead.drift = m.drift;
    let (tan, aspect, rot) = ((eye.fov.to_radians() / 2.0).tan(), size.x as f32 / size.y as f32, eye.rot.as_quat());
    let now = [(rot * Vec3::X).extend(tan * aspect), (rot * Vec3::Y).extend(tan), (rot * Vec3::NEG_Z).extend(0.0), eye.pos.as_vec3().extend(0.0)];
    let old = m.old.filter(|_| !eye.cut); let haze = haze(&weather); let height = layers[0].base.max(0.0) + 400.0;
    let light = shine.lux * through_air(height, shine.dir.y, haze) * if shine.is_moon { Vec3::new(0.78, 0.87, 1.0) } else { Vec3::ONE };
    // Blue sky from above and what the ground throws back, by how high the sun is.
    let dark = shine.night_lux * shine.night_dir.y * 0.9;
    let day = if shine.is_moon { dark } else { shine.lux * (shine.dir.y.max(0.0) * 0.9 + 0.025 * (sun.height.min(0.0) * 0.75).exp()) + dark }; let grey = weather.layers.iter().map(|l| if l.kind == Cloud::Cirrus { 0.0 } else { l.cover }).fold(0.0, f32::max);
    let sky = Vec3::new(0.030, 0.052, 0.094).lerp(Vec3::splat(0.06), grey * 0.6) * day; let ground = Vec3::new(0.040, 0.043, 0.034) * day;
    // Lightning lights a cloud from within, by day as bright again as the cloud, at night far brighter than anything else.
    let sky = sky + Vec3::new(0.80, 0.86, 1.0) * flash.0 * sun.ev100.exp2() * 0.22;
    let old_view = old.unwrap_or(now);
    commands.entity(id).insert(CloudView {
        right: now[0], up: now[1], forward: now[2], eye: now[3], old_right: old_view[0], old_up: old_view[1], old_forward: old_view[2], old_eye: old_view[3],
        sun_dir: shine.dir.extend(slant(shine.dir.y)), sun: light.extend(height), sky: sky.extend(0.0), ground: ground.extend(0.0), layers: std::array::from_fn(|i| layers[i]), drift: m.drift, size: half(size).as_vec2(),
        count, frame: m.frame, steps: match settings.clouds { Quality::Low => 48, Quality::Medium => 72, Quality::High => 110, Quality::Ultra => 170 }, fresh: old.is_none() as u32,
        exposure: 1.0 / (sun.ev100.exp2() * 1.2), near: 0.05, haze_far: air.aerial_view_lut_max_distance, haze,
    });
    m.old = Some(now);
}
/// Light lost per metre to haze at sea level, from the distance one can see.
pub fn haze(w: &Weather) -> f32 { (3.0 / (w.visibility_km.max(1.0) * 1000.0) - 1.2e-5).max(2e-6) }
fn half(size: UVec2) -> UVec2 { UVec2::new(size.x.div_ceil(2), size.y.div_ceil(2)).max(UVec2::ONE) }

#[derive(Resource)] pub(crate) struct Pipelines { shared: BindGroupLayoutDescriptor, own: BindGroupLayoutDescriptor, tiled: Sampler, clamped: Sampler, march: CachedRenderPipelineId, resolve: CachedRenderPipelineId, blend: CachedRenderPipelineId }
#[derive(Component)] pub(crate) struct CloudTextures { size: UVec2, light: TextureView, far: TextureView, history: [TextureView; 2] }
#[derive(Component)] pub(crate) struct CloudGroups { shared: BindGroup, resolve: BindGroup, blend: BindGroup, write: usize }
const LIGHT: TextureFormat = TextureFormat::Rgba16Float; const DISTANCE: TextureFormat = TextureFormat::Rg32Float;

fn make_pipelines(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let smooth = TextureSampleType::Float { filterable: true }; let exact = TextureSampleType::Float { filterable: false };
    let shared = BindGroupLayoutDescriptor::new("clouds", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (uniform_buffer::<CloudView>(true), texture_2d(smooth), texture_3d(smooth), texture_3d(smooth), texture_3d(smooth), sampler(SamplerBindingType::Filtering), texture_depth_2d(), texture_3d(smooth), sampler(SamplerBindingType::Filtering))));
    let own = BindGroupLayoutDescriptor::new("clouds so far", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_2d(smooth), texture_2d(exact), texture_2d(smooth))));
    let shader = assets.load("shaders/sky/clouds.wesl");
    let make = |name: &'static str, layout: Vec<BindGroupLayoutDescriptor>, targets: Vec<Option<ColorTargetState>>| cache.queue_render_pipeline(RenderPipelineDescriptor { label: Some(format!("clouds {name}").into()), layout, vertex: fullscreen.to_vertex_state(), fragment: Some(FragmentState { shader: shader.clone(), entry_point: Some(name.into()), targets, ..default() }), ..default() });
    let plain = |format| Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL });
    // Cloud light is added, and what is behind shines through by the share in alpha.
    let over = BlendState { color: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::SrcAlpha, operation: BlendOperation::Add }, alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add } };
    let linear = SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() };
    commands.insert_resource(Pipelines {
        march: make("march", vec![shared.clone()], vec![plain(LIGHT), plain(DISTANCE)]), resolve: make("resolve", vec![shared.clone(), own.clone()], vec![plain(LIGHT)]),
        blend: make("blend", vec![shared.clone(), own.clone()], vec![Some(ColorTargetState { format: LIGHT, blend: Some(over), write_mask: ColorWrites::ALL })]),
        tiled: device.create_sampler(&SamplerDescriptor { address_mode_u: AddressMode::Repeat, address_mode_v: AddressMode::Repeat, address_mode_w: AddressMode::Repeat, ..linear.clone() }), clamped: device.create_sampler(&linear), shared, own,
    });
}
fn prepare_textures(mut commands: Commands, device: Res<RenderDevice>, views: Query<(Entity, &CloudView, Option<&CloudTextures>)>) {
    for (id, v, have) in &views {
        let size = v.size.as_uvec2(); if have.is_some_and(|h| h.size == size) { continue }
        let make = |label, format| device.create_texture(&TextureDescriptor { label: Some(label), size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format, usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&TextureViewDescriptor::default());
        commands.entity(id).insert(CloudTextures { size, light: make("cloud light", LIGHT), far: make("cloud distance", DISTANCE), history: [make("cloud history", LIGHT), make("cloud history", LIGHT)] });
    }
}
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn prepare_groups(mut commands: Commands, device: Res<RenderDevice>, cache: Res<PipelineCache>, pipelines: Option<Res<Pipelines>>, noise: Option<Res<CloudNoise>>, images: Res<RenderAssets<GpuImage>>, uniforms: Res<ComponentUniforms<CloudView>>, views: Query<(Entity, &CloudView, &CloudTextures, &ViewPrepassTextures, &AtmosphereTextures)>) {
    let (Some(p), Some(noise), Some(uniform)) = (pipelines, noise, uniforms.uniforms().binding()) else { return };
    let get = |h: &Handle<Image>| images.get(h).map(|i| &i.texture_view);
    let (Some(weather), Some(shape), Some(detail), Some(dither)) = (get(&noise.weather), get(&noise.shape), get(&noise.detail), get(&noise.dither)) else { return };
    for (id, v, t, prepass, air) in &views {
        let Some(depth) = prepass.depth_only_view() else { continue }; let write = (v.frame & 1) as usize;
        let own = |name, light: &TextureView, before: &TextureView| device.create_bind_group(name, &cache.get_bind_group_layout(&p.own), &BindGroupEntries::sequential((light, &t.far, before)));
        commands.entity(id).insert(CloudGroups {
            shared: device.create_bind_group("clouds", &cache.get_bind_group_layout(&p.shared), &BindGroupEntries::sequential((uniform.clone(), weather, shape, detail, dither, &p.tiled, depth, &air.aerial_view_lut.default_view, &p.clamped))),
            resolve: own("clouds resolve", &t.light, &t.history[1 - write]), blend: own("clouds blend", &t.history[write], &t.history[1 - write]), write,
        });
    }
}
/// Asks for the `CloudView` itself: under a clear sky it is taken away while its uniform index and bind groups stay behind, and drawing with
/// those made the graphics driver give up.
pub(crate) fn draw(view: ViewQuery<(&ViewTarget, &CloudView, &DynamicUniformIndex<CloudView>, &CloudTextures, &CloudGroups)>, pipelines: Option<Res<Pipelines>>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let (target, _, at, t, g) = view.into_inner(); let Some(p) = pipelines else { return };
    let (Some(march), Some(resolve), Some(blend)) = (cache.get_render_pipeline(p.march), cache.get_render_pipeline(p.resolve), cache.get_render_pipeline(p.blend)) else { return };
    if target.main_texture_format() != LIGHT { return }
    let recorder = ctx.diagnostic_recorder(); let recorder = recorder.as_deref();
    fn onto(view: &TextureView) -> Option<RenderPassColorAttachment<'_>> { Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations::default() }) }
    let encoder = ctx.command_encoder();
    let far = onto(&t.far);
    for (name, pipeline, attachments, own) in [("cloud_march", march, vec![onto(&t.light), far], None), ("cloud_resolve", resolve, vec![onto(&t.history[g.write])], Some(&g.resolve)), ("cloud_blend", blend, vec![Some(target.get_color_attachment())], Some(&g.blend))] {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor { label: Some(name), color_attachments: &attachments, depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
        let span = recorder.pass_span(&mut pass, name);
        pass.set_pipeline(pipeline); pass.set_bind_group(0, &g.shared, &[at.index()]); if let Some(o) = own { pass.set_bind_group(1, o, &[]) } pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn cover_means_cover() { let picture: Vec<u8> = (0..=255u8).flat_map(|v| [v, 0, 255 - v, 7]).collect(); let s = shares(&picture); assert!((value_for(&s[0], 0.4) - 0.6).abs() < 0.02 && (value_for(&s[2], 1.0)).abs() < 0.01 && value_for(&s[3], 0.5) == 7.0 / 255.0); }
    #[test] fn clouds_fall_into_the_shadow_of_the_earth() {
        let red = |alt, deg: f32| through_air(alt, deg.to_radians().sin(), 1e-5).x;
        // Seen from 3,500 m the horizon lies 1.9 degrees down.
        assert!(red(3500.0, -1.0) > 0.05, "{}", red(3500.0, -1.0)); assert!(red(3500.0, -5.0) < 1e-4, "{}", red(3500.0, -5.0));
        assert!(red(10_000.0, -3.0) > 5.0 * red(3500.0, -3.0));
    }
    #[test] fn low_sun_is_red_and_high_sun_is_white() {
        let (high, low) = (through_air(2000.0, 0.9, 1e-5), through_air(2000.0, 0.03, 1e-5));
        assert!(high.min_element() > 0.7 && low.x > 3.0 * low.z && low.x > 0.15, "{high} {low}");
    }
}
