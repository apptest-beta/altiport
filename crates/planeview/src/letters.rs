//! Letters on the instruments, from the texture fonts (.txf) that FlightGear's displays use, or drawn from ordinary ones (.ttf).
use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont, point};
use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use fgmodel::{Align, Text};
use std::{collections::HashMap, path::Path, sync::Arc};

/// One letter: its rectangle in the picture (pixels from the bottom left), where it sits on the line, and how far the next one is.
struct Glyph { at: [f32; 2], size: [f32; 2], offset: [f32; 2], advance: f32 }
pub struct Font { pub image: Handle<Image>, width: f32, height: f32, tall: f32, glyphs: HashMap<char, Glyph> }

impl Font {
    pub fn load(file: &Path, images: &mut Assets<Image>) -> Result<Arc<Self>, String> {
        let bytes = std::fs::read(file).map_err(|e| e.to_string())?; let (font, w, h, data) = read(&bytes).or_else(|| draw(&bytes)).ok_or("this is not a font")?;
        let image = Image::new(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
        Ok(Arc::new(Self { image: images.add(image), ..font }))
    }
    /// Two triangles for each letter, in the axes of [`fgmodel::Now::place`].
    pub fn mesh(&self, text: &str, look: &Text) -> Mesh {
        let y = look.size / self.tall; let x = y * look.aspect;
        let glyphs: Vec<&Glyph> = text.chars().filter_map(|c| self.glyphs.get(&c).or_else(|| self.glyphs.get(&c.to_ascii_uppercase()))).collect();
        let width: f32 = glyphs.iter().map(|g| g.advance).sum::<f32>() * x;
        let mut pen = match look.align { Align::Left => 0.0, Align::Centre => -width / 2.0, Align::Right => -width };
        let (mut at, mut uv, mut corners) = (vec![], vec![], vec![]);
        for g in glyphs {
            let first = at.len() as u32; let (left, low) = (pen + g.offset[0] * x, g.offset[1] * y - look.rise * look.size);
            for (i, j) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                at.push([left + g.size[0] * x * i, low + g.size[1] * y * j, 0.0]); uv.push([(g.at[0] + g.size[0] * i) / self.width, 1.0 - (g.at[1] + g.size[1] * j) / self.height]);
            }
            corners.extend([0, 1, 2, 0, 2, 3].map(|c| first + c)); pen += g.advance * x;
        }
        let n = at.len();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n]).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv).with_inserted_indices(Indices::U32(corners))
    }
}
fn read(b: &[u8]) -> Option<(Font, u32, u32, Vec<u8>)> {
    if b.get(..4)? != b"\xfftxf" { return None }
    let little = b.get(4..8)? == [0x78, 0x56, 0x34, 0x12];
    let int = |i: usize| b.get(i..i + 4).map(|v| { let v = v.try_into().unwrap(); if little { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) } });
    let short = |i: usize| b.get(i..i + 2).map(|v| { let v = v.try_into().unwrap(); if little { i16::from_le_bytes(v) } else { i16::from_be_bytes(v) } });
    let (packed, w, h, up, count) = (int(8)? == 1, int(12)?, int(16)?, int(20)?, int(28)? as usize);
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) { return None }
    let mut glyphs = HashMap::new();
    for i in 0..count {
        let g = 32 + i * 12; let small = |k: usize| b.get(g + k).map(|v| *v as i8 as f32);
        glyphs.insert(char::from_u32(short(g)? as u16 as u32)?, Glyph { size: [*b.get(g + 2)? as f32, *b.get(g + 3)? as f32], offset: [small(4)?, small(5)?], advance: small(6)?, at: [short(g + 8)? as f32, short(g + 10)? as f32] });
    }
    // White everywhere, with the letters in the alpha channel; the file starts with the bottom row.
    let start = 32 + count * 12; let row = if packed { w.div_ceil(8) } else { w } as usize; let ink = b.get(start..start + row * h as usize)?;
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in (0..h as usize).rev() { for x in 0..w as usize { let a = if packed { if ink[y * row + x / 8] >> (x % 8) & 1 != 0 { 255 } else { 0 } } else { ink[y * row + x] }; data.extend([255, 255, 255, a]) } }
    Some((Font { image: default(), width: w as f32, height: h as f32, tall: up.max(1) as f32, glyphs }, w, h, data))
}

