//! The aircraft's own screens: what its scripts draw is painted on other threads and shown on the glass.
//! A finished picture goes straight into the texture that is already on the graphics card, so nothing else has to be made anew.
use crate::{Hangar, Surface, textures::{Kind, Picture, halved}};
use bevy::{asset::RenderAssetUsages, prelude::*, render::{Render, RenderApp, RenderSystems, render_asset::RenderAssets, render_resource::{Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect, TextureDimension, TextureFormat}, renderer::RenderQueue, texture::GpuImage}, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use canvas::{Canvas, Painter};
use common::Eye;
use std::sync::{Arc, Mutex};

/// How many screens are painted at the same time, so that the rest of the game keeps its threads.
const AT_ONCE: usize = 3;
/// Frames between two pictures of a screen nobody sits in front of.
const FROM_OUTSIDE: u32 = 90;

/// A picture in smaller and smaller copies, on its way to the graphics card.
struct Fresh { image: AssetId<Image>, size: (u32, u32), levels: Vec<Vec<u8>>, tries: u32 }
#[derive(Resource, Clone, Default)] pub struct Inbox(Arc<Mutex<Vec<Fresh>>>);
pub fn plug(app: &mut App) {
    let inbox = Inbox::default(); app.insert_resource(inbox.clone());
    if let Some(render) = app.get_sub_app_mut(RenderApp) { render.insert_resource(inbox).add_systems(Render, send.in_set(RenderSystems::PrepareResources)); }
}

struct Screen { /// A head-up display: glass one looks through, on which only the lines shine.
    clear: bool, canvas: Canvas, parts: Vec<usize>, picture: Picture, size: (u32, u32), painter: Option<Painter>, task: Option<Task<(Painter, Vec<Vec<u8>>)>>, age: u32 }
#[derive(Default)] pub struct Screens { all: Vec<Screen>, /// Screens, those with something on them, and places there were when the parts were last matched.
    known: (usize, usize, usize) }
impl Screens {
    /// The live picture on this part of the model, if it is a screen.
    pub fn on(&self, part: usize) -> Option<&Picture> { self.all.iter().find(|s| s.parts.contains(&part)).map(|s| &s.picture) }
    pub fn clear(&self, part: usize) -> bool { self.all.iter().any(|s| s.clear && s.parts.contains(&part)) }
}

fn levels(px: &[u8], (mut w, mut h): (u32, u32), clear: bool) -> Vec<Vec<u8>> {
    // Glass is black where nothing is drawn.
    let mut all = vec![px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2], if clear { p[0].max(p[1]).max(p[2]).saturating_mul(2) } else { 255 }]).collect::<Vec<u8>>()];
    while w.max(h) > 1 { all.push(halved(all.last().unwrap(), w, h, Kind::Colour)); (w, h) = ((w / 2).max(1), (h / 2).max(1)) }
    all
}

