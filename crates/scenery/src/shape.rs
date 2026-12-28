//! Flat polygons, and laying them onto the drawn ground.
use bevy::{asset::RenderAssetUsages, math::{DVec2, DVec3}, mesh::{Indices, PrimitiveTopology}, platform::collections::HashMap, prelude::*};
use common::{geo::{self, Tile}, world::{CELLS, GROUND_ZOOM, Heights}};
use std::sync::Arc;

pub type Tri = [DVec2; 3];
/// A photo's colour as light.
pub fn linear(c: [u8; 3]) -> Vec3 { LinearRgba::from(Srgba::rgb_u8(c[0], c[1], c[2])).to_vec3() }
fn cross(a: DVec2, b: DVec2, c: DVec2) -> f64 { (b - a).perp_dot(c - a) }
/// Twice the area, positive when counter-clockwise (y up).
pub fn area(p: &[DVec2]) -> f64 { (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum() }

/// Cuts a polygon with holes into triangles by cutting off its ears. The outline may turn either way; triangles come out counter-clockwise.
pub fn triangles(outline: &[DVec2], holes: &[Vec<DVec2>]) -> Vec<Tri> {
    let turned = |p: &[DVec2], ccw: bool| { let mut p = p.to_vec(); if (area(&p) > 0.0) != ccw { p.reverse() } p };
    let mut p = turned(outline, true);
    // Each hole is joined to the outline by a cut from its easternmost corner.
    let mut holes: Vec<_> = holes.iter().filter(|h| h.len() > 2).map(|h| turned(h, false)).collect();
    let east = |h: &[DVec2]| (0..h.len()).max_by(|&a, &b| h[a].x.total_cmp(&h[b].x)).unwrap();
    holes.sort_by(|a, b| b[east(b)].x.total_cmp(&a[east(a)].x));
    for (m, h) in holes.iter().enumerate() {
        let e = east(h); let from = h[e]; let parts = [&p[..]].into_iter().chain(holes[m..].iter().map(|h| &h[..])).collect::<Vec<_>>();
        // No cut crosses the outline or a hole that is still to be joined.
        let clear = |to: DVec2| parts.iter().all(|p| (0..p.len()).all(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a == to || b == to || a == from || b == from || !(cross(from, to, a) * cross(from, to, b) < 0.0 && cross(a, b, from) * cross(a, b, to) < 0.0) }));
        // Where earlier cuts end, a corner is there more than once, and only one of them looks this way.
        let faces = |i: usize| { let (a, b, c) = (p[(i + p.len() - 1) % p.len()], p[i], p[(i + 1) % p.len()]); let (l, r) = (cross(a, b, from) > 0.0, cross(b, c, from) > 0.0); if cross(a, b, c) > 0.0 { l && r } else { l || r } };
        let near = (0..p.len()).filter(|&i| faces(i) && clear(p[i])).min_by(|&a, &b| p[a].distance_squared(from).total_cmp(&p[b].distance_squared(from)));
        let Some(k) = near else { continue }; let bridge: Vec<_> = (0..=h.len()).map(|i| h[(e + i) % h.len()]).chain([p[k]]).collect(); p.splice(k + 1..k + 1, bridge);
    }
    let mut out = Vec::with_capacity(p.len());
    while p.len() > 3 {
        let n = p.len(); let at = |i: usize| p[(i + n) % n];
        let ear = (0..n).find(|&i| { let t = [at(i + n - 1), at(i), at(i + 1)]; cross(t[0], t[1], t[2]) > 0.0 && p.iter().all(|&q| t.contains(&q) || cross(t[0], t[1], q) < 0.0 || cross(t[1], t[2], q) < 0.0 || cross(t[2], t[0], q) < 0.0) })
            // A sliver or crossing lines: take the least bad corner so that the work always ends.
            .unwrap_or_else(|| (0..n).min_by(|&a, &b| cross(at(a + n - 1), at(a), at(a + 1)).abs().total_cmp(&cross(at(b + n - 1), at(b), at(b + 1)).abs())).unwrap());
        let t = [at(ear + n - 1), at(ear), at(ear + 1)]; if cross(t[0], t[1], t[2]) > 0.0 { out.push(t) } p.remove(ear);
    }
    if p.len() == 3 && area(&p) > 0.0 { out.push([p[0], p[1], p[2]]) }
    out
}
/// The part of a convex polygon where `side` is not negative; `side` must be linear.
pub fn cut(p: &[DVec2], side: impl Fn(DVec2) -> f64) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(p.len() + 1);
    for i in 0..p.len() { let (a, b) = (p[i], p[(i + 1) % p.len()]); let (s, t) = (side(a), side(b)); if s >= 0.0 { out.push(a) } if (s > 0.0 && t < 0.0) || (s < 0.0 && t > 0.0) { out.push(a.lerp(b, s / (s - t))) } }
    out
}

