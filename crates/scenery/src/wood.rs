//! Where every tree stands: the tops of the laser-scanned canopy, each given a kind that suits its altitude and the colour of the photo.
use crate::{house::chance, shape::{self, Sheet}, tree};
use bevy::{math::{DVec2, DVec3}, prelude::*};
use common::{geo::{self, Tile}, world::{Airport, Building, Canopy, Heights, Photo, inside}};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)] pub struct Tree { /// Its foot, from the tile's centre.
    pub at: Vec3, pub tall: f32, /// How much wider than its model.
    pub wide: f32, pub kind: usize, /// Colour against the model's own, 1 being half of each part's range: red 5 bits, green 6, blue 5.
    pub tint: u16, pub luck: f32, pub altitude: f32 }
pub struct Made { pub centre: DVec3, /// Every other tree each, so that far tiles can go without the second half.
    pub halves: [Sheet; 2], pub trees: Vec<Tree>, /// Half the size of a box around all of it, and the box's middle.
    pub half: Vec3, pub middle: Vec3, /// Animals on its meadows.
    pub herd: Vec<Beast> }

/// Average colour of each kind in the painted boughs, against which the photo is compared.
fn usual(kind: usize) -> Vec3 { match kind { 0..=2 => Vec3::new(0.042, 0.070, 0.031), 3 | 4 => Vec3::new(0.105, 0.145, 0.045), tree::BIRCH | tree::SHRUB => Vec3::new(0.115, 0.165, 0.048), _ => Vec3::new(0.085, 0.145, 0.032) } }
fn pack(c: Vec3) -> u16 { let q = |v: f32, n: f32| (v / 2.0 * n).round().clamp(0.0, n) as u16; q(c.x, 31.0) << 11 | q(c.y, 63.0) << 5 | q(c.z, 31.0) }
/// `bright` is how light the photo is there, from 0 for a dark spruce wood to 1 for beeches in the sun.
fn kind(altitude: f32, tall: f32, bright: f32, r: f32, which: f32) -> usize {
    let one = |of: &[usize]| of[((which * of.len() as f32) as usize).min(of.len() - 1)];
    if tall < 4.5 && (altitude > 1500.0 || r < 0.6) { return if altitude > 1750.0 && r < 0.45 { one(&tree::SPRUCE) } else { tree::SHRUB } }
    let broad = ((1500.0 - altitude) / 1000.0).clamp(0.03, 0.75) * (0.25 + 1.5 * bright); let larch = ((altitude - 1100.0) / 900.0).clamp(0.02, 0.30) * (0.5 + bright);
    if r < broad { if which < 0.18 { tree::BIRCH } else { one(&tree::BROAD) } } else if r < broad + larch { one(&tree::LARCH) } else { one(&tree::SPRUCE) }
}

