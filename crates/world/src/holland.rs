//! The Netherlands from its open data: heights from the national laser survey AHN, houses from the land registry BAG with their year, and roads,
//! railways and water from the topographic map TOP10NL. Heights are above the same sea level as everywhere else, so most of the land is below zero.
use crate::{Building, CELLS, Canopy, Carries, HALF, Inner, Roof, Streets, Use, Water, Way, airports::{airports, inside}};
use geo::Tile;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::HashMap, io::Read};

const FINE: usize = 256;
const MAP: &str = "https://api.pdok.nl/brt/top10nl/ogc/v1/collections";

impl Inner {
    /// Heights of the survey on a grid, north-west corner first; NaN where it has none, as under roofs and on water. `x`, `y` and `w` are Web Mercator metres.
    fn survey(&self, what: &str, x: f64, y: f64, w: f64, n: usize) -> Result<Vec<f32>, String> {
        let b = self.download(&format!("https://service.pdok.nl/rws/ahn/wcs/v1_0?service=WCS&version=1.0.0&request=GetCoverage&coverage={what}_05m&crs=EPSG:3857&bbox={x},{},{},{y}&width={n}&height={n}&format=image/tiff", y - w, x + w))?;
        let (wide, high, mut h) = tiff(&b)?; if (wide, high) != (n, n) { return Err(format!("the survey sent {wide} x {high} heights")) }
        for v in &mut h { if !(-30.0..700.0).contains(v) { *v = f32::NAN } } Ok(h)
    }
    /// The ground of a height tile, without holes. `far` is the coarse height of the whole world there.
    /// `beyond` has the ground on the other side of the border, for tiles that lie across it.
    pub(crate) fn polder(&self, t: Tile, far: impl Fn(f64, f64) -> f32, beyond: Option<Vec<f32>>) -> Result<Vec<f32>, String> {
        const N: usize = CELLS + 1; let w = 2.0 * HALF / (1u64 << t.z) as f64; let c = w / CELLS as f64 / 2.0; let (x, y) = (-HALF + t.x as f64 * w, HALF - t.y as f64 * w);
        let mut h = self.survey("dtm", x - c, y + c, w + 2.0 * c, N)?;
        if let Some(b) = beyond { for (k, (h, b)) in h.iter_mut().zip(b).enumerate() { let p = t.lat_lon((k % N) as f64 / (N - 1) as f64, (k / N) as f64 / (N - 1) as f64); if h.is_nan() && geo::Country::at(p.0, p.1) != geo::Country::Netherlands { *h = b } } }
        // Corners come from a source that all four neighbours share, edges only from what lies along the edge: so tiles fit together.
        let coarse = if t.z > 12 { let mut up = t; while up.z > 12 { up = up.parent() } Some(self.heights(up)?) } else { None };
        for (i, j) in [(0, 0), (N - 1, 0), (0, N - 1), (N - 1, N - 1)] { let k = j * N + i; if h[k].is_nan() {
            h[k] = match &coarse { Some(c) => { let (la, lo) = t.lat_lon((i / (N - 1)) as f64, (j / (N - 1)) as f64); c.at(la, lo).0 as f32 }, None => wet(far(i as f64, j as f64)) } } }
        for line in [(0, 1), ((N - 1) * N, 1), (0, N), (N - 1, N)] { bridge_gaps(&mut h, line.0, line.1, N) }
        close(&mut h, N); Ok(h)
    }
    pub(crate) fn dutch_canopy(&self, t: Tile) -> Result<Canopy, String> {
        let file = self.home(t).join(format!("canopy/{}/{}/{}.u8", t.z, t.x, t.y));
        if let Ok(quarter_m) = std::fs::read(&file) && quarter_m.len() == FINE * FINE { return Ok(Canopy { tile: t, size: FINE as u32, quarter_m }) }
        let w = 2.0 * HALF / (1u64 << t.z) as f64; let (x, y) = (-HALF + t.x as f64 * w, HALF - t.y as f64 * w); let top = self.survey("dsm", x, y, w, FINE)?; let ground = self.heights(t)?;
        let quarter_m: Vec<u8> = top.iter().enumerate().map(|(k, &h)| { let (la, lo) = t.lat_lon(((k % FINE) as f64 + 0.5) / FINE as f64, ((k / FINE) as f64 + 0.5) / FINE as f64); let v = h - ground.at(la, lo).0 as f32; if (0.5..60.0).contains(&v) { (v * 4.0).round() as u8 } else { 0 } }).collect();
        self.keep(&file, &quarter_m); Ok(Canopy { tile: t, size: FINE as u32, quarter_m })
    }
    pub(crate) fn dutch_buildings(&self, t: Tile) -> Result<Vec<Building>, String> { self.kept("buildings", t, || {
        const PAGE: usize = 1000; const SIDE: usize = 512; let ((n, w), (s, e)) = (t.lat_lon(0.0, 0.0), t.lat_lon(1.0, 1.0)); let mut all: Vec<Feature<Pand, Area>> = vec![];
        loop {
            let b = self.download(&format!("https://service.pdok.nl/lv/bag/wfs/v2_0?service=WFS&version=2.0.0&request=GetFeature&typeNames=bag:pand&outputFormat=application/json&srsName=EPSG:4326&count={PAGE}&startIndex={}&bbox={s},{w},{n},{e},urn:ogc:def:crs:EPSG::4326", all.len()))?;
            let page: Page<Pand, Area> = serde_json::from_slice(&b).map_err(|e| format!("houses {t:?}: {e}"))?; let last = page.features.len() < PAGE; all.extend(page.features); if last || all.len() > 12_000 { break }
        }
        if all.is_empty() { return Ok(vec![]) }
        let wide = 2.0 * HALF / (1u64 << t.z) as f64; let tops = self.survey("dsm", -HALF + t.x as f64 * wide, HALF - t.y as f64 * wide, wide, SIDE)?; let ground = self.heights(t)?;
        Ok(all.into_iter().filter(|f| f.properties.status.as_deref().is_none_or(|s| s.starts_with("Pand in gebruik") || s.starts_with("Verbouwing"))).filter_map(|f| {
            let mut ring = outline(f.geometry.coordinates.first()?); if ring.len() < 3 || Tile::at(ring[0].0, ring[0].1, t.z) != t { return None } if area(&ring) < 0.0 { ring.reverse() }
            let ground_m = ring.iter().map(|q| ground.at(q.0, q.1).0 as f32).fold(f32::MAX, f32::min);
            // Every measured height above the outline, from low to high.
            let px = |q: &(f64, f64)| { let (x, y) = Tile::units(q.0, q.1, t.z); ((x - t.x as f64) * SIDE as f64, (y - t.y as f64) * SIDE as f64) }; let on: Vec<_> = ring.iter().map(px).collect(); let (mut a, mut b) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)); for p in &on { a = (a.0.min(p.0), a.1.min(p.1)); b = (b.0.max(p.0), b.1.max(p.1)) }
            let mut up: Vec<f32> = vec![]; for y in a.1.floor().max(0.0) as usize..(b.1.ceil().max(0.0) as usize).min(SIDE) { for x in a.0.floor().max(0.0) as usize..(b.0.ceil().max(0.0) as usize).min(SIDE) { let h = tops[y * SIDE + x] - ground_m; if h > 1.2 && inside(&on, x as f64 + 0.5, y as f64 + 0.5) { up.push(h) } } }
            up.sort_by(f32::total_cmp); let at = |k: f32| up.get(((up.len() as f32 - 1.0) * k) as usize).copied();
            let (height_m, ridge_m) = match (at(0.15), at(0.5), at(0.95)) {
                (Some(low), Some(mid), Some(high)) if up.len() >= 6 => { let rise = high - low; if rise < 0.9 || rise > 9.0 { (mid, Some(0.0)) } else { (low - rise * 0.18, Some(rise * 1.18)) } }
                (_, Some(mid), _) => (mid, None), _ => (3.0, None) };
            let height_m = height_m.clamp(2.0, 180.0); let uses = f.properties.uses.as_deref().unwrap_or(""); let homes = uses.contains("woon"); let size = area(&ring).abs() / 2.0 * 111_200.0 * 68_000.0;
            let hangar = airports().iter().any(|a| a.hangars.iter().any(|h| inside(&ring, h.0, h.1)));
            let use_ = if hangar { Use::Hangar } else if homes { Use::House } else if uses.contains("industrie") { Use::Industry } else { Use::Other };
            Some(Building { ring, ground_m, height_m, use_, ridge_m, roof: Roof::Unknown, light: !homes && size < 24.0 && uses.is_empty(), year: f.properties.year.filter(|y| (1000..2100).contains(y)).unwrap_or(1975) as u16 })
        }).collect())
    }) }
    pub(crate) fn dutch_water(&self, t: Tile) -> Result<Vec<Water>, String> { self.kept("water", t, || {
        let ground = self.heights(t)?;
        Ok(self.items::<Pool, Area>("waterdeel_vlak", t)?.into_iter().filter(|f| { let p = &f.properties; !p.how.as_deref().is_some_and(|h| h.contains("overkluisd") || h.contains("duiker")) && p.kind.as_deref() != Some("droogvallend") }).filter_map(|f| {
            let rings: Vec<_> = f.geometry.coordinates.iter().map(|r| outline(r)).collect(); if rings.first()?.len() < 3 { return None }
            let mut low: Vec<f32> = rings[0].iter().map(|q| ground.at(q.0, q.1).0 as f32).collect(); low.sort_by(f32::total_cmp); let level_m = low[low.len() / 4]; let levels = rings.iter().map(|r| vec![level_m; r.len()]).collect();
            let kind = f.properties.kind.as_deref().unwrap_or(""); Some(Water { name: f.properties.name.unwrap_or_default(), rings, level_m, levels, flowing: kind == "waterloop" })
        }).collect())
    }) }
    pub(crate) fn dutch_streets(&self, t: Tile) -> Result<Streets, String> {
        #[derive(Serialize, Deserialize)] enum One { Way(Way), Lot(Vec<(f64, f64)>) }
        let all = self.kept("streets", t, || {
            let (roads, rails, faces) = std::thread::scope(|s| { let a = s.spawn(|| self.items::<Road, Line>("wegdeel_hartlijn", t)); let b = s.spawn(|| self.items::<Rail, Line>("spoorbaandeel_lijn", t)); let c = s.spawn(|| self.items::<Road, Area>("wegdeel_vlak", t)); (a.join().unwrap(), b.join().unwrap(), c.join().unwrap()) });
            let (roads, rails) = (roads?, rails?); let here = |l: &[Vec<f64>]| l.len() > 1 && l[0].len() > 1 && Tile::at(l[0][1], l[0][0], t.z) == t;
            let level = |h: &Option<String>| match h.as_deref() { Some(h) if h.contains("tunnel") || h.contains("overkluisd") => -1i8, Some(h) if h.contains("brug") => 1, _ => 0 };
            let mut split = vec![]; let mut ways: Vec<Way> = roads.into_iter().filter(|f| here(&f.geometry.coordinates)).filter_map(|f| {
                let p = f.properties; let whose = p.whose.as_deref().unwrap_or(""); if !(whose.contains("snelverkeer") || whose.contains("gemengd")) || p.status.as_deref().is_some_and(|s| !s.contains("in gebruik")) { return None }
                let kind = p.kind.as_deref().unwrap_or(""); let carries = if kind.contains("autosnelweg") { Carries::Motorway } else if kind.contains("hoofdweg") || kind.contains("regionale weg") { Carries::Main } else if kind.contains("lokale weg") || kind.contains("straat") { Carries::Local } else { return None };
                let wide = match p.wide.as_deref() { Some(w) if w.starts_with('>') => 7.4, Some(w) if w.starts_with('4') => 5.4, Some(w) if w.starts_with('2') => 3.4, _ => 5.0 }; let apart = p.apart.as_deref() == Some("ja"); let lanes = p.lanes.filter(|n| *n > 0.0).unwrap_or(if carries == Carries::Motorway { 2.0 } else if apart { if wide > 7.0 { 2.0 } else { 1.0 } } else { 2.0 }).clamp(1.0, 5.0);
                let town = kind.contains("straat"); split.push(apart); Some(Way { line: points(&f.geometry.coordinates), carries, kmh: match carries { Carries::Motorway => 100.0, Carries::Main => 80.0, _ if town => 30.0, _ => 55.0 }, width_m: if carries == Carries::Motorway { lanes * 3.5 } else { f32::max(wide, lanes * 2.8) }, lanes: lanes as u8, one_way: 0, level: level(&p.how), town })
            }).collect();
            one_ways(&mut ways, &split);
            ways.extend(rails.into_iter().filter(|f| here(&f.geometry.coordinates) && f.properties.kind.as_deref() == Some("trein")).map(|f| { let p = f.properties; let tracks = if p.tracks.as_deref() == Some("enkel") { 1 } else { 2 }; Way { line: points(&f.geometry.coordinates), carries: Carries::Train, kmh: 120.0, width_m: tracks as f32 * 4.2, lanes: tracks, one_way: 0, level: level(&p.how), town: false } }));
            // A bridge is not part of the ground; its deck was seen from above.
            if ways.iter().any(|w| w.level > 0) && let Ok(top) = { let w = 2.0 * HALF / (1u64 << t.z) as f64; self.survey("dsm", -HALF + t.x as f64 * w, HALF - t.y as f64 * w, w, 640) } {
                let see = |q: &(f64, f64, f32)| { let (x, y) = Tile::units(q.0, q.1, t.z); let (i, j) = (((x - t.x as f64) * 640.0) as i64, ((y - t.y as f64) * 640.0) as i64); let mut v: Vec<f32> = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter_map(|d| { let (i, j) = (i + d.0, j + d.1); ((0..640).contains(&i) && (0..640).contains(&j)).then(|| top[(j * 640 + i) as usize]).filter(|v| v.is_finite()) }).collect(); v.sort_by(f32::total_cmp); v.get(v.len() / 2).copied() };
                for w in ways.iter_mut().filter(|w| w.level > 0) { let deck: Vec<Option<f32>> = w.line.iter().map(see).collect(); let mut known: Vec<f32> = deck.iter().flatten().copied().collect(); known.sort_by(f32::total_cmp); let Some(&mid) = known.get(known.len() / 2) else { continue }; for (q, d) in w.line.iter_mut().zip(deck) { let z = d.filter(|d| (d - mid).abs() < 6.0).unwrap_or(mid); q.2 = if z == 0.0 { 0.01 } else { z } } }
            }
            let lots = faces.unwrap_or_default().into_iter().filter(|f| f.properties.kind.as_deref().is_some_and(|k| k.contains("parkeer"))).filter_map(|f| { let r = outline(f.geometry.coordinates.first()?); (r.len() > 2 && Tile::at(r[0].0, r[0].1, t.z) == t).then_some(One::Lot(r)) });
            let mut all: Vec<One> = ways.into_iter().map(One::Way).collect(); all.extend(lots); Ok(all)
        })?;
        let mut s = Streets::default(); for o in all { match o { One::Way(w) => s.ways.push(w), One::Lot(l) => s.lots.push(l) } } Ok(s)
    }
    /// What `make` makes, from disk if it was made before.
    pub(crate) fn kept<T: Serialize + DeserializeOwned>(&self, folder: &str, t: Tile, make: impl FnOnce() -> Result<Vec<T>, String>) -> Result<Vec<T>, String> {
        let file = self.home(t).join(format!("{folder}/{}/{}/{}.json", t.z, t.x, t.y)); if let Some(kept) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) { return Ok(kept) }
        let made = make()?; if let Ok(b) = serde_json::to_vec(&made) { self.keep(&file, &b) } Ok(made)
    }
    /// Everything of one kind that touches a tile.
    fn items<P: DeserializeOwned, G: DeserializeOwned>(&self, kind: &str, t: Tile) -> Result<Vec<Feature<P, G>>, String> {
        let ((n, w), (s, e)) = (t.lat_lon(0.0, 0.0), t.lat_lon(1.0, 1.0)); let mut next = Some(format!("{MAP}/{kind}/items?f=json&limit=1000&bbox={w},{s},{e},{n}")); let mut all = vec![];
        while let Some(url) = next.take() {
            let page: Page<P, G> = serde_json::from_slice(&self.download(&url)?).map_err(|e| format!("{kind} {t:?}: {e}"))?; all.extend(page.features);
            // Only ever back to the same service.
            if all.len() < 20_000 { next = page.links.into_iter().find(|l| l.rel == "next").map(|l| l.href).filter(|h| h.starts_with("https://api.pdok.nl/")) }
        }
        Ok(all)
    }
}
/// The sea floor and the floors of the lakes count as water level; the deepest polder lies nearly seven metres below the sea.
fn wet(h: f32) -> f32 { if h < -7.2 { 0.0 } else { h.min(330.0) } }
/// Fills the holes of one row or column in a straight line from one known height to the next. Both ends are known.
fn bridge_gaps(h: &mut [f32], from: usize, step: usize, n: usize) {
    let mut last = 0; for i in 1..n { if h[from + i * step].is_nan() { continue } let (a, b) = (h[from + last * step], h[from + i * step]); for k in last + 1..i { h[from + k * step] = a + (b - a) * (k - last) as f32 / (i - last) as f32 } last = i }
}
/// Fills the holes inside: from the rim inwards, and then even.
fn close(h: &mut [f32], n: usize) {
    let holes: Vec<usize> = (0..n * n).filter(|&k| h[k].is_nan()).collect(); let mut open = holes.clone();
    while !open.is_empty() { let mut found = vec![]; for &k in &open { let near = [k - 1, k + 1, k - n, k + n]; let v: Vec<f32> = near.iter().map(|&q| h[q]).filter(|v| v.is_finite()).collect(); if !v.is_empty() { found.push((k, v.iter().sum::<f32>() / v.len() as f32)) } } if found.is_empty() { break } for (k, v) in found { h[k] = v } open.retain(|&k| h[k].is_nan()) }
    for _ in 0..24 { for &k in &holes { h[k] = (h[k - 1] + h[k + 1] + h[k - n] + h[k + n]) / 4.0 } }
}
/// The map says that a road has two separate halves, not which way each is driven. People drive on the right, so the other half is always on the left;
/// where one piece cannot tell, the pieces before and after it can.
fn one_ways(ways: &mut [Way], split: &[bool]) {
    let flat = |p: &(f64, f64, f32)| (p.1 * 68_000.0, p.0 * 111_200.0); let halves: Vec<usize> = (0..ways.len()).filter(|&i| split[i]).collect(); let mut say = vec![0f64; ways.len()];
    for &i in &halves {
        let l = &ways[i].line; for k in 1..l.len() { let (a, b) = (flat(&l[k - 1]), flat(&l[k])); let (dx, dy) = (b.0 - a.0, b.1 - a.1); let long = dx.hypot(dy); if long < 1.0 { continue } let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0); let mut best: Option<(f64, f64)> = None;
            for &j in &halves { if i == j || ways[i].carries != ways[j].carries { continue } for q in ways[j].line.windows(2) { let (c, d) = (flat(&q[0]), flat(&q[1])); let (ex, ey) = (d.0 - c.0, d.1 - c.1); let far = ex.hypot(ey); if far < 1.0 || ((dx * ex + dy * ey) / (long * far)).abs() < 0.94 { continue }
                let u = (((mid.0 - c.0) * ex + (mid.1 - c.1) * ey) / (far * far)).clamp(0.0, 1.0); let (px, py) = (c.0 + ex * u - mid.0, c.1 + ey * u - mid.1); let away = px.hypot(py); let side = (dx * py - dy * px) / long; if side.abs() > 5.0 && away < 45.0 && best.is_none_or(|b| away < b.0) { best = Some((away, side)) } } }
            if let Some((_, side)) = best { say[i] += long * side.signum() }
        }
    }
    let key = |p: &(f64, f64, f32)| ((p.0 * 1e6).round() as i64, (p.1 * 1e6).round() as i64); let mut ends: HashMap<(i64, i64), Vec<(usize, bool)>> = HashMap::new(); for &i in &halves { let l = &ways[i].line; ends.entry(key(&l[0])).or_default().push((i, true)); ends.entry(key(&l[l.len() - 1])).or_default().push((i, false)) }
    for _ in 0..6 { let old = say.clone(); for v in ends.values() { if let [(a, sa), (b, sb)] = v[..] { let same = if sa != sb { 1.0 } else { -1.0 }; say[a] += old[b].clamp(-400.0, 400.0) * 0.6 * same; say[b] += old[a].clamp(-400.0, 400.0) * 0.6 * same } } }
    for &i in &halves { ways[i].one_way = if say[i] < 0.0 { -1 } else { 1 } }
}
fn points(l: &[Vec<f64>]) -> Vec<(f64, f64, f32)> { l.iter().filter(|p| p.len() > 1).map(|p| (p[1], p[0], 0.0)).collect() }
fn outline(ring: &[Vec<f64>]) -> Vec<(f64, f64)> { let mut r: Vec<_> = ring.iter().filter(|p| p.len() > 1).map(|p| (p[1], p[0])).collect(); if r.len() > 1 && r.first() == r.last() { r.pop(); } r }
fn area(r: &[(f64, f64)]) -> f64 { (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.1 * b.0 - b.1 * a.0 }).sum() }

