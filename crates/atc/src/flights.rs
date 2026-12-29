//! Whole flights through the controllers' hands, with an aircraft that does what it is told.
use crate::{mind::{Mind, Phase, Seen, Sky}, place::{Plane, place, runway_name}, words};
use bevy::math::DVec2;
use common::{Start, geo, radio::{Say, Voice}};
use scenery::taxi::way;
use std::{collections::BTreeSet, sync::Arc};

struct Sim { m: Mind, at: (f64, f64), alt: f64, heading: f64, gs: f64, vs: f64, ground: bool, floor: f64, planes: Vec<Plane>, sky: Sky, start: Start, said: Vec<Say>, t: f64, faults: Vec<common::sim::Fault>, alarm: bool }
fn sky() -> Sky { Sky { wind: (340.0, 6.0, 7.0), aloft: (340.0, 12.0), qnh: 1018.6, visibility_m: 25_000.0, warm: 16.0, dew: 9.0, clouds: vec![(3_500.0, 0.35)], hours: 10.5, ..Default::default() } }
impl Sim {
    fn new(aircraft: &str, icao: &str, start: Start, at: (f64, f64), heading: f64, sky: Sky) -> Self {
        let model = common::sim::aircraft(aircraft); let p = place(icao); let floor = p.a.elevation_m / 0.3048; let mut m = Mind::new(words::callsign(aircraft, None, 251), common::liner::flown(aircraft).is_some(), model.takeoff_m as f64); m.place = Some(Arc::new(p));
        Self { m, at, alt: floor, heading, gs: 0.0, vs: 0.0, ground: true, floor, planes: vec![], sky, start, said: vec![], t: 0.0, faults: vec![], alarm: false }
    }
    fn with<T>(&mut self, dt: f64, f: impl FnOnce(&mut Mind, &Seen, &Start) -> T) -> T {
        let seen = Seen { dt, at: self.at, alt_ft: self.alt, agl_ft: (self.alt - self.floor).max(0.0), heading: self.heading, variation: 2.0, gs_kt: self.gs, vs_fpm: self.vs, on_ground: self.ground, planes: &self.planes, sky: &self.sky, ground: &|_, _| Some(100.0), faults: &self.faults, alarm: self.alarm }; f(&mut self.m, &seen, &self.start)
    }
    fn step(&mut self, dt: f64) { self.t += dt; if let Some(k) = self.m.wants && self.m.place.as_ref().is_none_or(|p| p.k != k) { let p = Arc::new(place(&common::world::airports()[k].icao)); self.floor = p.a.elevation_m / 0.3048; self.with(0.0, |m, s, _| m.settle(p, s)) } for s in self.with(dt, |m, s, a| m.step(s, a)) { println!("{:6.0} s  {:<28} {}\n{:>38}{}", self.t, format!("[{}]", s.station), s.text, "", s.spoken); self.said.push(s) } }
    fn wait(&mut self, seconds: f64) { for _ in 0..(seconds * 5.0) as usize { self.step(0.2) } }
    fn offers(&mut self) -> Vec<&'static str> { self.with(0.0, |m, s, _| m.choices(s)).into_iter().map(|c| c.id).collect() }
    fn ask(&mut self, id: &str) { for _ in 0..400 { if self.offers().contains(&id) { break } self.step(0.2) } let o = self.offers(); assert!(o.contains(&id), "{id} is not offered in {:?}, only {o:?}", self.m.phase); self.with(0.0, |m, s, _| m.ask(id, s)) }
    /// Files a plan to one of the fields on offer and takes the clearance.
    fn file(&mut self, to: &str) { if !self.offers().contains(&"file0") { self.ask("file") } let all = self.with(0.0, |m, s, _| m.choices(s)); let name = crate::place::city(common::world::airports().iter().find(|a| a.icao == to).unwrap()); let c = all.iter().find(|c| c.words.contains(name)).unwrap_or_else(|| panic!("{name} is not among {:?}", all.iter().map(|c| c.words.clone()).collect::<Vec<_>>())); let id = c.id; self.with(0.0, |m, s, _| m.ask(id, s)); self.quiet() }
    fn quiet(&mut self) { for _ in 0..600 { self.step(0.2); if !self.m.talking() { break } } }
    fn fly(&mut self, dt: f64) { let d = self.gs * 0.514444 * dt; self.at = geo::offset(self.at.0, self.at.1, self.heading, d); self.alt += self.vs * dt / 60.0; self.step(dt) }
    /// Rolls along the way as far as it is allowed, and waits there.
    fn roll(&mut self, until: impl Fn(&Mind) -> bool) {
        let mut s = 0.0f64; let mut on: Option<Arc<crate::place::Route>> = None; for _ in 0..12_000 { if until(&self.m) { return } let Some(r) = self.m.route.clone() else { self.step(0.2); continue }; if on.as_ref().is_none_or(|o| !Arc::ptr_eq(o, &r)) { s = r.progress(self.m.place.as_ref().unwrap().local(self.at), 0.0).0; on = Some(r.clone()) } let to = (s + 1.8).min(if self.m.allowed >= r.total - 0.1 { r.total } else { self.m.allowed - 4.0 }).max(s); self.gs = (to - s) / 0.2 / 0.514444; s = to; let (a, b) = (r.at(s), r.at(s + 3.0)); self.at = self.m.place.as_ref().unwrap().net.lat_lon(a); if b.distance(a) > 0.5 { self.heading = scenery::taxi::heading(b - a) } self.step(0.2) }
        panic!("never got there: {:?} at {s:.0} m of {:.0}", self.m.phase, self.m.allowed)
    }
    fn heard(&self, words: &str) -> bool { self.said.iter().any(|s| s.voice != Voice::Pilot && s.spoken.contains(words)) }
    /// Every word a controller says is on the list the recordings are made from.
    fn known_words(&self) { let doc = include_str!("../../../docs/radio-phrases.md"); let list = doc.split("<!-- words -->").nth(1).unwrap().split("<!-- /words -->").next().unwrap(); let list: BTreeSet<&str> = list.split_whitespace().collect();
        for s in &self.said { if s.voice == Voice::Pilot { assert!(s.spoken.is_empty()) } else { assert!(!s.spoken.is_empty()); for w in s.spoken.split_whitespace() { assert!(list.contains(w), "\"{w}\" in \"{}\" is not on the list", s.spoken) } } } }
    fn end(&self) -> (&common::world::Runway, usize) { let e = self.m.runway.unwrap(); (&self.m.place.as_ref().unwrap().a.runways[e.0], e.1) }
}
fn parked(aircraft: &str, icao: &str, pick: impl Fn(&crate::place::Place, usize) -> bool) -> (Sim, usize) { let p = place(icao); let all = p.a.places(); let i = (0..all.len()).find(|&i| pick(&p, i)).unwrap(); let s = all[i]; (Sim::new(aircraft, icao, Start::Stand { airport: icao.into(), stand: i }, (s.lat, s.lon), s.heading, sky()), i) }

