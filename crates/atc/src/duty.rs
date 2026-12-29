//! The talk between controllers and the other airliners. When the player sits in the tower, everybody asks them and waits for the answer;
//! when the player flies, the two sides talk to each other, and whoever is tuned to them listens in.
use crate::{mind::clearance::squawk, typed::{self, Told}, words::{Words, fill, heading, height, number, quarter, runway, wind}};
use common::radio::{Choice, Movement, Order, Permit, Say, Trouble, Voice, Wish};
use std::collections::{HashMap, HashSet, VecDeque};

fn default<T: Default>() -> T { T::default() }
fn cs(m: &Movement) -> Words { Words::new(m.call.clone(), m.spoken.clone()) }
/// Which of the pilots' voices belongs to a flight; always the same one.
fn voice(m: &Movement) -> Voice { Voice::Other((m.id % 6) as u8) }
/// Who speaks to a flight at this point of its way.
pub fn desk(stage: &str) -> Voice { match stage { "gate" | "push" | "in" => Voice::Ground, "climb" | "hold" | "join" | "away" | "guided" => Voice::Approach, _ => Voice::Tower } }

/// One of several ways to say the same; a flight keeps to its own.
fn way(m: &Movement, all: &[&'static str]) -> &'static str { all[(m.id as usize * 5 + m.id as usize / 7 + 6) % 7 % all.len()] }
/// What a pilot says who needs help. Nobody was ever recorded saying this, so it is only written.
fn alarm(m: &Movement, t: Trouble) -> Words {
    let what = match t { Trouble::Engine => "engine failure, request immediate landing", Trouble::Smoke => "smoke in the cabin, request immediate landing", Trouble::Fuel => "minimum fuel, request immediate landing", Trouble::Birds => "bird strike, request priority landing", Trouble::Gear => "problem with the landing gear, request priority landing and the fire service", Trouble::Ill => "sick passenger on board, request priority landing and an ambulance" };
    Words::new(format!("{}, {}, {what}", if t.mayday() { "Mayday, mayday, mayday" } else { "Pan-pan, pan-pan, pan-pan" }, m.call), "")
}
fn feet(m: &Movement) -> Words { height((m.alt_ft / 500.0).round() * 500.0) }

/// Which page of things to say is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)] pub enum Page { #[default] Main, Turn, Height, Speed, Ask }
pub fn page(id: &str) -> Option<Page> { Some(match id { "duty-turn" => Page::Turn, "duty-height" => Page::Height, "duty-speed" => Page::Speed, "duty-ask" => Page::Ask, "duty-back" => Page::Main, _ => return None }) }
const TURNS: [(&str, f64); 7] = [("duty-l90", -90.0), ("duty-l45", -45.0), ("duty-l20", -20.0), ("duty-ahead", 0.0), ("duty-r20", 20.0), ("duty-r45", 45.0), ("duty-r90", 90.0)];
const HEIGHTS: [(&str, u32); 7] = [("duty-h3", 3_000), ("duty-h4", 4_000), ("duty-h5", 5_000), ("duty-h6", 6_000), ("duty-h8", 8_000), ("duty-h10", 10_000), ("duty-h14", 14_000)];
const SPEEDS: [(&str, u16); 5] = [("duty-s160", 160), ("duty-s180", 180), ("duty-s210", 210), ("duty-s230", 230), ("duty-s250", 250)];
const ASKS: [(&str, &str); 7] = [("ask-height", "Say altitude"), ("ask-speed", "Say speed"), ("ask-heading", "Say heading"), ("ask-place", "Say position"), ("ask-dest", "Say destination"), ("ask-from", "Say point of departure"), ("ask-fuel", "Say fuel remaining")];
/// In the air, high enough and far enough from the runway to be led about.
fn steerable(m: &Movement) -> bool { matches!(m.stage, "guided" | "hold" | "join" | "away") || m.stage == "final" && m.nm > 3.6 || m.stage == "climb" && m.away.0 > 1.5 }
fn course(m: &Movement, by: f64) -> u16 { let h = ((m.heading + by) / 10.0).round() as i32 * 10; let h = h.rem_euclid(360); if h == 0 { 360 } else { h as u16 } }

/// What the player may tell a flight now: the usual answer first.
pub fn choices(m: &Movement, on: Page) -> Vec<Choice> {
    let mut v = vec![]; let mut add = |id, words: String| v.push(Choice { id, words });
    if on != Page::Main && (on == Page::Ask || steerable(m)) {
        match on {
            Page::Turn => for (id, by) in TURNS { let c = course(m, by); add(id, if by == 0.0 { format!("Fly heading {c:03}") } else { format!("Turn {} heading {c:03}", if by < 0.0 { "left" } else { "right" }) }) },
            Page::Height => for (id, ft) in HEIGHTS { if (ft as f64 - m.alt_ft).abs() > 300.0 { add(id, format!("{} and maintain {}", if (ft as f64) > m.alt_ft { "Climb" } else { "Descend" }, height(ft as f64).text)) } },
            Page::Speed => for (id, kt) in SPEEDS { add(id, format!("{} {kt} knots", if kt as f64 > m.kt { "Increase speed" } else { "Reduce speed" })) },
            _ => for (id, w) in ASKS { add(id, w.to_string()) } }
        add("duty-back", "Back".into()); return v
    }
    if m.trouble.is_some() && !m.cleared && matches!(m.stage, "final" | "join" | "climb") { add("duty-mayday", format!("{}: come in, runway {}, you are number one", if m.trouble.is_some_and(Trouble::mayday) { "Roger mayday" } else { "Roger pan-pan" }, m.runway)) }
    match m.stage {
        "hold" => { add("duty-approach", format!("Leave the hold, cleared approach runway {}", m.runway)); add("duty-divert", format!("Proceed to {}", m.to)) }
        "join" => if m.trouble.is_none() { add("duty-circle", "Join the holding pattern".into()) },
        "final" => { if !m.cleared { add("duty-land", format!("Cleared to land, runway {}", m.runway)); add("duty-continue", "Continue approach, expect late landing clearance".into()) } add("duty-around", "Go around".into()); if m.nm > 3.6 && m.trouble.is_none() { add("duty-circle", "Cancel approach, join the holding pattern".into()) } }
        "guided" => if m.out { add("duty-own", format!("Resume own navigation, direct {}", m.dest)) } else { add("duty-approach", format!("Cleared approach runway {}, report final", m.runway)); add("duty-circle", "Join the holding pattern".into()); if m.trouble.is_none() { add("duty-divert", format!("Proceed to {}", m.to)) } },
        "climb" if m.out && steerable(m) => add("duty-own", format!("Resume own navigation, direct {}", m.dest)),
        "gate" => if m.unclear { add("duty-clear", format!("Cleared to {}, runway {}, climb and maintain {}, squawk {}", m.dest, m.runway, height(m.first_ft).text, squawk(&m.call, &m.dest))); add("duty-standby", "Stand by for clearance".into()) } else if m.wish == Some(Wish::Push) { add("duty-push", "Start-up and push back approved".into()); add("duty-wait", "Hold position, expect push back in five minutes".into()) },
        "push" | "out" | "in" => {
            if m.wish == Some(Wish::Taxi) { add("duty-taxi", if m.stage == "in" { if m.stand.is_empty() { "Taxi to your stand".into() } else { format!("Taxi to stand {}", m.stand) } } else { format!("Taxi to holding point runway {}", m.runway) }) }
            if m.wish == Some(Wish::Cross) { add("duty-cross", format!("Cross runway {}", m.cross)) }
            if m.wish == Some(Wish::Depart) { add("duty-takeoff", format!("Cleared for take-off, runway {}", m.runway)); if m.first_ft > 0.0 { add("duty-climbout", format!("Climb and maintain {}, runway {}, cleared for take-off", height(m.first_ft).text, m.runway)) } add("duty-lineup", format!("Runway {}, line up and wait", m.runway)); add("duty-short", format!("Hold short of runway {}, traffic on final", m.runway)) }
            if m.held { add("duty-go", "Continue taxi".into()) } else if m.wish.is_none() { add("duty-hold", "Hold position".into()) } }
        "takeoff" => if !m.cleared { add("duty-takeoff", format!("Cleared for take-off, runway {}", m.runway)); if m.first_ft > 0.0 { add("duty-climbout", format!("Climb and maintain {}, runway {}, cleared for take-off", height(m.first_ft).text, m.runway)) } },
        _ => {} }
    if steerable(m) { add("duty-turn", "Turn ...".into()); add("duty-height", "Climb, descend ...".into()); add("duty-speed", "Speed ...".into()) }
    if m.stage != "gate" { add("duty-ask", "Say ...".into()) }
    v
}
pub fn permit(id: &str, m: &Movement) -> Option<Permit> {
    if let Some(t) = TURNS.iter().find(|t| t.0 == id) { return Some(Permit::Turn(course(m, t.1))) } if let Some(t) = HEIGHTS.iter().find(|t| t.0 == id) { return Some(Permit::Level(t.1)) } if let Some(t) = SPEEDS.iter().find(|t| t.0 == id) { return Some(Permit::Speed(t.1)) }
    Some(match id { "duty-own" => Permit::Own, "duty-land" => Permit::Land, "duty-around" => Permit::Around, "duty-push" => Permit::Push, "duty-taxi" => Permit::Taxi, "duty-cross" => Permit::Cross, "duty-lineup" => Permit::LineUp, "duty-takeoff" => Permit::TakeOff, "duty-hold" => Permit::Hold, "duty-go" => Permit::GoOn, "duty-mayday" => Permit::Land, "duty-climbout" => Permit::TakeOff, "duty-approach" => Permit::Approach, "duty-circle" => Permit::Circle, "duty-divert" => Permit::Divert, _ => return None }) }

/// What a pilot says who wants something.
fn request(m: &Movement, w: Wish) -> Words {
    let p = [("cs", &cs(m)), ("rwy", &runway(&m.runway)), ("x", &runway(&m.cross)), ("alt", &feet(m)), ("to", &Words::new(m.to.clone(), ""))];
    if m.unclear { let mut w = Words::new(format!("{}, {}A320, request clearance to {}", m.call, if m.stand.is_empty() { String::new() } else { format!("stand {}, ", m.stand) }, m.dest), ""); w.spoken.clear(); return w }
    match w { Wish::Land => fill(way(m, &["good day, {cs}, established runway {rwy}", "good day, {cs}, final runway {rwy}"]), &p), Wish::Push => fill(way(m, &["good day, {cs}, request start-up and push back", "{cs}, request push back"]), &p), Wish::Taxi => if m.stage == "in" { fill("{cs}[, runway vacated], request taxi", &p) } else { fill(way(m, &["{cs}, request taxi", "{cs}, ready for taxi"]), &p) }, Wish::Cross => fill("{cs}, holding short runway {x}", &p), Wish::Depart => fill(way(m, &["{cs}, ready for departure", "{cs}, runway {rwy}, ready for departure"]), &p),
        Wish::Approach => fill(way(m, &["{cs}, in the holding pattern, {alt}, request approach", "{cs}, still holding at {alt}, any news for us?", "{cs}, holding at {alt}, ready for the approach"]), &p), Wish::Divert => { let mut w = fill(way(m, &["{cs}, we cannot hold any longer, request diversion to {to}", "{cs}, fuel is getting low, we would like to divert to {to}"]), &p); w.spoken.clear(); w } Wish::TakeOff => fill("{cs}, lined up runway {rwy}, ready for departure", &p) }
}
/// What the controller says, and what the pilot repeats.
fn order(m: &Movement, id: &str, air: (f64, f64, f64)) -> Option<(Words, Words)> { let (a, mut b) = exchanged(m, id, air)?; b.text = crate::words::big(&b.text); Some((a, b)) }
fn exchanged(m: &Movement, id: &str, air: (f64, f64, f64)) -> Option<(Words, Words)> {
    let stand = if m.stand.is_empty() { Words::new("your stand", "parking") } else { let n = number(&m.stand); Words::new(format!("stand {}", n.text), format!("stand {}", n.spoken)) }; let p = [("cs", &cs(m)), ("rwy", &runway(&m.runway)), ("x", &runway(&m.cross)), ("w", &wind(air.0, air.1, air.2)), ("stand", &stand), ("alt", &height(((m.alt_ft + 700.0) / 500.0).ceil() * 500.0)), ("to", &Words::new(m.to.clone(), ""))]; let help = m.trouble.map_or("", |t| if t.mayday() { "mayday" } else { "pan-pan" });
    if id == "duty-mayday" { let mut a = fill(&format!("{{cs}}[, roger {help}, you are number one, the fire service is ready,] {{w}}, runway {{rwy}}, cleared to land"), &p); a.text = a.text.replace("ready, wind", "ready, wind"); return Some((a, fill("cleared to land runway {rwy}, [thank you,] {cs}", &p))) }
    if let Some(q) = ASKS.iter().find(|q| q.0 == id) {
        // The question is only written. The answer is spoken where somebody once said the like.
        let ask = |w: &str| Words::new(format!("{}, {w}", m.call), ""); let _ = q; let ft = height((m.alt_ft / 100.0).round() * 100.0); let kt = (m.kt / 5.0).round() * 5.0; let k = Words::new(format!("{kt:.0} knots"), format!("{} knots", crate::words::spell(&format!("{kt:.0}")))); let h = heading(m.heading); let far = number(m.away.0.round() as u32); let p = [("cs", &cs(m)), ("ft", &ft), ("k", &k), ("h", &h), ("d", &far), ("q", &quarter(m.away.1))]; let plain = |t: String| Words::new(t, "");
        return Some(match id {
            "ask-height" => (ask("say altitude"), fill(if m.vs_fpm > 300.0 { "{ft}, climbing, {cs}" } else if m.vs_fpm < -300.0 { "{ft}, descending, {cs}" } else { "{ft}, {cs}" }, &p)), "ask-speed" => (ask("say speed"), fill("{k}, {cs}", &p)), "ask-heading" => (ask("say heading"), fill("heading {h}, {cs}", &p)),
            "ask-place" => (ask("say position"), if m.away.0 < 1.5 { plain(format!("On the field, {}", m.call)) } else { fill("{d} miles {q}, {cs}", &p) }), "ask-dest" => (ask("say destination"), plain(format!("Our destination is {}, {}", m.dest, m.call))), "ask-from" => (ask("say point of departure"), plain(format!("We come from {}, {}", m.from, m.call))),
            _ => (ask("say fuel remaining"), plain(format!("Fuel for {:.0} minutes, {}", m.fuel_min, m.call))) })
    }
    if let Some(t) = TURNS.iter().find(|t| t.0 == id) { let h = heading(course(m, t.1) as f64); let p = [("cs", &cs(m)), ("h", &h)]; let w = if t.1 == 0.0 { "fly heading {h}" } else if t.1 < 0.0 { "turn left heading {h}" } else { "turn right heading {h}" }; return Some((fill(&format!("{{cs}}, {w}"), &p), { let mut b = fill(&format!("{w}, {{cs}}"), &p); b.text = b.text.replacen("fly ", "", 1); b })) }
    if let Some(t) = HEIGHTS.iter().find(|t| t.0 == id) { let h = height(t.1 as f64); let p = [("cs", &cs(m)), ("h", &h)]; let w = if t.1 as f64 > m.alt_ft { "climb and maintain {h}" } else { "descend and maintain {h}" }; return Some((fill(&format!("{{cs}}, {w}"), &p), fill(&format!("{w}, {{cs}}"), &p))) }
    if let Some(t) = SPEEDS.iter().find(|t| t.0 == id) { let k = number(t.1); let p = [("cs", &cs(m)), ("k", &k)]; let w = if t.1 as f64 > m.kt { "increase speed {k} knots" } else { "reduce speed {k} knots" }; return Some((fill(&format!("{{cs}}, {w}"), &p), fill("{k} knots, {cs}", &p))) }
    if id == "duty-approach" && m.stage == "guided" { return Some((fill("{cs}, cleared approach runway {rwy}, report final", &p), fill("cleared approach runway {rwy}, {cs}", &p))) } if id == "duty-circle" && m.stage == "guided" { return Some((fill("{cs}, join the holding pattern", &p), fill("we will hold, {cs}", &p))) }
    if id == "duty-clear" { let h = height(m.first_ft); let code = squawk(&m.call, &m.dest); let p = [("cs", &cs(m)), ("rwy", &runway(&m.runway)), ("h", &h)]; return Some((fill(&format!("{{cs}}, [cleared to {}, ]runway {{rwy}}, climb and maintain {{h}}[, squawk {code}]", m.dest), &p), fill(&format!("[cleared to {}, ]runway {{rwy}}, climb {{h}}[, squawk {code}], {{cs}}", m.dest), &p))) }
    let first = height(m.first_ft); let p = p.into_iter().chain([("first", &first)]).collect::<Vec<_>>();
    let (a, b) = match id {
        "duty-standby" => ("{cs}, <roger>[stand by for clearance]", "<roger>[standing by], {cs}"), "duty-wait" => ("{cs}, hold position[, expect push back in five minutes]", "hold position, {cs}"), "duty-short" => ("{cs}, hold short of runway {rwy}, traffic on final", "<roger>[holding short of runway] {rwy}, {cs}"), "duty-roger" => ("{cs}, roger", "roger, {cs}"), "duty-climbout" => ("{cs}, fly runway heading, climb and maintain {first}, {w}, runway {rwy}, cleared for take-off", "climb {first}, cleared for take-off runway {rwy}, {cs}"),
        "duty-own" => return Some((Words::new(format!("{}, resume own navigation, direct {}, goodbye", m.call, m.dest), ""), Words::new(format!("direct {}, thank you, goodbye, {}", m.dest, m.call), ""))),
        "duty-land" => ("{cs}, {w}, runway {rwy}, cleared to land", "cleared to land runway {rwy}, {cs}"), "duty-continue" => ("{cs}, continue approach runway {rwy}[, expect late landing clearance]", "continue approach, {cs}"), "duty-around" => ("{cs}, go around, I say again, go around", "going around, {cs}"),
        "duty-push" => ("{cs}, start-up and push back approved", "start-up and push back approved, {cs}"), "duty-taxi" if m.stage == "in" => ("{cs}, taxi to {stand}", "taxi to {stand}, {cs}"), "duty-taxi" => ("{cs}, taxi to holding point runway {rwy}", "taxi to holding point runway {rwy}, {cs}"),
        "duty-cross" => ("{cs}, cross runway {x}", "cross runway {x}, {cs}"), "duty-lineup" => ("{cs}, runway {rwy}, line up and wait", "line up and wait runway {rwy}, {cs}"), "duty-takeoff" => ("{cs}, {w}, runway {rwy}, cleared for take-off", "cleared for take-off runway {rwy}, {cs}"),
        "duty-hold" => ("{cs}, hold position", "hold position, {cs}"), "duty-go" => ("{cs}, continue taxi", "roger, {cs}"), "duty-approach" => ("{cs}, leave the holding pattern, cleared approach runway {rwy}", "cleared approach runway {rwy}, {cs}"), "duty-circle" => ("{cs}, climb {alt}, join the holding pattern", "climb {alt}, we will hold, {cs}"), "duty-divert" => ("{cs}, roger, proceed to {to}, goodbye", "proceeding to {to}, goodbye, {cs}"), "duty-departure" => ("{cs}, contact departure, goodbye", "contact departure, {cs}, goodbye"), _ => return None };
    Some((fill(a, &p), fill(b, &p)))
}

/// Going round again, and why.
fn round(m: &Movement) -> Words { fill(if m.blown { way(m, &["{cs}, going around[, wind shear]", "{cs}, going around[, too much wind]", "{cs}, going around[, the wind threw us off]"]) } else { "{cs}, going around" }, &[("cs", &cs(m))]) }
/// Has tried often enough.
fn off(m: &Movement) -> Words { Words::new(format!("{}, that was our last try, we divert to {}", m.call, m.to), "") }

struct Line { say: Say, after: Vec<(u32, Permit)>, long: f64 }
/// One frequency: one speaks, the others wait.
#[derive(Default)] pub struct Talk { queue: VecDeque<Line>, quiet: f64, /// Counts once the controller has finished the sentence.
    due: Vec<(u32, Permit)>, /// Who has a clearance, and heights that count once a flight has left the ground.
    briefed: HashSet<u32>, later: HashMap<u32, u32>, /// What each flight was last seen doing and asking.
    known: HashMap<u32, (&'static str, Option<Wish>, bool)>, /// Whose request has not been answered, and how long ago they last asked.
    asked: HashMap<u32, f64>, begun: bool, /// Whose trouble is known already.
    helped: HashSet<u32> }
pub struct Around<'a> { pub all: &'a [Movement], /// The airport's name on the radio.
    pub name: &'a str, /// Wind from, knots, gusts.
    pub air: (f64, f64, f64) }
/// Whether a flight has to be given its clearance first, and the height it will be cleared to; nothing at a field without a real plan of where everybody goes.
pub fn mark(m: &mut Movement, briefed: bool, floor_ft: f64) { m.first_ft = ((floor_ft + 2_900.0) / 1_000.0).ceil() * 1_000.0; m.unclear = m.stage == "gate" && m.wish == Some(Wish::Push) && !m.dest.is_empty() && !m.runway.is_empty() && !briefed }
impl Talk {
    /// The controller's words to this flight are still being said.
    pub fn answering(&self, id: u32) -> bool { self.due.iter().any(|d| d.0 == id) || self.queue.iter().any(|l| l.after.iter().any(|o| o.0 == id)) }
    pub fn briefed(&self, id: u32) -> bool { self.briefed.contains(&id) }
    pub fn busy(&self) -> bool { !self.queue.is_empty() || self.quiet > 0.0 }
    fn station(name: &str, v: Voice) -> String { format!("{name} {}", match v { Voice::Ground => "Ground", Voice::Approach => "Approach", _ => "Tower" }) }
    fn pilot(&mut self, m: &Movement, w: Words, first: bool) { let mut w = w; w.text = crate::words::big(&w.text); let line = Line { long: w.seconds(), say: Say { voice: voice(m), station: m.call.clone(), text: w.text, spoken: w.spoken }, after: vec![] }; if first { self.queue.push_front(line) } else { self.queue.push_back(line) } }
    fn exchange(&mut self, m: &Movement, id: &str, a: &Around, yes: Option<Permit>) { let v = desk(m.stage); let v = if id == "duty-takeoff" || id == "duty-lineup" || id == "duty-cross" { Voice::Tower } else { v }; let Some((said, back)) = order(m, id, a.air) else { return }; self.queue.push_back(Line { long: said.seconds(), say: Say { voice: v, station: Self::station(a.name, v), text: said.text, spoken: said.spoken }, after: yes.map(|p| (m.id, p)).into_iter().collect() }); self.pilot(m, back, false) }
    /// The next one speaks once the last has finished. Orders count from the end of the controller's words.
    fn speak(&mut self, dt: f64, says: &mut Vec<Say>, orders: &mut Vec<Order>) { self.quiet -= dt; if self.quiet > 0.0 { return } for (id, p) in std::mem::take(&mut self.due) { orders.push(Order(id, p)) } let Some(l) = self.queue.pop_front() else { return }; self.quiet = l.long + 0.7; self.due = l.after; says.push(l.say) }

    /// The player is the controller: pilots call when they want something, and again when nobody answers.
    pub fn serve(&mut self, dt: f64, a: &Around, says: &mut Vec<Say>, orders: &mut Vec<Order>) {
        self.helped.retain(|id| a.all.iter().any(|m| m.id == *id)); for m in a.all { if let Some(t) = m.trouble && self.helped.insert(m.id) { self.queue.retain(|l| l.say.station != m.call || !l.after.is_empty()); self.pilot(m, alarm(m, t), true); self.asked.insert(m.id, 0.0); } }
        self.briefed.retain(|id| a.all.iter().any(|m| m.id == *id)); self.later.retain(|id, _| a.all.iter().any(|m| m.id == *id)); for m in a.all { if m.stage == "climb" && steerable(m) && let Some(ft) = self.later.remove(&m.id) { orders.push(Order(m.id, Permit::Level(ft))) } }
        self.known.retain(|id, _| a.all.iter().any(|m| m.id == *id)); self.asked.retain(|id, _| a.all.iter().any(|m| m.id == *id && m.wish.is_some()));
        for m in a.all {
            let was = self.known.insert(m.id, (m.stage, m.wish, m.cleared)); let Some(w) = m.wish else { if m.stage == "climb" && was.is_some_and(|w| w.0 == "final") && !self.queue.iter().any(|l| l.say.station == m.call) { let w = round(m); self.pilot(m, w, true) } if m.stage == "away" && was.is_some_and(|w| w.0 == "climb") { let w = off(m); self.pilot(m, w, false) }  continue };
            let since = self.asked.get(&m.id).copied(); let fresh = was.is_none_or(|k| k.1 != Some(w)); let patience = if w == Wish::Land { 35.0 } else { 50.0 };
            if fresh && !self.answering(m.id) || since.is_some_and(|s| s > patience) { let words = request(m, w); self.pilot(m, words, w == Wish::Land && m.nm < 3.0); self.asked.insert(m.id, 0.0); } else if let Some(s) = self.asked.get_mut(&m.id) { *s += dt } else { self.asked.insert(m.id, 0.0); }
        }
        self.speak(dt, says, orders)
    }
    /// The player has chosen something to say to this flight. Their own words go before what is still waiting.
    pub fn answer(&mut self, m: &Movement, id: &str, a: &Around) {
        self.queue.retain(|l| l.say.station != m.call || !l.after.is_empty()); let rest = std::mem::take(&mut self.queue); self.exchange(m, id, a, permit(id, m)); self.asked.insert(m.id, 0.0);
        if id == "duty-clear" { self.agree(m, a) } if id == "duty-climbout" { self.later.insert(m.id, m.first_ft as u32); }
        self.queue.extend(rest); self.quiet = self.quiet.min(0.5);
    }
    /// The clearance was read back; the pilots call again when their doors are closed.
    fn agree(&mut self, m: &Movement, a: &Around) { let w = fill("{cs}, <roger>[read back correct, call me when ready for push back]", &[("cs", &cs(m))]); self.queue.push_back(Line { long: w.seconds(), say: Say { voice: Voice::Ground, station: Self::station(a.name, Voice::Ground), text: w.text, spoken: w.spoken }, after: vec![] }); self.briefed.insert(m.id); self.asked.insert(m.id, 36.0); }
    /// The player has typed something to a flight. What makes sense just now is done and read back; the rest is refused, or not understood.
    pub fn typed(&mut self, m: &Movement, text: &str, a: &Around) {
        let list = typed::words(text); let told = typed::understand(&list); let (mut said, mut back, mut orders, mut no): (Vec<Words>, Vec<Words>, Vec<Permit>, Option<&str>) = default(); let mut agreed = false; let (r, x, w) = (runway(&m.runway), runway(&m.cross), wind(a.air.0, a.air.1, a.air.2)); let lifts = matches!(m.wish, Some(Wish::Depart | Wish::TakeOff)) || m.stage == "takeoff" && !m.cleared;
        for t in &told {
            let near = steerable(m); let ground = matches!(m.stage, "gate" | "push" | "out" | "in"); let mut yes = |s: Words, b: Words, p: Option<Permit>| { said.push(s); back.push(b); orders.extend(p) }; let p = |s: &str| fill(s, &[("r", &r), ("x", &x), ("w", &w)]); let same = |s: &str| (p(s), p(s));
            match *t {
                Told::Turn(h, side) if near => { let by = (h as f64 - m.heading + 540.0).rem_euclid(360.0) - 180.0; let n = heading(h as f64); let s = fill(if side < 0 || side == 0 && by < -5.0 { "turn left heading {h}" } else if side > 0 || by > 5.0 { "turn right heading {h}" } else { "fly heading {h}" }, &[("h", &n)]); yes(s.clone(), s, Some(Permit::Turn(h))) }
                Told::Level(ft) if near => { let h = height(ft as f64); let s = if ft as f64 > m.alt_ft + 150.0 { "climb and maintain {h}" } else if (ft as f64) < m.alt_ft - 150.0 { "descend and maintain {h}" } else { "maintain {h}" }; let s = fill(s, &[("h", &h)]); yes(s.clone(), s, Some(Permit::Level(ft))) }
                Told::Level(ft) if lifts || m.stage == "takeoff" => { let s = fill("climb and maintain {h}", &[("h", &height(ft as f64))]); self.later.insert(m.id, ft); yes(s.clone(), s, None) }
                Told::Speed(k) if near => { let n = number(k); yes(fill("[speed ]{k} knots", &[("k", &n)]), fill("[speed ]{k} knots", &[("k", &n)]), Some(Permit::Speed(k))) }
                Told::Land if m.stage == "final" => yes(p("{w}, runway {r}, cleared to land"), p("cleared to land runway {r}"), Some(Permit::Land)), Told::Around if m.stage == "final" => yes(p("go around, I say again, go around"), p("going around"), Some(Permit::Around)),
                Told::Continue if m.stage == "final" => { let (s, b) = same("continue approach"); yes(s, b, None) } Told::Approach if matches!(m.stage, "hold" | "guided") && !m.out => { let (s, b) = same("cleared approach runway {r}"); yes(s, b, Some(Permit::Approach)) }
                Told::TakeOff if lifts => yes(p("{w}, runway {r}, cleared for take-off"), p("cleared for take-off runway {r}"), Some(Permit::TakeOff)), Told::LineUp if m.wish == Some(Wish::Depart) => { let (s, b) = same("runway {r}, line up and wait"); yes(s, b, Some(Permit::LineUp)) } Told::Short if ground => { let (s, _) = same("hold short of runway {r}"); yes(s, p("<roger>[holding short of runway] {r}"), None) }
                Told::Cross if m.wish == Some(Wish::Cross) => { let (s, b) = same("cross runway {x}"); yes(s, b, Some(Permit::Cross)) } Told::Push if m.wish == Some(Wish::Push) => { let (s, b) = same("start-up and push back approved"); self.briefed.insert(m.id); yes(s, b, Some(Permit::Push)) }
                Told::Taxi if m.wish == Some(Wish::Taxi) => { let s = if m.stage != "in" { p("taxi to holding point runway {r}") } else if m.stand.is_empty() { p("taxi to parking") } else { fill("taxi to stand {n}", &[("n", &number(&m.stand))]) }; yes(s.clone(), s, Some(Permit::Taxi)) }
                Told::Hold if matches!(m.stage, "push" | "out" | "in") => { let (s, b) = same("hold position"); yes(s, b, Some(Permit::Hold)) } Told::GoOn if m.held => yes(p("continue taxi"), p("roger"), Some(Permit::GoOn)),
                Told::Circle if m.stage == "final" && m.nm > 3.6 || matches!(m.stage, "guided" | "join") && !m.out => yes(p("join the holding pattern"), p("we will hold"), Some(Permit::Circle)), Told::Divert if matches!(m.stage, "hold" | "guided") && !m.out => { let s = Words::new(format!("proceed to {}", m.to), ""); yes(s.clone(), s, Some(Permit::Divert)) }
                Told::Own if m.out && near => { let s = Words::new(format!("resume own navigation, direct {}", m.dest), ""); yes(s.clone(), s, Some(Permit::Own)) } Told::Clear if m.unclear => { agreed = true; let (s, b) = same("runway {r}"); yes(s, b, None) }
                Told::Ask(q) => if let Some((s, b)) = order(m, q, a.air) { let strip = |w: Words| Words::new(w.text.replace(&format!(", {}", m.call), "").replace(&format!("{}, ", m.call), ""), w.spoken.replace(&format!(" {}", m.spoken), "")); yes(strip(s), strip(b), None) },
                Told::Bye => yes(p("goodbye"), p("goodbye"), None), Told::Roger => yes(p("roger"), p("roger"), None),
                _ => no = no.or(Some(match t { Told::Turn(..) | Told::Level(_) | Told::Speed(_) if ground => "we are still on the ground", Told::Turn(..) | Told::Level(_) | Told::Speed(_) => "we are too low", Told::Land | Told::Around | Told::Continue => "we are not on final", Told::TakeOff | Told::LineUp => "we are not at the runway yet", Told::Approach => if m.stage == "final" { "we are established already" } else { "we are not ready for the approach" }, _ => "we did not ask for that" })) }
        }
        // The controller's own words are shown as they were typed; what is heard is put together from the same orders.
        let own = typed::called(&list, std::slice::from_ref(m)).is_some(); let v = if orders.iter().any(|p| matches!(p, Permit::TakeOff | Permit::LineUp | Permit::Cross)) { Voice::Tower } else { desk(m.stage) }; let join = |all: &[Words]| all.iter().map(|w| w.spoken.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "); let mut text = text.trim().trim_end_matches('.').to_string(); if !own { text = format!("{}, {text}", m.call) }
        let line = Line { say: Say { voice: v, station: Self::station(a.name, v), text: crate::words::big(&text), spoken: if said.is_empty() { String::new() } else { format!("{} {}", m.spoken, join(&said)) } }, long: Words::new(text, "").seconds().min(7.0), after: orders.into_iter().map(|p| (m.id, p)).collect() };
        self.queue.retain(|l| l.say.station != m.call || !l.after.is_empty()); let rest = std::mem::take(&mut self.queue); self.queue.push_back(line);
        let answer = if told.is_empty() { Words::new(format!("say again, {}", m.call), format!("say again {}", m.spoken)) } else if back.is_empty() { Words::new(format!("unable, {}, {}", no.unwrap_or("we cannot do that"), m.call), format!("unable {}", m.spoken)) } else { let t = back.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(", "); Words::new(format!("{}{}, {}", if agreed { format!("cleared to {}, ", m.dest) } else { String::new() }, t, m.call), format!("{} {}", join(&back), m.spoken)) };
        self.pilot(m, answer, false); if agreed { self.agree(m, a) } else { self.asked.insert(m.id, 0.0); } self.queue.extend(rest); self.quiet = self.quiet.min(0.5);
    }
    /// The player flies and is tuned to `on`: what the others do is said as it happens, one conversation at a time.
    pub fn overhear(&mut self, dt: f64, a: &Around, on: Voice, silent: bool, says: &mut Vec<Say>) {
        self.known.retain(|id, _| a.all.iter().any(|m| m.id == *id)); let first = !std::mem::replace(&mut self.begun, true);
        for m in a.all {
            let near = m.stage == "final" && m.nm < 4.0; let was = self.known.insert(m.id, (m.stage, m.wish, near)); if first { continue } let Some((stage, _, was_near)) = was else { if m.stage == "final" && on == Voice::Approach && !self.busy() { let w = request(m, Wish::Land); self.pilot(m, w, false) } continue };
            // Somebody who needs help is heard on every frequency, and before everything else.
            if let Some(t) = m.trouble && !silent && self.helped.insert(m.id) { self.queue.clear(); self.pilot(m, alarm(m, t), true); let near = m.stage == "final"; let w = Words::new(format!("{}, roger {}, runway {} is yours, you are number one, the fire service is ready", m.call, if t.mayday() { "mayday" } else { "pan-pan" }, m.runway), ""); let v = if near { Voice::Tower } else { Voice::Approach }; self.queue.push_back(Line { long: w.seconds(), say: Say { voice: v, station: Self::station(a.name, v), text: w.text, spoken: w.spoken }, after: vec![] }); continue }
            // Too much at once would only be noise; what comes while others speak is left out.
            if silent || self.busy() { continue }
            match (stage, m.stage) {
                ("gate", "push") if on == Voice::Ground => { let w = request(m, Wish::Push); self.pilot(m, w, false); self.exchange(m, "duty-push", a, None) }
                ("push", "out") if on == Voice::Ground => { let w = request(&Movement { stage: "push", ..m.clone() }, Wish::Taxi); self.pilot(m, w, false); self.exchange(&Movement { stage: "push", ..m.clone() }, "duty-taxi", a, None) }
                ("roll", "in") if on == Voice::Ground || on == Voice::Tower => { let w = request(m, Wish::Taxi); self.pilot(m, w, false); self.exchange(m, "duty-taxi", a, None) }
                ("out", "takeoff") if on == Voice::Tower => { let w = request(&Movement { stage: "out", ..m.clone() }, Wish::Depart); self.pilot(m, w, false); self.exchange(m, "duty-takeoff", a, None) }
                ("takeoff", "climb") if on == Voice::Tower => self.exchange(m, "duty-departure", a, None),
                ("final", "climb") if on == Voice::Tower => { let w = round(m); self.pilot(m, w, false) }
                ("final" | "join", "hold") if on != Voice::Ground => self.exchange(m, "duty-circle", a, None),
                ("hold", "join") if on == Voice::Approach => { let w = request(m, Wish::Approach); self.pilot(m, w, false); self.exchange(&Movement { stage: "hold", ..m.clone() }, "duty-approach", a, None) }
                ("hold", "away") if on == Voice::Approach => { let w = request(m, Wish::Divert); self.pilot(m, w, false); self.exchange(&Movement { stage: "hold", ..m.clone() }, "duty-divert", a, None) }
                ("climb", "join") if on == Voice::Approach && m.trouble.is_none() => { let w = fill("{cs}, request another approach", &[("cs", &cs(m))]); self.pilot(m, w, false); self.exchange(&Movement { stage: "hold", ..m.clone() }, "duty-approach", a, None) }
                ("climb", "away") if on != Voice::Ground => { let w = off(m); self.pilot(m, w, false) }
                ("final", "final") if on == Voice::Tower && near && !was_near => { let w = fill("{cs}, final runway {rwy}", &[("cs", &cs(m)), ("rwy", &runway(&m.runway))]); self.pilot(m, w, false); self.exchange(m, "duty-land", a, None) }
                _ => {} }
        }
        if silent && self.quiet <= 0.0 { self.queue.clear() } self.speak(dt, says, &mut vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flight(id: u32, stage: &'static str, wish: Option<Wish>) -> Movement { Movement { id, call: "Swiss 482".into(), spoken: "swiss four eight two".into(), stage, wish, waited: 0.0, held: false, cleared: false, runway: "35L".into(), cross: "35R".into(), stand: "33".into(), nm: 8.0, pos: Default::default(), kt: 0.0, alt_ft: 3_000.0, trouble: None, blown: false, to: "Geneva".into(), ..Default::default() } }
    fn around(all: &[Movement]) -> Around<'_> { Around { all, name: "Lyon", air: (350.0, 9.0, 9.0) } }
    #[test] fn a_pilot_asks_the_player_answers_and_the_order_counts_after_the_words() {
        let mut t = Talk::default(); let (mut says, mut orders) = (vec![], vec![]); let all = [flight(7, "gate", Some(Wish::Push))];
        for _ in 0..100 { t.serve(0.1, &around(&all), &mut says, &mut orders) } assert_eq!(says.len(), 1); assert_eq!(says[0].text, "Good day, Swiss 482, request start-up and push back"); assert_eq!(says[0].spoken, "good day swiss four eight two request start up and push back"); assert_eq!(says[0].voice, Voice::Other(1)); assert!(orders.is_empty());
        let c = choices(&all[0], Page::Main); assert_eq!(c.iter().map(|c| c.id).collect::<Vec<_>>(), ["duty-push", "duty-wait"]); t.answer(&all[0], c[0].id, &around(&all)); let done = [flight(7, "push", None)]; for k in 0..100 { t.serve(0.1, &around(if orders.is_empty() { &all } else { &done }), &mut says, &mut orders); if k == 1 { assert_eq!(orders.len(), 0) } }
        assert_eq!(orders.len(), 1); assert_eq!((orders[0].0, orders[0].1), (7, Permit::Push)); assert_eq!(says.iter().map(|s| s.text.as_str()).collect::<Vec<_>>()[1..], ["Swiss 482, start-up and push back approved", "Start-up and push back approved, Swiss 482"]); assert_eq!((says[1].voice, says[1].station.as_str()), (Voice::Ground, "Lyon Ground"));
    }
    #[test] fn a_clearance_is_given_and_read_back_before_the_push() {
        let mut m = Movement { dest: "Geneva".into(), ..flight(7, "gate", Some(Wish::Push)) }; let mut t = Talk::default(); let (mut says, mut orders) = (vec![], vec![]); let run = |t: &mut Talk, m: &mut Movement, s: usize, says: &mut Vec<Say>, orders: &mut Vec<Order>| for _ in 0..s * 10 { mark(m, t.briefed(m.id), 821.0); t.serve(0.1, &around(std::slice::from_ref(m)), says, orders) };
        run(&mut t, &mut m, 8, &mut says, &mut orders); assert_eq!(says[0].text, "Swiss 482, stand 33, A320, request clearance to Geneva"); let c = choices(&m, Page::Main); assert_eq!(c[0].id, "duty-clear"); assert!(c[0].words.contains("climb and maintain 4,000 feet, squawk "), "{}", c[0].words);
        t.answer(&m, "duty-clear", &around(std::slice::from_ref(&m))); run(&mut t, &mut m, 60, &mut says, &mut orders); println!("{}", says.iter().map(|s| format!("{}: {} | {}", s.station, s.text, s.spoken)).collect::<Vec<_>>().join("\n")); assert!(says[2].text.contains("squawk") && says[3].text.contains("read back correct")); assert!(says[4].text.contains("push back"), "asks by itself once cleared"); assert!(orders.is_empty()); assert_eq!(choices(&m, Page::Main)[0].id, "duty-push");
    }
    #[test] fn what_is_typed_is_done_and_read_back() {
        let say = |m: Movement, text: &str| { let mut t = Talk::default(); let (mut says, mut orders) = (vec![], vec![]); t.typed(&m, text, &around(std::slice::from_ref(&m))); for _ in 0..200 { let quiet = Movement { wish: None, ..m.clone() }; t.serve(0.1, &around(std::slice::from_ref(&quiet)), &mut says, &mut orders) } println!("{}\n{} | {}", says[0].text, says[1].text, says[1].spoken); (says[0].text.clone(), says[1].text.clone(), orders.into_iter().map(|o| o.1).collect::<Vec<_>>()) };
        let up = Movement { alt_ft: 6_000.0, heading: 10.0, ..flight(4, "guided", Some(Wish::Approach)) }; let (a, b, o) = say(up.clone(), "turn left heading 330, descend and maintain 4,000, reduce speed 180"); assert_eq!(a, "Swiss 482, turn left heading 330, descend and maintain 4,000, reduce speed 180"); assert_eq!(b, "Turn left heading 330, descend and maintain 4,000 feet, speed 180 knots, Swiss 482"); assert_eq!(o, [Permit::Turn(330), Permit::Level(4_000), Permit::Speed(180)]);
        let (a, b, o) = say(flight(4, "final", Some(Wish::Land)), "swiss 482 cleared to land 35L"); assert_eq!((a.as_str(), b.as_str(), &o[..]), ("Swiss 482 cleared to land 35L", "Cleared to land runway 35L, Swiss 482", &[Permit::Land][..]));
        let (_, b, o) = say(flight(4, "gate", Some(Wish::Push)), "climb and maintain 5000"); assert!(b.starts_with("Unable, we are still on the ground") && o.is_empty(), "{b}"); assert_eq!(say(up, "how is the family").1, "Say again, Swiss 482");
        let (_, b, o) = say(flight(4, "out", Some(Wish::Depart)), "fly runway heading, climb and maintain 4k feet, runway 35L cleared for takeoff"); assert!(b.contains("climb and maintain 4,000 feet") || b.contains("Climb and maintain 4,000 feet"), "{b}"); assert_eq!(o, [Permit::TakeOff]);
    }
    #[test] fn who_is_not_answered_asks_again() { let mut t = Talk::default(); let (mut says, mut o) = (vec![], vec![]); let all = [flight(7, "final", Some(Wish::Land))]; for _ in 0..800 { t.serve(0.1, &around(&all), &mut says, &mut o) } assert_eq!(says.len(), 3, "{says:?}") }
    #[test] fn every_choice_can_be_said() {
        let mut n = 0; for stage in ["final", "roll", "in", "gate", "push", "out", "takeoff", "climb", "hold", "join", "away", "guided"] { for trouble in [None, Some(Trouble::Smoke), Some(Trouble::Ill)] { for wish in [None, Some(Wish::Approach), Some(Wish::Divert), Some(Wish::Land), Some(Wish::Push), Some(Wish::Taxi), Some(Wish::Cross), Some(Wish::Depart), Some(Wish::TakeOff)] { for held in [false, true] { let m = Movement { held, trouble, ..flight(1, stage, wish) }; for c in [Page::Main, Page::Turn, Page::Height, Page::Speed, Page::Ask].into_iter().flat_map(|p| choices(&m, p)) { if page(c.id).is_some() { continue } n += 1; let (a, b) = order(&m, c.id, (350.0, 9.0, 9.0)).unwrap(); assert!(a.text.contains("Swiss 482") && b.text.contains("Swiss 482"), "{a:?} {b:?}"); assert!(permit(c.id, &m).is_some() || ["duty-continue", "duty-short", "duty-wait", "duty-standby", "duty-roger", "duty-clear"].contains(&c.id) || c.id.starts_with("ask-"), "{}", c.id) } } } } } assert!(n > 20);
    }
    #[test] fn somebody_in_trouble_is_heard_first_and_everywhere() {
        let sick = |t| Movement { trouble: t, ..flight(3, "final", Some(Wish::Land)) }; let mut t = Talk::default(); let mut says = vec![]; for x in [None, Some(Trouble::Engine)] { for _ in 0..200 { t.overhear(0.1, &around(&[sick(x)]), Voice::Ground, false, &mut says) } }
        let all: Vec<_> = says.iter().map(|s| s.text.as_str()).collect(); assert_eq!(all.len(), 2, "{all:?}"); assert!(all[0].starts_with("Mayday, mayday, mayday, Swiss 482, engine failure") && all[1].contains("number one"));
        let mut t = Talk::default(); let (mut says, mut orders) = (vec![], vec![]); let m = sick(Some(Trouble::Ill)); for _ in 0..150 { t.serve(0.1, &around(std::slice::from_ref(&m)), &mut says, &mut orders) } assert!(says[0].text.starts_with("Pan-pan"), "{says:?}"); let c = choices(&m, Page::Main); assert_eq!(c[0].id, "duty-mayday"); t.answer(&m, c[0].id, &around(std::slice::from_ref(&m))); for _ in 0..200 { t.serve(0.1, &around(std::slice::from_ref(&m)), &mut says, &mut orders) } assert_eq!((orders[0].0, orders[0].1), (3, Permit::Land)); println!("{}", says.iter().map(|s| format!("{}: {}", s.station, s.text)).collect::<Vec<_>>().join("\n"));
    }
    #[test] fn one_leads_a_flight_and_asks_it_things() {
        let m = Movement { alt_ft: 6_020.0, kt: 233.0, heading: 6.0, vs_fpm: -900.0, fuel_min: 48.0, away: (12.2, 350.0), from: "Zürich".into(), dest: "Lyon".into(), ..flight(4, "guided", None) }; let id = |p| choices(&m, p).into_iter().map(|c| c.id).collect::<Vec<_>>(); println!("{:?}", id(Page::Main)); assert!(id(Page::Main).len() <= 9 && id(Page::Ask).len() <= 9);
        assert_eq!(permit("duty-l20", &m), Some(Permit::Turn(350))); assert_eq!(permit("duty-l45", &m), Some(Permit::Turn(320))); assert_eq!(permit("duty-h4", &m), Some(Permit::Level(4_000))); assert!(!id(Page::Height).contains(&"duty-h6"));
        for (i, want) in [("ask-height", "6,000 feet, descending, Swiss 482"), ("ask-speed", "235 knots, Swiss 482"), ("ask-heading", "Heading 010, Swiss 482"), ("ask-place", "12 miles north, Swiss 482"), ("ask-dest", "Our destination is Lyon, Swiss 482"), ("ask-from", "We come from Zürich, Swiss 482"), ("ask-fuel", "Fuel for 48 minutes, Swiss 482"), ("duty-r90", "Turn right heading 100, Swiss 482"), ("duty-h4", "Descend and maintain 4,000 feet, Swiss 482"), ("duty-s180", "180 knots, Swiss 482")] { let (a, b) = order(&m, i, (0.0, 5.0, 5.0)).unwrap(); println!("{} | {} | {}", a.text, b.text, b.spoken); assert_eq!(b.text, want) }
        for s in ["final", "climb", "gate", "in", "takeoff", "hold", "join"] { let m = Movement { stage: s, wish: Some(Wish::Land), trouble: Some(Trouble::Ill), ..m.clone() }; assert!(choices(&m, Page::Main).len() <= 9, "{s}: more than there are keys") }
    }
    #[test] fn those_who_circle_ask_and_are_let_in_or_sent_on() {
        let m = |w| Movement { alt_ft: 3_800.0, ..flight(4, "hold", Some(w)) }; for w in [Wish::Approach, Wish::Divert] { let r = request(&m(w), w); println!("{} | {}", r.text, r.spoken); for id in ["duty-approach", "duty-divert"] { let (a, b) = order(&m(w), id, (0.0, 5.0, 5.0)).unwrap(); println!("  {} | {}", a.text, b.text) } } assert_eq!(choices(&m(Wish::Approach), Page::Main).iter().map(|c| c.id).collect::<Vec<_>>(), ["duty-approach", "duty-divert", "duty-turn", "duty-height", "duty-speed", "duty-ask"]);
        let mut t = Talk::default(); let mut says = vec![]; for s in ["hold", "join"] { for _ in 0..200 { t.overhear(0.1, &around(&[flight(4, s, None)]), Voice::Approach, false, &mut says) } } assert_eq!(says.len(), 3, "{says:?}"); assert!(says[1].station.ends_with("Approach"));
    }
    #[test] fn one_listens_in_to_the_station_one_is_tuned_to() {
        let mut t = Talk::default(); let mut says = vec![]; for _ in 0..10 { t.overhear(0.1, &around(&[flight(3, "gate", None)]), Voice::Ground, false, &mut says) } assert!(says.is_empty()); for _ in 0..300 { t.overhear(0.1, &around(&[flight(3, "push", None)]), Voice::Ground, false, &mut says) } assert_eq!(says.len(), 3); assert_eq!(says[1].voice, Voice::Ground);
        let mut t = Talk::default(); let mut says = vec![]; for s in ["gate", "push"] { for _ in 0..100 { t.overhear(0.1, &around(&[flight(3, s, None)]), Voice::Tower, false, &mut says) } } assert!(says.is_empty(), "the tower does not hear the ground");
        let mut t = Talk::default(); for s in ["gate", "push"] { for _ in 0..100 { t.overhear(0.1, &around(&[flight(3, s, None)]), Voice::Ground, true, &mut says) } } assert!(says.is_empty(), "nobody talks into the player's own conversation");
    }
}