/// The finest height grid of a neighbourhood, addressed by grid points numbered across the whole world.
#[derive(Default)] pub struct Lay { tiles: HashMap<(u32, u32), Arc<Heights>>, points: HashMap<(i64, i64), (DVec3, Vec3)> }
const N: i64 = CELLS as i64;
impl Lay {
    pub fn new(tiles: impl IntoIterator<Item = Arc<Heights>>) -> Self { Self { tiles: tiles.into_iter().filter(|h| h.tile.z == GROUND_ZOOM).map(|h| ((h.tile.x, h.tile.y), h)).collect(), points: default() } }
    /// A place in grid steps, x east and y south.
    pub fn grid(lat: f64, lon: f64) -> DVec2 { let (x, y) = Tile::units(lat, lon, GROUND_ZOOM); DVec2::new(x, y) * N as f64 }
    pub fn lat_lon(g: DVec2) -> (f64, f64) { let t = g / N as f64; Tile { z: GROUND_ZOOM, x: t.x as u32, y: t.y as u32 }.lat_lon(t.x.fract(), t.y.fract()) }
    fn raw(&self, i: i64, j: i64) -> Option<DVec3> {
        let (x, y) = ((i / N) as u32, (j / N) as u32); let h = self.tiles.get(&(x, y))?;
        let (u, v) = ((i % N) as usize, (j % N) as usize); let (lat, lon) = h.tile.lat_lon(u as f64 / N as f64, v as f64 / N as f64); Some(geo::to_map(lat, lon, h.h[v * (CELLS + 1) + u] as f64))
    }
    /// Where a grid point stands on the map, and the smooth normal there.
    fn point(&mut self, i: i64, j: i64) -> Option<(DVec3, Vec3)> {
        if let Some(p) = self.points.get(&(i, j)) { return Some(*p) }
        let at = self.raw(i, j)?; let or = |p: Option<DVec3>| p.unwrap_or(at);
        let normal = (or(self.raw(i, j + 1)) - or(self.raw(i, j - 1))).cross(or(self.raw(i + 1, j)) - or(self.raw(i - 1, j))).normalize_or(DVec3::Y).as_vec3();
        self.points.insert((i, j), (at, normal)); Some((at, normal))
    }
    /// Height above the sea on the drawn ground.
    pub fn height(&self, lat: f64, lon: f64) -> Option<f64> { let t = Tile::at(lat, lon, GROUND_ZOOM); Some(self.tiles.get(&(t.x, t.y))?.at(lat, lon).0) }
    /// Cuts a triangle (in grid steps, either way round) along the drawn ground's own triangles and hands over each piece: corners in grid
    /// steps with their place on the map and normal, counter-clockwise from above.
    pub fn drape(&mut self, t: Tri, mut piece: impl FnMut(&[(DVec2, DVec3, Vec3)])) {
        let (lo, hi) = (t[0].min(t[1]).min(t[2]).floor(), t[0].max(t[1]).max(t[2]).ceil());
        for j in lo.y as i64..hi.y as i64 {
            // Of each row only the cells that the triangle reaches: a long thin one that lies askew has few in a very large box.
            let row = cut(&cut(&t, |p| p.y - j as f64), |p| (j + 1) as f64 - p.y); if row.len() < 3 { continue }
            let (west, east) = row.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p.x), r.1.max(p.x)));
            for i in (west.floor().max(lo.x)) as i64..(east.ceil().min(hi.x)) as i64 {
            let o = DVec2::new(i as f64, j as f64); let mut cell = t.to_vec();
            for side in [|p: DVec2| p.x, |p: DVec2| 1.0 - p.x, |p: DVec2| p.y, |p: DVec2| 1.0 - p.y] { cell = cut(&cell, |p| side(p - o)); if cell.len() < 3 { break } }
            if cell.len() < 3 { continue }
            let (Some(nw), Some(ne), Some(sw), Some(se)) = (self.point(i, j), self.point(i + 1, j), self.point(i, j + 1), self.point(i + 1, j + 1)) else { continue };
            for below in [true, false] {
                let part = cut(&cell, |p| { let q = p - o; if below { q.y - q.x } else { q.x - q.y } }); if part.len() < 3 || area(&part).abs() < 1e-9 { continue }
                let mut corners: Vec<_> = part.iter().map(|&p| {
                    let q = p - o; let ([a, b, c], [x, y, z]) = if below { ([nw, sw, se], [1.0 - q.y, q.y - q.x, q.x]) } else { ([nw, ne, se], [1.0 - q.x, q.x - q.y, q.y]) };
                    (p, a.0 * x + b.0 * y + c.0 * z, (a.1 * x as f32 + b.1 * y as f32 + c.1 * z as f32).normalize())
                }).collect();
                // The grid's y runs south, so what is clockwise in it is counter-clockwise on the ground.
                if area(&part) > 0.0 { corners.reverse() }
                piece(&corners);
            }
        } }
    }
}