/// One layer of 32-bit numbers from a TIFF file as the height service writes them: strips or tiles, plain or deflated, with or without prediction.
fn tiff(b: &[u8]) -> Result<(usize, usize, Vec<f32>), String> {
    let bad = |w: &str| format!("not a height picture: {w}: {}", String::from_utf8_lossy(&b[..b.len().min(100)])); let little = match b.get(..4) { Some([0x49, 0x49, 42, 0]) => true, Some([0x4d, 0x4d, 0, 42]) => false, _ => return Err(bad("wrong beginning")) };
    let int = |at: usize, n: usize| -> Option<usize> { let s = b.get(at..at.checked_add(n)?)?; Some(if little { s.iter().rev().fold(0, |a, &v| a << 8 | v as usize) } else { s.iter().fold(0, |a, &v| a << 8 | v as usize) }) };
    let start = int(4, 4).ok_or_else(|| bad("too short"))?; let mut tags: HashMap<usize, Vec<usize>> = HashMap::new();
    for k in 0..int(start, 2).ok_or_else(|| bad("no list"))? { let o = start + 2 + k * 12; let (Some(tag), Some(kind), Some(count)) = (int(o, 2), int(o + 2, 2), int(o + 4, 4)) else { return Err(bad("broken list")) }; let size = match kind { 3 => 2, 4 => 4, _ => continue }; let from = if size * count <= 4 { o + 8 } else { int(o + 8, 4).ok_or_else(|| bad("broken list"))? }; if count > 1 << 20 { return Err(bad("too long a list")) } tags.insert(tag, (0..count).filter_map(|i| int(from + i * size, size)).collect()); }
    let one = |t: usize, usual: usize| tags.get(&t).and_then(|v| v.first().copied()).unwrap_or(usual); let (w, h) = (one(256, 0), one(257, 0)); if w == 0 || h == 0 || w > 8192 || h > 8192 || one(258, 0) != 32 || one(277, 1) != 1 || one(339, 1) != 3 { return Err(bad("another kind")) }
    let (tw, th, offs, lens) = if tags.contains_key(&324) { (one(322, 0), one(323, 0), &tags[&324], tags.get(&325)) } else { (w, one(278, h).min(h), tags.get(&273).ok_or_else(|| bad("no data"))?, tags.get(&279)) }; if tw == 0 || th == 0 || tw > 8192 || th > 8192 { return Err(bad("no size")) }
    let across = w.div_ceil(tw); let mut out = vec![f32::NAN; w * h];
    for (k, &at) in offs.iter().enumerate() {
        let (x0, y0) = (k % across * tw, k / across * th); if y0 >= h { break } let rows = if tags.contains_key(&324) { th } else { th.min(h - y0) }; let n = lens.and_then(|l| l.get(k)).copied().unwrap_or(0); let raw = b.get(at..at + n).ok_or_else(|| bad("cut short"))?; let mut data = vec![];
        match one(259, 1) { 1 => data.extend(raw), 8 | 32946 => { flate2::read::ZlibDecoder::new(raw).take((tw * rows * 4) as u64).read_to_end(&mut data).map_err(|e| bad(&e.to_string()))?; } c => return Err(bad(&format!("packed in way {c}"))) } if data.len() < tw * rows * 4 { return Err(bad("too little data")) }
        for y in 0..rows { if y0 + y >= h { break } let row = &mut data[y * tw * 4..(y + 1) * tw * 4];
            // Prediction 3: the four bytes of all numbers lie apart, highest first, each as the difference to the one before.
            let value: Box<dyn Fn(usize) -> f32> = match one(317, 1) { 3 => { for i in 1..row.len() { row[i] = row[i].wrapping_add(row[i - 1]) } let row = row.to_vec(); Box::new(move |x| f32::from_be_bytes([row[x], row[tw + x], row[2 * tw + x], row[3 * tw + x]])) } 1 => { let row = row.to_vec(); Box::new(move |x| { let v = [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]]; if little { f32::from_le_bytes(v) } else { f32::from_be_bytes(v) } }) } p => return Err(bad(&format!("prediction {p}"))) };
            for x in 0..tw.min(w - x0) { out[(y0 + y) * w + x0 + x] = value(x) } }
    }
    Ok((w, h, out))
}

