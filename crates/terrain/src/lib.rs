//! Draws the ground: a tree of map tiles, each a height grid with its aerial photo. Near the eye tiles are split into finer ones.
//! See docs/PLAN.md.
mod surface;
mod water;
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    platform::collections::{HashMap, HashSet},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use common::{Eye, Frame, Land, Loading, MapPos, Origin, Quality, Settings, Stage, Weather, geo::{self, Tile}, world::{self, CELLS, GROUND_ZOOM, Heights, Job, Photo}};
use bevy::{math::DVec3, tasks::{AsyncComputeTaskPool, Task, futures_lite::future}};
use surface::{Close, Extra, GroundMaterial};

/// The coarsest tiles: about 110 km wide in the Alps.
const ROOT_ZOOM: u8 = 8;
/// Coarse ground is drawn this far, so that the horizon is mountains and not an edge.
const REACH: f64 = 260_000.0;
/// Tiles turned into meshes and textures per frame; more would make the picture stutter.
const PER_FRAME: usize = 3;
/// Behind the loading screen nothing can stutter. Each step to finer ground waits for the one before, so few at a time would take most of a minute.
const PER_FRAME_LOADING: usize = 32;
/// Frames a tile is kept after it was last wanted.
const KEEP: u32 = 240;

pub struct TerrainPlugin;
impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(|m: On<common::Moved>, mut g: ResMut<Ground>| for n in g.nodes.values_mut() { n.centre = m.turn.point(n.centre) }).add_plugins(surface::SurfacePlugin).init_resource::<Ground>().add_systems(Update, (grow.run_if(resource_exists::<Land>), report.run_if(in_state(Stage::Loading))).chain().in_set(Frame::View));
    }
}

/// The tiles in memory.
#[derive(Resource, Default)]
pub struct Ground { nodes: HashMap<Tile, Node>, shown: HashSet<Tile>, frame: u32, /// Tiles the current view still waits for.
    pub waiting: usize }
impl Ground {
    /// Everything the current view asks for is drawn.
    pub fn settled(&self) -> bool { self.frame > 2 && self.waiting == 0 && !self.shown.is_empty() }
    /// Every lake and piece of sea in view is painted.
    pub fn washed(&self) -> bool { self.shown.iter().all(|t| self.nodes.get(t).is_none_or(|n| matches!(n.wet, Wet::Done))) }
    pub fn tiles(&self) -> usize { self.shown.len() }
}
struct Node { state: State, centre: DVec3, width: f64, used: u32, wet: Wet }
/// Water arrives after the ground is drawn: first the lakes and rivers of the map, then this tile's picture of them.
enum Wet { Asked(Vec<Job<Vec<world::Water>>>), Painting(Task<Option<Vec<u8>>>), Done }
enum State { Loading(Job<Heights>, Job<Photo>), Drawn(Entity), Failed, /// The network dropped it; it is asked for again after this frame.
    Again(u32) }

impl Node {
    fn new(tile: Tile, land: &Land, away: f32, frame: u32) -> Self {
        let (lat, lon) = tile.lat_lon(0.5, 0.5);
        Self { state: State::Loading(land.heights(tile, away), land.photo(tile, 1, away)), centre: geo::to_map(lat, lon, 1200.0), width: tile.width(), used: frame, wet: Wet::Asked(water::covering(tile).into_iter().map(|t| land.water(t, away + 20_000.0)).collect()) }
    }
    /// Metres from the eye to the nearest part of the tile, roughly.
    fn away(&self, eye: DVec3) -> f64 { (eye.distance(self.centre) - self.width * 0.7).max(0.0) }
}

