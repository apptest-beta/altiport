//! Lowest and highest of every height tile round a place, to find ones that cannot be.   node scripts/q.mjs run world heights <lat> <lon>
use geo::Tile; use world::World;
fn main() {
    let a: Vec<f64> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect(); let w = World::open(std::path::Path::new("data/cache"), false); let mut jobs = vec![];
    for (z, r) in [(8u8, 1i64), (9, 1), (10, 2), (11, 3), (12, 4), (13, 5), (14, 6)] { let t = Tile::at(a[0], a[1], z); for y in -r..=r { for x in -r..=r { let mut n = t; n.x = (t.x as i64 + x) as _; n.y = (t.y as i64 + y) as _; jobs.push((n, w.heights(n, z as f32))) } } }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(70); let mut late = 0;
    for (t, j) in jobs { let v = loop { if let Some(v) = j.poll() { break Some(v) } if std::time::Instant::now() > end { break None } std::thread::sleep(std::time::Duration::from_millis(3)) };
        match v { None => late += 1, Some(Err(e)) => println!("{t:?}: {}", e.chars().take(150).collect::<String>()), Some(Ok(h)) => { let nan = h.h.iter().filter(|v| !v.is_finite()).count(); if nan > 0 || h.min < 250.0 || h.max > 4900.0 || !(h.min <= h.max) { println!("{t:?}: {} to {}, {nan} not numbers", h.min, h.max) } } } }
    println!("{late} did not come in time");
}
