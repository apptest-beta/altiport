//! What the ground is made of: the material that `assets/shaders/terrain/ground.wesl` draws.
use bevy::{asset::RenderAssetUsages, image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor}, pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin}, prelude::*, render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension}, shader::ShaderRef};
use common::{Weather, geo::Tile, world::GROUND_ZOOM};

pub type GroundMaterial = ExtendedMaterial<StandardMaterial, Extra>;
#[derive(Clone, Copy, Debug, Default, ShaderType)] pub struct Look { tiles: f32, snow_line: f32, wind: f32, width: f32 }
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Extra {
    #[uniform(100)] look: Look,
    #[texture(101)] #[sampler(102)] pub water: Handle<Image>,
    #[texture(103, dimension = "2d_array")] #[sampler(104)] close: Handle<Image>,
    #[texture(105, dimension = "2d_array")] relief: Handle<Image>,
}
impl MaterialExtension for Extra { fn fragment_shader() -> ShaderRef { "shaders/terrain/ground.wesl".into() } }
impl Extra {
    pub fn new(tile: Tile, weather: &Weather, close: &Close) -> Self {
        let tiles = 2f32.powi(GROUND_ZOOM as i32 - tile.z as i32);
        Self { look: Look { tiles, snow_line: weather.snow_line_m, wind: wind(weather), width: tile.width() as f32 / tiles }, water: close.dry.clone(), close: close.grain.clone(), relief: close.relief.clone() }
    }
}
fn wind(w: &Weather) -> f32 { (w.wind_kt / 40.0).clamp(0.0, 1.0) }

/// Close-up photographs of ground, and a picture without any water.
#[derive(Resource)] pub struct Close { grain: Handle<Image>, relief: Handle<Image>, dry: Handle<Image> }
const SIDE: usize = 1024; const LAYERS: usize = 5;

pub struct SurfacePlugin;
impl Plugin for SurfacePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default()).add_systems(Update, follow_weather);
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let file = common::sim::root().join("assets/ground/close.bin");
        let raw = std::fs::read(&file).ok().filter(|b| b.len() == SIDE * SIDE * 4 * LAYERS).unwrap_or_else(|| { error!("{} is missing; the ground has no grain", file.display()); [102, 102, 102, 128].repeat(SIDE * SIDE * LAYERS) });
        // Slope, roughness and open sky of the same four photographs.
        let file = common::sim::root().join("assets/ground/relief.bin"); let felt = std::fs::read(&file).ok().filter(|b| b.len() == SIDE * SIDE * 4 * (LAYERS - 1)).unwrap_or_else(|| { error!("{} is missing; the ground is flat", file.display()); [128, 128, 230, 255].repeat(SIDE * SIDE * (LAYERS - 1)) });
        let relief = images.add(layers(&felt)); let grain = images.add(layers(&raw)); let dry = images.add(super::water::picture(vec![0; super::water::SIDE * super::water::SIDE]));
        app.insert_resource(Close { grain, relief, dry });
    }
}
/// Every layer with its smaller versions, one layer after the other, as the graphics card wants them.
fn layers(raw: &[u8]) -> Image {
    let mut all = Vec::with_capacity(raw.len() * 4 / 3); let mut levels = 0;
    for layer in raw.chunks_exact(SIDE * SIDE * 4) {
        let (mut size, mut level) = (SIDE, layer.to_vec()); all.extend_from_slice(layer); levels = 1;
        while size > 1 {
            let half = size / 2; let mut next = vec![0u8; half * half * 4];
            for y in 0..half { for x in 0..half { for c in 0..4 { let v = |i: usize, j: usize| level[((y * 2 + j) * size + x * 2 + i) * 4 + c] as u32; next[(y * half + x) * 4 + c] = ((v(0, 0) + v(1, 0) + v(0, 1) + v(1, 1) + 2) / 4) as u8 } } }
            all.extend_from_slice(&next); level = next; size = half; levels += 1;
        }
    }
    let mut image = Image::new_uninit(Extent3d { width: SIDE as u32, height: SIDE as u32, depth_or_array_layers: (raw.len() / (SIDE * SIDE * 4)) as u32 }, TextureDimension::D2, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = levels; image.data = Some(all);
    image.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, anisotropy_clamp: 8, ..ImageSamplerDescriptor::linear() });
    image
}
fn follow_weather(weather: Res<Weather>, mut materials: ResMut<Assets<GroundMaterial>>, mut last: Local<(f32, f32)>) {
    let now = (weather.snow_line_m, wind(&weather)); if !weather.is_changed() || ((now.0 - last.0).abs() < 5.0 && (now.1 - last.1).abs() < 0.02) { return }
    *last = now; let ids: Vec<_> = materials.ids().collect();
    for id in ids { if let Some(mut m) = materials.get_mut(id) { m.extension.look.snow_line = now.0; m.extension.look.wind = now.1 } }
}
