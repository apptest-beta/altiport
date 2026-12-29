//! One flight, from the menu and back: where it starts, reading the aircraft, moving it every frame.
use bevy::prelude::*;
use common::*;
use fgsys::Aircraft;
use std::sync::{Arc, Mutex};

/// The flight model asks the real ground how high it is.
struct Wheels(world::World);
impl fdm::Ground for Wheels { fn sample(&self, lat: f64, lon: f64) -> (f64, [f64; 3]) { let s = self.0.ground(lat, lon); (s.height, s.normal) }
    fn footing(&self, lat: f64, lon: f64) -> fdm::Footing { use world::Surface::*; match self.0.ground(lat, lon).surface { Asphalt => fdm::Footing::Hard, Gravel => fdm::Footing::Gravel, Grass => fdm::Footing::Grass, Snow => fdm::Footing::Snow, Water | Rock | Forest => fdm::Footing::Rough } }
}

/// How far the work of `prepare` has come.
#[derive(Resource)]
enum Progress { Ground(Arc<Mutex<(f32, Option<Result<(), String>>)>>, Placement), /// Frames left, so that the note is on screen before the program is busy for a moment.
    Aircraft(u32, Placement), /// Its pictures are being read, since then.
    Model(std::time::Instant) }
/// Which aircraft is loaded, by id.
#[derive(Resource)] struct Loaded(String);

/// Bad luck: something breaks by itself, never two things at once and never close to the ground.
fn mishap(time: Res<Time>, paused: Res<Paused>, settings: Res<Settings>, setup: Res<Setup>, duty: Res<common::radio::Duty>, flight: Res<Flight>, mut left: Local<f64>, mut dice: Local<u64>, mut asks: MessageWriter<Do>) {
    if *dice == 0 { *dice = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) | 1 } let mut roll = || { let d = &mut *dice; *d ^= *d << 13; *d ^= *d >> 7; *d ^= *d << 17; (*d >> 11) as f64 / (1u64 << 53) as f64 };
    if settings.faults == 0 || duty.on { *left = 0.0; return } if *left == 0.0 { *left = if settings.faults == 1 { 2_400.0 } else { 540.0 } * (0.25 + 1.5 * roll()) }
    if paused.0 || flight.on_ground || flight.agl_ft < 400.0 || !flight.faults.is_empty() || flight.crashed.is_some() { return }
    *left -= time.delta_secs_f64().min(0.1); if *left <= 0.0 { *left = 0.0; let all: Vec<_> = sim::Fault::ALL.into_iter().filter(|f| f.fits(&setup.aircraft)).collect(); asks.write(Do(sim::Command::Fail(all[(roll() * all.len() as f64) as usize % all.len()]))); }
}
/// Lets the time of the replay pass before anybody asks for it.
fn wind(time: Res<Time>, paused: Res<Paused>, mut r: ResMut<Replay>) { let dt = time.delta_secs_f64().min(0.1); r.wind(dt, paused.0) }

pub struct FlightPlugin;
impl Plugin for FlightPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Land(world::World::open(&sim::cache(), false)))
            .add_systems(OnEnter(Stage::Loading), begin).add_systems(OnEnter(Stage::Menu), leave)
            .add_systems(Update, (prepare.run_if(in_state(Stage::Loading)), timing.run_if(in_state(Stage::Loading)), (wind, mishap.run_if(common::replay::live), fly, crate::computer::link).chain().run_if(in_state(Stage::Flying))).in_set(Frame::Fly));
    }
}

