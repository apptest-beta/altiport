//! Buildings from their measured outlines and heights: walls, and roofs as they are built in Savoy, low and with wide eaves, or in Holland, steep and with hardly any.
use crate::shape::{self, Sheet, area, cut, linear};
use bevy::{math::{DVec2, DVec3}, prelude::*};
use common::{geo::{self, Tile}, world::{Building, Photo, Roof, Use, airports}};

/// What a face is made of; `house.wesl` reads it from the whole part of the colour's alpha. The fraction is the building's own random number.
#[derive(Clone, Copy, Debug, PartialEq)] #[repr(u8)] enum Stuff { Plaster, Chalet, Slate, Tiles, Metal, Gravel, Sheet, Door, Timber, Stone, Block, Brick, Glass }
pub struct Made { pub centre: DVec3, /// With balconies, chimneys and thick eaves, and the same buildings without them.
    pub near: Sheet, pub far: Sheet }

/// A number from 0 to 1 that always belongs to the same place.
pub fn chance(at: (f64, f64), salt: u32) -> f32 {
    let mut h = (at.0 * 1e6) as i64 as u32 ^ ((at.1 * 1e6) as i64 as u32).rotate_left(16) ^ salt.wrapping_mul(0x9E37_79B9);
    for m in [0x85EB_CA6B, 0xC2B2_AE35] { h = (h ^ (h >> 15)).wrapping_mul(m) } (h ^ (h >> 16)) as f32 / u32::MAX as f32
}
/// The smallest rectangle round a shape: middle, unit vector along its long side, half its length and width.
#[derive(Clone, Copy)] struct Rect { mid: DVec2, along: DVec2, half: DVec2 }
fn rect(p: &[DVec2]) -> Rect {
    (0..p.len()).map(|i| {
        let u = (p[(i + 1) % p.len()] - p[i]).normalize_or(DVec2::X); let v = u.perp(); let (mut lo, mut hi) = (DVec2::MAX, DVec2::MIN);
        for q in p { let c = DVec2::new(q.dot(u), q.dot(v)); lo = lo.min(c); hi = hi.max(c) }
        let (half, c) = ((hi - lo) / 2.0, (hi + lo) / 2.0); let mid = u * c.x + v * c.y; if half.x >= half.y { Rect { mid, along: u, half } } else { Rect { mid, along: v, half: half.yx() } }
    }).min_by(|a, b| (a.half.x * a.half.y).total_cmp(&(b.half.x * b.half.y))).unwrap()
}
/// Drops corners that hardly turn.
fn plain(p: &[DVec2]) -> Vec<DVec2> {
    let mut p = p.to_vec();
    loop { let n = p.len(); if n < 4 { return p } let Some(i) = (0..n).find(|&i| { let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]); let l = (c - a).length().max(1e-3); (b - a).perp_dot(c - a).abs() / l < 0.25 }) else { return p }; p.remove(i); }
}
/// Cuts an L, T or U into wings, each close to a rectangle and roofed by itself.
fn wings(p: Vec<DVec2>, more: u32, out: &mut Vec<Vec<DVec2>>) {
    let full = |p: &[DVec2]| { let r = rect(p); r.half.x * r.half.y * 4.0 }; let n = p.len();
    if more == 0 || n < 5 || n > 24 || area(&p) / 2.0 > 0.84 * full(&p) { out.push(p); return }
    let mut best: Option<(f64, Vec<DVec2>, Vec<DVec2>)> = None;
    for i in 0..n { let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]); if (b - a).perp_dot(c - b) >= 0.0 { continue }
        for dir in [(b - a).normalize_or_zero(), (b - c).normalize_or_zero()] {
            // From an inner corner straight on to the wall opposite.
            let hit = (0..n).filter(|&k| k != i && (k + 1) % n != i).filter_map(|k| { let (s, e) = (p[k], p[(k + 1) % n]); let w = e - s; let d = dir.perp_dot(w); if d.abs() < 1e-9 { return None } let (t, u) = ((s - b).perp_dot(w) / d, (s - b).perp_dot(dir) / d); (t > 0.3 && (0.0..=1.0).contains(&u)).then_some((t, k)) }).min_by(|x, y| x.0.total_cmp(&y.0));
            let Some((t, k)) = hit else { continue }; let x = b + dir * t;
            let walk = |from: usize, to: usize| { let mut v = vec![]; let mut j = from; loop { v.push(p[j]); if j == to { break } j = (j + 1) % n } v };
            let mut one = walk(i, k); one.push(x); let mut two = walk((k + 1) % n, i); two.push(x); let (one, two) = (plain(&one), plain(&two));
            if one.len() < 3 || two.len() < 3 || area(&one) < 12.0 || area(&two) < 12.0 { continue }
            let score = full(&one) + full(&two); if best.as_ref().is_none_or(|b| score < b.0) { best = Some((score, one, two)) }
        }
    }
    match best { Some((s, a, b)) if s < full(&p) * 0.95 => { wings(a, more - 1, out); wings(b, more - 1, out) } _ => out.push(p) }
}
/// Moves every wall outwards by `d`.
fn grown(p: &[DVec2], d: f64) -> Vec<DVec2> {
    let n = p.len(); (0..n).map(|i| { let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]); let (m, k) = (-(b - a).normalize_or_zero().perp(), -(c - b).normalize_or_zero().perp()); let s = m + k; b + s * (d / (s.length_squared() / 2.0).max(0.35)) }).collect()
}

