//! What is agreed before the wheels turn and told on the way: the clearance with its height and code, the climb step by step, the change from one controller to the next, and the way down.
//! The calls follow what was heard on VATSIM, see docs/real-atc.md.
use super::*;
use crate::place::city;
use common::{radio::FlightPlan, world::Airport};
use std::sync::LazyLock;

pub const FILES: [&str; 8] = ["file0", "file1", "file2", "file3", "file4", "file5", "file6", "file7"];
/// The strip of paper a controller keeps for the flight.
#[derive(Clone, Debug, Default)] pub struct Trip { /// The code for the transponder, once the clearance was given.
    pub squawk: Option<String>, /// Feet the aircraft is cleared to; 0 if to none.
    pub level: f64, /// The first to talk to at a large field. Then: has been told that a clearance is missing; the list of destinations is open.
    pub delivery: bool, pub nagged: bool, pub filing: bool, /// On the way down; has been turned towards the route; finds the way without headings.
    pub down: bool, pub direct: bool, pub own: bool, /// The controllers of the airspace between two airports, and whether one has called them.
    pub centre: Option<&'static str>, pub greeted: bool, /// Seconds away from the height that was given, and since something was last said.
    pub bust: f64, pub pace: f64 }

/// Beacons a route can lead over: name, latitude, longitude.
static BEACONS: LazyLock<Vec<(String, f64, f64)>> = LazyLock::new(|| std::fs::read_to_string(common::sim::root().join("assets/avionics/navaids.txt")).unwrap_or_default().lines().filter_map(|l| { let w: Vec<&str> = l.split_whitespace().collect(); if w.first() != Some(&"VOR") { return None } Some((w[1].to_string(), w.get(3)?.parse().ok()?, w.get(4)?.parse().ok()?)) }).collect());
/// The beacons on the way, as a dispatcher would string them together.
pub fn route(a: (f64, f64), b: (f64, f64)) -> Vec<(String, f64, f64)> {
    let (all, course) = geo::distance_bearing(a, b); let all = all / NM; let aside = (all * 0.12).clamp(6.0, 25.0);
    let mut on: Vec<(f64, f64, &(String, f64, f64))> = BEACONS.iter().filter_map(|v| { let (d, h) = geo::distance_bearing(a, (v.1, v.2)); let t = (h - course).to_radians(); let (s, c) = (d / NM * t.cos(), (d / NM * t.sin()).abs()); (s > 18.0 && s < all - 18.0 && c < aside).then_some((s, c, v)) }).collect(); on.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(String, f64, f64)> = vec![]; let mut last = -30.0; while let Some(v) = on.iter().filter(|v| v.0 > last + 50.0 && v.0 < last + 130.0).min_by(|a, b| (a.1 + a.0 * 0.08).total_cmp(&(b.1 + b.0 * 0.08))).or_else(|| on.iter().find(|v| v.0 > last + 130.0)) { last = v.0; out.push(v.2.clone()) } out
}
/// Feet, by the length of the way: odd levels to the east, even ones to the west.
pub fn cruise(nm: f64, course: f64, airliner: bool) -> f64 { let east = course.rem_euclid(360.0) < 180.0; if !airliner { return if east { 5_500.0 } else { 6_500.0 } } (if nm < 70.0 { 12_000.0 } else if nm < 130.0 { 18_000.0 } else if nm < 220.0 { 26_000.0 } else { 34_000.0 }) + if east { 1_000.0 } else { 0.0 } }
pub fn file(from: &Airport, to: &Airport, airliner: bool, filed: u32) -> FlightPlan { let (a, b) = ((from.lat, from.lon), (to.lat, to.lon)); let (d, h) = geo::distance_bearing(a, b); FlightPlan { from: from.icao.clone(), to: to.icao.clone(), via: if airliner { route(a, b) } else { vec![] }, cruise_ft: cruise(d / NM, h, airliner), filed } }
/// The four figures by which a radar knows the flight, never one of those that mean an emergency.
pub fn squawk(call: &str, to: &str) -> String { let n = call.bytes().chain(to.bytes()).fold(77u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)); format!("{}{}{}{}", 1 + n % 6, n / 7 % 8, n / 61 % 8, 1 + n / 509 % 7) }
/// Who controls the airspace above this place.
pub fn centre(icao: &str, lat: f64, lon: f64) -> &'static str {
    match icao.get(..2).unwrap_or("") { "LF" => if lat > 47.2 { if lon < -0.5 { "Brest Control" } else { "Paris Control" } } else if lon < 1.0 { "Bordeaux Control" } else { "Marseille Control" }, "LS" => "Swiss Radar", "EG" => if lat > 54.5 { "Scottish Control" } else { "London Control" }, "ED" => if lat < 50.2 { "Munich Radar" } else if lat > 52.0 { "Bremen Radar" } else { "Langen Radar" }, "LO" => "Vienna Radar", "LI" => if lat > 43.8 { "Milano Radar" } else { "Roma Radar" }, "LE" => if lon > -0.5 { "Barcelona Control" } else { "Madrid Control" },
        "EH" => "Amsterdam Radar", "EB" => "Brussels Control", "EL" => "Brussels Control", "EK" => "Copenhagen Control", "ES" => "Sweden Control", "EN" => "Polaris Control", "EF" => "Helsinki Control", "LP" => "Lisbon Control", "LG" => "Athens Control", "LK" => "Praha Radar", "EP" => "Warszawa Radar", "LH" => "Budapest Radar", "EI" => "Shannon Control", "BI" => "Reykjavik Control", "LD" => "Zagreb Radar", "LJ" => "Ljubljana Radar", "LZ" => "Bratislava Radar", "LR" => "Bucharest Radar", "LB" => "Sofia Control", "LY" => "Belgrade Radar", _ => "Control" }
}
/// The next height on the way up.
fn rung(from: f64, top: f64) -> f64 { [6_000.0, 10_000.0, 16_000.0, 24_000.0].into_iter().find(|h| *h > from + 1_500.0).unwrap_or(top).min(top) }

