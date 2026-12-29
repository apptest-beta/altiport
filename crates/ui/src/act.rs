//! What every button does, and where the player is in the interface.
use crate::{chart::{Track, View}, controls::Bindings, deeds::{self, DEEDS}, live::{self, Live}, values::{Aid, Flag, Part}};
use bevy::{app::AppExit, prelude::*};
use common::{Replay, radio::Duty, Command, Clock, Cue, Do, Flight, Land, MouseFlies, Paused, Quality, Settings, Setup, Stage, Start, Weather, geo, sim, world};

#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Screen { Menu, Loading, Flight, Paused, Map, Over, Landed, Photo, /// At work in a control tower.
    Tower, /// The flight is watched again.
    Replay, /// An airfield from above, to choose a place on it.
    Field }
/// What the second leaf of the chart shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Fold { Deeds, Airfield, Aircraft, Conditions, Settings, Controls, Credits, /// What may break on board.
    Faults }

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Open(Fold), Shut, Fly, Quit,
    Airfield(usize), Runway(String), Parking, NextStand(i32), Final(String), Airborne,
    Aircraft(usize), Paint(usize), Cold(bool), Preset(usize), Month(u32),
    Flag(Flag, bool), Quality(Part, Quality), Picture(Quality), Aid(Aid), Mouse(MouseFlies), UsualSettings,
    Learn { axis: bool, id: String }, GiveUp, Usual(String), Invert { device: String, control: String },
    Resume, Restart, ToMenu, Photo,
    /// How often others, or one's own aircraft, get into trouble; and one fault now, or none any more.
    Often(bool, u8), Break(sim::Fault), Mend,
    Zoom(bool), Follow,
    /// One of [`DEEDS`].
    Deed(usize), Live, Now,
    /// Goes to another country, which starts the program again.
    /// Turns the chart to a part of the map and picks its main airfield.
    Region(usize),
    /// Goes to look at an airfield from above, starts parked on one of its stands, and goes back to the map.
    Visit(usize), Stand(usize), Leave,
    /// Turns the radio page to a side, and asks for one of its choices.
    Side(common::radio::Side), Ask(&'static str), /// Begins to write something for the radio; opens or closes the flight computer, and one of its keys.
    Type, Computer, Tap(String),
    /// Goes to work in the tower of this airport, and takes up a flight's strip.
    Control(usize), Pick(u32),
    /// Watches the flight again, and goes back to it; stops and goes on; the speed, the camera by its place in the list, and a video of so many seconds.
    Replay, EndReplay, Play, Rate(f64), Look(usize), Film(f64),
}

