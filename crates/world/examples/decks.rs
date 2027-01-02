//! Finds taxiways and aprons that run over a cutting, and bridges them: writes `crates/world/src/decks.bin`.
//! `cargo run -p world --example decks` for every large airport, or with their codes to only look.
use std::{collections::{BinaryHeap, HashMap}, path::Path};
use world::{CELLS, GROUND_ZOOM};
/// The steepest a taxiway may be, and the least change worth keeping, metres.
const STEEP: f32 = 0.025; const LEAST: f32 = 0.12;
fn main() {
    world::decks::BARE.store(true, std::sync::atomic::Ordering::Relaxed);
    let want: Vec<String> = std::env::args().skip(1).collect(); let mut out: Vec<(u32, u32, f32)> = vec![];
    for a in world::airports().iter().filter(|a| if want.is_empty() { a.runways.iter().any(|r| r.length_m() > 1_900.0) } else { want.contains(&a.icao) }) {
        let root = Path::new("data").join("cache"); let w = world::World::open(&root, std::env::var("OFFLINE").is_ok());
        let far = (a.reach.0 * 111_000.0).max(a.reach.1 * 111_000.0 * a.lat.to_radians().cos()) + 200.0; if let Err(e) = w.prepare(a.lat, a.lon, far, &|_| {}) { println!("{}: {e}", a.icao); continue }
        // The grid over the airfield, and which of its points are paved.
        let n = CELLS as f64; let all = (1u64 << GROUND_ZOOM) as f64 * n; let grid = |p: (f64, f64)| ((p.1 + 180.0) / 360.0 * all, (1.0 - (p.0.to_radians().tan() + 1.0 / p.0.to_radians().cos()).ln() / std::f64::consts::PI) / 2.0 * all);
        let back = |x: f64, y: f64| ((std::f64::consts::PI * (1.0 - 2.0 * y / all)).sinh().atan().to_degrees(), x / all * 360.0 - 180.0);
        let ps: Vec<(f64, f64)> = a.pavement.iter().flat_map(|p| p[0].iter()).chain(a.lines.iter().flatten()).map(|p| grid(*p)).collect(); if ps.is_empty() { continue }
        let (x0, y0) = (ps.iter().map(|p| p.0).fold(f64::MAX, f64::min).floor() - 6.0, ps.iter().map(|p| p.1).fold(f64::MAX, f64::min).floor() - 6.0); let (wide, high) = ((ps.iter().map(|p| p.0).fold(0.0, f64::max) - x0) as usize + 8, (ps.iter().map(|p| p.1).fold(0.0, f64::max) - y0) as usize + 8);
        let cell = (40_075_016.7 / all * a.lat.to_radians().cos()) as f32; let mut paved = vec![false; wide * high];
        for p in &a.pavement { for y in 0..high { let gy = y0 + y as f64; let mut cuts: Vec<f64> = vec![]; for ring in p { for i in 0..ring.len() { let (u, v) = (grid(ring[i]), grid(ring[(i + 1) % ring.len()])); if (u.1 > gy) != (v.1 > gy) { cuts.push(u.0 + (gy - u.1) / (v.1 - u.1) * (v.0 - u.0)) } } } cuts.sort_by(f64::total_cmp); for c in cuts.chunks_exact(2) { let mut x = (c[0] - x0).ceil().max(0.0) as usize; while (x as f64) < c[1] - x0 && x < wide { paved[y * wide + x] = true; x += 1 } } } }
        let wing = 14.0 / cell as f64; for l in &a.lines { for s in l.windows(2) { let (u, v) = (grid(s[0]), grid(s[1])); let (u, v) = ((u.0 - x0, u.1 - y0), (v.0 - x0, v.1 - y0)); let long = ((v.0 - u.0).powi(2) + (v.1 - u.1).powi(2)).max(1e-9); for y in (u.1.min(v.1) - wing).floor().max(0.0) as usize..=((u.1.max(v.1) + wing).ceil() as usize).min(high - 1) { for x in (u.0.min(v.0) - wing).floor().max(0.0) as usize..=((u.0.max(v.0) + wing).ceil() as usize).min(wide - 1) { let (px, py) = (x as f64, y as f64); let k = (((px - u.0) * (v.0 - u.0) + (py - u.1) * (v.1 - u.1)) / long).clamp(0.0, 1.0); if (px - u.0 - k * (v.0 - u.0)).hypot(py - u.1 - k * (v.1 - u.1)) <= wing { paved[y * wide + x] = true } } } } }
        // Every triangle under a wheel needs its corners up there.
        let around = |k: usize| { let (x, y) = ((k % wide) as i32, (k / wide) as i32); (-1..=1).flat_map(move |j| (-1..=1).map(move |i| (i, j))).filter(move |d| *d != (0, 0) && x + d.0 >= 0 && y + d.1 >= 0 && x + d.0 < wide as i32 && y + d.1 < high as i32).map(move |d| (((y + d.1) * wide as i32 + x + d.0) as usize, if d.0 != 0 && d.1 != 0 { 1.4142f32 } else { 1.0 })) };
        let grown = |m: &[bool]| -> Vec<bool> { (0..m.len()).map(|k| m[k] || around(k).any(|n| m[n.0])).collect() }; let deck = grown(&paved);
        let bare: Vec<f32> = (0..wide * high).map(|k| { let p = back(x0 + (k % wide) as f64, y0 + (k / wide) as f64); w.ground(p.0, p.1).height as f32 }).collect();
        // Single spikes, a sign or a parked aircraft the laser saw, are taken down first.
        let mut h = bare.clone(); for k in (0..h.len()).filter(|&k| deck[k]) { let (x, y) = ((k % wide) as i32, (k / wide) as i32); let mut v: Vec<f32> = (-2..=2).flat_map(|j| (-2..=2).map(move |i| (x + i, y + j))).filter(|p| p.0 >= 0 && p.1 >= 0 && p.0 < wide as i32 && p.1 < high as i32).map(|p| (p.1 * wide as i32 + p.0) as usize).filter(|&q| deck[q]).map(|q| bare[q]).collect(); v.sort_by(f32::total_cmp); let m = v[v.len() / 2]; if bare[k] > m + 0.4 { h[k] = m } }
        // The lowest surface over all of it that is nowhere steeper than a taxiway may be.
        #[derive(PartialEq)] struct At(f32, usize); impl Eq for At {} impl PartialOrd for At { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } } impl Ord for At { fn cmp(&self, o: &Self) -> std::cmp::Ordering { self.0.total_cmp(&o.0).then(self.1.cmp(&o.1)) } }
        let mut heap: BinaryHeap<At> = (0..h.len()).filter(|&k| deck[k]).map(|k| At(h[k], k)).collect(); while let Some(At(v, k)) = heap.pop() { if v < h[k] { continue } for (q, d) in around(k) { let low = v - STEEP * cell * d; if deck[q] && h[q] < low - 1e-4 { h[q] = low; heap.push(At(low, q)) } } }
        // No edges where a ramp begins.
        let moved: Vec<usize> = { let m: Vec<bool> = (0..h.len()).map(|k| deck[k] && (h[k] - bare[k]).abs() > LEAST).collect(); let m = grown(&grown(&m)); (0..h.len()).filter(|&k| m[k] && deck[k]).collect() };
        for _ in 0..12 { let new: Vec<f32> = moved.iter().map(|&k| { let (mut s, mut n) = (h[k] * 2.0, 2.0f32); for (q, _) in around(k) { if deck[q] { s += h[q]; n += 1.0 } } s / n }).collect(); for (&k, v) in moved.iter().zip(new) { h[k] = v } }
        // Beside it the bank goes down.
        let mut put: HashMap<usize, f32> = moved.iter().filter(|&&k| (h[k] - bare[k]).abs() > 0.02).map(|&k| (k, h[k])).collect(); let edge: Vec<usize> = put.keys().copied().collect(); for k in edge { for (q, _) in around(k) { if !deck[q] && !put.contains_key(&q) { let (mut s, mut n) = (0.0, 0.0f32); for (o, _) in around(q) { if deck[o] { s += h[o]; n += 1.0 } } if n > 0.0 { put.insert(q, bare[q] + (s / n - bare[q]) * 0.45); } } } }
        let (most, least) = put.iter().fold((0.0f32, 0.0f32), |m, (&k, v)| (m.0.max(v - bare[k]), m.1.min(v - bare[k]))); let high_up = put.iter().filter(|(k, v)| *v - bare[**k] > 1.0).count();
        println!("{} {}: {} paved points, {} changed, {} by more than a metre, up to {most:.1} m up and {:.1} m down", a.icao, a.name, paved.iter().filter(|p| **p).count(), put.len(), high_up, -least);
        out.extend(put.into_iter().map(|(k, v)| ((x0 as u32) + (k % wide) as u32, (y0 as u32) + (k / wide) as u32, v)));
    }
    out.sort_by_key(|p| (p.1, p.0)); println!("{} points", out.len()); if want.is_empty() || std::env::var("WRITE").is_ok() { let b: Vec<u8> = out.iter().flat_map(|p| [p.0.to_le_bytes(), p.1.to_le_bytes(), p.2.to_le_bytes()].concat()).collect(); std::fs::write("crates/world/src/decks.bin", b).unwrap() }
}
