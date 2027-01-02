//! Taxiways that cross a road, a railway or a river on a bridge. The surveys have no bridges, only the cutting below them, and an airliner would fall into it.
//! `examples/decks.rs` finds them on the pavement of every large airport and writes `decks.bin`: points of the height grid and how high the pavement runs there.
use crate::{CELLS, GROUND_ZOOM};
use geo::Tile;
use std::{collections::{HashMap, HashSet}, sync::{LazyLock, atomic::{AtomicBool, Ordering::Relaxed}}};

/// For the tool that finds them: show the ground as it was surveyed.
pub static BARE: AtomicBool = AtomicBool::new(false);
type Decks = (HashSet<(u32, u32)>, HashMap<(u32, u32), f32>);
/// The ground tiles with decks, and their points, counted from the corner of the map.
static DECKS: LazyLock<Decks> = LazyLock::new(|| {
    let all: Vec<(u32, u32, f32)> = include_bytes!("decks.bin").chunks_exact(12).map(|c| { let n = |i: usize| [c[i], c[i + 1], c[i + 2], c[i + 3]]; (u32::from_le_bytes(n(0)), u32::from_le_bytes(n(4)), f32::from_le_bytes(n(8))) }).collect(); let n = CELLS as u32;
    // A point on an edge belongs to both tiles.
    (all.iter().flat_map(|p| [(p.0 / n, p.1 / n), (p.0.saturating_sub(1) / n, p.1 / n), (p.0 / n, p.1.saturating_sub(1) / n), (p.0.saturating_sub(1) / n, p.1.saturating_sub(1) / n)]).collect(), all.iter().map(|p| ((p.0, p.1), p.2)).collect())
});
pub(crate) fn lay(t: Tile, h: &mut [f32]) {
    if BARE.load(Relaxed) || t.z > GROUND_ZOOM { return } let up = GROUND_ZOOM - t.z; let (tiles, points) = &*DECKS; if up == 0 && !tiles.contains(&(t.x, t.y)) { return }
    // Coarse tiles have every second, fourth, eighth of the same points.
    if up > 4 || up > 0 && !(0..1u32 << up).any(|j| (0..1u32 << up).any(|i| tiles.contains(&((t.x << up) + i, (t.y << up) + j)))) { return }
    let n = CELLS as u32; for j in 0..=n { for i in 0..=n { if let Some(v) = points.get(&((t.x * n + i) << up, (t.y * n + j) << up)) { h[(j * (n + 1) + i) as usize] = *v } } }
}
#[cfg(test)] mod tests {
    /// No taxiway of a large airport drops into the road it crosses. In Paris there were 42 such places.
    #[test] fn taxiways_cross_roads_on_bridges() {
        let w = crate::World::open(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false); let a = crate::airports().iter().find(|a| a.icao == "LFPG").unwrap(); w.prepare(a.lat, a.lon, 4_500.0, &|_| {}).unwrap(); let mut long = 0;
        for l in &a.lines { let mut road = vec![]; for s in l.windows(2) { let n = (geo::distance_bearing(s[0], s[1]).0 / 5.0).ceil().max(1.0) as usize; for k in 0..n { let u = k as f64 / n as f64; road.push((s[0].0 + (s[1].0 - s[0].0) * u, s[0].1 + (s[1].1 - s[0].1) * u)) } }
            let h: Vec<f64> = road.iter().map(|p| w.ground(p.0, p.1).height).collect(); for i in 2..h.len() { let d = geo::distance_bearing(road[i - 2], road[i]).0.max(1.0); long += 1; assert!(((h[i] - h[i - 2]) / d).abs() < 0.06, "{:.5} {:.5}: {:.1} m over {d:.0} m", road[i].0, road[i].1, h[i] - h[i - 2]) } } assert!(long > 10_000);
    }
}
/// Whether the pavement here is carried by a deck, for the roads below it.
pub fn carried(lat: f64, lon: f64) -> bool { let n = CELLS as f64; let t = Tile::at(lat, lon, GROUND_ZOOM); let (a, o) = (t.lat_lon(0.0, 0.0), t.lat_lon(1.0, 1.0)); let (x, y) = ((lon - a.1) / (o.1 - a.1) * n, (lat - a.0) / (o.0 - a.0) * n); DECKS.1.contains_key(&(t.x * CELLS as u32 + x.round() as u32, t.y * CELLS as u32 + y.round() as u32)) }
