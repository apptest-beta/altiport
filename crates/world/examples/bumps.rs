//! Rolls along every taxiway line and looks for places where the ground steps or kinks.
//! `cargo run -p world --example bumps LFPG EHAM`, or `all`.
use std::path::Path;
fn main() {
    let want: Vec<String> = std::env::args().skip(1).collect(); let w = world::World::open(Path::new("data/cache"), std::env::var("OFFLINE").is_ok());
    for a in world::airports().iter().filter(|a| want.iter().any(|w| *w == a.icao || w == "all" && a.runways.iter().any(|r| r.length_m() > 1900.0))) {
        let far = (a.reach.0 * 111_000.0).max(a.reach.1 * 74_000.0) + 200.0; if let Err(e) = w.prepare(a.lat, a.lon, far, &|_| {}) { println!("{}: {e}", a.icao); continue }
        let (mut bad, mut long): (Vec<(f64, f64, f64, f64)>, f64) = (vec![], 0.0);
        for l in &a.lines {
            let mut road = vec![]; for s in l.windows(2) { let d = geo::distance_bearing(s[0], s[1]).0; let n = (d / 2.0).ceil().max(1.0) as usize; for k in 0..n { let u = k as f64 / n as f64; road.push((s[0].0 + (s[1].0 - s[0].0) * u, s[0].1 + (s[1].1 - s[0].1) * u)) } } long += road.len() as f64 * 2.0;
            let h: Vec<f64> = road.iter().map(|p| w.ground(p.0, p.1).height).collect();
            // Over ten metres: how much the slope changes.
            for i in 5..h.len().saturating_sub(5) { let d = |p: usize, q: usize| geo::distance_bearing(road[p], road[q]).0.max(1.0); let (x, y) = ((h[i] - h[i - 5]) / d(i - 5, i), (h[i + 5] - h[i]) / d(i, i + 5)); let kink = (y - x).abs(); let steep = x.abs().max(y.abs()); if kink > 0.06 || steep > 0.06 { bad.push((road[i].0, road[i].1, kink, steep)) } }
        }
        bad.sort_by(|p, q| (q.2 + q.3).total_cmp(&(p.2 + p.3))); let mut worst: Vec<(f64, f64, f64, f64)> = vec![]; for b in &bad { if worst.iter().all(|o| geo::distance_bearing((o.0, o.1), (b.0, b.1)).0 > 80.0) { worst.push(*b) } }
        println!("{} {}: {:.0} km of lines, {} places", a.icao, a.name, long / 1000.0, worst.len()); for b in worst.iter().take(if want.len() < 4 && want[0] != "all" { 40 } else { 3 }) { println!("   {:.5} {:.5}  kink {:.0} %, slope {:.0} %", b.0, b.1, b.2 * 100.0, b.3 * 100.0) }
    }
}