/// Walks the tree from a root and collects the tiles to draw.
fn visit(g: &mut Ground, tile: Tile, eye: DVec3, reach: f64, land: &Land, show: &mut HashSet<Tile>) {
    let frame = g.frame;
    let node = g.nodes.entry(tile).or_insert_with(|| Node::new(tile, land, 0.0, frame));
    node.used = frame;
    let away = node.away(eye);
    match &node.state {
        State::Loading(h, p) => { g.waiting += 1; h.priority(away as f32); p.priority(away as f32); return }
        State::Failed | State::Again(_) => return,
        State::Drawn(_) => {}
    }
    if tile.z < GROUND_ZOOM && away < node.width * reach {
        let children = tile.children(); let (mut ready, mut failed) = (true, false);
        for c in children {
            let n = g.nodes.entry(c).or_insert_with(|| Node::new(c, land, away as f32, frame));
            n.used = frame;
            match &n.state {
                State::Drawn(_) => {}
                State::Failed | State::Again(_) => { failed = true; ready = false }
                State::Loading(h, p) => { let d = n.away(eye) as f32; h.priority(d); p.priority(d); g.waiting += 1; ready = false }
            }
        }
        if ready { for c in children { visit(g, c, eye, reach, land, show) } return }
        // Beyond the border the finest photos do not exist; the parent stays.
        if failed { for c in children { if let State::Loading(..) = g.nodes[&c].state { g.waiting -= 1 } } }
    }
    show.insert(tile);
}

