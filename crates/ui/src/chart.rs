//! The relief chart: decoding its pictures, drawing it, and everything that is pinned on it.
use crate::{act::{Act, Desk, Screen, airfield, start_place}, style::*};
use bevy::{asset::RenderAssetUsages, prelude::*, render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat}, shader::ShaderRef, ui::UiTransform};
use common::{Flight, Setup, Start, Sun, geo, sim, world};
use std::sync::{Mutex, mpsc::{Receiver, channel}};

/// Pixels of the detailed sheets along one map tile, and the zoom of those tiles. Views measure in them.
const PER_TILE: f64 = 64.0;
const ZOOM: u8 = 13;
/// The sheets, by their folders. The first shows the whole map, the others lie on top of it.
const SHEETS: [&str; 7] = ["europe", "wide", ".", "nl", "corsica", "balearics", "ch"];
/// Metres per interface unit beyond which the overview is as good.
const COARSE: f64 = 700.0;

/// A place on the chart and how many metres one interface unit covers there.
#[derive(Clone, Copy, PartialEq, Debug)] pub struct View { pub lat: f64, pub lon: f64, pub scale: f64 }
impl View {
    pub fn zoom(&mut self, steps: f64) { self.scale = (self.scale * 1.35f64.powf(-steps)).clamp(8.0, 2_200.0) }
    fn metres_per_pixel(lat: f64) -> f64 { 40_075_016.7 * lat.to_radians().cos() / (1u64 << ZOOM) as f64 / PER_TILE }
    /// Where a place is, in interface units right of and below the centre.
    pub fn at(&self, lat: f64, lon: f64) -> Vec2 {
        let (a, b) = (geo::Tile::units(self.lat, self.lon, ZOOM), geo::Tile::units(lat, lon, ZOOM)); let k = PER_TILE * Self::metres_per_pixel(self.lat) / self.scale;
        Vec2::new(((b.0 - a.0) * k) as f32, ((b.1 - a.1) * k) as f32)
    }
    /// The place that is `p` units from the centre.
    pub fn place(&self, p: Vec2) -> (f64, f64) {
        let a = geo::Tile::units(self.lat, self.lon, ZOOM); let k = PER_TILE * Self::metres_per_pixel(self.lat) / self.scale;
        geo::Tile { z: ZOOM, x: 0, y: 0 }.lat_lon(a.0 + p.x as f64 / k, a.1 + p.y as f64 / k)
    }
    /// Shifted just far enough that a window of this size shows no empty paper beyond the sheet, given in map tiles as left, top, width, height.
    fn inside(self, size: Vec2, sheet: [f64; 4]) -> Self {
        let k = PER_TILE * Self::metres_per_pixel(self.lat) / self.scale; let c = geo::Tile::units(self.lat, self.lon, ZOOM);
        let keep = |at: f64, half: f64, from: f64, long: f64| if half * 2.0 >= long { from + long * 0.5 } else { at.clamp(from + half, from + long - half) };
        let (x, y) = (keep(c.0, size.x as f64 / k * 0.5, sheet[0], sheet[2]), keep(c.1, size.y as f64 / k * 0.5, sheet[1], sheet[3]));
        if (x, y) == c || sheet[2] <= 0.0 { return self }
        let (lat, lon) = geo::Tile { z: ZOOM, x: 0, y: 0 }.lat_lon(x, y); Self { lat, lon, ..self }
    }
    /// Moves by so many units, but not off the map.
    pub fn slide(&mut self, by: Vec2) { let (lat, lon) = self.place(by); let [s, w, n, e] = geo::MAP; (self.lat, self.lon) = (lat.clamp(s, n), lon.clamp(w, e)) }
}

/// What the flight has done so far.
#[derive(Resource, Default)] pub struct Track { pub points: Vec<(f64, f64)>, pub metres: f64, pub seconds: f64, pub highest_ft: f64, pub fastest_kt: f64, /// Grows when old points were thinned out, so that maps draw the line afresh.
    thinned: u32 }