/// The exact place and speed for what the player chose, or why it cannot be done.
fn placement(setup: &Setup, land: &world::World) -> Result<Placement, String> {
    let airport = |id: &str| world::airports().iter().find(|a| a.icao == id).ok_or(format!("There is no airfield {id} on this map."));
    let model = sim::aircraft(&setup.aircraft);
    let ground = |lat, lon, heading| Placement { lat, lon, alt_m: land.ground(lat, lon).height, heading, airspeed_kt: 0.0, on_ground: true, engines_running: !setup.cold, fuel: setup.fuel };
    match &setup.start {
        Start::Runway { airport: a, runway } => { let (lat, lon, heading) = world::runway_start(airport(a)?, runway).ok_or(format!("{a} has no runway {runway}."))?; Ok(ground(lat, lon, heading)) }
        Start::Stand { airport: a, stand } => { let a = airport(a)?; let all = a.places(); let s = all.get(*stand).or(all.first()).ok_or(format!("{} has no parking.", a.name))?; let (lat, lon) = geo::offset(s.lat, s.lon, s.heading + 180.0, common::liner::mark(model.id)); Ok(ground(lat, lon, s.heading)) }
        Start::Final { airport: a, runway, nm } => {
            let a = airport(a)?;
            let (r, end) = a.runways.iter().find_map(|r| if r.names.0 == *runway { Some((r, 0)) } else if r.names.1 == *runway { Some((r, 1)) } else { None }).ok_or(format!("{} has no runway {runway}.", a.name))?;
            // On the way down that the gates of the interface show.
            let (lat, lon, alt) = r.approach(end, nm * 1852.0); let (heading, alt) = (r.heading(end), alt.max(land.ground(lat, lon).height + 60.0));
            Ok(Placement { lat, lon, alt_m: alt, heading, airspeed_kt: model.stall_kt as f64 * 1.45, on_ground: false, engines_running: true, fuel: setup.fuel })
        }
        Start::Air { lat, lon, alt_ft, heading, kt } => Ok(Placement { lat: *lat, lon: *lon, alt_m: (alt_ft * 0.3048).max(land.ground(*lat, *lon).height + 100.0), heading: *heading, airspeed_kt: if model.seats > 100 { kt.max(250.0) } else { *kt }, on_ground: false, engines_running: true, fuel: setup.fuel }),
    }
}

