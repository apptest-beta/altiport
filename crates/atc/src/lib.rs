//! Air traffic control: at fields with a tower the player asks, and is told when to push, taxi, start and land. Everything can be ignored and flown anyway.
//! [`mind`] thinks, [`place`] knows the runways and taxiways, [`words`] finds the phrases. This file ties them to the game.
mod duty;
mod mind;
mod place;
mod typed;
mod words;
#[cfg(test)] mod flights;
use bevy::{math::DVec3, prelude::*, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use common::{Clock, Command, Do, Flight, Frame, Land, Paused, Setup, Stage, Traffic, Weather, geo, radio::{Ask, Cleared, Duty, FlightPlan, Handling, Movements, Order, Radio, Say, Typed}, sim, world::{Airport, airports}};
use mind::{Mind, Phase, Seen, Sky};
use place::{Place, Plane};
use std::sync::Arc;

/// The height an airliner was last cleared to, feet; 0 if to none. Its crew sets it in the autopilot's window.
#[derive(Resource, Default)] pub struct Window(pub f64);

pub struct AtcPlugin;
impl Plugin for AtcPlugin {
    fn build(&self, app: &mut App) { app.init_resource::<Tower>().init_resource::<Window>().add_systems(OnEnter(Stage::Loading), |mut t: ResMut<Tower>, mut w: ResMut<Window>| { w.0 = 0.0; t.mind = None; t.coming = None; t.talk = default() }).add_systems(Update, (listen.run_if(in_state(Stage::Flying)), serve.run_if(in_state(Stage::Flying))).run_if(common::replay::live).chain().in_set(Frame::View)); }
}
#[derive(Resource)] struct Tower { mind: Option<Mind>, coming: Option<(usize, Task<Place>)>, beams: Arc<Vec<(f64, f64, f64)>>, /// What is said between controllers and the others, and what each of them did last.
    talk: duty::Talk, /// What is open of what one may tell a flight, and to whom.
    page: (Option<u32>, duty::Page), did: std::collections::HashMap<u32, &'static str> }
impl Default for Tower { fn default() -> Self { Self { mind: None, coming: None, beams: Arc::new(place::beams(&std::fs::read_to_string(sim::root().join("assets/avionics/navaids.txt")).unwrap_or_default())), talk: default(), page: default(), did: default() } } }

/// Share of the wind aloft that is left ten metres above a field, as `sky` has it near the ground.
fn calmer(a: &Airport) -> f64 { let valley = if geo::low(a.lat, a.lon) { 1.0 } else { 0.35 + 0.65 * ((a.elevation_m - 690.0) / 2000.0).clamp(0.0, 1.0) }; (20.0f64.ln() / 600.0f64.ln()) * valley }
/// What a weather observer at the field would write down.
fn observe(w: &Weather, a: &Airport, hours: f64) -> Sky {
    let up = a.elevation_m; let share = calmer(a); let warm = w.temperature_c as f64 - 0.0065 * up; let g = (w.humidity as f64).clamp(0.05, 1.0).ln() + 17.62 * warm / (243.12 + warm); let fog = w.fog_top_m as f64 > up + 2.0; let kt = w.wind_kt as f64 * share;
    Sky { wind: (w.wind_from as f64, kt, kt + w.gust_kt as f64 * share), aloft: (w.wind_from as f64, w.wind_kt as f64), qnh: w.qnh_hpa as f64, visibility_m: if fog { 300.0 } else { w.visibility_km as f64 * 1000.0 }, warm, dew: 243.12 * g / (17.62 - g), clouds: w.layers.iter().map(|l| ((l.base_m as f64 - up) / 0.3048, l.cover)).filter(|c| c.0 > 0.0).collect(), rain: w.rain, snow: w.snowfall, storm: w.lightning > 0.1, fog, hours }
}
#[allow(clippy::too_many_arguments)]
fn listen(time: Res<Time>, paused: Res<Paused>, (setup, weather, clock, moves): (Res<Setup>, Res<Weather>, Res<Clock>, Res<Movements>), flight: Res<Flight>, traffic: Res<Traffic>, land: Option<Res<Land>>, handling: Res<Handling>, mut had: Local<Handling>, (mut asks, mut typed): (MessageReader<Ask>, MessageReader<Typed>), mut orders: MessageReader<Do>, mut says: MessageWriter<Say>, mut tower: ResMut<Tower>, mut radio: ResMut<Radio>, (mut cleared, mut window): (ResMut<Cleared>, ResMut<Window>), (duty, mut plan): (Res<Duty>, ResMut<FlightPlan>)) {
    if duty.on { return }
    // Begun again on the same field: a short flight ends so near its beginning that the leap alone would not tell.
    if orders.read().filter(|d| d.0 == Command::Reset).count() > 0 && let Some(m) = &mut tower.mind { m.restart() }
    let tower = &mut *tower; let model = sim::aircraft(&setup.aircraft); let (lat, lon) = (flight.lat, flight.lon); if !lat.is_finite() || flight.crashed.is_some() || lat == 0.0 && lon == 0.0 { asks.clear(); return }
    let mind = tower.mind.get_or_insert_with(|| { let dice = setup.aircraft.bytes().chain(format!("{:?}", setup.start).bytes()).fold(clock.day as u64 * 31, |d, b| d.wrapping_mul(131).wrapping_add(b as u64)); { let mut m = Mind::new(words::callsign(&setup.aircraft, setup.livery.as_deref(), dice), common::liner::flown(&setup.aircraft).is_some(), model.takeoff_m as f64); m.kind = words::kind(&setup.aircraft); m.half = common::liner::flown(&setup.aircraft).map_or(17.1, |f| f.0.half); m } });
    let flat = geo::level(lat, lon).inverse(); let planes: Vec<Plane> = traffic.planes.iter().map(|o| { let (a, b, high_m) = geo::from_map(o.pos); let v: DVec3 = flat * o.vel; Plane { at: (a, b), high_m, vel: bevy::math::DVec2::new(v.x, -v.z), on_ground: o.on_ground } }).collect();
    let field = mind.place.as_ref().map(|p| p.a).or_else(|| airports().iter().min_by(|a, b| geo::distance_bearing((lat, lon), (a.lat, a.lon)).0.total_cmp(&geo::distance_bearing((lat, lon), (b.lat, b.lon)).0))); let Some(field) = field else { return }; let sky = observe(&weather, field, clock.hours);
    let ground = |a: f64, b: f64| land.as_ref().and_then(|l| l.rough(a, b)); let variation = (flight.heading_mag - flight.heading + 540.0).rem_euclid(360.0) - 180.0;
    let seen = Seen { dt: if paused.0 { 0.0 } else { time.delta_secs_f64().min(0.25) }, at: (lat, lon), alt_ft: flight.alt_ft, agl_ft: flight.agl_ft, heading: flight.heading, variation, gs_kt: flight.gs_kt, vs_fpm: flight.vs_fpm, on_ground: flight.on_ground, planes: &planes, sky: &sky, ground: &ground, faults: &flight.faults, alarm: moves.all.iter().any(|m| m.trouble.is_some() && matches!(m.stage, "final" | "join" | "climb" | "roll")) };
    // The taxiways of a large airport take a moment to sort out, away from the picture.
    if let Some((k, task)) = &mut tower.coming { if let Some(p) = block_on(poll_once(task)) { if mind.wants == Some(*k) { mind.settle(Arc::new(p), &seen) } tower.coming = None } }
    if let Some(k) = mind.wants && tower.coming.is_none() && mind.place.as_ref().is_none_or(|p| p.k != k) { let beams = tower.beams.clone(); tower.coming = Some((k, AsyncComputeTaskPool::get().spawn(async move { Place::new(k, &beams) }))) }
    if mind.plan != *plan { mind.plan = plan.clone() }
    let choices = mind.choices(&seen); for Ask(id) in asks.read() { if choices.iter().any(|c| c.id == *id) { mind.ask(id, &seen) } }
    // Typed words stand for the choice they are most like.
    for Typed(t) in typed.read() { if !choices.is_empty() { match closest(t, &choices) { Some(id) => mind.ask(id, &seen), None => mind.puzzled(t) } } }
    if mind.filed.take().is_some() { *plan = mind.plan.clone() }
    // Off the stand: the tug has let go, or the pilot has not waited for one.
    if handling.pushed && !had.pushed || !handling.tug && !handling.pushing && matches!(mind.phase, Phase::Parked | Phase::Push) && mind.left_stand(&seen) { mind.off_the_stand() } *had = *handling;
    if !paused.0 { for s in mind.step(&seen, &setup.start) { says.write(s); } }
    let now = mind.choices(&seen); if radio.tower != now { radio.tower = now } let station = mind.station(); if radio.station != station { radio.station = station }
    if window.0 != mind.trip.level { window.0 = mind.trip.level }
    let way = mind.way(); let new = Cleared { mayday: mind.mayday, controlled: mind.controlled(), push: mind.push, face: mind.face, way, note: mind.note(), call: mind.call.short.text.clone(), runway: mind.in_use() }; if new.runway != cleared.runway || new.call != cleared.call ||  new.note != cleared.note ||  new.mayday != cleared.mayday || new.controlled != cleared.controlled || new.push != cleared.push || new.face != cleared.face || new.way != cleared.way { *cleared = new }
}

/// The choice that shares the most words with what was typed.
fn closest(text: &str, all: &[common::radio::Choice]) -> Option<&'static str> {
    const EMPTY: [&str; 14] = ["to", "the", "a", "for", "and", "request", "tower", "ground", "approach", "delivery", "runway", "good", "day", "we"]; let said = typed::words(text); let score = |c: &common::radio::Choice| { let own = typed::words(&c.words); let hits = own.iter().filter(|w| said.contains(w) && !EMPTY.contains(&w.as_str())).count() as f64; hits / (own.len() as f64).sqrt() };
    all.iter().map(|c| (score(c), c.id)).filter(|c| c.0 > 0.0).max_by(|a, b| a.0.total_cmp(&b.0)).map(|c| c.1)
}