/// Where the player is.
#[derive(Resource)]
pub struct Desk {
    pub screen: Screen, pub fold: Option<Fold>,
    /// How far the second leaf is open, 0 to 1.
    pub unfolded: f32,
    /// The page has to be drawn again.
    pub stale: bool,
    /// The airfield the player last looked at; it stays chosen while a start in the air is set up.
    pub airfield: String,
    /// Where the map of the airfield page and the map in flight are.
    pub field: View, pub knee: View, pub following: bool,
    /// How the airfield is looked at from above.
    pub above: Option<common::Above>,
    /// The leaf that is on screen now, and how far its list was scrolled.
    pub drawn: Option<Fold>, pub scrolled: f32,
    /// The flight was already standing still when the menu came up.
    was_paused: bool,
    /// Where the replay was opened from, and whether the flight stood still there.
    behind: Option<(Screen, bool)>,
    /// Seconds since the crash.
    pub since_crash: f32,
    /// Which of [`DEEDS`] is being flown, and what was set up before it.
    pub deed: Option<usize>, before: Option<(Setup, Weather, common::sim::Clock)>,
    /// The player is the controller.
    pub duty: bool,
    /// When the flight was last stopped for a page.
    halted: Option<std::time::Instant>,
}
/// The parts of the map with airfields to start from.
pub struct Region { pub title: &'static str, pub airfield: &'static str, pub view: View }
const fn region(title: &'static str, airfield: &'static str, lat: f64, lon: f64, scale: f64) -> Region { Region { title, airfield, view: View { lat, lon, scale } } }
pub const REGIONS: [Region; 17] = [region("Alps", "LFLJ", 45.68, 6.47, 150.0), region("Netherlands", "EHAM", 52.3, 4.9, 150.0), region("Switzerland", "LSZH", 46.9, 8.1, 420.0), region("Riviera", "LFMN", 43.55, 7.0, 300.0), region("Corsica", "LFKJ", 42.15, 9.05, 640.0), region("Balearics", "LEPA", 39.4, 2.75, 420.0), region("Paris", "LFPG", 48.95, 2.4, 300.0), region("Brittany", "LFEA", 47.9, -4.0, 900.0), region("Germany", "EDDF", 50.6, 9.9, 1400.0), region("Austria", "LOWW", 47.6, 14.0, 900.0),
    region("Italy", "LIRF", 42.3, 12.2, 1700.0), region("Belgium", "EBBR", 50.75, 4.3, 420.0), region("Britain and Ireland", "EGLL", 53.6, -4.0, 1700.0), region("Nordic countries", "ESSA", 62.0, 14.0, 2200.0), region("Spain and Portugal", "LEMD", 39.6, -4.6, 1700.0), region("Eastern Europe", "EPWA", 49.0, 20.5, 2200.0), region("Greece and Malta", "LGAV", 37.8, 22.0, 1900.0)];
fn nearest(lat: f64, lon: f64) -> &'static str {
    let squint = lat.to_radians().cos(); let d = |a: &world::Airport| (a.lat - lat).powi(2) + ((a.lon - lon) * squint).powi(2); world::airports().iter().min_by(|a, b| d(a).total_cmp(&d(b))).map_or("LF", |a| a.icao.as_str())
}
/// The two letters with which the airfields of a country begin.
pub fn land_of(lat: f64, lon: f64) -> &'static str { nearest(lat, lon).get(..2).unwrap_or("LF") }
/// The part of the map a place belongs to: that of the nearest airfield, by the country in its code. France and the Balearics have several, of which the nearest counts.
pub fn region_of(lat: f64, lon: f64) -> usize {
    let icao = nearest(lat, lon);
    let of: &[&str] = match (&icao[..2], icao) {
        ("EH", _) => &["Netherlands"], ("LS", _) => &["Switzerland"], ("ED", _) => &["Germany"], ("LO", _) => &["Austria"], ("LI", _) => &["Italy"], ("EB", _) => &["Belgium"], ("EG" | "EI", _) => &["Britain and Ireland"], ("EK" | "ES" | "EN" | "EF" | "BI", _) => &["Nordic countries"],
        (_, "LEPA" | "LESB" | "LEMH" | "LEIB") => &["Balearics"], ("LE" | "LP" | "GC", _) => &["Spain and Portugal"], ("LG" | "LC" | "LM", _) => &["Greece and Malta"], ("LF", _) => &["Alps", "Riviera", "Corsica", "Paris", "Brittany"], _ => &["Eastern Europe"] };
    let away = |r: &Region| geo::distance_bearing((r.view.lat, r.view.lon), (lat, lon)).0; (0..REGIONS.len()).filter(|&i| of.contains(&REGIONS[i].title)).min_by(|&a, &b| away(&REGIONS[a]).total_cmp(&away(&REGIONS[b]))).unwrap_or(0)
}
impl Default for Desk {
    fn default() -> Self {
        Self { screen: Screen::Menu, fold: None, unfolded: 0.0, stale: true, airfield: REGIONS[0].airfield.into(), field: REGIONS[0].view, knee: View { lat: 45.7, lon: 6.5, scale: 60.0 }, following: true, above: None, drawn: None, scrolled: 0.0, was_paused: false, behind: None, since_crash: 0.0, halted: None, duty: false, deed: None, before: None }
    }
}
impl Desk {
    pub fn go(&mut self, screen: Screen) { self.screen = if self.duty && matches!(screen, Screen::Flight | Screen::Map | Screen::Over | Screen::Landed) { Screen::Tower } else { screen }; self.fold = None; self.unfolded = 0.0; self.stale = true }
    /// Pages that take all keys.
    pub fn takes_keys(&self) -> bool { matches!(self.screen, Screen::Menu | Screen::Paused | Screen::Over | Screen::Landed | Screen::Field) }
    /// Stops the flight for a page about it.
    pub fn halt(&mut self, paused: &mut Paused, page: Screen) { self.was_paused = false; paused.0 = true; self.halted = Some(std::time::Instant::now()); self.go(page) }
    /// The page came up by itself under hands that were still flying. It listens once they have let go for a moment; a key held down keeps repeating.
    pub fn sudden(&mut self, busy: bool) -> bool {
        if self.screen != Screen::Landed { return false } let Some(t) = &mut self.halted else { return false };
        if t.elapsed().as_secs_f32() > 0.7 { self.halted = None; return false } if busy { *t = std::time::Instant::now() } true
    }
}

