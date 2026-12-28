//! What the map holds round a place, to find a tile with far too much in it.   node scripts/q.mjs run world count <lat> <lon>
use geo::Tile; use world::World;
fn wait<T>(j: world::Job<T>) -> Result<std::sync::Arc<T>, String> { loop { if let Some(v) = j.poll() { return v } std::thread::sleep(std::time::Duration::from_millis(5)) } }
fn main() {
    let a: Vec<f64> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect(); let w = World::open(std::path::Path::new("data/cache"), false);
    let round = |z: u32, r: i64| { let t = Tile::at(a[0], a[1], z as u8); let mut v = vec![]; for y in -r..=r { for x in -r..=r { let mut n = t; n.x = (t.x as i64 + x) as _; n.y = (t.y as i64 + y) as _; v.push(n) } } v };
    for (z, r) in [(12, 3)] { for t in round(z, r) { match wait(w.water(t, 0.0)) { Ok(v) => { let p: usize = v.iter().flat_map(|w| &w.rings).map(Vec::len).sum(); if p > 0 { println!("water {t:?}: {} with {p} points, largest {}, bad {}", v.len(), v.iter().flat_map(|w| &w.rings).map(Vec::len).max().unwrap_or(0), v.iter().flat_map(|w| &w.rings).flatten().filter(|p| !p.0.is_finite() || !p.1.is_finite() || (p.0 - a[0]).abs() > 2.0 || (p.1 - a[1]).abs() > 2.0).count()) } } Err(e) => println!("water {t:?}: {e}") } } }
    for t in round(15, 5) { match wait(w.buildings(t, 0.0)) { Ok(v) => { let p: usize = v.iter().map(|b| b.ring.len()).sum(); if v.len() > 1500 || p > 20_000 { println!("buildings {t:?}: {} with {p} points", v.len()) } } Err(e) => println!("buildings {t:?}: {e}") } }
    for t in round(14, 3) { match wait(w.streets(t, 0.0)) { Ok(v) => println!("streets {t:?}: {} ways", v.ways.len()), Err(e) => println!("streets {t:?}: {e}") } }
}
