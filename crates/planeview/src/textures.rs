//! Reads the aircraft's pictures on other threads, with smaller copies of each so that a gauge across the cabin does not shimmer.
use bevy::{asset::RenderAssetUsages, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, LazyLock}};

/// Larger pictures are halved: more would not be seen, and the three 4096 pixel relief maps alone would take 270 MB.
const LARGEST: u32 = 2048;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind { /// Seen by the eye.
    Colour, /// Measurements such as surface directions.
    Numbers }
#[derive(Clone)] pub struct Picture { pub image: Handle<Image>, /// `None` when it has no see-through spots at all.
    pub alpha: Option<Arc<Alpha>> }
/// How see-through a picture is, at up to 512 pixels across.
pub struct Alpha { width: usize, height: usize, values: Vec<u8> }
impl Alpha {
    #[cfg(test)] pub fn new(width: usize, height: usize, values: Vec<u8>) -> Self { Self { width, height, values } }
    pub fn at(&self, u: f32, v: f32) -> u8 {
        let i = |x: f32, n: usize| ((x.rem_euclid(1.0) * n as f32) as usize).min(n - 1);
        self.values[i(v, self.height) * self.width + i(u, self.width)]
    }
}
struct Read { width: u32, height: u32, levels: u32, data: Vec<u8>, alpha: Option<Alpha> }
enum State { Coming(Task<Result<Read, String>>), Ready(Picture), Missing }

#[derive(Default)]
pub struct Textures { all: HashMap<(PathBuf, Kind), State>, /// On the graphics card.
    pub bytes: usize }
impl Textures {
    /// `Err(())` while it is still being read, `Ok(None)` if it cannot be. The first question starts the reading.
    pub fn get(&mut self, file: &Path, kind: Kind) -> Result<Option<Picture>, ()> {
        match self.all.entry((file.to_path_buf(), kind)).or_insert_with(|| { let file = file.to_path_buf(); State::Coming(AsyncComputeTaskPool::get().spawn(async move { read(&file, kind) })) }) {
            State::Coming(_) => Err(()), State::Ready(p) => Ok(Some(p.clone())), State::Missing => Ok(None),
        }
    }
    /// Hands finished pictures to the graphics card. True if any came in.
    pub fn collect(&mut self, images: &mut Assets<Image>) -> bool {
        let mut any = false;
        for ((file, kind), state) in &mut self.all {
            let State::Coming(task) = state else { continue };
            let Some(done) = block_on(poll_once(task)) else { continue };
            any = true;
            *state = match done {
                Err(e) => { warn!("{}: {e}", file.display()); State::Missing }
                Ok(r) => {
                    self.bytes += r.data.len();
                    let format = if *kind == Kind::Colour { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
                    let mut image = Image::new_uninit(Extent3d { width: r.width, height: r.height, depth_or_array_layers: 1 }, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
                    image.texture_descriptor.mip_level_count = r.levels; image.data = Some(r.data);
                    State::Ready(Picture { image: images.add(image), alpha: r.alpha.map(Arc::new) })
                }
            };
        }
        any
    }
    pub fn coming(&self, file: &Path) -> bool { matches!(self.all.get(&(file.to_path_buf(), Kind::Colour)), Some(State::Coming(_))) }
    /// Pictures still being read, and all asked for.
    pub fn waiting(&self) -> (usize, usize) { (self.all.values().filter(|s| matches!(s, State::Coming(_))).count(), self.all.len()) }
}

fn read(file: &Path, kind: Kind) -> Result<Read, String> {
    // The content decides, since a few files carry the wrong ending.
    let picture = image::ImageReader::open(file).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?.into_rgba8();
    let (mut width, mut height) = picture.dimensions(); let mut level = picture.into_raw();
    while width.max(height) > LARGEST { level = halved(&level, width, height, kind); (width, height) = ((width / 2).max(1), (height / 2).max(1)) }
    let levels = width.max(height).ilog2() + 1; let mut data = Vec::with_capacity(level.len() * 4 / 3 + 64);
    let clear = kind == Kind::Colour && level.as_chunks::<4>().0.iter().any(|p| p[3] < 250);
    let (mut alpha, mut w, mut h) = (None, width, height);
    for i in 0..levels {
        if clear && alpha.is_none() && w.max(h) <= 512 { alpha = Some(Alpha { width: w as usize, height: h as usize, values: level.as_chunks::<4>().0.iter().map(|p| p[3]).collect() }) }
        data.extend_from_slice(&level);
        if i + 1 < levels { level = halved(&level, w, h, kind); (w, h) = ((w / 2).max(1), (h / 2).max(1)) }
    }
    Ok(Read { width, height, levels, data, alpha })
}

/// Light adds up in physical amounts, not in the stored steps, so colours are averaged as light and stored again.
static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|i| { let c = i as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }));
static STEP: LazyLock<Vec<u8>> = LazyLock::new(|| (0..=4096).map(|i| { let l = i as f32 / 4096.0; let c = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }; (c * 255.0).round() as u8 }).collect());
pub fn halved(from: &[u8], width: u32, height: u32, kind: Kind) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize); let (nw, nh) = ((w / 2).max(1), (h / 2).max(1)); let from = from.as_chunks::<4>().0;
    let mut to = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh { for x in 0..nw {
        let (x1, y1) = ((x * 2 + 1).min(w - 1), (y * 2 + 1).min(h - 1));
        let four = [from[y * 2 * w + x * 2], from[y * 2 * w + x1], from[y1 * w + x * 2], from[y1 * w + x1]];
        let alpha: u32 = four.iter().map(|p| p[3] as u32).sum();
        match kind {
            Kind::Numbers => for c in 0..4 { to.push((four.iter().map(|p| p[c] as u32).sum::<u32>() / 4) as u8) },
            // Clear spots hold no colour worth mixing in; without this, letters get dark rims.
            Kind::Colour => {
                let weight = |p: &[u8; 4]| if alpha == 0 { 0.25 } else { p[3] as f32 / alpha as f32 };
                for c in 0..3 { let l: f32 = four.iter().map(|p| LIGHT[p[c] as usize] * weight(p)).sum(); to.push(STEP[((l * 4096.0) as usize).min(4096)]) }
                to.push((alpha / 4) as u8)
            }
        }
    } }
    to
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn halves_as_light() {
        // Black and white side by side look like 188, not 128, from afar.
        let row = [[0, 0, 0, 255], [255, 255, 255, 255]].concat(); let both = [row.clone(), row].concat();
        let c = halved(&both, 2, 2, Kind::Colour); assert!((187..=189).contains(&c[0]) && c[3] == 255, "{c:?}");
        assert_eq!(halved(&both, 2, 2, Kind::Numbers)[0], 127);
        let clear = [[0, 0, 0, 0], [200, 0, 0, 255], [0, 0, 0, 0], [200, 0, 0, 255]].concat(); assert!((199..=201).contains(&halved(&clear, 2, 2, Kind::Colour)[0]));
    }
}
