//! The registration on the fuselage and wing. Some liveries leave it to the pilot, so it is painted here in the font, size and colour they ask for.
use crate::{Hangar, surface::Surface, textures::Picture};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use bevy::{asset::RenderAssetUsages, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};

/// The picture that the model's plates expect.
const SIZE: (u32, u32) = (2048, 512);

#[derive(Default, PartialEq, Clone)] pub struct Paint { text: String, font: String, size: f32, colour: [f32; 3] }

pub fn paint(mut hangar: NonSendMut<Hangar>, aircraft: Option<NonSend<fgsys::Aircraft>>, mut last: Local<Paint>, mut images: ResMut<Assets<Image>>, mut commands: Commands, mut surfaces: ResMut<Assets<Surface>>) {
    let (Some(plane), Some(a)) = (&mut hangar.0, aircraft) else { return };
    if !plane.plates.iter().any(|&i| plane.model.now[i].visible) { return }
    let node = |p: &str| a.props.node(&format!("/sim/model/{p}"));
    let livery = |p: &str| node(&format!("livery/immat/{p}"));
    let now = Paint { text: node("immat").str().trim().to_uppercase(), font: livery("font_name").str(), size: livery("font_size").get() as f32, colour: ["r", "g", "b"].map(|c| livery(&format!("colour_{c}")).get() as f32) };
    if *last == now && plane.registration.is_some() { return }
    let picture = match a.paths.find(&format!("Fonts/{}", now.font), None).ok_or("font not found".into()).and_then(|f| std::fs::read(f).map_err(|e| e.to_string())).and_then(|b| draw(&now, &b)) { Ok(p) => p, Err(e) => { warn!("registration: {e}"); vec![0; (SIZE.0 * SIZE.1 * 4) as usize] } };
    let image = Image::new(Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 }, TextureDimension::D2, picture, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    plane.registration = Some(Picture { image: images.add(image), alpha: None }); *last = now;
    for i in plane.plates.clone() { if plane.drawn[i].is_some() { crate::restyle(plane, i, &mut commands, &mut surfaces) } }
}
/// Letters centred on a clear ground.
fn draw(p: &Paint, font: &[u8]) -> Result<Vec<u8>, String> {
    let font = FontRef::try_from_slice(font).map_err(|e| e.to_string())?;
    // `size` is the height of the letter square, which this library measures from the highest to the lowest stroke instead.
    let scale = PxScale::from(p.size.clamp(16.0, 1024.0) * font.height_unscaled() / font.units_per_em().unwrap_or(2048.0)); let sized = font.as_scaled(scale);
    let width: f32 = p.text.chars().map(|c| sized.h_advance(font.glyph_id(c))).sum();
    let capital = font.outline_glyph(font.glyph_id('H').with_scale(scale)).map_or(p.size * 0.7, |g| g.px_bounds().height());
    let [r, g, b] = p.colour.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8); let mut out = [r, g, b, 0].repeat((SIZE.0 * SIZE.1) as usize);
    let mut pen = (SIZE.0 as f32 - width) / 2.0;
    for c in p.text.chars() {
        let id = font.glyph_id(c);
        if let Some(o) = font.outline_glyph(id.with_scale_and_position(scale, point(pen, (SIZE.1 as f32 + capital) / 2.0))) {
            let corner = o.px_bounds().min;
            o.draw(|x, y, ink| { let (x, y) = (x as i32 + corner.x as i32, y as i32 + corner.y as i32); if (0..SIZE.0 as i32).contains(&x) && (0..SIZE.1 as i32).contains(&y) { let a = &mut out[((y as u32 * SIZE.0 + x as u32) * 4) as usize + 3]; *a = (*a).max((ink * 255.0) as u8) } });
        }
        pen += sized.h_advance(id);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn letters_sit_in_the_middle() {
        let font = std::fs::read(common::sim::fgdata().join("Fonts/LiberationFonts/LiberationSans-Bold.ttf")).unwrap();
        let p = draw(&Paint { text: "HH".into(), font: String::new(), size: 400.0, colour: [0.0; 3] }, &font).unwrap();
        let rows: Vec<usize> = (0..512).filter(|y| (0..2048).any(|x| p[(y * 2048 + x) * 4 + 3] > 128)).collect(); let (top, low) = (rows[0], 511 - rows[rows.len() - 1]);
        // Capitals are 0.69 of the letter square in this font.
        assert!(top.abs_diff(low) <= 2 && (rows.len() as f32 - 275.0).abs() < 6.0, "{top} {low} {}", rows.len());
    }
}
