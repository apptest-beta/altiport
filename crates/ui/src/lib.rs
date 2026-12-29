//! Menus, loading page, map, messages and figures in flight. See docs/PLAN.md.
//! Everything looks like one thing: a folded aeronautical chart. [`act`] says what buttons do, [`screens`] what pages look like.
pub mod above;
pub mod act;
pub mod chart;
pub mod controls;
pub mod deeds;
pub mod guide;
pub mod hud;
mod input;
pub mod live;
pub mod radio;
mod screens;
mod section;
mod style;
pub mod replay;
mod tower;
mod computer;
pub mod signs;
pub mod sunlight;
pub mod values;
pub use act::{Act, Acts, Desk, Fold, Screen};
pub use chart::{Atlas, Track};
use bevy::{input::InputSystems, prelude::*};
use common::{Frame, Stage};

pub struct InterfacePlugin;
impl Plugin for InterfacePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((UiMaterialPlugin::<chart::ChartMaterial>::default(), UiMaterialPlugin::<section::SectionMaterial>::default()));
        app.init_resource::<Desk>().init_resource::<Acts>().init_resource::<chart::Atlas>().init_resource::<Track>().init_resource::<controls::Bindings>().init_resource::<input::Pointer>().init_resource::<screens::Planes>().init_resource::<style::Fonts>().init_resource::<deeds::Records>().init_resource::<deeds::Judge>().init_resource::<live::Live>().init_resource::<signs::Things>().init_resource::<common::Replay>()
            .init_resource::<common::radio::Radio>().init_resource::<common::radio::Cleared>().init_resource::<common::radio::Duty>().init_resource::<common::radio::Movements>().init_resource::<radio::Heard>().init_resource::<computer::Typing>().init_resource::<common::Computer>().add_message::<common::Tap>().add_message::<common::radio::Typed>().add_message::<bevy::input::keyboard::KeyboardInput>().add_message::<common::radio::Say>().add_message::<common::radio::Ask>()
            .add_observer(signs::forget).add_systems(Startup, (chart::begin, act::again, screens::load_planes, hud::spawn))
            .add_systems(OnEnter(Stage::Menu), act::enter_menu).add_systems(OnEnter(Stage::Loading), (act::enter_loading, live::renew)).add_systems(OnEnter(Stage::Flying), act::enter_flight)
            .add_systems(PreUpdate, input::keys.after(InputSystems))
            .add_systems(Update, (radio::open, input::mouse, act::act).chain().in_set(Frame::Input))
            .add_systems(Update, (
                (chart::arrive, live::arrive, deeds::judge.run_if(common::replay::flying), act::watch, chart::record.run_if(common::replay::flying), chart::follow, input::watch_controls, screens::build, ApplyDeferred).chain(),
                (screens::unfold, values::keep_words, input::sliders, style::paint, screens::back, screens::colour_day, screens::progress, screens::nearest, section::keep).chain(),
                (style::choose_camera, chart::draw, chart::pin, style::fit, hud::figures, (hud::stick, hud::lever), hud::label, hud::messages, hud::hint, guide::guide, (radio::hear, radio::page, tower::page, tower::tags, replay::page, computer::page).chain(), signs::names, signs::gates, (above::look, above::follow)).chain(),
            ).chain().in_set(Frame::Interface));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{input::Pointer, style::Press};
    use bevy::{asset::AssetPlugin, input::InputPlugin, state::app::StatesPlugin, time::TimeUpdateStrategy};
    use common::{*, Command};
    use std::time::Duration;

    #[derive(Resource, Default)] struct Heard(Vec<Command>);
    /// The interface without a picture: a tenth of a second per frame.
    fn app() -> App {
        let mut a = App::new();
        a.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin, AssetPlugin { file_path: sim::root().join("assets").to_string_lossy().into(), ..default() })).init_asset::<Image>().init_asset::<Font>().init_asset::<Shader>()
            .init_state::<Stage>().init_resource::<UiScale>().init_resource::<Flight>().init_resource::<Clock>().init_resource::<Paused>().init_resource::<Setup>().init_resource::<Loading>().init_resource::<Weather>().init_resource::<Settings>().init_resource::<Hover>().init_resource::<Mouse>().init_resource::<common::Eye>().init_resource::<Overlook>().init_resource::<Heard>()
            .add_message::<Do>().add_message::<Notice>().add_message::<Cue>().insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
            .add_plugins(InterfacePlugin).add_systems(Last, |mut d: MessageReader<Do>, mut h: ResMut<Heard>| for Do(c) in d.read() { h.0.push(*c) });
        // The player's own file must not decide how a test ends, nor be changed by one.
        a.insert_resource(controls::Bindings::at("no/such/file.json".into())); a.insert_resource(deeds::Records::at(std::env::temp_dir().join("altiport-test-records.json")));
        a.update(); a.update(); a
    }
    /// A click on an airfield leads to a view from above, where a stand is chosen and flown from.
    #[test] fn a_stand_is_picked_from_above() {
        let mut a = with_keys(); let (i, lyon) = act::airfield("LFLL").unwrap(); act(&mut a, Act::Visit(i)); assert_eq!(screen(&a), Screen::Field); let over = a.world().resource::<Overlook>().0.expect("the camera is told");
        assert!(geo::distance_bearing((over.lat, over.lon), (lyon.lat, lyon.lon)).0 < 3_000.0); let mut q = a.world_mut().query::<&above::Spot>(); assert!(q.iter(a.world()).count() >= lyon.stands.len() + 2);
        act(&mut a, Act::Stand(3)); assert!(matches!(&a.world().resource::<Setup>().start, Start::Stand { airport, stand: 3 } if airport == "LFLL")); assert_eq!(screen(&a), Screen::Field);
        press(&mut a, KeyCode::Escape); assert_eq!((screen(&a), a.world().resource::<Desk>().fold), (Screen::Menu, Some(Fold::Airfield))); a.update(); assert!(a.world().resource::<Overlook>().0.is_none());
        act(&mut a, Act::Visit(i)); act(&mut a, Act::Stand(3)); act(&mut a, Act::Fly); a.update(); assert_eq!(*a.world().resource::<State<Stage>>().get(), Stage::Loading); assert!(matches!(a.world().resource::<Setup>().start, Start::Stand { stand: 3, .. }));
    }
    fn press(a: &mut App, k: KeyCode) { let mut keys = a.world_mut().resource_mut::<ButtonInput<KeyCode>>(); keys.release_all(); keys.clear(); keys.press(k); a.world_mut().run_schedule(PreUpdateKeys); a.update(); a.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all() }
    #[derive(bevy::ecs::schedule::ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)] struct PreUpdateKeys;
    fn with_keys() -> App { let mut a = app(); a.add_systems(PreUpdateKeys, input::keys); a }
    fn fly(a: &mut App) { a.world_mut().resource_mut::<NextState<Stage>>().set(Stage::Flying); a.update(); a.update() }
    fn screen(a: &App) -> Screen { a.world().resource::<Desk>().screen }
    fn act(a: &mut App, x: Act) { a.world_mut().resource_mut::<Acts>().0.push(x); a.update(); a.update() }
    fn offers(a: &mut App, x: Act) -> bool { let w = a.world_mut(); w.query::<&Press>().iter(w).any(|p| p.act == x) }

    /// To the tower, a flight taken up and answered with keys alone, a pause, and home to the flight that was set up before.
    #[test] fn one_works_in_the_tower_and_comes_home() {
        use common::radio::{Ask, Choice, Duty, Movement, Movements, Radio, Wish}; #[derive(Resource, Default)] struct Said(Vec<&'static str>); let mut a = with_keys(); a.init_resource::<Said>().add_systems(Last, |mut m: MessageReader<Ask>, mut s: ResMut<Said>| s.0.extend(m.read().map(|a| a.0)));
        let (i, _) = act::airfield("LFLL").unwrap(); act(&mut a, Act::Airfield(i)); a.world_mut().resource_mut::<Setup>().aircraft = "a320".into(); assert!(offers(&mut a, Act::Control(i)) && offers(&mut a, Act::Fly)); let before = a.world().resource::<Setup>().clone();
        act(&mut a, Act::Control(i)); assert_eq!(*a.world().resource::<State<Stage>>().get(), Stage::Loading); fly(&mut a); assert_eq!(screen(&a), Screen::Tower); assert!(a.world().resource::<Duty>().on);
        let m = |id, stage, wish| Movement { id, call: format!("Swiss {id}"), spoken: String::new(), stage, wish, waited: 9.0, held: false, cleared: false, runway: "35L".into(), cross: String::new(), stand: String::new(), nm: 6.0, pos: default(), kt: 0.0, alt_ft: 0.0, trouble: None, blown: false, to: String::new(), ..Default::default() }; *a.world_mut().resource_mut::<Movements>() = Movements { field: Some(i), all: vec![m(3, "gate", Some(Wish::Push)), m(4, "final", Some(Wish::Land)), m(5, "gate", None)] };
        a.update(); assert!(offers(&mut a, Act::Pick(3)) && offers(&mut a, Act::Pick(4)) && !offers(&mut a, Act::Pick(5))); press(&mut a, KeyCode::Tab); a.update(); assert_eq!(a.world().resource::<Duty>().picked, Some(4));
        a.world_mut().resource_mut::<Radio>().tower = vec![Choice { id: "duty-land", words: "Cleared to land".into() }]; a.update(); assert!(offers(&mut a, Act::Ask("duty-land"))); press(&mut a, KeyCode::Digit1); a.update(); assert_eq!(a.world().resource::<Said>().0, ["duty-land"]);
        press(&mut a, KeyCode::KeyM); assert_eq!(screen(&a), Screen::Tower); press(&mut a, KeyCode::Escape); assert_eq!(screen(&a), Screen::Paused); act(&mut a, Act::Resume); assert_eq!(screen(&a), Screen::Tower);
        press(&mut a, KeyCode::Escape); act(&mut a, Act::ToMenu); a.update(); assert_eq!(screen(&a), Screen::Menu); assert!(!a.world().resource::<Duty>().on); assert_eq!(a.world().resource::<Setup>().aircraft, before.aircraft); act(&mut a, Act::Fly); fly(&mut a); assert_eq!(screen(&a), Screen::Flight);
    }
    #[test] fn one_click_flies() {
        let mut a = app(); assert!(offers(&mut a, Act::Fly)); act(&mut a, Act::Fly);
        assert_eq!(*a.world().resource::<State<Stage>>().get(), Stage::Loading); assert_eq!(screen(&a), Screen::Loading);
        // Whatever the map holds, the start is one it can offer.
        match &a.world().resource::<Setup>().start { Start::Air { .. } => assert!(world::airports().is_empty()), Start::Runway { airport, runway } => assert!(act::usable(act::airfield(airport).unwrap().1, false).contains(runway)), other => panic!("{other:?}") }
    }
    #[test] fn one_map_holds_every_region() {
        let mut a = app(); let nl = act::REGIONS.iter().position(|r| r.title == "Netherlands").unwrap(); act(&mut a, Act::Open(Fold::Airfield)); assert!((0..act::REGIONS.len()).all(|i| offers(&mut a, Act::Region(i))));
        for (i, r) in act::REGIONS.iter().enumerate() { let f = act::airfield(r.airfield).expect(r.airfield).1; assert_eq!(act::region_of(f.lat, f.lon), i); }
        act(&mut a, Act::Preset(4)); act(&mut a, Act::Region(nl)); let w = a.world(); assert_eq!((w.resource::<Desk>().airfield.as_str(), w.resource::<Weather>().name.as_str()), ("EHAM", "Gale from the sea"));
        act(&mut a, Act::Region(0)); assert_eq!((a.world().resource::<Desk>().airfield.as_str(), a.world().resource::<Weather>().name.as_str()), ("LFLJ", "Föhn wind"));
    }
    #[test] fn the_next_start_is_where_the_last_one_was() {
        let mut a = app(); let nl = act::REGIONS.iter().position(|r| r.title == "Netherlands").unwrap(); act(&mut a, Act::Region(nl)); act(&mut a, Act::Fly); let kept = a.world().resource::<Settings>().airfield.clone(); assert_eq!(kept, "EHAM");
        let mut b = app(); b.world_mut().resource_mut::<Settings>().airfield = kept; b.add_systems(PreUpdateKeys, act::again); b.world_mut().run_schedule(PreUpdateKeys); assert_eq!(b.world().resource::<Desk>().airfield, "EHAM");
    }
    #[test] fn every_leaf_opens_and_closes() {
        let mut a = app();
        for f in [Fold::Deeds, Fold::Airfield, Fold::Aircraft, Fold::Conditions, Fold::Settings, Fold::Controls, Fold::Credits, Fold::Faults] { act(&mut a, Act::Open(f)); assert_eq!(a.world().resource::<Desk>().fold, Some(f)); }
        act(&mut a, Act::Open(Fold::Faults)); assert_eq!(a.world().resource::<Desk>().fold, None);
    }
    #[test] fn choices_reach_the_flight() {
        let mut a = app();
        for x in [Act::Aircraft(1), Act::Paint(0), Act::Cold(true), Act::Month(12), Act::Preset(4), Act::Airborne, Act::Flag(values::Flag::Metric, true)] { act(&mut a, x) }
        let w = a.world(); let s = w.resource::<Setup>();
        assert_eq!((s.aircraft.as_str(), s.cold, w.resource::<Clock>().month, w.resource::<Settings>().metric), (sim::AIRCRAFT[1].id, true, 12, true));
        assert_eq!(w.resource::<Weather>().name, Weather::presets()[4].name); assert!(matches!(s.start, Start::Air { .. }));
    }
    #[test] fn a_slider_moves_what_it_names_and_the_page_stays() {
        let mut a = app(); act(&mut a, Act::Open(Fold::Settings)); let page = |a: &mut App| { let w = a.world_mut(); w.query_filtered::<Entity, With<screens::Page>>().iter(w).next() }; let before = page(&mut a);
        a.add_systems(Update, (|mut m: values::Model| values::Dial::Fov.set(&mut m, 71.2)).in_set(Frame::Input)); for _ in 0..3 { a.update() }
        assert_eq!(a.world().resource::<Settings>().fov, 71.0); assert_eq!(page(&mut a), before);
    }
    #[test] fn pausing_and_the_map() {
        let mut a = with_keys(); fly(&mut a); assert_eq!(screen(&a), Screen::Flight);
        press(&mut a, KeyCode::KeyM); assert_eq!(screen(&a), Screen::Map); press(&mut a, KeyCode::Escape); assert_eq!(screen(&a), Screen::Flight);
        press(&mut a, KeyCode::Escape); assert_eq!(screen(&a), Screen::Paused); assert!(a.world().resource::<Paused>().0);
        press(&mut a, KeyCode::Escape); assert_eq!(screen(&a), Screen::Flight); assert!(!a.world().resource::<Paused>().0);
        press(&mut a, KeyCode::F10); assert_eq!(screen(&a), Screen::Photo); press(&mut a, KeyCode::F10); assert_eq!(screen(&a), Screen::Flight);
    }
    /// Every aircraft has its line in a list that scrolls: a fifth one once lay below the edge of the page, out of reach.
    #[test] fn every_aircraft_can_be_reached_and_chosen() {
        let mut a = app(); act(&mut a, Act::Open(Fold::Aircraft)); a.update();
        let w = a.world_mut(); let rows: Vec<(Entity, usize)> = w.query::<(Entity, &Press)>().iter(w).filter_map(|(e, p)| if let Act::Aircraft(i) = p.act { Some((e, i)) } else { None }).collect();
        assert_eq!(rows.len(), sim::AIRCRAFT.len());
        for (e, _) in rows { let list = w.get::<ChildOf>(e).unwrap().parent(); assert!(w.get::<style::Scrolls>(list).is_some()) }
        let big = sim::AIRCRAFT.iter().position(|m| m.id == "a320").unwrap(); act(&mut a, Act::Aircraft(big)); let s = a.world().resource::<Setup>();
        assert_eq!(s.aircraft, "a320"); assert!(matches!(&s.start, Start::Runway { airport, .. } | Start::Stand { airport, .. } if world::airports().iter().any(|a| &a.icao == airport && a.major())), "an airliner starts where it can leave from: {:?}", s.start);
    }
    /// Out of the pause into the replay, by keys and buttons, and back to the same page with the flight still standing.
    #[test] fn a_flight_is_watched_again() {
        let mut a = with_keys(); fly(&mut a); { let mut r = a.world_mut().resource_mut::<Replay>(); (r.from, r.end) = (20.0, 100.0) } press(&mut a, KeyCode::Escape); assert!(offers(&mut a, Act::Replay)); act(&mut a, Act::Replay);
        { let r = a.world().resource::<Replay>(); assert_eq!((screen(&a), r.on, r.playing, r.at), (Screen::Replay, true, true, 70.0)); } assert!(offers(&mut a, Act::Look(7)) && a.world().resource::<Paused>().0);
        press(&mut a, KeyCode::Space); assert!(!a.world().resource::<Replay>().playing); press(&mut a, KeyCode::ArrowLeft); assert_eq!(a.world().resource::<Replay>().at, 65.0); act(&mut a, Act::Rate(0.25)); act(&mut a, Act::Look(8)); { let r = a.world().resource::<Replay>(); assert_eq!((r.rate, r.want), (0.25, Some(8))); }
        a.add_systems(Update, (|mut m: values::Model, mut done: Local<bool>| if !*done { *done = true; values::Dial::Moment.set(&mut m, 0.5) }).in_set(Frame::Input)); a.update(); assert_eq!(a.world().resource::<Replay>().at, 60.0);
        press(&mut a, KeyCode::Escape); assert_eq!((screen(&a), a.world().resource::<Replay>().on, a.world().resource::<Paused>().0), (Screen::Paused, false, true)); assert!(!offers(&mut a, Act::Look(7))); press(&mut a, KeyCode::Escape); assert_eq!(screen(&a), Screen::Flight); assert!(!a.world().resource::<Paused>().0);
    }
    #[test] fn pages_keep_keys_from_the_aircraft() {
        let mut a = with_keys(); fly(&mut a); press(&mut a, KeyCode::Escape);
        let w = a.world_mut(); w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyG); w.run_schedule(PreUpdateKeys); assert!(!w.resource::<ButtonInput<KeyCode>>().pressed(KeyCode::KeyG));
    }
    #[test] fn a_crash_ends_the_flight_and_reset_starts_it_again() {
        let mut a = app(); fly(&mut a); a.world_mut().resource_mut::<Flight>().0.crashed = Some("The wing broke.".into());
        for _ in 0..20 { a.update() } assert_eq!(screen(&a), Screen::Flight); for _ in 0..15 { a.update() } assert_eq!(screen(&a), Screen::Over);
        a.world_mut().resource_mut::<Flight>().0.crashed = None; act(&mut a, Act::Restart); assert_eq!(screen(&a), Screen::Flight); assert!(matches!(a.world().resource::<Heard>().0[..], [Command::Reset]));
    }
    #[test] fn a_challenge_ends_with_its_score_and_leaves_the_setup_alone() {
        let mut a = app(); a.world_mut().resource_mut::<Setup>().aircraft = "dhc6".into(); act(&mut a, Act::Deed(0));
        assert_eq!((a.world().resource::<State<Stage>>().get(), a.world().resource::<Setup>().aircraft.as_str(), a.world().resource::<Clock>().month), (&Stage::Loading, "c172p", 6)); fly(&mut a);
        let r = &act::airfield("LFKA").unwrap().1.runways[0]; let mut set = |a: &mut App, ground: bool, kt: f64| { let mut f = a.world_mut().resource_mut::<Flight>(); (f.lat, f.lon) = r.at(r.aim_m(0), 0.0); f.heading = r.heading(0); f.on_ground = ground; f.gs_kt = kt; f.agl_ft = if ground { 0.0 } else { 90.0 }; f.vs_fpm = -90.0; a.update() };
        set(&mut a, false, 60.0); set(&mut a, true, 60.0); assert_eq!(screen(&a), Screen::Flight); set(&mut a, true, 10.0); a.update();
        assert_eq!(screen(&a), Screen::Landed); assert!(a.world().resource::<Paused>().0 && a.world().resource::<deeds::Judge>().last.as_ref().unwrap().score() > 950);
        act(&mut a, Act::Resume); assert_eq!(screen(&a), Screen::Flight); assert!(!a.world().resource::<Paused>().0);
        // Whoever flies on is not judged again.
        set(&mut a, false, 60.0); set(&mut a, true, 60.0); set(&mut a, true, 10.0); a.update(); assert_eq!(screen(&a), Screen::Flight);
        act(&mut a, Act::ToMenu); assert_eq!((a.world().resource::<Setup>().aircraft.as_str(), a.world().resource::<Desk>().fold), ("dhc6", Some(Fold::Deeds)));
    }
    #[test] fn a_new_flight_forgets_the_last_one() {
        let mut a = app(); fly(&mut a); { let mut f = a.world_mut().resource_mut::<Flight>(); f.on_ground = false; f.agl_ft = 500.0; } a.update();
        act(&mut a, Act::ToMenu); { let mut f = a.world_mut().resource_mut::<Flight>(); f.on_ground = true; f.agl_ft = 0.0; f.gs_kt = 0.0; } fly(&mut a); a.update(); assert!(a.world().resource::<deeds::Judge>().last.is_none());
    }
    #[test] fn a_score_page_waits_for_the_hands() {
        let mut a = with_keys(); fly(&mut a); let mut paused = Paused(false); a.world_mut().resource_mut::<Desk>().halt(&mut paused, Screen::Landed); a.world_mut().resource_mut::<Paused>().0 = true;
        press(&mut a, KeyCode::Enter); assert_eq!(screen(&a), Screen::Landed); std::thread::sleep(std::time::Duration::from_millis(750)); press(&mut a, KeyCode::Enter); assert_eq!(screen(&a), Screen::Flight);
    }
    /// J opens the radio, a click on a line asks for it, and with the page closed whoever speaks is written there for a while.
    #[test] fn the_radio_opens_asks_and_leaves_subtitles() {
        use common::radio::{Ask, Choice, Radio, Say, Side, Voice}; #[derive(Resource, Default)] struct Asked(Vec<&'static str>); let mut a = with_keys(); a.add_systems(PreUpdateKeys, crate::radio::open); a.init_resource::<Asked>().add_systems(Last, |mut m: MessageReader<Ask>, mut l: ResMut<Asked>| for q in m.read() { l.0.push(q.0) }); fly(&mut a);
        let pages = |a: &mut App| { let w = a.world_mut(); w.query::<&crate::radio::RadioPage>().iter(w).count() }; assert_eq!(pages(&mut a), 0); { let mut r = a.world_mut().resource_mut::<Radio>(); r.station = "Lyon Ground".into(); r.tower = vec![Choice { id: "taxi", words: "Request taxi".into() }] }
        press(&mut a, KeyCode::KeyJ); a.update(); assert!(a.world().resource::<Radio>().open); assert_eq!(pages(&mut a), 1); assert!(offers(&mut a, Act::Ask("taxi")) && offers(&mut a, Act::Side(Side::Crew))); act(&mut a, Act::Ask("taxi")); assert_eq!(a.world().resource::<Asked>().0, ["taxi"]);
        press(&mut a, KeyCode::Comma); a.update(); assert_eq!(a.world().resource::<Radio>().side, Side::Crew); assert!(!offers(&mut a, Act::Ask("taxi"))); press(&mut a, KeyCode::KeyJ); a.update(); assert!(!offers(&mut a, Act::Side(Side::Crew)), "closed");
        let say = |a: &mut App| { a.world_mut().write_message(Say { voice: Voice::Tower, station: "Lyon Tower".into(), text: "Wind calm".into(), spoken: "wind calm".into() }); a.update(); a.update() }; let written = |a: &mut App| { let w = a.world_mut(); w.query::<&Text>().iter(w).filter(|t| t.0 == "Wind calm").count() }; say(&mut a); assert_eq!((pages(&mut a), written(&mut a)), (1, 1)); { let w = a.world_mut(); assert_eq!(w.query_filtered::<(), (With<crate::radio::RadioPage>, With<crate::style::Solid>)>().iter(w).count(), 0, "the mouse goes through what is only written") } for _ in 0..90 { a.update() } assert_eq!((pages(&mut a), written(&mut a)), (1, 0), "it goes away by itself, and only how to answer stays");
        say(&mut a); press(&mut a, KeyCode::KeyJ); a.world_mut().insert_resource(Bare); a.update(); a.update(); assert_eq!(pages(&mut a), 0, "nothing is written over a film"); assert!(!a.world().resource::<Radio>().open); a.world_mut().remove_resource::<Bare>();
        press(&mut a, KeyCode::KeyJ); a.update(); assert_eq!(pages(&mut a), 1); press(&mut a, KeyCode::F10); a.update(); assert_eq!(pages(&mut a), 0, "nor over a photograph");
    }
    fn stroke(a: &mut App, k: KeyCode, text: &str) {
        use bevy::input::{ButtonState, keyboard::{Key, KeyboardInput}}; a.world_mut().write_message(KeyboardInput { key_code: k, logical_key: Key::Character(text.into()), state: ButtonState::Pressed, text: Some(text.into()), repeat: false, window: Entity::PLACEHOLDER }); a.update(); a.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all(); a.update();
    }
    /// D opens the flight computer; what is typed goes into it and not to the aircraft, and Escape closes it without pausing.
    #[test] fn the_flight_computer_takes_what_is_typed() {
        use common::{Computer, Tap}; #[derive(Resource, Default)] struct Taps(Vec<String>); let mut a = with_keys(); a.init_resource::<Taps>().add_systems(Last, |mut m: MessageReader<Tap>, mut l: ResMut<Taps>| for t in m.read() { l.0.push(t.0.clone()) }); fly(&mut a);
        let pages = |a: &mut App| { let w = a.world_mut(); w.query::<&computer::ComputerPage>().iter(w).count() }; stroke(&mut a, KeyCode::KeyD, "d"); assert_eq!(pages(&mut a), 0, "a small aircraft has none");
        a.world_mut().resource_mut::<Computer>().have = true; stroke(&mut a, KeyCode::KeyD, "d"); assert_eq!(pages(&mut a), 1); assert!(a.world().resource::<Taps>().0.is_empty(), "the key that opens it is not written");
        for (k, t) in [(KeyCode::KeyL, "l"), (KeyCode::Slash, "/"), (KeyCode::Digit4, "4"), (KeyCode::Backspace, "\u{8}")] { stroke(&mut a, k, t) } assert_eq!(a.world().resource::<Taps>().0, ["L", "SLASH", "4", "CLR"]); act(&mut a, Act::Tap("init".into())); assert_eq!(a.world().resource::<Taps>().0.last().unwrap(), "init");
        stroke(&mut a, KeyCode::Escape, "\u{1b}"); assert_eq!((pages(&mut a), screen(&a)), (0, Screen::Flight)); a.world_mut().resource_mut::<Computer>().away = true; stroke(&mut a, KeyCode::KeyD, "d"); assert_eq!(pages(&mut a), 0, "D steers the free camera");
    }
    /// Enter starts a line on the open radio, and Enter again says it.
    #[test] fn a_pilot_can_type_to_the_controllers() {
        use common::radio::{Choice, Radio, Typed}; #[derive(Resource, Default)] struct Lines(Vec<String>); let mut a = with_keys(); a.init_resource::<Lines>().add_systems(Last, |mut m: MessageReader<Typed>, mut l: ResMut<Lines>| for t in m.read() { l.0.push(t.0.clone()) }); fly(&mut a);
        { let mut r = a.world_mut().resource_mut::<Radio>(); r.station = "Lyon Ground".into(); r.open = true; r.tower = vec![Choice { id: "taxi", words: "Request taxi".into() }] } a.update(); assert!(offers(&mut a, Act::Type));
        stroke(&mut a, KeyCode::Enter, "\r"); for t in ["r", "e", "a", "d", "x"] { stroke(&mut a, KeyCode::KeyG, t) } stroke(&mut a, KeyCode::Backspace, "\u{8}"); stroke(&mut a, KeyCode::KeyY, "y"); assert!(a.world().resource::<Lines>().0.is_empty()); stroke(&mut a, KeyCode::Enter, "\r"); assert_eq!(a.world().resource::<Lines>().0, ["ready"]); assert!(!a.world().resource::<computer::Typing>().on);
        stroke(&mut a, KeyCode::Enter, "\r"); stroke(&mut a, KeyCode::KeyA, "a"); stroke(&mut a, KeyCode::Escape, "\u{1b}"); assert_eq!(a.world().resource::<Lines>().0.len(), 1); assert_eq!(screen(&a), Screen::Flight);
    }
    #[test] fn messages_come_and_go() {
        let mut a = app(); fly(&mut a); let count = |a: &mut App| { let w = a.world_mut(); w.query::<&hud::Message>().iter(w).count() };
        for t in ["one", "two", "two"] { a.world_mut().write_message(Notice(t.into())); a.update() } a.update(); assert_eq!(count(&mut a), 2);
        for _ in 0..40 { a.update() } assert_eq!(count(&mut a), 0);
    }
    #[test] fn a_map_place_survives_the_way_there_and_back() {
        let v = chart::View { lat: 45.6, lon: 6.5, scale: 60.0 }; let (lat, lon) = v.place(Vec2::new(120.0, -75.0)); assert!((v.at(lat, lon) - Vec2::new(120.0, -75.0)).length() < 0.01);
        let d = geo::distance_bearing((45.6, 6.5), (lat, lon)).0; assert!((d / 60.0 - 141.5).abs() < 1.5, "{d}");
    }
    #[test] fn nothing_is_pressed_at_first() { let a = app(); assert!(a.world().resource::<Pointer>().focus.is_none()); }
}
