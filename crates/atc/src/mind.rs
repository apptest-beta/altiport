//! What the controllers think: where the player's flight stands, what may be asked, what is answered. Nothing here knows the engine, so a whole flight can be run through it in a test.
use crate::{place::{End, Flow, Need, Place, Plane, Route, Taken, approach_name, city, flow, has_ground, headwind, name, runway_name, runways, towered, valley}, words::{self, Call, Words, fill}};
use bevy::math::DVec2;
use common::{Start, geo, sim::Fault, radio::{Choice, Say, Voice}, world::airports};
use scenery::taxi::way;
use std::{collections::{HashSet, VecDeque}, sync::Arc};
#[path = "clearance.rs"] pub mod clearance;
use clearance::{FILES, Trip};

const NM: f64 = 1852.0; const FT: f64 = 0.3048;
/// The weather at the field.
#[derive(Clone, Debug, Default)] pub struct Sky { /// On the runway: from, knots, gusts. And what blows aloft, which decides how the airliners go.
    pub wind: (f64, f64, f64), pub aloft: (f64, f64), pub qnh: f64, pub visibility_m: f64, pub warm: f64, pub dew: f64, /// Feet above the field and share of the sky.
    pub clouds: Vec<(f64, f32)>, pub rain: f32, pub snow: f32, pub storm: bool, pub fog: bool, pub hours: f64 }
/// The player and everybody else, at this moment. `ground` tells roughly how high the land is, metres.
pub struct Seen<'a> { pub dt: f64, pub at: (f64, f64), pub alt_ft: f64, pub agl_ft: f64, pub heading: f64, pub variation: f64, pub gs_kt: f64, pub vs_fpm: f64, pub on_ground: bool, pub planes: &'a [Plane], pub sky: &'a Sky, pub ground: &'a dyn Fn(f64, f64) -> Option<f64>, /// What is broken on the player's aircraft, and whether another one needs help and all the attention.
    pub faults: &'a [common::sim::Fault], pub alarm: bool }

/// How far a flight has come.
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Phase { /// On a stand or somewhere on the field, nothing asked for yet.
    Parked, /// Engines and tug allowed.
    Push, /// On the way to the runway.
    Out, /// Ready, before the runway.
    Waiting, /// On the runway; whether the tower knows that one wants to go.
    Lined(bool), /// Cleared for take-off.
    Off, Climb, /// With the controllers who lead aircraft out.
    Away, /// In the air and talking to nobody.
    Free, /// Led by headings and heights.
    Led, /// Circles until there is room.
    Hold, /// Cleared for the approach, or joining the circuit.
    Final, /// With the tower on final, and whether cleared to land.
    Land(bool), Rolled, Vacated, /// On the way to a stand.
    In }
/// The parts of the way round to a final.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)] pub enum Leg { Downwind, Base, Intercept }
/// Where to point an aircraft that is `d` miles before the start of the runway and `r` miles to the right of its line; `side` is where to go round if it has to. The heading is true.
pub fn lead(d: f64, r: f64, side: f64, course: f64) -> (Leg, f64) {
    let to = |pd: f64, pr: f64| course + (pr - r).atan2(d - pd).to_degrees(); let own = if r < 0.0 { -1.0 } else { 1.0 };
    if d > 6.0 && r.abs() <= (d - 6.0) * 0.6 || d > 3.5 && r.abs() < 0.5 { return (Leg::Intercept, if r.abs() < 0.2 { course } else { course - own * 30.0 }) }
    if d >= 14.0 { return (Leg::Base, to(12.0, 0.0)) } if d >= 10.5 { return (Leg::Base, course - own * 90.0) } (Leg::Downwind, to(13.0, side * r.abs().max(6.0)))
}

type Then = Box<dyn FnOnce(&mut Mind) + Send + Sync>;
struct Item { pause: f64, voice: Voice, words: Words, then: Option<Then> }
#[derive(Default, Clone, Copy)] struct Told { entered: bool, departed: bool, landed: bool }

