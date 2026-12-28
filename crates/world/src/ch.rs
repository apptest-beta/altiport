//! Switzerland from the open data of its federal offices: heights from swissALTIRegio (which reaches far into the neighbours), photos from SWISSIMAGE, tree heights from the forest
//! inventory's laser surveys, and houses, roads, railways and lakes from swisstopo's vector map.
use crate::{Building, Canopy, Carries, Inner, Roof, Streets, Use, Water, Way, airports::{airports, inside}};
use geo::Tile;
use std::{collections::{HashMap, HashSet}, io::Read, sync::OnceLock};

const FINE: usize = 256;
const REGIO: &str = "https://data.geo.admin.ch/ch.swisstopo.swissaltiregio/swissaltiregio/swissaltiregio_2056_5728.tif";
/// Where the list of its pictures lies in that file, how many there are, and how many beside each other. Each is 256 points of 10 m wide.
const LIST: (u64, usize, i64) = (3_381, 36_120, 215);
const TREES: &str = "https://data.geo.admin.ch/ch.bafu.landesforstinventar-vegetationshoehenmodell_lidar/landesforstinventar-vegetationshoehenmodell_lidar";
/// Squares of 1,024 m of the tree surveys, from west to east and from north to south.
const SQUARES: (i64, i64) = (352, 225);

/// Whether a place is in Switzerland or Liechtenstein.
pub(crate) fn swiss(lat: f64, lon: f64) -> bool {
    const LAND: [(f64, f64); 53] = [(47.06, 9.608), (47.021, 9.877), (46.935, 9.876), (46.841, 10.105), (46.997, 10.398), (46.938, 10.489), (46.684, 10.382), (46.544, 10.472), (46.611, 10.102), (46.447, 10.039), (46.415, 10.162), (46.258, 10.177), (46.217, 10.071), (46.379, 9.958), (46.287, 9.619), (46.376, 9.461), (46.509, 9.464), (46.496, 9.282),
        (46.234, 9.248), (46.037, 9.01), (45.821, 9.031), (45.83, 8.912), (45.989, 8.786), (46.076, 8.852), (46.249, 8.445), (46.464, 8.446), (46.267, 8.086), (46.148, 8.155), (45.917, 7.864), (45.987, 7.55), (45.859, 7.101), (46.139, 6.797), (46.427, 6.821), (46.454, 6.682), (46.404, 6.335), (46.312, 6.22), (46.225, 6.295), (46.129, 5.957), (46.366, 6.17),
        (46.416, 6.064), (46.576, 6.11), (46.774, 6.452), (46.929, 6.433), (47.334, 7.057), (47.353, 6.879), (47.501, 7.004), (47.494, 7.201), (47.42, 7.247), (47.597, 7.646), (47.533, 7.682), (47.621, 8.206), (47.567, 8.438), (47.652, 8.629)];
    // The bulges round Schaffhausen and along Lake Constance and the Rhine.
    const EAST: [(f64, f64); 9] = [(47.652, 8.629), (47.702, 8.408), (47.8, 8.657), (47.693, 8.728), (47.659, 9.257), (47.542, 9.559), (47.39, 9.674), (47.271, 9.531), (47.06, 9.608)];
    static ALL: OnceLock<Vec<(f64, f64)>> = OnceLock::new(); if !(45.8..47.82).contains(&lat) || !(5.9..10.5).contains(&lon) { return false }
    inside(ALL.get_or_init(|| LAND.iter().chain(&EAST[1..8]).copied().collect()), lat, lon)
}
/// Metres east and north on the Swiss grid (LV95), good to about a metre.
fn lv95(lat: f64, lon: f64) -> (f64, f64) {
    let (a, o) = ((lat * 3600.0 - 169_028.66) / 1e4, (lon * 3600.0 - 26_782.5) / 1e4);
    (2_600_072.37 + 211_455.93 * o - 10_938.51 * o * a - 0.36 * o * a * a - 44.54 * o.powi(3), 1_200_147.07 + 308_807.95 * a + 3_745.25 * o * o + 76.63 * a * a - 194.56 * o * o * a + 119.79 * a.powi(3))
}
/// Whether the height model may know a place: all of Switzerland and a wide belt of its neighbours.
pub(crate) fn regio(t: Tile) -> bool { [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().any(|&(u, v)| { let p = t.lat_lon(u, v); let (e, n) = lv95(p.0, p.1); (2_385_000.0..2_935_000.0).contains(&e) && (974_000.0..1_404_000.0).contains(&n) }) }

/// The tree surveys: which years hold each square, and where in the file of a year its picture lies and how long it is. Made by `tools/trees-ch.mjs`.
struct Woods { years: Vec<u16>, places: HashMap<(usize, usize), (u64, usize)> }
fn woods() -> &'static Woods {
    static W: OnceLock<Woods> = OnceLock::new();
    W.get_or_init(|| {
        let mut b = vec![]; flate2::read::DeflateDecoder::new(&include_bytes!("trees-ch.bin")[..]).read_to_end(&mut b).unwrap();
        let n = (SQUARES.0 * SQUARES.1) as usize; let years: Vec<u16> = b[..n * 2].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(); let mut at = n * 2; let mut places = HashMap::new();
        for y in 0..9 {
            let some: Vec<usize> = (0..n).filter(|&k| years[k] >> y & 1 == 1).collect(); let sizes = at + some.len() * 8; let mut end = 0i64;
            for (i, &k) in some.iter().enumerate() { let gap = i64::from_le_bytes(b[at + i * 8..at + i * 8 + 8].try_into().unwrap()); let size = u32::from_le_bytes(b[sizes + i * 4..sizes + i * 4 + 4].try_into().unwrap()) as usize; places.insert((y, k), ((end + gap) as u64, size)); end += gap + size as i64; }
            at = sizes + some.len() * 4;
        }
        Woods { years, places }
    })
}