/// Buttons pressed since the last frame, in order.
#[derive(Resource, Default)] pub struct Acts(pub Vec<Act>);

pub fn airfield(icao: &str) -> Option<(usize, &'static world::Airport)> { world::airports().iter().enumerate().find(|(_, a)| a.icao == icao) }
/// Runway names one may take off from, or land on: an altiport is flown one way.
pub fn usable(a: &world::Airport, landing: bool) -> Vec<String> {
    a.runways.iter().flat_map(|r| [&r.names.0, &r.names.1].into_iter().enumerate().filter(move |(i, _)| r.land_only.is_none_or(|l| (*i == l as usize) == landing)).map(|(_, n)| n.clone())).collect()
}
/// Where a flight set up like this begins, and which way it points.
pub fn start_place(setup: &Setup) -> (f64, f64, f64) {
    let field = |id: &str| airfield(id).map(|(_, a)| a);
    let fallback = |id: &str| field(id).map_or((45.47, 6.60, 40.0), |a| (a.lat, a.lon, 0.0));
    match &setup.start {
        Start::Runway { airport, runway } => field(airport).and_then(|a| world::runway_start(a, runway)).unwrap_or(fallback(airport)),
        Start::Stand { airport, stand } => field(airport).and_then(|a| a.places().get(*stand).map(|s| (s.lat, s.lon, s.heading))).unwrap_or(fallback(airport)),
        Start::Final { airport, runway, nm } => field(airport).and_then(|a| world::runway_start(a, runway)).map_or(fallback(airport), |(lat, lon, h)| { let p = geo::offset(lat, lon, h + 180.0, nm * 1852.0); (p.0, p.1, h) }),
        Start::Air { lat, lon, heading, .. } => (*lat, *lon, *heading),
    }
}
/// A start in the air at a place, looking at the chosen airfield.
pub fn airborne(setup: &Setup, lat: f64, lon: f64, near: Option<&world::Airport>) -> Start {
    let (alt_ft, heading) = match setup.start { Start::Air { alt_ft, heading, .. } => (alt_ft, heading), _ => (9_000.0, 180.0) };
    let heading = near.map_or(heading, |a| geo::distance_bearing((lat, lon), (a.lat, a.lon)).1);
    Start::Air { lat, lon, alt_ft, heading, kt: sim::aircraft(&setup.aircraft).cruise_kt as f64 * 0.85 }
}
/// Changes a start that the map cannot offer into the nearest thing it can, so that the big button always works.
pub fn mend(setup: &mut Setup, desk: &mut Desk) {
    let (id, fine) = match &setup.start {
        Start::Runway { airport, runway } => (airport, airfield(airport).is_some_and(|(_, a)| usable(a, false).contains(runway))),
        Start::Final { airport, runway, .. } => (airport, airfield(airport).is_some_and(|(_, a)| usable(a, true).contains(runway))),
        Start::Stand { airport, stand } => (airport, airfield(airport).is_some_and(|(_, a)| *stand < a.places().len())),
        Start::Air { .. } => return,
    };
    if fine { desk.airfield = id.clone(); return }
    match airfield(id).or(airfield(&desk.airfield)).map(|(_, a)| a).or(world::airports().first()) {
        Some(a) => { desk.airfield = a.icao.clone(); setup.start = on_field(a) }
        // The valley north of Courchevel, looking at it.
        None => setup.start = Start::Air { lat: 45.47, lon: 6.60, alt_ft: 8_500.0, heading: 160.0, kt: 95.0 },
    }
}
/// Starts where the last flight began.
pub fn again(settings: Res<Settings>, mut desk: ResMut<Desk>, mut setup: ResMut<Setup>) {
    if let Some((_, a)) = airfield(&settings.airfield) && matches!(setup.start, Start::Runway { .. }) { desk.airfield = a.icao.clone(); desk.field = REGIONS[region_of(a.lat, a.lon)].view; setup.start = on_field(a) }
}
/// The usual start at an airfield: on the runway if it has one.
fn on_field(a: &world::Airport) -> Start {
    match usable(a, false).into_iter().next() { Some(runway) => Start::Runway { airport: a.icao.clone(), runway }, None if !a.stands.is_empty() => Start::Stand { airport: a.icao.clone(), stand: 0 }, None => Start::Air { lat: a.lat, lon: a.lon, alt_ft: a.elevation_m / 0.3048 + 3000.0, heading: 0.0, kt: 100.0 } }
}

/// Carries out everything pressed since the last frame.
pub fn act(world: &mut World) {
    let acts = std::mem::take(&mut world.resource_mut::<Acts>().0);
    let place = |world: &World| { let p = start_place(world.resource::<Setup>()); (p.0, p.1) }; let before = place(world);
    for a in acts { one(world, a) }
    // The same choice of weather means something else by the sea than in the mountains.
    let after = place(world); let (old, new) = (Weather::presets_at(before.0, before.1), Weather::presets_at(after.0, after.1));
    if old != new && let Some(i) = old.iter().position(|w| w == world.resource::<Weather>()) { *world.resource_mut::<Weather>() = new[i].clone() }
}
fn one(world: &mut World, act: Act) {
    let cue = match &act { Act::Open(_) => Cue::Open, Act::Shut | Act::Resume | Act::EndReplay => Cue::Close, _ => Cue::Click };
    world.write_message(cue);
    world.resource_mut::<Desk>().stale = true;
    let near = airfield(&world.resource::<Desk>().airfield).map(|(_, a)| a);
    match act {
        Act::Open(f) => {
            let mut d = world.resource_mut::<Desk>();
            if d.fold == Some(f) { d.fold = None; d.unfolded = 0.0 } else { if d.fold.is_none() { d.unfolded = 0.0 } d.fold = Some(f) }
            if matches!(f, Fold::Controls | Fold::Settings) { world.resource_mut::<Bindings>().read() }
        }
        Act::Shut => { let mut d = world.resource_mut::<Desk>(); d.fold = None; d.unfolded = 0.0 }
        Act::Control(i) => if let Some(a) = world::airports().get(i).filter(|a| a.cab.is_some()) {
            // An aircraft has to be somewhere: a small one stands parked, out of everybody's way.
            let before = (world.resource::<Setup>().clone(), world.resource::<Weather>().clone(), world.resource::<Clock>().0); { let mut s = world.resource_mut::<Setup>(); s.aircraft = "c172p".into(); s.livery = None; s.cold = true; s.start = Start::Stand { airport: a.icao.clone(), stand: 0 } }
            *world.get_resource_or_init::<Duty>() = Duty { on: true, ..default() }; let mut d = world.resource_mut::<Desk>(); d.before = Some(before); d.deed = None; d.duty = true; world.resource_mut::<NextState<Stage>>().set(Stage::Loading)
        },
        Act::Pick(id) => world.get_resource_or_init::<Duty>().picked = Some(id),
        Act::Replay => { let paused = std::mem::replace(&mut world.resource_mut::<Paused>().0, true); { let mut d = world.resource_mut::<Desk>(); d.behind = Some((d.screen, paused)); d.go(Screen::Replay) } world.resource_mut::<Replay>().open() }
        Act::EndReplay => { world.resource_mut::<Replay>().close(); let (screen, paused) = world.resource_mut::<Desk>().behind.take().unwrap_or((Screen::Paused, true)); world.resource_mut::<Paused>().0 = paused; world.resource_mut::<Desk>().go(screen) }
        Act::Play => { let mut r = world.resource_mut::<Replay>(); if r.at >= r.end - 1e-3 && !r.playing { r.rewind() } else { r.playing = !r.playing } }
        Act::Rate(v) => world.resource_mut::<Replay>().rate = v,
        Act::Look(i) => world.resource_mut::<Replay>().want = Some(i),
        Act::Film(s) => { let mut r = world.resource_mut::<Replay>(); if !r.saving { r.save = Some(s) } }
        Act::Fly => world.resource_scope(|world, mut desk: Mut<Desk>| { desk.duty = false; desk.deed = None; desk.before = None; mend(&mut world.resource_mut::<Setup>(), &mut desk); world.resource_mut::<Settings>().airfield = desk.airfield.clone(); world.resource_mut::<NextState<Stage>>().set(Stage::Loading) }),
        Act::Quit => { world.write_message(AppExit::Success); }
        Act::Region(i) => if let Some(r) = REGIONS.get(i) { world.resource_mut::<Desk>().field = r.view; if near.is_none_or(|a| region_of(a.lat, a.lon) != i) && let Some((k, _)) = airfield(r.airfield) { one(world, Act::Airfield(k)) } },
        Act::Airfield(i) => if let Some(a) = world::airports().get(i) {
            world.resource_mut::<Desk>().airfield = a.icao.clone();
            let mut s = world.resource_mut::<Setup>();
            // The kind of start stays, as far as the new place allows it.
            s.start = match s.start.clone() {
                Start::Stand { .. } if !a.stands.is_empty() => Start::Stand { airport: a.icao.clone(), stand: 0 },
                Start::Final { nm, .. } if let Some(runway) = usable(a, true).into_iter().next() => Start::Final { airport: a.icao.clone(), runway, nm },
                _ => on_field(a),
            };
        },
        Act::Visit(i) => { one(world, Act::Airfield(i)); if let Some(a) = world::airports().get(i) { let mut d = world.resource_mut::<Desk>(); d.above = Some(crate::above::whole(a)); d.go(Screen::Field) } }
        Act::Leave => { let mut d = world.resource_mut::<Desk>(); d.go(Screen::Menu); d.fold = Some(Fold::Airfield); d.unfolded = 1.0 }
        Act::Stand(stand) => if let Some(a) = near { world.resource_mut::<Setup>().start = Start::Stand { airport: a.icao.clone(), stand } },
        Act::Runway(runway) => if let Some(a) = near { world.resource_mut::<Setup>().start = Start::Runway { airport: a.icao.clone(), runway } },
        Act::Parking => if let Some(a) = near { world.resource_mut::<Setup>().start = Start::Stand { airport: a.icao.clone(), stand: 0 } },
        Act::NextStand(by) => if let Some(a) = near && let Start::Stand { stand, .. } = &mut world.resource_mut::<Setup>().start { *stand = (*stand as i32 + by).rem_euclid(a.places().len().max(1) as i32) as usize },
        Act::Final(runway) => if let Some(a) = near { let mut s = world.resource_mut::<Setup>(); let nm = if let Start::Final { nm, .. } = s.start { nm } else { 3.0 }; s.start = Start::Final { airport: a.icao.clone(), runway, nm } },
        Act::Airborne => { let mut s = world.resource_mut::<Setup>(); if !matches!(s.start, Start::Air { .. }) { let at = near.map_or((45.47, 6.60), |a| geo::offset(a.lat, a.lon, 340.0, 9_000.0)); s.start = airborne(&s, at.0, at.1, near) } }
        Act::Aircraft(i) => if let Some(m) = sim::AIRCRAFT.get(i) { let mut s = world.resource_mut::<Setup>(); if s.aircraft != m.id { s.aircraft = m.id.into(); s.livery = None }
            // A runway too short for it to leave from is swapped for the big airport's.
            if !matches!(s.start, Start::Air { .. }) && near.is_some_and(|a| a.runways.iter().all(|r| r.length_m() < m.takeoff_m as f64)) && let Some(big) = near.and_then(|n| world::airports().iter().filter(|a| a.major()).min_by(|a, b| { let d = |a: &world::Airport| geo::distance_bearing((n.lat, n.lon), (a.lat, a.lon)).0; d(a).total_cmp(&d(b)) })) { s.start = on_field(big); world.resource_mut::<Desk>().airfield = big.icao.clone() } },
        Act::Paint(i) => { let mut s = world.resource_mut::<Setup>(); s.livery = sim::aircraft(&s.aircraft).paints.get(i).map(|p| p.0.into()) }
        Act::Cold(c) => world.resource_mut::<Setup>().cold = c,
        Act::Preset(i) => if let Some(w) = { let p = start_place(world.resource::<Setup>()); Weather::presets_at(p.0, p.1) }.into_iter().nth(i) { world.resource_mut::<Live>().off(); *world.resource_mut::<Weather>() = w },
        Act::Month(m) => { let mut c = world.resource_mut::<Clock>(); c.month = m.clamp(1, 12); c.day = c.day.min(28) }
        Act::Flag(f, on) => *f.of(&mut world.resource_mut::<Settings>()) = on,
        Act::Quality(p, q) => *p.of(&mut world.resource_mut::<Settings>()) = q,
        Act::Often(own, n) => { let mut s = world.resource_mut::<Settings>(); if own { s.faults = n } else { s.alarms = n } }
        Act::Break(f) => { world.write_message(Do(Command::Fail(f))); let mut fl = world.resource_mut::<Flight>(); if !fl.faults.contains(&f) { fl.faults.push(f) } }
        Act::Mend => { world.write_message(Do(Command::Repair)); world.resource_mut::<Flight>().faults.clear() }
        Act::Aid(e) => e.set(&mut world.resource_mut::<Settings>()),
        Act::Mouse(m) => world.resource_mut::<Settings>().mouse = m,
        Act::Picture(q) => world.resource_mut::<Settings>().picture(q),
        Act::UsualSettings => *world.resource_mut::<Settings>() = Settings::default(),
        Act::Learn { axis, id } => world.resource_mut::<Bindings>().learn(axis, &id),
        Act::GiveUp => world.resource_mut::<Bindings>().give_up(),
        Act::Usual(id) => world.resource_mut::<Bindings>().usual(&id),
        Act::Invert { device, control } => world.resource_mut::<Bindings>().invert(&device, &control),
        Act::Resume => { let was = world.resource::<Desk>().was_paused; world.resource_mut::<Paused>().0 = was; world.resource_mut::<Desk>().go(Screen::Flight) }
        Act::Restart => { world.write_message(Do(Command::Reset)); world.resource_mut::<Paused>().0 = false; world.resource_mut::<Track>().begin(); world.resource_mut::<Desk>().go(Screen::Flight) }
        Act::ToMenu => world.resource_mut::<NextState<Stage>>().set(Stage::Menu),
        Act::Photo => world.resource_mut::<Desk>().go(Screen::Photo),
        Act::Zoom(closer) => { let mut d = world.resource_mut::<Desk>(); let v = if d.screen == Screen::Map { &mut d.knee } else { &mut d.field }; v.zoom(if closer { 1.0 } else { -1.0 }) }
        Act::Follow => world.resource_mut::<Desk>().following = true,
        Act::Deed(i) => if let Some(d) = DEEDS.get(i) {
            let kept = (world.resource::<Setup>().clone(), world.resource::<Weather>().clone(), world.resource::<Clock>().0);
            world.resource_mut::<Live>().hush(); let mut desk = world.resource_mut::<Desk>(); desk.deed = Some(i); desk.before.get_or_insert(kept);
            let (mut setup, mut weather, mut clock) = (world.resource::<Setup>().clone(), Weather::default(), world.resource::<Clock>().clone()); deeds::prepare(d, &mut setup, &mut weather, &mut clock);
            world.insert_resource(setup); world.insert_resource(weather); world.insert_resource(clock); world.resource_mut::<NextState<Stage>>().set(Stage::Loading);
        },
        Act::Side(s) => world.resource_mut::<common::radio::Radio>().side = s,
        Act::Type => { let mut t = world.resource_mut::<crate::computer::Typing>(); t.on = true }
        Act::Computer => { let mut c = world.resource_mut::<common::Computer>(); c.open = !c.open }
        Act::Tap(k) => { world.write_message(common::Tap(k)); }
        Act::Ask(id) => { world.write_message(common::radio::Ask(id)); }
        Act::Live => { let (land, setup) = (world.get_resource::<Land>().cloned(), world.resource::<Setup>().clone()); world.resource_mut::<Live>().ask(land.as_ref(), &setup) }
        Act::Now => world.resource_mut::<Clock>().0 = live::now(),
    }
}

/// Stops the flight and shows the menu over it.
pub fn pause(desk: &mut Desk, paused: &mut Paused) { desk.was_paused = paused.0; paused.0 = true; desk.go(Screen::Paused) }

/// What the player had set up comes back after one of [`DEEDS`], and the list of them stays open to choose the next.
pub fn enter_menu(mut desk: ResMut<Desk>, mut live: ResMut<Live>, land: Option<Res<Land>>, mut setup: ResMut<Setup>, mut weather: ResMut<Weather>, mut clock: ResMut<Clock>, mut duty: ResMut<Duty>) {
    if desk.duty { desk.duty = false; *duty = default() }
    let deed = desk.deed.take().is_some(); if let Some(b) = desk.before.take() { *setup = b.0; *weather = b.1; clock.0 = b.2 }
    mend(&mut setup, &mut desk); desk.go(Screen::Menu); if deed { if live.on { live.ask(land.as_deref(), &setup) } desk.fold = Some(Fold::Deeds); desk.unfolded = 1.0 }
}
pub fn enter_loading(mut desk: ResMut<Desk>) { desk.go(Screen::Loading) }
pub fn enter_flight(mut desk: ResMut<Desk>, mut keys: ResMut<Bindings>, mut track: ResMut<Track>, mut judge: ResMut<deeds::Judge>) { keys.read(); track.begin(); *judge = default(); desk.following = true; desk.go(Screen::Flight) }
/// A few seconds after a crash, once the pilot has seen what happened, the flight is over.
pub fn watch(mut desk: ResMut<Desk>, flight: Res<Flight>, paused: Res<Paused>, time: Res<Time<Real>>) {
    // A gamepad button may have ended the pause behind the page.
    if matches!(desk.screen, Screen::Paused | Screen::Landed) && !paused.0 { desk.go(Screen::Flight) }
    if flight.crashed.is_none() || desk.screen == Screen::Over { if desk.since_crash > 0.0 && flight.crashed.is_none() { desk.since_crash = 0.0 } return }
    desk.since_crash += time.delta_secs();
    if desk.since_crash > 3.0 && matches!(desk.screen, Screen::Flight | Screen::Map) { desk.go(Screen::Over) }
}