#[derive(Deserialize)] #[serde(bound = "P: DeserializeOwned, G: DeserializeOwned")] struct Page<P, G> { features: Vec<Feature<P, G>>, #[serde(default)] links: Vec<Link> }
#[derive(Deserialize)] struct Link { rel: String, href: String }
#[derive(Deserialize)] struct Feature<P, G> { geometry: G, properties: P }
#[derive(Deserialize)] struct Line { coordinates: Vec<Vec<f64>> }
#[derive(Deserialize)] struct Area { coordinates: Vec<Vec<Vec<f64>>> }
#[derive(Deserialize)] struct Pand { #[serde(rename = "bouwjaar")] year: Option<i32>, status: Option<String>, #[serde(rename = "gebruiksdoel")] uses: Option<String> }
#[derive(Deserialize)] struct Pool { #[serde(rename = "typewater")] kind: Option<String>, #[serde(rename = "naamnl")] name: Option<String>, #[serde(rename = "fysiekvoorkomen")] how: Option<String> }
#[derive(Deserialize)] struct Road { #[serde(rename = "typeweg")] kind: Option<String>, #[serde(rename = "hoofdverkeersgebruik")] whose: Option<String>, #[serde(rename = "verhardingsbreedteklasse")] wide: Option<String>, #[serde(rename = "aantalrijstroken")] lanes: Option<f32>, #[serde(rename = "gescheidenrijbaan")] apart: Option<String>, #[serde(rename = "fysiekvoorkomen")] how: Option<String>, status: Option<String> }
#[derive(Deserialize)] struct Rail { #[serde(rename = "typespoorbaan")] kind: Option<String>, #[serde(rename = "aantalsporen")] tracks: Option<String>, #[serde(rename = "fysiekvoorkomen")] how: Option<String> }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn holes_are_filled_evenly() { let mut h = vec![f32::NAN; 49]; for k in 0..7 { h[k] = 1.0; h[42 + k] = 3.0; h[k * 7] = 1.0 + k as f32 / 3.0; h[k * 7 + 6] = 1.0 + k as f32 / 3.0 } h[14] = f32::NAN; bridge_gaps(&mut h, 0, 7, 7); assert!((h[14] - 5.0 / 3.0).abs() < 1e-5); close(&mut h, 7); println!("{:?}", &h[21..28]); assert!(h.iter().all(|v| v.is_finite()) && (h[24] - 2.0).abs() < 0.05) }
    #[test] fn halves_of_a_road_are_driven_on_the_right() {
        let way = |line: Vec<(f64, f64, f32)>| Way { line, carries: Carries::Motorway, kmh: 100.0, width_m: 7.0, lanes: 2, one_way: 0, level: 0, town: false };
        // Two halves running east, both drawn from west to east: the southern one is driven eastwards, the northern one westwards. The third goes on from the southern one, drawn backwards, out of sight of the other half.
        let mut w = vec![way(vec![(52.0, 4.90, 0.0), (52.0, 4.91, 0.0)]), way(vec![(52.0002, 4.90, 0.0), (52.0002, 4.91, 0.0)]), way(vec![(52.0, 4.93, 0.0), (52.0, 4.91, 0.0)])]; one_ways(&mut w, &[true; 3]); assert_eq!(w.iter().map(|w| w.one_way).collect::<Vec<_>>(), [1, -1, -1]);
    }
}
