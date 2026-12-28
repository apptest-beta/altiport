//! Fetches the Netherlands around its airfields, along the challenges and over Amsterdam, into the cache the game uses, so that the first flight does not have to wait.
//!   cargo run -p world --example prefetch_nl
use geo::Tile;
use std::{collections::BTreeSet, path::Path, sync::atomic::{AtomicU32, Ordering::Relaxed}};
use world::World;
fn around(at: (f64, f64), z: u8, reach: f64, out: &mut BTreeSet<(u8, u32, u32)>) { let w = Tile::at(at.0, at.1, z).width(); let (x, y) = Tile::units(at.0, at.1, z); let n = (reach / w).ceil() as i64; for j in -n..=n { for i in -n..=n { let (tx, ty) = (x.floor() as i64 + i, y.floor() as i64 + j); let d = (tx as f64 + 0.5 - x).hypot(ty as f64 + 0.5 - y) * w; if d < reach + w * 0.6 { out.insert((z, tx as u32, ty as u32)); } } } }
fn main() {
    let w = World::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false);
    // Schiphol and the city first; then the way to them, the mills, the turbines and the other airfields.
    let places: [((f64, f64), f64); 11] = [((52.3085, 4.7640), 1.0), ((52.3700, 4.8900), 1.0), ((52.3450, 4.9000), 1.0), ((51.8850, 4.6400), 0.8), ((52.2700, 4.7000), 0.7), ((52.3750, 5.3000), 0.6), ((51.9570, 4.4400), 0.7), ((52.4530, 5.5140), 0.7), ((52.1920, 5.1460), 0.7), ((52.3400, 4.7100), 0.7), ((52.3300, 4.8300), 0.7)];
    for (n, (at, big)) in places.into_iter().enumerate() {
        let begun = std::time::Instant::now(); let (mut ground, mut fine, mut houses, mut life, mut lakes) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for z in 10..=16u8 { around(at, z, Tile::at(at.0, at.1, z).width() * 2.0, &mut ground) } around(at, 16, 2_600.0 * big, &mut fine); around(at, 15, 4_500.0 * big, &mut houses); around(at, 14, 3_800.0 * big, &mut life); around(at, 12, 8_000.0, &mut lakes);
        let t = |k: (u8, u32, u32)| Tile { z: k.0, x: k.1, y: k.2 }; let bad = AtomicU32::new(0);
        fn all<T>(jobs: Vec<world::Job<T>>, bad: &AtomicU32) { for j in jobs { loop { match j.poll() { None => std::thread::sleep(std::time::Duration::from_millis(25)), Some(r) => { if r.is_err() { bad.fetch_add(1, Relaxed); } break } } } } }
        std::thread::scope(|s| {
            s.spawn(|| all(lakes.iter().map(|&k| w.water(t(k), 0.0)).collect(), &bad)); s.spawn(|| all(life.iter().map(|&k| w.streets(t(k), 0.0)).collect(), &bad)); s.spawn(|| all(houses.iter().map(|&k| w.buildings(t(k), 0.0)).collect(), &bad)); s.spawn(|| all(fine.iter().map(|&k| w.canopy(t(k), 1.0)).collect(), &bad));
            s.spawn(|| all(ground.iter().chain(&fine).map(|&k| w.heights(t(k), 0.0)).collect(), &bad)); s.spawn(|| all(ground.iter().chain(&fine).map(|&k| w.photo(t(k), 1, 1.0)).collect(), &bad));
        });
        println!("{} of {}: {} ground, {} houses, {} streets, {} not had, {:.0} s", n + 1, places.len(), ground.len() + fine.len(), houses.len(), life.len(), bad.load(Relaxed), begun.elapsed().as_secs_f32());
    }
}
