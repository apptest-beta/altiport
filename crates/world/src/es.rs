//! Spain north of 38.5 degrees, and above all the Balearic Islands, from its open data: heights, tree heights and roofs from the national laser survey, photos from PNOA,
//! roads, railways and lakes from IGN's map, houses of the islands from the Balearic map BTIB. The land registry (Catastro) would have every house of Spain, but its server does not answer.
use crate::{Building, CELLS, Canopy, Carries, HALF, Inner, Roof, Streets, Use, Water, Way, airports::{airports, inside}};
use geo::Tile;
use serde::{Deserialize, de::DeserializeOwned};

const FINE: usize = 256;
const MAP: &str = "https://api-features.idee.es/collections";
/// The survey has no mark for "nothing": the sea, France and Portugal are plain zeros, with ripples of a few centimetres in harbours. So whatever is lower than this counts as nothing.
const SHORE: f32 = 0.2;

/// Whether a place is drawn from Spanish surveys: the mainland with its waters, without Andorra, and the Balearic Islands.
pub(crate) fn spanish(lat: f64, lon: f64) -> bool {
    // From the Bay of Biscay along the Pyrenees to Portbou, then round the islands; west to the edge of the map.
    const LAND: [(f64, f64); 36] = [(43.95, -5.5), (43.95, -1.95), (43.39, -1.79), (43.34, -1.77), (43.30, -1.73), (43.25, -1.60), (43.29, -1.50), (43.27, -1.40), (43.11, -1.35), (43.05, -1.45), (43.10, -1.28), (43.00, -1.13), (42.95, -0.75), (42.80, -0.55), (42.80, -0.32),
        (42.71, -0.06), (42.69, 0.15), (42.72, 0.36), (42.69, 0.67), (42.86, 0.71), (42.79, 0.96), (42.71, 1.34), (42.60, 1.44), (42.43, 1.44), (42.43, 1.52), (42.49, 1.73), (42.44, 1.94), (42.35, 2.01), (42.42, 2.25), (42.34, 2.55), (42.46, 2.85), (42.435, 3.17), (42.43, 3.6), (40.4, 4.7), (38.5, 4.7), (38.5, -5.5)];
    inside(&LAND, lat, lon)
}
/// Whether the map of the islands, which has their houses, knows a place.
fn isles(t: Tile) -> bool { let p = t.lat_lon(0.5, 0.5); (38.5..40.25).contains(&p.0) && (1.0..4.5).contains(&p.1) }
/// The north-west corner and the width of a tile in Web Mercator metres.
fn frame(t: Tile) -> (f64, f64, f64) { let w = 2.0 * HALF / (1u64 << t.z) as f64; (-HALF + t.x as f64 * w, HALF - t.y as f64 * w, w) }