impl Track {
    pub fn begin(&mut self) { *self = Self { thinned: self.thinned + 1, ..default() } }
    pub fn note(&mut self, f: &Flight, dt: f64) {
        if f.lat == 0.0 && f.lon == 0.0 { return }
        self.seconds += dt; self.metres += f.gs_kt * 0.514444 * dt; self.highest_ft = self.highest_ft.max(f.alt_ft); self.fastest_kt = self.fastest_kt.max(f.ias_kt);
        let here = (f.lat, f.lon);
        if self.points.last().is_none_or(|&p| geo::distance_bearing(p, here).0 > 120.0) { self.points.push(here) }
        if self.points.len() > 500 { let mut i = 0; self.points.retain(|_| { i += 1; i % 2 == 1 || i > 400 }); self.thinned += 1 }
    }
}
pub fn record(mut track: ResMut<Track>, flight: Res<Flight>, paused: Res<common::Paused>, time: Res<Time>) { if !paused.0 && flight.crashed.is_none() { track.note(&flight, time.delta_secs_f64()) } }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which { /// The small one on the first leaf, around the start or the aircraft.
    Strip, /// To choose an airfield on.
    Field, /// In flight.
    Knee, /// Behind the loading page.
    Wide }
/// A node that shows the chart.
#[derive(Component, Clone, Copy)] pub struct MapView(pub Which);
/// What is pinned on a map was laid out for this view.
#[derive(Component, Default)] pub struct Pins { view: Option<View>, size: Vec2, track: usize, thinned: u32, plane: bool, field: String }
/// Something at a place on the map; `turn` in degrees clockwise.
#[derive(Component)] pub struct Pin { lat: f64, lon: f64, turn: f32 }
/// The aircraft on the map.
#[derive(Component)] pub struct Plane;

#[derive(Clone, Copy, Default, ShaderType, Debug, PartialEq)] pub struct Sheet { place: Vec4, look: Vec4, grid: Vec4 }
#[derive(AsBindGroup, Asset, TypePath, Clone, Default)]
pub struct ChartMaterial {
    #[uniform(0)] sheet: Sheet,
    #[texture(1, sample_type = "float", filterable = false)] relief: Option<Handle<Image>>,
    #[texture(2)] #[sampler(3)] cover: Option<Handle<Image>>,
    #[texture(4)] lines: Option<Handle<Image>>,
}
impl UiMaterial for ChartMaterial { fn fragment_shader() -> ShaderRef { "shaders/ui/chart.wesl".into() } }

#[derive(serde::Deserialize, Clone)] pub struct Place { pub name: String, pub kind: String, pub lat: f64, pub lon: f64, pub ele: Option<f64> }
#[derive(serde::Deserialize, Default)] struct Names { x0: f64, y0: f64, width: f64, height: f64, #[serde(default = "fine")] per: f64, #[serde(default)] places: Vec<Place> }
fn fine() -> f64 { PER_TILE }
impl Names {
    /// Left, top, width and height in map tiles.
    fn tiles(&self) -> [f64; 4] { [self.x0, self.y0, self.width / self.per, self.height / self.per] }
    fn holds(&self, x: f64, y: f64) -> bool { let t = self.tiles(); (t[0]..t[0] + t[2]).contains(&x) && (t[1]..t[1] + t[3]).contains(&y) }
}

