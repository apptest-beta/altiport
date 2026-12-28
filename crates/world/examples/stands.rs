//! Which stands of the large airports have a building in the way of an airliner.   node scripts/q.mjs run world stands [ICAO …]
use geo::Tile; use world::{World, airports, inside};
fn main() {
    let only: Vec<String> = std::env::args().skip(1).collect(); let w = World::open(std::path::Path::new("data/cache"), false); let mut kept = std::collections::HashMap::new();
    for a in airports().iter().filter(|a| a.major() && (only.is_empty() || only.contains(&a.icao))) {
        let mut look = |what: &str, all: Vec<&world::Stand>| { let mut bad = vec![]; let mut room = vec![]; let mut late = 0;
            for (n, s) in all.iter().enumerate() {
                let k = (111_200.0, 111_320.0 * s.lat.to_radians().cos()); let h = s.heading.to_radians(); let at = |ahead: f64, right: f64| (s.lat + (ahead * h.cos() - right * h.sin()) / k.0, s.lon + (ahead * h.sin() + right * h.cos()) / k.1);
                // Nose, tail, the middle and the wings, with some room.
                let mut body: Vec<(f64, f64)> = (-7..=7).map(|i| at(i as f64 * 3.0, 0.0)).collect(); for r in [6.0, 12.0, 18.5] { body.push(at(-1.0 - r * 0.25, r)); body.push(at(-1.0 - r * 0.25, -r)) }
                // How far it is open in front of the nose.
                let front: Vec<(f64, f64, f64)> = (0..14).flat_map(|i| [-9.0, 0.0, 9.0].map(|r| { let d = i as f64 * 3.0; let p = at(21.0 + d, r); (d, p.0, p.1) })).collect(); let mut open = 42.0f64;
                let mut hit = false; for (u, v) in [(-30.0, -30.0), (30.0, -30.0), (-30.0, 30.0), (30.0, 30.0)] { let p = at(u, v); let t = Tile::at(p.0, p.1, 15);
                    let b = kept.entry((t.x, t.y)).or_insert_with(|| { let j = w.buildings(t, 0.0); let since = std::time::Instant::now(); loop { if let Some(r) = j.poll() { break r.ok() } if since.elapsed().as_secs() > 12 { break None } std::thread::sleep(std::time::Duration::from_millis(3)) } }).clone();
                    if let Some(b) = &b { for q in &front { if q.0 < open && b.iter().any(|b| inside(&b.ring, q.1, q.2)) { open = q.0 } } }
                    match b { Some(b) => hit |= b.iter().any(|b| body.iter().any(|q| inside(&b.ring, q.0, q.1))), None => late += 1 } }
                room.push(if hit { -1.0 } else { open }); if hit { bad.push(n) }
            } println!("{} {what}: {} of {} are blocked{}: {bad:?}", a.icao, bad.len(), all.len(), if late > 0 { format!(" ({late} tiles missing)") } else { String::new() }); if what == "stands" { println!("  open ahead: {room:.0?}") } };
        look("stands", a.stands.iter().collect()); look("spots", a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).collect());
    }
}
