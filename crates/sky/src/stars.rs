//! The night sky: 9,096 stars of the Yale catalogue and the moon, where they really stand. `assets/shaders/sky/stars.wesl` draws them between the sky and the clouds.
use crate::{clouds, sun};
use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::{Core3d, Core3dSystems, core_3d::main_opaque_pass_3d, prepass::ViewPrepassTextures},
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    math::{DMat3, DVec3},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{binding_types::{sampler, storage_buffer_read_only_sized, texture_2d, texture_depth_2d, uniform_buffer}, *},
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::ViewTarget,
    },
};
use common::{Clock, Eye, MainCamera, Sun, Weather, geo};

/// Mirrors `Night` in the shader.
#[derive(Component, Clone, Copy, Default, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Night { turn: Mat4, right: Vec4, up: Vec4, forward: Vec4, sun: Vec4, moon: Vec4, north: Vec4, air: Vec4, size: Vec2, pad: Vec2 }
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct Face(Handle<Image>);

pub struct StarPlugin;
impl Plugin for StarPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ExtractComponentPlugin::<Night>::default(), UniformComponentPlugin::<Night>::default(), ExtractResourcePlugin::<Face>::default())).add_systems(Startup, read_moon);
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.add_systems(RenderStartup, make).add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups));
    }
    /// In `finish` for the same reason as the clouds.
    fn finish(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(RenderApp) { render.add_systems(Core3d, draw.after(main_opaque_pass_3d).before(clouds::draw).in_set(Core3dSystems::MainPass)); }
    }
}
const FACE: u32 = 256; const FACE_SIZES: u32 = 6;
fn read_moon(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let bytes = std::fs::read(common::sim::root().join("assets/sky/moon.bin")).unwrap_or_default();
    if bytes.len() != (0..FACE_SIZES).map(|i| (FACE >> i).pow(2) as usize).sum::<usize>() { error!("assets/sky/moon.bin is missing; run scripts/make-stars.mjs"); return }
    let mut i = Image::new_uninit(Extent3d { width: FACE, height: FACE, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.mip_level_count = FACE_SIZES; i.data = Some(bytes);
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear, ..default() });
    commands.insert_resource(Face(images.add(i)));
}

/// From the equator and equinox of the year 2000 to those of today: the Earth's axis wobbles by a third of a degree in 27 years.
fn wobble(days: f64) -> DMat3 {
    let tilt = 23.439_f64.to_radians();
    DMat3::from_rotation_x(tilt) * DMat3::from_rotation_z((50.29 / 3600.0 * days / 365.25).to_radians()) * DMat3::from_rotation_x(-tilt)
}
/// From today's equator and equinox (x to the equinox, z to the celestial pole) to the axes of the map.
fn turn(days: f64, lat: f64, lon: f64) -> DMat3 {
    let ((st, ct), (sl, cl)) = (sun::sidereal(days, lon).sin_cos(), lat.to_radians().sin_cos());
    // Rows are east, up and north of someone standing there.
    let local = DMat3::from_cols(DVec3::new(-st, cl * ct, -sl * ct), DVec3::new(ct, cl * st, -sl * st), DVec3::new(0.0, sl, cl));
    let to = |height, bearing| sun::towards(lat, lon, height, bearing);
    DMat3::from_cols(to(0.0, 90.0), to(90.0, 0.0), to(0.0, 0.0)) * local
}
#[allow(clippy::too_many_arguments)]
pub fn describe(mut commands: Commands, time: Res<Time>, clock: Res<Clock>, eye: Res<Eye>, weather: Res<Weather>, sun: Res<Sun>, camera: Query<(Entity, &Camera), With<MainCamera>>) {
    let Ok((id, camera)) = camera.single() else { return }; let Some(size) = camera.physical_target_size() else { return };
    let (lat, lon, alt) = geo::from_map(eye.pos); let days = sun::days(&clock); let (height, bearing, lit) = sun::moon_at(&clock, lat, lon);
    // Stars come out once the sun is a few degrees down.
    let dark = ((-sun.height - 3.0) / 5.0).clamp(0.0, 1.0);
    if dark <= 0.0 && height < -1.0 { commands.entity(id).remove::<Night>(); return }
    let turn = turn(days, lat, lon); let moon = sun::towards(lat, lon, height, bearing);
    let pole = turn * DVec3::new(0.0, -23.439_f64.to_radians().sin(), 23.439_f64.to_radians().cos()); let north = (pole - moon * pole.dot(moon)).normalize();
    let (tan, rot) = ((eye.fov.to_radians() / 2.0).tan(), eye.rot.as_quat()); let picture = 1.0 / (sun.ev100.exp2() * 1.2);
    // By day the moon is as bright as it is. At night the eye would still see the seas on it, where a camera set for the dark sees a white hole.
    let shine = 3000.0 * picture * (0.4 + 0.6 * lit as f32); let shine = shine / (1.0 + shine / 3.0);
    let thin = (-alt as f32 / 8000.0).exp(); let air = Vec3::new(0.055, 0.11, 0.24) * thin + Vec3::splat(clouds::haze(&weather) * 1200.0 * (-alt as f32 / 1200.0).exp());
    commands.entity(id).insert(Night {
        turn: Mat4::from_mat3((turn * wobble(days)).as_mat3()), right: (rot * Vec3::X).extend(tan * size.x as f32 / size.y as f32), up: (rot * Vec3::Y).extend(tan), forward: (rot * Vec3::NEG_Z).extend(0.0),
        sun: sun.dir.extend(time.elapsed_secs_wrapped()), moon: moon.as_vec3().extend(0.2591_f32.to_radians()), north: north.as_vec3().extend(shine),
        // Eyes used to the dark see more than the camera's setting says.
        air: air.extend(picture * 8.0 * dark), size: size.as_vec2(), pad: Vec2::ZERO,
    });
}