pub fn build(tile: Tile, canopy: &Canopy, heights: &Heights, photo: Option<&Photo>, houses: &[Arc<Vec<Building>>], fields: &[&Airport]) -> Made {
    let n = canopy.size as usize; let (lat, lon) = tile.lat_lon(0.5, 0.5); let centre = geo::to_map(lat, lon, heights.at(lat, lon).0); let metres = tile.width() as f32 / n as f32;
    let mut made = Made { centre, halves: default(), trees: vec![], half: Vec3::ONE, middle: Vec3::ZERO, herd: vec![] }; let high = |x: usize, y: usize| canopy.quarter_m[y * n + x];
    // The scan sees roofs as well; nothing grows out of a building.
    let mut taken = vec![false; n * n]; let place = |q: &(f64, f64)| { let (x, y) = Tile::units(q.0, q.1, tile.z); (DVec2::new(x, y) - DVec2::new(tile.x as f64, tile.y as f64)) * n as f64 };
    for b in houses.iter().flat_map(|h| h.iter()) {
        let ring: Vec<_> = b.ring.iter().map(place).collect(); let (lo, hi) = ring.iter().fold((DVec2::MAX, DVec2::MIN), |(a, c), p| (a.min(*p), c.max(*p))); if hi.x < -2.0 || hi.y < -2.0 || lo.x > n as f64 + 2.0 || lo.y > n as f64 + 2.0 { continue }
        let flat: Vec<_> = ring.iter().map(|p| (p.x, p.y)).collect(); let clip = |v: f64| v.clamp(0.0, n as f64 - 1.0) as usize;
        for y in clip(lo.y - 1.5)..=clip(hi.y + 1.5) { for x in clip(lo.x - 1.5)..=clip(hi.x + 1.5) { let c = (x as f64 + 0.5, y as f64 + 0.5); if [(0.0, 0.0), (1.2, 0.0), (-1.2, 0.0), (0.0, 1.2), (0.0, -1.2)].iter().any(|d| inside(&flat, c.0 + d.0, c.1 + d.1)) { taken[y * n + x] = true } } }
    }
    let (mut low, mut top) = (Vec3::MAX, Vec3::MIN);
    for y in 0..n { for x in 0..n {
        let h = high(x, y); if h < 10 || taken[y * n + x] { continue }
        // Nothing taller within the crown; of equals, the first one wins.
        let reach = if h > 72 { 2i32 } else { 1 };
        let peak = (-reach..=reach).all(|b| (-reach..=reach).all(|a| { let (i, j) = (x as i32 + a, y as i32 + b); if (a, b) == (0, 0) || a * a + b * b > reach * reach + 1 || i < 0 || j < 0 || i >= n as i32 || j >= n as i32 { return true } let o = high(i as usize, j as usize); o < h || (o == h && (b, a) > (0, 0)) })); if !peak { continue }
        let key = (tile.y as f64 + y as f64 * 1e-3, tile.x as f64 + x as f64 * 1e-3); let r = |salt| chance(key, salt);
        let (lat, lon) = tile.lat_lon((x as f64 + 0.15 + 0.7 * r(1) as f64) / n as f64, (y as f64 + 0.15 + 0.7 * r(2) as f64) / n as f64);
        // Runways and aprons stay clear, whatever stood there on the day of the scan.
        if fields.iter().any(|f| f.runways.iter().any(|w| { let (along, right) = w.along_right(lat, lon); right.abs() < w.width_m / 2.0 + 12.0 && along > -40.0 && along < w.length_m() + 40.0 }) || f.pavement.iter().any(|p| inside(&p[0], lat, lon)) || f.major() && f.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&f.stands).any(|s| geo::distance_bearing((lat, lon), (s.lat, s.lon)).0 < 48.0)) { continue }
        let tall = h as f32 / 4.0 * (0.97 + 0.08 * r(3)); let ground = heights.at(lat, lon).0; let altitude = ground as f32;
        let seen = photo.map(|p| { let s = p.size as i32; let q = p.size as f32 / n as f32; let (i, j) = (((x as f32 + 0.5) * q) as i32, ((y as f32 + 0.5) * q) as i32); let mut c = Vec3::ZERO; for b in -1..=1 { for a in -1..=1 { let k = (((j + b).clamp(0, s - 1) * s + (i + a).clamp(0, s - 1)) * 4) as usize; c += shape::linear([p.rgba[k], p.rgba[k + 1], p.rgba[k + 2]]) / 9.0 } } c });
        // At a big airport the scan also saw parked aircraft and passenger bridges. Those are grey.
        if fields.iter().any(|f| f.major() && f.near(lat, lon)) && seen.is_some_and(|c| c.y < c.x.max(c.z) * 1.06 && c.element_sum() > 0.10) { continue }
        let light = seen.map_or(0.04, |c| c.dot(Vec3::new(0.21, 0.72, 0.07))); let kind = kind(altitude, tall, ((light - 0.02) / 0.07).clamp(0.0, 1.0), r(4), r(5));
        // The photo already holds the shade between the boughs, which the drawing adds again.
        let own = usual(kind); let tint = seen.map_or(Vec3::ONE, |c| Vec3::ONE.lerp(c * 1.7 / own, 0.55)).clamp(Vec3::splat(0.45), Vec3::splat(1.9)) * (0.88 + 0.24 * r(6));
        // Trees stand narrower in a wood than alone.
        let around = [(-3i32, 0i32), (3, 0), (0, -3), (0, 3)].iter().filter(|d| { let (i, j) = (x as i32 + d.0, y as i32 + d.1); i < 0 || j < 0 || i >= n as i32 || j >= n as i32 || high(i as usize, j as usize) > h / 2 }).count() as f32;
        let wide = ((1.22 - 0.11 * around) * (0.86 + 0.28 * r(7)) * if tall < 9.0 { 1.25 } else { 1.0 }).max(3.2 * metres / tall * 0.6).clamp(0.6, 1.8);
        let at = (geo::to_map(lat, lon, ground - 0.15) - centre).as_vec3(); let luck = (r(8) * 0.98 + 0.01).min(0.99); let t = Tree { at, tall, wide, kind, tint: pack(tint), luck, altitude };
        let s = &mut made.halves[made.trees.len() % 2]; let first = s.at.len() as u32;
        for corner in 0..4 { s.at.push(at); s.uv.push(Vec2::new((corner + 4 * kind) as f32 + wide / 2.0, tall)); s.uv_b.push(Vec2::new(t.tint as f32, altitude.floor() + luck)) } s.tri.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        low = low.min(at - Vec3::new(tall, 1.0, tall)); top = top.max(at + Vec3::splat(tall * 1.1)); made.trees.push(t);
    } }
    made.herd = herd(tile, canopy, heights, photo, &taken, fields, centre);
    if !made.trees.is_empty() { made.half = (top - low) / 2.0; made.middle = (top + low) / 2.0 }
    made
}