pub struct Mind {
    pub call: Call, /// Its type as crews say it, and half its span.
    pub kind: &'static str, pub half: f64, airliner: bool, need: (f64, f64), pub phase: Phase, pub place: Option<Arc<Place>>, /// The field whose taxiways are needed; whoever runs this brings them.
    pub wants: Option<usize>,
    pub runway: Option<End>, pub route: Option<Arc<Route>>, /// Metres of the way that may be used, and how far along the aircraft is.
    pub allowed: f64, along: f64, pub push: bool, pub face: Option<f64>, stand: Option<usize>, pushed: bool, qnh_known: bool,
    queue: VecDeque<Item>, quiet: f64, last: Option<(Voice, Words, Words)>, known: HashSet<(usize, Voice)>, menu: bool, near: Vec<(usize, f64)>, pending: Option<usize>, /// The airport and runway the flight was begun on.
    chosen: Option<(String, String)>,
    told: Told, reason: Option<u8>, leg: Option<(Leg, f64)>, side: f64, since: f64, patience: u8, again: bool, handed: bool, welcomed: bool, astray: f64, climbing: f64, air: bool, fresh: bool, was: Option<(f64, f64)>, tick: f64, flow: Option<Flow>, pub voice: Voice,
    /// Seconds until a flight that was put back to its beginning is looked at again; the runway the player rolls off with permission; whether he has landed here; where his stand is, and whether one leaves it only tail first.
    rest: f64, leaving: Option<usize>, came: bool, spot: Option<(f64, f64)>, nosed: bool,
    /// The player has called mayday; seconds to circle, and why; whether the wind has been told on this approach.
    pub mayday: bool, hold: f64, why: Wait, gust: bool, /// Where the flight is meant to go, what has been agreed about it, and a destination the player has just chosen on the radio.
    pub plan: common::radio::FlightPlan, pub trip: Trip, pub filed: Option<usize>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)] enum Wait { #[default] Busy, Alarm, Wind, Asked }
/// How somebody says where he is: north, east, south or west of the field.
fn miles(a: (f64, f64), b: (f64, f64)) -> (f64, Words) { let (d, h) = geo::distance_bearing(a, b); ((d / NM).round(), words::quarter(h)) }
const RUNWAYS: [&str; 12] = ["runway0", "runway1", "runway2", "runway3", "runway4", "runway5", "runway6", "runway7", "runway8", "runway9", "runway10", "runway11"]; const INBOUND: [&str; 3] = ["inbound0", "inbound1", "inbound2"]; const DIVERT: [&str; 3] = ["divert0", "divert1", "divert2"];

impl Mind {
    /// `takeoff_m` is what the aircraft needs at sea level.
    pub fn new(call: Call, airliner: bool, takeoff_m: f64) -> Self {
        Self { call, kind: "A320", half: 17.1, airliner, need: if airliner { (takeoff_m * 1.05, 1_600.0) } else { (takeoff_m * 1.4, takeoff_m * 1.2) }, phase: Phase::Parked, place: None, wants: None, runway: None, route: None, allowed: 0.0, along: 0.0, push: false, face: None, stand: None, pushed: false, qnh_known: false, queue: default(), quiet: 0.0, last: None, known: default(), menu: false, near: vec![], pending: None, chosen: None,
            told: default(), reason: None, leg: None, side: 0.0, since: 0.0, patience: 0, again: false, handed: false, welcomed: false, astray: 0.0, climbing: 0.0, air: false, fresh: true, was: None, tick: 0.0, flow: None, voice: Voice::Ground, rest: 0.0, leaving: None, came: false, spot: None, nosed: false, mayday: false, hold: 0.0, why: Wait::Busy, gust: false, plan: default(), trip: default(), filed: None }
    }
    fn need(&self, landing: bool) -> Need { Need { airliner: self.airliner, long_m: if landing { self.need.1 } else { self.need.0 } } }
    pub fn controlled(&self) -> bool { !self.fresh && self.place.as_ref().is_some_and(|p| towered(p.a)) && self.phase != Phase::Free }
    /// Whom the pilot listens to.
    pub fn tuned(&self) -> Voice { self.voice }
    pub fn talking(&self) -> bool { !self.queue.is_empty() || self.quiet > 0.0 }
    /// Who the radio is tuned to; empty where nobody would answer.
    pub fn station(&self) -> String { if self.controlled() { self.office(self.voice, true) } else { String::new() } }
    #[cfg(test)] pub fn speak_with(&mut self, v: Voice) { self.voice = v }
    #[cfg(test)] pub fn flow(&self) -> Option<Flow> { self.flow }
    /// Forgets where the aircraft was, so that a leap in a test is not a new flight.
    #[cfg(test)] pub fn look(&mut self, _: &Seen) { self.was = None }
    fn office(&self, v: Voice, number: bool) -> String {
        let Some(p) = &self.place else { return String::new() }; let a = p.a; if !towered(a) { return format!("{} Traffic", name(a)) }
        match v { Voice::Information => format!("{} Information", name(a)), Voice::Ground => format!("{} {}", name(a), if self.trip.delivery { "Delivery" } else { "Ground" }), Voice::Approach if self.trip.centre.is_some() => self.trip.centre.unwrap_or_default().into(), Voice::Approach => format!("{} {}", approach_name(a), if matches!(self.phase, Phase::Climb | Phase::Away) && !self.again { "Departure" } else { "Approach" }), _ if number => format!("{} Tower {:.3}", name(a), a.frequency), _ => format!("{} Tower", name(a)) }
    }
    /// The one who speaks to aircraft on the ground here.
    fn floor(&self) -> Voice { if self.place.as_ref().is_some_and(|p| has_ground(p.a)) { Voice::Ground } else { Voice::Tower } }
    fn known(&self, v: Voice) -> bool { self.place.as_ref().is_some_and(|p| self.known.contains(&(p.k, v))) }
    fn cs(&self, v: Voice) -> Words { if self.known(v) { self.call.short.clone() } else { self.call.long.clone() } }
    fn rwy(&self) -> Words { self.place.as_ref().zip(self.runway).map_or(Words::default(), |(p, e)| words::runway(runway_name(p.a, e))) }
    fn wind(seen: &Seen) -> Words { let w = seen.sky.wind; words::wind(w.0 + seen.variation, w.1, w.2) }

    fn put(&mut self, pause: f64, voice: Voice, words: Words, then: Option<Then>) { self.queue.push_back(Item { pause, voice, words, then }) }
    /// One exchange: the pilot calls, the controller answers, the pilot reads back. `{cs}` is put in here; `then` happens when the controller has spoken.
    fn talk(&mut self, v: Voice, pilot: Option<Words>, answer: Words, back: bool, then: impl FnOnce(&mut Mind) + Send + Sync + 'static) {
        let first = !self.known(v); let cs = self.cs(v); let asked = pilot.is_some();
        if let Some(w) = pilot { let hail = Words::new(self.office(v, false), ""); let w = fill(if first { "{s}, {cs}, {w}" } else { "{w}, {cs}" }, &[("s", &hail), ("cs", &cs), ("w", &w)]); self.put(0.3, Voice::Pilot, Words::new(w.text, ""), None) }
        let said = fill(if first { "{cs}, good day, {a}" } else { "{cs}, {a}" }, &[("cs", &cs), ("a", &answer)]);
        let (keep, own) = (answer.clone(), cs); self.put(if asked { 1.3 } else { 0.0 }, v, said, Some(Box::new(move |m| { m.last = Some((v, own, keep)); m.trip.pace = 0.0; if let Some(p) = &m.place { let k = p.k; m.known.insert((k, v)); } m.voice = v; then(m) })));
        if back { let w = fill("{a}, {cs}", &[("a", &Words::new(read_back(&answer.text), "")), ("cs", &self.call.short)]); self.put(0.8, Voice::Pilot, Words::new(w.text, ""), None) }
    }
    fn go(&mut self, p: Phase) { if self.phase != p { self.phase = p; self.since = 0.0; self.reason = None; self.menu = false; self.trip.filing = false; if p != Phase::Parked { self.trip.delivery = false } } }
    fn best(&self, seen: &Seen, landing: bool) -> Option<End> { let p = self.place.as_ref()?; runways(p.a, (seen.sky.wind.0, seen.sky.wind.1), self.need(landing), landing, self.flow).first().copied() }
    /// Miles before the start of the runway in use, and to the right of its line.
    fn before(&self, seen: &Seen) -> Option<(f64, f64)> { let p = self.place.as_ref()?; let (d, r) = p.before(self.runway?, p.local(seen.at)); Some((d / NM, r / NM)) }
    fn set_route(&mut self, r: Option<Route>) { self.along = 0.0; self.astray = 0.0; self.allowed = r.as_ref().map_or(0.0, |r| r.stops.first().map_or(r.total, |s| s.0)); self.route = r.map(Arc::new) }
    /// Where the wait for the runway in use is, metres still to go; nothing if no way is known.
    fn to_line(&self) -> Option<f64> { let (r, e) = (self.route.as_ref()?, self.runway?); r.stops.iter().rev().find(|s| s.1 == e.0).map(|s| s.0 - self.along) }

    /// The runway the player chose here before the flight; one of the same name elsewhere means nothing.
    fn picked(&self, icao: &str) -> Option<String> { self.chosen.as_ref().filter(|c| c.0 == icao).map(|c| c.1.clone()) }
    fn sit(&mut self, stand: Option<usize>) { let p = self.place.clone(); self.stand = stand; self.spot = stand.zip(p.as_ref()).and_then(|(s, p)| p.a.places().get(s).map(|s| (s.lat, s.lon))); self.nosed = stand.zip(p).is_some_and(|(s, p)| p.nose_in(s, self.airliner)) }
    /// The player starts again from the beginning: everything said and allowed is forgotten, and nothing is thought until the aircraft stands there.
    pub fn restart(&mut self) { self.fresh = true; self.rest = 0.4; self.tick = 0.0; self.queue.clear(); self.quiet = 0.0; (self.push, self.face, self.pending, self.was) = (false, None, None, None); self.set_route(None) }
    /// The flight begins, or has been put back to where it began.
    fn begin(&mut self, seen: &Seen, start: &Start) {
        let Some(p) = self.place.clone().filter(|p| self.wants == Some(p.k)) else { return }; self.fresh = false; (self.leaving, self.came) = default(); (self.mayday, self.hold, self.gust) = default(); self.trip = default(); self.filed = None; self.queue.clear(); self.quiet = 0.0; self.known.clear(); self.reason = None; (self.last, self.told, self.route, self.leg, self.runway) = (None, default(), None, None, None); (self.push, self.pushed, self.again, self.handed, self.welcomed, self.qnh_known, self.menu) = default(); self.face = None; self.pending = None; self.side = 0.0; self.patience = 0; self.air = !seen.on_ground;
        self.chosen = match start { Start::Runway { airport, runway } | Start::Final { airport, runway, .. } => Some((airport.clone(), runway.clone())), _ => None }; let picked = self.picked(&p.a.icao); self.flow = flow(p.a, picked.as_deref(), seen.sky.aloft.0, seen.sky.aloft.1);
        let named = |n: &str| p.a.runways.iter().enumerate().find_map(|(l, r)| if r.names.0 == n { Some((l, 0)) } else if r.names.1 == n { Some((l, 1)) } else { None });
        if seen.on_ground {
            let at = p.local(seen.at); self.voice = self.floor(); self.sit(p.stand_at(at));
            if let Some(l) = p.on_runway(at) { let e = named(picked.as_deref().unwrap_or("")).filter(|e| e.0 == l).unwrap_or_else(|| { let h = p.a.runways[l].heading(0); (l, ((seen.heading - h).to_radians().cos() < 0.0) as usize) }); self.runway = Some(e); self.voice = Voice::Tower; self.phase = Phase::Lined(false) } else { self.phase = Phase::Parked; self.trip.delivery = self.airliner && has_ground(p.a) }
        } else if let Start::Final { runway, nm, .. } = start && let Some(e) = named(runway) && towered(p.a) { self.runway = Some(e); self.voice = if self.airliner && *nm > 5.0 { Voice::Approach } else { Voice::Tower }; self.phase = Phase::Final } else { self.phase = Phase::Free }
        self.since = 0.0;
    }

    /// One moment. Gives what is said in it.
    pub fn step(&mut self, seen: &Seen, start: &Start) -> Vec<Say> {
        if self.was.is_some_and(|w| geo::distance_bearing(w, seen.at).0 > 600.0) { self.restart() } self.was = Some(seen.at); if self.rest > 0.0 { self.rest -= seen.dt; return vec![] }
        self.tick -= seen.dt; if self.tick <= 0.0 { self.tick = 1.0; self.look_round(seen, start) }
        if self.fresh { self.begin(seen, start); if self.fresh { return vec![] } } self.since += seen.dt; self.trip.pace += seen.dt;
        if self.air && matches!(self.phase, Phase::Climb | Phase::Away) && self.trip.level > 0.0 { let off = if self.trip.down { self.trip.level - seen.alt_ft } else { seen.alt_ft - self.trip.level }; self.trip.bust = if off > 400.0 || self.trip.bust < 0.0 { self.trip.bust + seen.dt } else { 0.0 } }
        let mut out = vec![]; self.quiet -= seen.dt;
        if self.quiet <= 0.0 && let Some(first) = self.queue.front_mut() { first.pause -= seen.dt; if first.pause <= 0.0 { let i = self.queue.pop_front().unwrap(); self.quiet = if i.voice == Voice::Information { 4.0 } else { i.words.seconds() }; let station = if i.voice == Voice::Pilot { self.call.short.text.clone() } else { self.office(i.voice, false) }; if let Some(t) = i.then { t(self) } out.push(Say { voice: i.voice, station, text: words::big(&i.words.text), spoken: i.words.spoken }) } }
        self.watch(seen); if self.queue.is_empty() && self.quiet <= 0.0 { self.decide(seen) }
        out
    }
    /// Which fields are near, and which one's taxiways are needed.
    fn look_round(&mut self, seen: &Seen, start: &Start) {
        let mut all: Vec<(usize, f64)> = airports().iter().enumerate().map(|(k, a)| (k, geo::distance_bearing(seen.at, (a.lat, a.lon)).0)).collect(); all.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.near = all.iter().copied().filter(|&(k, d)| d < 100_000.0 && towered(&airports()[k]) && self.fits(k)).take(3).collect();
        let here = if self.fresh && let Start::Final { airport, .. } | Start::Runway { airport, .. } | Start::Stand { airport, .. } = start { airports().iter().position(|a| a.icao == *airport) } else { all.first().map(|a| a.0) };
        if let Some(k) = self.pending { self.wants = Some(k) } else if self.fresh || self.phase == Phase::Free && self.queue.is_empty() { self.wants = here }
        // Landed or carried somewhere else.
        else if seen.on_ground && let (Some(k), Some(p)) = (here, &self.place) && p.k != k && airports()[k].near(seen.at.0, seen.at.1) { self.wants = Some(k); self.phase = Phase::Free }
        if let Some(p) = &self.place && self.wants != Some(p.k) && self.phase == Phase::Free { self.route = None; self.runway = None }
    }
    /// The taxiways that were wanted have come.
    pub fn settle(&mut self, p: Arc<Place>, seen: &Seen) { self.flow = flow(p.a, self.picked(&p.a.icao).as_deref(), seen.sky.aloft.0, seen.sky.aloft.1); self.runway = None; self.route = None; self.place = Some(p); self.sit(None); if self.phase == Phase::Free && seen.on_ground && !self.fresh { self.phase = Phase::Rolled; self.voice = Voice::Tower; self.welcomed = true; self.came = true } }

    /// Things that happen whether anybody speaks or not: wheels leave the ground or meet it, somebody rolls where he may not.
    fn watch(&mut self, seen: &Seen) {
        let Some(p) = self.place.clone() else { return }; let at = p.local(seen.at); let over = p.on_runway(at); let control = towered(p.a); if over != self.leaving { self.leaving = None }
        if let Some(r) = &self.route { let (s, off) = r.progress(at, self.along); self.along = s; self.astray = if off > 60.0 && seen.gs_kt > 2.0 { self.astray + seen.dt } else if off < 40.0 { 0.0 } else { self.astray } }
        if self.phase == Phase::Free && self.pending.is_some_and(|k| k == p.k) { self.pending = None; self.arrive(seen) }
        if !seen.on_ground && seen.agl_ft > 35.0 && !self.air {
            self.air = true; (self.push, self.pushed, self.face, self.stand, self.welcomed, self.handed) = (false, false, None, None, false, false); self.sit(None); self.set_route(None);
            if !control { self.go(Phase::Free) } else {
                let fine = matches!(self.phase, Phase::Off | Phase::Rolled | Phase::Land(_)); if self.runway.is_none() { self.runway = self.best(seen, false) } if !matches!(self.phase, Phase::Land(_)) { self.go(Phase::Climb) } if self.phase == Phase::Climb { self.again = false }
                if !fine && !self.told.departed { self.told.departed = true; self.queue.clear(); self.talk(Voice::Tower, None, plain("you departed without clearance, continue climb"), false, |_| {}) }
            }
        }
        if seen.on_ground && self.air {
            self.air = false; let allowed = self.phase == Phase::Land(true) || self.mayday; self.gust = false; let there = p.a.near(seen.at.0, seen.at.1);
            if there { if let Some(l) = over && self.runway.is_none_or(|e| e.0 != l) { self.runway = Some((l, ((seen.heading - p.a.runways[l].heading(0)).to_radians().cos() < 0.0) as usize)) }
                self.queue.clear(); self.trip = default(); self.welcomed = false; self.came = true; self.go(Phase::Rolled); self.voice = Voice::Tower; self.pending = None;
                if control && !allowed && over.is_some() && !self.told.landed { self.told.landed = true; self.welcomed = !has_ground(p.a); self.talk(Voice::Tower, None, plain("you landed without clearance, vacate the runway"), false, |_| {}) } }
        }
        if control && seen.on_ground && seen.gs_kt > 2.0 && !self.told.entered && let Some(l) = over && self.leaving != Some(l) && matches!(self.phase, Phase::Parked | Phase::Push | Phase::Out | Phase::Waiting | Phase::In) {
            let crossing = self.route.as_ref().is_some_and(|r| r.stops.iter().any(|s| s.1 == l && s.0 < self.allowed - 1.0)); if !crossing { self.told.entered = true; self.queue.clear(); self.talk(Voice::Tower, None, plain("you are on the runway without clearance, hold position"), false, |_| {}) }
        }
        // The last moment to send somebody round again.
        if let Phase::Land(_) = self.phase && self.air && !self.mayday && let (Some((d, _)), Some(e)) = (self.before(seen), self.runway) && d < 1.0 && d > 0.15 && self.queue.iter().all(|i| i.voice == Voice::Pilot || i.then.is_none()) {
            let ahead = match p.taken(e, seen.planes) { Some(Taken::On) => true, Some(Taken::Final(f)) => f < d * NM - 200.0, _ => false };
            if ahead { self.queue.clear(); self.quiet = 0.0; let up = self.up(seen); self.talk(Voice::Tower, None, fill("go around, I say again, go around, climb straight ahead {alt}", &[("alt", &up)]), true, |m| { m.again = true; m.go(Phase::Climb) }) }
        }
    }
    /// The height to climb to after a missed landing.
    fn up(&self, seen: &Seen) -> Words { let floor = self.place.as_ref().map_or(0.0, |p| p.a.elevation_m / FT); let _ = seen; words::height(((floor + if self.airliner { 4_000.0 } else { 1_500.0 }) / 500.0).ceil() * 500.0) }

    /// What the controllers do by themselves.
    fn decide(&mut self, seen: &Seen) {
        let Some(p) = self.place.clone() else { return }; if !towered(p.a) { if self.phase == Phase::Rolled && !self.air && p.on_runway(p.local(seen.at)).is_none() { self.go(Phase::Vacated) } return } let at = p.local(seen.at); let nose = way(seen.heading);
        match self.phase {
            Phase::Out | Phase::In => {
                if self.astray > 8.0 { self.astray = 0.0; let r = if self.phase == Phase::Out { self.runway.and_then(|e| p.way_out(at, Some(nose), e, self.need(false))) } else { self.stand.and_then(|s| p.way_in(at, Some(nose), p.a.places()[s])) }; if r.is_some() { self.set_route(r) } }
                self.cross(seen, &p);
                if self.phase == Phase::Out && !self.handed && has_ground(p.a) && self.to_line().is_some_and(|d| d < 170.0 && self.allowed > self.along + d - 5.0) {
                    let w = fill("hold short of runway {r}, contact tower {f}", &[("r", &self.rwy()), ("f", &words::frequency(Some(p.a.frequency)))]); self.talk(Voice::Ground, None, w, true, |m| { m.handed = true; m.voice = Voice::Tower });
                }
                if self.phase == Phase::In && let Some(s) = self.spot { let to = p.local(s);
                    if at.distance(to) < 16.0 && seen.gs_kt < 1.0 { self.came = false; self.set_route(None); self.runway = None; self.pushed = false; self.known.clear(); self.qnh_known = false; self.go(Phase::Parked); self.trip.delivery = self.airliner && has_ground(p.a) }
                    else if at.distance(to) > 60.0 && seen.planes.iter().any(|o| o.on_ground && p.local(o.at).distance(to) < if self.airliner { 33.0 } else { 16.0 }) { self.home(seen, &p, None) } }
            }
            Phase::Waiting => { let near = self.to_line().is_none_or(|d| d < 160.0); self.cross(seen, &p); if near { self.depart(seen, &p, None) } }
            Phase::Lined(true) => { let free = match self.runway.and_then(|e| p.taken(e, seen.planes)) { None => true, Some(Taken::Leaving) => self.since > 45.0, _ => false }; if free { self.clear_off(seen, None) } }
            Phase::Climb if self.air && (self.airliner || self.again) => {
                if self.airliner && seen.agl_ft > 1_500.0 {
                    if self.again { self.talk(Voice::Tower, None, plain("contact approach"), true, |m| { m.voice = Voice::Approach; m.go(Phase::Free) }); self.pending = Some(p.k) }
                    else { self.talk(Voice::Tower, None, plain("contact departure, goodbye"), true, |m| { m.voice = Voice::Approach; m.go(Phase::Away) }); self.departed(seen) }
                } else if !self.airliner && seen.agl_ft > 600.0 { self.join(seen, &p, None) }
            }
            Phase::Away if self.air && self.airliner => self.outbound(seen, &p),
            Phase::Away | Phase::Climb if self.air => if geo::distance_bearing(seen.at, (p.a.lat, p.a.lon)).0 > if self.airliner { 46_000.0 } else { 20_000.0 } { self.farewell() }
            Phase::Led => if seen.alarm && !self.mayday && self.before(seen).is_none_or(|b| b.0 > 6.0) { self.stack(seen, Wait::Alarm, None) } else { self.lead_on(seen, &p) },
            Phase::Hold => {
                let ready = match self.why { Wait::Alarm => !seen.alarm && self.since > 45.0, Wait::Wind => seen.sky.wind.2 < 40.0, _ => self.since > self.hold && !seen.alarm };
                if ready { self.release(seen, &p, None) } else if self.since > self.hold + 200.0 { self.hold = self.since; let w = Words::new(match self.why { Wait::Wind => "the airport is still closed, continue holding or say your alternate", _ => "continue holding, emergency in progress, it will be a few more minutes" }, ""); self.talk(Voice::Approach, None, w, true, |_| {}) }
            }
            Phase::Final => {
                let Some((d, r)) = self.before(seen) else { return }; let close = if self.airliner { 5.5 } else { 1.6 };
                if d > 0.0 && d < close && r.abs() < 0.15 + d * 0.12 { self.report(seen, &p) }
                else if d < -0.3 || self.airliner && (d < 2.0 && r.abs() > 2.0 || r.abs() > 3.0 + d.max(0.0) * 0.6) || d > 40.0 { if self.since > 20.0 { if self.airliner && !valley(p.a) { self.leg = None; self.go(Phase::Led) } else if self.patience < 3 && d < -0.3 && self.since > if r.abs() < 0.3 { 60.0 } else { 400.0 } { self.patience += 1; self.join(seen, &p, None) } } }
            }
            Phase::Land(ok) => {
                let Some((d, _)) = self.before(seen) else { return };
                if !self.gust && self.air && d < 3.2 && d > 1.2 && seen.sky.wind.2 > 22.0 { self.gust = true; let mut w = fill("wind check[, strong gusts on final], {w}", &[("w", &Self::wind(seen))]); w.spoken = Self::wind(seen).spoken; return self.talk(Voice::Tower, None, w, false, |_| {}) }
                // The pilot has made up his own mind and climbs away.
                self.climbing = if self.air && seen.vs_fpm > 600.0 && d < 1.0 { self.climbing + seen.dt } else { 0.0 }; if self.climbing > 4.0 { self.climbing = 0.0; return self.ask("around", seen) } if ok || !self.air || d < 0.1 { return }
                let why = self.in_the_way(seen, &p, d); let new = match why { None => 0, Some(true) => 1, Some(false) => 2 };
                if why.is_none() { let w = fill("{w}, runway {r}, cleared to land", &[("w", &Self::wind(seen)), ("r", &self.rwy())]); self.talk(Voice::Tower, None, w, true, |m| m.go(Phase::Land(true))) }
                else if self.reason != Some(new) { self.reason = Some(new); self.talk(Voice::Tower, None, plain(if new == 1 { "continue approach, traffic on the runway" } else { "continue approach, traffic on final" }), true, |_| {}) }
            }
            Phase::Rolled => {
                if self.runway.is_none_or(|e| { let l = &p.net.lanes[e.0]; let (x, y) = l.along_right(at); y.abs() > p.a.runways[e.0].width_m / 2.0 + 18.0 || x < -40.0 || x > l.length + 40.0 }) { return self.go(Phase::Vacated) }
                if !self.welcomed && seen.gs_kt < 50.0 {
                    self.welcomed = true; let side = self.way_off(seen, &p).map_or(Words::default(), |s| Words::new(s, s));
                    let w = if has_ground(p.a) { fill("welcome, vacate {s} when able, contact ground", &[("s", &side)]) } else { fill("welcome, vacate {s} when able", &[("s", &side)]) }; self.talk(Voice::Tower, None, w, true, |_| {});
                }
            }
            _ => {}
        }
    }
    /// Which side to leave the runway on: where the stands are, if there is a way off ahead.
    fn way_off(&self, seen: &Seen, p: &Place) -> Option<&'static str> {
        let e = self.runway?; let at = p.local(seen.at); let l = &p.net.lanes[e.0]; let s = if e.1 == 0 { 1.0 } else { -1.0 }; let places = p.a.places(); let to = *p.free_stands(at, self.airliner.then_some(self.half), seen.planes).first()?; let side = |q: DVec2| l.along_right(q).1 * s; let want = side(p.local((places[to].lat, places[to].lon))); let here = l.along_right(at).0;
        let off = |right: bool| p.net.mouths.iter().any(|m| m.lane == e.0 && (m.middle - here) * s > 60.0 && (side(p.net.node(m.node)) > 0.0) == right); let right = want > 0.0; if off(right) { Some(if right { "right" } else { "left" }) } else { None }
    }
    /// Who keeps the player from being cleared to land: somebody on the runway, true, or ahead on final, false.
    fn in_the_way(&self, seen: &Seen, p: &Place, d: f64) -> Option<bool> { match self.runway.and_then(|e| p.taken(e, seen.planes)) { Some(Taken::On) => Some(true), Some(Taken::Final(f)) if f < d * NM - 200.0 => Some(false), _ => None } }
    /// Lets the player over a runway that lies across the way, as soon as nobody is on it.
    fn cross(&mut self, seen: &Seen, p: &Place) {
        let Some(r) = self.route.clone() else { return }; let last = if self.phase == Phase::In { None } else { self.runway.map(|e| e.0) }; let own = r.stops.len().wrapping_sub(1);
        let Some((i, &(stop, lane))) = r.stops.iter().enumerate().find(|s| (s.1.0 - self.allowed).abs() < 1.0) else { return }; if last == Some(lane) && i == own || stop - self.along > 220.0 { return }
        let names = &p.a.runways[lane].names; let e = words::runway(if self.flow.is_some_and(|f| f.sign < 0.0) { &names.1 } else { &names.0 }); let v = self.floor();
        if p.crossable(lane, seen.planes) { let next = r.stops.get(i + 1).map_or(r.total, |s| s.0); self.reason = None; self.talk(v, None, fill("cross runway {r}", &[("r", &e)]), true, move |m| m.allowed = next) }
        else if self.reason != Some(9) && stop - self.along < 120.0 { self.reason = Some(9); self.talk(v, None, fill("hold short of runway {r}", &[("r", &e)]), true, |_| {}) }
    }
    /// The answer to somebody who is ready to go.
    fn depart(&mut self, seen: &Seen, p: &Place, asked: Option<Words>) {
        let Some(e) = self.runway else { return }; let must = asked.is_some(); let r = self.rwy();
        match p.taken(e, seen.planes) {
            None => self.clear_off(seen, asked),
            Some(Taken::Leaving) => self.talk(Voice::Tower, asked, fill("runway {r}, line up and wait", &[("r", &r)]), true, |m| { m.open(); m.go(Phase::Lined(true)) }),
            Some(why) => { let n = if why == Taken::On { 1 } else { 2 }; if must || self.reason != Some(n) { let w = fill(if n == 1 { "hold short of runway {r}, traffic on the runway" } else { "hold short of runway {r}, traffic on final" }, &[("r", &r)]); self.talk(Voice::Tower, asked, w, true, move |m| { m.go(Phase::Waiting); m.reason = Some(n) }) } }
        }
    }
    /// The whole way is open, onto the runway.
    fn open(&mut self) { self.allowed = self.route.as_ref().map_or(0.0, |r| r.total) }
    fn clear_off(&mut self, seen: &Seen, asked: Option<Words>) { let mut w = fill("{w}, runway {r}, cleared for take-off", &[("w", &Self::wind(seen)), ("r", &self.rwy())]); if let Some(f) = self.first(seen) { w = fill("{f}, {w}", &[("f", &f), ("w", &w)]) } self.talk(Voice::Tower, asked, w, true, |m| { m.open(); m.go(Phase::Off) }) }
    /// The first call of somebody who wants to land.
    fn arrive(&mut self, seen: &Seen) {
        let Some(p) = self.place.clone() else { return }; self.runway = self.best(seen, true); (self.leg, self.patience, self.side, self.handed) = (None, 0, 0.0, false); let Some(e) = self.runway else { return };
        let (d, q) = miles((p.a.lat, p.a.lon), seen.at); let h = words::height((seen.alt_ft / 500.0).round() * 500.0); let info = words::letter(seen.sky.hours); let again = std::mem::take(&mut self.again);
        if self.mayday { return self.help(seen) }
        let call = if again { plain("going around, request another approach") } else { fill(if d < 1.0 { "overhead the field, {h}, information {i}, inbound for landing" } else { "{d} miles {q}, {h}, information {i}, inbound for landing" }, &[("d", &words::number(d)), ("q", &q), ("h", &h), ("i", &info)]) };
        // Now and then there is a reason to wait first.
        let dice = (seen.sky.hours * 3600.0) as u64 / 7 % 100; let why = if seen.sky.wind.2 >= 42.0 { Some(Wait::Wind) } else if seen.alarm { Some(Wait::Alarm) } else if p.a.major() && dice > 84 && d > 5.0 && !again { Some(Wait::Busy) } else { None };
        if let Some(why) = why { return self.stack(seen, why, Some(call)) }
        if self.airliner && !valley(p.a) { let kind = if p.beams[e.0][e.1] { "ILS" } else { "visual" }; self.talk(Voice::Approach, Some(call), fill(&format!("radar contact, {{q}}, expect {kind} approach runway {{r}}"), &[("q", &words::qnh(seen.sky.qnh)), ("r", &self.rwy())]), true, |m| m.go(Phase::Led)) }
        else { self.join(seen, &p, Some(call)) }
    }
    /// Round and round where one is, until there is room.
    fn stack(&mut self, seen: &Seen, why: Wait, asked: Option<Words>) {
        let v = if self.airliner { Voice::Approach } else { Voice::Tower }; let high = (0..=6).flat_map(|i| (0..8).map(move |k| (k as f64 * 45.0, i as f64 * NM))).filter_map(|(h, m)| { let q = geo::offset(seen.at.0, seen.at.1, h, m); (seen.ground)(q.0, q.1) }).fold(0.0, f64::max) / FT;
        let want = (seen.alt_ft / 500.0).round() * 500.0; let h = words::height(want.max(((high + 1_000.0) / 500.0).ceil() * 500.0)); self.hold = if why == Wait::Asked { 240.0 } else { 150.0 }; let minutes = (self.hold / 60.0).ceil().max(3.0) as u32;
        let reason = match why { Wait::Alarm => "emergency in progress ahead of you, ", Wait::Wind => "the airport is closed, the wind is above limits, ", Wait::Busy => "there is traffic ahead of you, ", Wait::Asked => "approved, " };
        let how = if self.airliner { "hold at your present position, right turns" } else { "make orbits to the right where you are" }; let end = if why == Wait::Wind { "say if you want to divert".to_string() } else { format!("expect approach in {minutes} minutes") };
        self.talk(v, asked, Words::new(format!("{reason}{how}, {}, {end}", h.text), ""), true, move |m| { m.why = why; m.leg = None; m.go(Phase::Hold) })
    }
    fn release(&mut self, seen: &Seen, p: &Place, asked: Option<Words>) {
        if self.airliner && !valley(p.a) { let e = self.runway; let kind = if e.is_some_and(|e| p.beams[e.0][e.1]) { "ILS" } else { "visual" }; let mut w = fill(&format!("[leave the hold, ]expect {kind} approach runway {{r}}"), &[("r", &self.rwy())]); if asked.is_some() { w.text = format!("roger, {}", w.text) } self.talk(Voice::Approach, asked, w, true, |m| { m.leg = None; m.side = 0.0; m.go(Phase::Led); m.since = 10.0 }) } else { self.join(seen, p, asked) }
    }
    /// What the pilot has to report, for the call and for the controllers' answer.
    fn distress(seen: &Seen) -> &'static str { match seen.faults.iter().min_by_key(|f| match f { Fault::Fire => 0, Fault::Engine => 1, Fault::Leak => 2, Fault::Electrics => 3, Fault::Birds => 4, Fault::Gear => 5, Fault::Brakes => 6 }) { Some(Fault::Fire) => "engine fire", Some(Fault::Engine) => "engine failure", Some(Fault::Leak) => "we are losing fuel", Some(Fault::Electrics) => "electrical failure", Some(Fault::Birds) => "bird strike", Some(Fault::Gear) => "landing gear problem", Some(Fault::Brakes) => "brake failure", None => "we have an emergency on board" } }
    /// Everything else waits: the nearest suitable runway, the way there, and the clearance at once.
    fn help(&mut self, seen: &Seen) {
        let Some(p) = self.place.clone() else { return }; self.mayday = true; self.queue.clear(); self.quiet = 0.0; self.menu = false; self.runway = self.best(seen, true);
        let call = Words::new(format!("mayday, mayday, mayday, {}, request immediate landing", Self::distress(seen)), ""); let v = if self.voice == Voice::Approach { Voice::Approach } else { Voice::Tower };
        let Some(e) = self.runway else { return }; let to = p.a.runways[e.0].ends[e.1]; let (d, h) = geo::distance_bearing(seen.at, (to.0, to.1)); let by = (h - seen.heading + 540.0).rem_euclid(360.0) - 180.0; let head = words::heading(h + seen.variation); let miles = (d / NM).round();
        let point = if d < 2.0 * NM { String::new() } else if by.abs() < 8.0 { format!("the field is straight ahead, {miles:.0} miles, ") } else { format!("turn {} heading {}, {miles:.0} miles to the field, ", if by < 0.0 { "left" } else { "right" }, head.text) };
        let w = Words::new(format!("roger mayday, {point}all runways are yours, {}, cleared to land runway {}, the fire service is on its way", Self::wind(seen).text, self.rwy().text), ""); self.talk(v, Some(call), w, true, move |m| { m.voice = Voice::Tower; m.go(Phase::Land(true)) })
    }
    /// Small aircraft, and everybody between mountains, find their own way into the circuit.
    fn join(&mut self, seen: &Seen, p: &Place, call: Option<Words>) {
        if self.runway.is_none() { self.runway = self.best(seen, true) } let Some((d, r)) = self.before(seen) else { return }; let side = if r < 0.0 { "left" } else { "right" };
        let how = if d > 2.0 && r.abs() < d * 0.6 { "make straight-in approach".to_string() } else if d > 0.7 { format!("join {side} base") } else { format!("join {side} downwind") }; let v = if self.airliner { Voice::Approach } else { Voice::Tower };
        let w = fill(&format!("{}{how} runway {{r}}, report final", if call.is_some() { "{q}, " } else { "" }), &[("q", &words::qnh(seen.sky.qnh)), ("r", &self.rwy())]); let _ = p; self.talk(v, call, w, true, |m| { m.again = false; m.go(Phase::Final); m.since = 0.0 })
    }
    /// Headings and heights, one at a time, until the aircraft meets the line of the runway.
    fn lead_on(&mut self, seen: &Seen, p: &Place) {
        let (Some((d, r)), Some(e)) = (self.before(seen), self.runway) else { return }; let run = &p.a.runways[e.0]; let course = run.heading(e.1); let floor = p.a.elevation_m / FT;
        if self.side == 0.0 { self.side = if r.abs() > 1.5 { r.signum() } else {
            // Round the side with the lower ground.
            let high = |s: f64| (0..6).filter_map(|i| { let q = geo::offset(run.ends[e.1].0, run.ends[e.1].1, course + 180.0, i as f64 * 3.0 * NM); let q = geo::offset(q.0, q.1, course + 90.0 * s, 6.0 * NM); (seen.ground)(q.0, q.1) }).fold(0.0, f64::max); if high(1.0) > high(-1.0) + 150.0 { -1.0 } else { 1.0 } } }
        let (mut leg, to) = lead(d, r, self.side, course); if let Some((was, _)) = self.leg && leg < was && !(was == Leg::Base && d < 9.0) { leg = was }
        let turn = |a: f64, b: f64| (a - b + 540.0).rem_euclid(360.0) - 180.0; let (new, old) = (self.leg.is_none_or(|l| l.0 != leg), self.leg.map_or(to, |l| l.1));
        // A new leg is told at once, a better heading now and then, and one that is not flown three times at most.
        let drift = turn(to, old).abs() > 14.0 && self.since > 40.0; let deaf = turn(seen.heading, old).abs() > 25.0 && self.since > 60.0 && self.patience < 3; if !(new && self.since > 4.0 || drift || deaf) { return }
        if deaf && !new { self.patience += 1 } let to = if leg == Leg::Base && drift && !new { lead(d, r, self.side, course).1 } else { to };
        // Never lower than a thousand feet above the ground that lies ahead, more among high mountains.
        let high = (0..=8).flat_map(|i| [-25.0, 0.0, 25.0].map(move |s| (i as f64 * 1.6 * NM, s))).filter_map(|(m, s)| { let q = geo::offset(seen.at.0, seen.at.1, to + s, m); (seen.ground)(q.0, q.1) }).fold(0.0, f64::max) / FT; let safe = high + if high > 3_000.0 { 2_000.0 } else { 1_000.0 };
        let want = (floor + if leg == Leg::Downwind { 4_000.0 } else { 3_000.0 }).max(if leg == Leg::Intercept { high + 1_000.0 } else { safe }); let want = (want / 500.0).ceil() * 500.0; let h = words::height(want); let level = if seen.alt_ft > want + 250.0 { "descend {h}" } else if seen.alt_ft < want - 250.0 { "climb {h}" } else { "maintain {h}" };
        let (by, head) = (turn(to, seen.heading), words::heading(to + seen.variation)); let point = if by.abs() < 8.0 { "fly heading {t}" } else if by < 0.0 { "turn left heading {t}" } else { "turn right heading {t}" };
        self.since = 0.0; self.leg = Some((leg, to)); let kind = if p.beams[e.0][e.1] { "ILS" } else { "visual" }; let parts = [("t", &head), ("h", &h), ("r", &self.rwy())];
        if leg == Leg::Intercept { let level = if level.starts_with('m') { String::new() } else { format!("{level}, ") }; let w = fill(&format!("{point}, {level}cleared {kind} approach runway {{r}}, report final"), &parts); self.talk(Voice::Approach, None, w, true, |m| m.go(Phase::Final)) }
        else { let w = fill(&format!("{point}, {level}"), &parts); self.talk(Voice::Approach, None, w, true, |_| {}) }
    }
    /// The call on final, and the change to the tower that comes with it.
    fn report(&mut self, seen: &Seen, p: &Place) {
        let r = self.rwy(); let on = fill("final runway {r}", &[("r", &r)]);
        if self.voice != Voice::Tower { self.talk(Voice::Approach, Some(fill("established, final runway {r}", &[("r", &r)])), fill("contact tower {f}", &[("f", &words::frequency(Some(p.a.frequency)))]), true, |m| m.voice = Voice::Tower) }
        let d = self.before(seen).map_or(5.0, |b| b.0); let why = self.in_the_way(seen, p, d); let wind = Self::wind(seen);
        if why.is_none() && self.voice == Voice::Tower { self.talk(Voice::Tower, Some(on), fill("{w}, runway {r}, cleared to land", &[("w", &wind), ("r", &r)]), true, |m| m.go(Phase::Land(true))) }
        else { self.talk(Voice::Tower, Some(on), fill("continue approach runway {r}, {w}", &[("w", &wind), ("r", &r)]), true, |m| m.go(Phase::Land(false))) }
    }
    /// To a free stand, over the taxiways.
    fn home(&mut self, seen: &Seen, p: &Arc<Place>, asked: Option<Words>) {
        let at = p.local(seen.at); let nose = way(seen.heading); let places = p.a.places(); let free = p.free_stands(at, self.airliner.then_some(self.half), seen.planes); let found = free.iter().take(8).find_map(|&s| Some((s, p.way_in(at, Some(nose), places[s])?)));
        let (stand, route) = match found { Some((s, r)) => (Some(s), Some(r)), None => (free.first().copied(), None) }; let green = if route.is_some() { ", follow the greens" } else { "" }; let v = self.floor();
        let w = match stand.and_then(|s| p.stand_number(s)) { Some(n) => fill(&format!("taxi to stand {{n}}{green}"), &[("n", &words::number(n))]), None => plain(&format!("taxi to parking{green}")) };
        self.leaving = p.on_runway(at); self.talk(v, asked, w, true, move |m| { m.sit(stand); m.set_route(route); m.go(Phase::In) })
    }
    fn taxi(&mut self, seen: &Seen, p: &Arc<Place>, asked: Option<Words>) {
        if self.runway.is_none() { self.runway = self.best(seen, false) } let Some(e) = self.runway else { return }; let at = p.local(seen.at); let nose = if self.stand.is_some_and(|s| p.nose_in(s, self.airliner)) && !self.pushed { None } else { Some(way(seen.heading)) };
        let route = p.way_out(at, nose, e, self.need(false)); let w = fill(&format!("taxi to holding point runway {{r}}{}{}", if route.is_some() { ", follow the greens" } else { "" }, if self.qnh_known { "" } else { ", {q}" }), &[("r", &self.rwy()), ("q", &words::qnh(seen.sky.qnh))]); let v = self.floor();
        self.leaving = p.on_runway(at); self.talk(v, asked, w, true, move |m| { m.came = false; m.push = false; m.face = None; m.qnh_known = true; m.handed = false; m.set_route(route); m.go(Phase::Out) })
    }

    /// What may be asked for now.
    pub fn choices(&self, seen: &Seen) -> Vec<Choice> {
        let mut out: Vec<Choice> = vec![]; let mut add = |id: &'static str, words: String| out.push(Choice { id, words }); let Some(p) = &self.place else { return out };
        if self.fresh || self.talking() || self.pending.is_some() { return out } let r = self.rwy().text;
        if self.air && !self.mayday && (towered(p.a) && self.phase != Phase::Free || !self.near.is_empty()) && !seen.faults.is_empty() { add("mayday", format!("Mayday: {}", Self::distress(seen))) }
        if self.menu { for (i, e) in self.others(seen).into_iter().enumerate().take(8) { add(RUNWAYS[i], format!("Runway {}", runway_name(p.a, e))) } add("back", "Back".into()); return out }
        if self.trip.filing { for (i, (k, d)) in self.reachable().into_iter().enumerate() { add(FILES[i], format!("{} to {} ({:.0} nm)", if self.airliner { "Flight plan" } else { "Fly" }, city(&airports()[k]), d / NM)) } add("back", "Back".into()); return out }
        if !towered(p.a) || self.phase == Phase::Free {
            let near = geo::distance_bearing(seen.at, (p.a.lat, p.a.lon)).0; let alone = !towered(p.a) && near < 25_000.0; let best = self.runway.or_else(|| self.best(seen, self.air)).map_or(String::new(), |e| runway_name(p.a, e).to_string());
            if alone && !self.air { if self.phase == Phase::Vacated { add("say_vacated", "Say that the runway is free".into()) } add("say_taxi", "Say that you taxi out".into()); add("say_off", format!("Say that you take off on runway {best}")); }
            if alone && self.air { add("say_inbound", format!("Tell {} where you are", name(p.a))); add("say_downwind", format!("Say downwind, runway {best}")); add("say_final", format!("Say final, runway {best}")); add("say_leaving", "Say that you leave the area".into()) }
            if self.air { for (i, (k, d)) in self.near.iter().enumerate() { let a = &airports()[*k]; add(INBOUND[i], format!("Call {}, inbound for landing ({:.0} nm)", if self.airliner && !valley(a) { format!("{} Approach", approach_name(a)) } else { format!("{} Tower", name(a)) }, d / NM)) } if towered(p.a) && near < 60_000.0 { add("atis", format!("Weather information for {}", name(p.a))) } }
            return out
        }
        match self.phase {
            Phase::Parked => { if self.trip.squawk.is_none() && !self.came { if let Some(k) = self.goal() { add("clearance", format!("Request {} to {}", if self.airliner { "clearance" } else { "VFR departure" }, city(&airports()[k]))) } add("file", if self.goal().is_some() { "Change the destination ..." } else { "File a flight plan ..." }.into()) } if self.wants_push() { add("push", "Request start-up and push back".into()) } add("taxi", "Request taxi".into()) }
            Phase::Push => { add("taxi", "Request taxi".into()); add("cancel", "Cancel the push back".into()) }
            Phase::Out => { add("ready", format!("Ready for departure, runway {r}")); add("stand", "Request return to a stand".into()) }
            Phase::Waiting | Phase::Lined(true) | Phase::Off => if !self.air { add("cancel", "Cancel the departure".into()) },
            Phase::Lined(false) => { add("ready", format!("Ready for departure, runway {r}")); add("stand", "Request taxi to a stand".into()) }
            Phase::Climb | Phase::Away => { if self.phase == Phase::Away && self.airliner { if let Some(k) = self.goal() { add("direct", format!("Request direct {}", city(&airports()[k]))); add("higher", "Request higher".into()); add("lower", "Request lower".into()) } } add("return", "Request return for landing".into()); add("leave", "Leave the frequency".into()) }
            Phase::Led => { add("cancel", "Cancel the approach".into()); add("hold", "Request to hold".into()) }
            Phase::Hold => { add("enough", "Request approach now".into()); add("cancel", "Cancel the approach".into()) }
            Phase::Final => { add("final", format!("Report final, runway {r}")); add("around", "Going around".into()); add("cancel", "Cancel the approach".into()) }
            Phase::Land(_) => add("around", "Going around".into()),
            // Whoever stays on the runway, or stands at its far end, still has somebody to ask.
            Phase::Rolled => if seen.gs_kt < 30.0 { add("stand", "Request taxi to a stand".into()); add("taxi", "Request taxi for another departure".into()) },
            Phase::Vacated => { add("stand", if self.came { "Runway vacated, request taxi to a stand" } else { "Request taxi to a stand" }.into()); add("taxi", if self.came { "Request taxi for another departure" } else { "Request taxi for departure" }.into()) }
            Phase::In => { add("taxi", "Request taxi for departure".into()) }
            Phase::Free => {}
        }
        if self.air && matches!(self.phase, Phase::Led | Phase::Final | Phase::Hold | Phase::Land(_)) { for (i, (k, d)) in self.near.iter().enumerate() { if *k != p.k { add(DIVERT[i], format!("Divert to {} ({:.0} nm)", name(&airports()[*k]), d / NM)) } } if seen.faults.is_empty() && !self.mayday { add("mayday", "Declare an emergency".into()) } }
        if matches!(self.phase, Phase::Parked | Phase::Out | Phase::Led | Phase::Final) && !self.others(seen).is_empty() { add("other", "Request a different runway".into()) }
        if !matches!(self.phase, Phase::Land(_) | Phase::Rolled | Phase::Off) { add("atis", "Weather information".into()) } if self.last.is_some() { add("again", "Say again".into()) }
        out
    }
    fn wants_push(&self) -> bool { !self.pushed && self.nosed }
    /// Every other direction one could use at all.
    fn others(&self, seen: &Seen) -> Vec<End> { let landing = matches!(self.phase, Phase::Led | Phase::Final); let own = self.runway.or_else(|| self.best(seen, landing)); let Some(p) = &self.place else { return vec![] }; runways(p.a, (seen.sky.wind.0, seen.sky.wind.1), self.need(landing), landing, None).into_iter().filter(|e| Some(*e) != own).collect() }
    /// The tug has let go, or the aircraft has been rolled off its stand.
    pub fn off_the_stand(&mut self) { self.pushed = true; self.push = false }
    pub fn left_stand(&self, seen: &Seen) -> bool { !self.pushed && self.spot.is_some_and(|s| geo::distance_bearing(seen.at, s).0 > 30.0) }
    /// The way that is allowed, for the lights on the ground.
    pub fn way(&self) -> Vec<(f64, f64)> { let (Some(r), Some(p)) = (&self.route, &self.place) else { return vec![] }; r.until(self.allowed).into_iter().map(|q| p.net.lat_lon(q)).collect() }

    /// The player has chosen something.
    pub fn ask(&mut self, id: &str, seen: &Seen) {
        let Some(p) = self.place.clone() else { return }; let v = self.floor(); let r = self.rwy();
        if let Some(i) = RUNWAYS.iter().position(|x| *x == id) { let list = self.others(seen); self.menu = false; if let Some(&e) = list.get(i) { self.change(seen, &p, e) } return }
        if let Some(i) = INBOUND.iter().position(|x| *x == id) { if let Some(n) = self.near.get(i) { self.pending = Some(n.0); self.wants = Some(n.0) } return }
        if let Some(i) = DIVERT.iter().position(|x| *x == id) { let Some(&(k, _)) = self.near.get(i) else { return }; let a = &airports()[k]; let (d, h) = geo::distance_bearing(seen.at, (a.lat, a.lon)); let by = (h - seen.heading + 540.0).rem_euclid(360.0) - 180.0; let turn = if by.abs() < 8.0 { "fly" } else if by < 0.0 { "turn left" } else { "turn right" }; let v = self.voice;
            let w = Words::new(format!("roger, {turn} heading {}, {:.0} miles to {}, they expect you, goodbye", words::heading(h + seen.variation).text, d / NM, name(a)), ""); return self.talk(v, Some(Words::new(format!("request diversion to {}", name(a)), "")), w, true, move |m| { m.pending = Some(k); m.wants = Some(k); m.go(Phase::Free) }) }
        if let Some(i) = FILES.iter().position(|x| *x == id) { let Some(&(k, _)) = self.reachable().get(i) else { return }; self.plan = clearance::file(p.a, &airports()[k], self.airliner, self.plan.filed + 1); self.filed = Some(k); self.trip.filing = false; return self.clear(seen, &p) }
        if matches!(id, "push" | "taxi") && self.nag(id == "taxi") { return }
        match id {
            "clearance" => self.clear(seen, &p), "file" => self.trip.filing = true, "direct" | "higher" | "lower" => self.wish(id, seen),
            "mayday" => if self.phase == Phase::Free || !towered(p.a) { self.mayday = true; if let Some(n) = self.near.first() { self.pending = Some(n.0); self.wants = Some(n.0) } } else { self.help(seen) },
            "hold" => self.stack(seen, Wait::Asked, Some(plain("request to hold for a few minutes"))),
            "enough" => { let call = plain("request approach"); if seen.alarm { let v = self.voice; self.talk(v, Some(call), Words::new("negative, emergency in progress, you are number two, continue holding", ""), true, |_| {}) } else { self.release(seen, &p, Some(call)) } }
            "other" => self.menu = true, "back" => { self.menu = false; self.trip.filing = false }
            "atis" => { let w = report(seen, &words::runway(self.runway.or_else(|| self.best(seen, self.air)).map_or("", |e| runway_name(p.a, e))), name(p.a)); self.put(0.4, Voice::Information, w, None) }
            "again" => if let Some((v, cs, rest)) = self.last.clone() { self.put(0.2, Voice::Pilot, Words::new(fill("say again, {cs}", &[("cs", &self.call.short)]).text, ""), None); self.put(1.0, v, fill("{cs}, I say again, {a}", &[("cs", &cs), ("a", &rest)]), None) },
            "push" => {
                if self.runway.is_none() { self.runway = self.best(seen, false) } let face = self.stand.zip(self.runway).and_then(|(s, e)| p.face(p.a.places()[s], e, self.need(false))); let q = words::qnh(seen.sky.qnh); let info = words::letter(seen.sky.hours);
                let w = face.map_or_else(|| fill("start-up and push back approved, {q}", &[("q", &q)]), |f| fill("start-up and push back approved, facing {f}, {q}", &[("f", &words::quarter(f)), ("q", &q)])); let number = self.stand.and_then(|s| p.stand_number(s)); let call = number.map_or_else(|| fill("information {i}, request start-up and push back", &[("i", &info)]), |n| fill("stand {n}, information {i}, request start-up and push back", &[("n", &words::number(n)), ("i", &info)]));
                self.talk(v, Some(call), w, true, move |m| { m.push = true; m.face = face; m.qnh_known = true; m.go(Phase::Push) })
            }
            "taxi" => { let call = if self.known(v) { plain("request taxi") } else { fill("information {i}, request taxi", &[("i", &words::letter(seen.sky.hours))]) }; if !matches!(self.phase, Phase::Parked | Phase::Push) { self.runway = None; self.pushed = true } self.taxi(seen, &p, Some(call)) }
            "ready" => {
                let far = self.phase == Phase::Out && self.to_line().is_some_and(|d| d > 160.0); let call = fill(if far { "taxiing to runway {r}, ready for departure" } else if self.phase == Phase::Out { "holding point runway {r}, ready for departure" } else { "runway {r}, ready for departure" }, &[("r", &r)]);
                if let Phase::Lined(_) = self.phase { if self.runway.is_some_and(|e| p.taken(e, seen.planes).is_some_and(|t| t != Taken::Leaving)) { self.talk(Voice::Tower, Some(call), plain("hold position"), true, |m| m.go(Phase::Lined(true))) } else { self.clear_off(seen, Some(call)) } }
                else if far { self.talk(Voice::Tower, Some(call), fill("continue to holding point runway {r}", &[("r", &r)]), true, |m| { m.handed = true; m.go(Phase::Waiting) }) } else { self.handed = true; self.depart(seen, &p, Some(call)) }
            }
            "stand" => { let call = if self.phase == Phase::Vacated && self.came { fill("runway {r} vacated, request taxi", &[("r", &r)]) } else { plain("request taxi to a stand") }; self.home(seen, &p, Some(call)) }
            "leave" => { let v = self.voice; self.talk(v, Some(plain("request frequency change")), plain("frequency change approved, goodbye"), true, |m| m.go(Phase::Free)) }
            "return" => { self.again = false; self.arrive(seen) }
            "final" => self.report(seen, &p),
            "around" => { self.queue.clear(); let v = self.voice; let up = self.up(seen); self.talk(v, Some(plain("going around")), fill("roger, climb straight ahead {h}", &[("h", &up)]), true, |m| { m.again = true; m.go(Phase::Climb) }) }
            "cancel" => { let v = if matches!(self.phase, Phase::Push) { v } else { self.voice }; let to = match self.phase { Phase::Push => Phase::Parked, _ if self.air => Phase::Free, _ => Phase::Vacated }; let call = plain(match self.phase { Phase::Push => "cancel push back", Phase::Led | Phase::Final | Phase::Hold => "cancel approach", _ => "cancel departure" }); self.talk(v, Some(call), plain("roger, cancelled"), false, move |m| { m.push = false; m.set_route(None); m.go(to) }) }
            _ => if let Some(w) = self.alone(id, seen, &p) { let text = format!("{} Traffic, {}, {w}", name(p.a), self.call.long.text); self.put(0.2, Voice::Pilot, Words::new(text, ""), None) }
        }
    }
    /// Something was typed that no controller could make sense of.
    pub fn puzzled(&mut self, text: &str) { if !self.controlled() || self.talking() { return } let v = self.voice; self.talk(v, Some(Words::new(text.trim(), "")), plain("say again"), false, |_| {}) }
    /// Calls on the common frequency, which nobody answers.
    fn alone(&self, id: &str, seen: &Seen, p: &Place) -> Option<String> {
        let e = self.runway.or_else(|| self.best(seen, self.air))?; let r = runway_name(p.a, e); let (d, q) = miles((p.a.lat, p.a.lon), seen.at); let h = words::height((seen.alt_ft / 100.0).round() * 100.0).text; let side = if p.before(e, p.local(seen.at)).1 < 0.0 { "left" } else { "right" };
        Some(match id { "say_taxi" => format!("taxiing to runway {r}"), "say_off" => format!("lining up runway {r} for take-off"), "say_vacated" => format!("runway {r} vacated"), "say_inbound" => if d < 1.0 { format!("overhead the field, {h}") } else { format!("{d:.0} miles {}, {h}, inbound for runway {r}", q.text) }, "say_downwind" => format!("{side} downwind runway {r}"), "say_final" => format!("final runway {r}"), "say_leaving" => format!("leaving the area, {h}"), _ => return None })
    }
    fn change(&mut self, seen: &Seen, p: &Arc<Place>, e: End) {
        let new = words::runway(runway_name(p.a, e)); if self.runway.is_none() { self.runway = self.best(seen, matches!(self.phase, Phase::Led | Phase::Final)) } let old = self.rwy(); let call = fill("request runway {n}", &[("n", &new)]); let v = if matches!(self.phase, Phase::Parked | Phase::Out) { self.floor() } else { self.voice };
        let against = self.flow.is_some_and(|f| (e.0 == f.start || e.0 == f.land) && (if e.1 == 0 { 1.0 } else { -1.0 }) != f.sign); let tail = headwind(&p.a.runways[e.0], e.1, seen.sky.wind.0, seen.sky.wind.1) < -10.0;
        if against || tail { return self.talk(v, Some(call), fill("unable runway {n}, expect runway {o}", &[("n", &new), ("o", &old)]), false, |_| {}) }
        let route = if self.phase == Phase::Out { p.way_out(p.local(seen.at), Some(way(seen.heading)), e, self.need(false)) } else { None }; let between = valley(p.a);
        self.talk(v, Some(call), fill("runway {n} approved", &[("n", &new)]), true, move |m| { m.runway = Some(e); m.leg = None; m.side = 0.0; m.handed = false; if m.phase == Phase::Out { m.set_route(route) } if m.phase == Phase::Final && m.voice == Voice::Approach && !between { m.go(Phase::Led) } })
    }
}
/// What a pilot repeats: the orders, not the wind nor the news.
fn read_back(s: &str) -> String {
    let news = |p: &str| ["wind", "gusting", "radar contact", "welcome", "traffic", "I say again", "follow the greens", "roger mayday", "all runways are yours", "the field is", "the fire service"].iter().any(|n| p.starts_with(n)) || p.ends_with(" knots"); let mut kept: Vec<&str> = vec![]; for p in s.split(", ") { if !news(p) && !kept.contains(&p) { kept.push(p) } } if kept.is_empty() { "roger".into() } else { kept.join(", ") }
}
fn plain(s: &str) -> Words { fill(s, &[]) }
fn default<T: Default>() -> T { T::default() }