struct Site<'a> { sheet: &'a mut Sheet, base: Vec3, east: Vec3, north: Vec3, up: Vec3, seed: f32, altitude: f32, fine: bool }
impl Site<'_> {
    fn at(&self, p: DVec2, h: f32) -> Vec3 { self.base + self.east * p.x as f32 + self.north * p.y as f32 + self.up * h }
    fn coat(&self, s: Stuff, c: Vec3) -> Vec4 { c.extend(s as u8 as f32 + (1.0 + (self.seed * 254.0).floor()) / 256.0) }
    /// A wall from below the ground to `top` at both of its corners; `run` is how far along the building's side it begins, of `side` metres.
    fn wall(&mut self, a: DVec2, b: DVec2, top: (f32, f32), run: f32, side: f32, s: Stuff, c: Vec3) {
        const FOOT: f32 = -2.0; let d = (b - a).normalize_or_zero(); let n = self.east * d.y as f32 - self.north * d.x as f32; let (w, coat) = ((b - a).length() as f32, self.coat(s, c)); let side = (side * 8.0).round() / 8.0;
        for (p, h, x, t) in [(a, FOOT, run, top.0), (b, FOOT, run + w, top.1), (b, top.1, run + w, top.1), (a, top.0, run, top.0)] { let at = self.at(p, h); self.sheet.vertex(at, n, Vec2::new(x, h), Vec2::new(side, t), coat); } self.sheet.fan(4);
    }
    fn block(&mut self, p: DVec2, h: f32, along: DVec2, half: Vec3, s: Stuff, c: Vec3) {
        let (x, y) = (self.east * along.x as f32 + self.north * along.y as f32, self.east * -along.y as f32 + self.north * along.x as f32); let (mid, first) = (self.at(p, h), self.sheet.at.len()); let coat = self.coat(s, c);
        self.sheet.block(mid, x * half.x, self.up * half.z, -y * half.y, coat);
        for k in first..self.sheet.at.len() { let d = self.sheet.at[k] - mid; let flat = self.sheet.normal[k].dot(self.up).abs() > 0.5; self.sheet.uv[k] = Vec2::new(d.dot(x) + if flat { 0.0 } else { d.dot(y) }, if flat { d.dot(y) } else { d.dot(self.up) }); self.sheet.uv_b[k] = Vec2::new(if flat { self.altitude } else { 0.0 }, 0.0) }
    }
    /// A roof that falls away on both sides of a ridge along `r`.
    fn gable(&mut self, p: &[DVec2], r: Rect, eaves: f32, slope: f32, over: f64, s: Stuff, c: Vec3, wood: Vec3) {
        let across = r.along.perp(); let snug = area(p) / 2.0 > 0.93 * r.half.x * r.half.y * 4.0; let half = r.half.y as f32;
        let plan = if snug { let (u, v) = (r.along * (r.half.x + over), across * (r.half.y + over)); vec![r.mid - u - v, r.mid + u - v, r.mid + u + v, r.mid - u + v] } else { grown(p, over) };
        let height = |q: DVec2| eaves + 0.06 + (half - (q - r.mid).dot(across).abs() as f32) * slope;
        for s_ in [1.0, -1.0] {
            let part = cut(&plan, |q| (q - r.mid).dot(across) * s_); if part.len() < 3 { continue }
            let down = across * s_; let n = (self.up + (self.east * down.x as f32 + self.north * down.y as f32) * slope).normalize(); let long = (1.0 + slope * slope).sqrt();
            for t in shape::triangles(&part, &[]) {
                let coat = self.coat(s, c); for q in t { let d = q - r.mid; let at = self.at(q, height(q)); self.sheet.vertex(at, n, Vec2::new((d.dot(r.along) * s_) as f32, -d.dot(down) as f32 * long), Vec2::new(self.altitude, 0.0), coat); } self.sheet.fan(3);
                if self.fine { let coat = self.coat(Stuff::Timber, wood * 0.7); for q in [t[0], t[2], t[1]] { let at = self.at(q, height(q) - 0.24); let d = q - r.mid; self.sheet.vertex(at, -n, Vec2::new(d.dot(down) as f32, d.dot(r.along) as f32), Vec2::ZERO, coat); } self.sheet.fan(3) }
            }
            // The edge boards, except along the ridge.
            if self.fine { for i in 0..part.len() { let (a, b) = (part[i], part[(i + 1) % part.len()]); if ((a - r.mid).dot(across).abs() < 1e-6 && (b - r.mid).dot(across).abs() < 1e-6) || a.distance_squared(b) < 1e-4 { continue }
                let d = (b - a).normalize(); let n = self.east * d.y as f32 - self.north * d.x as f32; let coat = self.coat(Stuff::Timber, wood); let w = (b - a).length() as f32;
                for (q, h, x) in [(a, -0.24, 0.0), (b, -0.24, w), (b, 0.0, w), (a, 0.0, 0.0)] { let at = self.at(q, height(q) + h); self.sheet.vertex(at, n, Vec2::new(h, x), Vec2::ZERO, coat); } self.sheet.fan(4) } }
        }
    }
    fn flat(&mut self, p: &[DVec2], h: f32, s: Stuff, c: Vec3) { let coat = self.coat(s, c); let up = self.up; for t in shape::triangles(p, &[]) { for q in t { let at = self.at(q, h); self.sheet.vertex(at, up, q.as_vec2(), Vec2::new(self.altitude, 0.0), coat); } self.sheet.fan(3) } }
    /// Eight sides up to a point.
    fn spire(&mut self, p: DVec2, h: f32, wide: f64, tall: f32, s: Stuff, c: Vec3) {
        let k = |i: usize| { let a = (i as f64 + 0.5) * std::f64::consts::FRAC_PI_4; p + DVec2::new(a.cos(), a.sin()) * wide }; let coat = self.coat(s, c);
        for i in 0..8 { let q = [self.at(k(i), h), self.at(k(i + 1), h), self.at(p, h + tall)]; let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize(); for (j, at) in q.into_iter().enumerate() { self.sheet.vertex(at, n, [Vec2::ZERO, Vec2::X * wide as f32 * 0.77, Vec2::new(wide as f32 * 0.38, tall)][j], Vec2::new(self.altitude, 0.0), coat); } self.sheet.fan(3) }
    }
}
fn pick<T: Copy>(of: &[T], by: f32) -> T { of[((by * of.len() as f32) as usize).min(of.len() - 1)] }