fn begin(mut commands: Commands, setup: Res<Setup>, land: Res<Land>, mut loading: ResMut<Loading>, mut flight: ResMut<Flight>, mut paused: ResMut<Paused>, mut stage: ResMut<NextState<Stage>>, mut notices: MessageWriter<Notice>) {
    let at = match placement(&setup, &land) { Ok(p) => p, Err(e) => { notices.write(Notice(e)); stage.set(Stage::Menu); return } };
    loading.begin(); paused.0 = false;
    // Everything that loads around the camera needs to know where the flight will be before there is an aircraft.
    flight.0 = sim::Flight { pos: geo::to_map(at.lat, at.lon, at.alt_m), rot: geo::attitude(at.lat, at.lon, at.heading, 0.0, 0.0), lat: at.lat, lon: at.lon, alt_ft: at.alt_m / 0.3048, heading: at.heading, on_ground: at.on_ground, ..default() };
    let state = Arc::new(Mutex::new((0.0, None))); let (shared, land) = (state.clone(), land.0.clone());
    std::thread::spawn(move || { let r = land.prepare(at.lat, at.lon, 3000.0, &|f| shared.lock().unwrap().0 = f); shared.lock().unwrap().1 = Some(r) });
    commands.insert_resource(Progress::Ground(state, at));
}
fn prepare(world: &mut bevy::prelude::World) {
    let Some(progress) = world.remove_resource::<Progress>() else { return };
    let setup = world.resource::<Setup>().clone(); let model = sim::aircraft(&setup.aircraft);
    let report = |world: &mut bevy::prelude::World, f: f32, note: String| world.resource_mut::<Loading>().report("aircraft", f, note);
    let fail = |world: &mut bevy::prelude::World, why: String| { error!("{why}"); world.write_message(Notice(why)); world.resource_mut::<NextState<Stage>>().set(Stage::Menu) };
    let next = match progress {
        Progress::Ground(state, at) => {
            let (f, done) = { let s = state.lock().unwrap(); (s.0, s.1.clone()) };
            report(world, f * 0.5, "Fetching the ground around the start".into());
            // Without a connection the coarser ground at hand still makes a flight.
            if let Some(Err(e)) = &done { warn!("ground: {e}"); world.write_message(Notice(format!("Flying over stored ground only: {e}"))); }
            if done.is_some() { Progress::Aircraft(3, at) } else { Progress::Ground(state, at) }
        }
        Progress::Aircraft(n, at) if n > 0 => { report(world, 0.55, format!("Reading the {} {}", model.maker, model.name)); Progress::Aircraft(n - 1, at) }
        Progress::Aircraft(_, _) => {
            let land = world.resource::<Land>().0.clone();
            let same = world.get_resource::<Loaded>().is_some_and(|l| l.0 == model.id) && world.get_non_send::<Aircraft>().is_some_and(|a| !a.spent());
            if !same {
                world.remove_non_send::<Aircraft>();
                match Aircraft::load(&sim::root().join(model.dir), model.set, &sim::fgdata(), Box::new(Wheels(land.clone()))) {
                    Ok(mut a) => { a.runways(world::airports().iter().flat_map(|f| f.runways.iter().flat_map(move |r| [(0, &r.names.0), (1, &r.names.1)].map(move |(e, n)| (f.icao.as_str(), n.as_str(), r.ends[e].0, r.ends[e].1, r.heading(e), r.length_m(), r.width_m))))); for p in a.problems() { warn!("{}: {p}", model.id) } world.insert_non_send(a); world.insert_resource(Loaded(model.id.into())) }
                    Err(e) => return fail(world, format!("The {} could not be loaded: {e}", model.name)),
                }
            }
            // The ground is exact only now, and heights decide where the wheels go.
            let at = match placement(&setup, &land) { Ok(p) => p, Err(e) => return fail(world, e) };
            let help = world.resource::<Settings>().help();
            let mut a = world.non_send_mut::<Aircraft>();
            a.help(help);
            if let Some(l) = setup.livery.as_deref().or(model.paints.first().map(|p| p.0)) { a.paint(l) }
            if let Err(e) = a.place(&at) { return fail(world, format!("The aircraft could not be set down: {e}")) }
            let flight = a.flight().clone(); world.resource_mut::<Flight>().0 = flight;
            Progress::Model(std::time::Instant::now())
        }
        Progress::Model(since) => {
            // `planeview` reports while it paints. An aircraft that cannot be shown, or a picture that never comes, must not keep anyone on the ground.
            let painted = world.get_non_send::<planeview::Hangar>().is_none_or(|h| h.0.is_none() || h.settled()); let late = since.elapsed().as_secs() > 90;
            if late && !painted { warn!("the aircraft is still not painted; flying anyway") }
            if painted || late { report(world, 1.0, String::new()) }
            if world.resource::<Loading>().done() { world.resource_mut::<NextState<Stage>>().set(Stage::Flying); return }
            Progress::Model(since)
        }
    };
    world.insert_resource(next);
}
#[allow(clippy::too_many_arguments)]
fn fly((replay, mut flown): (Res<Replay>, ResMut<crate::replay::Flown>), time: Res<Time>, towed: Res<Towed>, settings: Res<Settings>, paused: Res<Paused>, pilot: Res<Pilot>, air: Res<Air>, mut clock: ResMut<Clock>, mut flight: ResMut<Flight>, mut asked: MessageReader<Do>, mut notices: MessageWriter<Notice>, mut stage: ResMut<NextState<Stage>>, aircraft: Option<NonSendMut<Aircraft>>) {
    let Some(mut a) = aircraft else { return };
    if flown.show(&replay, &mut flight.0) { return asked.clear() }
    for Do(c) in asked.read() { if *c == sim::Command::Reset && a.spent() { stage.set(Stage::Loading) } else { a.command(*c) } }
    if !paused.0 {
        // A stutter should not make the aircraft jump.
        let dt = time.delta_secs_f64().min(0.1);
        clock.advance(dt / 3600.0);
        a.help(settings.help()); a.tow(towed.0);
        a.update(&pilot, &air, &clock, dt);
        flight.0.clone_from(a.flight()); flown.note(&replay, &flight.0);
    }
    for n in a.notices() { notices.write(Notice(n)); }
}
/// Notes in the log how long each part of the loading took, to find the slow one.
fn timing(loading: Res<Loading>, mut since: Local<Option<std::time::Instant>>, mut ready: Local<Vec<&'static str>>) {
    let t = since.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f32();
    for (part, _) in loading.0.iter().filter(|(_, v)| v.0 >= 1.0) { if !ready.contains(part) { info!("{part} ready after {t:.0} s"); ready.push(part) } }
    if loading.done() { *since = None; ready.clear() }
}
/// Back in the menu the aircraft stays loaded, so that flying again starts at once; only its movement stops.
fn leave(mut commands: Commands, mut paused: ResMut<Paused>) { commands.remove_resource::<Progress>(); paused.0 = false }