impl Mind {
    /// Where the flight goes, if that is another field than this one.
    pub fn goal(&self) -> Option<usize> { if self.plan.to.is_empty() { return None } let here = self.place.as_ref()?.k; airports().iter().position(|a| a.icao == self.plan.to).filter(|k| *k != here) }
    pub(super) fn fits(&self, k: usize) -> bool { airports()[k].runways.iter().any(|r| r.length_m() >= self.need.1 && (!self.airliner || r.width_m >= 30.0 && r.surface == common::world::Surface::Asphalt)) }
    /// Destinations to choose from: the four nearest, and four large ones farther and farther away.
    pub(super) fn reachable(&self) -> Vec<(usize, f64)> {
        let Some(p) = &self.place else { return vec![] }; let (least, most) = if self.airliner { (55_000.0, 1_600_000.0) } else { (8_000.0, 250_000.0) };
        let mut all: Vec<(usize, f64)> = airports().iter().enumerate().map(|(k, a)| (k, geo::distance_bearing((p.a.lat, p.a.lon), (a.lat, a.lon)).0)).filter(|&(k, d)| d > least && d < most && towered(&airports()[k]) && self.fits(k)).collect(); all.sort_by(|a, b| a.1.total_cmp(&b.1));
        let far: Vec<_> = all.iter().skip(4).filter(|a| airports()[a.0].major()).copied().collect(); let mut out: Vec<_> = all.iter().take(4).copied().collect(); for i in 0..4 { if let Some(x) = far.get(far.len() * (i + 1) / 5) && !out.contains(x) { out.push(*x) } } out
    }
    /// How high the land is ahead, feet, up to so many miles.
    fn ahead(seen: &Seen, from: (f64, f64), course: f64, nm: f64) -> f64 { (0..=10).flat_map(|i| [-20.0, 0.0, 20.0].map(move |s| (i as f64 / 10.0 * nm * NM, s))).filter_map(|(m, s)| { let q = geo::offset(from.0, from.1, course + s, m); (seen.ground)(q.0, q.1) }).fold(0.0, f64::max) / FT }
    /// The first height after take-off.
    fn initial(&self, seen: &Seen, p: &Place) -> f64 {
        let floor = p.a.elevation_m / FT; let high = self.runway.map_or(0.0, |e| { let r = &p.a.runways[e.0]; let end = r.ends[1 - e.1]; Self::ahead(seen, (end.0, end.1), r.heading(e.1), 9.0) });
        (((floor + if self.airliner { 3_000.0 } else { 1_800.0 }).max(high + 1_200.0) - 100.0) / 1_000.0).ceil() * 1_000.0
    }
    /// The clearance: where to, which way, how high at first, and the code.
    pub(super) fn clear(&mut self, seen: &Seen, p: &Place) {
        let Some(k) = self.goal() else { self.trip.filing = true; return }; if self.runway.is_none() { self.runway = self.best(seen, false) } let a = &airports()[k]; let h = self.initial(seen, p); let v = self.floor(); let code = squawk(&self.call.long.text, &a.icao); let (r, high, info) = (self.rwy(), words::height(h), words::letter(seen.sky.hours));
        let stand = self.stand.and_then(|s| p.stand_number(s)).map_or(String::new(), |n| format!("stand {n}, "));
        let (call, w) = if self.airliner {
            let via = self.plan.via.first().map_or(" direct".into(), |v| format!(" via {}, then as filed", v.0));
            (format!("{stand}{}, information {}, request clearance to {}", self.kind, info.text, city(a)), fill(&format!("[cleared to {}{via}, ]runway {{r}}, climb and maintain {{h}}[, squawk {code}]", city(a)), &[("r", &r), ("h", &high)]))
        } else {
            let q = words::quarter(geo::distance_bearing((p.a.lat, p.a.lon), (a.lat, a.lon)).1).text;
            (format!("{stand}information {}, request VFR departure to {}", info.text, city(a)), fill(&format!("[leave the control zone to the {q}, VFR, ]runway {{r}}, maintain {{h}}[ or below, squawk {code}]"), &[("r", &r), ("h", &high)]))
        };
        let up = if self.airliner { h } else { 0.0 }; let push = self.wants_push(); self.talk(v, Some(Words::new(call, "")), w, true, move |m| { m.trip.squawk = Some(code); m.trip.level = up; m.trip.filing = false });
        let w = fill(if push { "{cs}, <roger>[read back correct, call me when ready for push back]" } else { "{cs}, <roger>[read back correct, call me when ready to taxi]" }, &[("cs", &self.call.short)]); let k = p.k; self.put(1.0, v, w, Some(Box::new(move |m| { m.trip.delivery = false; m.known.remove(&(k, Voice::Ground)); })));
    }
    /// Somebody wants to move whose way nobody has agreed to. Said once; after that it is their own business.
    pub(super) fn nag(&mut self, taxi: bool) -> bool {
        if !self.airliner || self.trip.squawk.is_some() || self.trip.nagged || self.phase != Phase::Parked || self.came { return false }
        self.trip.nagged = true; let v = self.floor(); let known = self.goal().is_some(); let call = plain(if taxi { "request taxi" } else { "request start-up and push back" });
        self.talk(v, Some(call), plain(if known { "hold position[, you do not have your clearance yet, are you ready to copy it?]" } else { "hold position[, we have no flight plan for you, what is your destination?]" }), false, move |m| m.trip.filing = !known); true
    }
    /// What a controller says with the clearance for take-off.
    pub(super) fn first(&mut self, seen: &Seen) -> Option<Words> {
        if !self.airliner { return None } let p = self.place.clone()?; if self.trip.level == 0.0 { self.trip.level = self.initial(seen, &p) }
        Some(fill(if valley(p.a) { "climb and maintain {h}" } else { "fly runway heading, climb and maintain {h}" }, &[("h", &words::height(self.trip.level))]))
    }
    /// The first words with those who lead aircraft out.
    pub(super) fn departed(&mut self, seen: &Seen) {
        let was = self.trip.level.max(4_000.0); let to = rung(was.max(seen.alt_ft - 1_500.0), self.top()); let call = fill("passing {h}, climbing {l}", &[("h", &words::height((seen.alt_ft / 100.0).round() * 100.0)), ("l", &words::height(was))]);
        self.talk(Voice::Approach, Some(call), fill("radar contact, climb and maintain {h}", &[("h", &words::height(to))]), true, move |m| m.trip.level = to)
    }
    fn top(&self) -> f64 { if self.goal().is_some() && self.plan.cruise_ft > 5_000.0 { self.plan.cruise_ft } else { 16_000.0 } }
    /// The next point of the route that is not behind yet: its name and where it is.
    fn next(&self, seen: &Seen, k: usize) -> (String, (f64, f64)) {
        let b = &airports()[k]; let left = geo::distance_bearing(seen.at, (b.lat, b.lon)).0;
        self.plan.via.iter().find(|v| geo::distance_bearing((v.1, v.2), (b.lat, b.lon)).0 < left - 10_000.0 && geo::distance_bearing(seen.at, (v.1, v.2)).0 > 12_000.0).map_or_else(|| (city(b).to_string(), (b.lat, b.lon)), |v| (v.0.clone(), (v.1, v.2)))
    }
    /// Turn, climb, direct, the next controller, and down again: one thing at a time, as a real one would.
    pub(super) fn outbound(&mut self, seen: &Seen, p: &Place) {
        let far = geo::distance_bearing(seen.at, (p.a.lat, p.a.lon)).0 / NM; let Some(k) = self.goal() else { if far > 25.0 { self.farewell() } else { self.higher(seen) } return };
        let b = &airports()[k]; let (left, _) = geo::distance_bearing(seen.at, (b.lat, b.lon)); let left = left / NM; let low = b.elevation_m / FT; let pace = self.trip.pace; let v = Voice::Approach;
        // Somebody new is told where one is.
        if self.trip.centre.is_some() && !self.trip.greeted { self.trip.greeted = true; let (now, to) = (words::height((seen.alt_ft / 100.0).round() * 100.0), self.trip.level); let steady = (seen.alt_ft - to).abs() < 300.0; let next = if steady && !self.trip.down { rung(to, self.top()) } else { to }; let call = if steady { fill("maintaining {h}", &[("h", &now)]) } else { fill(if seen.alt_ft < to { "passing {h}, climbing {l}" } else { "passing {h}, descending {l}" }, &[("h", &now), ("l", &words::height(to))]) };
            return self.talk(v, Some(call), fill(if next > to + 100.0 { "radar contact, climb and maintain {h}" } else { "radar contact, maintain {h}" }, &[("h", &words::height(next))]), true, move |m| m.trip.level = next) }
        if self.trip.bust > 8.0 { self.trip.bust = -40.0; return self.talk(v, None, fill("[check your altitude, ]maintain {h}", &[("h", &words::height(self.trip.level))]), true, |_| {}) }
        if pace < 9.0 { return }
        // Close enough for the controllers at the other end.
        if far > 8.0 && (left < 38.0 || self.trip.down && left < 50.0) { let w = fill(&format!("contact [{} ]approach, goodbye", approach_name(b)), &[]); return self.talk(v, None, w, true, move |m| { m.pending = Some(k); m.wants = Some(k); m.trip = Trip::default(); m.go(Phase::Free) }) }
        // Three hundred feet a mile, and some room to slow down.
        let safe = Self::ahead(seen, seen.at, geo::distance_bearing(seen.at, (b.lat, b.lon)).1, 30.0) + 1_500.0; let floor = (((low + 6_000.0).max(safe)) / 1_000.0).ceil() * 1_000.0;
        if !self.trip.down && seen.alt_ft > floor + 1_500.0 && left < (seen.alt_ft - low - 6_000.0).max(0.0) / 300.0 + 45.0 || self.trip.down && self.trip.level > floor + 500.0 && seen.alt_ft < self.trip.level + 2_000.0 {
            let to = if self.trip.level.max(seen.alt_ft) > 14_000.0 { floor.max(10_000.0) } else { floor }; return self.talk(v, None, fill("descend and maintain {h}", &[("h", &words::height(to))]), true, move |m| { m.trip.down = true; m.trip.level = to })
        }
        if self.trip.down { return }
        let (point, at) = self.next(seen, k); let to = geo::distance_bearing(seen.at, at).1; let by = (to - seen.heading + 540.0).rem_euclid(360.0) - 180.0;
        if !self.trip.direct && seen.agl_ft > if valley(p.a) { 6_000.0 } else { 2_200.0 } && Self::ahead(seen, seen.at, to, 14.0) + 1_000.0 < seen.alt_ft.max(self.trip.level) {
            let up = rung(self.trip.level, self.top()); let more = up > self.trip.level + 100.0 && self.trip.level - seen.alt_ft < 1_800.0; let turn = if by.abs() < 8.0 { "fly heading {t}" } else if by < 0.0 { "turn left heading {t}" } else { "turn right heading {t}" };
            let w = fill(&format!("{turn}{}", if more { ", climb and maintain {h}" } else { "" }), &[("t", &words::heading(to + seen.variation)), ("h", &words::height(up))]); return self.talk(v, None, w, true, move |m| { m.trip.direct = true; if more { m.trip.level = up } })
        }
        if self.trip.direct && !self.trip.own && pace > 25.0 { return self.talk(v, None, fill(&format!("<roger>[resume own navigation, direct {point}]"), &[]), true, |m| m.trip.own = true) }
        if self.trip.centre.is_none() && far > 32.0 && left > 60.0 { let c = centre(&p.a.icao, seen.at.0, seen.at.1); let k = p.k; return self.talk(v, None, fill(&format!("[contact {c}, ]goodbye"), &[]), true, move |m| { m.trip.centre = Some(c); m.known.remove(&(k, Voice::Approach)); }) }
        self.higher(seen)
    }
    /// The next step up, shortly before the last one is reached.
    fn higher(&mut self, seen: &Seen) { let to = rung(self.trip.level, self.top()); if self.trip.pace > 15.0 && to > self.trip.level + 100.0 && self.trip.level - seen.alt_ft < 1_300.0 { self.talk(Voice::Approach, None, fill("climb and maintain {h}", &[("h", &words::height(to))]), true, move |m| m.trip.level = to) } }
    pub(super) fn farewell(&mut self) { let v = self.voice; self.talk(v, None, plain("frequency change approved, goodbye"), false, |m| m.go(Phase::Free)); let w = fill("goodbye, {cs}", &[("cs", &self.call.short)]); self.put(0.8, Voice::Pilot, Words::new(w.text, ""), None) }
    /// What a pilot may ask on the way.
    pub(super) fn wish(&mut self, id: &str, seen: &Seen) {
        let v = self.voice; let Some(k) = self.goal() else { return };
        if id == "direct" { let b = &airports()[k]; let (d, h) = geo::distance_bearing(seen.at, (b.lat, b.lon)); let safe = Self::ahead(seen, seen.at, h, (d / NM).min(30.0)) + 1_000.0 < seen.alt_ft; let call = Words::new(format!("request direct {}", city(b)), "");
            return if safe { self.talk(v, Some(call), fill(&format!("<roger>[direct {} approved]", city(b)), &[]), true, |m| { m.trip.direct = true; m.trip.own = true; m.plan.via.clear() }) } else { self.talk(v, Some(call), fill("[unable due to high ground, ]continue climb", &[]), false, |_| {}) } }
        let up = id == "higher"; let to = if up { rung(self.trip.level, self.top().max(self.trip.level + 4_000.0)) } else { ((seen.alt_ft - 4_000.0).max(Self::ahead(seen, seen.at, seen.heading, 30.0) + 1_500.0) / 1_000.0).ceil() * 1_000.0 }; let call = Words::new(if up { "request higher" } else { "request lower" }, "");
        if up && to > self.trip.level + 100.0 || !up && to < self.trip.level - 100.0 { self.talk(v, Some(call), fill(if up { "climb and maintain {h}" } else { "descend and maintain {h}" }, &[("h", &words::height(to))]), true, move |m| m.trip.level = to) } else { self.talk(v, Some(call), fill("unable[ at the moment], maintain {h}", &[("h", &words::height(self.trip.level))]), true, |_| {}) }
    }
    /// The runway one will leave on, as far as it is known.
    pub fn in_use(&self) -> String { self.rwy().text }
    /// A line for the pilot's knee: where to, how high, and the code.
    pub fn note(&self) -> String { if self.mayday || self.phase == Phase::Free { return String::new() } let mut v = vec![]; if let Some(k) = self.goal() && self.trip.squawk.is_some() { v.push(format!("To {}", city(&airports()[k]))) } if self.trip.level > 0.0 { v.push(format!("cleared {}", words::height(self.trip.level).text)) } if let Some(s) = &self.trip.squawk { v.push(format!("squawk {s}")) } words::big(&v.join("  ·  ")) }
}
