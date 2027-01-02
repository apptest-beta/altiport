//! The real ground: heights, aerial photos, tree heights, buildings, water and airports, fetched from open map servers and kept on disk.
//! No engine code. A [`World`] is cheap to clone and safe to use from any thread.
mod airports;
pub mod decks;
mod eu;
mod holland;
mod live;
mod sea;
#[allow(dead_code)] mod be;
#[allow(dead_code)] mod ch;
#[allow(dead_code)] mod de;
#[allow(dead_code)] mod es;
#[allow(dead_code)] mod it;
#[allow(dead_code)] mod lu;
mod topo;
pub use airports::{Airport, EndPaint, Lights, Paint, Runway, Stand, Surface, airports, inside, runway_start};
pub use live::Report;
use geo::Tile;
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex, Weak}, time::Duration};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// The wheels roll on height tiles of this zoom: about 430 m wide with a grid point every 6.7 m. Terrain near the aircraft must draw exactly these.
pub const GROUND_ZOOM: u8 = 16;
/// Cells along one side of a height tile.
pub const CELLS: usize = 64;

/// Heights on a (CELLS+1)² grid, north-west corner first, rows running south. The outermost points are shared exactly with the neighbours.
/// Point (i, j) stands at `tile.lat_lon(i / 64, j / 64)`. Every cell is cut from its north-west to its south-east corner, giving the
/// triangles NW-SW-SE and NW-SE-NE; [`World::ground`] uses the same cut, so wheels meet the drawn ground. Runways are already smoothed in.
#[derive(Clone, Debug)] pub struct Heights { pub tile: Tile, pub h: Vec<f32>, pub min: f32, pub max: f32 }
/// An aerial photo of one tile, sRGB, `size` pixels square, north-west corner first.
#[derive(Clone, Debug)] pub struct Photo { pub tile: Tile, pub size: u32, pub rgba: Vec<u8> }
/// How far trees (and anything else) stand above the ground, from laser scanning: `size` square, a quarter of a metre per step, 0 for bare ground.
#[derive(Clone, Debug)] pub struct Canopy { pub tile: Tile, pub size: u32, pub quarter_m: Vec<u8> }
/// One building: its outline as latitude and longitude without a repeated last point, seen from above counter-clockwise.
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Building { pub ring: Vec<(f64, f64)>, /// The lowest ground along the outline.
    pub ground_m: f32, /// Up to the gutter.
    pub height_m: f32, pub use_: Use, /// From the gutter to the ridge, where it was measured.
    pub ridge_m: Option<f32>, pub roof: Roof, /// Sheds and shelters without proper walls.
    pub light: bool, /// When it was built, 0 if nobody knows.
    #[serde(default)] pub year: u16 }
/// What a roof is covered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)] pub enum Roof { Tiles, Slate, Metal, Concrete, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)] pub enum Use { House, Farm, Industry, Church, Hangar, Other }
/// A lake or a wide river: outline first, islands after it.
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Water { pub name: String, pub rings: Vec<Vec<(f64, f64)>>, pub level_m: f32, /// Height of the water at every point of `rings`; rivers fall along their course.
    pub levels: Vec<Vec<f32>>, pub flowing: bool }

/// What a way is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)] pub enum Carries { Motorway, Main, Local, Train, FastTrain }
/// A stretch of road or railway from one junction to the next: latitude, longitude and surveyed height (0 where nobody measured it).
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Way { pub line: Vec<(f64, f64, f32)>, pub carries: Carries, pub kmh: f32, pub width_m: f32, pub lanes: u8, /// 1: only along the line, -1: only against it, 0: both ways.
    pub one_way: i8, /// 1 on a bridge, -1 in a tunnel.
    pub level: i8, pub town: bool }
/// Everything that rolls through a tile, and the outlines of its car parks.
#[derive(Clone, Debug, Default)] pub struct Streets { pub ways: Vec<Way>, pub lots: Vec<Vec<(f64, f64)>> }

/// A request in progress. Dropping it cancels it if work has not begun.
pub struct Job<T>(Arc<Slot<T>>);
struct Slot<T> { result: Mutex<Option<Result<Arc<T>, String>>>, priority: Mutex<f32> }
impl<T> Job<T> {
    /// `None` while still working.
    pub fn poll(&self) -> Option<Result<Arc<T>, String>> { self.0.result.lock().unwrap().clone() }
    /// Smaller is sooner; use the distance from the camera.
    pub fn priority(&self, p: f32) { *self.0.priority.lock().unwrap() = p }
}
/// The ground at one point.
#[derive(Clone, Copy, Debug)] pub struct Spot { pub height: f64, /// East, north, up.
    pub normal: [f64; 3], pub surface: Surface, /// False when only coarser heights were at hand.
    pub exact: bool }

/// `rank` is `None` once nobody waits for the result any more.
struct Work { rank: Box<dyn Fn() -> Option<f32> + Send>, run: Box<dyn FnOnce(&Inner) + Send> }
#[derive(Default)] struct Queue { work: Mutex<Vec<Work>>, wake: Condvar }
impl Queue {
    fn push(&self, work: Work) { self.work.lock().unwrap().push(work); self.wake.notify_one(); }
    /// The most urgent piece of work; waits while there is none.
    fn next(&self) -> Work {
        let mut q = self.work.lock().unwrap();
        loop {
            q.retain(|w| (w.rank)().is_some());
            let best = q.iter().enumerate().filter_map(|(i, w)| Some((i, (w.rank)()?))).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = best { return q.swap_remove(i) }
            q = self.wake.wait(q).unwrap();
        }
    }
}
struct Inner { cache: PathBuf, /// The same for what comes from Dutch servers.
    dutch: PathBuf, spanish: PathBuf, swiss: PathBuf, europe: PathBuf, sheets: eu::Sheets, offline: bool, web: ureq::Agent, lanes: [Queue; 3], heights: Mutex<HashMap<Tile, Arc<Heights>>>, asked: Mutex<HashSet<Tile>>, /// Water that was asked for. Many ground tiles, the boats and the gulls share one map tile of it, which is large in a country full of ditches.
    waters: Mutex<HashMap<Tile, Job<Vec<Water>>>> }
