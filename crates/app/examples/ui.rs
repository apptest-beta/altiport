//! Pictures of the interface: `node scripts/q.mjs run app ui [part of a name] [width]x[height] [plain]`. With `plain` there is no landscape behind it.
use bevy::prelude::{World as Ecs, *};
use common::{shot::{self, Snap}, *};
use ui::{Act, Acts, Desk, Fold, Screen};

fn act(w: &mut Ecs, a: Act) { w.resource_mut::<Acts>().0.push(a) }
fn stage(w: &mut Ecs, s: Stage) { w.resource_mut::<NextState<Stage>>().set(s) }
/// A flight up the valley from the start, turning.
fn aloft(w: &mut Ecs) {
    w.resource_mut::<ui::Track>().begin();
    let mut p = (45.62, 6.52); let mut heading = 200.0; let mut f = sim::Flight { ias_kt: 104.0, gs_kt: 112.0, vs_fpm: 450.0, agl_ft: 2310.0, alt_ft: 8140.0, ..default() };
    for i in 0..170 { p = geo::offset(p.0, p.1, heading, 150.0); heading += if i < 60 { 0.3 } else { -1.1 }; (f.lat, f.lon, f.heading, f.heading_mag) = (p.0, p.1, geo::compass(heading), geo::compass(heading - 3.0)); let g = Flight(f.clone()); w.resource_mut::<ui::Track>().note(&g, 2.6) }
    w.resource_mut::<Flight>().0 = f;
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let size = args.iter().find_map(|a| { let (w, h) = a.split_once('x')?; Some((w.parse().ok()?, h.parse().ok()?)) }).unwrap_or((1600u32, 900u32));
    let plain = args.iter().any(|a| a == "plain"); let only = args.iter().find(|a| *a != "plain" && !a.contains('x')).cloned();
    let mut app = shot::app(size.0, size.1);
    app.insert_resource(Land(world::World::open(&sim::cache(), false))).insert_resource(Settings::default()).insert_resource(Clock(sim::Clock { year: 2026, month: 7, day: 14, hours: 7.0 }));
    if !plain { app.add_plugins((terrain::TerrainPlugin, sky::SkyPlugin)); }
    app.add_plugins(ui::InterfacePlugin);
    let mut snaps: Vec<Snap> = Vec::new();
    let mut add = |name: &str, settle: u32, set: Box<dyn Fn(&mut Ecs) + Send + Sync>| {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) { return }
        let tag = if size == (1600, 900) { String::new() } else { format!("-{}", size.1) };
        snaps.push(Snap::new(format!("ui/{name}{tag}"), move |w| { shot::look(w, 45.412, 6.648, 2350.0, 190.0, -6.0, 55.0); set(w) }).when(move |w| w.resource::<ui::Atlas>().ready() && (plain || w.resource::<terrain::Ground>().settled())).within(90).settle(settle));
    };
    add("menu", 40, Box::new(|w| stage(w, Stage::Menu)));
    for (name, fold) in [("airfield", Fold::Airfield), ("aircraft", Fold::Aircraft), ("weather", Fold::Conditions), ("settings", Fold::Settings), ("controls", Fold::Controls), ("credits", Fold::Credits)] {
        add(name, 40, Box::new(move |w| { w.resource_mut::<Desk>().go(Screen::Menu); act(w, Act::Open(fold)) }));
    }
    add("aircraft-a320", 40, Box::new(|w| { w.resource_mut::<Desk>().go(Screen::Menu); w.resource_mut::<Setup>().aircraft = "a320".into(); act(w, Act::Open(Fold::Aircraft)) }));
    add("aircraft-otter", 40, Box::new(|w| { w.resource_mut::<Desk>().go(Screen::Menu); w.resource_mut::<Setup>().aircraft = "dhc6".into(); act(w, Act::Open(Fold::Aircraft)) }));
    add("airfield-air", 40, Box::new(|w| { w.resource_mut::<Desk>().go(Screen::Menu); act(w, Act::Open(Fold::Airfield)); act(w, Act::Airborne) }));
    add("weather-storm", 40, Box::new(|w| { w.resource_mut::<Desk>().go(Screen::Menu); act(w, Act::Preset(6)); act(w, Act::Open(Fold::Conditions)) }));
    add("weather-fog", 40, Box::new(|w| { act(w, Act::Preset(2)) }));
    add("loading", 40, Box::new(|w| {
        w.resource_mut::<Setup>().start = Setup::default().start; stage(w, Stage::Loading); let mut l = w.resource_mut::<Loading>(); l.begin();
        l.report("aircraft", 0.55, "Reading the Cessna 172"); l.report("terrain", 0.72, "Fetching aerial photos, 41 of 57"); l.report("scenery", 0.2, "Planting trees"); l.report("sky", 1.0, "");
    }));
    add("flight", 40, Box::new(|w| {
        stage(w, Stage::Flying); aloft(w); w.resource_mut::<Settings>().readouts = true; w.insert_resource(ui::hud::Finger(Vec2::new(760.0, 520.0))); w.resource_mut::<Hover>().0 = Some("Carburettor heat: off".into());
        w.write_message(Notice("The parking brake is set. Release it before adding power.".into())); w.write_message(Notice("Flaps 10°".into()));
    }));
    add("flight-mouse", 40, Box::new(|w| { stage(w, Stage::Flying); aloft(w); { let mut m = w.resource_mut::<Mouse>(); (m.flies, m.looking) = (true, true); m.at = Vec2::new(-0.3, 0.45) } let mut p = w.get_resource_or_init::<Pilot>(); (p.pitch, p.roll) = (0.45, -0.3); }));
    add("map", 40, Box::new(|w| { stage(w, Stage::Flying); aloft(w); w.resource_mut::<Desk>().go(Screen::Map) }));
    add("paused", 40, Box::new(|w| { aloft(w); w.resource_mut::<Paused>().0 = true; w.resource_mut::<Desk>().go(Screen::Paused) }));
    add("paused-settings", 40, Box::new(|w| act(w, Act::Open(Fold::Settings))));
    add("crash", 40, Box::new(|w| { w.resource_mut::<Flight>().0.crashed = Some("The left wing hit the slope at 96 knots.".into()); w.resource_mut::<Desk>().go(Screen::Over) }));
    add("deeds", 40, Box::new(|w| { w.resource_mut::<Desk>().go(Screen::Menu); act(w, Act::Open(Fold::Deeds)) }));
    add("landed", 40, Box::new(|w| {
        w.resource_mut::<Flight>().0.crashed = None; let l = ui::deeds::Landing { airfield: "Courchevel".into(), runway: Some("22".into()), past_m: 34.0, right_m: -2.1, sink_fpm: 212.0, bounces: 1, length_m: 537.0, width_m: 40.0 };
        let mut j = w.resource_mut::<ui::deeds::Judge>(); j.last = Some(l); j.best = true; let mut d = w.resource_mut::<Desk>(); d.deed = Some(4); d.go(Screen::Landed)
    }));
    add("photo", 40, Box::new(|w| { w.resource_mut::<Flight>().0.crashed = None; w.resource_mut::<Desk>().go(Screen::Photo) }));
    shot::run(app, snaps);
}