impl Inner {
    /// A survey on a grid of `n` by `n`, north-west corner first. As text, because its pictures hold only whole metres.
    fn es_survey(&self, service: &str, what: &str, x: f64, y: f64, w: f64, n: usize) -> Result<Vec<f32>, String> {
        let b = self.download(&format!("https://{service}?service=WCS&version=1.0.0&request=GetCoverage&coverage={what}&crs=EPSG:3857&bbox={x},{},{},{y}&width={n}&height={n}&interpolation=bilinear&format=application/asc", y - w, x + w))?;
        grid(&b, n)
    }
    /// Heights above the sea, NaN where there is none: at sea and beyond the border.
    fn es_ground(&self, x: f64, y: f64, w: f64, n: usize) -> Result<Vec<f32>, String> {
        let mut h = self.es_survey("servicios.idee.es/wcs-inspire/mdt", "Elevacion4258_5", x, y, w, n)?; dry(&mut h); Ok(h)
    }
    /// The ground of a height tile; NaN at sea and beyond the border.
    pub(crate) fn es_heights(&self, t: Tile) -> Result<Vec<f32>, String> {
        // A few points beyond the edges, so that neighbours are smoothed alike along them.
        let more = match t.z { 0..=13 => 0, 14 => 2, 15 => 3, _ => 6 }; let (x, y, w) = frame(t); let c = w / CELLS as f64; let o = c * (more as f64 + 0.5); let n = CELLS + 1 + 2 * more;
        Ok(even(&self.es_ground(x - o, y + o, c * n as f64, n)?, n, more))
    }
    /// The same for the shore in `sea.rs`: `side` points across the tile and `over` more beyond each edge, in the middle of their pixels.
    pub(crate) fn es_shore(&self, t: Tile, side: usize, over: usize) -> Result<Vec<f32>, String> { let (x, y, w) = frame(t); let o = w * over as f64 / side as f64; self.es_ground(x - o, y + o, w + 2.0 * o, side + 2 * over) }
    /// Off the coast the photos end in black; that is made white, which counts as blank everywhere else.
    pub(crate) fn es_photo(&self, t: Tile) -> Result<image::RgbaImage, String> {
        let b = self.fetch(t, &format!("photo-es/{}/{}/{}.jpg", t.z, t.x, t.y), &format!("https://www.ign.es/wmts/pnoa-ma?service=WMTS&version=1.0.0&request=GetTile&layer=OI.OrthoimageCoverage&style=default&format=image/jpeg&tilematrixset=GoogleMapsCompatible&tilematrix={}&tilerow={}&tilecol={}", t.z, t.y, t.x))?;
        let mut p = image::load_from_memory(&b).map_err(|e| format!("photo {t:?}: {e}"))?.to_rgba8(); if p.dimensions() != (256, 256) { return Err(format!("photo {t:?} has the wrong size")) }
        match blank(&mut p) { n if n > 0.99 => Err(format!("no photo of {t:?}")), _ => Ok(p) }
    }
    /// Trees alone; houses are measured apart from them. What stands higher than 40 m is a crane or a mast taken for a tree.
    pub(crate) fn es_canopy(&self, t: Tile) -> Result<Canopy, String> {
        let file = self.home(t).join(format!("canopy/{}/{}/{}.u8", t.z, t.x, t.y));
        if let Ok(quarter_m) = std::fs::read(&file) && quarter_m.len() == FINE * FINE { return Ok(Canopy { tile: t, size: FINE as u32, quarter_m }) }
        let (x, y, w) = frame(t); let quarter_m: Vec<u8> = self.es_survey("wcs-mds.idee.es/mds", "mdsn_v025", x, y, w, FINE)?.iter().map(|&h| if (0.5..40.0).contains(&h) { (h * 4.0).round() as u8 } else { 0 }).collect();
        self.keep(&file, &quarter_m); Ok(Canopy { tile: t, size: FINE as u32, quarter_m })
    }
    /// Only on the islands; nothing on the mainland, where no open server hands out houses.
    pub(crate) fn es_buildings(&self, t: Tile) -> Result<Vec<Building>, String> { if !isles(t) { return Ok(vec![]) } self.kept("buildings", t, || {
        const PAGE: usize = 2000; const SIDE: usize = 384; let ((n, w), (s, e)) = (t.lat_lon(0.0, 0.0), t.lat_lon(1.0, 1.0)); let mut all: Vec<Feature<House>> = vec![];
        loop {
            let b = self.download(&format!("https://ideib.caib.es/geoserveis/rest/services/public/GOIB_BTIB_IB/MapServer/18/query?where=1%3D1&geometry={w},{s},{e},{n}&geometryType=esriGeometryEnvelope&inSR=4326&spatialRel=esriSpatialRelIntersects&outFields=TIPO_0056,DISTI_0056,ESTADO,TIPO_0057,TIPO_1516B,TIPO_1513B&outSR=4326&geometryPrecision=7&resultRecordCount={PAGE}&resultOffset={}&f=geojson", all.len()))?;
            let page: Page<House> = read(&b, "houses", t)?; let last = page.features.len() < PAGE; all.extend(page.features); if last || all.len() > 12_000 { break }
        }
        if all.is_empty() { return Ok(vec![]) }
        let (x, y, wide) = frame(t); let tops = self.es_survey("wcs-mds.idee.es/mds", "mdsn_e025", x, y, wide, SIDE)?; let ground = self.heights(t)?;
        Ok(all.into_iter().filter(|f| f.properties.state.as_deref() != Some("RUI") && f.properties.part.as_deref() != Some("PAT")).filter_map(|f| {
            let p = f.properties; let mut ring = outline(f.geometry?.polygons().first()?.first()?); if ring.len() < 3 || Tile::at(ring[0].0, ring[0].1, t.z) != t { return None } if area(&ring) < 0.0 { ring.reverse() }
            let ground_m = ring.iter().map(|q| ground.at(q.0, q.1).0 as f32).fold(f32::MAX, f32::min); let shed = p.shed.is_some();
            // Every measured roof height inside the outline, from low to high.
            let on: Vec<_> = ring.iter().map(|q| { let (x, y) = Tile::units(q.0, q.1, t.z); ((x - t.x as f64) * SIDE as f64, (y - t.y as f64) * SIDE as f64) }).collect(); let (mut a, mut b) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)); for p in &on { a = (a.0.min(p.0), a.1.min(p.1)); b = (b.0.max(p.0), b.1.max(p.1)) }
            let mut up: Vec<f32> = vec![]; for y in a.1.floor().max(0.0) as usize..(b.1.ceil().max(0.0) as usize).min(SIDE) { for x in a.0.floor().max(0.0) as usize..(b.0.ceil().max(0.0) as usize).min(SIDE) { let h = tops[y * SIDE + x]; if h > 1.2 && inside(&on, x as f64 + 0.5, y as f64 + 0.5) { up.push(h) } } }
            let (height_m, ridge_m) = roof(up).unwrap_or((if shed { 2.6 } else { 5.0 }, None));
            let hangar = airports().iter().any(|a| a.hangars.iter().any(|h| inside(&ring, h.0, h.1)));
            let use_ = if hangar { Use::Hangar } else if matches!(p.church.as_deref(), Some("IGL" | "CAT" | "ERM")) { Use::Church } else if p.works.as_deref() == Some("NAV") { Use::Industry } else if matches!(p.kind.as_deref(), Some("NAP")) { Use::House } else { Use::Other };
            Some(Building { ring, ground_m, height_m: height_m.clamp(2.0, 180.0), use_, ridge_m, roof: Roof::Unknown, light: shed, year: 0 })
        }).collect())
    }) }
    /// Lakes and lagoons that last all year. Rivers are only lines on this map.
    pub(crate) fn es_water(&self, t: Tile) -> Result<Vec<Water>, String> { self.kept("water", t, || {
        let ground = self.heights(t)?;
        Ok(self.es_items::<Pool>("standingwater", t)?.into_iter().filter(|f| f.properties.lasting.as_deref().is_none_or(|l| l.ends_with("perennial"))).filter_map(|f| {
            let name = f.properties.name.unwrap_or_default(); let shapes = f.geometry?.polygons(); Some(shapes.into_iter().map(move |r| (name.clone(), r)))
        }).flatten().filter_map(|(name, raw)| {
            let rings: Vec<_> = raw.iter().map(|r| outline(r)).filter(|r| r.len() > 2).collect(); if rings.is_empty() { return None }
            let mut low: Vec<f32> = rings[0].iter().map(|q| ground.at(q.0, q.1).0 as f32).collect(); low.sort_by(f32::total_cmp); let level_m = low[low.len() / 4]; let levels = rings.iter().map(|r| vec![level_m; r.len()]).collect();
            Some(Water { name, rings, level_m, levels, flowing: false })
        }).collect())
    }) }
    /// Roads and railways; the map has no car parks.
    pub(crate) fn es_streets(&self, t: Tile) -> Result<Streets, String> {
        let ways = self.kept("streets", t, || {
            const SIDE: usize = 256; let (x, y, w) = frame(t);
            let (roads, rails, ground) = std::thread::scope(|s| { let a = s.spawn(|| self.es_items::<Road>("roadlink", t)); let b = s.spawn(|| self.es_items::<Rail>("railwaylink", t)); let c = s.spawn(|| self.es_ground(x, y, w, SIDE)); (a.join().unwrap(), b.join().unwrap(), c.join().unwrap()) });
            let (roads, rails, ground) = (roads?, rails?, ground?); let mut split = vec![];
            let mut ways: Vec<Way> = roads.into_iter().filter_map(|f| { let line = f.geometry?.line(); if line.len() < 2 || Tile::at(line[0].0, line[0].1, t.z) != t { return None } let (way, apart) = road(f.properties, line)?; split.push(apart); Some(way) }).collect(); one_ways(&mut ways, &split);
            ways.extend(rails.into_iter().filter_map(|f| { let line = f.geometry?.line(); if line.len() < 2 || Tile::at(line[0].0, line[0].1, t.z) != t { return None } let tracks = f.properties.tracks.unwrap_or(1.0).clamp(1.0, 2.0); Some(Way { line, carries: Carries::Train, kmh: 80.0, width_m: tracks * 4.2, lanes: tracks as u8, one_way: 0, level: 0, town: false }) }));
            let under = |a: f64, o: f64| { let (x, y) = Tile::units(a, o, t.z); let (i, j) = (((x - t.x as f64) * SIDE as f64).floor(), ((y - t.y as f64) * SIDE as f64).floor()); let r = 0.0..SIDE as f64; if r.contains(&i) && r.contains(&j) { ground[j as usize * SIDE + i as usize] } else { f32::NAN } };
            Ok(ways.into_iter().flat_map(|w| decks(w, &under)).collect())
        })?;
        Ok(Streets { ways, lots: vec![] })
    }
    /// Everything of one kind that touches a tile.
    fn es_items<P: DeserializeOwned>(&self, kind: &str, t: Tile) -> Result<Vec<Feature<P>>, String> {
        const PAGE: usize = 5000; let ((n, w), (s, e)) = (t.lat_lon(0.0, 0.0), t.lat_lon(1.0, 1.0)); let mut all = vec![];
        loop { let page: Page<P> = read(&self.download(&format!("{MAP}/{kind}/items?f=json&limit={PAGE}&offset={}&bbox={w},{s},{e},{n}", all.len()))?, kind, t)?; let last = page.features.len() < PAGE; all.extend(page.features); if last || all.len() >= 20_000 { return Ok(all) } }
    }
}
fn read<T: DeserializeOwned>(b: &[u8], what: &str, t: Tile) -> Result<T, String> { serde_json::from_slice(b).map_err(|e| format!("{what} {t:?}: {e}: {}", String::from_utf8_lossy(&b[..b.len().min(160)]))) }
/// The numbers of an ArcInfo text grid, after a few lines that each begin with a word.
fn grid(b: &[u8], n: usize) -> Result<Vec<f32>, String> {
    let s = String::from_utf8_lossy(b); if !s.starts_with("ncols") { return Err(format!("not a grid of heights: {}", s.chars().take(300).collect::<String>())) }
    let h: Vec<f32> = s.lines().filter(|l| !l.starts_with(|c: char| c.is_ascii_alphabetic())).flat_map(str::split_ascii_whitespace).map(|v| v.parse().unwrap_or(f32::NAN)).collect();
    if h.len() == n * n { Ok(h) } else { Err(format!("the survey sent {} heights, not {}", h.len(), n * n)) }
}
fn dry(h: &mut [f32]) { for v in h { if !(SHORE..3500.0).contains(v) { *v = f32::NAN } } }
/// Flat land was measured in whole metres, airfields too, and would lie in terraces. Where the ground around a point hardly rises, it becomes the mean of what lies around it; slopes and cliffs stay.
/// Takes `more` points off every side.
fn even(h: &[f32], n: usize, more: usize) -> Vec<f32> {
    let r = more as i64; let mut out = vec![];
    for y in more..n - more { for x in more..n - more {
        let v = h[y * n + x]; if more == 0 || v.is_nan() { out.push(v); continue } let (mut sum, mut all, mut low, mut high) = (0.0, 0.0, v, v);
        for j in -r..=r { for i in -r..=r { let q = h[(y as i64 + j) as usize * n + (x as i64 + i) as usize]; let k = (r + 1) as f32 - ((i * i + j * j) as f32).sqrt(); if q.is_nan() || k <= 0.0 { continue } sum += q * k; all += k; low = low.min(q); high = high.max(q) } }
        let flat = ((3.0 - (high - low)) / 1.5).clamp(0.0, 1.0); out.push(v + (sum / all - v) * flat)
    } } out
}
/// Turns the black of missing photos white and says how much of the picture it was. A few black pixels are shadows.
fn blank(p: &mut image::RgbaImage) -> f32 {
    let black = |p: &image::Rgba<u8>| p.0[..3].iter().all(|&c| c < 4); let n = p.pixels().filter(|p| black(p)).count() as f32 / 65536.0;
    if n > 0.02 { for q in p.pixels_mut() { if black(q) { *q = image::Rgba([255; 4]) } } } n
}
/// Height of the gutter and from there to the ridge, out of the measured heights of a roof.
fn roof(mut up: Vec<f32>) -> Option<(f32, Option<f32>)> {
    if up.is_empty() { return None } up.sort_by(f32::total_cmp); let at = |k: f32| up[((up.len() as f32 - 1.0) * k) as usize]; let (low, mid, rise) = (at(0.15), at(0.5), at(0.95) - at(0.15));
    Some(if up.len() < 6 { (mid, None) } else if !(0.9..=9.0).contains(&rise) { (mid, Some(0.0)) } else { (low - rise * 0.18, Some(rise * 1.18)) })
}
/// A road, and whether it is one half of a divided one. Paths, tracks and cycleways are left out.
fn road(p: Road, line: Vec<(f64, f64, f32)>) -> Option<(Way, bool)> {
    let form = p.form.as_deref()?.rsplit('/').next()?; if !matches!(form, "freeway" | "motorway" | "dualCarriageway" | "singleCarriageway" | "slipRoad" | "roundabout") || p.surface.as_deref() == Some("unpaved") { return None }
    let class = p.class.as_deref().and_then(|c| c.rsplit('/').next()); let fast = matches!(form, "freeway" | "motorway"); let carries = if fast { Carries::Motorway } else if matches!(class, Some("mainRoad" | "firstClass" | "secondClass")) { Carries::Main } else { Carries::Local };
    // The map does not say what is a street. Between two junctions close together a road without a class is taken for one.
    let long: f64 = line.windows(2).map(|q| { let (a, b) = (flat(&q[0]), flat(&q[1])); (b.0 - a.0).hypot(b.1 - a.1) }).sum(); let town = carries == Carries::Local && class.is_none() && form != "slipRoad" && long < 250.0;
    let lanes = p.lanes.filter(|n| *n > 0.0).unwrap_or(if fast { 2.0 } else { 1.0 }).clamp(1.0, 6.0); let width_m = if fast { lanes * 3.5 } else { f32::max(lanes * 3.1, 4.2) };
    Some((Way { line, carries, kmh: match carries { Carries::Motorway => 110.0, Carries::Main => 70.0, _ if town => 30.0, _ => 50.0 }, width_m, lanes: lanes as u8, one_way: 0, level: 0, town }, fast || form == "dualCarriageway"))
}
/// The map does not name bridges and tunnels, but its roads have surveyed heights: where one runs well above the ground it is a bridge, and well below it a tunnel. Cuts it there.
fn decks(w: Way, under: &dyn Fn(f64, f64) -> f32) -> Vec<Way> {
    let level = |a: &(f64, f64, f32), b: &(f64, f64, f32)| { let mut d: Vec<f32> = (1..8).filter_map(|k| { let u = k as f64 / 8.0; let g = under(a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u); g.is_finite().then(|| a.2 + (b.2 - a.2) * u as f32 - g) }).collect(); d.sort_by(f32::total_cmp); match d.get(d.len() / 2) { _ if a.2 == 0.0 || b.2 == 0.0 => 0, Some(&d) if d > 3.0 => 1i8, Some(&d) if d < -4.0 => -1, _ => 0 } };
    let mut out: Vec<Way> = vec![]; for q in w.line.windows(2) { let l = level(&q[0], &q[1]); match out.last_mut() { Some(o) if o.level == l => o.line.push(q[1]), _ => out.push(Way { line: q.to_vec(), level: l, ..w.clone() }) } } out
}
/// Which way the halves of divided roads are driven: on the right, so the other half lies on the left. Where none is near, both ways.
fn one_ways(ways: &mut [Way], split: &[bool]) {
    let halves: Vec<usize> = (0..ways.len()).filter(|&i| split[i]).collect(); let mut say = vec![0f64; ways.len()];
    for &i in &halves { for p in ways[i].line.windows(2) {
        let (a, b) = (flat(&p[0]), flat(&p[1])); let (dx, dy) = (b.0 - a.0, b.1 - a.1); let long = dx.hypot(dy); if long < 1.0 { continue } let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0); let mut best: Option<(f64, f64)> = None;
        for &j in &halves { if i == j || ways[i].carries != ways[j].carries { continue } for q in ways[j].line.windows(2) {
            let (c, d) = (flat(&q[0]), flat(&q[1])); let (ex, ey) = (d.0 - c.0, d.1 - c.1); let far = ex.hypot(ey); if far < 1.0 || ((dx * ex + dy * ey) / (long * far)).abs() < 0.94 { continue }
            let u = (((mid.0 - c.0) * ex + (mid.1 - c.1) * ey) / (far * far)).clamp(0.0, 1.0); let (px, py) = (c.0 + ex * u - mid.0, c.1 + ey * u - mid.1); let (away, side) = (px.hypot(py), (dx * py - dy * px) / long); if side.abs() > 4.0 && away < 45.0 && best.is_none_or(|b| away < b.0) { best = Some((away, side)) }
        } }
        if let Some((_, side)) = best { say[i] += long * side.signum() }
    } }
    for &i in &halves { ways[i].one_way = if say[i] == 0.0 { 0 } else { say[i].signum() as i8 } }
}
/// Metres east and north, good enough between neighbours.
fn flat(p: &(f64, f64, f32)) -> (f64, f64) { (p.1 * 111_300.0 * p.0.to_radians().cos(), p.0 * 111_200.0) }
fn outline(ring: &[Vec<f64>]) -> Vec<(f64, f64)> { let mut r: Vec<_> = ring.iter().filter(|p| p.len() > 1).map(|p| (p[1], p[0])).collect(); if r.len() > 1 && r.first() == r.last() { r.pop(); } r }
/// Positive when it runs counter-clockwise seen from above.
fn area(r: &[(f64, f64)]) -> f64 { (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.1 * b.0 - b.1 * a.0 }).sum() }

