//! Airfields of the area, from published charts and open data. The figures are in `airfields.json`, which `tools/airfields.mjs` makes.
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)] pub enum Surface { Asphalt, Grass, Gravel, Snow, Water, Rock, Forest }
/// `Edge` is lit sides, thresholds and ends; `Full` has a lit approach as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)] pub enum Lights { None, Edge, Full }
#[derive(Clone, Debug)]
pub struct Runway {
    /// Both names, such as ("04", "22"). `ends[0]` is where a take-off on `names[0]` starts.
    pub names: (String, String),
    /// Latitude, longitude and height of the two ends of the usable surface.
    pub ends: [(f64, f64, f64); 2],
    pub width_m: f64, pub surface: Surface, pub lights: Lights,
    /// Altiports are flown one way: land on `names.0`… only when this is `Some(0)`, `names.1` when `Some(1)`. Take-off goes the other way.
    pub land_only: Option<u8>,
    /// How far in from each end a landing may touch down.
    pub displaced_m: [f64; 2],
    /// Glide angle in degrees that the PAPI lights of each end show, if it has them.
    pub papi: [Option<f64>; 2],
    pub paint: Paint,
    /// Heights along the middle from `ends[0]` to `ends[1]`, evenly spaced. The ground follows them exactly across the whole width.
    pub profile: Vec<f64>,
    line: Line,
}
/// White lines, as measured on aerial photos. Places are metres from the end of the runway in the direction of flight.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Paint { pub ends: [EndPaint; 2], /// First dash from `ends[0]`, length of a dash, distance from one to the next, no dash beyond.
    pub centre: Option<[f64; 4]>, /// Distance from the middle, width of the line, from, to; measured from `ends[0]`.
    pub edge: Option<[f64; 4]> }
#[derive(Clone, Debug, Default, Deserialize)] #[serde(default)]
pub struct EndPaint {
    /// A thin line and a thick bar right across.
    pub line: Option<f64>, pub bar: Option<f64>,
    /// Threshold stripes: start, length, and how many on each side.
    pub stripes: Option<[f64; 3]>,
    /// The runway's number: start and height of the figures.
    pub digits: Option<[f64; 2]>,
    /// Aiming blocks: start, length, distance of their middle from the centre line, width.
    pub aim: Option<[f64; 4]>,
    /// Smaller touchdown blocks: starts.
    pub touch: Vec<f64>,
    /// The letter of a parallel runway, before the figures: start and height.
    pub letter: Option<[f64; 2]>,
    /// Rows of touchdown bars as large airports have them: start, and how many bars on each side.
    pub zones: Vec<(f64, u32)>,
    /// White arrows and yellow chevrons before a displaced threshold: starts.
    pub arrows: Vec<f64>, pub chevrons: Vec<f64>,
    /// Blocks at the edges that warn of a break in the slope: start, length, width.
    pub step: Vec<[f64; 3]>,
}
/// A parking place and the heading an aircraft faces there.
#[derive(Clone, Debug)] pub struct Stand { pub lat: f64, pub lon: f64, pub heading: f64 }
#[derive(Clone, Debug)]
pub struct Airport { pub icao: String, pub name: String, pub lat: f64, pub lon: f64, pub elevation_m: f64, pub runways: Vec<Runway>, pub stands: Vec<Stand>, /// Radio, MHz.
    pub frequency: f64, /// One or two sentences a pilot would want to know.
    pub about: String, /// Runways, taxiways and aprons with a hard surface: outline first, holes after it, latitude and longitude.
    pub pavement: Vec<Vec<Vec<(f64, f64)>>>, pub windsocks: Vec<(f64, f64)>, /// A point inside each hangar.
    pub hangars: Vec<(f64, f64)>, /// The airfield's fence, roughly. May be empty.
    pub boundary: Vec<(f64, f64)>, /// Yellow lines that lead along taxiways and onto stands.
    pub lines: Vec<Vec<(f64, f64)>>, /// Where to wait before the runway, facing it.
    pub holds: Vec<Stand>, /// Where other aircraft may be parked, and the room there, metres from the middle. Never a stand of [`Self::stands`].
    pub spots: Vec<(Stand, f64)>, /// Buildings that were modelled one by one: the name of the file and where its middle stands.
    pub models: Vec<(String, Stand)>, /// Boarding bridges: the round house they turn about, with the way its fixed part points, and where the map has their end.
    pub bridges: Vec<(Stand, (f64, f64))>, /// How high the floor of those round houses is that belong to the terminal's own model, metres; nothing for one that stands by itself.
    pub floors: Vec<Option<f64>>, /// Half the size of the airfield, degrees of latitude and longitude.
    pub reach: (f64, f64), /// The room at the top of the tower: its middle, the way the tower faces, and how high its floor is above the ground.
    pub cab: Option<(Stand, f64)> }

