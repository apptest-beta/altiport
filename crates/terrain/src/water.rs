//! Turns the outlines of lakes and rivers into a picture for each ground tile: white where there is water.
use bevy::{asset::RenderAssetUsages, image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor}, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use common::{geo::Tile, world::Water};

pub const SIDE: usize = 256;
/// Water is asked for at this zoom.
const ZOOM: u8 = 12;

/// The map tiles whose water can touch `tile`.
pub fn covering(tile: Tile) -> Vec<Tile> {
    // Seen from so far away the photo shows water well enough, and there would be hundreds of lists to fetch.
    if tile.z < ZOOM - 2 { return vec![] }
    if tile.z >= ZOOM { let up = tile.z - ZOOM; return vec![Tile { z: ZOOM, x: tile.x >> up, y: tile.y >> up }] }
    let n = 1 << (ZOOM - tile.z); (0..n * n).map(|k| Tile { z: ZOOM, x: tile.x * n + k % n, y: tile.y * n + k / n }).collect()
}
/// Coverage of each pixel, or `None` if the tile is dry. Every pixel is cut into four lines, along which lengths are exact.
pub fn paint<'a>(tile: Tile, water: impl Iterator<Item = &'a Water>) -> Option<Vec<u8>> {
    const LINES: usize = 4; let mut sum = vec![0f32; SIDE * SIDE]; let mut any = false; let mut crossings: Vec<Vec<f32>> = vec![Vec::new(); SIDE * LINES];
    let (north, west) = tile.lat_lon(0.0, 0.0); let (south, east) = tile.lat_lon(1.0, 1.0);
    for w in water {
        // Most of it lies elsewhere.
        let Some(first) = w.rings.first() else { continue }; let (mut n, mut e, mut s, mut o) = (f64::MIN, f64::MIN, f64::MAX, f64::MAX); for &(a, b) in first { n = n.max(a); s = s.min(a); e = e.max(b); o = o.min(b) } if n < south || s > north || e < west || o > east { continue }
        for c in &mut crossings { c.clear() }
        for ring in &w.rings {
            let at: Vec<(f64, f64)> = ring.iter().map(|&(lat, lon)| { let (x, y) = Tile::units(lat, lon, tile.z); ((x - tile.x as f64) * SIDE as f64, (y - tile.y as f64) * (SIDE * LINES) as f64) }).collect();
            for k in 0..at.len() {
                let (mut a, mut b) = (at[k], at[(k + 1) % at.len()]); if a.1 > b.1 { std::mem::swap(&mut a, &mut b) }
                // A line belongs to the edge if its middle lies between the ends, the lower one left out, so that corners count once.
                let from = (a.1 - 0.5).ceil().max(0.0) as usize; let to = (b.1 - 0.5).ceil().clamp(0.0, (SIDE * LINES) as f64) as usize;
                for line in from..to { crossings[line].push((a.0 + (b.0 - a.0) * (line as f64 + 0.5 - a.1) / (b.1 - a.1)) as f32) }
            }
        }
        for (line, c) in crossings.iter_mut().enumerate() {
            c.sort_unstable_by(f32::total_cmp);
            for p in c.chunks_exact(2) {
                let (a, b) = (p[0].clamp(0.0, SIDE as f32), p[1].clamp(0.0, SIDE as f32)); if b <= a { continue }
                any = true; let row = &mut sum[line / LINES * SIDE..][..SIDE];
                for x in a as usize..(b.ceil() as usize).min(SIDE) { row[x] += (b.min(x as f32 + 1.0) - a.max(x as f32)) / LINES as f32 }
            }
        }
    }
    any.then(|| sum.into_iter().map(|v| (v.min(1.0) * 255.0) as u8).collect())
}
pub fn picture(mask: Vec<u8>) -> Image {
    let mut image = Image::new(Extent3d { width: SIDE as u32, height: SIDE as u32, depth_or_array_layers: 1 }, TextureDimension::D2, mask, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::ClampToEdge, address_mode_v: ImageAddressMode::ClampToEdge, ..ImageSamplerDescriptor::linear() }); image
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lake(tile: Tile, corners: &[(f64, f64)]) -> Vec<(f64, f64)> { corners.iter().map(|&(u, v)| tile.lat_lon(u, v)).collect() }
    #[test] fn a_lake_with_an_island() {
        let t = Tile { z: 14, x: 8494, y: 5880 };
        let w = Water { name: String::new(), level_m: 0.0, levels: vec![vec![0.0; 4]; 2], flowing: false, rings: vec![lake(t, &[(0.25, 0.25), (0.75, 0.25), (0.75, 0.75), (0.25, 0.75)]), lake(t, &[(0.45, 0.45), (0.55, 0.45), (0.55, 0.55), (0.45, 0.55)])] };
        let m = paint(t, [&w].into_iter()).unwrap(); let at = |u: f32, v: f32| m[(v * 256.0) as usize * SIDE + (u * 256.0) as usize];
        assert!(at(0.3, 0.3) > 250 && at(0.7, 0.6) > 250 && at(0.5, 0.5) == 0 && at(0.1, 0.5) == 0 && at(0.5, 0.9) == 0);
        let share = m.iter().map(|&v| v as f64 / 255.0).sum::<f64>() / (SIDE * SIDE) as f64; assert!((share - 0.24).abs() < 0.002, "{share}");
        assert!(paint(Tile { x: t.x + 1, ..t }, [&w].into_iter()).is_none());
    }
    #[test] fn coarse_tiles_ask_for_all_their_parts() { assert_eq!(covering(Tile { z: 10, x: 530, y: 367 }).len(), 16); assert_eq!(covering(Tile { z: 16, x: 34000, y: 23500 }), vec![Tile { z: 12, x: 2125, y: 1468 }]) }
}
