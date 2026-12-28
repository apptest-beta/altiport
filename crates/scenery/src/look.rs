//! The materials behind `assets/shaders/scenery/`, and the pictures they share.
use crate::tree::{self, Painting};
use bevy::{asset::RenderAssetUsages, image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor}, pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin}, prelude::*, render::render_resource::{AsBindGroup, Extent3d, Face, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension}, shader::ShaderRef};
use common::{Air, Sun, Weather};

/// Shared by pavement and houses.
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Look { pub snow_line: f32, pub night: f32, pub wet: f32, pub altitude: f32 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Pavement { #[uniform(100)] pub look: Look, #[texture(101, dimension = "2d_array")] #[sampler(102)] pub stuff: Handle<Image>, #[texture(103, dimension = "2d_array")] pub relief: Handle<Image>, #[uniform(104)] pub pool: Pool, #[texture(105)] #[sampler(106)] pub mirror: Handle<Image>, #[uniform(107)] pub floods: Floods, #[texture(108)] pub lit: Handle<Image> }
/// Where the picture of the light from all of an airport's masts lies on the ground: metres east and south of the airport to its corner, and one over its size. From `near` metres on it stands in for the lamps themselves, of which only the closest burn.
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Floods { pub frame: Vec4, pub near: f32, pub on: f32, pub spare: Vec2 }
/// The level that wet pavement mirrors in: `plane` dot (x, y, z, 1) is the height above it.
#[derive(Clone, Copy, Debug, Default, ShaderType, PartialEq)] pub struct Pool { pub plane: Vec4, pub on: f32, pub rain: f32, pub wet: f32, pub spare: f32 }
/// Models of buildings, aircraft and vehicles: what was painted on them, with the grain, dirt and gloss of the real material.
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Cover { /// 0 for aircraft, 1 for buildings, 2 for vehicles, 3 for clear glass.
    pub kind: f32, pub night: f32, pub wet: f32, /// What a building is made of: 0 as its picture looks, 1 for the painted steel of boarding bridges, 2 for a tower with a steel cab on top.
    pub make: f32, /// How much light from an airport's masts reaches it at night.
    pub lit: f32, pub near: f32, pub spare: Vec2 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Hull { #[uniform(100)] pub cover: Cover, #[texture(101, dimension = "2d_array")] #[sampler(102)] pub stuff: Handle<Image>, #[texture(103, dimension = "2d_array")] pub relief: Handle<Image> }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct House { #[uniform(100)] pub look: Look, #[texture(101, dimension = "2d_array")] #[sampler(102)] pub stuff: Handle<Image>, #[texture(103, dimension = "2d_array")] pub relief: Handle<Image> }
/// Shared by trees near and far: where the models give way to pictures, how far pictures reach, and the wind.
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Grove { pub near: f32, pub reach: f32, pub snow_line: f32, pub wind: f32, pub blow: Vec2, pub spare: Vec2 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Crown { #[uniform(100)] pub look: Grove, #[texture(101)] #[sampler(102)] pub shape: Handle<Image> }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Leaf { #[uniform(100)] pub look: Grove, #[texture(101)] #[sampler(102)] pub shape: Handle<Image> }
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Burning { pub runway: f32, pub always: f32, pub haze: f32, pub spare: f32 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Lamps { #[uniform(0)] pub burning: Burning }

fn file(name: &str) -> ShaderRef { ShaderRef::Path(format!("shaders/scenery/{name}.wesl").into()) }
impl MaterialExtension for Pavement { fn vertex_shader() -> ShaderRef { file("lift") } fn prepass_vertex_shader() -> ShaderRef { file("lift") } fn fragment_shader() -> ShaderRef { file("pavement") } fn enable_shadows() -> bool { false } }
impl MaterialExtension for Hull { fn vertex_shader() -> ShaderRef { file("stand") } fn prepass_vertex_shader() -> ShaderRef { file("stand") } fn fragment_shader() -> ShaderRef { file("hull") } }
impl MaterialExtension for House { fn vertex_shader() -> ShaderRef { file("stand") } fn prepass_vertex_shader() -> ShaderRef { file("stand") } fn fragment_shader() -> ShaderRef { file("house") } }
impl MaterialExtension for Crown { fn vertex_shader() -> ShaderRef { file("crown") } fn prepass_vertex_shader() -> ShaderRef { file("crown") } fn fragment_shader() -> ShaderRef { file("crown") } }
impl MaterialExtension for Leaf { fn vertex_shader() -> ShaderRef { file("leaf") } fn prepass_vertex_shader() -> ShaderRef { file("leaf") } fn fragment_shader() -> ShaderRef { file("leaf") } }
/// Oil and rubber on aprons.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Marks { #[texture(0, dimension = "2d_array")] #[sampler(1)] pub stuff: Handle<Image> }
impl Material for Marks { fn vertex_shader() -> ShaderRef { file("lift") } fn fragment_shader() -> ShaderRef { file("marks") } fn alpha_mode(&self) -> AlphaMode { AlphaMode::Multiply } fn enable_prepass() -> bool { false } fn enable_shadows() -> bool { false } }
impl Material for Lamps { fn vertex_shader() -> ShaderRef { file("lamp") } fn fragment_shader() -> ShaderRef { file("lamp") } fn alpha_mode(&self) -> AlphaMode { AlphaMode::Add } fn enable_prepass() -> bool { false } fn enable_shadows() -> bool { false } }
/// The room at the top of a tower: what is in it and the glass around it.
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Kind { /// 0 for the furniture, 1 for the windows.
    pub kind: f32, pub night: f32, pub low: f32, pub spare: f32 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)] pub struct Room { #[uniform(100)] pub room: Kind }
impl MaterialExtension for Room { fn fragment_shader() -> ShaderRef { file("room") } }
pub type With<E> = ExtendedMaterial<StandardMaterial, E>;

#[derive(Resource)] pub struct Paints { pub stuff: Handle<Image>, pub relief: Handle<Image>, pub house: Handle<With<House>>, /// All trees' pictures, and the second half of the trees, which ends sooner.
    pub crowns: [Handle<With<Crown>>; 2], pub leaf: Handle<With<Leaf>>, pub lamps: Handle<Lamps>, pub marks: Handle<Marks>, /// Painted metal and cloth, coloured by the mesh.
    pub plain: Handle<StandardMaterial>, /// Boards with lamps behind them.
    pub signs: Handle<StandardMaterial>, pub models: Vec<Handle<Mesh>> }

pub struct LookPlugin;
impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((MaterialPlugin::<With<Pavement>>::default(), MaterialPlugin::<With<House>>::default(), MaterialPlugin::<With<Hull>>::default(), MaterialPlugin::<With<Room>>::default(), MaterialPlugin::<With<Crown>>::default(), MaterialPlugin::<With<Leaf>>::default(), MaterialPlugin::<Lamps>::default(), MaterialPlugin::<Marks>::default()));
        let world = app.world_mut(); let begun = std::time::Instant::now();
        // Trees are photographed while the menu opens: under half a second, and nothing to download.
        let boughs = tree::boughs(); let shots = tree::portraits(&boughs); let (boughs, shots) = (tree::shrink(&boughs, tree::LEAVES / 2), tree::shrink(&shots, tree::SHOT)); info!("painted the trees in {:.0?}", begun.elapsed());
        let mut images = world.resource_mut::<Assets<Image>>(); let relief = images.add(self::stuff("relief")); let stuff = images.add(stuff("stuff")); let [bough, lean, shot, shape] = [picture(&boughs, false), picture(&boughs, true), picture(&shots, false), picture(&shots, true)].map(|i| images.add(i));
        let cut = |t: Handle<Image>| StandardMaterial { base_color_texture: Some(t), alpha_mode: AlphaMode::Mask(0.5), cull_mode: None, double_sided: false, ..default() };
        let mut crown = world.resource_mut::<Assets<With<Crown>>>(); let crowns = [0, 1].map(|_| crown.add(With { base: cut(shot.clone()), extension: Crown { look: default(), shape: shape.clone() } }));
        let leaf = world.resource_mut::<Assets<With<Leaf>>>().add(With { base: cut(bough), extension: Leaf { look: default(), shape: lean } });
        let house = world.resource_mut::<Assets<With<House>>>().add(With { base: StandardMaterial { cull_mode: Some(Face::Back), ..default() }, extension: House { look: default(), stuff: stuff.clone(), relief: relief.clone() } });
        let lamps = world.resource_mut::<Assets<Lamps>>().add(Lamps { burning: default() });
        let marks = world.resource_mut::<Assets<Marks>>().add(Marks { stuff: stuff.clone() });
        let plain = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { perceptual_roughness: 0.6, double_sided: true, cull_mode: None, ..default() });
        let signs = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { unlit: true, ..default() });
        let models = { let mut meshes = world.resource_mut::<Assets<Mesh>>(); (0..tree::KINDS).map(|k| { let mut m = tree::model(k); m.color.clear(); meshes.add(m.mesh()) }).collect() };
        world.insert_resource(Paints { stuff, relief, house, crowns, leaf, lamps, marks, plain, signs, models });
    }
}
fn picture(levels: &[Painting], normal: bool) -> Image {
    let (w, h) = (levels[0].wide as u32, levels[0].high as u32); let mut i = Image::new_uninit(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, if normal { TextureFormat::Rgba8Unorm } else { TextureFormat::Rgba8UnormSrgb }, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.mip_level_count = levels.len() as u32; i.data = Some(levels.iter().flat_map(|l| if normal { &l.normal } else { &l.color }.iter().flatten().copied()).collect());
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { anisotropy_clamp: 4, ..ImageSamplerDescriptor::linear() }); i
}
const SIDE: usize = 1024; const LAYERS: usize = 9;
/// Photographed asphalt, plaster, wood, stone and roofs (`tools/stuff.mjs` and `scripts/make-pbr.mjs` made the files), with smaller versions.
fn stuff(name: &str) -> Image {
    let path = common::sim::root().join(format!("assets/scenery/{name}.bin")); let raw = std::fs::read(&path).ok().filter(|b| b.len() == SIDE * SIDE * 4 * LAYERS).unwrap_or_else(|| { error!("{} is missing; roads and walls have no grain", path.display()); [102, 102, 102, 128].repeat(SIDE * SIDE * LAYERS) });
    let mut all = Vec::with_capacity(raw.len() * 4 / 3); let mut levels = 0;
    for layer in raw.chunks_exact(SIDE * SIDE * 4) { let (mut size, mut level) = (SIDE, layer.to_vec()); levels = 1; all.extend_from_slice(layer);
        while size > 1 { let half = size / 2; let mut next = vec![0u8; half * half * 4]; for y in 0..half { for x in 0..half { for c in 0..4 { let v = |i: usize, j: usize| level[((y * 2 + j) * size + x * 2 + i) * 4 + c] as u32; next[(y * half + x) * 4 + c] = ((v(0, 0) + v(1, 0) + v(0, 1) + v(1, 1) + 2) / 4) as u8 } } } all.extend_from_slice(&next); level = next; size = half; levels += 1 } }
    let mut i = Image::new_uninit(Extent3d { width: SIDE as u32, height: SIDE as u32, depth_or_array_layers: LAYERS as u32 }, TextureDimension::D2, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.mip_level_count = levels; i.data = Some(all); i.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, anisotropy_clamp: 8, ..ImageSamplerDescriptor::linear() }); i
}

/// How far tree models and tree pictures reach, metres.
#[derive(Resource, Clone, Copy, PartialEq, Default)] pub struct Reach { pub near: f32, pub far: f32 }
/// Weather and daylight go into the materials, but only when they have changed enough to see.
pub fn follow(weather: Res<Weather>, sun: Res<Sun>, air: Res<Air>, reach: Res<Reach>, paints: Res<Paints>, mut last: Local<[f32; 8]>, mut pavement: ResMut<Assets<With<Pavement>>>, mut house: ResMut<Assets<With<House>>>, mut hulls: ResMut<Assets<With<Hull>>>, mut crown: ResMut<Assets<With<Crown>>>, mut leaf: ResMut<Assets<With<Leaf>>>, mut lamps: ResMut<Assets<Lamps>>, mut plain: ResMut<Assets<StandardMaterial>>, mut known: Local<usize>) {
    let wind = Vec2::new(air.wind.x as f32, air.wind.z as f32); let blow = wind.normalize_or_zero(); let force = (wind.length() / 15.0).clamp(0.05, 1.5); let dull = sun.night.max(((5.0 - weather.visibility_km) / 3.0).clamp(0.0, 1.0));
    let now = [weather.snow_line_m / 5.0, sun.night * 60.0, weather.standing() * 20.0, reach.near + reach.far, force * 10.0, blow.to_angle() * 6.0, dull * 60.0 + weather.visibility_km.min(40.0), sun.height.clamp(-4.0, 6.0) * 8.0]; let count = pavement.len() + hulls.len();
    if now.iter().zip(*last).all(|(a, b)| (a - b).abs() < 1.0) && count == *known { return } *last = now; *known = count;
    let look = Look { snow_line: weather.snow_line_m, night: sun.night, wet: weather.standing(), altitude: 0.0 };
    if let Some(mut m) = house.get_mut(&paints.house) { m.extension.look = look }
    let fields: Vec<_> = pavement.ids().collect(); for id in fields { if let Some(mut m) = pavement.get_mut(id) { let altitude = m.extension.look.altitude; m.extension.look = Look { altitude, ..look } } }
    let all: Vec<_> = hulls.ids().collect(); for id in all { if let Some(mut m) = hulls.get_mut(id) { m.extension.cover = Cover { night: look.night, wet: look.wet, ..m.extension.cover } } }
    // By day a board is as bright as the light that falls on it, after dark its own lamps show.
    if let Some(mut m) = plain.get_mut(&paints.signs) { let k = (0.20 + 0.38 * (sun.lux / 60_000.0).clamp(0.0, 1.0)) * (1.0 - sun.night) + 0.85 * sun.night; m.base_color = Color::linear_rgb(k, k, k) }
    let grove = Grove { near: reach.near, reach: reach.far, snow_line: weather.snow_line_m, wind: force, blow, spare: Vec2::ZERO };
    for (k, h) in paints.crowns.iter().enumerate() { if let Some(mut m) = crown.get_mut(h) { m.extension.look = Grove { reach: if k == 0 { reach.far } else { reach.far * HALFWAY }, ..grove } } }
    if let Some(mut m) = leaf.get_mut(&paints.leaf) { m.extension.look = grove }
    // By day only bad weather lights the runway; a PAPI always burns. Dimmed at night as controllers do, so as not to blind.
    if let Some(mut m) = lamps.get_mut(&paints.lamps) { let night = sun.night; m.burning = Burning { runway: dull * (1.0 - 0.92 * night), always: 1.0 - 0.85 * night, haze: 3.0 / (weather.visibility_km.max(0.1) * 1000.0), spare: ((3.5 - sun.height) / 5.0).clamp(0.0, 1.0) * (1.0 - 0.75 * night) } }
}
/// The second half of the trees reaches this share of the whole distance.
pub const HALFWAY: f32 = 0.5;
