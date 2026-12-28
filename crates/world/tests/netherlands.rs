//! The Dutch map against what is known of real places. Needs the network the first time.
use geo::Tile;
use std::path::Path;
use world::{Carries, Job, World, airports, runway_start};
fn world() -> World { World::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false) }
fn wait<T>(j: Job<T>) -> std::sync::Arc<T> { loop { if let Some(r) = j.poll() { return r.unwrap() } std::thread::sleep(std::time::Duration::from_millis(20)) } }
#[test] fn the_land_lies_below_the_sea() {
    let w = world(); for (name, lat, lon, h, slack) in [("Schiphol, runway 06", 52.2950, 4.7528, -3.5, 0.6), ("Dam square, Amsterdam", 52.3731, 4.8926, 1.8, 1.2), ("Flevoland near Lelystad", 52.4700, 5.4800, -4.0, 1.2), ("The IJ", 52.3850, 4.8990, 0.3, 2.0), ("Dunes at Zandvoort", 52.3560, 4.5230, 9.0, 9.0), ("The North Sea", 52.35, 4.38, 0.0, 0.1), ("The Markermeer", 52.48, 5.15, -1.0, 1.2)] {
        w.prepare(lat, lon, 200.0, &|_| {}).unwrap(); let s = w.ground(lat, lon); println!("{name}: {:.2} m, expected about {h}", s.height); assert!(s.exact && (s.height - h).abs() < slack, "{name}: {}", s.height) }
}
#[test] fn neighbours_fit_together() {
    let w = world(); let (mut worst, mut far, mut all) = (0f32, 0, 0); for (lat, lon) in [(52.373, 4.893), (52.31, 4.76), (52.40, 4.90)] { let t = Tile::at(lat, lon, 15); let (a, b, c) = (wait(w.heights(t, 0.0)), wait(w.heights(Tile { x: t.x + 1, ..t }, 0.0)), wait(w.heights(Tile { y: t.y + 1, ..t }, 0.0)));
        for j in 0..=64 { for d in [a.h[j * 65 + 64] - b.h[j * 65], a.h[64 * 65 + j] - c.h[j]] { all += 1; if d.abs() > 0.3 { far += 1; println!("{t:?} {j}: {d:.2}") } } worst = worst.max((a.h[j * 65 + 64] - b.h[j * 65]).abs()).max((a.h[64 * 65 + j] - c.h[j]).abs()) } assert!(a.h.iter().all(|v| v.is_finite())) } println!("largest step between neighbours {worst} m, {far} of {all} above 0.3 m"); assert!(far * 20 < all && worst < 4.0);
}
#[test] fn old_houses_stand_along_the_canals() {
    let w = world(); let b = wait(w.buildings(Tile::at(52.3745, 4.8868, 15), 0.0)); let mut years: Vec<u16> = b.iter().map(|b| b.year).collect(); years.sort_unstable(); let mut high: Vec<f32> = b.iter().map(|b| b.height_m + b.ridge_m.unwrap_or(0.0)).collect(); high.sort_by(f32::total_cmp); let pitched = b.iter().filter(|b| b.ridge_m.is_some_and(|r| r > 0.8)).count();
    println!("{} houses, half of them older than {}, half of them higher than {:.1} m, {pitched} with a pitched roof", b.len(), years[years.len() / 2], high[high.len() / 2]); assert!(b.len() > 700 && years[years.len() / 2] < 1900 && (8.0..20.0).contains(&high[high.len() / 2]) && pitched * 3 > b.len());
    let water = wait(w.water(Tile::at(52.3745, 4.8868, 12), 0.0)); for name in ["Prinsengracht", "Keizersgracht", "Herengracht", "Amstel"] { assert!(water.iter().any(|w| w.name.contains(name)), "{name}") } println!("{} waters", water.len());
}
#[test] fn roads_are_driven_on_the_right() {
    let w = world(); let s = wait(w.streets(Tile::at(52.3390, 4.8900, 14), 0.0)); let km = |c| s.ways.iter().filter(|w| w.carries == c).flat_map(|w| w.line.windows(2)).map(|p| geo::distance_bearing((p[0].0, p[0].1), (p[1].0, p[1].1)).0).sum::<f64>() / 1000.0; println!("{} ways: {:.1} km of motorway, {:.1} main, {:.1} local, {:.1} rail; {} on bridges, {} car parks", s.ways.len(), km(Carries::Motorway), km(Carries::Main), km(Carries::Local), km(Carries::Train), s.ways.iter().filter(|w| w.level > 0).count(), s.lots.len());
    assert!(km(Carries::Motorway) > 1.5 && km(Carries::Train) > 0.5 && km(Carries::Local) > 5.0);
    // The Amsterdam ring runs east and west here: whatever goes east lies south of what goes west.
    let (mut east, mut west) = (vec![], vec![]); for m in s.ways.iter().filter(|w| w.carries == Carries::Motorway && w.line.len() > 1) { let (mut a, mut b) = (m.line[0], m.line[m.line.len() - 1]); if m.one_way < 0 { std::mem::swap(&mut a, &mut b) } let d = (b.1 - a.1) * 68.0; if d.abs() < 0.08 { continue } if d > 0.0 { east.push((a.0 + b.0) / 2.0) } else { west.push((a.0 + b.0) / 2.0) } }
    let mid = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] }; let (e, o) = (mid(&mut east), mid(&mut west)); println!("eastbound {} pieces about {e:.5}, westbound {} about {o:.5}", east.len(), west.len()); assert!(e < o);
}
#[test] fn schiphol_is_as_published() {
    let w = world(); let a = airports().iter().find(|a| a.icao == "EHAM").unwrap(); for (name, length, heading) in [("18R", 3800.0, 183.2), ("18C", 3300.0, 183.2), ("18L", 3400.0, 183.2), ("06", 3500.0, 57.8), ("09", 3453.0, 86.8), ("04", 2014.0, 41.2)] { let r = a.runways.iter().find(|r| r.names.0 == name).unwrap(); let h = runway_start(a, name).unwrap().2; println!("{name}: {:.0} m, {h:.1}", r.length_m()); assert!((r.length_m() - length).abs() < 22.0 && (h - heading).abs() < 0.6) }
    let t = Tile::at(52.3400, 4.7098, 16); let c = wait(w.canopy(t, 0.0)); let p = wait(w.photo(t, 0, 0.0)); println!("tallest beside the Polderbaan {} m, photo {} px", *c.quarter_m.iter().max().unwrap() as f32 / 4.0, p.size); assert!(p.size == 256);
}