/// The recorded weather broadcast.
pub fn report(seen: &Seen, runway: &Words, field: &str) -> Words {
    let s = seen.sky; let l = words::letter(s.hours); let mut p: Vec<Words> = vec![fill(&format!("[{field} ]information {{l}}"), &[("l", &l)])]; if !runway.text.is_empty() { p.push(fill("runway in use {r}", &[("r", runway)])) } p.push(Mind::wind(seen));
    let n = |v: f64| words::number(v as i64); let v = s.visibility_m; p.push(if v >= 10_000.0 { plain("visibility <one zero>[10] kilometers or more") } else if v >= 1_500.0 { fill("visibility {n} kilometers", &[("n", &n((v / 1000.0).round()))]) } else {
        let v = (v / 100.0).round().max(1.0) as u32; let (k, h) = (v / 10, v % 10); let spoken = [(k, "thousand"), (h, "hundred")].iter().filter(|p| p.0 > 0).map(|p| format!("{} {}", words::spell(&p.0.to_string()), p.1)).collect::<Vec<_>>().join(" "); fill("visibility {n} meters", &[("n", &Words::new(if k > 0 { format!("{k},{h}00") } else { format!("{h}00") }, spoken))]) });
    if s.fog { p.push(plain("fog")) } if s.rain > 0.02 { p.push(plain(if s.rain > 0.5 { "heavy rain" } else { "rain" })) } if s.snow > 0.02 { p.push(plain("snow")) } if s.storm { p.push(plain("thunderstorm")) }
    let mut c: Vec<_> = s.clouds.iter().filter(|c| c.1 > 0.04 && c.0 < 20_000.0).collect(); c.sort_by(|a, b| a.0.total_cmp(&b.0));
    if c.is_empty() { p.push(plain("sky clear")) } for (ft, much) in c.into_iter().take(3) { let word = if *much < 0.3 { "few" } else if *much < 0.55 { "scattered" } else if *much < 0.9 { "broken" } else { "overcast" }; let ft = if *ft < 5_000.0 { (ft / 100.0).round().max(1.0) * 100.0 } else { (ft / 1000.0).round() * 1000.0 }; let h = if ft < 10_000.0 { words::height(ft) } else { let k = (ft / 1000.0) as u32; Words::new(format!("{k},000 feet"), format!("{} thousand feet", words::spell(&k.to_string()))) }; p.push(fill(&format!("{word} {{h}}"), &[("h", &h)])) }
    p.push(fill("temperature {t}, dew point {d}", &[("t", &n(s.warm.round())), ("d", &n(s.dew.round()))])); p.push(words::qnh(s.qnh)); p.push(fill("end of information {l}", &[("l", &l)]));
    let text = p.iter().map(|w| words::big(&w.text)).collect::<Vec<_>>().join(". ") + "."; Words::new(text, p.iter().map(|w| w.spoken.as_str()).collect::<Vec<_>>().join(" "))
}