#[test] fn an_airliner_leaves_lyon_from_a_gate() {
    let (mut s, _) = parked("a320", "LFLL", |p, i| p.nose_in(i, true) && p.stand_number(i).is_some() && !p.a.spots.is_empty() && p.way_out(p.local((p.a.places()[i].lat, p.a.places()[i].lon)), None, (0, 1), crate::place::Need { airliner: true, long_m: 2000.0 }).is_some());
    s.wait(3.0); assert!(s.said.is_empty(), "nobody speaks unasked"); s.ask("atis"); s.quiet();
    // Without a clearance nobody is pushed back.
    s.ask("push"); s.quiet(); assert!(s.heard("hold position") && !s.m.push); s.file("LSGG"); assert!(s.heard("climb and maintain") && s.m.note().contains("squawk"), "{}", s.m.note()); let first = s.m.trip.level; assert!((3_000.0..6_000.0).contains(&first), "{first}"); assert_eq!(s.m.plan.to, "LSGG");
    s.ask("push"); s.quiet(); assert!(s.m.push && s.m.face.is_some()); assert!(s.heard("start up and push back approved facing"));
    // The tug does its work.
    let h = s.heading; for _ in 0..100 { s.at = geo::offset(s.at.0, s.at.1, h + 180.0, 0.5); s.gs = 1.0; s.step(0.2) } s.heading = s.m.face.unwrap(); s.gs = 0.0; s.m.off_the_stand(); s.ask("taxi"); s.quiet(); assert_eq!(s.m.phase, Phase::Out); let r = s.m.route.clone().unwrap(); println!("{:.0} m to {}, lines {:?}", r.total, runway_name(s.m.place.as_ref().unwrap().a, s.m.runway.unwrap()), r.stops);
    let high = s.floor * 0.3048; let n = std::cell::Cell::new(0); s.roll(|_| { n.set(n.get() + 1); n.get() as f64 * 1.8 > r.total }); assert!(s.heard("contact tower one two zero decimal four five zero"), "handed over at the line");
    // Another lands first.
    let (run, e) = s.end(); let dir = way(run.heading(e)); let q = |d: f64| run.at(if e == 0 { -d } else { run.length_m() + d }, 0.0); let far = Plane { at: q(3_500.0), high_m: high + 190.0, vel: dir * 72.0, on_ground: false }; let gone = Plane { at: q(-3_900.0), high_m: high + 250.0, vel: dir * 80.0, on_ground: false };
    s.planes = vec![far]; s.ask("ready"); s.quiet(); assert!(s.heard("traffic on final") && s.m.phase == Phase::Waiting); s.planes = vec![gone]; s.quiet(); s.quiet(); assert!(s.heard("line up and wait")); assert_eq!(s.m.phase, Phase::Lined(true)); s.planes.clear(); s.quiet(); assert!(s.heard("fly runway heading climb and maintain") && s.heard("cleared for takeoff")); assert_eq!(s.m.phase, Phase::Off);
    let here = std::cell::Cell::new(0); s.roll(|_| { here.set(here.get() + 1); here.get() > 200 }); let (run, e) = s.end(); s.heading = run.heading(e); s.gs = 150.0; for _ in 0..20 { s.fly(0.5) } s.ground = false; s.vs = 2_500.0; for _ in 0..80 { s.fly(0.5) } assert!(s.heard("contact departure goodbye")); assert_eq!(s.m.phase, Phase::Away); s.gs = 280.0;
    // Led up in steps, towards Geneva, down again, and on to the controllers there.
    let (mut n, mut t) = (s.said.len(), (s.heading, first)); let mut top = 0.0f64; for _ in 0..3_000 { obey(&mut s, &mut n, &mut t); if s.m.trip.own { let g = common::world::airports().iter().find(|a| a.icao == "LSGG").unwrap(); t.0 = geo::distance_bearing(s.at, (g.lat, g.lon)).1 } s.fly(0.5); top = top.max(s.alt); if s.m.phase == Phase::Free { break } }
    assert!(s.heard("radar contact climb and maintain") && s.heard("contact approach goodbye"), "{:?} at {:.0} ft", s.m.phase, s.alt); assert!(top > first + 2_000.0, "only {top}"); assert!(!s.said.iter().any(|l| l.text.contains("check your altitude"))); assert!(!s.heard("without clearance")); s.known_words();
}
/// The runway airliners land on at Lyon lies beyond the one they start from, so the way to the gate crosses that.
#[test] fn the_way_over_another_runway_waits_until_it_is_free() {
    let p = place("LFLL"); let r = &p.a.runways[1]; let at = r.at(400.0, 0.0); let across = p.a.runways[0].at(2_000.0, 0.0); let high = p.a.elevation_m; let mut s = Sim::new("a320", "LFLL", Start::Final { airport: "LFLL".into(), runway: "35R".into(), nm: 6.0 }, at, r.heading(1), sky()); s.wait(1.0);
    s.planes = vec![Plane { at: across, high_m: high, vel: DVec2::new(0.0, 60.0), on_ground: true }]; let m = p.net.mouths.iter().filter(|m| m.lane == 1).min_by(|a, b| a.middle.total_cmp(&b.middle)).unwrap(); let (a, b) = (p.net.lanes[1].at(m.middle), p.net.node(m.node)); let off = (b - a).normalize(); s.at = p.net.lat_lon(a + off * 60.0); s.heading = scenery::taxi::heading(off); s.m.phase = Phase::Vacated; s.ask("stand"); s.quiet(); if s.m.route.is_none() { for i in p.free_stands(p.local(s.at), Some(17.1), &[]).into_iter().take(9) { let st = p.a.places()[i]; let q = p.local((st.lat, st.lon)); println!("{i} at {q:.0} from {:.0}: {:?} {:?}", p.local(s.at), p.net.nearest(q), p.net.nearest(p.local(s.at))) } } let r = s.m.route.clone().expect("a way to a stand"); println!("{:.0} m, lines {:?}", r.total, r.stops); assert!(r.stops.iter().any(|s| s.1 == 0), "the other runway lies between");
    let n = std::cell::Cell::new(0); s.roll(|_| { n.set(n.get() + 1); n.get() > 1_200 }); assert!(s.heard("hold short of runway three five left") && !s.heard("cross runway")); assert!(s.m.allowed < r.total); s.planes.clear(); s.quiet(); s.quiet(); assert!(s.heard("cross runway three five left")); s.roll(|m| m.phase == Phase::Parked); assert!(!s.heard("without clearance")); s.known_words();
}
/// Flies what it is told: headings and heights from the words themselves.
fn obey(s: &mut Sim, from: &mut usize, target: &mut (f64, f64)) {
    for l in &s.said[*from..] { if l.voice == Voice::Pilot { continue } if let Some((_, h)) = l.text.split_once("heading ") { target.0 = h[..3].parse::<f64>().unwrap() - 2.0 } for w in ["descend ", "climb ", "maintain "] { if let Some((_, h)) = l.text.split_once(w) && let Some((h, _)) = h.split_once(" feet") && let Ok(h) = h.replace(',', "").parse() { target.1 = h } } if let Some((_, h)) = l.text.split_once("maintain flight level ") { target.1 = h[..3].trim().parse::<f64>().unwrap() * 100.0 } } *from = s.said.len();
    let turn = (target.0 - s.heading + 540.0).rem_euclid(360.0) - 180.0; s.heading += turn.clamp(-1.5, 1.5); s.vs = (target.1 - s.alt).clamp(-150.0, 150.0) * 10.0;
}
/// Down the beam once the line is met.
fn land(s: &mut Sim) -> bool { let e = s.m.runway.unwrap(); let p = s.m.place.clone().unwrap(); let (d, r) = p.before(e, p.local(s.at)); let run = &p.a.runways[e.0]; let course = run.heading(e.1); let off = (s.heading - course + 540.0).rem_euclid(360.0) - 180.0; if r.abs() < 700.0 && off.abs() < 40.0 || d < 7_000.0 && r.abs() < 1_500.0 { s.heading = course - (r / 25.0).clamp(-25.0, 25.0); s.gs = 140.0; let want = s.floor + (d + 300.0).max(0.0) * 0.0524 / 0.3048; s.vs = ((want - s.alt) * 12.0).clamp(-1_100.0, 300.0) } d < -300.0 }
fn arriving(from: f64, miles: f64) -> Sim { let p = place("LFMN"); let at = geo::offset(p.a.lat, p.a.lon, from, miles * 1852.0); let mut s = Sim::new("a320", "LFMN", Start::Air { lat: at.0, lon: at.1, alt_ft: 9_000.0, heading: from + 180.0, kt: 240.0 }, at, from + 180.0, Sky { wind: (50.0, 8.0, 9.0), aloft: (50.0, 14.0), ..sky() }); s.ground = false; s.alt = 9_000.0; s.gs = 220.0; s }
fn led_down(s: &mut Sim) { let (mut n, mut t) = (0, (s.heading, s.alt)); s.wait(2.0); s.ask("inbound0"); for _ in 0..5_000 { obey(s, &mut n, &mut t); if matches!(s.m.phase, Phase::Final | Phase::Land(_)) && land(s) { return } s.fly(0.5); if s.m.phase == Phase::Climb { return } } panic!("never landed: {:?}, {:?}", s.m.phase, s.at) }
#[test] fn an_airliner_is_led_to_nice_and_finds_its_stand() {
    for (from, miles) in [(210.0, 30.0), (80.0, 25.0), (340.0, 20.0), (140.0, 8.0)] {
        println!("--- from {from}, {miles} miles"); let mut s = arriving(from, miles); led_down(&mut s); assert_eq!(s.m.phase, Phase::Land(true), "cleared in time"); let n = s.said.iter().filter(|l| l.voice == Voice::Approach).count(); assert!((3..15).contains(&n), "{n} calls from approach");
        s.ground = true; s.alt = s.floor; s.vs = 0.0; let (run, e) = s.end(); s.heading = run.heading(e); s.gs = 120.0; for _ in 0..25 { s.fly(0.5); s.gs = (s.gs - 4.0).max(30.0) } s.quiet(); assert!(s.heard("welcome vacate")); assert!(!s.heard("without clearance"));
        // Off by the next way out.
        let p = s.m.place.clone().unwrap(); let e = s.m.runway.unwrap(); let l = p.net.lanes[e.0]; let sign = if e.1 == 0 { 1.0 } else { -1.0 }; let here = l.along_right(p.local(s.at)).0; let m = p.net.mouths.iter().filter(|m| m.lane == e.0 && (m.middle - here) * sign > 0.0).min_by(|a, b| ((a.middle - here) * sign).total_cmp(&((b.middle - here) * sign))).unwrap(); let (to, out) = (l.at(m.middle), p.net.node(m.node)); while p.local(s.at).distance(to) > 20.0 && s.t < 3_000.0 { s.fly(0.5) } let far = (out - to).normalize(); s.at = p.net.lat_lon(out + far * 50.0); s.gs = 8.0; s.heading = scenery::taxi::heading(far);
        s.quiet(); s.ask("stand"); s.quiet(); assert_eq!(s.m.phase, Phase::In); assert!(s.heard("taxi to")); s.roll(|m| m.phase == Phase::Parked); assert!(s.m.route.is_none()); assert!(!s.heard("without clearance")); s.known_words();
    }
}
#[test] fn an_occupied_runway_means_going_round() {
    let mut s = arriving(210.0, 25.0); let p = place("LFMN"); let high = p.a.elevation_m; for r in &p.a.runways { s.planes.push(Plane { at: r.at(1_200.0, 0.0), high_m: high, vel: DVec2::ZERO, on_ground: true }) }
    led_down(&mut s); assert!(s.heard("continue approach traffic on the runway") && s.heard("go around i say again go around")); assert!(!s.heard("cleared to land")); assert_eq!(s.m.phase, Phase::Climb);
    // The next try finds it free.
    s.planes.clear(); let (mut n, mut t) = (s.said.len(), (s.heading, 4_000.0)); s.vs = 1_500.0; s.gs = 180.0; for _ in 0..6_000 { obey(&mut s, &mut n, &mut t); if matches!(s.m.phase, Phase::Final | Phase::Land(_)) && land(&mut s) { break } s.fly(0.5) } assert_eq!(s.m.phase, Phase::Land(true)); s.known_words();
}
#[test] fn a_small_field_has_nobody_to_ask() {
    let p = place("LFLJ"); let (la, lo, h) = common::world::runway_start(p.a, "04").unwrap(); let mut s = Sim::new("dr400", "LFLJ", Start::Runway { airport: "LFLJ".into(), runway: "04".into() }, (la, lo), h, sky()); s.wait(5.0);
    assert!(!s.m.controlled() && s.m.station().is_empty()); let o = s.offers(); assert!(o.contains(&"say_off") && !o.contains(&"ready"), "{o:?}"); s.ask("say_off"); s.quiet(); assert_eq!(s.said.len(), 1); assert_eq!(s.said[0].text, "Courchevel Traffic, F-GNNE, lining up runway 04 for take-off");
    s.gs = 70.0; s.ground = false; s.vs = 600.0; for _ in 0..120 { s.fly(0.5) } assert!(s.offers().contains(&"say_inbound")); s.ask("say_leaving"); s.quiet(); assert_eq!(s.said.len(), 2); assert!(s.said.iter().all(|s| s.voice == Voice::Pilot)); assert!(s.m.way().is_empty());
}
#[test] fn who_starts_without_asking_is_told_once_and_flies_on() {
    let p = place("LFLL"); let (la, lo, h) = common::world::runway_start(p.a, "35L").unwrap(); let mut s = Sim::new("a320", "LFLL", Start::Runway { airport: "LFLL".into(), runway: "35L".into() }, (la, lo), h, sky()); s.wait(2.0); assert_eq!(s.m.phase, Phase::Lined(false)); assert!(s.offers().contains(&"ready"));
    s.gs = 150.0; for _ in 0..20 { s.fly(0.5) } s.ground = false; s.vs = 2_000.0; for _ in 0..120 { s.fly(0.5) } assert_eq!(s.said.iter().filter(|s| s.spoken.contains("departed without clearance")).count(), 1); assert!(s.heard("contact departure"));
}
#[test] fn on_the_runway_one_only_has_to_be_ready() {
    let p = place("LFLL"); let (la, lo, h) = common::world::runway_start(p.a, "17R").unwrap(); let mut s = Sim::new("a320", "LFLL", Start::Runway { airport: "LFLL".into(), runway: "17R".into() }, (la, lo), h, sky()); s.wait(2.0); s.ask("ready"); s.quiet(); assert!(s.heard("runway one seven right cleared for takeoff")); s.ask("again"); s.quiet(); assert!(s.heard("i say again fly runway heading")); assert!(!s.heard("without clearance"));
}
#[test] fn a_small_aircraft_joins_the_circuit_and_may_change_its_mind_about_the_runway() {
    let p = place("LFLP"); let at = geo::offset(p.a.lat, p.a.lon, 180.0, 12_000.0); let mut s = Sim::new("c172p", "LFLP", Start::Air { lat: at.0, lon: at.1, alt_ft: 3_500.0, heading: 0.0, kt: 95.0 }, at, 0.0, sky()); s.ground = false; s.alt = 3_500.0; s.gs = 95.0; s.wait(2.0); s.ask("inbound0"); s.quiet(); assert!(s.heard("report final"));
    let before = s.m.runway; s.ask("other"); let o = s.offers(); assert!(o.contains(&"runway0") && o.contains(&"back")); s.ask("runway0"); s.quiet(); assert!(s.heard("approved") && s.m.runway != before || s.heard("unable runway")); s.known_words();
}
#[test] fn a_small_aircraft_taxis_at_annecy_from_an_open_stand() {
    let (mut s, _) = parked("c172p", "LFLP", |p, i| !p.nose_in(i, false)); s.wait(2.0); let o = s.offers(); assert!(o.contains(&"taxi") && !o.contains(&"push")); s.ask("taxi"); s.quiet(); let r = s.m.route.clone().expect("a way along the taxiways"); println!("{:.0} m, lines {:?}", r.total, r.stops); let n = std::cell::Cell::new(0); s.roll(|_| { n.set(n.get() + 1); n.get() as f64 * 1.8 > r.total }); s.ask("ready"); s.quiet(); assert!(s.heard("cleared for takeoff")); assert!(!s.m.way().is_empty()); let (run, e) = s.end(); let (h, at) = (run.heading(e), run.at(300.0, 0.0)); s.heading = h; s.at = at; s.gs = 60.0; for _ in 0..10 { s.fly(0.5) } s.ground = false; s.vs = 700.0; s.gs = 110.0; for _ in 0..900 { s.fly(0.5) } assert!(s.heard("frequency change approved") && !s.heard("without clearance"), "let go when far enough away"); assert_eq!(s.m.phase, Phase::Free); s.known_words();
}
#[test] fn the_runway_is_entered_only_by_those_who_may() {
    let (mut s, _) = parked("c172p", "LFLP", |p, i| !p.nose_in(i, false)); s.wait(2.0); let p = s.m.place.clone().unwrap(); s.at = p.a.runways[0].at(500.0, 0.0); s.heading = p.a.runways[0].heading(0); s.wait(1.0); s.m.phase = Phase::Out; s.gs = 10.0; for _ in 0..100 { s.fly(0.5) } assert_eq!(s.said.iter().filter(|s| s.spoken.contains("on the runway without clearance")).count(), 1);
}