impl<T> Clone for Job<T> { fn clone(&self) -> Self { Self(self.0.clone()) } }
#[derive(Clone)] pub struct World(Arc<Inner>);

/// Heights and photos arrive in a second or two; trees, buildings and water can take the server twenty. Each kind has its own hands, or the
/// slow ones would soon occupy them all and the ground would never appear.
/// Roads and lakes have a third, so that cars and boats need not wait for the last tree.
#[derive(Clone, Copy)] enum Lane { Ground, Detail, Life }
const HANDS: [usize; 3] = [10, 6, 4];
/// Below this zoom one source covers all countries; from it on, France's own finer survey is used.
const SURVEY_ZOOM: u8 = 12;
/// What a message says when the network failed, not the server: worth another try later.
pub const BROKEN: &str = "no connection";
/// A satellite sees ten metres as one spot. Drawn larger that is a smear; every step closer adds unevenness of its own size, as grass, soil and leaves have it.
/// Water stays as it is. The dice depend on the place alone, so that neighbours fit and nothing changes from one flight to the next.
fn roughen(p: &mut image::RgbaImage, t: Tile) {
    for (x, y, q) in p.enumerate_pixels_mut() {
        let [r, g, b, _] = q.0.map(|c| c as f32); let land = ((r.max(g) - b * 0.96) / r.max(g).max(1.0) * 9.0).clamp(0.0, 1.0); if land <= 0.0 { continue }
        let (u, v) = (t.x.wrapping_mul(256).wrapping_add(x), t.y.wrapping_mul(256).wrapping_add(y)); let mut h = u.wrapping_mul(0x9E37_79B1) ^ v.wrapping_mul(0x85EB_CA77) ^ (t.z as u32).wrapping_mul(0xC2B2_AE3D); h ^= h >> 15; h = h.wrapping_mul(0x2C1B_3C6D); h ^= h >> 12; h = h.wrapping_mul(0x297A_2D39); h ^= h >> 15;
        let k = 1.0 + land * 0.17 * ((h & 0xffff) as f32 / 65_535.0 - 0.5) + land * 0.05 * ((h >> 16) as f32 / 65_535.0 - 0.5); let warm = 1.0 + land * 0.03 * ((h >> 8 & 0xff) as f32 / 255.0 - 0.5);
        q.0 = [(r * k * warm).min(255.0) as u8, (g * k).min(255.0) as u8, (b * k).min(255.0) as u8, q.0[3]];
    }
}
/// The finest zoom at which photos outside France are filled in from satellites.
const SATELLITE_ZOOM: u8 = 13;
/// Half the width of the Web Mercator square.
const HALF: f64 = 20_037_508.342_789_244;

/// Whose surveys know a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)] /// `European` is every country without a module of its own.
enum Land { Dutch, Swiss, Spanish, French, European, Nobody }
fn land(lat: f64, lon: f64) -> Land { if geo::Country::at(lat, lon) == geo::Country::Netherlands { Land::Dutch } else if ch::swiss(lat, lon) { Land::Swiss } else if es::spanish(lat, lon) { Land::Spanish } else if french(lat, lon) { Land::French } else if eu::covers(lat, lon) { Land::European } else { Land::Nobody } }
fn centre(t: Tile) -> Land { let p = t.lat_lon(0.5, 0.5); land(p.0, p.1) }
/// Everybody whose surveys may know a part of a tile, the one of its middle first.
fn lands(t: Tile) -> Vec<Land> { let mut all = vec![]; for (u, v) in [(0.5, 0.5), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] { let p = t.lat_lon(u, v); let l = land(p.0, p.1); if l != Land::Nobody && !all.contains(&l) { all.push(l) } } 
    // The neighbours' surveys reach a little over their borders and end there; what goes on beyond comes from Europe's, which has everything and so comes last.
    let more = all.contains(&Land::European) || rim(t); all.retain(|&l| l != Land::European); if all.first() == Some(&Land::Dutch) || all.contains(&Land::Dutch) && centre(t) == Land::European { all.retain(|&l| l == Land::Dutch) } else { all.retain(|&l| l != Land::Dutch) } if more { all.push(Land::European) } all }