#[derive(Deserialize)] #[serde(bound = "P: DeserializeOwned")] struct Page<P> { features: Vec<Feature<P>> }
#[derive(Deserialize)] struct Feature<P> { geometry: Option<Shape>, properties: P }
/// Longitude first, and a height where one was measured.
#[derive(Deserialize)] #[serde(tag = "type", content = "coordinates")] enum Shape { LineString(Vec<Vec<f64>>), MultiLineString(Vec<Vec<Vec<f64>>>), Polygon(Vec<Vec<Vec<f64>>>), MultiPolygon(Vec<Vec<Vec<Vec<f64>>>>) }
impl Shape {
    fn polygons(self) -> Vec<Vec<Vec<Vec<f64>>>> { match self { Shape::Polygon(p) => vec![p], Shape::MultiPolygon(p) => p, _ => vec![] } }
    fn line(self) -> Vec<(f64, f64, f32)> { let l = match self { Shape::LineString(l) => l, Shape::MultiLineString(l) if l.len() == 1 => l.into_iter().flatten().collect(), _ => vec![] }; l.iter().filter(|p| p.len() > 1).map(|p| (p[1], p[0], p.get(2).filter(|z| **z > 0.0).map_or(0.0, |&z| z as f32))).collect() }
}
/// Codes of the Spanish base map: NAP a house, PAT a courtyard, IGL, CAT and ERM churches, NAV a works hall; whatever has a `TIPO_0057` is a light building.
#[derive(Deserialize)] struct House { #[serde(rename = "TIPO_0056")] kind: Option<String>, #[serde(rename = "DISTI_0056")] part: Option<String>, #[serde(rename = "ESTADO")] state: Option<String>, #[serde(rename = "TIPO_0057")] shed: Option<String>, #[serde(rename = "TIPO_1516B")] church: Option<String>, #[serde(rename = "TIPO_1513B")] works: Option<String> }
#[derive(Deserialize)] struct Pool { #[serde(rename = "nombre")] name: Option<String>, #[serde(rename = "persist")] lasting: Option<String> }
#[derive(Deserialize)] struct Road { #[serde(rename = "formofway_href")] form: Option<String>, #[serde(rename = "functionalclass")] class: Option<String>, #[serde(rename = "surfacecategory")] surface: Option<String>, #[serde(rename = "numberoflanes")] lanes: Option<f32> }
#[derive(Deserialize)] struct Rail { #[serde(rename = "numberoftracks")] tracks: Option<f32> }

