//! What each part of the aircraft is made of: turns FlightGear's surface descriptions into paint, plastic, cloth and glass in real light.
use bevy::{math::Affine2, pbr::{ExtendedMaterial, MaterialExtension}, prelude::*, render::render_resource::{AsBindGroup, Face, ShaderType}, shader::ShaderRef};
use crate::textures::{Alpha, Picture};
use common::{Air, Flight};
use fgmodel::{Material, Mesh};

pub type Surface = ExtendedMaterial<StandardMaterial, Skin>;

#[derive(ShaderType, Reflect, Clone, Copy, Debug, Default)]
pub struct Shine { /// Lamps shining on the surface, one for each channel of `lamps` (see [`Material::glow`]).
    pub glow: [Vec4; 4], /// The surface's own light, such as a display.
    pub emission: Vec4, pub by_channel: u32, /// Glass: only its colour fades with its alpha, reflections stay.
    /// 1 for the glass of instruments, 2 for windows, which get wet.
    pub glass: u32, /// The relief map's fourth channel says how glossy each spot is.
    pub gloss_map: u32, /// Rain on the glass, 0 to 1, and how fast the air drives it along, 0 to 1.
    pub wet: f32, pub rush: f32 }
#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub struct Skin { #[uniform(100)] pub shine: Shine, #[texture(101)] #[sampler(102)] pub lamps: Option<Handle<Image>> }
impl MaterialExtension for Skin { fn fragment_shader() -> ShaderRef { "shaders/planeview/surface.wesl".into() } }

/// How the holes in a part's picture are drawn. Only what truly is half clear is blended, for blended parts throw off sorting and cost more.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look { Solid, Holes(f32), Clear, /// Over a dial.
    Glass, /// Gets wet.
    Window }

/// Looks at the part of the picture this mesh really shows. Paint with nothing but a soft rim, such as a wing cut out of its picture, is no glass: it throws a shadow.
pub fn look(material: &Material, mesh: &Mesh, uv: Mat3, alpha: Option<&Alpha>) -> Look {
    if material.effect.as_ref().is_some_and(|e| e.contains("glass")) { return if is_window(material, mesh) { Look::Window } else { Look::Glass } }
    if material.alpha < 0.99 { return Look::Clear }
    let Some(alpha) = alpha else { return Look::Solid };
    if let Some(c) = material.cutout { return Look::Holes(c) }
    let triangles = mesh.indices.as_chunks::<3>().0; let step = (triangles.len() / 600).max(1);
    let (mut seen, mut holes, mut half) = (0, 0, 0);
    for t in triangles.iter().step_by(step) {
        let [a, b, c] = t.map(|i| uv.transform_point2(Vec2::from(mesh.uvs[i as usize])));
        const N: i32 = 9;
        for i in 0..N { for j in 0..N - i {
            let (s, t) = ((i as f32 + 0.33) / N as f32, (j as f32 + 0.33) / N as f32); let p = a + (b - a) * s + (c - a) * t;
            seen += 1; match alpha.at(p.x, p.y) { 0..=25 => holes += 1, 26..=229 => half += 1, _ => {} }
        } }
    }
    if holes + half == 0 || (holes + half) * 200 < seen { Look::Solid } else if half * 6 < holes || (holes + half) * 5 < seen { Look::Holes(0.5) } else { Look::Clear }
}

#[derive(Default)] pub struct Pictures { pub colour: Option<Picture>, pub lamps: Option<Picture>, pub relief: Option<Picture> }

/// Windows are large; the panes over dials are small or named after the panel.
fn is_window(m: &Material, mesh: &Mesh) -> bool {
    let (lo, hi) = mesh.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p)))); (hi - lo).max_element() > 0.25 && !m.effect.as_ref().is_some_and(|e| e.contains("panel"))
}
pub fn surface(m: &Material, uv: Mat3, look: Look, pictures: &Pictures) -> Surface {
    let effect = m.effect.as_deref().unwrap_or(""); let glass = matches!(look, Look::Glass | Look::Window);
    // Displays and lit buttons are often black themselves. Their light must not be: it is the picture that is lit, not the colour.
    let d = if m.diffuse.max_element() < 0.02 && m.emission.max_element() > 0.15 { Vec3::ONE } else { m.diffuse };
    let c = Color::srgb(d.x, d.y, d.z).to_linear();
    // What the three aircraft call the paint of fuselage and wings.
    let outside = ["exterior", "effects-fuselage", "effects-wings", "skin-reflect"].iter().any(|n| effect.contains(n));
    // The old shininess number is the sharpness of the highlight; this is the roughness that gives one as wide.
    let highlight = (2.0 / (m.shininess.clamp(1.0, 128.0) + 2.0)).powf(0.25);
    let shiny = m.specular.max_element().clamp(0.0, 1.0);
    let (rough, reflectance, coat) = if glass { (0.04, 0.5, 0.0) }
        // Two-pack paint under a clear layer.
        else if outside { (0.36, 0.5, 1.0) }
        // Painted metal, plastic and cloth: hardly any of it is glossier than satin.
        else { (highlight.max(0.45).lerp(0.85, 1.0 - shiny), 0.25 + 0.25 * shiny, 0.0) };
    let base = StandardMaterial {
        base_color: LinearRgba { alpha: m.alpha, ..c }.into(), base_color_texture: pictures.colour.as_ref().map(|p| p.image.clone()),
        perceptual_roughness: rough, reflectance, clearcoat: coat, clearcoat_perceptual_roughness: 0.045,
        normal_map_texture: pictures.relief.as_ref().map(|p| p.image.clone()),
        alpha_mode: match look { Look::Solid => AlphaMode::Opaque, Look::Holes(c) => AlphaMode::Mask(c), Look::Clear => AlphaMode::Blend, Look::Glass | Look::Window => AlphaMode::Premultiplied },
        double_sided: m.two_sided, cull_mode: if m.two_sided { None } else { Some(Face::Back) },
        uv_transform: Affine2::from_mat3(uv), ..default()
    };
    let light = |v: Vec3| { let c = Color::srgb(v.x, v.y, v.z).to_linear(); Vec4::new(c.red, c.green, c.blue, 0.0) };
    // Files written long ago give ordinary parts a trace of light of their own, which would glow at night.
    let emission = if m.emission.max_element() > 0.15 { light(m.emission) } else { Vec4::ZERO };
    let shine = Shine { glow: if pictures.lamps.is_some() { m.glow.map(light) } else { default() }, emission, by_channel: m.glow_by_channel as u32, glass: glass as u32 + (look == Look::Window) as u32, gloss_map: (outside && pictures.relief.is_some()) as u32, ..default() };
    Surface { base, extension: Skin { shine, lamps: pictures.lamps.as_ref().map(|p| p.image.clone()) } }
}