/// Along France's land border our outline of it lies some way outside, over ground that its surveys do not know.
fn rim(t: Tile) -> bool { let (a, o) = t.lat_lon(0.5, 0.5); t.z >= SURVEY_ZOOM && [(49.3, 51.3, 2.4, 6.5), (48.9, 49.7, 5.7, 8.7), (47.4, 49.2, 7.0, 8.7), (43.7, 46.1, 6.6, 8.0)].iter().any(|b| (b.0..b.1).contains(&a) && (b.2..b.3).contains(&o)) && centre(t) == Land::French }
fn dutch(t: Tile) -> bool { centre(t) == Land::Dutch }
/// Whether France's surveys may know anything about a place. Beyond the border they answer with nothing, but each question takes its time.
fn french(a: f64, o: f64) -> bool {
    // Counter-clockwise round the mainland from Dunkirk, a good ten kilometres outside; then Corsica.
    const LAND: [(f64, f64); 21] = [(51.25, 2.6), (50.1, 1.2), (49.85, -2.1), (48.95, -5.4), (47.7, -5.0), (46.0, -2.2), (43.2, -2.0), (42.6, -0.9), (42.2, 1.6), (42.2, 3.4), (43.0, 5.0), (42.8, 6.6), (43.6, 7.8), (44.4, 7.8), (45.0, 7.2), (46.0, 7.3), (47.4, 7.8), (49.15, 8.5), (49.7, 6.3), (50.3, 5.0), (50.95, 3.2)];
    if (41.2..43.2).contains(&a) && (8.4..9.7).contains(&o) { return true }
    let mut c = false; for i in 0..LAND.len() { let (p, q) = (LAND[i], LAND[(i + 1) % LAND.len()]); if (p.0 > a) != (q.0 > a) && o < (q.1 - p.1) * (a - p.0) / (q.0 - p.0) + p.1 { c = !c } } c
}
/// Tiles of heights, and of water, that are kept in memory before those far behind the aircraft are let go.
const HEIGHTS: usize = 9_000; const WATERS: usize = 500;
impl World {
    /// `cache` keeps downloads. With `offline`, nothing is fetched.
    pub fn open(cache: &Path, offline: bool) -> Self {
        // Over IPv6 some lines cut every connection to the Swiss servers; over the older addresses all of them answer.
        let web = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25))).ip_family(ureq::config::IpFamily::Ipv4Only).user_agent("flight-sim/0.1")
            /* Windows knows whom to trust; the library's own list lacks some of the ways certificates are signed. */ .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build()).build().into();
        let beside = |c: &str| cache.with_file_name(format!("{}-{c}", cache.file_name().unwrap_or_default().to_string_lossy()));
        let inner = Arc::new(Inner { cache: cache.into(), dutch: beside("nl"), spanish: beside("es"), swiss: beside("ch"), europe: beside("eu"), sheets: Default::default(), offline, web, lanes: Default::default(), heights: Default::default(), asked: Default::default(), waters: Default::default() });
        for (lane, hands) in HANDS.into_iter().enumerate() { for _ in 0..hands {
            let me = inner.clone();
            std::thread::spawn(move || loop { let work = me.lanes[lane].next(); (work.run)(&me); });
        } }
        Self(inner)
    }
    fn job<T: Send + Sync + 'static>(&self, lane: Lane, priority: f32, make: impl FnOnce(&Inner) -> Result<T, String> + Send + 'static) -> Job<T> {
        let slot = Arc::new(Slot { result: Mutex::new(None), priority: Mutex::new(priority) });
        let (a, b): (Weak<Slot<T>>, _) = (Arc::downgrade(&slot), Arc::downgrade(&slot));
        let work = Work { rank: Box::new(move || a.upgrade().map(|s| *s.priority.lock().unwrap())), run: Box::new(move |inner| if let Some(s) = b.upgrade() { let r = make(inner).map(Arc::new); *s.result.lock().unwrap() = Some(r) }) };
        self.0.lanes[lane as usize].push(work);
        Job(slot)
    }
    pub fn heights(&self, tile: Tile, priority: f32) -> Job<Heights> { self.job(Lane::Ground, priority, move |w| w.heights(tile).map(|h| (*h).clone())) }
    /// The photo of `tile` made from tiles `finer` zoom steps below it: 0 gives 256 pixels, 1 gives 512, 2 gives 1024.
    pub fn photo(&self, tile: Tile, finer: u8, priority: f32) -> Job<Photo> { self.job(Lane::Ground, priority, move |w| w.photo(tile, finer)) }
    /// 256 pixels square, best asked for at zoom 16 (1.7 m a pixel).
    pub fn canopy(&self, tile: Tile, priority: f32) -> Job<Canopy> { self.job(Lane::Detail, priority, move |w| {
        let mut all: Option<Canopy> = None; for l in lands(tile) { let c = match l { Land::Dutch => w.dutch_canopy(tile), Land::Swiss => w.ch_canopy(tile), Land::Spanish => w.es_canopy(tile), Land::European if all.as_ref().is_some_and(|a: &Canopy| a.quarter_m.iter().filter(|&&q| q > 0).count() * 50 > a.quarter_m.len()) => continue, Land::European => w.eu_canopy(tile), _ => w.canopy(tile) }?; match &mut all { Some(a) if a.quarter_m.len() == c.quarter_m.len() => for (a, c) in a.quarter_m.iter_mut().zip(c.quarter_m) { *a = c.max(*a) }, Some(_) => {} None => all = Some(c) } }
        all.ok_or("no survey here".into()) }) }
    /// Buildings whose first corner lies in the tile; ask at zoom 15.
    pub fn buildings(&self, tile: Tile, priority: f32) -> Job<Vec<Building>> { self.job(Lane::Detail, priority, move |w| { let mut all: Vec<Building> = vec![]; for l in lands(tile) { let more = match l { Land::Dutch => w.dutch_buildings(tile), Land::Swiss => w.ch_buildings(tile), Land::Spanish => w.es_buildings(tile), Land::European => w.eu_buildings(tile), _ => w.buildings(tile) }?;
        // On a border both maps have the same houses.
        let mid = |b: &Building| { let n = b.ring.len() as f64; b.ring.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n)) }; let known: Vec<_> = all.iter().map(|b| (mid(b), b.ring.clone())).collect();
        all.extend(more.into_iter().filter(|b| { let m = mid(b); l != Land::European || !known.iter().any(|(k, r)| (k.0 - m.0).abs() < 1e-4 && (k.1 - m.1).abs() < 1.5e-4 || airports::inside(r, m.0, m.1) || airports::inside(&b.ring, k.0, k.1)) })) } Ok(all) }) }
    /// Water touching the tile; ask at zoom 12.
    pub fn water(&self, tile: Tile, priority: f32) -> Job<Vec<Water>> {
        let mut all = self.0.waters.lock().unwrap(); if let Some(j) = all.get(&tile) && !matches!(j.poll(), Some(Err(_))) { let mut p = j.0.priority.lock().unwrap(); *p = p.min(priority); drop(p); return j.clone() }
        let j = self.job(Lane::Life, priority, move |w| {
            let mut all: Vec<Water> = vec![]; let whose = lands(tile); let mut sea = whose.iter().any(|l| *l != Land::European) || whose.is_empty();
            for l in whose {
                let more = match l { Land::Dutch => { sea = false; w.dutch_water(tile) } Land::Swiss => w.ch_water(tile), Land::Spanish => w.es_water(tile), Land::European => w.eu_water(tile), _ => w.water(tile) }?;
                // A lake on the border is on both maps.
                let known = |m: &Water| all.iter().any(|a| m.rings[0].iter().any(|p| airports::inside(&a.rings[0], p.0, p.1)) || a.rings[0].iter().any(|p| airports::inside(&m.rings[0], p.0, p.1))); let more: Vec<_> = if all.is_empty() { more } else { more.into_iter().filter(|m| !m.rings.is_empty() && !known(m)).collect() }; all.extend(more)
            }
            if sea { all.extend(w.sea(tile)?) } Ok(all) }); if all.len() > WATERS { all.retain(|t, _| t.x.abs_diff(tile.x).max(t.y.abs_diff(tile.y)) < 9) } all.insert(tile, j.clone()); j
    }
    /// Roads and railways that begin in the tile, and its car parks; ask at zoom 14.
    pub fn streets(&self, tile: Tile, priority: f32) -> Job<Streets> { self.job(Lane::Life, priority, move |w| { let mut all = Streets::default(); for l in lands(tile) { let s = match l { Land::Dutch => w.dutch_streets(tile), Land::Swiss => w.ch_streets(tile), Land::Spanish => w.es_streets(tile), Land::European => w.eu_streets(tile), _ => w.streets(tile) }?;
        let near = |a: &Way, b: &Way| { let m = a.line[a.line.len() / 2]; b.line.iter().any(|p| (p.0 - m.0).abs() < 2.5e-4 && (p.1 - m.1).abs() < 3.6e-4) }; let known = all.ways.len();
        for a in s.ways { if l != Land::European || !all.ways[..known].iter().any(|b| near(&a, b)) { all.ways.push(a) } } all.lots.extend(s.lots) } Ok(all) }) }
    /// The weather now at the airfield nearest to a place. Never kept on disk.
    pub fn report(&self, lat: f64, lon: f64) -> Job<Report> { self.job(Lane::Ground, -1.0, move |w| w.report(lat, lon)) }
    /// About how high the ground is, from whatever is in memory already; loads nothing.
    pub fn rough(&self, lat: f64, lon: f64) -> Option<f64> { let all = self.0.heights.lock().unwrap(); (SURVEY_ZOOM - 4..=GROUND_ZOOM).find_map(|z| all.get(&Tile::at(lat, lon, z)).map(|h| h.at(lat, lon).0)) }
    /// The ground at a place, without waiting. Loads what it needs in the background around wherever it was last asked.
    pub fn ground(&self, lat: f64, lon: f64) -> Spot {
        let fine = Tile::at(lat, lon, GROUND_ZOOM);
        let found = { let all = self.0.heights.lock().unwrap(); (SURVEY_ZOOM - 4..=GROUND_ZOOM).rev().find_map(|z| all.get(&Tile::at(lat, lon, z)).cloned()) };
        let exact = found.as_ref().is_some_and(|h| h.tile == fine);
        if !exact && self.0.asked.lock().unwrap().insert(fine) {
            let work = Work { rank: Box::new(|| Some(0.0)), run: Box::new(move |w| { if w.heights(fine).is_err() { w.asked.lock().unwrap().remove(&fine); } }) };
            self.0.lanes[Lane::Ground as usize].push(work);
        }
        let surface = airports::surface(lat, lon).unwrap_or(Surface::Grass);
        let Some(h) = found else { return Spot { height: 0.0, normal: [0.0, 0.0, 1.0], surface, exact: false } };
        let (height, normal) = h.at(lat, lon);
        Spot { height, normal, surface, exact }
    }
    /// Waits until [`Self::ground`] is exact everywhere within `radius` metres. Call it from a worker thread.
    pub fn prepare(&self, lat: f64, lon: f64, radius: f64, progress: &(dyn Fn(f32) + Sync)) -> Result<(), String> {
        let (n, w) = (geo::offset(lat, lon, 0.0, radius).0, geo::offset(lat, lon, 270.0, radius).1);
        let (a, b) = (Tile::at(n, w, GROUND_ZOOM), Tile::at(2.0 * lat - n, 2.0 * lon - w, GROUND_ZOOM));
        let jobs: Vec<_> = (a.y..=b.y).flat_map(|y| (a.x..=b.x).map(move |x| Tile { z: GROUND_ZOOM, x, y })).map(|t| self.heights(t, 0.0)).collect();
        loop {
            let done: Vec<_> = jobs.iter().filter_map(Job::poll).collect();
            if let Some(Err(e)) = done.iter().find(|r| r.is_err()) { return Err(e.clone()) }
            progress(done.len() as f32 / jobs.len() as f32);
            if done.len() == jobs.len() { return Ok(()) }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
impl Heights {
    /// Height and normal (east, north, up) on the drawn triangles.
    pub fn at(&self, lat: f64, lon: f64) -> (f64, [f64; 3]) {
        let (x, y) = Tile::units(lat, lon, self.tile.z);
        let (u, v) = (((x - self.tile.x as f64) * CELLS as f64).clamp(0.0, CELLS as f64 - 1e-6), ((y - self.tile.y as f64) * CELLS as f64).clamp(0.0, CELLS as f64 - 1e-6));
        let (i, j) = (u as usize, v as usize); let (u, v) = (u - i as f64, v - j as f64);
        let h = |i: usize, j: usize| self.h[j * (CELLS + 1) + i] as f64;
        let (nw, ne, sw, se) = (h(i, j), h(i + 1, j), h(i, j + 1), h(i + 1, j + 1));
        // Slope eastwards and southwards on whichever triangle holds the point.
        let (e, s) = if v > u { (se - sw, sw - nw) } else { (ne - nw, se - ne) };
        let step = self.tile.width() / CELLS as f64; let (a, b) = (-e / step, s / step); let l = (a * a + b * b + 1.0).sqrt();
        (nw + e * u + s * v, [a / l, b / l, 1.0 / l])
    }
}
/// The survey's server answers with the nearest row of a grid in degrees, coarser from north to south than ours, so about every third row
/// comes twice and slopes turn into stairs. This puts each row back where it was measured and reads between them.
/// The first and last rows stay as they are, because the neighbours share them.
fn unstep(t: Tile, h: &mut [f32]) {
    const N: usize = CELLS + 1;
    let d = 180.0 / (1u64 << (t.z - 3)) as f64 / 256.0;
    let south = |j: usize| (90.0 - t.lat_lon(0.0, j as f64 / CELLS as f64).0) / d;
    let old = h.to_vec(); let from: Vec<i64> = (0..N).map(|j| south(j).floor() as i64).collect();
    let row = |r: i64| from.iter().position(|&f| f == r).map(|j| &old[j * N..(j + 1) * N]);
    for j in 1..N - 1 {
        let u = south(j) - 0.5; let (r, k) = (u.floor() as i64, u.fract() as f32);
        let (Some(a), Some(b)) = (row(r), row(r + 1)) else { continue };
        for i in 0..N { if a[i] > -5.0 && b[i] > -5.0 { h[j * N + i] = a[i] * (1.0 - k) + b[i] * k } }
    }
}
impl Inner {
    /// The folder a tile's downloads are kept in.
    fn home(&self, t: Tile) -> &Path { match centre(t) { Land::Dutch => &self.dutch, Land::Spanish if t.z >= SURVEY_ZOOM => &self.spanish, Land::Swiss if t.z >= SURVEY_ZOOM => &self.swiss, Land::European if t.z >= SURVEY_ZOOM => &self.europe, _ => &self.cache } }
    /// A file from disk, or from the network and then kept. Written under another name first, so a crash never leaves half a file.
    fn fetch(&self, t: Tile, name: &str, url: &str) -> Result<Vec<u8>, String> {
        let file = self.home(t).join(name);
        if let Ok(b) = std::fs::read(&file) && !b.is_empty() { return Ok(b) }
        // A server that has no picture of the open sea today has none tomorrow: a note beside it saves asking on every flight.
        let none = file.with_extension("none"); if none.exists() { return Err(format!("{name}: there is none")) }
        if self.offline { return Err(format!("{name} is not on disk")) }
        let b = self.download(url).map_err(|e| { if e == "the server says 404" { self.keep(&none, b"404") } format!("{name}: {e}") })?; self.keep(&file, &b); Ok(b)
    }
    /// `long` bytes of a large file from `at` on, kept under `name`.
    fn range(&self, t: Tile, name: &str, url: &str, at: u64, long: usize) -> Result<Vec<u8>, String> {
        let file = self.home(t).join(name); if let Ok(b) = std::fs::read(&file) && b.len() == long { return Ok(b) }
        let b = self.part(url, Some((at, long))).map_err(|e| format!("{name}: {e}"))?; if b.len() != long { return Err(format!("{name}: {} bytes, not {long}", b.len())) } self.keep(&file, &b); Ok(b)
    }
    fn download(&self, url: &str) -> Result<Vec<u8>, String> { self.part(url, None) }
    fn part(&self, url: &str, part: Option<(u64, usize)>) -> Result<Vec<u8>, String> {
        if self.offline { return Err("working without a network".into()) }
        let mut last = String::new();
        // Some servers drop every third connection on a bad day; what was dropped at once is soon asked for again.
        for wait in [0, 120, 250, 500, 1000, 1800, 3000, 4500] {
            std::thread::sleep(Duration::from_millis(wait));
            let mut ask = self.web.get(url); if let Some((at, long)) = part { ask = ask.header("Range", format!("bytes={at}-{}", at + long as u64 - 1)) }
            match ask.call().and_then(|mut r| r.body_mut().with_config().limit(24 << 20).read_to_vec()) {
                Ok(b) => return Ok(b),
                Err(ureq::Error::StatusCode(c)) if (400..500).contains(&c) && c != 429 => return Err(format!("the server says {c}")),
                Err(e) => last = e.to_string(),
            }
        }
        Err(format!("{BROKEN}: {last}"))
    }
    fn keep(&self, file: &Path, b: &[u8]) {
        let part = file.with_extension(format!("part{:?}", std::thread::current().id()).replace(['(', ')'], ""));
        if let Some(d) = file.parent() { let _ = std::fs::create_dir_all(d); }
        if std::fs::write(&part, b).is_ok() { let _ = std::fs::rename(&part, file); }
    }
    fn heights(&self, t: Tile) -> Result<Arc<Heights>, String> {
        if let Some(h) = self.heights.lock().unwrap().get(&t) { return Ok(h.clone()) }
        const N: usize = CELLS + 1;
        // Where the Swiss model reaches, older files have only coarse heights beyond the French border.
        let file = self.home(t).join(format!("{}/{}/{}/{}.f32", if t.z < SURVEY_ZOOM { "ground" } else if centre(t) != Land::European && lands(t).contains(&Land::European) { "ground-eu" } else if ch::regio(t) { "ground-ch" } else { "ground" }, t.z, t.x, t.y));
        let kept: Option<Vec<f32>> = std::fs::read(&file).ok().filter(|b| b.len() == N * N * 4).map(|b| bytemuck::pod_collect_to_vec(&b));
        let mut h = match kept {
            Some(h) => h,
            None if dutch(t) && t.z >= SURVEY_ZOOM => { let far = self.far(t)?; let more = if lands(t).contains(&Land::European) { Some(self.eu_heights(t)) } else { None }; let whole = !matches!(more, Some(Err(_))); let h = self.polder(t, &far, more.and_then(Result::ok))?; if whole { self.keep(&file, bytemuck::cast_slice(&h)) } h }
            None => {
                let mut h = vec![f32::NAN; N * N];
                let mut rough = false;
                // Each survey is empty beyond its country, where the next one goes on.
                let fill = |h: &mut [f32], from: &[f32]| for (h, &v) in h.iter_mut().zip(from) { if h.is_nan() && (-5.0..5000.0).contains(&v) { *h = v } }; let all = if t.z >= SURVEY_ZOOM { lands(t) } else { vec![] };
                for l in &all { match l {
                    Land::Spanish => match self.es_heights(t) { Ok(g) => fill(&mut h, &g), Err(_) => rough = true },
                    Land::French => {
                            // One pixel stands on every grid point, so the picture reaches half a cell beyond the tile.
                            let w = 2.0 * HALF / (1u64 << t.z) as f64; let c = w / CELLS as f64 / 2.0; let (x, y) = (-HALF + t.x as f64 * w, HALF - t.y as f64 * w);
                            let url = format!("https://data.geopf.fr/wms-r/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&STYLES=&CRS=EPSG:3857&LAYERS=ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES&FORMAT=image/x-bil;bits=32&WIDTH={N}&HEIGHT={N}&BBOX={},{},{},{}", x - c, y - w - c, x + w + c, y + c);
                            // When the server is too busy, coarse heights are better than a hole; they are not kept, so that the next flight asks again.
                            let b = match self.fetch(t, &format!("survey/{}/{}/{}.bil", t.z, t.x, t.y), &url) { Ok(b) => b, Err(e) if e.contains("429") || e.contains("503") => { rough = true; vec![] } Err(e) => return Err(e) };
                            if b.len() == N * N * 4 { let mut g = bytemuck::pod_collect_to_vec(&b); unstep(t, &mut g); fill(&mut h, &g) }
                    }
                    _ => {}
                } }
                let points = || (0..N * N).map(|k| t.lat_lon((k % N) as f64 / CELLS as f64, (k / N) as f64 / CELLS as f64)).collect::<Vec<_>>();
                if t.z >= SURVEY_ZOOM && centre(t) != Land::European && h.iter().any(|v| v.is_nan()) && ch::regio(t) { match self.regio_at(t, &points()) { Ok(g) => fill(&mut h, &g), Err(_) => rough = true } }
                if all.last() == Some(&Land::European) && h.iter().any(|v| v.is_nan()) { match self.eu_heights(t) { Ok(g) => for (h, &v) in h.iter_mut().zip(&g) { if h.is_nan() && (-450.0..5000.0).contains(&v) { *h = v } }, Err(_) => rough = true } }
                if h.iter().any(|v| v.is_nan()) {
                    // Off the coasts all of them are empty.
                    let far = self.far(t)?; let coast = sea::offshore(&far, t); let ours = all.iter().any(|&l| l != Land::European); let spain = all.first() == Some(&Land::Spanish);
                    for j in 0..N { for i in 0..N { let v = &mut h[j * N + i]; if v.is_nan() { let (x, y) = (i as f64, j as f64); let f = far(x, y); *v = if ours && (coast(x, y) || spain && f < 3.0) { 0.0 } else { f } } } }
                }
                if !rough { self.keep(&file, bytemuck::cast_slice(&h)) } h
            }
        };
        if t.z >= SURVEY_ZOOM { airports::grade(t, CELLS, &mut h); decks::lay(t, &mut h) }
        let (min, max) = h.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        let h = Arc::new(Heights { tile: t, h, min, max });
        let mut all = self.heights.lock().unwrap();
        if all.len() > HEIGHTS {
            // A long flight leaves most of what it loaded behind. Coarse tiles are few and stay.
            let ((la, lo), near) = (t.lat_lon(0.5, 0.5), |t: &Tile, at: (f64, f64)| { let p = t.lat_lon(0.5, 0.5); t.z < SURVEY_ZOOM || (p.0 - at.0).abs() < 0.6 && (p.1 - at.1).abs() < 0.9 });
            all.retain(|t, _| near(t, (la, lo))); self.asked.lock().unwrap().retain(|t| near(t, (la, lo)));
        }
        all.insert(t, h.clone()); Ok(h)
    }
    /// Heights of the whole world, coarse, on the grid points of a tile.
    fn far(&self, t: Tile) -> Result<impl Fn(f64, f64) -> f32 + use<>, String> {
        let mut up = t; while up.z > SATELLITE_ZOOM { up = up.parent() }
        let png = self.fetch(up, &format!("terrarium/{}/{}/{}.png", up.z, up.x, up.y), &format!("https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{}/{}/{}.png", up.z, up.x, up.y))?;
        let png = image::load_from_memory(&png).map_err(|e| format!("terrarium: {e}"))?.to_rgb8(); let k = (1u32 << (t.z - up.z)) as f64; let flat = dutch(t);
        // Off the coast the numbers are those of the sea floor. Only the Dutch have land that lies lower than the sea.
        let px = move |x: i64, y: i64| { let p = png.get_pixel(x.clamp(0, 255) as u32, y.clamp(0, 255) as u32).0; let h = p[0] as f64 * 256.0 + p[1] as f64 + p[2] as f64 / 256.0 - 32768.0; if h < if flat { -7.2 } else { 0.0 } { 0.0 } else { h } };
        Ok(move |i: f64, j: f64| {
            let at = |n: u32, base: u32, i: f64| (((n as f64 + i / CELLS as f64) / k - base as f64) * 256.0 - 0.5).max(0.0);
            let (x, y) = (at(t.x, up.x, i), at(t.y, up.y, j)); let (a, b) = (x.fract(), y.fract()); let (x, y) = (x as i64, y as i64);
            ((px(x, y) * (1.0 - a) + px(x + 1, y) * a) * (1.0 - b) + (px(x, y + 1) * (1.0 - a) + px(x + 1, y + 1) * a) * b) as f32
        })
    }
    fn photo(&self, t: Tile, finer: u8) -> Result<Photo, String> {
        let n = 1u32 << finer; let size = 256 * n; let mut out = image::RgbaImage::new(size, size);
        for j in 0..n { for i in 0..n { let p = self.photo_tile(Tile { z: t.z + finer, x: t.x * n + i, y: t.y * n + j })?; image::imageops::replace(&mut out, &p, (i * 256) as i64, (j * 256) as i64) } }
        Ok(Photo { tile: t, size, rgba: out.into_raw() })
    }
    fn photo_tile(&self, t: Tile) -> Result<image::RgbaImage, String> {
        let read = |b: Vec<u8>| image::load_from_memory(&b).map(|i| i.to_rgba8()).map_err(|e| format!("photo {t:?}: {e}")).and_then(|i| if i.dimensions() == (256, 256) { Ok(i) } else { Err(format!("photo {t:?} has the wrong size")) });
        let blank = |p: &image::Rgba<u8>| p.0[..3].iter().all(|&c| c >= 252);
        let blanks = |p: &image::RgbaImage| p.pixels().filter(|p| blank(p)).count() as f32 / 65536.0;
        // From far up France's server has a picture of everything.
        let mut air: Result<image::RgbaImage, String> = Err(format!("no survey at {t:?}")); let mut missing = 1.0f32; let mut dropped = false;
        let far_up = if dutch(t) { Land::Dutch } else { Land::French };
        // Who has a photo, one after the other; of Europe's many servers those that reach here.
        let ask: Vec<(Land, usize)> = if t.z > 9 { lands(t).into_iter().flat_map(|l| if l == Land::European { eu::eyes(t).map(|k| (l, k)).collect() } else { vec![(l, 0)] }).collect() } else { vec![(far_up, 0)] };
        for (l, k) in ask {
            let next = match l {
                Land::European => self.eu_photo(k, t),
                Land::Swiss => self.ch_photo(t), Land::Spanish => self.es_photo(t),
                Land::Dutch => self.fetch(t, &format!("photo/{}/{}/{}.jpg", t.z, t.x, t.y), &format!("https://service.pdok.nl/hwh/luchtfotorgb/wmts/v1_0/Actueel_orthoHR/EPSG:3857/{}/{}/{}.jpeg", t.z, t.x, t.y)).and_then(read),
                // Where the wider picture is missing, there is no finer one either.
                _ if (1..=t.z.saturating_sub(SATELLITE_ZOOM)).any(|k| self.home(t).join(format!("photo/{}/{}/{}.none", t.z - k, t.x >> k, t.y >> k)).exists()) => Err(format!("no photo of {t:?}")),
                _ => self.fetch(t, &format!("photo/{}/{}/{}.jpg", t.z, t.x, t.y), &format!("https://data.geopf.fr/wmts?SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=ORTHOIMAGERY.ORTHOPHOTOS&STYLE=normal&FORMAT=image/jpeg&TILEMATRIXSET=PM&TILEMATRIX={}&TILEROW={}&TILECOL={}", t.z, t.y, t.x)).and_then(read) };
            dropped |= next.as_ref().is_err_and(|e| e.contains(BROKEN)); air = match (air, next) { (Ok(mut a), Ok(n)) => { for (p, q) in a.pixels_mut().zip(n.pixels()) { if blank(p) { *p = *q } } Ok(a) } (Err(_), n) => n, (a, _) => a };
            missing = air.as_ref().map_or(1.0, blanks); if missing < 0.02 { break }
        }
        if missing < 0.02 { return air }
        if t.z > SATELLITE_ZOOM {
            // What the network dropped is asked for again. What nobody has photographed, open sea above all, comes from the next wider picture:
            // a single piece without one would keep all its neighbours coarse, and an airport beside it would lie below the ground.
            if dropped { return Err(format!("photo {t:?}: {BROKEN}")) }
            let wide = match self.photo_tile(Tile { z: t.z - 1, x: t.x / 2, y: t.y / 2 }) { Ok(w) => w, Err(e) => return if missing < 0.5 { air } else { Err(e) } };
            let part = image::imageops::crop_imm(&wide, t.x % 2 * 128, t.y % 2 * 128, 128, 128).to_image(); let mut out = image::imageops::resize(&part, 256, 256, image::imageops::FilterType::Triangle); roughen(&mut out, t);
            if let Ok(a) = air { for (p, q) in out.pixels_mut().zip(a.pixels()) { if !blank(q) { *p = *q } } } return Ok(out)
        }
        let space = self.fetch(t, &format!("satellite/{}/{}/{}.jpg", t.z, t.x, t.y), &format!("https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless-2020_3857/default/g/{}/{}/{}.jpg", t.z, t.y, t.x)).and_then(read);
        match (air, space) { (Ok(mut a), Ok(s)) => { for (p, q) in a.pixels_mut().zip(s.pixels()) { if blank(p) { *p = *q } } Ok(a) } (Err(_), Ok(s)) => Ok(s), (Ok(a), Err(_)) => Ok(a), (Err(e), Err(_)) => Err(e) }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Tree heights take the server up to twenty seconds. However many are asked for, the ground must not wait behind them.
    #[test] fn doubled_rows_become_an_even_slope() {
        const N: usize = CELLS + 1; let t = Tile::at(45.412, 6.826, 14); let d = 180.0 / (1u64 << 11) as f64 / 256.0;
        // An even slope of 10 m a row, as the server would hand it out.
        let mut h: Vec<f32> = (0..N * N).map(|k| { let r = ((90.0 - t.lat_lon(0.0, (k / N) as f64 / CELLS as f64).0) / d).floor(); (r % 1000.0 * 10.0 % 4000.0) as f32 + 100.0 }).collect();
        let steps = |h: &[f32]| (3..N - 3).filter(|&j| (h[j * N] - h[(j - 1) * N]).abs() < 0.01).count();
        assert!(steps(&h) > 15); unstep(t, &mut h); assert_eq!(steps(&h), 0);
    }
    /// Off Nice nobody took fine photos; the runway beside it must not be drawn coarse for that. Needs the network the first time.
    #[test] fn open_sea_has_a_photo_too() {
        let w = World::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false); for t in [Tile { z: 14, x: 8521, y: 5979 }, Tile { z: 16, x: 34087, y: 23919 }] {
            let j = w.photo(t, 1, 0.0); let p = loop { if let Some(p) = j.poll() { break p } std::thread::sleep(Duration::from_millis(5)) }; let p = p.unwrap_or_else(|e| panic!("{t:?}: {e}")); let white = p.rgba.chunks(4).filter(|c| c[..3].iter().all(|&c| c >= 252)).count() as f32 / (p.size * p.size) as f32; println!("{t:?}: {:.1} % without a picture", white * 100.0); assert!(white < 0.02) }
    }
    #[test] fn slow_downloads_do_not_hold_up_the_ground() {
        let w = World::open(Path::new("no such folder"), true);
        let slow: Vec<_> = (0..64).map(|_| w.job(Lane::Detail, 0.0, |_| { std::thread::sleep(Duration::from_secs(2)); Ok(()) })).collect();
        std::thread::sleep(Duration::from_millis(200)); let ground = w.job(Lane::Ground, 5_000.0, |_| Ok(())); std::thread::sleep(Duration::from_millis(300));
        assert!(ground.poll().is_some(), "the ground waits behind {} slow downloads", slow.iter().filter(|j| j.poll().is_none()).count());
    }
    /// Needs the network the first time.
    #[test] fn the_countries_join() {
        let w = World::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false);
        for (name, lat, lon, h, slack) in [("Zurich airport", 47.4581, 8.5480, 426.0, 8.0), ("Zermatt", 46.0207, 7.7491, 1605.0, 12.0), ("Palma airport", 39.5517, 2.7388, 6.0, 6.0), ("Puig Major", 39.8069, 2.7936, 1420.0, 60.0), ("the sea off Palma", 39.45, 2.65, 0.0, 0.01), ("Port de la Selva", 42.337, 3.204, 5.0, 12.0), ("Geneva's lake", 46.23, 6.17, 372.0, 1.5), ("Breithorn, on the border", 45.9411, 7.7475, 4160.0, 40.0), ("Milan", 45.464, 9.19, 118.0, 10.0)] {
            w.prepare(lat, lon, 200.0, &|_| {}).unwrap_or_else(|e| panic!("{name}: {e}")); let s = w.ground(lat, lon); println!("{name}: {:.1} m, expected {h}, {:?}", s.height, lands(Tile::at(lat, lon, GROUND_ZOOM))); assert!(s.exact && (s.height - h).abs() < slack, "{name}: {}", s.height);
        }
        // Where two countries' surveys meet there must be no cliff: along the border south of Geneva and at the Pyrenees.
        for (lat, lon) in [(46.139, 6.05), (46.143, 6.09), (42.466, 2.862)] { let t = Tile::at(lat, lon, 14); let (a, b) = (w.0.heights(t).unwrap(), w.0.heights(Tile { x: t.x + 1, ..t }).unwrap()); let worst = (0..=CELLS).map(|j| (a.h[j * 65 + 64] - b.h[j * 65]).abs()).fold(0.0, f32::max); println!("{t:?}: {worst:.2} m"); assert!(worst < 6.0) }
        for (lat, lon) in [(46.2044, 6.1432), (39.5696, 2.6502), (47.3769, 8.5417)] { let p = w.0.photo_tile(Tile::at(lat, lon, 17)).unwrap(); assert_eq!(p.dimensions(), (256, 256)); }
        let j = w.streets(Tile::at(46.2044, 6.1432, 14), 0.0); let k = w.water(Tile::at(39.5517, 2.60, 12), 0.0); while j.poll().is_none() || k.poll().is_none() { std::thread::sleep(Duration::from_millis(50)) } println!("{} ways in Geneva, {} waters off Palma", j.poll().unwrap().unwrap().ways.len(), k.poll().unwrap().unwrap().len());
    }
    /// French heights are what IGN's own point service answers for the same places. Needs the network the first time.
    #[test] fn mont_blanc_and_courchevel_are_where_they_should_be() {
        let w = World::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false);
        for (name, lat, lon, h, slack) in [("Mont Blanc", 45.8325, 6.86405, 4778.8, 1.5), ("Courchevel altiport", 45.3967, 6.6347, 1995.2, 1.5), ("Annecy airfield", 45.9308, 6.1064, 461.1, 1.0), ("Lake Annecy", 45.86, 6.17, 446.9, 0.5), ("Aosta, Italy", 45.737, 7.32, 583.0, 60.0)] {
            w.prepare(lat, lon, 300.0, &|_| {}).unwrap(); let s = w.ground(lat, lon); println!("{name}: {:.1} m, expected {h}", s.height); assert!(s.exact && (s.height - h).abs() < slack, "{name}: {}", s.height);
        }
        // Neighbours must agree along their shared edge.
        let t = Tile::at(45.8326, 6.8652, 16); let (a, b) = (w.0.heights(t).unwrap(), w.0.heights(Tile { x: t.x + 1, ..t }).unwrap());
        let gap = (0..=CELLS).map(|j| (a.h[j * 65 + 64] - b.h[j * 65]).abs()).fold(0.0, f32::max); println!("largest gap between neighbours {gap} m"); assert!(gap < 0.5);
        let p = w.0.photo(Tile::at(45.3967, 6.6347, 15), 1).unwrap(); let mean = p.rgba.iter().map(|&c| c as f64).sum::<f64>() / p.rgba.len() as f64; println!("photo {} px, mean {mean:.0}", p.size); assert!(p.size == 512 && mean > 60.0 && mean < 240.0);
    }
}