/// Towers one can work in, where they really stand. Those without a model of their own get Lyon's, turned another way.
const CABS: [(&str, f64, f64, f64); 7] = [("LFLL", 0.0, 0.0, 0.0), ("LFMN", 43.66546, 7.21496, 40.0), ("LSGG", 46.22884, 6.10368, 133.0), ("LSZH", 47.45377, 8.55789, 250.0), ("LEPA", 39.54870, 2.73274, 150.0), ("LEBL", 41.29561, 2.09512, 155.0), ("LFPG", 48.99778, 2.54965, 0.0)];
const TOWER: &str = "LFLL-BAT-TECH-TOWER"; /// From the zero point of Lyon's tower to the middle of its shaft, metres to the right and ahead, and up to the floor of the cab.
const SHAFT: (f64, f64, f64) = (-28.9, 1.45, 28.85);
fn moved(lat: f64, lon: f64, heading: f64, right: f64, ahead: f64) -> Stand { let a = geo::offset(lat, lon, heading + 90.0, right); let b = geo::offset(a.0, a.1, heading, ahead); Stand { lat: b.0, lon: b.1, heading } }
fn cab(mut a: Airport) -> Airport {
    let Some(&(_, lat, lon, turn)) = CABS.iter().find(|c| c.0 == a.icao) else { return a }; let own = a.models.iter().find(|m| m.0 == TOWER).map(|m| m.1.clone());
    let stands = own.unwrap_or_else(|| { let s = moved(lat, lon, turn, -SHAFT.0, -SHAFT.1); a.models.push((TOWER.into(), s.clone())); s }); a.cab = Some((moved(stands.lat, stands.lon, stands.heading, SHAFT.0, SHAFT.1), SHAFT.2)); a
}

impl Airport {
    /// Everywhere a flight can begin parked: the open stands, which are always free, then the airliners' gates, from which whatever stands there makes room.
    pub fn places(&self) -> Vec<&Stand> { let near = |s: &Stand| self.stands.iter().any(|o| geo::distance_bearing((s.lat, s.lon), (o.lat, o.lon)).0 < 25.0); self.stands.iter().chain(self.spots.iter().filter(|(s, room)| *room > 15.0 && !near(s)).map(|s| &s.0)).collect() }
}
/// Every airfield in the area.
pub fn airports() -> &'static [Airport] { &AIRPORTS }
/// Latitude, longitude and true heading for lining up on a runway, a few metres in from its start.
pub fn runway_start(airport: &Airport, runway: &str) -> Option<(f64, f64, f64)> {
    airport.runways.iter().find_map(|r| {
        let end = if r.names.0 == runway { 0 } else if r.names.1 == runway { 1 } else { return None };
        let heading = r.heading(end); let (lat, lon) = r.at(if end == 0 { START } else { r.length_m() - START }, 0.0); Some((lat, lon, heading))
    })
}
/// Room behind the wheels when lined up.
const START: f64 = 12.0;