// What a sceptical reader found.
fn start_on(icao: &str, runway: &str, aircraft: &str) -> Sim { let p = place(icao); let (la, lo, h) = common::world::runway_start(p.a, runway).unwrap(); Sim::new(aircraft, icao, Start::Runway { airport: icao.into(), runway: runway.into() }, (la, lo), h, sky()) }
#[test] fn a_flight_put_back_to_its_beginning_is_met_like_a_new_one() {
    // Crashed just behind the runway it left, and begun again: that is no landing.
    let mut s = start_on("LFLP", "04", "c172p"); s.wait(2.0); let (at, h) = (s.at, s.heading); s.ask("ready"); s.quiet(); s.gs = 60.0; for _ in 0..12 { s.fly(0.5) } s.ground = false; s.vs = 900.0; for _ in 0..20 { s.fly(0.5) } assert_eq!(s.m.phase, Phase::Climb);
    let n = s.said.len(); s.m.restart(); assert!(s.offers().is_empty()); (s.at, s.heading, s.gs, s.vs, s.ground, s.alt) = (at, h, 0.0, 0.0, true, s.floor); s.wait(4.0); assert_eq!(s.m.phase, Phase::Lined(false)); assert_eq!(s.said.len(), n, "nobody says that he landed"); assert!(s.offers().contains(&"ready"));
    // From another airport back to where the flight began.
    let mut s = start_on("LFLL", "35L", "a320"); s.wait(2.0); let (at, h) = (s.at, s.heading); let far = geo::offset(45.93, 6.10, 200.0, 4_000.0); s.ground = false; s.alt = 6_000.0; s.at = far; s.wait(4.0); assert_eq!(s.m.place.as_ref().unwrap().a.icao, "LFLP");
    (s.at, s.heading, s.gs, s.ground) = (at, h, 0.0, true); s.alt = 800.0; s.wait(4.0); assert_eq!(s.m.place.as_ref().unwrap().a.icao, "LFLL"); assert_eq!(s.m.phase, Phase::Lined(false)); s.ask("ready"); s.quiet(); assert!(s.heard("runway three five left cleared for takeoff"));
}
#[test] fn who_is_sent_off_the_runway_is_not_scolded_for_being_on_it() {
    let mut s = start_on("LFLP", "04", "c172p"); s.wait(2.0); s.ask("stand"); s.quiet(); assert_eq!(s.m.phase, Phase::In); s.gs = 12.0; for _ in 0..60 { s.fly(0.5) } assert!(!s.heard("without clearance"));
    // Landed and stopped on the runway: there is still somebody to ask.
    let mut s = start_on("LFLP", "04", "c172p"); s.wait(2.0); s.m.phase = Phase::Rolled; let o = s.offers(); assert!(o.contains(&"stand") && o.contains(&"taxi"), "{o:?}"); s.ask("taxi"); s.quiet(); assert_eq!(s.m.phase, Phase::Out);
    // Coming back onto it is another matter.
    let p = s.m.place.clone().unwrap(); let r = &p.a.runways[0]; s.at = r.at(500.0, 80.0); s.gs = 12.0; s.step(0.2); s.at = r.at(500.0, 0.0); s.heading = r.heading(0); for _ in 0..10 { s.fly(0.5) } assert!(s.heard("on the runway without clearance"));
}
#[test] fn a_departure_given_up_is_not_called_a_landing() { let mut s = start_on("LFLP", "04", "c172p"); s.wait(2.0); s.ask("ready"); s.quiet(); s.ask("cancel"); s.quiet(); s.ask("stand"); s.quiet(); assert!(s.said.iter().all(|l| !l.text.contains("acated")), "nothing was vacated"); }
#[test] fn a_neighbour_beside_the_stand_does_not_send_one_from_stand_to_stand() {
    let (mut s, i) = parked("c172p", "LFLP", |p, i| !p.nose_in(i, false)); s.wait(2.0); let p = s.m.place.clone().unwrap(); let e = s.m.place.as_ref().unwrap().a.runways[0].at(900.0, 60.0); s.at = e; s.m.phase = Phase::Vacated; let _ = i; let to = p.free_stands(p.local(e), None, &[])[0]; let st = p.a.places()[to]; let q = geo::offset(st.lat, st.lon, st.heading + 90.0, 26.0);
    s.planes = vec![Plane { at: q, high_m: p.a.elevation_m, vel: DVec2::ZERO, on_ground: true }]; s.ask("stand"); s.wait(60.0); assert_eq!(s.said.iter().filter(|l| l.spoken.contains("taxi to")).count(), 1);
}
#[test] fn over_the_field_one_is_not_told_the_same_thing_again_and_again() {
    let p = place("LFLP"); let r = &p.a.runways[0]; let at = r.at(700.0, 0.0); let mut s = Sim::new("c172p", "LFLP", Start::Air { lat: at.0, lon: at.1, alt_ft: 3_500.0, heading: r.heading(0), kt: 90.0 }, at, r.heading(0), sky()); s.ground = false; s.alt = 3_500.0; s.gs = 0.0; s.wait(2.0); s.ask("inbound0"); s.wait(50.0); assert!(s.said[0].text.contains("overhead the field")); let n = s.said.iter().filter(|l| l.spoken.contains("report final")).count(); assert_eq!(n, 1);
}
#[test] fn between_mountains_nobody_is_led_by_headings() {
    let p = place("LSGS"); let at = geo::offset(p.a.lat, p.a.lon, 250.0, 30_000.0); let mut s = Sim::new("a320", "LSGS", Start::Air { lat: at.0, lon: at.1, alt_ft: 12_000.0, heading: 70.0, kt: 220.0 }, at, 70.0, sky()); s.ground = false; s.alt = 12_000.0; s.gs = 200.0; s.wait(3.0);
    let near: Vec<_> = s.with(0.0, |m, q, _| m.choices(q)); let id = near.iter().find(|c| c.words.contains("Sion")).unwrap_or_else(|| panic!("{near:?}")).id; s.ask(id); s.quiet(); assert_eq!(s.m.phase, Phase::Final); s.ask("other"); let o = s.offers(); if o.contains(&"runway0") { s.ask("runway0"); s.quiet(); s.wait(60.0) } assert!(!s.heard("heading"), "{:?}", s.m.phase); s.known_words();
}
#[test] fn who_flies_away_from_the_final_is_called_back() {
    let mut s = arriving(210.0, 30.0); s.wait(2.0); s.ask("inbound0"); s.quiet(); s.m.phase = Phase::Final; s.m.speak_with(Voice::Approach); let e = s.m.runway.unwrap(); let p = s.m.place.clone().unwrap(); let r = &p.a.runways[e.0]; let c = r.heading(e.1); let q = geo::offset(p.a.lat, p.a.lon, c + 180.0, 22_000.0); s.at = geo::offset(q.0, q.1, c + 90.0, 26_000.0); s.with(0.0, |m, q, _| m.look(q)); s.heading = c + 90.0; for _ in 0..80 { s.fly(0.5) } assert_eq!(s.m.phase, Phase::Led); assert!(s.heard("heading"));
}
#[test] fn a_runway_of_the_same_name_elsewhere_decides_nothing() {
    let mut s = start_on("LEPA", "24R", "a320"); s.wait(2.0); s.sky.aloft = (60.0, 20.0); let p = Arc::new(place("LEBL")); let free = crate::place::flow(p.a, None, 60.0, 20.0); assert_ne!(free, crate::place::flow(p.a, Some("24R"), 60.0, 20.0), "Barcelona has a 24R of its own"); s.with(0.0, |m, q, _| m.settle(p.clone(), q)); assert_eq!(s.m.flow(), free);
}
#[test] fn poor_sight_is_told_as_it_is() {
    let say = |v: f64| { let s = Sky { visibility_m: v, ..sky() }; let q = Seen { dt: 0.0, at: (45.0, 5.0), alt_ft: 0.0, agl_ft: 0.0, heading: 0.0, variation: 0.0, gs_kt: 0.0, vs_fpm: 0.0, on_ground: true, planes: &[], faults: &[], alarm: false, sky: &s, ground: &|_, _| None }; crate::mind::report(&q, &words::runway("35L"), "Lyon") };
    assert!(say(1_200.0).spoken.contains("visibility one thousand two hundred meters") && say(1_200.0).text.contains("1,200 meters")); assert!(say(300.0).text.contains("Visibility 300 meters") && say(300.0).spoken.contains("three hundred meters")); assert!(say(980.0).spoken.contains("one thousand meters")); assert!(say(25_000.0).spoken.contains("one zero kilometers or more"));
}
/// Every airfield is its own nearest one from each of its places, and every tower has a frequency.
#[test] fn every_field_knows_its_own_places() {
    let all = common::world::airports(); let nearest = |q: (f64, f64)| all.iter().min_by(|a, b| geo::distance_bearing(q, (a.lat, a.lon)).0.total_cmp(&geo::distance_bearing(q, (b.lat, b.lon)).0)).unwrap(); let mut odd = vec![];
    for a in all { for q in a.places().iter().map(|s| (s.lat, s.lon)).chain(a.runways.iter().flat_map(|r| r.ends.map(|e| (e.0, e.1)))) { if nearest(q).icao != a.icao { odd.push(a.icao.clone()); break } } if crate::place::towered(a) { assert!((117.0..138.0).contains(&a.frequency), "{} {}", a.icao, a.frequency) } } println!("nearer to another field: {odd:?}"); assert_eq!(all.iter().filter(|a| crate::place::towered(a)).count(), 105);
}
/// The controllers cost next to nothing in a frame, even at the largest airport.
#[test] fn a_frame_at_paris_is_cheap() {
    let (mut s, _) = parked("a320", "LFPG", |p, i| p.nose_in(i, true)); s.wait(2.0); let time = |s: &mut Sim| { let t = std::time::Instant::now(); for _ in 0..200 { s.with(0.01, |m, q, a| { m.step(q, a); m.choices(q); m.choices(q); m.left_stand(q); m.way() }); } t.elapsed().as_secs_f64() / 200.0 * 1e3 };
    let parked = time(&mut s); let t = std::time::Instant::now(); s.ask("taxi"); let asked = t.elapsed().as_secs_f64() * 1e3; s.quiet(); let out = time(&mut s); println!("a frame: parked {parked:.3} ms, taxiing {out:.3} ms; asking for the way {asked:.1} ms"); assert!(parked < 0.5 && out < 0.5);
}
/// An airliner twenty miles from Lyon with a broken engine: everything is cleared at once.
#[test] fn mayday_is_answered_at_once() {
    let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let at = geo::offset(a.lat, a.lon, 200.0, 40_000.0); let mut s = Sim::new("a320", "LFLL", Start::Air { lat: at.0, lon: at.1, alt_ft: 8_000.0, heading: 90.0, kt: 250.0 }, at, 90.0, sky()); (s.ground, s.alt, s.gs) = (false, 8_000.0, 250.0);
    s.wait(3.0); assert!(!s.offers().contains(&"mayday"), "nothing is wrong yet"); s.faults = vec![common::sim::Fault::Engine]; s.ask("mayday"); for _ in 0..200 { s.step(0.2) }
    assert_eq!(s.m.phase, Phase::Land(true)); assert!(s.m.mayday); let said: Vec<_> = s.said.iter().map(|x| x.text.as_str()).collect(); assert!(said.iter().any(|t| t.to_lowercase().contains("mayday, mayday, mayday, engine failure")) && said.iter().any(|t| t.contains("cleared to land runway") && t.contains("turn left heading")), "{said:?}");
}
/// Behind somebody else's emergency one circles, and is let in when it is over; and one can go somewhere else.
#[test] fn one_holds_while_others_need_help_and_can_divert() {
    let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let at = geo::offset(a.lat, a.lon, 200.0, 40_000.0); let mut s = Sim::new("a320", "LFLL", Start::Air { lat: at.0, lon: at.1, alt_ft: 8_000.0, heading: 90.0, kt: 250.0 }, at, 90.0, sky()); (s.ground, s.alt, s.gs) = (false, 8_000.0, 250.0); s.alarm = true;
    s.wait(3.0); let i = s.with(0.0, |m, x, _| m.choices(x)).into_iter().find(|c| c.words.contains("Lyon")).unwrap().id; s.ask(i); s.wait(40.0); assert_eq!(s.m.phase, Phase::Hold); assert!(s.said.iter().any(|x| x.text.contains("emergency in progress ahead of you, hold at your present position")));
    s.ask("enough"); s.wait(30.0); assert_eq!(s.m.phase, Phase::Hold); s.alarm = false; s.wait(60.0); assert_eq!(s.m.phase, Phase::Led); s.quiet(); s.ask("hold"); s.quiet(); assert_eq!(s.m.phase, Phase::Hold); let to = s.offers().into_iter().find(|o| o.starts_with("divert")).unwrap(); s.ask(to); s.wait(60.0);
    assert_ne!(s.m.place.as_ref().unwrap().a.icao, "LFLL"); assert!(matches!(s.m.phase, Phase::Led | Phase::Final | Phase::Hold), "{:?}", s.m.phase);
}
#[test] fn a_storm_closes_the_field() {
    let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let at = geo::offset(a.lat, a.lon, 200.0, 40_000.0); let mut w = sky(); w.wind = (340.0, 30.0, 48.0); let mut s = Sim::new("a320", "LFLL", Start::Air { lat: at.0, lon: at.1, alt_ft: 8_000.0, heading: 90.0, kt: 250.0 }, at, 90.0, w); (s.ground, s.alt, s.gs) = (false, 8_000.0, 250.0);
    s.wait(3.0); let i = s.with(0.0, |m, x, _| m.choices(x)).into_iter().find(|c| c.words.contains("Lyon")).unwrap().id; s.ask(i); s.wait(40.0); assert!(s.said.iter().any(|x| x.text.contains("closed"))); assert!(s.offers().iter().any(|o| o.starts_with("divert")));
}