/// Draws the usual letters of an outline font into one picture, sixteen in a row.
fn draw(b: &[u8]) -> Option<(Font, u32, u32, Vec<u8>)> {
    const CELL: u32 = 96; const EM: f32 = 64.0; const EDGE: f32 = 16.0;
    let font = FontRef::try_from_slice(b).ok()?; let scale = PxScale::from(EM * font.height_unscaled() / font.units_per_em()?); let sized = font.as_scaled(scale);
    let (w, h) = (CELL * 16, CELL * 6); let mut data = [255, 255, 255, 0].repeat((w * h) as usize); let mut glyphs = HashMap::new();
    for (i, c) in (' '..='~').enumerate() {
        let id = font.glyph_id(c); if id.0 == 0 { continue }
        // The corner of its square, with the line it stands on three quarters of the way down.
        let (x0, y0) = ((i as u32 % 16 * CELL) as f32, (i as u32 / 16 * CELL) as f32); let (pen, line) = (x0 + EDGE, y0 + 0.75 * CELL as f32);
        let mut g = Glyph { at: [0.0; 2], size: [0.0; 2], offset: [0.0; 2], advance: sized.h_advance(id) };
        if let Some(o) = font.outline_glyph(id.with_scale_and_position(scale, point(pen, line))) {
            let r = o.px_bounds(); let (l, t, rr, bb) = (r.min.x.max(x0), r.min.y.max(y0), r.max.x.min(x0 + CELL as f32), r.max.y.min(y0 + CELL as f32));
            o.draw(|x, y, ink| { let (x, y) = (r.min.x + x as f32, r.min.y + y as f32); if x >= x0 && x < x0 + CELL as f32 && y >= y0 && y < y0 + CELL as f32 { data[((y as u32 * w + x as u32) * 4 + 3) as usize] = (ink.min(1.0) * 255.0) as u8 } });
            g = Glyph { at: [l, h as f32 - bb], size: [rr - l, bb - t], offset: [l - pen, line - bb], ..g };
        }
        glyphs.insert(c, g);
    }
    Some((Font { image: default(), width: w as f32, height: h as f32, tall: EM, glyphs }, w, h, data))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn draws_an_outline_font() {
        let (font, w, h, data) = draw(&std::fs::read(common::sim::root().join("assets-src/aircraft/x-a320/A320-family/Fonts/Airbus7Seg.ttf")).unwrap()).unwrap(); let g = &font.glyphs[&'8'];
        let ink = |x: f32, y: f32| data[(((h as f32 - 1.0 - y) * w as f32 + x) * 4.0) as usize + 3]; let full = (0..g.size[0] as i32).flat_map(|x| (0..g.size[1] as i32).map(move |y| (x, y))).filter(|&(x, y)| ink(g.at[0] + x as f32, g.at[1] + y as f32) > 128).count() as f32 / (g.size[0] * g.size[1]);
        assert!(g.advance > 10.0 && (0.2..0.9).contains(&full), "{full} {}", g.advance);
    }
    #[test] fn reads_the_display_font() {
        let (font, w, h, data) = read(&std::fs::read(common::sim::fgdata().join("Fonts/Helvetica.txf")).unwrap()).unwrap();
        assert_eq!((w, h, data.len()), (256, 256, 256 * 256 * 4)); assert!(font.glyphs.contains_key(&'8') && font.glyphs.contains_key(&'N'));
        // The letter A has ink inside its own rectangle.
        let g = &font.glyphs[&'A']; let ink = |x: f32, y: f32| data[(((255.0 - y) * 256.0 + x) * 4.0) as usize + 3];
        assert!((0..g.size[1] as i32).any(|y| (0..g.size[0] as i32).any(|x| ink(g.at[0] + x as f32, g.at[1] + y as f32) > 128)));
    }
}
