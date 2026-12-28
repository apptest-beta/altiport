//! Things to do: landings that are scored, and flights over the finest places. Also measures every other landing.
use crate::{act::{Desk, Screen, airfield}, style::{distance, thousands}, sunlight};
use bevy::prelude::*;
use common::{Clock, Do, Flight, Notice, Paused, Settings, Setup, Start, Weather, geo, sim::{self, Command}, world::{self, Runway}};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy)] pub enum From { Final(&'static str, &'static str, f64), /// Latitude, longitude, feet, heading.
    Air(f64, f64, f64, f64) }
pub struct Deed { /// What its record is kept under.
    pub id: &'static str, pub name: &'static str, pub about: &'static str, pub aircraft: &'static str, pub from: From, /// Its place among the presets.
    pub weather: usize, pub month: u32, /// On French clocks, which the Dutch share.
    pub hour: f64 }
impl Deed {
    pub fn scored(&self) -> bool { matches!(self.from, From::Final(..)) }
}

const fn deed(id: &'static str, name: &'static str, about: &'static str, aircraft: &'static str, from: From, weather: usize, month: u32, hour: f64) -> Deed { Deed { id, name, about, aircraft, from, weather, month, hour } }
pub const DEEDS: &[Deed] = &[
    deed("albertville", "A gentle start", "Albertville. A level runway in a wide valley, early on a calm morning.", "c172p", From::Final("LFKA", "05", 3.0), 0, 6, 8.0),
    deed("megeve", "Evening in Megève", "A short uphill strip above the village, with the sun almost gone.", "dr400", From::Final("LFHM", "15", 2.5), 1, 7, 20.0),
    deed("annecy", "Wind across Annecy", "The Föhn blows over the lake and pushes from the side in gusts.", "c172p", From::Final("LFLP", "22", 3.0), 4, 10, 15.0),
    deed("meribel", "Méribel between the trees", "One way in, with forest on both sides and the slope behind.", "dr400", From::Final("LFKX", "15", 2.0), 1, 8, 10.0),
    deed("courchevel", "Courchevel", "537 metres, rising more than 18 % at the end. There is no going around.", "c172p", From::Final("LFLJ", "22", 2.5), 1, 7, 10.0),
    deed("huez", "Snow at Alpe d'Huez", "Cloud on the mountains and five kilometres to see the strip.", "c172p", From::Final("LFHU", "06", 2.0), 5, 1, 11.0),
    deed("chambery", "Night over the lake", "Chambéry's lights at the end of the Lac du Bourget.", "dhc6", From::Final("LFLB", "18", 4.0), 0, 9, 22.0),
    deed("storm", "Ahead of the storm", "Thunder over Chambéry, rain on the glass and gusts to 38 knots.", "dhc6", From::Final("LFLB", "18", 4.0), 6, 8, 17.0),
    deed("otter", "The old Courchevel service", "Nineteen seats on a strip made for skiers. For years this was the timetable.", "dhc6", From::Final("LFLJ", "22", 3.0), 3, 2, 10.5),
    deed("porter", "What the Porter was built for", "Méribel in the bush plane that made mountain flying a living. Mind the tail wheel.", "pc6", From::Final("LFKX", "15", 2.0), 1, 9, 9.0),
    deed("supplies", "Supplies for Alpe d'Huez", "First run of a clear winter morning, with the cabin full.", "pc6", From::Final("LFHU", "06", 3.0), 0, 2, 9.5),
    deed("lyon", "An airliner into Lyon", "180 seats and four kilometres of runway. Raise the nose a little at thirty feet and close the levers.", "a320", From::Final("LFLL", "35L", 5.0), 1, 6, 9.0),
    deed("lyonnight", "Last flight home", "Lyon Saint-Exupéry after dark: follow the approach lights down.", "a320", From::Final("LFLL", "17R", 5.0), 0, 9, 22.0),
    deed("blanc", "Mont Blanc", "The highest summit of the Alps straight ahead, and the glaciers below it.", "c172p", From::Air(45.905, 6.78, 11_500.0, 140.0), 1, 7, 10.0),
    deed("lake", "Lake Annecy", "Clear water between steep mountains, with the old town at its end.", "dr400", From::Air(45.80, 6.23, 4_500.0, 335.0), 0, 6, 9.0),
    deed("fog", "Above the sea of fog", "Winter morning. The valleys are gone and the ridges are islands.", "dr400", From::Air(45.78, 5.93, 5_500.0, 165.0), 2, 12, 9.5),
    deed("vanoise", "The glaciers of the Vanoise", "Grande Casse and the ice around it, from the Twin Otter.", "dhc6", From::Air(45.49, 6.72, 12_500.0, 140.0), 1, 8, 9.0),
    deed("aravis", "Sunset along the Aravis", "A wall of limestone 30 kilometres long in the last light.", "c172p", From::Air(45.985, 6.50, 7_500.0, 215.0), 1, 7, 20.6),
    deed("rotterdam", "Over the polder to Rotterdam", "Flat green land cut by ditches, five metres below the sea.", "c172p", From::Final("EHRD", "24", 3.0), 1, 6, 9.0),
    deed("hilversum", "Grass between the heath", "Hilversum. Three short grass strips and a lot of gliders.", "dr400", From::Final("EHHV", "25", 2.0), 1, 7, 11.0),
    deed("lelystad", "Onto the sea floor", "Lelystad, on land that was water until 1957. The wind never rests here.", "pc6", From::Final("EHLE", "23", 2.5), 4, 10, 15.0),
    deed("schiphol", "An airliner into Schiphol", "The Kaagbaan: straight in over the lakes, with the terminals on the left.", "a320", From::Final("EHAM", "06", 5.0), 1, 6, 9.0),
    deed("polderbaan", "Night on the Polderbaan", "The runway so far out that the terminal is a glow on the horizon.", "a320", From::Final("EHAM", "18R", 5.0), 0, 9, 22.0),
    deed("autumn", "Autumn at Schiphol", "Low cloud and gusts from the sea, as on most days from October on.", "a320", From::Final("EHAM", "27", 5.0), 4, 10, 15.0),
    deed("canals", "The canals of Amsterdam", "Four hundred years of brick round five rings of water.", "c172p", From::Air(52.352, 4.915, 1_300.0, 320.0), 1, 6, 9.0),
    deed("kinderdijk", "The mills of Kinderdijk", "Nineteen windmills in two rows, turning since 1740.", "dr400", From::Air(51.905, 4.615, 1_000.0, 145.0), 1, 5, 9.0),
    deed("evening", "Evening over the city", "Sunset on the harbour while the lights come on below.", "dhc6", From::Air(52.335, 4.86, 1_700.0, 20.0), 1, 7, 21.7),
];
/// Sets everything up for one of [`DEEDS`].
pub fn prepare(d: &Deed, setup: &mut Setup, weather: &mut Weather, clock: &mut Clock) {
    let start = match d.from {
        From::Final(airport, runway, nm) => Start::Final { airport: airport.into(), runway: runway.into(), nm },
        From::Air(lat, lon, alt_ft, heading) => Start::Air { lat, lon, alt_ft, heading, kt: sim::aircraft(d.aircraft).cruise_kt as f64 * 0.85 },
    };
    *setup = Setup { aircraft: d.aircraft.into(), livery: None, start, fuel: 0.5, cold: false };
    let at = crate::act::start_place(setup); if let Some(w) = Weather::presets_at(at.0, at.1).into_iter().nth(d.weather) { *weather = w }
    light(d, clock);
}
/// The time of day it is flown at.
fn light(d: &Deed, clock: &mut Clock) { clock.month = d.month; clock.day = 14; clock.hours = (d.hour - sunlight::ahead(clock)).rem_euclid(24.0) }