#[allow(clippy::too_many_arguments)]
fn grow(mut g: ResMut<Ground>, eye: Res<Eye>, origin: Res<Origin>, land: Res<Land>, settings: Res<Settings>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, close: Res<Close>, weather: Res<Weather>, mut materials: ResMut<Assets<GroundMaterial>>, skins: Query<&MeshMaterial3d<GroundMaterial>>, mut seen: Query<&mut Visibility>, stage: Option<Res<bevy::state::state::State<Stage>>>) {
    let hurry = stage.is_some_and(|s| *s.get() == Stage::Loading);
    let g = &mut *g; g.frame += 1; g.waiting = 0;
    // Tiles that have arrived, nearest first.
    let mut arrived: Vec<(Tile, f64)> = g.nodes.iter().filter(|(_, n)| matches!(&n.state, State::Loading(h, p) if h.poll().is_some() && p.poll().is_some())).map(|(t, n)| (*t, n.away(eye.pos) + if t.z == ROOT_ZOOM { -1e9 } else { 0.0 })).collect();
    arrived.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (tile, _) in arrived.into_iter().take(if hurry { PER_FRAME_LOADING } else { PER_FRAME }) {
        let n = g.nodes.get_mut(&tile).unwrap();
        let State::Loading(h, p) = &n.state else { continue };
        n.state = match (h.poll(), p.poll()) {
            (Some(Ok(h)), Some(Ok(p))) => {
                let (lat, lon) = tile.lat_lon(0.5, 0.5); n.centre = geo::to_map(lat, lon, (h.min + h.max) as f64 / 2.0);
                let base = StandardMaterial { base_color_texture: Some(images.add(picture(&p))), perceptual_roughness: 1.0, reflectance: 0.2, ..default() };
                let material = GroundMaterial { base, extension: Extra::new(tile, &weather, &close) };
                State::Drawn(commands.spawn((Name::new(format!("ground {}/{}/{}", tile.z, tile.x, tile.y)), Mesh3d(meshes.add(shape(&h, n.centre))), MeshMaterial3d(materials.add(material)), MapPos(n.centre), common::Steady, Transform::from_translation(origin.render(n.centre)), Visibility::Hidden)).id())
            }
            (h, p) => { let (h, p) = (h.and_then(Result::err), p.and_then(Result::err)); let dropped = [&h, &p].into_iter().flatten().any(|e| e.contains(world::BROKEN)); if tile.z <= 12 { warn!("ground {tile:?}: {}", h.or(p).unwrap_or_default()) } if dropped { State::Again(g.frame + 600) } else { State::Failed } }
        };
    }
    let mut hands = 2;
    for (tile, n) in &mut g.nodes {
        let State::Drawn(e) = n.state else { continue };
        match &mut n.wet {
            Wet::Asked(jobs) if hands > 0 && jobs.iter().all(|j| j.poll().is_some()) => {
                // What the network dropped is asked for again, or a square of the sea would stay a photo for good.
                if jobs.iter().any(|j| matches!(j.poll(), Some(Err(e)) if e.contains(world::BROKEN))) { let away = n.away(eye.pos) as f32; n.wet = Wet::Asked(water::covering(*tile).into_iter().map(|t| land.water(t, away + 20_000.0)).collect()); continue }
                let all: Vec<_> = jobs.iter().filter_map(|j| j.poll()?.ok()).filter(|w| !w.is_empty()).collect(); let tile = *tile; hands -= 1;
                n.wet = if all.is_empty() { Wet::Done } else { Wet::Painting(AsyncComputeTaskPool::get().spawn(async move { water::paint(tile, all.iter().flat_map(|w| w.iter())) })) };
            }
            Wet::Painting(task) => if let Some(mask) = future::block_on(future::poll_once(task)) {
                if let (Some(mask), Ok(skin)) = (mask, skins.get(e)) && let Some(mut m) = materials.get_mut(&skin.0) { m.extension.water = images.add(water::picture(mask)) }
                n.wet = Wet::Done;
            },
            _ => {}
        }
    }
    let reach = match settings.terrain { Quality::Low => 0.7, Quality::Medium => 1.0, Quality::High => 1.5, Quality::Ultra => 2.2 };
    let (lat, lon, _) = geo::from_map(eye.pos); let (x, y) = Tile::units(lat, lon, ROOT_ZOOM); let wide = Tile::at(lat, lon, ROOT_ZOOM).width(); let n = (REACH / wide).ceil() as i64;
    let mut show = HashSet::default();
    for j in -n..=n { for i in -n..=n {
        let (tx, ty) = (x.floor() as i64 + i, y.floor() as i64 + j); let gap = |p: f64, t: i64| (t as f64 - p).max(p - t as f64 - 1.0).max(0.0);
        if (0..1 << ROOT_ZOOM).contains(&tx) && (0..1 << ROOT_ZOOM).contains(&ty) && gap(x, tx).hypot(gap(y, ty)) * wide < REACH { visit(g, Tile { z: ROOT_ZOOM, x: tx as u32, y: ty as u32 }, eye.pos, reach, &land, &mut show) }
    } }
    // The tree grows a level at a time. Asking for the ground right below at every level at once spares a new place seven waits in a row.
    for z in ROOT_ZOOM + 2..=GROUND_ZOOM {
        let c = Tile::at(lat, lon, z); let wide = c.width();
        for t in (-1..=1).flat_map(|j| (-1..=1).map(move |i| Tile { z, x: c.x.wrapping_add_signed(i), y: c.y.wrapping_add_signed(j) })) {
            let n = g.nodes.entry(t).or_insert_with(|| Node::new(t, &land, 0.0, g.frame)); if n.away(eye.pos) < wide * 2.0 * reach { n.used = g.frame }
        }
    }
    let entity = |g: &Ground, t: &Tile| match g.nodes.get(t) { Some(Node { state: State::Drawn(e), .. }) => Some(*e), _ => None };
    for (t, v) in g.shown.difference(&show).map(|t| (t, Visibility::Hidden)).chain(show.iter().map(|t| (t, Visibility::Inherited))) {
        if let Some(e) = entity(g, t) { if let Ok(mut now) = seen.get_mut(e) { now.set_if_neq(v); } else { commands.entity(e).insert(v); } }
    }
    g.shown = show;
    let frame = g.frame;
    g.nodes.retain(|_, n| { let keep = frame - n.used < KEEP && !matches!(n.state, State::Again(at) if frame > at); if let (false, State::Drawn(e)) = (keep, &n.state) { commands.entity(*e).despawn() } keep });
}
/// Coarser ground is drawn until the finer arrives, so a slow network only makes the first minutes less sharp: nobody waits longer than PATIENCE.
fn report(g: Res<Ground>, mut loading: ResMut<Loading>, mut most: Local<usize>, mut since: Local<Option<std::time::Instant>>) {
    const PATIENCE: f32 = 45.0;
    // Zero stands for a flight that has only just been asked for.
    if loading.0.get("terrain").is_none_or(|v| v.0 == 0.0) { *most = 0; *since = None }
    let late = since.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f32() > PATIENCE;
    if g.waiting == 0 && !g.settled() && !late { return loading.report("terrain", 0.01, "Land and water") }
    *most = (*most).max(g.waiting);
    if late && !g.settled() && loading.0.get("terrain").is_some_and(|v| v.0 < 1.0) { info!("still waiting for {} tiles of ground; the rest comes in flight", g.waiting) }
    let done = if g.settled() || late { 1.0 } else { (0.95 * (1.0 - g.waiting as f32 / *most as f32)).max(0.01) };
    loading.report("terrain", done, "Land and water");
}