/// Maps draw some buildings twice, whole and in parts, and two walls in one place flicker. Of a building that lies within another the higher one stays;
/// if that is the inner one, or two only share a stretch of wall, one is made a hand wider to stand clear.
fn once(all: &[Building]) -> Vec<Building> {
    let Some(o) = all.first().map(|b| b.ring[0]) else { return vec![] }; let step = 1e-4; let scale = DVec2::new(geo::distance_bearing(o, (o.0, o.1 + step)).0, geo::distance_bearing(o, (o.0 + step, o.1)).0) / step;
    let rings: Vec<Vec<DVec2>> = all.iter().map(|b| b.ring.iter().map(|q| DVec2::new(q.1 - o.1, q.0 - o.0) * scale).collect()).collect();
    let boxes: Vec<(DVec2, DVec2)> = rings.iter().map(|r| r.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), &p| (a.min(p), b.max(p)))).collect(); let top = |i: usize| all[i].ground_m + all[i].height_m;
    let within = |i: usize, j: usize| {
        let ((a, b), (c, d), r) = (boxes[i], boxes[j], &rings[j]); if (a + 0.5).cmplt(c).any() || (b - 0.5).cmpgt(d).any() { return false }
        let near = |p: DVec2| { let mut odd = false; for k in 0..r.len() { let (u, v) = (r[k], r[(k + 1) % r.len()]); let w = v - u; if (u + w * ((p - u).dot(w) / w.length_squared().max(1e-9)).clamp(0.0, 1.0)).distance_squared(p) < 0.25 { return true } if (u.y > p.y) != (v.y > p.y) && p.x < w.x * (p.y - u.y) / w.y + u.x { odd = !odd } } odd };
        let q = &rings[i]; (0..q.len()).all(|k| near(q[k]) && near((q[k] + q[(k + 1) % q.len()]) / 2.0))
    };
    let mut order: Vec<usize> = (0..all.len()).collect(); order.sort_by(|&a, &b| boxes[a].0.x.total_cmp(&boxes[b].0.x)); let widest = boxes.iter().map(|b| b.1.x - b.0.x).fold(0.0, f64::max);
    // Walls that face the same way on the same line for more than a metre, of two buildings that overlap only in part.
    let share = |i: usize, j: usize| { let ((a, b), (c, d)) = (boxes[i], boxes[j]); if (a - 0.3).cmpgt(d).any() || (b + 0.3).cmplt(c).any() { return false } let (p, q) = (&rings[i], &rings[j]);
        (0..p.len()).any(|k| { let (u, v) = (p[k], p[(k + 1) % p.len()]); let long = u.distance(v); if long < 1.0 { return false } let w = (v - u) / long; (0..q.len()).any(|m| { let (x, y) = (q[m] - u, q[(m + 1) % q.len()] - u); let (s, t) = (x.dot(w), y.dot(w)); t - s > 1.0 && t.min(long) - s.max(0.0) > 1.0 && x.perp_dot(w).abs() < 0.12 && y.perp_dot(w).abs() < 0.12 }) }) };
    let mut out = vec![]; for (n, &i) in order.iter().enumerate() {
        // Whoever touches this one begins before its eastern end, and no further west than the widest is wide.
        let mut keep = true; let mut inner = 0; let before = order[..n].iter().rev().take_while(|&&j| boxes[j].0.x > boxes[i].0.x - widest - 1.0); let after = order[n + 1..].iter().take_while(|&&j| boxes[j].0.x < boxes[i].1.x + 0.6);
        for &j in before.chain(after) { if within(i, j) { let twin = within(j, i); if top(i) < top(j) || top(i) == top(j) && (!twin || i > j) { keep = false; break } if !twin { inner += 1 } } else if (top(i), i) < (top(j), j) && share(i, j) { inner += 1 } }
        if !keep { continue } let mut b = all[i].clone(); if inner > 0 { b.ring = grown(&rings[i], 0.12 * inner.min(3) as f64).iter().map(|p| { let q = *p / scale; (o.0 + q.y, o.1 + q.x) }).collect() } out.push(b)
    } out
}
pub fn build(tile: Tile, all: &[Building], photo: Option<&Photo>) -> Made {
    let (lat, lon) = tile.lat_lon(0.5, 0.5); let ground = all.iter().map(|b| b.ground_m as f64).sum::<f64>() / all.len().max(1) as f64; let centre = geo::to_map(lat, lon, ground);
    let mut m = Made { centre, near: Sheet::default(), far: Sheet::default() }; for b in &once(all) { if modelled(b) { continue } for fine in [true, false] { raise(b, photo, centre, if fine { &mut m.near } else { &mut m.far }, fine) } } m
}
/// Whether one of the airports' own building models stands here instead.
fn modelled(b: &Building) -> bool {
    static PLOTS: std::sync::LazyLock<Vec<(f64, f64, f64, [f32; 4])>> = std::sync::LazyLock::new(|| airports().iter().flat_map(|a| &a.models).map(|(n, s)| (n.as_str(), s.lat, s.lon, s.heading)).chain(crate::landmark::MARKS.iter().filter_map(|m| Some((m.file.strip_prefix("buildings/")?, m.lat, m.lon, m.heading)))).filter_map(|(n, a, o, h)| Some((a, o, h, crate::parked::plot(n)?)))
        // A long bridge or a whole island has no plot of its own; a windmill is a house on the map as well.
        .filter(|p| p.3[2] - p.3[0] < 700.0 || p.3[3] - p.3[1] < 700.0).chain(crate::landmark::MARKS.iter().filter(|m| m.file.contains("olen")).map(|m| (m.lat, m.lon, 0.0, [-6.0, -6.0, 6.0, 6.0]))).collect());
    let n = b.ring.len().max(1) as f64; let mid = b.ring.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let taken = |q: (f64, f64)| PLOTS.iter().any(|&(lat, lon, heading, [x0, z0, x1, z1])| { if (lat - q.0).abs() > 0.004 || (lon - q.1).abs() > 0.005 { return false } let (far, way) = geo::distance_bearing((lat, lon), q); let turn = (way - heading).to_radians(); let (x, z) = ((far * turn.sin()) as f32, (-far * turn.cos()) as f32); x > x0 - 2.0 && x < x1 + 2.0 && z > z0 - 2.0 && z < z1 + 2.0 });
    // A long pier may have its middle outside, and still be what the model shows.
    taken(mid) || b.ring.iter().filter(|&&q| taken(q)).count() * 2 > b.ring.len()
}
fn raise(b: &Building, photo: Option<&Photo>, centre: DVec3, sheet: &mut Sheet, fine: bool) {
    let o = b.ring[0]; let level = geo::level(o.0, o.1).as_quat(); let (east, up, north) = (level * Vec3::X, level * Vec3::Y, level * Vec3::NEG_Z);
    let step = 1e-4; let scale = DVec2::new(geo::distance_bearing(o, (o.0, o.1 + step)).0, geo::distance_bearing(o, (o.0 + step, o.1)).0) / step;
    let ring = plain(&b.ring.iter().map(|q| DVec2::new(q.1 - o.1, q.0 - o.0) * scale).collect::<Vec<_>>()); let ground = area(&ring) / 2.0; if ring.len() < 3 || ground < 6.0 { return }
    let r = |salt| chance(o, salt); let base = (geo::to_map(o.0, o.1, b.ground_m as f64) - centre).as_vec3();
    let mut site = Site { sheet, base, east, north, up, seed: r(1), altitude: b.ground_m + b.height_m, fine };
    // What the aerial photo shows of the roof.
    let middle = ring.iter().sum::<DVec2>() / ring.len() as f64 / scale; let seen = photo.map(|p| { let (x, y) = Tile::units(o.0 + middle.y, o.1 + middle.x, p.tile.z); let s = p.size as f64; let (i, j) = (((x - p.tile.x as f64) * s) as i64, ((y - p.tile.y as f64) * s) as i64); let mut c = Vec3::ZERO;
        for (a, b) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] { let k = (((j + b).clamp(0, s as i64 - 1) * s as i64 + (i + a).clamp(0, s as i64 - 1)) * 4) as usize; c += linear([p.rgba[k], p.rgba[k + 1], p.rgba[k + 2]]) / 5.0 } c });
    let light = seen.map_or(0.15, |c| c.dot(Vec3::new(0.21, 0.72, 0.07)));
    let kind = match b.roof { Roof::Tiles => Stuff::Tiles, Roof::Slate => Stuff::Slate, Roof::Metal => Stuff::Metal, Roof::Concrete => Stuff::Gravel, Roof::Unknown => match seen { Some(c) if c.x > c.y * 1.35 && c.x > c.z * 1.5 => Stuff::Tiles, _ if light > 0.35 || matches!(b.use_, Use::Industry | Use::Hangar) => Stuff::Metal, _ => Stuff::Slate } };
    let usual = match kind { Stuff::Tiles => Vec3::new(0.27, 0.11, 0.06), Stuff::Metal => Vec3::splat(0.24), Stuff::Gravel => Vec3::splat(0.26), _ => Vec3::new(0.13, 0.12, 0.115) };
    let top = usual.lerp(seen.unwrap_or(usual), 0.65).clamp(Vec3::splat(0.03), Vec3::splat(0.75));
    let wood = pick(&[Vec3::new(0.30, 0.17, 0.08), Vec3::new(0.20, 0.11, 0.055), Vec3::new(0.12, 0.07, 0.04), Vec3::new(0.24, 0.17, 0.11)], r(2)); let paint = pick(&[Vec3::new(0.78, 0.75, 0.68), Vec3::new(0.72, 0.64, 0.50), Vec3::new(0.80, 0.79, 0.76), Vec3::new(0.66, 0.52, 0.36), Vec3::new(0.70, 0.60, 0.52), Vec3::new(0.58, 0.55, 0.50)], r(3));
    let (tall, high) = (b.height_m, b.ground_m > 1050.0); let plant = matches!(b.use_, Use::Industry | Use::Hangar) || (b.use_ == Use::Other && ground > 900.0 && !high && !(b.year > 0 && tall > 6.5));
    // Where the year is known, one is in the Netherlands, which is built of brick: dark in the old towns, red before the war, paler after it.
    const OLD: [Vec3; 5] = [Vec3::new(0.16, 0.065, 0.042), Vec3::new(0.11, 0.055, 0.040), Vec3::new(0.20, 0.085, 0.050), Vec3::new(0.085, 0.060, 0.050), Vec3::new(0.24, 0.13, 0.085)];
    const RED: [Vec3; 4] = [Vec3::new(0.25, 0.085, 0.045), Vec3::new(0.21, 0.080, 0.050), Vec3::new(0.29, 0.12, 0.060), Vec3::new(0.17, 0.070, 0.048)];
    const PALE: [Vec3; 4] = [Vec3::new(0.38, 0.27, 0.16), Vec3::new(0.28, 0.13, 0.075), Vec3::new(0.33, 0.20, 0.12), Vec3::new(0.24, 0.10, 0.060)];
    const NEW: [Vec3; 4] = [Vec3::new(0.30, 0.11, 0.060), Vec3::new(0.42, 0.34, 0.24), Vec3::new(0.14, 0.11, 0.10), Vec3::new(0.23, 0.095, 0.060)];
    // Large buildings beside the apron of a large airport: glass from end to end between bands of pale metal, and machines on the roof.
    let terminal = ground > 1_100.0 && tall > 6.0 && b.use_ != Use::Hangar && airports().iter().any(|a| a.major() && geo::distance_bearing(o, (a.lat, a.lon)).0 < 2_400.0);
    // Beside the aprons stand sheds and offices, not farmhouses with shutters.
    let yard = !terminal && !matches!(b.use_, Use::Hangar | Use::Church) && b.year == 0 && airports().iter().any(|a| a.major() && (a.lat - o.0).abs() < 0.04 && (a.lon - o.1).abs() < 0.055 && a.pavement.iter().filter_map(|p| p.first()).flatten().any(|q| (DVec2::new(q.1 - o.1, q.0 - o.0) * scale).length_squared() < 150.0 * 150.0));
    let brick = pick(match b.year { ..=1850 => &OLD, 1851..=1944 => &RED, 1945..=1979 => &PALE, _ => &NEW }, r(3)); let brick = brick.lerp(Vec3::splat(brick.element_sum() / 3.0), 0.16) * 0.82;
    let (walls, wash) = if yard { (if tall > 7.0 { Stuff::Block } else { Stuff::Sheet }, pick(&[Vec3::splat(0.55), Vec3::new(0.42, 0.45, 0.47), Vec3::new(0.60, 0.59, 0.56), Vec3::new(0.34, 0.37, 0.40)], r(4))) } else if terminal { (Stuff::Glass, pick(&[Vec3::new(0.62, 0.63, 0.62), Vec3::new(0.50, 0.52, 0.54), Vec3::new(0.24, 0.26, 0.28)], r(4))) } else if b.year > 0 && !matches!(b.use_, Use::Industry | Use::Hangar) && !b.light && !(b.year > 1950 && tall > 16.0) && !(b.use_ == Use::Other && ground > 900.0 && b.year > 1950) { (if r(5) < 0.12 && b.year < 1945 { Stuff::Plaster } else { Stuff::Brick }, if r(5) < 0.12 && b.year < 1945 { paint } else { brick }) } else if b.use_ == Use::Church { (Stuff::Stone, Vec3::new(0.62, 0.58, 0.50)) } else if plant { (Stuff::Sheet, pick(&[Vec3::splat(0.55), Vec3::new(0.42, 0.45, 0.47), Vec3::new(0.60, 0.57, 0.50), Vec3::new(0.20, 0.27, 0.33)], r(4))) } else if b.light || b.use_ == Use::Farm { (Stuff::Timber, wood) } else if b.year > 0 { (Stuff::Block, if r(4) < 0.45 { brick * 1.2 } else if r(4) < 0.7 { Vec3::new(0.16, 0.18, 0.20) } else { paint * 0.85 }) } else if tall > 13.0 && !high { (Stuff::Block, paint) } else if high || r(5) < 0.22 && b.ground_m > 440.0 { (Stuff::Chalet, paint) } else { (Stuff::Plaster, paint) };
    let flat = terminal || yard || b.ridge_m.is_some_and(|r| r < 0.6) || (b.ridge_m.is_none() && (kind == Stuff::Gravel || (ground > 1200.0 && !high) || (tall > 16.0 && !high)));
    let mut parts = vec![]; if flat { parts.push(ring.clone()) } else { wings(ring.clone(), 3, &mut parts) }
    // The side of a hangar with the doors is its longest one that faces the airfield.
    let doors = (b.use_ == Use::Hangar).then(|| { let field = airports().iter().min_by(|a, c| ((a.lat - o.0).abs() + (a.lon - o.1).abs()).total_cmp(&((c.lat - o.0).abs() + (c.lon - o.1).abs())))?; let r = &field.runways[0]; let (la, lo) = r.at(r.along_right(o.0, o.1).0, 0.0); let to = (DVec2::new(lo - o.1, la - o.0) * scale).normalize_or_zero();
        let n = ring.len(); (0..n).max_by(|&a, &c| { let s = |i: usize| { let w = ring[(i + 1) % n] - ring[i]; w.length() * (-w.normalize_or_zero().perp()).dot(to).max(0.01) }; s(a).total_cmp(&s(c)) }).map(|i| (ring[i], ring[(i + 1) % n])) }).flatten();
    for p in &parts {
        let q = rect(p); let across = q.along.perp(); let n = p.len();
        let slope = if flat { 0.0 } else { let usual = if b.use_ == Use::Church { 0.95 } else if plant { 0.12 } else if b.year > 0 { if b.year < 1850 { 1.15 } else { 0.75 + 0.2 * r(6) } } else if high { 0.36 + 0.12 * r(6) } else { 0.45 + 0.2 * r(6) }; b.ridge_m.filter(|_| parts.len() == 1).map_or(usual, |m| m / q.half.y as f32).clamp(0.06, 1.3) };
        let top_at = |c: DVec2| if flat { tall + 0.45 } else { tall + (q.half.y - (c - q.mid).dot(across).abs()) as f32 * slope };
        for i in 0..n {
            let (a, c) = (p[i], p[(i + 1) % n]); let side = a.distance(c) as f32; let (s, t) = ((a - q.mid).dot(across), (c - q.mid).dot(across));
            let stuff = if doors.is_some_and(|(x, y)| x.distance(a) < 0.3 && y.distance(c) < 0.3) { Stuff::Door } else { walls };
            if !flat && s * t < -0.01 { let m = a.lerp(c, s / (s - t)); let w = a.distance(m) as f32; site.wall(a, m, (top_at(a), top_at(m)), 0.0, side, stuff, wash); site.wall(m, c, (top_at(m), top_at(c)), w, side, stuff, wash) } else { site.wall(a, c, (top_at(a), top_at(c)), 0.0, side, stuff, wash) }
        }
        if flat { site.flat(p, tall, if kind == Stuff::Metal { kind } else { Stuff::Gravel }, top);
            if terminal { let inside = |c: DVec2| (0..n).filter(|&i| { let (a, d) = (p[i], p[(i + 1) % n]); (a.y > c.y) != (d.y > c.y) && c.x < (d.x - a.x) * (c.y - a.y) / (d.y - a.y) + a.x }).count() % 2 == 1; let many = (ground / 700.0).clamp(2.0, 26.0) as u32;
                for k in 0..many { let at = q.mid + q.along * q.half.x * (r(40 + k) as f64 * 1.8 - 0.9) + across * q.half.y * (r(80 + k) as f64 * 1.4 - 0.7); let big = 0.6 + 0.8 * r(120 + k); if [(-3.0, 0.0), (3.0, 0.0), (0.0, 3.0), (0.0, -3.0)].iter().all(|&(x, y)| inside(at + DVec2::new(x, y))) { site.block(at, tall + 0.9 * big, q.along, Vec3::new(2.4 * big, 1.3 * big, 0.95 * big), Stuff::Sheet, Vec3::splat(0.42 + 0.2 * r(160 + k))) } } }
            continue }
        let over: f64 = if plant || b.light { 0.25 } else if b.year > 0 { if b.year < 1850 { 0.04 } else { 0.3 } } else if high { 1.1 } else { 0.6 };
        site.gable(p, q, tall, slope, over.min(q.half.y * 0.4), kind, top, wood);
        // The fronts of old town houses hide the roof behind them: in steps, as a narrow neck, or straight with a white cornice.
        if (1..1850).contains(&b.year) && !plant && !b.light && b.use_ != Use::Church && tall > 5.0 && (1.9..5.5).contains(&q.half.y) && q.half.x > q.half.y * 1.1 {
            let (half, rise) = (q.half.y as f32, q.half.y as f32 * slope); let white = Vec3::new(0.62, 0.60, 0.54); let style = r(9);
            for e in [1.0, -1.0] {
                let front = q.mid + q.along * e * (q.half.x - 0.1); let mut slab = |low: f32, high: f32, wide: f32, deep: f32, s: Stuff, c: Vec3| site.block(front, (low + high) / 2.0, across, Vec3::new(wide, deep, (high - low) / 2.0), s, c);
                if style < 0.3 { let n = (rise / 0.9).round().clamp(3.0, 6.0); for i in 0..n as u32 { let i = i as f32; let wide = half * (1.0 - i / n) + 0.08; let (low, high) = (tall + rise * i / n - if i < 0.5 { 0.3 } else { 0.0 }, tall + rise * (i + 1.0) / n + if i + 1.5 > n { 0.5 } else { 0.0 }); slab(low, high, wide, 0.17, walls, wash); if fine { slab(high, high + 0.09, wide + 0.06, 0.24, Stuff::Plaster, white) } } }
                else if style < 0.6 { let wide = half * 0.46; let top = tall + rise + 0.7; slab(tall - 0.3, tall + rise * 0.3, half + 0.05, 0.17, walls, wash); slab(tall + rise * 0.3, top, wide, 0.17, walls, wash); slab(top, top + 0.16, wide + 0.14, 0.30, Stuff::Plaster, white); if fine { slab(top + 0.16, top + 0.42, wide * 0.5, 0.2, Stuff::Plaster, white); slab(tall + rise * 0.3, tall + rise * 0.3 + 0.35, half * 0.75, 0.2, Stuff::Plaster, white) } }
                else { let top = tall + rise * 0.62; slab(tall - 0.3, top, half + 0.05, 0.17, walls, wash); slab(top, top + 0.42, half + 0.12, 0.34, Stuff::Plaster, white) }
                // The beam that furniture is still hoisted from.
                if fine { site.block(q.mid + q.along * e * (q.half.x + 0.5), tall + rise * if style < 0.6 { 0.86 } else { 0.5 }, q.along, Vec3::new(0.6, 0.07, 0.09), Stuff::Timber, wood * 0.5) }
            }
        }
        if !fine || plant || b.light || matches!(b.use_, Use::Church | Use::Farm) || q.half.y < 3.0 { continue }
        let ridge = tall + q.half.y as f32 * slope; let at = q.mid + q.along * q.half.x * (r(7) as f64 - 0.5) * 1.2 + across * 0.9;
        site.block(at, ridge + 0.1, q.along, Vec3::new(0.32, 0.32, 0.95), Stuff::Stone, paint * 0.9); site.block(at, ridge + 1.1, q.along, Vec3::new(0.42, 0.42, 0.05), Stuff::Stone, Vec3::splat(0.25));
        if walls == Stuff::Chalet && q.half.y < 11.0 { for e in [1.0, -1.0] { let mut h = 2.75; while h + 2.0 < ridge - 0.8 {
            // No wider than the gable is at the height of a head.
            let room = if h + 2.0 > tall { ((ridge - h - 2.0) / slope) as f64 } else { q.half.y }; let half = (room.min(q.half.y) * 0.92) as f32; if half < 1.2 { break }
            let out = q.mid + q.along * e * (q.half.x + 0.55); let turn = q.along.perp(); site.block(out, h, turn, Vec3::new(half, 0.6, 0.08), Stuff::Timber, wood); site.block(q.mid + q.along * e * (q.half.x + 1.1), h + 0.55, turn, Vec3::new(half, 0.04, 0.45), Stuff::Timber, wood); h += 2.8
        } } }
    }
    if b.use_ == Use::Church && ground > 90.0 {
        let q = rect(&ring); let wide = (q.half.y * 0.55).clamp(1.8, 3.2); let p = q.mid + q.along * (q.half.x - wide) * if r(8) < 0.5 { 1.0 } else { -1.0 }; let h = (tall * 1.9).clamp(13.0, 26.0);
        let c: Vec<_> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(a, b)| p + q.along * wide * a + q.along.perp() * wide * b).collect(); for i in 0..4 { site.wall(c[i], c[(i + 1) % 4], (h, h), 0.0, wide as f32 * 2.0, Stuff::Stone, wash) }
        site.flat(&c, h, Stuff::Stone, wash * 0.6); site.spire(p, h, wide * 1.15, h * 0.42, Stuff::Slate, Vec3::new(0.12, 0.13, 0.14));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn wings_cover_an_l() {
        let l: Vec<_> = [(0., 0.), (20., 0.), (20., 8.), (8., 8.), (8., 22.), (0., 22.)].iter().map(|&(x, y)| DVec2::new(x, y)).collect(); let mut out = vec![]; wings(l.clone(), 3, &mut out);
        println!("{} wings of {:?}", out.len(), out.iter().map(|w| area(w) / 2.0).collect::<Vec<_>>()); assert!(out.len() == 2 && (out.iter().map(|w| area(w)).sum::<f64>() - area(&l)).abs() < 1e-6);
        let g = grown(&l, 1.0); assert!((area(&g) / 2.0 - (area(&l) / 2.0 + 84.0 + 4.0)).abs() < 1e-6, "{}", area(&g) / 2.0);
    }
    #[test] fn no_building_stands_twice() {
        let b = |x: f64, y: f64, w: f64, h: f64, tall: f32| Building { ring: [(y, x), (y, x + w), (y + h, x + w), (y + h, x)].map(|p| (39.55 + p.0 / 111_000.0, 2.73 + p.1 / 85_800.0)).to_vec(), ground_m: 5.0, height_m: tall, use_: Use::Other, ridge_m: None, roof: Roof::Unknown, light: false, year: 0 };
        let left = |v: &[Building]| { let mut t: Vec<f32> = once(v).iter().map(|b| b.height_m).collect(); t.sort_by(f32::total_cmp); t };
        assert_eq!(left(&[b(0., 0., 80., 30., 18.), b(0., 0., 80., 12., 6.)]), [18.0], "a low part on the same wall"); assert_eq!(left(&[b(0., 0., 80., 30., 9.), b(0., 0., 80., 30., 9.)]), [9.0], "the same one twice");
        let two = [b(0., 0., 80., 30., 18.), b(-20., 0., 60., 12., 6.)]; let after = once(&two); let low = after.iter().find(|b| b.height_m == 6.0).unwrap(); let clear = (two[0].ring[0].0 - low.ring.iter().map(|p| p.0).fold(f64::MAX, f64::min)) * 111_000.0; assert!((0.1..0.15).contains(&clear), "walls on one line: {clear}");
        assert_eq!(left(&[b(0., 0., 80., 30., 9.), b(10., 0., 20., 20., 20.)]), [9.0, 20.0], "a tower on a hall"); assert_eq!(left(&[b(0., 0., 20., 10., 8.), b(20., 0., 20., 10., 7.)]), [7.0, 8.0], "neighbours");
    }
    /// Needs the network the first time.
    #[test] fn annecy_stands() {
        let w = common::world::World::open(&common::sim::cache(), false); let t = Tile::at(45.899, 6.1235, 15); let (b, p) = (w.buildings(t, 0.0), w.photo(t, 1, 0.0));
        let (b, p) = loop { if let (Some(b), Some(p)) = (b.poll(), p.poll()) { break (b.unwrap(), p.unwrap()) } std::thread::sleep(std::time::Duration::from_millis(5)) };
        let begun = std::time::Instant::now(); let m = build(t, &b, Some(&p)); println!("{} buildings: {} near and {} far corners in {:.0} ms", b.len(), m.near.at.len(), m.far.at.len(), begun.elapsed().as_secs_f64() * 1000.0);
        assert!(b.len() > 100 && m.near.at.iter().all(|p| p.is_finite() && p.length() < 1500.0) && m.far.at.len() * 3 < m.near.at.len() * 2);
        // Faces look away from the ground: roofs up, and as much wall to the east as to the west.
        let sum: Vec3 = m.far.tri.chunks(3).map(|t| { let p = [0, 1, 2].map(|k| m.far.at[t[k] as usize]); (p[1] - p[0]).cross(p[2] - p[0]) / 2.0 }).sum(); println!("faces add up to {sum:.0}"); assert!(sum.y > 1000.0 && sum.x.abs() < sum.y * 0.2);
    }
}