/// Rain gathers on windows, and dries off after it. Windows are told only when it shows.
pub fn wet(air: Res<Air>, flight: Res<Flight>, time: Res<Time>, mut now: Local<f32>, mut surfaces: ResMut<Assets<Surface>>) {
    let rain = (air.rain as f32).sqrt(); let k = 1.0 - (-time.delta_secs() / if rain > *now { 3.0 } else { 9.0 }).exp(); *now += (rain - *now) * k;
    let want = Vec2::new((*now * 20.0).round() / 20.0, (flight.ias_kt as f32 / 90.0 * 8.0).round().clamp(0.0, 8.0) / 8.0);
    let glass: Vec<_> = surfaces.iter().filter(|(_, s)| { let s = &s.extension.shine; s.glass == 2 && (s.wet != want.x || want.x > 0.0 && s.rush != want.y) }).map(|(id, _)| id).collect();
    for id in glass { if let Some(mut s) = surfaces.get_mut(id) { (s.extension.shine.wet, s.extension.shine.rush) = (want.x, want.y) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain() -> Material { Material { diffuse: Vec3::ONE, ambient: Vec3::ONE, emission: Vec3::ZERO, specular: Vec3::ZERO, shininess: 0.0, alpha: 1.0, texture: Some(0), two_sided: false, effect: None, maps: vec![], cutout: None, no_shadow: false, glow: default(), glow_by_channel: false } }
    fn quad(x0: f32, x1: f32) -> Mesh { Mesh { positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], uvs: vec![[x0, 0.0], [x1, 0.0], [x1, 1.0], [x0, 1.0]], indices: vec![0, 1, 2, 0, 2, 3], ..default() } }
    #[test] fn dials_stay_dry() {
        let pane = |size: f32| { let mut q = quad(0.0, 1.0); for p in &mut q.positions { *p = p.map(|x| x * size) } q }; let mut m = plain(); m.effect = Some("Effects/glass".into());
        assert_eq!(look(&m, &pane(1.0), Mat3::IDENTITY, None), Look::Window); assert_eq!(look(&m, &pane(0.05), Mat3::IDENTITY, None), Look::Glass);
        m.effect = Some("interior-glass-reflection-panel-front".into()); assert_eq!(look(&m, &pane(1.0), Mat3::IDENTITY, None), Look::Glass);
    }
    #[test] fn a_black_display_still_shows_its_picture() {
        let mut m = plain(); (m.diffuse, m.emission) = (Vec3::ZERO, Vec3::ONE); let s = surface(&m, Mat3::IDENTITY, Look::Solid, &default()); assert!(s.base.base_color.to_linear().red > 0.9 && s.extension.shine.emission.x > 0.9);
        m.emission = Vec3::ZERO; assert!(surface(&m, Mat3::IDENTITY, Look::Solid, &default()).base.base_color.to_linear().red < 0.01);
    }
    #[test] fn judges_only_what_is_shown() {
        let mut m = plain();
        // Left half solid, right half clear.
        let alpha = Alpha::new(4, 1, vec![255, 255, 0, 0]);
        assert_eq!(look(&m, &quad(0.0, 0.45), Mat3::IDENTITY, Some(&alpha)), Look::Solid);
        assert_eq!(look(&m, &quad(0.0, 1.0), Mat3::IDENTITY, Some(&alpha)), Look::Holes(0.5));
        m.alpha = 0.4; assert_eq!(look(&m, &quad(0.0, 0.45), Mat3::IDENTITY, None), Look::Clear);
    }
}