/// Best scores, kept in `records.json`.
#[derive(Resource)] pub struct Records { file: PathBuf, best: BTreeMap<String, u32> }
impl Default for Records { fn default() -> Self { Self::at(sim::root().join("records.json")) } }
impl Records {
    pub fn at(file: PathBuf) -> Self { let best = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); Self { file, best } }
    pub fn of(&self, id: &str) -> Option<u32> { self.best.get(id).copied() }
    /// Whether this is a new best.
    fn note(&mut self, id: &str, score: u32) -> bool {
        if self.of(id).is_some_and(|b| b >= score) || score == 0 { return false }
        self.best.insert(id.into(), score); if let Ok(s) = serde_json::to_string_pretty(&self.best) { let _ = std::fs::write(&self.file, s); } true
    }
}

/// One landing, as measured when the wheels first touched.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Landing { pub airfield: String, /// `None` beside the runway.
    pub runway: Option<String>, /// Metres beyond the touchdown point, and to the right of the middle.
    pub past_m: f64, pub right_m: f64, /// Speed into the ground, feet per minute; an uphill strip comes up to meet the wheels.
    pub sink_fpm: f64, pub bounces: u32, pub length_m: f64, pub width_m: f64 }
impl Landing {
    /// Precision out of 400, centre line and softness out of 300 each.
    pub fn parts(&self) -> [u32; 3] {
        if self.runway.is_none() { return [0; 3] }
        let share = |v: f64, good: f64, bad: f64, most: f64| ((1.0 - ((v - good) / (bad - good)).clamp(0.0, 1.0)) * most).round() as u32;
        [share(self.past_m.abs(), 15.0, (self.length_m * 0.35).clamp(120.0, 350.0), 400.0), share(self.right_m.abs(), 0.7, (self.width_m / 2.0).min(12.0), 300.0), share(self.sink_fpm, 80.0, 650.0, 300.0)]
    }
    pub fn score(&self) -> u32 { self.parts().iter().sum::<u32>().saturating_sub(40 * self.bounces) }
    pub fn word(&self) -> &'static str { if self.runway.is_none() { return "Missed the runway" } match self.score() { 950.. => "Perfect", 850.. => "Excellent", 700.. => "Good", 500.. => "Fair", _ => "Rough" } }
    /// Where it touched, in words.
    pub fn place(&self, metric: bool) -> String {
        let len = |m: f64| if metric { format!("{m:.0} m") } else { format!("{:.0} ft", m / 0.3048) };
        let past = if self.past_m.abs() < 5.0 { "right on the touchdown point".into() } else { format!("{} {} the touchdown point", len(self.past_m.abs()), if self.past_m > 0.0 { "past" } else { "short of" }) }; past
    }
    pub fn side(&self, metric: bool) -> String { let r = self.right_m; if r.abs() < 0.7 { "on the centre line".into() } else { format!("{} {} of the centre line", if metric { format!("{:.0} m", r.abs().max(1.0)) } else { format!("{:.0} ft", r.abs() / 0.3048) }, if r > 0.0 { "right" } else { "left" }) } }
    pub fn softness(&self, metric: bool) -> String { if metric { format!("{:.1} m/s down", self.sink_fpm.max(0.0) * 0.00508) } else { format!("{} ft/min down", thousands((self.sink_fpm.max(0.0) / 5.0).round() * 5.0)) } }
}