/// One sheet's pictures, and its heights at a quarter of the resolution, for the section through the weather.
struct Paper { relief: Handle<Image>, cover: Handle<Image>, lines: Handle<Image>, names: Names, coarse: Vec<f32>, wide: usize }
/// The chart's sheets, in the order of [`SHEETS`], and all names on them.
#[derive(Resource, Default)]
pub struct Atlas { sheets: Vec<Paper>, places: Vec<Place> }
impl Atlas {
    pub fn ready(&self) -> bool { !self.sheets.is_empty() }
    pub fn places(&self) -> &[Place] { &self.places }
    /// The detailed sheets around a place, or else the overview, as left, top, width, height in map tiles.
    fn around(&self, lat: f64, lon: f64) -> [f64; 4] { let (x, y) = geo::Tile::units(lat, lon, ZOOM); self.sheets.iter().skip(1).find(|s| s.names.holds(x, y)).or(self.sheets.first()).map_or([0.0; 4], |s| s.names.tiles()) }
    /// Metres above the sea.
    pub fn height(&self, lat: f64, lon: f64) -> Option<f32> {
        let (x, y) = geo::Tile::units(lat, lon, ZOOM);
        self.sheets.iter().skip(1).chain(self.sheets.first()).filter(|s| s.names.holds(x, y)).find_map(|s| { let k = s.names.per / 4.0; s.coarse.get(((y - s.names.y0) * k) as usize * s.wide + ((x - s.names.x0) * k) as usize).copied() })
    }
}
struct Decoded { relief: Image, cover: Image, lines: Image, names: Names, coarse: Vec<f32>, wide: usize }
#[derive(Resource)] pub struct Decoding(Mutex<Receiver<Result<Vec<Decoded>, String>>>);
/// Decodes the pictures away from the frame loop.
pub fn begin(mut commands: Commands) {
    let (tx, rx) = channel(); commands.insert_resource(Decoding(Mutex::new(rx)));
    std::thread::spawn(move || { let _ = tx.send(SHEETS.iter().map(|s| decode(s).map_err(|e| format!("{s}: {e}"))).collect()); });
}
fn decode(folder: &str) -> Result<Decoded, Box<dyn std::error::Error>> {
    let dir = sim::root().join("assets/ui").join(folder); let open = |n: &str| image::open(dir.join(n));
    let names: Names = serde_json::from_slice(&std::fs::read(dir.join("places.json"))?)?;
    let relief = open("relief.png")?.to_rgb8(); let (w, h) = relief.dimensions();
    // The picture holds decimetres in two channels.
    let metres: Vec<f32> = relief.pixels().map(|p| (p[0] as f32 * 256.0 + p[1] as f32) / 10.0).collect();
    let levels = pyramid(metres, w as usize, h as usize, 1);
    let bytes = levels.iter().flat_map(|l| l.0.iter().flat_map(|v| v.to_le_bytes())).collect();
    let picture = |n: &str| -> Result<Image, Box<dyn std::error::Error>> {
        let p = open(n)?.to_rgba8(); let (w, h) = p.dimensions();
        let levels = pyramid(p.into_raw().into_iter().map(f32::from).collect(), w as usize, h as usize, 4);
        Ok(texture(w, h, levels.iter().flat_map(|l| l.0.iter().map(|v| v.round() as u8)).collect(), TextureFormat::Rgba8Unorm))
    };
    let (coarse, wide) = (levels[2].0.clone(), levels[2].1);
    Ok(Decoded { relief: texture(w, h, bytes, TextureFormat::R32Float), cover: picture("cover.png")?, lines: picture("lines.png")?, names, coarse, wide })
}
/// The picture and five halvings of it, each with its width.
fn pyramid(full: Vec<f32>, w: usize, h: usize, channels: usize) -> Vec<(Vec<f32>, usize)> {
    let mut out = vec![(full, w)]; let (mut w, mut h) = (w, h);
    for _ in 0..5 {
        let above = &out[out.len() - 1].0; let (nw, nh) = (w / 2, h / 2); let mut next = Vec::with_capacity(nw * nh * channels);
        for y in 0..nh { for x in 0..nw { for c in 0..channels { let v = |i: usize, j: usize| above[((y * 2 + j) * w + x * 2 + i) * channels + c]; next.push((v(0, 0) + v(1, 0) + v(0, 1) + v(1, 1)) * 0.25) } } }
        out.push((next, nw)); (w, h) = (nw, nh);
    }
    out
}
fn texture(w: u32, h: u32, data: Vec<u8>, format: TextureFormat) -> Image {
    let mut i = Image::new_uninit(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.mip_level_count = 6; i.data = Some(data);
    i.sampler = bevy::image::ImageSampler::linear(); i
}
/// Takes over the pictures once they are decoded.
pub fn arrive(decoding: Option<Res<Decoding>>, mut commands: Commands, mut atlas: ResMut<Atlas>, mut images: ResMut<Assets<Image>>, mut pins: Query<&mut Pins>) {
    let Some(d) = decoding else { return };
    let Ok(got) = d.0.lock().unwrap().try_recv() else { return };
    commands.remove_resource::<Decoding>();
    match got {
        Ok(all) => {
            let mut a = Atlas::default();
            for mut d in all {
                // Cities stand on the overview and on a sheet of their own, sometimes under two names.
                for p in std::mem::take(&mut d.names.places) { if p.kind != "town" || !a.places.iter().any(|q: &Place| q.kind == "town" && (q.lat - p.lat).abs() < 0.03 && (q.lon - p.lon).abs() < 0.04 && (q.lat - p.lat).hypot((q.lon - p.lon) * 0.7) * 111.0 < 3.0) { a.places.push(p) } }
                a.sheets.push(Paper { relief: images.add(d.relief), cover: images.add(d.cover), lines: images.add(d.lines), names: d.names, coarse: d.coarse, wide: d.wide });
            }
            *atlas = a; for mut p in &mut pins { p.view = None }
        }
        Err(e) => warn!("the chart cannot be shown: {e}"),
    }
}

/// What a map shows now.
fn view(which: Which, size: Vec2, atlas: &Atlas, desk: &Desk, setup: &Setup, flight: &Flight) -> View {
    let aloft = matches!(desk.screen, Screen::Paused | Screen::Over | Screen::Landed); let sheet = |lat, lon| atlas.around(lat, lon);
    match which {
        Which::Strip => { let (lat, lon) = if aloft { (flight.lat, flight.lon) } else { let p = start_place(setup); (p.0, p.1) }; View { lat, lon, scale: 40.0 }.inside(size, sheet(lat, lon)) }
        Which::Wide => { let p = start_place(setup); View { lat: p.0, lon: p.1, scale: 38.0 }.inside(size, sheet(p.0, p.1)) }
        Which::Field => desk.field, Which::Knee => desk.knee,
    }
}
/// The map in flight goes with the aircraft until the player drags it away.
pub fn follow(mut desk: ResMut<Desk>, flight: Res<Flight>) { if desk.following && desk.screen == Screen::Map && (flight.lat, flight.lon) != (0.0, 0.0) { (desk.knee.lat, desk.knee.lon) = (flight.lat, flight.lon) } }

/// The picture of one sheet, by its number.
#[derive(Component, Clone, Copy)] pub struct Drawn(usize);
/// Keeps the picture of each map at its view.
#[allow(clippy::too_many_arguments)]
pub fn draw(maps: Query<(&MapView, &ComputedNode)>, mut sheets: Query<(&Drawn, &ChildOf, &mut MaterialNode<ChartMaterial>, &mut Visibility)>, mut materials: ResMut<Assets<ChartMaterial>>, atlas: Res<Atlas>, desk: Res<Desk>, setup: Res<Setup>, flight: Res<Flight>, sun: Option<Res<Sun>>) {
    for (n, parent, material, mut seen) in &mut sheets {
        let Ok((m, node)) = maps.get(parent.0) else { continue }; let Some(paper) = atlas.sheets.get(n.0) else { continue };
        let size = node.size * node.inverse_scale_factor; let v = view(m.0, size, &atlas, &desk, &setup, &flight); let unit = 1.0 / node.inverse_scale_factor.max(1e-3) as f64;
        let place = |lat, lon| { let (x, y) = geo::Tile::units(lat, lon, ZOOM); ((x - paper.names.x0) * paper.names.per, (y - paper.names.y0) * paper.names.per) };
        let (c, m0) = (place(v.lat, v.lon), v.scale / unit); let k = m0 / View::metres_per_pixel(v.lat) * paper.names.per / PER_TILE;
        let half = size.as_dvec2() * unit * k * 0.5; let on = c.0 + half.x > 0.0 && c.1 + half.y > 0.0 && c.0 - half.x < paper.names.width && c.1 - half.y < paper.names.height;
        let show = if n.0 == 0 || on && v.scale < COARSE { Visibility::Inherited } else { Visibility::Hidden }; seen.set_if_neq(show); if show == Visibility::Hidden { continue }
        // Contour lines never closer than the scale can carry; grid lines every ten minutes, or every degree or five.
        let every = [20.0, 50.0, 100.0, 200.0, 500.0].into_iter().find(|i| *i >= 3.5 * v.scale.min(COARSE * 0.2)).unwrap_or(500.0);
        let net = if v.scale < 260.0 { 1.0 / 6.0 } else if v.scale < 1_300.0 { 1.0 } else { 5.0 };
        let (gy, gx) = ((v.lat / 5.0).floor() * 5.0, (v.lon / 5.0).floor() * 5.0); let (gy, gx) = if net < 1.0 { ((v.lat * 2.0).floor() / 2.0, v.lon.floor()) } else { (gy, gx) }; let (g, h) = (place(gy, gx), place(gy + net, gx + net));
        let night = if m.0 == Which::Knee { sun.as_ref().map_or(0.0, |s| s.night * 0.6) } else { 0.0 };
        let sheet = Sheet { place: Vec4::new(c.0 as f32, c.1 as f32, k as f32, every as f32), look: Vec4::new(m0 as f32, night, unit as f32, if n.0 == 0 { 0.0 } else { 1.0 }), grid: Vec4::new(g.0 as f32, g.1 as f32, (h.0 - g.0) as f32, (g.1 - h.1) as f32) };
        if materials.get(&material.0).is_some_and(|x| x.sheet == sheet && x.relief.as_ref() == Some(&paper.relief)) { continue }
        if let Some(mut x) = materials.get_mut(&material.0) { *x = ChartMaterial { sheet, relief: Some(paper.relief.clone()), cover: Some(paper.cover.clone()), lines: Some(paper.lines.clone()) } }
    }
}

/// A map with the layer its symbols and names go on.
pub fn map(p: &mut ChildSpawnerCommands, materials: &mut Assets<ChartMaterial>, which: Which, node: Node) {
    p.spawn((MapView(which), Node { overflow: Overflow::clip(), ..node })).with_children(|p| {
        // The layer comes first, where `pin` looks for it, and lies on top.
        p.spawn((Pins::default(), ZIndex(1), Node { position_type: PositionType::Absolute, left: percent(50), top: percent(50), width: px(0), height: px(0), ..default() }));
        for n in 0..SHEETS.len() { p.spawn((Drawn(n), MaterialNode(materials.add(ChartMaterial::default())), if n == 0 { Visibility::Inherited } else { Visibility::Hidden }, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() })); }
    });
}
fn spot(lat: f64, lon: f64, v: &View, turn: f32) -> (Pin, UiTransform) { (Pin { lat, lon, turn }, stand(v, lat, lon, turn)) }
fn stand(v: &View, lat: f64, lon: f64, turn: f32) -> UiTransform { let at = v.at(lat, lon); UiTransform { translation: Val2::px(at.x, at.y), rotation: Rot2::degrees(turn), ..default() } }
fn centred(w: f32, h: f32) -> Node { Node { position_type: PositionType::Absolute, width: px(w), height: px(h), left: px(-w * 0.5), top: px(-h * 0.5), ..default() } }