/// An animal: where it stands, which way it looks, and which of `life`'s it is.
pub type Beast = (Vec3, f32, u8);
/// A herd on open, green and fairly even ground, on about every third tile that has any: sheep high up, cows and a few horses below.
fn herd(tile: Tile, canopy: &Canopy, heights: &Heights, photo: Option<&Photo>, taken: &[bool], fields: &[&Airport], centre: DVec3) -> Vec<Beast> {
    let key = (tile.y as f64, tile.x as f64); let r = |salt| chance(key, salt); let Some(p) = photo else { return vec![] }; if r(900) > 0.42 { return vec![] } let n = canopy.size as usize; let metres = tile.width() / n as f64;
    let good = |x: f64, y: f64| {
        if x < 1.0 || y < 1.0 || x >= n as f64 - 1.0 || y >= n as f64 - 1.0 { return None } let (i, j) = (x as usize, y as usize); if (-1i32..=1).any(|a| (-1i32..=1).any(|b| { let k = (j as i32 + b) as usize * n + (i as i32 + a) as usize; canopy.quarter_m[k] > 3 || taken[k] })) { return None }
        let q = p.size as f64 / n as f64; let k = ((y * q) as usize * p.size as usize + (x * q) as usize) * 4; let c = shape::linear([p.rgba[k], p.rgba[k + 1], p.rgba[k + 2]]); let light = c.element_sum() / 3.0; if c.y < c.x * 0.97 || c.y < c.z * 1.22 || !(0.02..0.30).contains(&light) { return None }
        let (lat, lon) = tile.lat_lon(x / n as f64, y / n as f64); if fields.iter().any(|f| f.near(lat, lon)) { return None } let (h, up) = heights.at(lat, lon); (up[2] > 0.93).then(|| (geo::to_map(lat, lon, h) - centre).as_vec3())
    };
    for k in 0..7u32 {
        let (x, y) = ((0.12 + 0.76 * r(901 + k * 2) as f64) * n as f64, (0.12 + 0.76 * r(902 + k * 2) as f64) * n as f64); if (0..8).filter(|a| { let (s, c) = (*a as f64 * 0.785).sin_cos(); good(x + c * 14.0 / metres, y + s * 14.0 / metres).is_some() }).count() < 7 { continue }
        let (lat, lon) = tile.lat_lon(x / n as f64, y / n as f64); let high = heights.at(lat, lon).0; if high > 2_500.0 { return vec![] } let sheep = r(950) < if high > 1_600.0 { 0.55 } else { 0.18 }; let horses = !sheep && r(951) < 0.14; let many = if sheep { 18 + (r(952) * 24.0) as u32 } else if horses { 2 + (r(952) * 4.0) as u32 } else { 7 + (r(952) * 15.0) as u32 }; let wide = if sheep { 17.0 } else { 34.0 } / metres; let facing = r(953) * 6.28;
        return (0..many).filter_map(|m| { let c = |s: u32| chance((key.0 + m as f64 * 1e-3, key.1), 960 + s); let (a, d) = (c(1) as f64 * 6.283, (c(2) as f64).sqrt() * wide); let at = good(x + a.cos() * d, y + a.sin() * d)?; let kind = if sheep { 2 } else if horses { 3 } else { (c(3) < 0.68) as u8 }; Some((at, facing + (c(4) - 0.5) * 3.6, kind)) }).collect();
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Needs the network the first time. The wood north of Courchevel's runway.
    #[test] fn a_wood_grows() {
        let w = common::world::World::open(&common::sim::cache(), false); let t = Tile::at(45.4040, 6.6300, 16); let (c, h, p) = (w.canopy(t, 0.0), w.heights(t, 0.0), w.photo(t, 1, 0.0));
        let (c, h, p) = loop { if let (Some(c), Some(h), Some(p)) = (c.poll(), h.poll(), p.poll()) { break (c.unwrap(), h.unwrap(), p.unwrap()) } std::thread::sleep(std::time::Duration::from_millis(5)) };
        let begun = std::time::Instant::now(); let m = build(t, &c, &h, Some(&p), &[], &[]); let mut kinds = [0; tree::KINDS]; for t in &m.trees { kinds[t.kind] += 1 } let mean = m.trees.iter().map(|t| t.tall).sum::<f32>() / m.trees.len().max(1) as f32;
        println!("{} trees, {mean:.1} m tall on average, kinds {kinds:?}, in {:.0} ms", m.trees.len(), begun.elapsed().as_secs_f64() * 1000.0);
        let tint = m.trees.iter().fold(Vec3::ZERO, |s, t| s + Vec3::new((t.tint >> 11) as f32 / 31.0, (t.tint >> 5 & 63) as f32 / 63.0, (t.tint & 31) as f32 / 31.0) * 2.0) / m.trees.len().max(1) as f32; println!("average tint {tint:.2}");
        assert!(m.trees.len() > 500 && m.trees.iter().all(|t| t.at.is_finite() && t.tall > 2.0 && t.wide < 2.0) && m.halves[0].at.len() + m.halves[1].at.len() == 4 * m.trees.len());
    }
}