impl Inner {
    /// Heights of the Swiss model at places; NaN where it has none.
    pub(crate) fn regio_at(&self, t: Tile, places: &[(f64, f64)]) -> Result<Vec<f32>, String> {
        let index = self.range(t, "regio/index", REGIO, LIST.0, LIST.1 * 12)?; if index.len() != LIST.1 * 12 { return Err("the Swiss heights are laid out differently now".into()) }
        // The lengths follow right behind the places.
        let find = |k: i64| -> Option<(u64, usize)> { let k = usize::try_from(k).ok().filter(|k| *k < LIST.1)?; let l = LIST.1 * 8 + k * 4; Some((u64::from_le_bytes(index[k * 8..k * 8 + 8].try_into().unwrap()), u32::from_le_bytes(index[l..l + 4].try_into().unwrap()) as usize)).filter(|p| p.1 > 0) };
        let mut have: HashMap<i64, Option<Vec<f32>>> = HashMap::new(); let mut out = vec![];
        for p in places {
            let (e, n) = lv95(p.0, p.1); let (x, y) = ((e - 2_385_000.0) / 10.0 - 0.5, (1_404_000.0 - n) / 10.0 - 0.5); if !(0.0..54_998.0).contains(&x) || !(0.0..42_998.0).contains(&y) { out.push(f32::NAN); continue }
            let (i, j, u, v) = (x as i64, y as i64, x.fract() as f32, y.fract() as f32); let mut q = [f32::NAN; 4];
            for (c, q) in q.iter_mut().enumerate() {
                let (i, j) = (i + c as i64 % 2, j + c as i64 / 2); let k = (j >> 8) * LIST.2 + (i >> 8);
                if !have.contains_key(&k) { let got = match find(k) { Some((at, long)) => { let b = self.range(t, &format!("regio/{k}.lzw"), REGIO, at, long)?; Some(bytemuck::pod_collect_to_vec::<u8, f32>(&lzw(&b, 256 * 256 * 4)?)) } None => None }; have.insert(k, got); }
                if let Some(h) = &have[&k] { let h = h[((j & 255) * 256 + (i & 255)) as usize]; if (0.5..5000.0).contains(&h) { *q = h } }
            }
            out.push((q[0] * (1.0 - u) + q[1] * u) * (1.0 - v) + (q[2] * (1.0 - u) + q[3] * u) * v)
        }
        Ok(out)
    }
    pub(crate) fn ch_photo(&self, t: Tile) -> Result<image::RgbaImage, String> {
        let b = self.fetch(t, &format!("photo-ch/{}/{}/{}.jpg", t.z, t.x, t.y), &format!("https://wmts.geo.admin.ch/1.0.0/ch.swisstopo.swissimage/default/current/3857/{}/{}/{}.jpeg", t.z, t.x, t.y))?;
        let p = image::load_from_memory(&b).map_err(|e| format!("photo {t:?}: {e}"))?.to_rgba8(); if p.dimensions() == (256, 256) { Ok(p) } else { Err(format!("photo {t:?} has the wrong size")) }
    }
    /// One square of the tree surveys, 512 points of 2 m wide, in quarters of a metre: the newest year first, older ones where that one has a gap.
    fn wood(&self, t: Tile, k: usize) -> Result<Vec<u8>, String> {
        let file = self.home(t).join(format!("trees/{k}.z")); let mut out = vec![];
        if let Ok(b) = std::fs::read(&file) && flate2::read::DeflateDecoder::new(&b[..]).read_to_end(&mut out).is_ok() && out.len() == 512 * 512 { return Ok(out) }
        let mut h = vec![f32::NAN; 512 * 512];
        for y in (0..9).rev() {
            let Some(&(at, long)) = woods().places.get(&(y, k)) else { continue }; let year = 2017 + y; let mut b = vec![];
            flate2::read::ZlibDecoder::new(&self.part(&format!("{TREES}_{year}/landesforstinventar-vegetationshoehenmodell_lidar_{year}_2056.tif"), Some((at, long)))?[..]).read_to_end(&mut b).map_err(|e| format!("trees {k}: {e}"))?; if b.len() != h.len() * 4 { return Err(format!("trees {k}: {} bytes", b.len())) }
            for (h, v) in h.iter_mut().zip(bytemuck::pod_collect_to_vec::<u8, f32>(&b)) { if h.is_nan() && v > -100.0 { *h = v } } if h.iter().filter(|v| v.is_nan()).count() < 2_000 { break }
        }
        let out: Vec<u8> = h.iter().map(|&h| if (0.5..60.0).contains(&h) { (h * 4.0).round() as u8 } else { 0 }).collect();
        let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::fast()); if std::io::Write::write_all(&mut z, &out).is_ok() && let Ok(z) = z.finish() { self.keep(&file, &z) } Ok(out)
    }
    pub(crate) fn ch_canopy(&self, t: Tile) -> Result<Canopy, String> {
        let mut have: HashMap<usize, Vec<u8>> = HashMap::new(); let mut quarter_m = vec![0; FINE * FINE];
        for (p, out) in quarter_m.iter_mut().enumerate() {
            let (la, lo) = t.lat_lon(((p % FINE) as f64 + 0.5) / FINE as f64, ((p / FINE) as f64 + 0.5) / FINE as f64); let (e, n) = lv95(la, lo); let (x, y) = (((e - 2_480_000.0) / 2.0).floor() as i64, ((1_300_000.0 - n) / 2.0).floor() as i64); let (i, j) = (x >> 9, y >> 9);
            if !(0..SQUARES.0).contains(&i) || !(0..SQUARES.1).contains(&j) { continue } let k = (j * SQUARES.0 + i) as usize; if woods().years[k] == 0 { continue }
            if !have.contains_key(&k) { have.insert(k, self.wood(t, k)?); } *out = have[&k][((y & 511) * 512 + (x & 511)) as usize]
        }
        Ok(Canopy { tile: t, size: FINE as u32, quarter_m })
    }
    /// Some layers of the vector map around a tile, from the finest map there is up to zoom 14. Places are in widths of that map tile, from its north-west corner.
    fn ch_map(&self, t: Tile, layers: &[&str]) -> Result<(Tile, Vec<Shape>), String> {
        let mut up = t; while up.z > 14 { up = up.parent() }
        let b = self.fetch(t, &format!("map/{}/{}/{}.pbf", up.z, up.x, up.y), &format!("https://vectortiles{}.geo.admin.ch/tiles/ch.swisstopo.base.vt/v1.0.0/{}/{}/{}.pbf", up.x % 5, up.z, up.x, up.y))?;
        Ok((up, shapes(&b, layers).ok_or_else(|| format!("map {up:?} cannot be read"))?))
    }
    pub(crate) fn ch_buildings(&self, t: Tile) -> Result<Vec<Building>, String> { self.kept("buildings", t, || {
        let (up, all) = self.ch_map(t, &["building"])?; let ground = self.heights(t)?; let mut out = vec![];
        for s in all { let kind = s.text("class"); if kind == "construction" { continue } let tall = s.number("render_height").unwrap_or(6.0) as f32;
            for rings in s.polygons() {
                // What crosses the edge of the map is cut a little beyond it; each half belongs to its own side.
                let (x, y) = rings[0].iter().fold((0.0, 0.0), |a, p| (a.0 + p.0.clamp(0.0, 0.999_999), a.1 + p.1.clamp(0.0, 0.999_999))); let n = rings[0].len() as f64; let c = up.lat_lon(x / n, y / n); if Tile::at(c.0, c.1, t.z) != t { continue }
                let mut ring: Vec<_> = rings[0].iter().map(|p| up.lat_lon(p.0, p.1)).collect(); if turn(&ring) < 0.0 { ring.reverse() } let size = turn(&ring).abs() / 2.0 * 111_200.0 * 111_320.0 * ring[0].0.to_radians().cos(); if size < 6.0 { continue }
                let ground_m = ring.iter().map(|q| ground.at(q.0, q.1).0 as f32).fold(f32::MAX, f32::min); let shed = kind == "roof" || kind == "greenhouse";
                let use_ = if airports().iter().any(|a| a.hangars.iter().any(|h| inside(&ring, h.0, h.1))) { Use::Hangar } else if kind == "place_of_worship" { Use::Church } else if !shed && size < 450.0 && tall < 16.0 { Use::House } else { Use::Other };
                // The map has the height of the ridge; under a small pitched roof the walls end lower.
                let (height_m, ridge_m) = if use_ == Use::House && size > 40.0 && tall > 4.5 { let rise = (size.sqrt() as f32 * 0.28).min(tall * 0.4); (tall - rise, Some(rise)) } else { (tall, if shed { Some(0.0) } else { None }) };
                out.push(Building { ring, ground_m, height_m: height_m.clamp(2.0, 200.0), use_, ridge_m, roof: Roof::Unknown, light: shed || size < 24.0, year: 0 })
            } }
        Ok(out)
    }) }
    pub(crate) fn ch_water(&self, t: Tile) -> Result<Vec<Water>, String> { self.kept("water", t, || {
        let (up, all) = self.ch_map(t, &["water"])?; let mut out = vec![];
        for s in all { let kind = s.text("class"); if kind == "pool" || kind == "swimming_pool" { continue } for rings in s.polygons() {
            let rings: Vec<Vec<(f64, f64)>> = rings.iter().map(|r| r.iter().map(|p| up.lat_lon(p.0, p.1)).collect()).collect(); let flowing = kind == "river"; let mut levels = vec![];
            for r in &rings { levels.push(self.regio_at(t, r)?.into_iter().map(|h| if h.is_nan() { 0.0 } else { h }).collect::<Vec<_>>()) }
            let mut low = levels[0].clone(); low.sort_by(f32::total_cmp); let level_m = low[low.len() / 4]; if !flowing { for l in &mut levels { l.fill(level_m) } }
            out.push(Water { name: s.text("name").into(), rings, level_m, levels, flowing })
        } }
        Ok(out)
    }) }
    pub(crate) fn ch_streets(&self, t: Tile) -> Result<Streets, String> {
        let ways = self.kept("streets", t, || {
            let (up, all) = self.ch_map(t, &["transportation", "building"])?; let town = all.iter().filter(|s| s.layer == "building").count() > 700; let mut lines: Vec<(Way, Vec<(f64, f64)>)> = vec![];
            for s in all.iter().filter(|s| s.layer == "transportation") {
                let (class, sub) = (s.text("class"), s.text("subclass")); if sub == "steps" || s.text("surface") == "unpaved" { continue }
                let (carries, kmh, width_m, lanes) = match (class, sub) { ("motorway" | "trunk", _) => (Carries::Motorway, 110.0, 7.5, 2), ("primary", _) => (Carries::Main, 60.0, 6.6, 2), ("secondary" | "tertiary", _) => (Carries::Main, 50.0, 6.0, 2), ("minor", _) => (Carries::Local, if town { 30.0 } else { 45.0 }, 4.8, 2), ("rail", "rail") => (Carries::Train, 100.0, 4.2, 1), ("rail", "narrow_gauge" | "rack_rail") => (Carries::Train, 50.0, 3.4, 1), _ => continue };
                let one_way = match s.number("oneway") { Some(1.0) => 1, Some(2.0) => -1, _ => 0 }; let level = match s.text("brunnel") { "bridge" => 1, "tunnel" => -1, _ => 0 }; let single = one_way != 0 && carries != Carries::Motorway;
                let way = Way { line: vec![], carries, kmh, width_m: if single { width_m * 0.7 } else { width_m }, lanes: if single { 1 } else { lanes }, one_way, level, town: town && matches!(carries, Carries::Local | Carries::Main) };
                for l in &s.lines { for part in cut(l) { lines.push((way.clone(), part)) } }
            }
            // The map draws on through junctions; cars turn off only where a way ends.
            let key = |p: &(f64, f64)| ((p.0 * 4096.0).round() as i32, (p.1 * 4096.0).round() as i32); let ends: HashSet<_> = lines.iter().flat_map(|l| [key(&l.1[0]), key(&l.1[l.1.len() - 1])]).collect(); let mut ways = vec![];
            for (way, line) in lines { let mut from = 0; for k in 1..line.len() { if k + 1 == line.len() || ends.contains(&key(&line[k])) { ways.push(Way { line: line[from..=k].iter().map(|p| { let q = up.lat_lon(p.0, p.1); (q.0, q.1, 0.0) }).collect(), ..way.clone() }); from = k } } }
            // Decks run straight from one end of a bridge to the other.
            for w in ways.iter_mut().filter(|w| w.level > 0) {
                let n = w.line.len(); let h = self.regio_at(t, &[(w.line[0].0, w.line[0].1), (w.line[n - 1].0, w.line[n - 1].1)])?; if h.iter().any(|h| h.is_nan()) { continue }
                let mut run = vec![0f64]; for q in w.line.windows(2) { let k = q[0].0.to_radians().cos(); run.push(run[run.len() - 1] + (q[1].0 - q[0].0).hypot((q[1].1 - q[0].1) * k)) } let all = run[n - 1].max(1e-12); for (q, r) in w.line.iter_mut().zip(run) { q.2 = h[0] + (h[1] - h[0]) * (r / all) as f32 }
            }
            Ok(ways)
        })?;
        let (up, lots) = self.ch_map(t, &["landuse"])?; let lots = lots.iter().filter(|s| s.text("class") == "parking").flat_map(|s| s.polygons()).map(|r| r[0].iter().map(|p| up.lat_lon(p.0, p.1)).collect()).collect();
        Ok(Streets { ways, lots })
    }
}
/// Twice the area in square degrees, positive when it runs counter-clockwise seen from above.
fn turn(r: &[(f64, f64)]) -> f64 { (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.1 * b.0 - b.1 * a.0 }).sum() }
/// The parts of a line inside the map tile, cut exactly at its edges, where the next tile's go on.
fn cut(line: &[(f64, f64)]) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = vec![]; let mut open = false;
    for q in line.windows(2) {
        let (a, b) = (q[0], q[1]); let d = (b.0 - a.0, b.1 - a.1); let (mut from, mut to) = (0f64, 1f64);
        for (p, d) in [(a.0, d.0), (a.1, d.1)] { if d == 0.0 { if !(0.0..=1.0).contains(&p) { to = -1.0 } } else { let (u, v) = (-p / d, (1.0 - p) / d); from = from.max(u.min(v)); to = to.min(u.max(v)) } }
        if from >= to { open = false; continue } let at = |u: f64| (a.0 + d.0 * u, a.1 + d.1 * u);
        if open && from == 0.0 { out.last_mut().unwrap().push(at(to)) } else { out.push(vec![at(from), at(to)]) } open = to == 1.0;
    }
    out
}
/// Bytes packed the way TIFF files do it (LZW, highest bit first).
fn lzw(b: &[u8], want: usize) -> Result<Vec<u8>, String> {
    // Every word of the dictionary is a stretch of what was already written.
    let mut out: Vec<u8> = Vec::with_capacity(want); let mut words: Vec<(usize, usize)> = vec![]; let (mut bit, mut wide) = (0usize, 9usize); let mut last: Option<(usize, usize)> = None;
    while out.len() < want && bit + wide <= b.len() * 8 {
        let k = bit >> 3; let v = (b[k] as usize) << 16 | (*b.get(k + 1).unwrap_or(&0) as usize) << 8 | *b.get(k + 2).unwrap_or(&0) as usize; let code = v >> (24 - (bit & 7) - wide) & ((1 << wide) - 1); bit += wide;
        if code == 257 { break } if code == 256 { words.clear(); wide = 9; last = None; continue }
        let at = out.len(); let long = if code < 256 { out.push(code as u8); 1 } else {
            // The newest word may be the one still being made: the last one and the byte after it.
            let (s, l) = match words.get(code - 258) { Some(&w) => w, None if code - 258 == words.len() => last.map(|(s, l)| (s, l + 1)).ok_or("heights begin in the middle")?, None => return Err("heights with a word nobody wrote".into()) };
            for i in 0..l { let c = out[s + i]; out.push(c) } l };
        if let Some((s, l)) = last { words.push((s, l + 1)) } last = Some((at, long));
        wide = match words.len() + 259 { n if n >= 2048 => 12, n if n >= 1024 => 11, n if n >= 512 => 10, _ => 9 };
    }
    if out.len() < want { return Err(format!("{} of {want} bytes of heights", out.len())) } out.truncate(want); Ok(out)
}
/// One thing on the vector map.
struct Shape { layer: String, area: bool, lines: Vec<Vec<(f64, f64)>>, says: Vec<(String, Value)> }
#[derive(Clone)] enum Value { Text(String), Number(f64) }
impl Shape {
    fn text(&self, key: &str) -> &str { self.says.iter().find_map(|(k, v)| match v { Value::Text(t) if k == key => Some(t.as_str()), _ => None }).unwrap_or("") }
    fn number(&self, key: &str) -> Option<f64> { self.says.iter().find_map(|(k, v)| match v { Value::Number(n) if k == key => Some(*n), _ => None }) }
    /// Its areas, each an outline followed by its holes, which run the other way round.
    fn polygons(&self) -> Vec<Vec<Vec<(f64, f64)>>> {
        let mut out: Vec<Vec<Vec<(f64, f64)>>> = vec![]; if !self.area { return out }
        for l in &self.lines { let mut r = l.clone(); if r.len() > 1 && r[0] == r[r.len() - 1] { r.pop(); } if r.len() < 3 { continue } if turn(&r) < 0.0 { out.push(vec![r]) } else if let Some(o) = out.last_mut() { o.push(r) } } out
    }
}
/// Reads a map in Mapbox's vector tile format: a message of layers, each with its things, their keys and their values.
fn shapes(b: &[u8], layers: &[&str]) -> Option<Vec<Shape>> {
    enum Field<'a> { Number(u64), Bytes(&'a [u8]) }
    fn int(b: &[u8], p: &mut usize) -> Option<u64> { let mut v = 0u64; for s in (0..64).step_by(7) { let c = *b.get(*p)?; *p += 1; v |= ((c & 127) as u64) << s; if c < 128 { return Some(v) } } None }
    fn fields(b: &[u8]) -> Option<Vec<(u64, Field<'_>)>> { let (mut p, mut out) = (0, vec![]); while p < b.len() { let k = int(b, &mut p)?; let n = match k & 7 { 0 => { out.push((k >> 3, Field::Number(int(b, &mut p)?))); continue } 1 => 8, 5 => 4, 2 => int(b, &mut p)? as usize, _ => return None }; let e = p.checked_add(n)?; out.push((k >> 3, Field::Bytes(b.get(p..e)?))); p = e } Some(out) }
    fn ints(b: &[u8]) -> Option<Vec<u64>> { let (mut p, mut out) = (0, vec![]); while p < b.len() { out.push(int(b, &mut p)?) } Some(out) }
    let signed = |v: u64| (v >> 1) as i64 ^ -((v & 1) as i64); let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned(); let mut out = vec![];
    for (_, f) in fields(b)?.into_iter().filter(|f| f.0 == 3) {
        let Field::Bytes(b) = f else { continue }; let all = fields(b)?; let layer = all.iter().find_map(|f| match f { (1, Field::Bytes(b)) => Some(text(b)), _ => None })?; if !layers.contains(&layer.as_str()) { continue }
        let wide = all.iter().find_map(|f| match f { (5, Field::Number(n)) => Some(*n as f64), _ => None }).unwrap_or(4096.0); let keys: Vec<String> = all.iter().filter_map(|f| match f { (3, Field::Bytes(b)) => Some(text(b)), _ => None }).collect();
        let mut values = vec![]; for f in &all { if let (4, Field::Bytes(b)) = f { values.push(match fields(b)?.first() { Some((1, Field::Bytes(b))) => Value::Text(text(b)), Some((2, Field::Bytes(b))) => Value::Number(f32::from_le_bytes((*b).try_into().ok()?) as f64), Some((3, Field::Bytes(b))) => Value::Number(f64::from_le_bytes((*b).try_into().ok()?)), Some((6, Field::Number(n))) => Value::Number(signed(*n) as f64), Some((_, Field::Number(n))) => Value::Number(*n as i64 as f64), _ => Value::Number(0.0) }) } }
        for f in &all {
            let (2, Field::Bytes(b)) = f else { continue }; let mut s = Shape { layer: layer.clone(), area: false, lines: vec![], says: vec![] };
            for f in fields(b)? { match f {
                (3, Field::Number(n)) => s.area = n == 3,
                (2, Field::Bytes(b)) => for p in ints(b)?.chunks_exact(2) { s.says.push((keys.get(p[0] as usize)?.clone(), values.get(p[1] as usize)?.clone())) },
                (4, Field::Bytes(b)) => { let g = ints(b)?; let (mut i, mut x, mut y) = (0, 0i64, 0i64); while i < g.len() { let (what, n) = (g[i] & 7, g[i] >> 3); i += 1; if what == 7 { continue }
                    for _ in 0..n { x += signed(*g.get(i)?); y += signed(*g.get(i + 1)?); i += 2; if what == 1 { s.lines.push(vec![]) } s.lines.last_mut()?.push((x as f64 / wide, y as f64 / wide)) } } }
                _ => {} } }
            s.lines.retain(|l| l.len() > 1); out.push(s)
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::World;
    use std::path::Path;
    #[test] fn towns_lie_on_their_side_of_the_border() {
        for (name, lat, lon) in [("Geneva", 46.204, 6.143), ("Sion", 46.219, 7.327), ("Zermatt", 46.02, 7.749), ("Zurich", 47.458, 8.548), ("Schaffhausen", 47.697, 8.634), ("St Gallen", 47.42, 9.37), ("Davos", 46.8, 9.83), ("Lugano", 46.005, 8.95), ("Basel", 47.55, 7.59), ("Vaduz", 47.14, 9.52)] { assert!(swiss(lat, lon), "{name}") }
        for (name, lat, lon) in [("Annecy", 45.9, 6.12), ("Chamonix", 45.923, 6.87), ("Evian", 46.39, 6.59), ("Aosta", 45.737, 7.32), ("Konstanz", 47.68, 9.17), ("Bregenz", 47.5, 9.74), ("Como", 45.81, 9.08), ("Mulhouse", 47.75, 7.34), ("Pontarlier", 46.9, 6.35)] { assert!(!swiss(lat, lon), "{name}") }
    }
    #[test] fn lines_end_at_the_edge() {
        let c = cut(&[(-0.1, 0.5), (0.5, 0.5), (1.5, 0.5)]); assert_eq!(c.len(), 1); assert!(c[0][0].0.abs() < 1e-9 && (c[0][2].0 - 1.0).abs() < 1e-9);
        assert_eq!(cut(&[(0.2, 0.2), (0.2, 1.5), (0.4, 1.5), (0.4, 0.2)]).len(), 2); assert!(cut(&[(2.0, 2.0), (3.0, 2.0)]).is_empty());
    }
    /// Needs the network the first time. Heights of the summits are swisstopo's.
    #[test] fn sion_has_everything() {
        let w = World::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false); let w = &w.0;
        for (name, lat, lon, h, slack) in [("Sion", 46.2191, 7.3268, 482.0, 3.0), ("Matterhorn", 45.97645, 7.65862, 4478.0, 25.0), ("Lake Geneva", 46.40, 6.45, 372.0, 1.0), ("Aosta", 45.737, 7.32, 583.0, 12.0)] { let t = Tile::at(lat, lon, 14); let got = w.regio_at(t, &[(lat, lon)]).unwrap()[0]; println!("{name}: {got:.1} m"); assert!((got - h).abs() < slack, "{name}: {got}") }
        let at = |z| Tile::at(46.2310, 7.3600, z); let (b, s, l) = (w.ch_buildings(at(15)).unwrap(), w.ch_streets(at(14)).unwrap(), w.ch_water(Tile::at(46.40, 6.45, 12)).unwrap());
        println!("{} houses, {} ways, {} car parks, {} lakes at {} m", b.len(), s.ways.len(), s.lots.len(), l.len(), l[0].level_m); assert!(b.len() > 300 && s.ways.len() > 300 && s.lots.len() > 5 && (l[0].level_m - 372.0).abs() < 1.5); assert!(b.iter().all(|b| turn(&b.ring) > 0.0 && (400.0..900.0).contains(&b.ground_m)));
        let c = w.ch_canopy(Tile::at(46.205, 7.37, 16)).unwrap(); let trees = c.quarter_m.iter().filter(|&&q| q > 12).count() as f32 / (FINE * FINE) as f32; println!("{:.0} % trees, highest {} m", trees * 100.0, c.quarter_m.iter().max().unwrap() / 4); assert!(trees > 0.05);
        assert!(w.ch_photo(at(17)).is_ok());
    }
}