impl Runway {
    pub fn length_m(&self) -> f64 { self.line.length }
    /// True heading when flying away from an end, 0 or 1.
    pub fn heading(&self, end: usize) -> f64 { geo::distance_bearing((self.ends[end].0, self.ends[end].1), (self.ends[1 - end].0, self.ends[1 - end].1)).1 }
    /// Latitude and longitude of a point `along` metres from `ends[0]` and `right` metres to the right.
    pub fn at(&self, along: f64, right: f64) -> (f64, f64) { let l = &self.line; (l.from.0 + (l.dir.1 * along - l.dir.0 * right) / l.scale.1, l.from.1 + (l.dir.0 * along + l.dir.1 * right) / l.scale.0) }
    /// The inverse of [`Self::at`].
    pub fn along_right(&self, lat: f64, lon: f64) -> (f64, f64) { let l = &self.line; let (x, y) = ((lon - l.from.1) * l.scale.0, (lat - l.from.0) * l.scale.1); (x * l.dir.0 + y * l.dir.1, x * l.dir.1 - y * l.dir.0) }
    /// Where a landing from an end should touch down, metres from that end: the painted blocks, or a fifth of the way in.
    pub fn aim_m(&self, end: usize) -> f64 { self.paint.ends[end].aim.map_or(self.displaced_m[end] + (self.length_m() * 0.2).min(300.0), |a| a[0] + a[1] / 2.0) }
    /// How steeply to come in, degrees. Uphill strips are approached more steeply than the usual three.
    pub fn glide_deg(&self, end: usize) -> f64 {
        let rise = (self.ends[1 - end].2 - self.ends[end].2) / self.length_m(); self.papi[end].unwrap_or((3.0 + rise.atan().to_degrees().max(0.0) * 0.45).min(7.0))
    }
    /// The way down to an end: latitude, longitude and height for the wheels, so many metres before the touchdown point.
    pub fn approach(&self, end: usize, before: f64) -> (f64, f64, f64) {
        let from_end = self.aim_m(end) - before; let along = if end == 0 { from_end } else { self.length_m() - from_end }; let (lat, lon) = self.at(along, 0.0);
        let aim = self.height(if end == 0 { self.aim_m(0) } else { self.length_m() - self.aim_m(1) }); (lat, lon, aim + before * self.glide_deg(end).to_radians().tan())
    }
    pub fn contains(&self, lat: f64, lon: f64) -> bool { let (a, r) = self.along_right(lat, lon); a >= 0.0 && a <= self.length_m() && r.abs() <= self.width_m / 2.0 }
    /// Height of the surface `along` metres from `ends[0]`; it goes on straight beyond the ends.
    pub fn height(&self, along: f64) -> f64 {
        let last = self.profile.len() - 1; let x = along / self.length_m() * last as f64; let i = (x.max(0.0) as usize).min(last - 1);
        self.profile[i] + (self.profile[i + 1] - self.profile[i]) * (x - i as f64)
    }
    /// The ground's height here once the runway is graded into it. `apart` is the distance between points of the height grid.
    fn grade(&self, lat: f64, lon: f64, apart: f64, ground: f64) -> f64 {
        // Every triangle that touches the runway must have all its corners at runway height.
        let flat = (apart * 1.5).clamp(6.0, 20.0); const FADE: f64 = 15.0;
        let (a, r) = self.along_right(lat, lon);
        let away = (-a).max(a - self.length_m()).max(0.0).hypot((r.abs() - self.width_m / 2.0).max(0.0)) - flat;
        if away >= FADE { return ground }
        let t = (away / FADE).max(0.0); let keep = t * t * (3.0 - 2.0 * t);
        self.height(a.clamp(-flat, self.length_m() + flat)) * (1.0 - keep) + ground * keep
    }
}
/// A runway on a flat map: metres per degree of longitude and latitude, and a unit vector east and north.
#[derive(Clone, Debug)] struct Line { from: (f64, f64), dir: (f64, f64), scale: (f64, f64), length: f64 }
impl Line {
    fn new(a: [f64; 2], b: [f64; 2]) -> Self {
        let step = 1e-4; let (north, _) = geo::distance_bearing((a[0], a[1]), (a[0] + step, a[1])); let (east, _) = geo::distance_bearing((a[0], a[1]), (a[0], a[1] + step));
        let scale = (east / step, north / step); let (x, y) = ((b[1] - a[1]) * scale.0, (b[0] - a[0]) * scale.1); let length = x.hypot(y);
        Self { from: (a[0], a[1]), dir: (x / length, y / length), scale, length }
    }
}
impl Airport {
    /// Whether a place may belong to the airfield. For most of them that is within about 1.5 km of the middle.
    pub fn near(&self, lat: f64, lon: f64) -> bool { (lat - self.lat).abs() < self.reach.0 && (lon - self.lon).abs() < self.reach.1 }
    /// Made for airliners.
    pub fn major(&self) -> bool { self.runways.iter().any(|r| r.width_m >= 44.0 && r.length_m() > 2_150.0) }
}
/// Whether a point is inside an outline.
pub fn inside(ring: &[(f64, f64)], lat: f64, lon: f64) -> bool {
    let mut odd = false; let Some(mut b) = ring.last() else { return false };
    for a in ring { if (a.0 > lat) != (b.0 > lat) && lon < (b.1 - a.1) * (lat - a.0) / (b.0 - a.0) + a.1 { odd = !odd } b = a }
    odd
}
/// What the wheels stand on, where an airfield decides it.
pub(crate) fn surface(lat: f64, lon: f64) -> Option<Surface> {
    let a = airports().iter().find(|a| a.near(lat, lon))?;
    let runway = a.runways.iter().find(|r| r.contains(lat, lon)).map(|r| r.surface);
    if runway == Some(Surface::Asphalt) || a.pavement.iter().any(|p| inside(&p[0], lat, lon) && !p[1..].iter().any(|h| inside(h, lat, lon))) { return Some(Surface::Asphalt) }
    runway
}
/// Levels the ground of a height tile along the runways it touches.
pub(crate) fn grade(tile: geo::Tile, cells: usize, h: &mut [f32]) {
    let ((n, w), (s, e)) = (tile.lat_lon(0.0, 0.0), tile.lat_lon(1.0, 1.0)); let apart = tile.width() / cells as f64;
    for a in airports().iter().filter(|a| a.lat > s - a.reach.0 && a.lat < n + a.reach.0 && a.lon > w - a.reach.1 && a.lon < e + a.reach.1) { for r in &a.runways {
        for (k, v) in h.iter_mut().enumerate() { let (lat, lon) = tile.lat_lon((k % (cells + 1)) as f64 / cells as f64, (k / (cells + 1)) as f64 / cells as f64); if a.near(lat, lon) { *v = r.grade(lat, lon, apart, *v as f64) as f32 } }
    } }
}