#[cfg(test)]
mod tests {
    use super::*;
    fn way(line: Vec<(f64, f64, f32)>) -> Way { Way { line, carries: Carries::Motorway, kmh: 100.0, width_m: 7.0, lanes: 2, one_way: 0, level: 0, town: false } }
    #[test] fn the_border_runs_where_it_should() {
        for (name, la, lo, ours) in [("Palma", 39.5517, 2.7388, true), ("Maó", 39.8626, 4.2186, true), ("Ibiza", 38.8729, 1.3731, true), ("Formentera", 38.70, 1.45, true), ("Barcelona", 41.297, 2.083, true), ("Girona", 41.90, 2.76, true), ("Vielha", 42.70, 0.79, true), ("Canfranc", 42.75, -0.51, true), ("Bilbao", 43.30, -2.91, true),
            ("Perpignan", 42.70, 2.88, false), ("Andorra", 42.507, 1.522, false), ("Luchon", 42.79, 0.60, false), ("Biarritz", 43.47, -1.53, false), ("Saint-Jean-Pied-de-Port", 43.163, -1.237, false), ("Ajaccio", 41.92, 8.74, false)] { assert_eq!(spanish(la, lo), ours, "{name}") }
        assert!(isles(Tile::at(39.79, 2.69, 15)) && !isles(Tile::at(41.38, 2.17, 15)));
    }
    #[test] fn the_sea_is_nothing() {
        let mut h = grid(b"ncols        3\nnrows        3\nxllcorner    1.5\nyllcorner    2\ncellsize     37.6\n 0.000 -0.129 8.158\n 0.150 35.024 -1.220 \n 0.000 0.210 1440.5\n", 3).unwrap(); dry(&mut h);
        assert_eq!(h.iter().map(|v| v.is_finite()).collect::<Vec<_>>(), [false, false, true, false, true, false, false, true, true]); assert_eq!(h[8], 1440.5);
        assert!(grid(b"<?xml version='1.0'?><ServiceExceptionReport/>", 3).is_err() && grid(b"ncols 3\n 1 2 3\n", 3).is_err());
    }
    #[test] fn terraces_become_a_slope_and_cliffs_stay() {
        const N: usize = 77; let make = |f: &dyn Fn(usize) -> f32| even(&(0..N * N).map(|k| f(k % N)).collect::<Vec<_>>(), N, 6); let steepest = |h: &[f32]| (1..65).map(|i| (h[i] - h[i - 1]).abs()).fold(0.0, f32::max);
        let h = make(&|x| 5.0 + (x / 12) as f32); assert!(h.len() == 65 * 65 && steepest(&h) < 0.25, "{}", steepest(&h)); assert_eq!(steepest(&make(&|x| if x < 40 { 1.0 } else { 50.0 })), 49.0);
        let h = make(&|x| if x < 40 { f32::NAN } else { 2.0 }); assert!(h[33].is_nan() && h[34] == 2.0);
    }
    #[test] fn black_photos_are_blank() {
        let mut p = image::RgbaImage::from_fn(256, 256, |x, _| if x < 128 { image::Rgba([1, 0, 2, 255]) } else { image::Rgba([20, 60, 70, 255]) }); assert!((blank(&mut p) - 0.5).abs() < 1e-3); assert_eq!((p[(0, 0)].0[0], p[(200, 0)].0[0]), (255, 20));
        let mut p = image::RgbaImage::from_pixel(256, 256, image::Rgba([90, 90, 90, 255])); p[(3, 3)] = image::Rgba([0, 0, 0, 255]); blank(&mut p); assert_eq!(p[(3, 3)].0[0], 0);
    }
    #[test] fn roofs_have_gutters_and_ridges() {
        assert!(roof(vec![]).is_none()); assert_eq!(roof(vec![6.0; 20]).unwrap(), (6.0, Some(0.0))); let (h, r) = roof((0..=100).map(|k| 5.0 + k as f32 * 0.03).collect()).unwrap(); assert!((h - 5.0).abs() < 0.1 && (h + r.unwrap() - 8.0).abs() < 0.2, "{h} {r:?}");
    }
    #[test] fn a_road_over_a_valley_is_cut_into_a_bridge() {
        // Ground at 10 m with a valley, then a hill.
        let ground = |_: f64, o: f64| if (2.001..2.002).contains(&o) { 2.0 } else if (2.003..2.004).contains(&o) { 60.0 } else { 10.0 };
        let all = decks(way([2.0, 2.001, 2.002, 2.003, 2.004, 2.005].map(|o| (39.0, o, 10.5)).to_vec()), &ground); assert_eq!(all.iter().map(|w| w.level).collect::<Vec<_>>(), [0, 1, 0, -1, 0]); assert!(all.windows(2).all(|w| w[0].line.last() == w[1].line.first()));
        assert_eq!(decks(way(vec![(39.0, 2.0011, 0.0), (39.0, 2.0019, 0.0)]), &ground)[0].level, 0);
    }
    #[test] fn halves_are_driven_on_the_right() {
        let mut w = vec![way(vec![(39.0, 2.0, 0.0), (39.0, 2.01, 0.0)]), way(vec![(39.0002, 2.0, 0.0), (39.0002, 2.01, 0.0)]), way(vec![(39.1, 2.0, 0.0), (39.1, 2.01, 0.0)])]; one_ways(&mut w, &[true; 3]); assert_eq!(w.iter().map(|w| w.one_way).collect::<Vec<_>>(), [1, -1, 0]);
    }
    #[test] fn answers_are_read() {
        let p: Page<Road> = serde_json::from_str(r#"{"type":"FeatureCollection","features":[{"type":"Feature","id":"a","properties":{"functionalclass":"secondClass","surfacecategory":"paved","numberoflanes":2,"formofway_href":"http://inspire.ec.europa.eu/codelist/FormOfWayValue/singleCarriageway"},"geometry":{"type":"LineString","coordinates":[[2.7,39.75,275.4],[2.71,39.75,278.1]]}}]}"#).unwrap();
        let f = p.features.into_iter().next().unwrap(); let (w, apart) = road(f.properties, f.geometry.unwrap().line()).unwrap(); assert!(w.carries == Carries::Main && !apart && !w.town && w.lanes == 2 && (w.line[1].2 - 278.1).abs() < 0.01);
        let p: Page<Pool> = serde_json::from_str(r#"{"features":[{"properties":{"nombre":null,"persist":null},"geometry":{"type":"MultiPolygon","coordinates":[[[[2,39],[3,39],[3,40],[2,39]]]]}}]}"#).unwrap(); let r = p.features.into_iter().next().unwrap().geometry.unwrap().polygons(); let r = outline(&r[0][0]); assert!(r.len() == 3 && area(&r) > 0.0);
    }
    /// Asks every service about three places and prints what it found. Keeps its answers apart from the game's.
    #[test] #[ignore] fn palma_soller_and_barcelona_answer() {
        let w = crate::World::open(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/raw/es/cache")), false); let w = &w.0;
        for (name, la, lo) in [("Palma", 39.5696, 2.6502), ("Port de Sóller", 39.796, 2.690), ("Barcelona", 41.375, 2.180)] {
            let at = |z| Tile::at(la, lo, z); let h = w.es_heights(at(14)).unwrap(); let dry: Vec<f32> = h.iter().copied().filter(|v| v.is_finite()).collect(); let c = w.es_canopy(at(16)).unwrap(); let b = w.es_buildings(at(15)).unwrap(); let s = w.es_streets(at(14)).unwrap(); let lakes = w.es_water(at(12)).unwrap(); let p = w.es_photo(at(16)).unwrap();
            println!("{name}: {} % sea, highest {:.1} m; trees up to {} m; {} houses, tallest {:.1} m; {} ways, {} bridges, {} tunnels; {} lakes; photo {:?}", 100 - dry.len() * 100 / h.len(), dry.iter().copied().fold(0.0, f32::max), *c.quarter_m.iter().max().unwrap() as f32 / 4.0, b.len(), b.iter().map(|b| b.height_m).fold(0.0, f32::max), s.ways.len(), s.ways.iter().filter(|w| w.level > 0).count(), s.ways.iter().filter(|w| w.level < 0).count(), lakes.len(), p.dimensions());
            assert!(h.len() == 65 * 65 && !dry.is_empty() && !s.ways.is_empty() && isles(at(15)) != b.is_empty());
        }
        let far = w.es_heights(Tile::at(39.45, 2.65, 14)).unwrap(); assert!(far.iter().all(|v| v.is_nan())); assert!(w.es_photo(Tile::at(39.45, 2.65, 14)).is_err());
    }
}
