//! Pictures of the ground and sky from places a pilot knows: `node scripts/q.mjs run app look [name] [weather] [UTC hour]`.
//! `look courchevel broken 17.5` draws only that view, in the first weather whose name contains "broken", in the evening.
use common::{shot::{self, Snap}, *};
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); let only = args.first().cloned();
    let weather = Weather::presets().into_iter().find(|w| w.name.to_lowercase().contains(args.get(1).map_or("clear", String::as_str))).unwrap_or_default();
    let tag = args.get(1).map_or(String::new(), |w| format!("-{w}{}", args.get(2).map_or(String::new(), |h| format!("-{h}"))));
    let mut app = shot::app(1920, 1080);
    app.insert_resource(Land(world::World::open(&sim::cache(), false))).add_plugins((terrain::TerrainPlugin, sky::SkyPlugin)).insert_resource(weather);
    // Mid-morning in July, when slopes have both light and shade.
    app.insert_resource(Clock(sim::Clock { year: 2026, month: 7, day: 14, hours: args.get(2).and_then(|h| h.parse().ok()).unwrap_or(8.0) }));
    let ready = |w: &mut bevy::prelude::World| w.resource::<terrain::Ground>().settled();
    let views: [(&str, f64, f64, f64, f64, f64, f32); 5] = [
        ("mont-blanc", 45.945, 6.80, 3300.0, 160.0, -4.0, 55.0),
        ("courchevel", 45.412, 6.648, 2350.0, 208.0, -11.0, 55.0),
        ("annecy", 45.80, 6.23, 1900.0, 335.0, -12.0, 60.0),
        ("low", 45.3990, 6.6372, 1990.0, 215.0, -2.0, 60.0),
        ("above", 45.60, 6.60, 4600.0, 60.0, -8.0, 60.0),
    ];
    let snaps = views.into_iter().filter(|v| only.as_ref().is_none_or(|o| o.split(',').any(|o| v.0.contains(o))))
        .map(|(name, lat, lon, alt, heading, pitch, fov)| Snap::new(format!("terrain/{name}{tag}"), move |w| shot::look(w, lat, lon, alt, heading, pitch, fov)).when(ready).within(120).settle(40)).collect();
    shot::run(app, snaps);
}