/// Lays out symbols, names and the track again when the scale changed or the map moved far, and otherwise only moves them.
#[allow(clippy::too_many_arguments)]
pub fn pin(mut commands: Commands, maps: Query<(&MapView, &ComputedNode, &Children)>, mut layers: Query<&mut Pins>, mut pins: Query<(&Pin, &mut UiTransform, &ChildOf), Without<Plane>>, mut planes: Query<(&mut UiTransform, &ChildOf), With<Plane>>, fonts: Res<Fonts>, atlas: Res<Atlas>, desk: Res<Desk>, setup: Res<Setup>, flight: Res<Flight>, track: Res<Track>) {
    for (m, node, children) in &maps {
        let size = node.size * node.inverse_scale_factor; let v = view(m.0, size, &atlas, &desk, &setup, &flight);
        let Some(&layer) = children.first() else { continue }; let Ok(mut p) = layers.get_mut(layer) else { continue };
        if size.x < 1.0 { continue }
        let aloft = !matches!(desk.screen, Screen::Menu | Screen::Loading | Screen::Field);
        let plane = if aloft { (flight.lat, flight.lon, flight.heading) } else { start_place(&setup) };
        let moved = p.view.is_none_or(|o| o.scale != v.scale || o.at(v.lat, v.lon).abs().cmpgt(size * 0.3).any());
        let shown = aloft || matches!(setup.start, Start::Air { .. } | Start::Final { .. });
        if moved || p.size != size || p.thinned != track.thinned || p.plane != shown || p.field != desk.airfield {
            *p = Pins { view: Some(v), size, track: 0, thinned: track.thinned, plane: shown, field: desk.airfield.clone() };
            commands.entity(layer).despawn_related::<Children>();
            commands.entity(layer).with_children(|l| lay(l, &fonts, &atlas, &desk, &v, size, m.0, shown.then_some(plane), aloft));
        } else {
            for (pin, mut t, parent) in &mut pins { if parent.0 == layer { let n = stand(&v, pin.lat, pin.lon, pin.turn); if t.translation != n.translation { *t = n } } }
            for (mut t, parent) in &mut planes { if parent.0 == layer { let n = stand(&v, plane.0, plane.1, plane.2 as f32); if *t != n { *t = n } } }
        }
        if aloft && track.points.len() > p.track + 1 {
            let first = p.track;
            commands.entity(layer).with_children(|l| for w in track.points[first..].windows(2) {
                let (a, b) = (v.at(w[0].0, w[0].1), v.at(w[1].0, w[1].1)); let d = b - a; if d.length() < 0.01 { continue }
                let (lat, lon) = ((w[0].0 + w[1].0) * 0.5, (w[0].1 + w[1].1) * 0.5);
                l.spawn((spot(lat, lon, &v, d.y.atan2(d.x).to_degrees()), centred(d.length() + 1.5, 3.0), BackgroundColor(MAGENTA), ZIndex(-1)));
            });
            p.track = track.points.len() - 1;
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn lay(l: &mut ChildSpawnerCommands, f: &Fonts, atlas: &Atlas, desk: &Desk, v: &View, size: Vec2, which: Which, plane: Option<(f64, f64, f64)>, aloft: bool) {
    let mut taken: Vec<Rect> = Vec::new();
    // Half as much again on each side, for moving the map without laying out anew.
    let near = |p: Vec2| p.x.abs() < size.x * 0.85 && p.y.abs() < size.y * 0.85;
    let mut name = |l: &mut ChildSpawnerCommands, lat: f64, lon: f64, words: &str, big: f32, colour: Color, sign: bool, away: f32, must: bool| -> bool {
        let at = v.at(lat, lon); let wide = words.chars().count() as f32 * big * if sign { 0.5 } else { 0.62 };
        let r = Rect::new(at.x - away, at.y - big * 0.75, at.x + away + wide + 6.0, at.y + big * 0.75);
        if !must && taken.iter().any(|t| !t.intersect(r).is_empty()) { return false }
        taken.push(r);
        let node = Node { position_type: PositionType::Absolute, left: px(away), top: px(-big * 0.7), ..default() }; let shine = TextShadow { offset: Vec2::new(0.8, 0.8), color: PAPER.with_alpha(0.9) };
        if sign { l.spawn((spot(lat, lon, v, 0.0), f.sign(words, big, colour), TextLayout::no_wrap(), node, shine)); } else { l.spawn((spot(lat, lon, v, 0.0), f.text(words, big, colour), TextLayout::no_wrap(), node, shine)); }
        true
    };
    // Airfields go first: they are what the map is for.
    let chosen = airfield(&desk.airfield).map(|(i, _)| i);
    let mut fields: Vec<_> = world::airports().iter().enumerate().filter(|(_, a)| near(v.at(a.lat, a.lon))).collect(); fields.sort_by_key(|(i, _)| Some(*i) != chosen);
    for (i, a) in &fields {
        let on = Some(*i) == chosen && !aloft; name(l, a.lat, a.lon, &a.name, if on { 21.0 } else { 17.0 }, MAGENTA_DARK, true, 14.0, on);
        let turn = a.runways.first().map_or(0.0, |r| geo::distance_bearing((r.ends[0].0, r.ends[0].1), (r.ends[1].0, r.ends[1].1)).1 as f32);
        let r = if on { 11.0 } else { 9.0 };
        let mut e = l.spawn((spot(a.lat, a.lon, v, turn), Node { border: UiRect::all(px(2)), border_radius: BorderRadius::MAX, justify_content: JustifyContent::Center, ..centred(r * 2.0, r * 2.0) }, BorderColor::all(MAGENTA), BackgroundColor(if on { MAGENTA } else { PAPER })));
        e.with_child((Node { width: px(3), height: px(r * 2.0 + 5.0), top: px(-4.5), ..default() }, BackgroundColor(if on { PAPER } else { MAGENTA })));
        if which == Which::Field { e.insert(Press { act: Act::Visit(*i), look: Look::Symbol(on) }); }
    }
    let mut room = (size.x * size.y / 14_000.0) as i32;
    for p in &atlas.places {
        if room <= 0 { break }
        if !near(v.at(p.lat, p.lon)) { continue }
        let done = if p.kind == "town" { name(l, p.lat, p.lon, &p.name, 15.0, INK, false, 0.0, false) } else {
            let words = p.ele.map_or(p.name.clone(), |e| format!("{} {e:.0}", p.name)); let ok = name(l, p.lat, p.lon, &words, 14.0, FAINT, false, 7.0, false);
            if ok { l.spawn((spot(p.lat, p.lon, v, 45.0), centred(5.0, 5.0), BackgroundColor(FAINT))); }
            ok
        };
        if done { room -= 1 }
    }
    if let Some(at) = plane { aeroplane(l, v, at) }
}
/// The aircraft from above, in ink with a paper edge.
fn aeroplane(l: &mut ChildSpawnerCommands, v: &View, at: (f64, f64, f64)) {
    l.spawn((Plane, stand(v, at.0, at.1, at.2 as f32), centred(30.0, 30.0), ZIndex(2))).with_children(|p| for edge in [2.0, 0.0] {
        for (x, y, w, h) in [(13.0, 1.0, 4.0, 27.0), (0.0, 9.0, 30.0, 5.0), (9.0, 23.0, 12.0, 3.5)] {
            p.spawn((Node { position_type: PositionType::Absolute, left: px(x - edge), top: px(y - edge), width: px(w + edge * 2.0), height: px(h + edge * 2.0), border_radius: BorderRadius::all(px(2)), ..default() }, BackgroundColor(if edge > 0.0 { PAPER } else { INK })));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Courchevel lies near the southern edge of the sheet, where the loading page once showed bare paper below the map.
    #[test] fn the_chart_never_shows_its_edge() {
        let sheet = [4228.0, 2912.0, 32.0, 24.0]; let size = Vec2::new(1440.0, 1080.0);
        for (lat, lon) in [(45.3967, 6.6347), (45.98, 5.87), (45.36, 7.04), (45.7, 6.4)] {
            let v = View { lat, lon, scale: 38.0 }.inside(size, sheet);
            for corner in [size * -0.5, size * 0.5] { let (la, lo) = v.place(corner); let (x, y) = geo::Tile::units(la, lo, ZOOM); assert!(x > sheet[0] - 0.05 && x < sheet[0] + sheet[2] + 0.05 && y > sheet[1] - 0.05 && y < sheet[1] + sheet[3] + 0.05, "{lat} {lon}: {x} {y}") }
            assert!(v.at(lat, lon).abs().cmple(size * 0.5).all(), "{lat} {lon} is out of sight");
        }
        let middle = View { lat: 45.7, lon: 6.4, scale: 38.0 }; assert_eq!(middle.inside(size, sheet), middle);
    }
}