/// The others. In the tower the player answers them; in the cockpit one hears what they and their controllers say to each other.
#[allow(clippy::too_many_arguments)]
fn serve(time: Res<Time>, paused: Res<Paused>, (weather, clock): (Res<Weather>, Res<Clock>), moves: Res<Movements>, mut duty: ResMut<Duty>, (mut asks, mut typed): (MessageReader<Ask>, MessageReader<Typed>), mut says: MessageWriter<Say>, mut orders: MessageWriter<Order>, mut tower: ResMut<Tower>, mut radio: ResMut<Radio>) {
    let tower = &mut *tower; let Some(k) = moves.field else { asks.clear(); typed.clear(); return }; let a = &airports()[k]; let sky = observe(&weather, a, clock.hours); let mut all = moves.all.clone(); if duty.on { for m in &mut all { let b = tower.talk.briefed(m.id); duty::mark(m, b, a.elevation_m / 0.3048) } } let around = duty::Around { all: &all, name: place::name(a), air: sky.wind }; let dt = if paused.0 { 0.0 } else { time.delta_secs_f64().min(0.25) }; let (mut said, mut told) = (vec![], vec![]);
    if !duty.on {
        asks.clear(); typed.clear(); let Some(m) = &tower.mind else { return }; if dt == 0.0 || !m.controlled() || m.place.as_ref().is_none_or(|p| p.k != k) { return }
        tower.talk.overhear(dt, &around, m.tuned(), m.talking(), &mut said); for s in said { says.write(s); } return
    }
    let wind = (sky.wind.0, sky.wind.1); if duty.wind != wind { duty.wind = wind }
    for m in &moves.all { match (tower.did.insert(m.id, m.stage), m.stage) { (Some("final"), "roll") => duty.landed += 1, (Some("takeoff"), "climb") => duty.departed += 1, (Some("final"), "climb" | "join") => duty.around += 1, _ => {} } if m.wish.is_some() && m.waited > duty.longest { duty.longest = m.waited } } tower.did.retain(|id, _| moves.all.iter().any(|m| m.id == *id));
    // Whoever was talked to and has left is put away.
    if duty.picked.is_some_and(|p| !moves.all.iter().any(|m| m.id == p)) { duty.picked = None } // A flight that is called by name is the one in hand from then on.
    let typed: Vec<String> = typed.read().map(|t| t.0.clone()).collect(); if let Some(m) = typed.last().and_then(|t| typed::called(&typed::words(t), &all)) { duty.picked = Some(m.id) }
    let picked = duty.picked.and_then(|p| all.iter().find(|m| m.id == p)); if let Some(m) = picked && dt > 0.0 { for t in &typed { tower.talk.typed(m, t, &around); tower.page.1 = default() } } if tower.page.0 != duty.picked { tower.page = (duty.picked, default()) } let mut choices = picked.map(|m| duty::choices(m, tower.page.1)).unwrap_or_default();
    for Ask(id) in asks.read() { if let Some(m) = picked && choices.iter().any(|c| c.id == *id) && let Some(p) = duty::page(id) { tower.page.1 = p; choices = duty::choices(m, p) }
        else if let Some(m) = picked && dt > 0.0 && !tower.talk.answering(m.id) && choices.iter().any(|c| c.id == *id) { tower.talk.answer(m, id, &around); if tower.page.1 != duty::Page::Ask { tower.page.1 = default() } } }
    if dt > 0.0 { tower.talk.serve(dt, &around, &mut said, &mut told) } for s in said { says.write(s); } for o in told { orders.write(o); }
    let briefed: Vec<u32> = all.iter().filter(|m| m.stage == "gate" && m.wish.is_some() && !m.unclear).map(|m| m.id).collect(); if duty.briefed != briefed { duty.briefed = briefed }
    // While one is still speaking to them there is nothing to add.
    let now = if picked.is_some_and(|m| tower.talk.answering(m.id)) { vec![] } else { choices }; if radio.tower != now { radio.tower = now } let station = picked.map_or_else(|| format!("{} Tower", place::name(a)), |m| m.call.clone()); if radio.station != station { radio.station = station }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;
    use common::{Start, radio::Voice};
    /// The whole plugin in an engine without a picture: standing at Annecy, asking for the taxiway, and starting afresh with the next flight.
    #[test] fn the_game_gets_choices_answers_and_a_way() {
        let a = airports().iter().find(|a| a.icao == "LFLP").unwrap(); let p = place::place("LFLP"); let i = (0..a.places().len()).find(|&i| !p.nose_in(i, false)).unwrap(); let s = a.places()[i];
        #[derive(Resource, Default)] struct Said(Vec<Say>); let mut app = App::new(); app.add_plugins((MinimalPlugins, StatesPlugin)).init_state::<Stage>().init_resource::<Flight>().init_resource::<Weather>().init_resource::<Clock>().init_resource::<Paused>().init_resource::<Traffic>().init_resource::<Handling>().init_resource::<Radio>().init_resource::<Cleared>().init_resource::<Movements>().init_resource::<Duty>().init_resource::<FlightPlan>().init_resource::<Said>().add_message::<Order>().add_message::<Ask>().add_message::<Typed>().add_message::<Say>().add_message::<Do>().insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
        app.insert_resource(Setup { aircraft: "c172p".into(), start: Start::Stand { airport: "LFLP".into(), stand: i }, ..default() }).add_plugins(AtcPlugin).add_systems(Last, |mut m: MessageReader<Say>, mut s: ResMut<Said>| s.0.extend(m.read().cloned())); { let mut f = app.world_mut().resource_mut::<Flight>(); (f.lat, f.lon, f.heading, f.alt_ft, f.on_ground) = (s.lat, s.lon, s.heading, a.elevation_m / 0.3048, true) }
        app.world_mut().resource_mut::<NextState<Stage>>().set(Stage::Flying); let patience = std::time::Instant::now(); while app.world().resource::<Radio>().tower.is_empty() { app.update(); std::thread::sleep(std::time::Duration::from_millis(5)); assert!(patience.elapsed().as_secs() < 30, "the field is never ready") }
        let r = app.world().resource::<Radio>(); println!("{}: {:?}", r.station, r.tower); assert!(r.station.starts_with("Annecy") && r.tower.iter().any(|c| c.id == "taxi")); assert!(app.world().resource::<Cleared>().controlled && app.world().resource::<Cleared>().way.is_empty());
        app.world_mut().write_message(Ask("nonsense")); app.world_mut().write_message(Ask("taxi")); for _ in 0..200 { app.update() } let said = &app.world().resource::<Said>().0; assert!(said.iter().any(|s| s.voice == Voice::Pilot && s.spoken.is_empty()) && said.iter().any(|s| s.spoken.contains("taxi to holding point runway"))); let way = &app.world().resource::<Cleared>().way; assert!(way.len() > 5 && geo::distance_bearing(way[0], (s.lat, s.lon)).0 < 120.0, "{} points", way.len());
        // Started again while the way is still lit: back to the first choices, and the lamps go out.
        app.world_mut().write_message(Do(Command::Reset)); app.update(); assert!(app.world().resource::<Cleared>().way.is_empty() && app.world().resource::<Radio>().tower.is_empty()); for _ in 0..20 { app.update() } assert!(app.world().resource::<Radio>().tower.iter().any(|c| c.id == "taxi")); assert_eq!(app.world().resource::<Tower>().mind.as_ref().unwrap().phase, Phase::Parked);
        app.world_mut().resource_mut::<NextState<Stage>>().set(Stage::Loading); app.update(); assert!(app.world().resource::<Tower>().mind.is_none());
    }
}
