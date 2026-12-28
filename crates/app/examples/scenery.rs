//! Pictures of airfields, villages and woods: `node scripts/q.mjs run app scenery [names] [weather] [UTC hour]`.
//! `scenery runway,town clear 16` draws every view whose name contains "runway" or "town", in the late afternoon.
use common::{shot::{self, Snap}, *};
/// Seen from a place in a runway's own metres: along from its first end, to the right of it, and up from its surface.
struct View { name: &'static str, icao: &'static str, at: (f64, f64, f64), turn: f64, pitch: f64, fov: f32 }
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); let only = args.first().filter(|a| *a != "all").cloned();
    let weather = Weather::presets().into_iter().find(|w| w.name.to_lowercase().contains(args.get(1).map_or("clear", String::as_str))).unwrap_or_default();
    let tag = args.get(1).map_or(String::new(), |w| format!("-{w}{}", args.get(2).map_or(String::new(), |h| format!("-{h}"))));
    let mut app = shot::app(1920, 1080);
    app.insert_resource(Land(world::World::open(&sim::cache(), false))).add_plugins((terrain::TerrainPlugin, sky::SkyPlugin, scenery::SceneryPlugin)).insert_resource(weather);
    app.insert_resource(Clock(sim::Clock { year: 2026, month: 7, day: 14, hours: args.get(2).and_then(|h| h.parse().ok()).unwrap_or(8.0) }));
    let v = |name, icao, at, turn, pitch, fov| View { name, icao, at, turn, pitch, fov };
    let views = [
        // Along the runway, `turn` degrees to the right of its heading.
        v("runway", "LFLJ", (-12.0, 0.0, 2.4), 0.0, -1.0, 60.0), v("final", "LFLJ", (1100.0, 0.0, 65.0), 180.0, -4.0, 45.0), v("paint", "LFLJ", (500.0, 6.0, 1.7), 190.0, -14.0, 60.0), v("apron", "LFLJ", (420.0, 60.0, 12.0), 215.0, -8.0, 65.0), v("sock", "LFLJ", (480.0, -14.0, 3.0), 215.0, 2.0, 40.0),
        v("annecy", "LFLP", (-700.0, 0.0, 45.0), 0.0, -4.0, 40.0), v("piano", "LFLP", (0.0, 9.0, 1.8), -8.0, -9.0, 60.0),
        v("town", "LFLP", (-3300.0, 700.0, 260.0), 200.0, -14.0, 55.0), v("street", "LFLP", (-4300.0, 700.0, 30.0), 200.0, -10.0, 60.0),
        v("village", "LFLJ", (-600.0, -1500.0, 60.0), 290.0, -10.0, 55.0), v("chalets", "LFLJ", (-900.0, -1300.0, 20.0), 300.0, -12.0, 55.0),
        v("wood", "LFLJ", (300.0, -330.0, 40.0), 300.0, -12.0, 60.0), v("trees", "LFLJ", (250.0, -230.0, 5.0), 300.0, -3.0, 55.0), v("valley", "LFLJ", (0.0, -900.0, 500.0), 280.0, -12.0, 60.0),
    ];
    let snaps = views.into_iter().filter(|v| only.as_ref().is_none_or(|o| o.split(',').any(|o| v.name.contains(o)))).map(|v| Snap::new(format!("scenery/{}{tag}", v.name), move |w| {
        let r = &world::airports().iter().find(|a| a.icao == v.icao).unwrap().runways[0]; let (lat, lon) = r.at(v.at.0, v.at.1); let land = w.resource::<Land>().clone(); let _ = land.prepare(lat, lon, 60.0, &|_| ());
        shot::look(w, lat, lon, land.ground(lat, lon).height + v.at.2, r.heading(0) + v.turn, v.pitch, v.fov)
    }).when(|w| { let up = w.resource::<terrain::Ground>().settled() && w.resource::<scenery::Scenery>().settled(); if up { let s = w.resource::<scenery::Scenery>(); println!("{} trees, {} of them models", s.trees(), s.models()) } up }).within(110).settle(60)).collect();
    shot::run(app, snaps);
}