/// Collects a mesh. Which attributes exist is up to the filler, as long as every vertex has the same.
#[derive(Default)] pub struct Sheet { pub at: Vec<Vec3>, pub normal: Vec<Vec3>, pub uv: Vec<Vec2>, pub uv_b: Vec<Vec2>, pub color: Vec<Vec4>, pub tri: Vec<u32> }
impl Sheet {
    pub fn vertex(&mut self, at: Vec3, normal: Vec3, uv: Vec2, uv_b: Vec2, color: Vec4) -> u32 { self.at.push(at); self.normal.push(normal); self.uv.push(uv); self.uv_b.push(uv_b); self.color.push(color); self.at.len() as u32 - 1 }
    /// A convex face whose corners were just added, `n` of them.
    pub fn fan(&mut self, n: u32) { let first = self.at.len() as u32 - n; for k in 1..n - 1 { self.tri.extend([first, first + k, first + k + 1]) } }
    /// A flat face with plain colour, corners counter-clockwise from outside.
    pub fn face(&mut self, corners: &[Vec3], color: Vec4) { let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or(Vec3::Y); for &c in corners { self.vertex(c, n, Vec2::ZERO, Vec2::ZERO, color); } self.fan(corners.len() as u32) }
    /// A box from half its size along three axes.
    pub fn block(&mut self, mid: Vec3, x: Vec3, y: Vec3, z: Vec3, color: Vec4) {
        for (n, a, b) in [(x, y, z), (-x, z, y), (y, z, x), (-y, x, z), (z, x, y), (-z, y, x)] { self.face(&[mid + n - a - b, mid + n + a - b, mid + n + a + b, mid + n - a + b], color) }
    }
    pub fn is_empty(&self) -> bool { self.tri.is_empty() }
    pub fn mesh(self) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.at);
        if !self.normal.is_empty() { m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal) }
        if !self.uv.is_empty() { m.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv) } if !self.uv_b.is_empty() { m.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.uv_b) } if !self.color.is_empty() { m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.color) }
        m.with_inserted_indices(Indices::U32(self.tri))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn total(t: &[Tri]) -> f64 { t.iter().map(|t| area(t)).sum() }
    #[test] fn polygons_keep_their_area() {
        let v = |p: &[(f64, f64)]| p.iter().map(|&(x, y)| DVec2::new(x, y)).collect::<Vec<_>>();
        let l = v(&[(0., 0.), (6., 0.), (6., 2.), (2., 2.), (2., 5.), (0., 5.)]); let square = v(&[(0., 0.), (10., 0.), (10., 10.), (0., 10.)]); let holes = vec![v(&[(2., 2.), (4., 2.), (4., 4.), (2., 4.)]), v(&[(6., 5.), (8., 5.), (7., 8.)])];
        let (a, b) = (triangles(&l, &[]), triangles(&square, &holes)); println!("{} and {} triangles, {} and {}", a.len(), b.len(), total(&a), total(&b));
        assert!((total(&a) - 36.0).abs() < 1e-9 && (total(&b) - 2.0 * (100.0 - 4.0 - 3.0)).abs() < 1e-9);
        let l: Vec<_> = l.into_iter().rev().collect(); assert!((total(&triangles(&l, &[])) - 36.0).abs() < 1e-9);
    }
    /// What is paved is what the map says, at every airport: large aprons with many lawns in them used to lose whole pieces.
    #[test] fn aprons_are_whole() {
        let mut bad = vec![]; for a in common::world::airports() { let east = geo::distance_bearing((a.lat, a.lon), (a.lat, a.lon + 0.001)).0 * 1000.0; let ring = |r: &Vec<(f64, f64)>| r.iter().map(|q| DVec2::new((q.1 - a.lon) * east, (q.0 - a.lat) * 111_150.0)).collect::<Vec<_>>();
            for (k, p) in a.pavement.iter().enumerate() { let holes: Vec<_> = p[1..].iter().map(ring).collect(); let want = area(&ring(&p[0])).abs() - holes.iter().map(|h| area(h).abs()).sum::<f64>(); let have = total(&triangles(&ring(&p[0]), &holes)); if (have - want).abs() / 2.0 > 60.0 { bad.push((a.icao.clone(), k, p.len() - 1, (want / 2.0) as i64, (have / 2.0) as i64)) }
                // The sum may be right and a gap still be there, with something laid twice elsewhere.
                if holes.len() < 3 { continue } let rings: Vec<_> = p.iter().map(ring).collect(); let tri = triangles(&rings[0], &holes); let within = |r: &[DVec2], q: DVec2| (0..r.len()).filter(|&i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x }).count() % 2 == 1;
                let (lo, hi) = rings[0].iter().fold((DVec2::MAX, DVec2::MIN), |(l, h), q| (l.min(*q), h.max(*q))); let step = 23.0; let (mut gaps, mut twice) = (0, 0); let mut y = lo.y; while y < hi.y { let mut x = lo.x; while x < hi.x { let q = DVec2::new(x, y); let want = rings.iter().filter(|r| within(r, q)).count() == 1 && within(&rings[0], q); let n = tri.iter().filter(|t| within(&t[..], q)).count(); if want && n == 0 { gaps += 1 } if n > want as usize { twice += 1 } x += step } y += step }
                if gaps + twice > 2 { bad.push((format!("{} gaps {gaps}, too much {twice}", a.icao), k, p.len() - 1, 0, 0)) } } }
        assert!(bad.is_empty(), "airport, part, lawns, square metres on the map, and laid: {bad:?}");
    }
    #[test] fn pieces_lie_on_the_ground() {
        let t = Tile::at(45.3975, 6.635, GROUND_ZOOM); let h: Vec<f32> = (0..65 * 65).map(|k| 2000.0 + (k % 65) as f32 * 0.7 + ((k / 65) as f32 * 0.4).sin() * 3.0).collect(); let h = Arc::new(Heights { tile: t, h, min: 0.0, max: 0.0 });
        let mut lay = Lay::new([h.clone()]); let o = DVec2::new(t.x as f64, t.y as f64) * 64.0; let tri = [o + DVec2::new(3.3, 4.1), o + DVec2::new(20.7, 9.9), o + DVec2::new(8.2, 30.4)];
        let (mut covered, mut worst, mut n) = (0.0, 0.0f64, 0);
        lay.drape(tri, |p| { n += 1; covered += area(&p.iter().map(|c| c.0).collect::<Vec<_>>()).abs(); let up = (p[1].1 - p[0].1).cross(p[2].1 - p[0].1); assert!(up.y >= 0.0, "{up}"); for c in p { let (lat, lon) = Lay::lat_lon(c.0); let want = geo::to_map(lat, lon, h.at(lat, lon).0); worst = worst.max(want.distance(c.1)) } });
        println!("{n} pieces, area {covered:.3} of {:.3}, off by {worst:.5} m", area(&tri).abs()); assert!((covered / area(&tri).abs() - 1.0).abs() < 1e-4 && worst < 0.001);
    }
}