/// The height grid as triangles around `centre`, cut as [`common::world::Heights`] describes, with a rim hanging down to hide cracks.
fn shape(h: &Heights, centre: DVec3) -> Mesh {
    const N: usize = CELLS + 1;
    let point = |i: usize, j: usize, drop: f64| { let (lat, lon) = h.tile.lat_lon(i as f64 / CELLS as f64, j as f64 / CELLS as f64); (geo::to_map(lat, lon, h.h[j * N + i] as f64 - drop) - centre).as_vec3() };
    let mut at: Vec<Vec3> = (0..N * N).map(|k| point(k % N, k / N, 0.0)).collect();
    let mut normal: Vec<Vec3> = (0..N * N).map(|k| {
        let (i, j) = (k % N, k / N);
        (at[(j + 1).min(CELLS) * N + i] - at[j.saturating_sub(1) * N + i]).cross(at[j * N + (i + 1).min(CELLS)] - at[j * N + i.saturating_sub(1)]).normalize_or(Vec3::Y)
    }).collect();
    // The second pair carries the height above the sea, which the map's curve hides from the shader.
    let mut height: Vec<[f32; 2]> = h.h.iter().map(|&h| [h, 0.0]).collect();
    let mut uv: Vec<[f32; 2]> = (0..N * N).map(|k| [(k % N) as f32 / CELLS as f32, (k / N) as f32 / CELLS as f32]).collect();
    let mut tri: Vec<u32> = Vec::with_capacity(CELLS * CELLS * 6 + CELLS * 24);
    for j in 0..CELLS { for i in 0..CELLS { let nw = (j * N + i) as u32; let (ne, sw, se) = (nw + 1, nw + N as u32, nw + N as u32 + 1); tri.extend([nw, sw, se, nw, se, ne]) } }
    // Round the edge: down the west side, along the south, up the east, back along the north.
    let edge: Vec<(usize, usize)> = (0..CELLS).map(|k| (0, k)).chain((0..CELLS).map(|k| (k, CELLS))).chain((0..CELLS).map(|k| (CELLS, CELLS - k))).chain((0..CELLS).map(|k| (CELLS - k, 0))).collect();
    let (first, drop) = (at.len() as u32, h.tile.width() * 0.03);
    for &(i, j) in &edge { at.push(point(i, j, drop)); normal.push(normal[j * N + i]); uv.push(uv[j * N + i]); height.push(height[j * N + i]) }
    for k in 0..edge.len() {
        let top = |k: usize| { let (i, j) = edge[k % edge.len()]; (j * N + i) as u32 }; let low = |k: usize| first + (k % edge.len()) as u32;
        tri.extend([top(k), low(k), top(k + 1), top(k + 1), low(k), low(k + 1)]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv).with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, height).with_inserted_indices(Indices::U32(tri))
}
/// The photo with all its smaller versions, without which distant ground would flicker.
fn picture(p: &Photo) -> Image {
    let (mut size, mut level, mut all, mut levels) = (p.size as usize, p.rgba.clone(), p.rgba.clone(), 1);
    while size > 1 {
        let half = size / 2; let mut next = vec![255u8; half * half * 4];
        for y in 0..half { for x in 0..half { for c in 0..3 {
            let v = |i: usize, j: usize| level[((y * 2 + j) * size + x * 2 + i) * 4 + c] as u32;
            next[(y * half + x) * 4 + c] = ((v(0, 0) + v(1, 0) + v(0, 1) + v(1, 1) + 2) / 4) as u8;
        } } }
        all.extend_from_slice(&next); level = next; size = half; levels += 1;
    }
    let mut image = Image::new_uninit(Extent3d { width: p.size, height: p.size, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = levels; image.data = Some(all);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::ClampToEdge, address_mode_v: ImageAddressMode::ClampToEdge, anisotropy_clamp: 16, ..ImageSamplerDescriptor::linear() });
    image
}