pub fn paint(mut hangar: NonSendMut<Hangar>, aircraft: Option<NonSend<fgsys::Aircraft>>, eye: Res<Eye>, inbox: Res<Inbox>, mut images: ResMut<Assets<Image>>, mut commands: Commands, mut surfaces: ResMut<Assets<Surface>>, mut computer: ResMut<common::Computer>) {
    let (Some(plane), Some(a)) = (&mut hangar.0, aircraft) else { return };
    let drawn = a.vm.screens.borrow(); let now = (drawn.len(), drawn.iter().filter(|c| !c.root.children().is_empty()).count(), drawn.iter().map(|c| c.places.borrow().len()).sum());
    if plane.screens.known != now {
        plane.screens.known = now; let mut found: Vec<Vec<usize>> = vec![];
        // Scripts that start afresh make new screens for the same glass; the newest one counts. Pictures larger than any screen are paint, which the model puts on by itself.
        for c in drawn.iter().rev().filter(|c| c.size().0 <= 2048) {
            let places = c.places.borrow(); let parts: Vec<usize> = (0..plane.model.parts.len()).filter(|&i| places.contains(&plane.model.parts[i].name)).collect();
            if parts.is_empty() || c.root.children().is_empty() { continue }
            debug!("screen {:?} of {:?} on parts {parts:?}, drawing {}", *places, c.size(), c.root.address());
            if let Some(s) = plane.screens.all.iter_mut().find(|s| s.parts == parts) { if !found.contains(&parts) { (s.canvas, s.age) = (c.clone(), u32::MAX / 2) } found.push(parts); continue } found.push(parts.clone());
            let size = c.size(); let size = (size.0.clamp(1, 2048), size.1.clamp(1, 2048)); let clear = places.iter().any(|p| p.starts_with("hud")); let black = levels(&vec![0; (size.0 * size.1 * 4) as usize], size, clear);
            let mut image = Image::new_uninit(Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
            image.texture_descriptor.mip_level_count = black.len() as u32; image.data = Some(black.concat());
            for &i in &parts { if !plane.waiting.contains(&i) { plane.waiting.push(i) } }
            plane.screens.all.push(Screen { clear, canvas: c.clone(), parts, picture: Picture { image: images.add(image), alpha: None }, size, painter: Some(Painter::default()), task: None, age: u32::MAX / 2 });
        }
        let parts: Vec<usize> = plane.screens.all.iter().flat_map(|s| s.parts.clone()).collect();
        for i in parts { if plane.drawn[i].is_some() { crate::restyle(plane, i, &mut commands, &mut surfaces) } }
    }
    // The captain's flight computer is shown on a page as well.
    let glass = plane.screens.all.iter().find(|s| s.canvas.places.borrow().iter().any(|p| p == "mcdu1.screen")).map(|s| s.picture.image.clone()); if computer.glass != glass { computer.glass = glass }
    for s in &mut plane.screens.all {
        s.age += 1; let Some(task) = &mut s.task else { continue };
        if let Some((painter, levels)) = block_on(poll_once(task)) { s.task = None; s.painter = Some(painter); inbox.0.lock().unwrap().push(Fresh { image: s.picture.image.id(), size: s.size, levels, tries: 0 }) }
    }
    let busy = plane.screens.all.iter().filter(|s| s.task.is_some()).count(); let shown = &plane.model.now;
    let mut next: Vec<&mut Screen> = plane.screens.all.iter_mut().filter(|s| s.painter.is_some() && s.canvas.changed() && (eye.inside || s.age > FROM_OUTSIDE || computer.open && computer.glass.as_ref() == Some(&s.picture.image)) && s.parts.iter().any(|&i| shown[i].visible)).collect();
    next.sort_by_key(|s| std::cmp::Reverse(s.age));
    for s in next.into_iter().take(AT_ONCE.saturating_sub(busy)) {
        let mut list = s.canvas.list(1.0); list.size = s.size; if s.age > u32::MAX / 2 { debug!("first picture for parts {:?}: {} shapes from {}", s.parts, list.items.len(), s.canvas.root.address()) } let mut painter = s.painter.take().unwrap(); let (size, clear) = (s.size, s.clear); s.age = 0;
        s.task = Some(AsyncComputeTaskPool::get().spawn(async move { let l = levels(painter.paint(&list), size, clear); (painter, l) }));
    }
}
/// Runs on the drawing side: copies new pictures into their textures.
fn send(inbox: Res<Inbox>, images: Res<RenderAssets<GpuImage>>, queue: Res<RenderQueue>) {
    inbox.0.lock().unwrap().retain_mut(|f| {
        let Some(on_card) = images.get(f.image) else { f.tries += 1; if f.tries == 300 { warn!("a screen has no texture on the card") } return f.tries < 300 };
        let (mut w, mut h) = f.size;
        for (i, level) in f.levels.iter().enumerate() {
            queue.write_texture(TexelCopyTextureInfo { texture: &on_card.texture, mip_level: i as u32, origin: Origin3d::ZERO, aspect: TextureAspect::All }, level, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn copies_get_smaller_down_to_one_dot() {
        let l = levels(&[10, 20, 30, 0].repeat(8 * 4), (8, 4), false); let through = levels(&[0, 200, 30, 255, 0, 0, 0, 255], (2, 1), true); assert_eq!((through[0][3], through[0][7]), (255, 0), "one looks through a head-up display between its lines"); assert_eq!(l.iter().map(|l| l.len() / 4).collect::<Vec<_>>(), [32, 8, 2, 1]); assert_eq!(l[0][..4], [10, 20, 30, 255]);
    }
}