/// The runway under a place, and which end one came from.
fn under(lat: f64, lon: f64, heading: f64) -> Option<(&'static world::Airport, &'static Runway, usize)> {
    world::airports().iter().flat_map(|a| a.runways.iter().map(move |r| (a, r))).find(|(_, r)| r.contains(lat, lon)).map(|(a, r)| (a, r, ((heading - r.heading(0)).to_radians().cos() < 0.0) as usize))
}
/// Watches the wheels.
#[derive(Resource, Default)] pub struct Judge { /// Flew high enough for the next touch to count as a landing.
    armed: bool, air: f64, sink: f64, now: Option<Landing>, /// The last landing that came to its end.
    pub last: Option<Landing>, /// It beat the record.
    pub best: bool, /// The challenge has its result; whoever flies on just flies.
    scored: bool }
impl Judge {
    /// Returns the landing once the aircraft has slowed down after it.
    pub fn watch(&mut self, f: &Flight, dt: f64) -> Option<Landing> {
        if f.crashed.is_some() { *self = Self { last: self.last.take(), best: self.best, scored: self.scored, ..default() }; return None }
        if !f.on_ground {
            self.air += dt;
            // How fast the runway's own slope comes up at this speed.
            let rise = under(f.lat, f.lon, f.heading).map_or(0.0, |(_, r, end)| { let x = r.along_right(f.lat, f.lon).0; (r.height(x + 5.0) - r.height(x - 5.0)) / 10.0 * if end == 0 { 1.0 } else { -1.0 } });
            self.sink = f.gs_kt * 0.514444 * rise * 196.85 - f.vs_fpm;
            // Up and away again: whatever touched before was no landing.
            if f.agl_ft > 40.0 { self.armed = true; self.now = None }
            return None;
        }
        let was = std::mem::take(&mut self.air); if !self.armed { return None }
        match &mut self.now {
            None => {
                let near = world::airports().iter().min_by(|a, b| { let d = |a: &world::Airport| geo::distance_bearing((f.lat, f.lon), (a.lat, a.lon)).0; d(a).total_cmp(&d(b)) }).map_or(String::new(), |a| a.name.clone());
                let l = Landing { airfield: near, sink_fpm: self.sink, ..default() };
                self.now = Some(match under(f.lat, f.lon, f.heading) {
                    Some((a, r, end)) => { let (x, y) = r.along_right(f.lat, f.lon); let (from_end, right) = if end == 0 { (x, y) } else { (r.length_m() - x, -y) };
                        Landing { airfield: a.name.clone(), runway: Some(if end == 0 { r.names.0.clone() } else { r.names.1.clone() }), past_m: from_end - r.aim_m(end), right_m: right, length_m: r.length_m(), width_m: r.width_m, ..l } }
                    None => l,
                });
            }
            Some(l) => if was > 0.25 { l.bounces += 1; l.sink_fpm = l.sink_fpm.max(self.sink) },
        }
        if f.gs_kt < 20.0 { self.armed = false; return self.now.take() }
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub fn judge(mut j: ResMut<Judge>, mut records: ResMut<Records>, mut desk: ResMut<Desk>, mut paused: ResMut<Paused>, flight: Res<Flight>, settings: Res<Settings>, time: Res<Time>, mut clock: ResMut<common::Clock>, mut asked: MessageReader<Do>, mut notices: MessageWriter<Notice>) {
    if asked.read().any(|d| matches!(d.0, Command::Reset)) { *j = Judge::default(); if let Some(i) = desk.deed { light(&DEEDS[i], &mut clock) } return }
    if paused.0 { return }
    let Some(mut l) = j.watch(&flight, time.delta_secs_f64()) else { return };
    if !j.scored && let Some(d) = desk.deed.map(|i| &DEEDS[i]) && let From::Final(icao, runway, _) = d.from {
        // Another airfield's runway may be a fine landing, but not this one.
        if !(l.runway.as_deref() == Some(runway) && airfield(icao).is_some_and(|(_, a)| a.name == l.airfield)) { l.runway = None }
        j.scored = true; j.best = records.note(d.id, l.score()); j.last = Some(l); desk.halt(&mut paused, Screen::Landed); return
    }
    let m = settings.metric;
    notices.write(Notice(match &l.runway { Some(r) => format!("{} landing on {r}: {}, {}, {}. {} of 1,000.", l.word(), l.softness(m), l.place(m), l.side(m), thousands(l.score() as f64)), None => { let away = near(&l, &flight); format!("Down {}, {} from {}.", if away < 1_500.0 { "beside the runway" } else { "in open country" }, distance(away, m), l.airfield) } }));
    j.last = Some(l);
}
fn near(l: &Landing, f: &Flight) -> f64 { world::airports().iter().find(|a| a.name == l.airfield).map_or(0.0, |a| geo::distance_bearing((f.lat, f.lon), (a.lat, a.lon)).0) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::act::usable;
    /// Comes down the middle of a runway and touches so far past the aiming point, at so many feet per minute.
    fn land(icao: &str, end: usize, past: f64, right: f64, vs: f64) -> Option<Landing> {
        let r = &airfield(icao).unwrap().1.runways[0]; let mut j = Judge::default(); let heading = r.heading(end);
        let at = |from_end: f64| if end == 0 { r.at(from_end, right) } else { r.at(r.length_m() - from_end, -right) };
        let mut f = Flight::default(); f.gs_kt = 60.0; f.heading = heading; f.vs_fpm = vs; f.agl_ft = 200.0; (f.lat, f.lon) = at(r.aim_m(end) + past);
        j.watch(&f, 0.1); f.agl_ft = 3.0; j.watch(&f, 0.1); f.on_ground = true; f.agl_ft = 0.0; assert_eq!(j.watch(&f, 0.1), None, "still fast"); f.gs_kt = 15.0; j.watch(&f, 0.1)
    }
    #[test] fn a_good_landing_beats_a_hard_one() {
        let good = land("LFLP", 1, 5.0, 0.3, -70.0).unwrap(); assert_eq!((good.score(), good.runway.as_deref()), (1000, Some("22")));
        let hard = land("LFLP", 1, 120.0, -6.0, -400.0).unwrap(); println!("{hard:?} {:?}", hard.parts()); assert!((300..750).contains(&hard.score()) && hard.right_m < -5.0 && (hard.past_m - 120.0).abs() < 1.0);
    }
    #[test] fn uphill_ground_comes_up_to_meet_the_wheels() { let l = land("LFLJ", 1, 60.0, 0.0, 0.0).unwrap(); println!("{l:?}"); assert!(l.sink_fpm > 300.0, "flying level into Courchevel's slope is no soft landing") }
    #[test] fn grass_beside_the_runway_scores_nothing() { let l = land("LFLP", 1, 0.0, 60.0, -100.0).unwrap(); assert_eq!((l.score(), l.word()), (0, "Missed the runway")) }
    #[test] fn a_take_off_is_no_landing() { let mut j = Judge::default(); let mut f = Flight::default(); f.on_ground = true; for i in 0..50 { f.gs_kt = i as f64; f.on_ground = i % 7 != 0; f.agl_ft = 1.0; assert_eq!(j.watch(&f, 0.1), None) } }
    #[test] fn every_deed_can_be_flown() {
        for (i, d) in DEEDS.iter().enumerate() {
            assert!(sim::AIRCRAFT.iter().any(|a| a.id == d.aircraft) && d.weather < Weather::presets().len(), "{}", d.id); assert!(DEEDS[..i].iter().all(|o| o.id != d.id));
            match d.from { From::Final(icao, runway, _) => assert!(usable(airfield(icao).expect(icao).1, true).iter().any(|r| r == runway), "{}", d.id), From::Air(lat, lon, ..) => { let [s, w, n, e] = geo::MAP; assert!((s..n).contains(&lat) && (w..e).contains(&lon)) } }
        }
    }
    #[test] fn only_better_scores_are_records() {
        let file = std::env::temp_dir().join("altiport-records-test.json"); let _ = std::fs::remove_file(&file); let mut r = Records::at(file.clone());
        assert!(r.note("x", 500) && !r.note("x", 400) && r.note("x", 600) && !r.note("y", 0)); assert_eq!(Records::at(file.clone()).of("x"), Some(600)); let _ = std::fs::remove_file(&file);
    }
}