#[derive(Resource)] struct Pen { layout: BindGroupLayoutDescriptor, stars: Buffer, count: u32, star: CachedRenderPipelineId, moon: CachedRenderPipelineId }
#[derive(Component)] struct Group(BindGroup);
const LIGHT: TextureFormat = TextureFormat::Rgba16Float;

fn make(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let Some(list) = std::fs::read(common::sim::root().join("assets/sky/stars.f32")).ok().filter(|l| !l.is_empty() && l.len() % 32 == 0) else { error!("assets/sky/stars.f32 is missing; run scripts/make-stars.mjs"); return };
    let layout = BindGroupLayoutDescriptor::new("stars", &BindGroupLayoutEntries::sequential(ShaderStages::VERTEX_FRAGMENT, (uniform_buffer::<Night>(true), storage_buffer_read_only_sized(false, None), texture_2d(TextureSampleType::Float { filterable: true }), sampler(SamplerBindingType::Filtering), texture_depth_2d())));
    let shader = assets.load("shaders/sky/stars.wesl"); let add = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add }; let keep = BlendComponent { src_factor: BlendFactor::Zero, ..add };
    let pipeline = |vertex: &'static str, fragment: &'static str| cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some(vertex.into()), layout: vec![layout.clone()], vertex: VertexState { shader: shader.clone(), entry_point: Some(vertex.into()), ..default() },
        fragment: Some(FragmentState { shader: shader.clone(), entry_point: Some(fragment.into()), targets: vec![Some(ColorTargetState { format: LIGHT, blend: Some(BlendState { color: add, alpha: keep }), write_mask: ColorWrites::ALL })], ..default() }), ..default()
    });
    let (star, moon) = (pipeline("star", "star_light"), pipeline("moon", "moon_light"));
    let stars = device.create_buffer_with_data(&BufferInitDescriptor { label: Some("stars"), contents: &list, usage: BufferUsages::STORAGE });
    commands.insert_resource(Pen { layout, stars, count: (list.len() / 32) as u32, star, moon });
}
fn prepare(mut commands: Commands, device: Res<RenderDevice>, cache: Res<PipelineCache>, pen: Option<Res<Pen>>, face: Option<Res<Face>>, images: Res<RenderAssets<GpuImage>>, uniforms: Res<ComponentUniforms<Night>>, views: Query<(Entity, &ViewPrepassTextures), With<Night>>) {
    let (Some(pen), Some(face), Some(uniform)) = (pen, face.and_then(|f| images.get(&f.0)), uniforms.uniforms().binding()) else { return };
    for (id, prepass) in &views {
        let Some(depth) = prepass.depth_only_view() else { continue };
        commands.entity(id).insert(Group(device.create_bind_group("stars", &cache.get_bind_group_layout(&pen.layout), &BindGroupEntries::sequential((uniform.clone(), pen.stars.as_entire_binding(), &face.texture_view, &face.sampler, depth)))));
    }
}
fn draw(view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<Night>, &Night, &Group)>, pen: Option<Res<Pen>>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let (target, at, night, group) = view.into_inner(); let Some(pen) = pen else { return };
    let (Some(star), Some(moon)) = (cache.get_render_pipeline(pen.star), cache.get_render_pipeline(pen.moon)) else { return };
    if target.main_texture_format() != LIGHT { return }
    let recorder = ctx.diagnostic_recorder(); let recorder = recorder.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor { label: Some("stars"), color_attachments: &[Some(target.get_color_attachment())], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
    let span = recorder.pass_span(&mut pass, "stars");
    pass.set_bind_group(0, &group.0, &[at.index()]);
    if night.air.w > 0.0 { pass.set_pipeline(star); pass.draw(0..6, 0..pen.count) }
    pass.set_pipeline(moon); pass.draw(0..6, 0..1);
    span.end(&mut pass);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Two separate roads from the sky to the map have to meet.
    #[test] fn stars_turn_with_the_sun() {
        let tilt = 23.439_f64.to_radians();
        for (days, lat, lon) in [(9855.3, 45.7, 6.5), (9700.8, 46.2, 7.1), (9611.0, 45.1, 5.9)] { for l in 0..12 {
            let l = (l as f64 * 30.0).to_radians(); let star = DVec3::new(l.cos(), l.sin() * tilt.cos(), l.sin() * tilt.sin());
            let (height, bearing) = sun::seen(days, l, 0.0, lat, lon); let want = sun::towards(lat, lon, height, bearing);
            assert!((turn(days, lat, lon) * star).distance(want) < 2e-4, "{days} {lat} {l}");
        } }
    }
    #[test] fn the_pole_star_stands_still() {
        let (ra, dec) = (37.95_f64.to_radians(), 89.264_f64.to_radians()); let polaris = DVec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin());
        for hour in 0..24 { let days = 9855.0 + hour as f64 / 24.0; let d = turn(days, 45.7, 6.5) * wobble(days) * polaris; let height = d.dot(sun::towards(45.7, 6.5, 90.0, 0.0)).asin().to_degrees(); assert!((height - 45.7).abs() < 0.75, "{height}") }
    }
}