#[derive(Deserialize)] struct RawRunway { names: (String, String), ends: [[f64; 2]; 2], width: f64, surface: Surface, lights: Lights, land_only: Option<u8>, displaced: [f64; 2], papi: [f64; 2], paint: Paint, profile: Vec<f64> }
#[derive(Deserialize)] struct RawAirport { icao: String, name: String, lat: f64, lon: f64, elevation: f64, frequency: f64, about: String, runways: Vec<RawRunway>, stands: Vec<[f64; 3]>, windsocks: Vec<(f64, f64)>, hangars: Vec<(f64, f64)>, pavement: Vec<Vec<Vec<(f64, f64)>>>, boundary: Vec<(f64, f64)>, #[serde(default)] models: Vec<(String, f64, f64, f64)> }
/// Made by `tools/aprons.mjs`.
#[derive(Deserialize)] struct RawApron { icao: String, lines: Vec<Vec<(f64, f64)>>, holds: Vec<[f64; 3]>, spots: Vec<[f64; 4]>, #[serde(default)] bridges: Vec<Vec<f64>> }
static AIRPORTS: LazyLock<Vec<Airport>> = LazyLock::new(|| {
    fn read<T: serde::de::DeserializeOwned>(all: &[&str]) -> Vec<T> { all.iter().flat_map(|s| serde_json::from_str::<Vec<T>>(s).expect("the airfields are part of the program")).collect() }
    let mut aprons: Vec<RawApron> = read(&[include_str!("aprons.json"), include_str!("aprons-isles.json"), include_str!("aprons-coast.json"), include_str!("aprons-ch.json"), include_str!("aprons-es.json"), include_str!("aprons-nl.json"), include_str!("aprons-at.json"), include_str!("aprons-de.json"), include_str!("aprons-it.json"), include_str!("aprons-be.json"), include_str!("aprons-gb.json"), include_str!("aprons-no.json"), include_str!("aprons-ib.json"), include_str!("aprons-ea.json"), include_str!("aprons-so.json")]);
    let raw: Vec<RawAirport> = read(&[include_str!("airfields.json"), include_str!("airfields-isles.json"), include_str!("airfields-coast.json"), include_str!("airfields-ch.json"), include_str!("airfields-es.json"), include_str!("airfields-nl.json"), include_str!("airfields-at.json"), include_str!("airfields-de.json"), include_str!("airfields-it.json"), include_str!("airfields-be.json"), include_str!("airfields-gb.json"), include_str!("airfields-no.json"), include_str!("airfields-ib.json"), include_str!("airfields-ea.json"), include_str!("airfields-so.json")]);
    raw.into_iter().map(|a| { let places = || a.pavement.iter().filter_map(|p| p.first()).flatten().copied().chain(a.runways.iter().flat_map(|r| r.ends.map(|e| (e[0], e[1])))).chain(a.models.iter().map(|m| (m.1, m.2)));
        let reach = (places().map(|p| (p.0 - a.lat).abs() + 0.003).fold(0.015, f64::max), places().map(|p| (p.1 - a.lon).abs() + 0.004).fold(0.02, f64::max)); let more = aprons.iter().position(|p| p.icao == a.icao).map(|k| aprons.swap_remove(k)).expect("aprons.json has every airfield"); let stand = |lat, lon, heading| Stand { lat, lon, heading }; cab(Airport { cab: None,
        lines: more.lines, holds: more.holds.into_iter().map(|[a, o, h]| stand(a, o, h)).collect(), spots: more.spots.into_iter().map(|[a, o, h, r]| (stand(a, o, h), r)).collect(),
        floors: more.bridges.iter().map(|b| b.get(5).copied()).collect(), bridges: more.bridges.iter().map(|b| (stand(b[0], b[1], b[2]), (b[3], b[4]))).collect(), reach, models: a.models.into_iter().map(|(n, a, o, h)| (n, stand(a, o, h))).collect(), icao: a.icao, name: a.name, lat: a.lat, lon: a.lon, elevation_m: a.elevation, frequency: a.frequency, about: a.about, pavement: a.pavement, windsocks: a.windsocks, hangars: a.hangars, boundary: a.boundary,
        stands: a.stands.into_iter().map(|[lat, lon, heading]| Stand { lat, lon, heading }).collect(),
        runways: a.runways.into_iter().map(|r| Runway {
            line: Line::new(r.ends[0], r.ends[1]), ends: [(r.ends[0][0], r.ends[0][1], r.profile[0]), (r.ends[1][0], r.ends[1][1], *r.profile.last().unwrap())], names: r.names, width_m: r.width, surface: r.surface, lights: r.lights,
            land_only: r.land_only, displaced_m: r.displaced, papi: r.papi.map(|p| (p > 0.0).then_some(p)), paint: r.paint, profile: r.profile,
        }).collect(),
    }) }).collect()
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GROUND_ZOOM, World};
    /// No two places to park lie on top of each other, and the big airports offer their gates.
    #[test] fn every_gate_is_a_place_of_its_own() {
        for a in airports() { let all = a.places(); for (i, s) in all.iter().enumerate() { for o in &all[..i] { let d = geo::distance_bearing((s.lat, s.lon), (o.lat, o.lon)).0; assert!(d > 5.0, "{}: {} m between two places", a.icao, d) } } assert!(all.len() >= a.stands.len()); if a.icao == "LFPG" || a.icao == "EHAM" { assert!(all.len() > 100, "{}: {}", a.icao, all.len()) } }
    }
    fn field(icao: &str) -> &'static Airport { airports().iter().find(|a| a.icao == icao).unwrap() }
    fn steepest(r: &Runway) -> f64 { let step = r.length_m() / (r.profile.len() - 1) as f64; r.profile.windows(2).map(|p| (p[1] - p[0]).abs() / step * 100.0).fold(0.0, f64::max) }
    /// Lengths and true headings against the French aeronautical publication.
    #[test] fn airfields_match_the_charts() {
        for (icao, name, length, heading) in [("LFLJ", "04", 536.0, 42.0), ("LFHM", "15", 548.0 + 107.4, 153.0), ("LFKX", "15", 406.0, 155.0), ("LFHU", "06", 448.0, 58.0), ("LFLP", "04", 1630.0, 38.6), ("LFLP", "04R", 845.0, 38.5), ("LFLB", "18", 2020.0, 176.7), ("LFLB", "18L", 700.0, 176.7), ("LFKA", "05", 800.0, 51.0), ("LFLE", "14", 990.0, 142.0), ("LFKR", "16", 847.0, 155.0), ("LFLL", "17R", 4000.0, 175.0), ("LFLL", "17L", 2670.0, 175.0)] {
            let r = field(icao).runways.iter().find(|r| r.names.0 == name).unwrap(); let (_, _, h) = runway_start(field(icao), name).unwrap(); let (_, _, back) = runway_start(field(icao), &r.names.1).unwrap();
            println!("{icao} {name}: {:.0} m (published {length}), heading {h:.1} (published {heading}), {:.0} to {:.0} m, steepest {:.1} %", r.length_m(), r.ends[0].2, r.ends[1].2, steepest(r));
            assert!((r.length_m() - length).abs() < 6.0 && (h - heading).abs() < 3.0 && ((back - h).rem_euclid(360.0) - 180.0).abs() < 0.1);
        }
    }
    #[test] fn courchevel_climbs_to_the_south_west() {
        let a = field("LFLJ"); let r = &a.runways[0]; assert_eq!(r.land_only, Some(1));
        // Published: 2006.5 m at the top, 1941.9 m at the bottom, and 0.45, 18.66 and 12.5 % along 123, 280 and 134 m.
        assert!((r.ends[0].2 - 2006.5).abs() < 1.5 && (r.ends[1].2 - 1941.9).abs() < 2.0 && (steepest(r) - 18.66).abs() < 0.7);
        let slope = |from: f64, to: f64| (r.height(from) - r.height(to)) / (to - from) * 100.0; let (top, middle, bottom) = (slope(20.0, 110.0), slope(170.0, 370.0), slope(420.0, 530.0));
        println!("slopes {top:.2} {middle:.2} {bottom:.2} %"); assert!(top.abs() < 1.0 && (middle - 18.66).abs() < 0.6 && (bottom - 12.5).abs() < 0.8);
        let (lat, lon, h) = runway_start(a, "04").unwrap(); assert!(r.contains(lat, lon) && (42.0..45.0).contains(&h)); assert!(runway_start(a, "13").is_none());
    }
    /// The wheels must meet the published profile at every zoom the ground is drawn at. Needs the network the first time.
    #[test] fn ground_follows_the_runways() {
        let w = World::open(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false);
        for (icao, slack) in [("LFLJ", 0.25), ("LFLP", 0.1)] { let a = field(icao); let r = &a.runways[0];
            w.prepare(a.lat, a.lon, 900.0, &|_| {}).unwrap(); let mut worst: f64 = 0.0;
            for i in 0..=(r.length_m() as usize / 2) { for side in [-0.5, 0.0, 0.5] { let along = (i * 2) as f64; let (lat, lon) = r.at(along, side * r.width_m); let s = w.ground(lat, lon); assert!(s.exact); assert_eq!(w.ground(r.at(along, 0.0).0, r.at(along, 0.0).1).surface, Surface::Asphalt); worst = worst.max((s.height - r.height(along)).abs()); } }
            println!("{icao}: ground and runway differ by at most {worst:.3} m at zoom {GROUND_ZOOM}"); assert!(worst < slack, "{icao} {worst}");
        }
        let (lat, lon) = (45.3995, 6.6330); assert_eq!(w.ground(lat, lon).surface, Surface::Grass);
    }
    #[test] fn at_and_back() { let r = &field("LFLB").runways[0]; let (la, lo) = r.at(700.0, -12.0); let (a, b) = r.along_right(la, lo); assert!((a - 700.0).abs() < 1e-6 && (b + 12.0).abs() < 1e-6); assert!((geo::distance_bearing((r.ends[0].0, r.ends[0].1), (la, lo)).0 - 700.1).abs() < 0.3); }
}
