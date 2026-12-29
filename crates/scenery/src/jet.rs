//! How airliners come and go at a large airport: down the approach, off the runway, to a gate, and out again. No engine code; everything is in metres and degrees.
use crate::taxi::{Lane, Net, Way, heading, way};
use bevy::math::DVec2;
use common::radio::{Permit, Trouble, Wish};
use common::liner::{Frame, liner_of};
use std::f64::consts::PI;

/// From the middle of the aircraft to its nose wheel, and half its span.
const NOSE: f64 = 11.0; const TAN3: f64 = 0.0524;
/// The player, as the other pilots see them. `high` is above the sea.
#[derive(Clone, Copy, Debug)] pub struct Player { pub at: DVec2, pub high: f64, pub vel: DVec2, pub on_ground: bool, /// Has called mayday.
    pub first: bool }
impl Player {
    /// On the runway, or about to land on it.
    fn claims(&self, l: &Lane, floor: f64) -> bool {
        let (along, right) = l.along_right(self.at); let above = self.high - floor; if l.holds(self.at, 70.0) && above < 150.0 { return true }
        // For somebody in need all runways are kept free.
        if self.first && !self.on_ground && self.at.length() < 11_000.0 && above < 1_500.0 { return true }
        if self.on_ground || above > 700.0 { return false } let before = if along < 0.0 { -along } else { along - l.length }; let nearing = self.vel.dot(l.dir) * if along < 0.0 { 1.0 } else { -1.0 } > 15.0;
        (along < 0.0 || along > l.length) && before < 7_000.0 && right.abs() < 150.0 + before * 0.15 && nearing
    }
}
#[derive(Clone, Debug)] enum To { Gate(usize), Runway(usize, f64) }
#[derive(Clone, Debug)] enum Leg {
    /// Metres left to where the wheels should touch.
    Final { lane: usize, sign: f64, left: f64 },
    Roll { lane: usize, sign: f64 },
    Taxi { way: Way, s: f64, next: usize, to: To },
    Gate { gate: usize, wait: f64 },
    /// Tail first, and then a moment to let the tug go.
    Push { back: Way, s: f64, out: Way, lane: usize, sign: f64, pause: f64 },
    TakeOff { lane: usize, sign: f64, wait: f64 },
    Climb { lane: usize, to: f64 },
    /// Round and round on a racetrack before the approach: towards the fix, a turn, a minute away from it, and a turn back.
    Hold { lane: usize, sign: f64, phase: u8, t: f64 },
    /// On the way to the approach past these places.
    Join { lane: usize, sign: f64, by: Vec<DVec2> },
    /// Heading, height and speed come from the controller; without them it flies to the beginning of the approach by itself.
    Vector { lane: usize, sign: f64 },
    Gone,
}
#[derive(Clone, Debug)] pub struct Jet { pub id: u32, pub at: DVec2, /// Of the wheels, or where they would be, above the sea.
    pub high: f64, pub speed: f64, pub climb: f64, pub heading: f64, pub pitch: f64, pub bank: f64, /// How hard the engines work, 0 to 1.
    pub power: f64, pub gear: bool, leg: Leg, still: f64, stuck: f64, patience: f64, inside: Option<usize>, since: f64, /// What the controller has allowed so far, one bit each, and what this one waits for.
    may: u16, pub wish: Option<Wish>, pub waited: f64, pub held: bool,
    /// What is wrong on board, and in how many seconds they say so.
    fault: Option<Trouble>, tells: f64, /// The wind has sent it round again; whether it has met the gusts yet; how often it has tried; how long it has circled; and that it has given up.
    pub blown: bool, met: bool, tries: u8, circled: f64, away: bool, /// Metres to the right of the approach while it is still sliding onto it, and the height it circles at.
    off: f64, level: f64, /// What the controller wants flown: heading, metres above the sea, metres a second. And seconds since the last word.
    head: Option<f64>, high_to: Option<f64>, fast: Option<f64>, steer: bool, silence: f64,
    /// The heading to where it is going, on its way out, and seconds of fuel.
    pub course: Option<f64>, pub out: bool, pub fuel: f64 }
/// What the others need to know about one of them.
#[derive(Clone, Copy)] struct Seen { /// Half its span.
    half: f64, id: u32, at: DVec2, ground: bool, parked: bool, pushed: bool, claims: Option<usize>, /// Metres to the touchdown on the approach; the height in the holding pattern; needs to go first.
    left: Option<f64>, holds: Option<f64>, first: bool, /// Where its middle will be on the next metres, for those who taxi.
    path: Option<[DVec2; AHEAD]> }
/// How many points ahead others can see, and how far apart they are.
const AHEAD: usize = 12; const EACH: f64 = 9.0;
#[derive(Clone, Copy, Debug)] pub enum Event { /// The main wheels meet the runway here at this speed.
    Touch { at: DVec2, heading: f64, speed: f64, /// Half the distance between its main legs.
        track: f64 }, /// Two could not get past each other, and one has been taken away.
    Stuck }

impl Jet {
    /// The body that flies under this number.
    pub fn frame(&self) -> &'static Frame { liner_of(self.id).frame }
    fn may(&self, p: Permit) -> bool { self.may & p.bit() != 0 }
    /// The controller has spoken.
    pub fn told(&mut self, p: Permit) { self.silence = 0.0; match p {
        Permit::Turn(h) => { self.head = Some(h as f64); self.steer = true } Permit::Level(ft) => { self.high_to = Some(ft as f64 * 0.3048); self.steer = true } Permit::Speed(kt) => self.fast = Some(kt.clamp(140, 300) as f64 * 0.5144),
        Permit::Own => { (self.head, self.high_to, self.fast) = (None, None, None); self.may &= !Permit::Land.bit(); self.steer = !self.out; if self.out { self.away = true } }
        Permit::Hold => self.held = true, Permit::GoOn => self.held = false, Permit::Circle => { self.may &= !(Permit::Land.bit() | Permit::Approach.bit()); self.may |= p.bit() } Permit::Around => { self.may &= !(Permit::Land.bit()); self.may |= p.bit() } _ => { self.may |= p.bit(); self.held = false } } self.wish = None; self.waited = 0.0 }
    pub fn cleared(&self) -> bool { match self.leg { Leg::Final { .. } => self.may(Permit::Land), Leg::TakeOff { .. } => self.may(Permit::TakeOff), _ => false } }
    /// Metres to the touchdown, for those who come in.
    pub fn left(&self) -> Option<f64> { match self.leg { Leg::Final { left, .. } => Some(left), _ => None } }
    /// What is wrong, once they have told.
    pub fn trouble(&self) -> Option<Trouble> { self.fault.filter(|_| self.tells <= 0.0) }
    pub fn aloft(&self) -> bool { matches!(self.leg, Leg::Final { .. } | Leg::Climb { .. } | Leg::Hold { .. } | Leg::Join { .. } | Leg::Vector { .. }) }
    /// The runway it lands on, starts from or is on its way to, and which way; the one it is about to cross; and its gate.
    pub fn runway(&self) -> Option<(usize, f64)> { match &self.leg { Leg::Final { lane, sign, .. } | Leg::Hold { lane, sign, .. } | Leg::Join { lane, sign, .. } | Leg::Vector { lane, sign } | Leg::Roll { lane, sign } | Leg::Push { lane, sign, .. } | Leg::TakeOff { lane, sign, .. } | Leg::Taxi { to: To::Runway(lane, sign), .. } => Some((*lane, *sign)), _ => None } }
    pub fn crossing(&self) -> Option<usize> { match &self.leg { Leg::Taxi { way, next, .. } => way.stops.get(*next).map(|s| s.1), _ => None } }
    pub fn gate(&self) -> Option<usize> { match &self.leg { Leg::Gate { gate, .. } | Leg::Taxi { to: To::Gate(gate), .. } => Some(*gate), _ => None } }
    pub fn on_ground(&self) -> bool { !self.aloft() && self.climb == 0.0 }
    /// The gate where people are getting on or off.
    pub fn boarding(&self) -> Option<usize> { match self.leg { Leg::Gate { gate, wait } if wait > 50.0 => Some(gate), _ => None } }
    pub fn at_gate(&self) -> bool { matches!(self.leg, Leg::Gate { .. }) }
    pub fn gone(&self) -> bool { matches!(self.leg, Leg::Gone) }
    /// Strobes and landing lights belong to the runway and the air.
    pub fn bright(&self) -> bool { matches!(self.leg, Leg::Final { .. } | Leg::Roll { .. } | Leg::TakeOff { .. }) || self.aloft() }
    pub fn stage(&self) -> &'static str { match self.leg { Leg::Final { .. } => "final", Leg::Roll { .. } => "roll", Leg::Taxi { to: To::Gate(_), .. } => "in", Leg::Taxi { .. } => "out", Leg::Gate { .. } => "gate", Leg::Push { .. } => "push", Leg::TakeOff { .. } => "takeoff", Leg::Vector { .. } => "guided", Leg::Climb { .. } if self.away && !self.out => "away", Leg::Climb { .. } => "climb", Leg::Hold { .. } => "hold", Leg::Join { .. } => "join", Leg::Gone => "gone" } }
    fn seen(&self, net: &Net, floor: f64) -> Seen {
        let claims = self.inside.or(match self.leg { Leg::Final { lane, left, .. } if left < 5_500.0 => Some(lane), Leg::Roll { lane, .. } | Leg::TakeOff { lane, .. } => Some(lane), Leg::Climb { lane, .. } if self.high < floor + 80.0 => Some(lane), Leg::Taxi { .. } => (0..net.lanes.len()).find(|&k| net.lanes[k].holds(self.at, 70.0)), _ => None });
        Seen { half: self.frame().half, id: self.id, at: self.at, ground: !self.aloft(), left: self.left(), holds: matches!(self.leg, Leg::Hold { .. }).then_some(self.level), first: self.trouble().is_some() && matches!(self.leg, Leg::Join { .. } | Leg::Vector { .. } | Leg::Final { .. }), parked: self.at_gate(), pushed: matches!(self.leg, Leg::Push { .. }), claims, path: match &self.leg { Leg::Taxi { way, s, .. } if self.speed < 14.0 => Some(std::array::from_fn(|k| way.at((s + k as f64 * EACH).min(way.length())))), Leg::Push { back, s, .. } => Some(std::array::from_fn(|k| back.at((s + k as f64 * (back.length() - s) / (AHEAD - 1) as f64).min(back.length())))), _ => None } }
    }
}

pub struct Field { pub net: Net, pub jets: Vec<Jet>, /// Nobody lands, moves or starts without being told to.
    pub strict: bool, /// Knots of the strongest gusts, and how often something goes wrong: 1 is now and then.
    pub gusts: f64, pub luck: f64, floor: f64, land: usize, start: usize, sign: f64, dice: u64, count: u32, next: f64, /// Seconds until the next A380 may come.
    giant: f64 }
impl Field {
    /// `sign`: 1 to land and start in the direction the runways are listed, -1 for the other.
    pub fn new(net: Net, floor: f64, sign: f64, seed: u64, player: &Player, ground: &dyn Fn(DVec2) -> f64) -> Self {
        // The longest runway is for starting, the next for landing.
        let mut by: Vec<usize> = (0..net.lanes.len()).collect(); by.sort_by(|a, b| net.lanes[*b].length.total_cmp(&net.lanes[*a].length)); let (start, land) = (by[0], *by.get(1).unwrap_or(&by[0]));
        let mut f = Field { net, jets: vec![], strict: false, gusts: 0.0, luck: 1.0, floor, land, start, sign, dice: seed | 1, count: 0, next: 95.0, giant: 420.0 };
        // Life is under way when the flight begins.
        for (k, left) in [(0, 3_800.0), (1, 12_500.0)] { let _ = k; f.arrive(left, player) }
        let n = f.net.gates.len(); let first = (f.roll() * n as f64) as usize; let mut waits = vec![15.0, 70.0, 160.0, 260.0, 380.0, 520.0];
        for (size, wait) in [(2u8, 110.0), (1, 40.0), (1, 210.0), (1, 330.0), (1, 460.0)] { let Some(g) = (0..n).map(|i| (first + i * 3) % n).find(|&g| f.net.gates[g].room >= size && !f.taken(g) && f.net.gates[g].at.distance(player.at) > 80.0 && f.leave(g, if size == 2 { &common::liner::A388 } else { &common::liner::A359 }).is_some()) else { continue };
            let h = f.net.gates[g].heading; let mut j = f.make(f.net.gates[g].at, h, size, size); j.at = f.stop(g, j.frame()); j.high = ground(j.at); j.leg = Leg::Gate { gate: g, wait }; f.jets.push(j); if size == 2 { f.giant = 900.0 } }
        for i in 0..n { if waits.is_empty() { break } let g = (first + i * 5) % n; if f.taken(g) || f.net.gates[g].at.distance(player.at) < 60.0 || f.departure(g).is_none() { continue } let wait = waits.remove(0); let mut j = f.make(f.net.gates[g].at, f.net.gates[g].heading, 0, 0); j.high = ground(j.at); j.leg = Leg::Gate { gate: g, wait }; f.jets.push(j) }
        // One is already on its way to the runway.
        for i in 0..n { let g = (first + 2 + i * 7) % n; if f.taken(g) { continue } let Some((_, out)) = f.departure(g) else { continue }; let s = out.stops.last().map_or(out.length() * 0.5, |s| (s.0 - 420.0).max(s.0 * 0.4)); let (at, nose) = (out.at(s), out.at(s + NOSE)); if at.distance(player.at) < 250.0 { continue }
            let mut j = f.make(at, heading(nose - at), 0, 0); j.high = ground(at); j.speed = 6.0; let next = out.stops.iter().filter(|q| q.0 < s).count(); j.leg = Leg::Taxi { way: out, s, next, to: To::Runway(f.start, sign) }; f.jets.push(j); break }
        f
    }
    fn roll(&mut self) -> f64 { let d = &mut self.dice; *d ^= *d << 13; *d ^= *d >> 7; *d ^= *d << 17; (*d >> 11) as f64 / (1u64 << 53) as f64 }
    /// Gives out the next number whose body is no smaller and no larger than wanted.
    fn make(&mut self, at: DVec2, heading: f64, least: u8, most: u8) -> Jet { loop { self.count += 1; if (least..=most).contains(&liner_of(self.count).frame.size) { break } } Jet { id: self.count, at, high: 0.0, speed: 0.0, climb: 0.0, heading, pitch: 0.0, bank: 0.0, power: 0.0, gear: true, leg: Leg::Gone, still: 0.0, stuck: 0.0, patience: 0.0, inside: None, since: 0.0, may: 0, wish: None, waited: 0.0, held: false, fault: None, tells: 0.0, blown: false, met: false, tries: 0, circled: 0.0, away: false, off: 0.0, level: 0.0, head: None, high_to: None, fast: None, steer: false, silence: 0.0, course: None, out: false, fuel: 2_400.0 + (self.count * 523 % 3_000) as f64 } }
    /// Where the wheels should touch, metres along.
    fn aim(&self, lane: usize, sign: f64) -> f64 { let l = &self.net.lanes[lane]; if sign > 0.0 { 330.0 } else { l.length - 330.0 } }
    fn arrive(&mut self, left: f64, player: &Player) {
        let (lane, sign) = (self.land, self.sign); let l = self.net.lanes[lane]; let at = l.at(self.aim(lane, sign) - sign * left); let high = self.floor + left * TAN3; if at.distance(player.at).hypot(high - player.high) < 1_500.0 { return }
        let (least, most) = self.coming(); let mut j = self.make(at, heading(l.dir * sign), least, most); j.high = high; j.speed = 72.0; j.climb = -3.7; j.pitch = 2.5; j.power = 0.4; j.leg = Leg::Final { lane, sign, left };
        if left > 13_000.0 && self.roll() < 0.12 * self.luck { let n = Trouble::ALL.len() as f64; j.fault = Some(Trouble::ALL[(self.roll() * n) as usize % 6]); j.tells = 6.0 + 50.0 * self.roll() }
        self.jets.push(j)
    }
    /// Where the racetrack of a holding pattern begins and ends.
    fn fix(&self, lane: usize, sign: f64) -> DVec2 { self.net.lanes[lane].at(self.aim(lane, sign) - sign * 15_000.0) }
    /// One more who has to wait: it comes from far out towards the fix, above those who circle already.
    fn stack(&mut self, player: &Player) {
        let (lane, sign) = (self.land, self.sign); let l = self.net.lanes[lane]; let d = l.dir * sign; let at = self.fix(lane, sign) - d * 7_500.0; let level = self.floor + 1_100.0 + 300.0 * self.jets.iter().filter(|j| matches!(j.leg, Leg::Hold { .. })).count() as f64; if at.distance(player.at) < 2_500.0 { return }
        let (least, most) = self.coming(); let mut j = self.make(at, heading(d), least, most); (j.high, j.level, j.speed, j.pitch, j.power, j.gear) = (level, level, 108.0, 3.0, 0.45, false); j.leg = Leg::Hold { lane, sign, phase: 0, t: 0.0 }; self.jets.push(j)
    }
    /// Somebody from another airport, on the way to the beginning of the approach and glad of a shorter way.
    fn inbound(&mut self, player: &Player) {
        let (lane, sign) = (self.land, self.sign); let fix = self.fix(lane, sign); let l = self.net.lanes[lane]; let from = heading(-l.dir * sign) + (self.roll() - 0.5) * 230.0; let at = fix + way(from) * 17_000.0; let high = self.floor + 1_500.0 + 300.0 * (self.roll() * 5.0).floor(); if at.distance(player.at) < 3_000.0 { return }
        let (least, most) = self.coming(); let mut j = self.make(at, (from + 180.0).rem_euclid(360.0), least, most); (j.high, j.level, j.speed, j.pitch, j.power, j.gear) = (high, high, 125.0, 3.0, 0.45, false); if self.roll() < 0.12 * self.luck { j.fault = Some(Trouble::ALL[(self.roll() * 6.0) as usize % 6]); j.tells = 10.0 + 60.0 * self.roll() } j.leg = Leg::Vector { lane, sign }; self.jets.push(j)
    }
    /// Round to the approach once more, from wherever one is: along the runway, out past it, and in.
    fn round(&self, lane: usize, sign: f64, at: DVec2) -> Vec<DVec2> {
        let l = self.net.lanes[lane]; let (d, aim) = (l.dir * sign, self.aim(lane, sign)); let right = DVec2::new(d.y, -d.x); let o = l.at(aim); let side = if (at - o).dot(right) < 0.0 { -1.0 } else { 1.0 };
        [(1_000.0, 5_200.0), (-10_500.0, 5_200.0), (-13_500.0, 2_400.0)].map(|(along, off)| o + d * along + right * off * side).into()
    }
    /// What may come next: mostly an A320, every third time a long one, and once in a while the A380; but only if there is a place for it to go.
    fn coming(&mut self) -> (u8, u8) {
        let places = |f: &Self, size: u8| (0..f.net.gates.len()).filter(|&g| f.net.gates[g].room >= size && !f.taken(g)).count() > f.jets.iter().filter(|j| j.frame().size >= size.max(1) && j.gate().is_none() && !j.out).count();
        if self.giant <= 0.0 && !self.jets.iter().any(|j| j.frame().size == 2) && places(self, 2) { self.giant = 900.0; return (2, 2) } if self.roll() < 0.36 && places(self, 1) { (1, 1) } else { (0, 0) }
    }
    /// Where the middle of such an aircraft comes to rest at a gate: every nose stops at the same place.
    fn stop(&self, gate: usize, f: &Frame) -> DVec2 { let g = &self.net.gates[gate]; g.at - way(g.heading) * f.back() }
    fn taken(&self, gate: usize) -> bool { self.jets.iter().any(|j| match &j.leg { Leg::Gate { gate: g, .. } | Leg::Taxi { to: To::Gate(g), .. } => *g == gate || self.net.gates[*g].at.distance(self.net.gates[gate].at) < 37.0, Leg::Push { .. } => j.at.distance(self.net.gates[gate].at) < 60.0 + j.frame().back() * 1.5, _ => false }) }
    /// The way in from the runway at walking pace… and the gate it ends at.
    fn arrival(&mut self, lane: usize, sign: f64, at: DVec2, speed: f64, me: u32) -> Option<(Way, usize)> {
        let frame = liner_of(me).frame;
        let l = self.net.lanes[lane]; let along = l.along_right(at).0; let need = (speed * speed - 100.0).max(0.0) / 3.2 + 40.0;
        let mut exits: Vec<_> = self.net.mouths.iter().filter(|m| m.lane == lane && m.forward as f64 * sign >= 0.0).map(|m| ((m.middle - along) * sign, *m)).filter(|m| m.0 > need).collect(); exits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = self.net.gates.len(); let first = (self.roll() * n as f64) as usize;
        for (far, m) in exits.into_iter().take(4) { let out = self.net.node(m.node) - l.at(m.middle); for i in 0..n { let g = (first + i) % n; if self.taken(g) || self.net.gates[g].room < frame.size { continue } let gate = &self.net.gates[g];
            let Some(r) = self.net.route(m.node, gate.node, Some(out.normalize_or(l.dir * sign))) else { continue }; let mut c = vec![at, l.at(m.middle)]; c.extend(r); let end = self.stop(g, frame); if frame.size > 0 { let ahead = way(gate.heading); while c.len() > 2 && (c[c.len() - 1] - end).dot(ahead) > -8.0 && c[c.len() - 1].distance(gate.at) < frame.back() + 14.0 { c.pop(); } } c.push(end); let w = Way::new(&self.net, &c, far, 9.0); if speed > 10.5 && self.oncoming(&w, me) { continue } return Some((w, g)) } }
        None
    }
    /// The way back off a gate, tail first, and the way out to the start of the runway.
    fn departure(&self, g: usize) -> Option<(Way, Way)> { self.leave(g, &common::liner::A320) }
    fn leave(&self, g: usize, f: &Frame) -> Option<(Way, Way)> {
        let (gate, l, sign) = (&self.net.gates[g], self.net.lanes[self.start], self.sign); let begin = if sign > 0.0 { 0.0 } else { l.length };
        let mut doors: Vec<_> = self.net.mouths.iter().filter(|m| m.lane == self.start && m.forward as f64 * sign <= 0.0 && (m.middle - begin).abs() < 900.0).collect(); doors.sort_by(|a, b| (a.middle - begin).abs().total_cmp(&(b.middle - begin).abs()));
        let back = -way(gate.heading); let (m, r) = doors.into_iter().find_map(|m| Some((m, self.net.route(gate.node, m.node, None)?)))?;
        // Along the route: where it has turned away from the stand, and which way it goes there.
        let mut far = vec![0.0]; for w in r.windows(2) { far.push(far[far.len() - 1] + w[0].distance(w[1])) }
        let at = |d: f64| { let i = far.partition_point(|f| *f < d).clamp(1, r.len() - 1); let long = (far[i] - far[i - 1]).max(1e-6); r[i - 1].lerp(r[i], ((d - far[i - 1]) / long).clamp(0.0, 1.0)) }; let total = far[far.len() - 1];
        let turned = (0..60).map(|k| k as f64 * 4.0).find(|&d| d + 60.0 < total && (at(d + 20.0) - at(d)).normalize_or_zero().dot(back) < 0.5)?; let from = turned + 25.0; let t = (at(from + 22.0) - at(from)).normalize_or_zero(); let k = at(from);
        let cross = back.perp_dot(t); if cross.abs() < 0.4 { return None } let u = (k - gate.at).perp_dot(t) / cross; if !(18.0 + f.back()..170.0).contains(&u) { return None } let q = gate.at + back * u;
        // Nothing may stand where wings and tail swing round.
        let clear = |e: DVec2| (0..=8).map(|i| q.lerp(e, i as f64 / 8.0)).chain([gate.at + back * u * 0.7, gate.at + back * u * 0.85]).all(|p| self.net.stands.iter().all(|s| s.distance(gate.at) < 3.0 || s.distance(p) > 39.0 + (f.half - 17.1) * 0.9)); let e = [58.0, 48.0, 38.0].into_iter().map(|d| q - t * (d + f.back() * 0.6)).find(|e| clear(*e))?;
        let mut out = vec![e, q]; if (k - q).dot(t) > 1.0 { out.push(k) } let rest = far.partition_point(|f| *f <= from + (q - k).dot(t).max(0.0)); out.extend(&r[rest..]); out.push(l.at(m.middle)); out.push(l.at(m.middle + sign * 75.0));
        Some((Way::new(&self.net, &[self.stop(g, f), q, e], 0.0, 1.7), Way::new(&self.net, &out, 0.0, 9.0)))
    }
    /// Whether somebody comes the other way along a part of this one, where there is no room to pass.
    fn oncoming(&self, way: &Way, me: u32) -> bool {
        let points = |w: &Way, from: f64| -> Vec<(DVec2, DVec2)> { let n = ((w.length() - from).max(0.0) / 15.0) as usize; (0..n).map(|k| { let (a, b) = (w.at(from + k as f64 * 15.0), w.at(from + k as f64 * 15.0 + 8.0)); (a, (b - a).normalize_or_zero()) }).collect() }; let mine = points(way, 0.0);
        self.jets.iter().filter(|j| j.id != me).any(|j| { let theirs = match &j.leg { Leg::Taxi { way, s, .. } => points(way, *s), Leg::Push { out, .. } => points(out, 0.0), _ => return false }; mine.iter().filter(|(p, d)| theirs.iter().any(|(q, e)| p.distance_squared(*q) < 625.0 && d.dot(*e) < -0.6)).count() >= 3 })
    }
    /// Whether `me` may go onto a runway.
    fn free(&self, lane: usize, me: u32, all: &[Seen], player: &Player) -> bool { !player.claims(&self.net.lanes[lane], self.floor) && !all.iter().any(|o| o.id != me && o.claims == Some(lane)) }

    pub fn step(&mut self, dt: f64, player: &Player, ground: &dyn Fn(DVec2) -> f64, events: &mut Vec<Event>) {
        self.next -= dt; self.giant -= dt; let coming = self.jets.iter().filter(|j| matches!(j.leg, Leg::Final { .. } | Leg::Roll { .. } | Leg::Taxi { to: To::Gate(_), .. })).count(); let room = (0..self.net.gates.len()).filter(|&g| !self.taken(g)).count();
        if self.next <= 0.0 { self.next = 110.0 + 80.0 * self.roll(); let waits = self.jets.iter().filter(|j| matches!(j.leg, Leg::Hold { .. })).count(); if room > 4 { if self.strict && self.jets.iter().filter(|j| matches!(j.leg, Leg::Vector { .. } | Leg::Join { .. })).count() < 3 && self.roll() < 0.6 { self.inbound(player) } else if waits < 3 && (coming >= 3 || waits > 0 || self.roll() < 0.22) { self.stack(player) } else if coming < 4 { self.arrive(14_000.0, player) } } }
        let mut all: Vec<Seen> = self.jets.iter().map(|j| j.seen(&self.net, self.floor)).collect(); let mut leaving = self.jets.iter().filter(|j| matches!(j.leg, Leg::Push { .. } | Leg::TakeOff { .. } | Leg::Taxi { to: To::Runway(..), .. })).count();
        // Whoever circles lowest is next; those above come down one by one.
        let mut stack: Vec<usize> = (0..self.jets.len()).filter(|&k| matches!(self.jets[k].leg, Leg::Hold { .. })).collect(); stack.sort_by(|a, b| self.jets[*a].level.total_cmp(&self.jets[*b].level)); let quiet = !self.strict && !(player.first && !player.on_ground) && !all.iter().any(|o| o.first) && !self.jets.iter().any(|j| matches!(j.leg, Leg::Join { .. }) || j.left().is_some_and(|l| l > 7_000.0)) && self.jets.iter().filter(|j| matches!(j.leg, Leg::Final { .. } | Leg::Roll { .. })).count() < 2;
        for (n, k) in stack.into_iter().enumerate() { let floor = self.floor; let j = &mut self.jets[k]; j.level = floor + 1_100.0 + 300.0 * n as f64; if n == 0 && quiet && j.circled > 60.0 { j.may |= Permit::Approach.bit() } }
        let mut jets = std::mem::take(&mut self.jets); 
        for k in 0..jets.len() { let mut j = jets[k].clone(); j.since += dt;
            // The gates others have may only be asked for while they are all on the field.
            if matches!(j.leg, Leg::Gate { wait, .. } if wait <= dt) || matches!(j.leg, Leg::Roll { .. }) { std::mem::swap(&mut self.jets, &mut jets); self.fly(&mut j, dt, player, ground, &mut all, &mut leaving, events); std::mem::swap(&mut self.jets, &mut jets) } else { self.fly(&mut j, dt, player, ground, &mut all, &mut leaving, events) }
            jets[k] = j }
        jets.retain(|j| !j.gone()); self.jets = jets;
    }
    pub fn sign(&self) -> f64 { self.sign }
    /// The runway for landing, and which way.
    pub fn landing(&self) -> (usize, f64) { (self.land, self.sign) }
    /// The one everybody starts from.
    pub fn starting(&self) -> (usize, f64) { (self.start, self.sign) }
    /// Somebody takes over the tower: whoever is already on the way goes on.
    pub fn command(&mut self) { if self.strict { return } self.strict = true; for j in &mut self.jets { match &j.leg { Leg::Final { left, .. } if *left < 6_000.0 => j.told(Permit::Land), Leg::Taxi { .. } | Leg::Roll { .. } => j.told(Permit::Taxi), Leg::TakeOff { .. } => j.told(Permit::TakeOff), _ => {} } } }
    #[allow(clippy::too_many_arguments)]
    fn fly(&mut self, j: &mut Jet, dt: f64, player: &Player, ground: &dyn Fn(DVec2) -> f64, all: &mut [Seen], leaving: &mut usize, events: &mut Vec<Event>) {
        let strict = self.strict; let ask = |j: &mut Jet, w: Wish| { if j.wish == Some(w) { j.waited += dt } else { j.wish = Some(w); j.waited = 0.0 } };
        let ease = |v: &mut f64, to: f64, tau: f64| *v += (to - *v) * (1.0 - (-dt / tau).exp());
        if j.fault.is_some() && j.aloft() && j.tells > 0.0 { j.tells -= dt } if j.aloft() { j.fuel = (j.fuel - dt).max(0.0); j.silence += dt }
        // The controller takes over the steering.
        if std::mem::take(&mut j.steer) && j.aloft() && !matches!(j.leg, Leg::Final { left, .. } if left < 5_000.0) && j.high > self.floor + 250.0 && !matches!(j.leg, Leg::Vector { .. }) { let (lane, sign) = (self.land, self.sign); if j.head.is_none() { j.head = Some(j.heading) } if j.high_to.is_none() { j.high_to = Some(j.high.max(self.floor + 600.0)) } j.off = 0.0; j.may = 0; j.leg = Leg::Vector { lane, sign } }
        // On the way with wings alone: towards a heading, a height and a speed.
        let wing = |j: &mut Jet, to: f64, high: f64, speed: f64| { let d = (to - j.heading + 540.0).rem_euclid(360.0) - 180.0; ease(&mut j.bank, (d * 1.6).clamp(-25.0, 25.0), 1.8); j.heading = (j.heading + (9.81 * j.bank.to_radians().tan() / j.speed).to_degrees() * dt).rem_euclid(360.0); ease(&mut j.speed, speed, 14.0); ease(&mut j.climb, ((high - j.high) * 0.08).clamp(-10.0, 9.0), 3.0); j.high += j.climb * dt; j.at += way(j.heading) * j.speed * dt; let up = j.climb; ease(&mut j.pitch, 2.8 + up * 0.6, 2.0); ease(&mut j.power, (0.45 + up * 0.05).clamp(0.05, 1.0), 2.0); j.off = 0.0 };
        match std::mem::replace(&mut j.leg, Leg::Gone) {
            Leg::Hold { lane, sign, mut phase, mut t } => {
                let l = self.net.lanes[lane]; let d = l.dir * sign; let course = heading(d); let right = DVec2::new(d.y, -d.x); let from = j.at - self.fix(lane, sign); let (along, off) = (from.dot(d), from.dot(right)); t += dt; j.circled += dt; j.gear = false;
                let bend = |j: &Jet, to: f64| { let d = (to - j.heading + 540.0).rem_euclid(360.0) - 180.0; if d.abs() < 8.0 { None } else if d > 0.0 { Some(to) } else { Some(j.heading + 90.0) } };
                let to = match phase { 1 => bend(j, course + 180.0).unwrap_or_else(|| { phase = 2; t = 0.0; course + 180.0 }), 2 => { if t > 60.0 { phase = 3 } course + 180.0 } 3 => bend(j, course).unwrap_or_else(|| { phase = 0; t = 0.0; course }), // From elsewhere one flies to the fix first.
                    _ if off.abs() > 2_500.0 => { if from.length() < 2_600.0 { phase = 1; t = 0.0 } heading(self.fix(lane, sign) - j.at) }
                    _ => { if along > 0.0 { phase = 1; t = 0.0 } course - (off * 0.03).clamp(-40.0, 40.0) } };
                let level = j.level; wing(j, to, level, 108.0); if j.trouble().is_some() { j.may |= Permit::Approach.bit(); if phase == 0 { t = 9.0 } }
                if j.may(Permit::Divert) || !strict && j.circled > 600.0 { j.away = true; j.wish = None; j.may = 0; j.since = 0.0; j.leg = Leg::Climb { lane, to: course + 120.0 }; return }
                if strict && phase == 0 && !j.may(Permit::Approach) { ask(j, if j.circled > 540.0 { Wish::Divert } else { Wish::Approach }) }
                // Nobody waits for ever for a word.
                if j.wish == Some(Wish::Divert) && j.waited > 90.0 { j.told(Permit::Divert) }
                if phase == 0 && t > 5.0 && j.may(Permit::Approach) { j.wish = None; j.may &= !(Permit::Approach.bit()); j.circled = 0.0; j.leg = Leg::Join { lane, sign, by: vec![] } } else { j.leg = Leg::Hold { lane, sign, phase, t } }
            }
            Leg::Vector { lane, sign } => {
                let l = self.net.lanes[lane]; let d = l.dir * sign; let right = DVec2::new(d.y, -d.x); let o = l.at(self.aim(lane, sign)); let (left, off) = (-(j.at - o).dot(d), (j.at - o).dot(right)); j.gear = false; let fix = self.fix(lane, sign);
                if j.out && j.away { j.leg = Leg::Climb { lane, to: j.course.unwrap_or(j.heading) }; j.since = 0.0; return }
                if j.may(Permit::Divert) { j.away = true; j.out = false; j.wish = None; j.may = 0; j.leg = Leg::Climb { lane, to: j.heading }; j.since = 0.0; return }
                if j.may(Permit::Circle) || j.head.is_none() && !j.out && j.at.distance(fix) < 1_800.0 { j.wish = None; j.may = 0; j.circled = 0.0; j.level = self.floor + 1_100.0 + 300.0 * all.iter().filter(|o| o.holds.is_some()).count() as f64; j.leg = Leg::Hold { lane, sign, phase: 0, t: 0.0 }; (j.head, j.high_to, j.fast) = (None, None, None); return }
                // Cleared for the approach: straight onto its line if there is room for the turn, or round to it.
                if j.may(Permit::Approach) || j.trouble().is_some() && j.head.is_none() { j.wish = None; j.out = false; (j.head, j.high_to, j.fast) = (None, None, None); j.may &= Permit::Land.bit(); let by = if left > 5_500.0 + off.abs() * 1.1 { vec![] } else { self.round(lane, sign, j.at) }; j.leg = Leg::Join { lane, sign, by }; return }
                let to = j.head.unwrap_or_else(|| if j.out { j.course.unwrap_or(j.heading) } else { heading(fix - j.at) });
                // No controller talks a pilot into a mountain.
                let rock = [1_500.0, 4_000.0].map(|m| ground(j.at + way(j.heading) * m)).into_iter().fold(ground(j.at), f64::max); let high = j.high_to.unwrap_or(if j.out { self.floor + 2_700.0 } else { j.level }).max(rock + 330.0).max(self.floor + 450.0); let speed = j.fast.unwrap_or(120.0); wing(j, to, high, speed);
                if strict && !j.out && j.silence > if j.head.is_some() { 110.0 } else { 6.0 } { ask(j, if j.fuel < 600.0 { Wish::Divert } else { Wish::Approach }) }
                j.leg = if j.at.distance(player.at) > 60_000.0 { Leg::Gone } else { Leg::Vector { lane, sign } }
            }
            Leg::Join { lane, sign, mut by } => {
                let l = self.net.lanes[lane]; let d = l.dir * sign; let right = DVec2::new(d.y, -d.x); let o = l.at(self.aim(lane, sign)); let (left, off) = (-(j.at - o).dot(d), (j.at - o).dot(right)); let course = heading(d);
                // Reached, or so near that one would only circle round it.
                if by.first().is_some_and(|b| b.distance(j.at) < 1_500.0 || b.distance(j.at) < 5_500.0 && (*b - j.at).dot(way(j.heading)) < 0.0) { by.remove(0); }
                let to = by.first().map_or(course - (off * 0.025).clamp(-48.0, 48.0), |b| heading(*b - j.at)); let high = self.floor + if by.is_empty() { (left * TAN3).clamp(350.0, 760.0) } else { 700.0 }; wing(j, to, high, if let Some(v) = j.fast { v.min(130.0) } else if by.len() > 1 || left > 16_000.0 { 100.0 } else { 80.0 });
                if j.may(Permit::Circle) { j.may = 0; j.wish = None; j.circled = 0.0; j.level = self.floor + 1_100.0; j.leg = Leg::Hold { lane, sign, phase: 0, t: 0.0 }; return }
                let turned = ((course - j.heading + 540.0).rem_euclid(360.0) - 180.0).abs();
                if by.is_empty() && off.abs() < 60.0 && turned < 4.0 && (2_500.0..15_500.0).contains(&left) {
                    // Too close behind or before another one: once more round.
                    if j.trouble().is_none() && all.iter().any(|a| a.id != j.id && a.left.is_some_and(|x| (x - left).abs() < 4_000.0)) { j.circled = 0.0; j.level = self.floor + 1_100.0; j.leg = Leg::Hold { lane, sign, phase: 1, t: 0.0 }; return }
                    j.off = off; j.gear = true; j.since = 0.0; j.met = false; j.leg = Leg::Final { lane, sign, left }; return }
                // Flown past the approach without catching it.
                if by.is_empty() && left < 2_500.0 { by = self.round(lane, sign, j.at) } j.leg = Leg::Join { lane, sign, by }
            }
            Leg::Final { lane, sign, mut left } => {
                left -= j.speed * dt; let l = self.net.lanes[lane]; j.heading += ((heading(l.dir * sign) - j.heading + 540.0).rem_euclid(360.0) - 180.0) * (1.0 - (-dt / 2.0).exp()); j.off *= (-dt / 5.0f64).exp(); { let d = l.dir * sign; j.at = l.at(self.aim(lane, sign) - sign * left) + DVec2::new(d.y, -d.x) * j.off } let floor = if left < 2_500.0 { ground(j.at) } else { self.floor }; let above = j.high - floor;
                if strict { if j.may(Permit::Land) { j.wish = None } else if left < 13_000.0 { ask(j, Wish::Land) } }
                // Behind somebody in trouble, or told to: into the holding pattern.
                if left > 6_000.0 && (j.may(Permit::Circle) || !strict && j.trouble().is_none() && left > 7_000.0 && (player.first && !player.on_ground || all.iter().any(|o| o.id != j.id && o.first))) { j.wish = None; j.may = 0; j.circled = 0.0; j.level = self.floor + 1_099.0; j.leg = Leg::Hold { lane, sign, phase: 1, t: 0.0 }; return }
                // Somebody who needs help comes onto the same approach: out of the way.
                let yields = j.trouble().is_none() && left > 1_300.0 && all.iter().any(|o| o.id != j.id && o.first && !o.ground && o.at.distance(j.at) < 5_000.0 && o.left.is_none_or(|l| l > left - 1_500.0));
                let blown = above > 60.0 && left < 2_600.0 && !std::mem::replace(&mut j.met, left < 2_600.0) && j.trouble().is_none() && self.gusts > 20.0 && self.roll() < ((self.gusts - 14.0) / 45.0).min(0.6);
                if above > 25.0 && (blown || yields || left < 1_300.0 && !self.free(lane, j.id, all, player) || strict && (left < 1_300.0 && !j.may(Permit::Land) && j.trouble().is_none() || j.may(Permit::Around))) { j.wish = None; j.may = 0; j.blown = blown; j.tries += 1; j.out = false; j.fast = None; j.leg = Leg::Climb { lane, to: j.heading }; j.since = 0.0; return }
                if above > 13.0 { let base = ground(l.at(self.aim(lane, sign))); let want = (if left < 9_000.0 { base } else { self.floor }) + left.max(0.0) * TAN3 + 1.0; j.climb = (-j.speed * TAN3 + (want - j.high).clamp(-20.0, 20.0) * 0.12).min(-1.0); ease(&mut j.speed, j.fast.filter(|_| left > 7_500.0).unwrap_or(69.0), 12.0); ease(&mut j.pitch, 2.6, 2.0); ease(&mut j.power, 0.42, 2.0) }
                else { j.climb = -(0.75 + 2.9 * (above / 13.0).clamp(0.0, 1.0)); ease(&mut j.speed, 63.0, 9.0); ease(&mut j.pitch, 5.2, 1.6); ease(&mut j.power, 0.05, 1.0) }
                // Air is never quite still.
                let restless = (above / 300.0).clamp(0.0, 1.0); j.bank = restless * 1.6 * ((j.since * 0.71 + j.id as f64).sin() + 0.5 * (j.since * 1.9).sin()); j.high += j.climb * dt;
                if j.high <= floor && left < 600.0 { j.high = floor; j.climb = 0.0; j.bank = 0.0; j.since = 0.0; j.may &= !(Permit::Land.bit()); events.push(Event::Touch { at: j.at, heading: j.heading, speed: j.speed, track: j.frame().track }); j.leg = Leg::Roll { lane, sign } } else { j.leg = Leg::Final { lane, sign, left } }
            }
            Leg::Roll { lane, sign } => {
                let l = self.net.lanes[lane]; let slow = if j.since < 1.5 { 0.6 } else { 2.1 }; j.speed = (j.speed - slow * dt).max(10.0); j.at += l.dir * sign * j.speed * dt; j.high = ground(j.at); ease(&mut j.pitch, 0.0, 1.8); ease(&mut j.power, if j.since > 2.0 && j.speed > 36.0 { 0.75 } else { 0.08 }, 0.8);
                if j.speed < 46.0 && j.since > 1.0 && j.since % 1.0 < dt && let Some((way, gate)) = self.arrival(lane, sign, j.at, j.speed, j.id) { j.since = 0.0; j.leg = Leg::Taxi { way, s: 0.0, next: 0, to: To::Gate(gate) }; return }
                let along = l.along_right(j.at).0; j.leg = if along < 30.0 || along > l.length - 30.0 { Leg::Gone } else { Leg::Roll { lane, sign } }
            }
            Leg::Taxi { way, mut s, mut next, to } => {
                let (base, half) = (j.frame().base, j.frame().half); let (nose, len) = (way.at(s + base), way.length()); let front = (nose - j.at).normalize_or_zero(); let mut want = way.limit(s); if len - s > 1.0 { want = want.max(0.6) }
                if let Some(&(stop, lane)) = way.stops.get(next) { let gap = stop - (j.frame().nose - 7.8) - s; let last = next + 1 == way.stops.len() && matches!(to, To::Runway(..)); let told = !strict || if last { j.may(Permit::LineUp) || j.may(Permit::TakeOff) } else { j.may(Permit::Cross) }; if !told && gap < 70.0 && j.speed < 6.0 { ask(j, if last { Wish::Depart } else { Wish::Cross }) }
                    if gap < 30.0 && told && self.free(lane, j.id, all, player) { if !last { j.may &= !(Permit::Cross.bit()) } j.wish = None; next += 1; j.inside = Some(lane); for o in all.iter_mut().filter(|o| o.id == j.id) { o.claims = Some(lane) } } else { want = want.min((1.2 * gap.max(0.0)).sqrt()) } }
                if let Some(lane) = j.inside && !matches!(to, To::Runway(..) if next == way.stops.len()) && !self.net.lanes[lane].holds(j.at, 75.0) && way.stops.get(next.wrapping_sub(1)).is_some_and(|q| s > q.0 + 60.0) { j.inside = None }
                // Off the runway one waits to hear where to go.
                if strict && !j.may(Permit::Taxi) && !self.net.lanes.iter().any(|l| l.holds(j.at, 78.0)) { want = 0.0; ask(j, Wish::Taxi) } if j.held { want = 0.0 }
                // Nobody drives into anybody. If two wait for each other, one of them loses patience in the end.
                let gap = |o: DVec2| { let d = o - j.at; let f = d.dot(front); if f > 0.0 && f < 110.0 && d.perp_dot(front).abs() < half + 7.0 { f - 27.0 - half } else { f64::MAX } };
                let mine: [DVec2; AHEAD] = std::array::from_fn(|k| way.at((s + k as f64 * EACH).min(len)));
                // Metres until the two would touch, if it is for this one to give way.
                // Who has lost patience no longer waits for others to cross first, but still for whoever stands in the way.
                let tired = j.patience > 0.0; let yields = |o: &Seen| -> Option<f64> {
                    let wide = half + o.half + 2.8; let near = |p: &[DVec2; AHEAD], q: DVec2| p.iter().position(|a| a.distance(q) < wide); let ahead = |p: DVec2, d: DVec2, q: DVec2| (q - p).dot(d) > 6.0;
                    let theirs = o.path?; let their_front = (theirs[1] - theirs[0]).normalize_or(-front); let (a, b) = (near(&mine, o.at).filter(|_| ahead(j.at, front, o.at)), near(&theirs, j.at).filter(|_| ahead(o.at, their_front, j.at)));
                    // Two that stand in each other's way: the older one goes if it gets past, and nobody ever drives into anybody.
                    let past = !mine.iter().any(|m| m.distance(o.at) < wide - 7.0); if tired && !o.pushed { return if b.is_none() || j.id > o.id || !past { a.map(|a| a as f64 * EACH) } else { None } }
                    if o.pushed { return mine.iter().position(|m| near(&theirs, *m).is_some()).map(|a| a as f64 * EACH - 36.0) }
                    match (a, b) { (Some(a), None) => Some(a as f64 * EACH), (None, Some(_)) => None, (Some(a), Some(_)) => (j.id > o.id || !past).then_some(a as f64 * EACH),
                        (None, None) => { let a = mine.iter().position(|m| near(&theirs, *m).is_some())?; let b = theirs.iter().position(|t| near(&mine, *t).is_some())?; (a > b || a == b && j.id > o.id).then_some(a as f64 * EACH) } }
                };
                let fast = j.speed > 14.0; let mut held = false; if !fast { for o in all.iter().filter(|o| o.id != j.id && o.ground && !o.parked) { if let Some(g) = yields(o) { want = want.min((1.2 * (g - 14.0).max(0.0)).sqrt()); held = true } } if player.on_ground { let g = gap(player.at); if g < f64::MAX { want = want.min((1.2 * (g + 14.0).max(0.0)).sqrt()) } } }
                j.patience -= dt; j.still = if held && j.speed < 0.1 { j.still + dt } else { 0.0 }; if j.still > 40.0 + (j.id % 5) as f64 * 8.0 { j.patience = 25.0 }
                // Should two still have locked each other in, one leaves the scene, but never before the player's eyes.
                if held && j.speed < 0.1 && !strict { j.stuck += dt } else if j.speed > 1.0 { j.stuck = 0.0 } if j.stuck > 200.0 && j.at.distance(player.at) > 1_200.0 { events.push(Event::Stuck); #[cfg(test)] println!("locked: {} {} at {:.0} by {}", j.id, if matches!(to, To::Gate(_)) { "in" } else { "out" }, j.at, all.iter().filter(|o| o.id != j.id && o.ground && !o.parked && yields(o).is_some()).map(|o| format!("{} {} at {:.0} ({:.0} m)", o.id, if o.pushed { "pushed" } else { "" }, o.at, o.at.distance(j.at))).collect::<Vec<_>>().join(", ")); return }
                let (more, less) = (0.55, if fast { 2.4 } else { 1.3 }); j.speed += (want - j.speed).clamp(-less * dt, more * dt); s += j.speed * dt; j.at = way.at(s); let turn = (heading(way.at(s + base) - j.at) - j.heading + 540.0).rem_euclid(360.0) - 180.0; j.heading = (j.heading + turn.clamp(-22.0 * dt, 22.0 * dt)).rem_euclid(360.0); j.high = ground(j.at); level(j, ground, dt); ease(&mut j.power, if want > j.speed + 0.3 { 0.22 } else { 0.1 }, 1.5);
                if s >= len - 0.9 { j.speed = 0.0; j.since = 0.0; j.leg = match to { To::Gate(gate) => { j.inside = None; j.may = 0; j.wish = None; Leg::Gate { gate, wait: 200.0 + 260.0 * self.roll() } } To::Runway(lane, sign) => Leg::TakeOff { lane, sign, wait: 3.0 } } } else { j.leg = Leg::Taxi { way, s, next, to } }
            }
            Leg::Gate { gate, mut wait } => {
                let to = self.net.gates[gate].heading; let d = (to - j.heading + 540.0).rem_euclid(360.0) - 180.0; if d.abs() < 25.0 { j.heading += d * (1.0 - (-dt / 2.0).exp()) } j.at += (self.stop(gate, j.frame()) - j.at) * (1.0 - (-dt / 2.0f64).exp()); j.high = ground(j.at); level(j, ground, dt); ease(&mut j.power, 0.0, 4.0); wait -= dt;
                if wait <= 0.0 && strict && !j.may(Permit::Push) { ask(j, Wish::Push); wait = 0.0 } else if wait <= 0.0 { if *leaving >= if strict { 9 } else { 4 } { wait = 30.0 } else if let Some((back, out)) = self.leave(gate, j.frame()) {
                    if self.oncoming(&out, j.id) { j.leg = Leg::Gate { gate, wait: 8.0 }; return }
                    // Nobody is pushed out in front of others.
                    if all.iter().any(|o| o.id != j.id && o.ground && !o.parked && back.points.iter().step_by(4).any(|p| p.distance(o.at) < 170.0)) { j.leg = Leg::Gate { gate, wait: 6.0 }; return } *leaving += 1; j.since = 0.0; j.may = 0; j.wish = None; j.leg = Leg::Push { back, s: 0.0, out, lane: self.start, sign: self.sign, pause: 18.0 }; return } else { wait = 300.0 } } j.leg = Leg::Gate { gate, wait }
            }
            Leg::Push { back, mut s, out, lane, sign, mut pause } => {
                let base = j.frame().base; let reach = j.frame().tail + 26.2; let side = j.frame().half + 12.9; let len = back.length(); let front = (back.at(s) - back.at(s - base)).normalize_or_zero(); let blocked = |o: DVec2| { let d = o - j.at; let f = d.dot(front); f > 0.0 && f < reach && d.perp_dot(front).abs() < side };
                let stop = s < len - 0.1 && (all.iter().any(|o| o.id != j.id && o.ground && !o.parked && blocked(o.at)) || player.on_ground && blocked(player.at)); let want = if stop || j.held { 0.0 } else if s < len - 0.1 { back.limit(s).clamp(0.3, 1.7) } else { 0.0 }; j.speed += (want - j.speed).clamp(-0.6 * dt, 0.3 * dt); s = (s + j.speed.max(0.0) * dt).min(len);
                j.at = back.at(s); j.heading = heading(back.at(s - base) - j.at); j.high = ground(j.at); level(j, ground, dt); if s >= len - 0.1 { j.speed = 0.0; pause -= dt; ease(&mut j.power, 0.1, 5.0) }
                if pause <= 0.0 && strict && !j.may(Permit::Taxi) { ask(j, Wish::Taxi); pause = 0.0; j.leg = Leg::Push { back, s, out, lane, sign, pause }; return }
                j.leg = if pause <= 0.0 { j.since = 0.0; j.wish = None; Leg::Taxi { way: out, s: 0.0, next: 0, to: To::Runway(lane, sign) } } else { Leg::Push { back, s, out, lane, sign, pause } }
            }
            Leg::TakeOff { lane, sign, mut wait } => {
                j.inside = None; let l = self.net.lanes[lane]; wait -= dt; if strict && !j.may(Permit::TakeOff) { ask(j, Wish::TakeOff); wait = wait.max(1.5) } else { j.wish = None } if wait > 0.0 { ease(&mut j.power, if wait > 1.4 && strict { 0.1 } else { 0.5 }, 1.5); j.leg = Leg::TakeOff { lane, sign, wait }; return }
                ease(&mut j.power, 1.0, 1.8); j.speed += (2.55 - j.speed * 0.011) * j.power * dt; j.heading = heading(l.dir * sign); let fix = l.dir * sign; j.at += fix * j.speed * dt; let right = l.along_right(j.at).1; j.at -= DVec2::new(l.dir.y, -l.dir.x) * right * (1.0 - (-dt / 3.0f64).exp());
                let floor = ground(j.at); if j.speed > 74.0 { j.pitch = (j.pitch + 2.6 * dt).min(14.5) } if j.pitch > 8.0 { ease(&mut j.climb, 11.5, 2.2); j.high += j.climb * dt } else { j.high = floor }
                j.leg = if j.high > floor + 20.0 { j.since = 0.0; j.out = true; if self.roll() < 0.06 * self.luck { j.fault = Some([Trouble::Birds, Trouble::Engine, Trouble::Smoke][(self.roll() * 3.0) as usize % 3]); j.tells = 12.0 + 25.0 * self.roll() } let to = [262.0, 285.0, 238.0, 310.0][j.id as usize % 4]; Leg::Climb { lane, to } } else { Leg::TakeOff { lane, sign, wait } }
            }
            Leg::Climb { lane, to } => {
                j.inside = None; let above = j.high - self.floor; let to = j.course.filter(|_| j.tries == 0 || j.away).unwrap_or(to); if j.trouble().is_some() { j.out = false } ease(&mut j.power, 0.92, 2.0); ease(&mut j.climb, if above > 1_500.0 { 9.0 } else { 11.5 }, 3.0); ease(&mut j.pitch, if above > 1_200.0 { 8.5 } else { 13.0 }, 3.0); ease(&mut j.speed, if above > 1_200.0 { 118.0 } else { 86.0 }, 14.0); if above > 45.0 { j.gear = false }
                let d = (to - j.heading + 540.0).rem_euclid(360.0) - 180.0; let want = if above > 480.0 { (d * 1.6).clamp(-24.0, 24.0) } else { 0.0 }; ease(&mut j.bank, want, 1.8); j.heading = (j.heading + (9.81 * j.bank.to_radians().tan() / j.speed).to_degrees() * dt).rem_euclid(360.0); j.at += way(j.heading) * j.speed * dt; j.high += j.climb * dt;
                // Sent round again, or in trouble on the way out: back to the approach. After the third time they try their luck elsewhere.
                if !j.away && above > 520.0 && (j.tries > 0 || j.trouble().is_some()) { if j.tries > 2 && j.trouble().is_none() { j.away = true; j.leg = Leg::Climb { lane, to: j.heading + 90.0 }; return } let (land, sign) = (self.land, self.sign); j.may = 0; j.leg = Leg::Join { lane: land, sign, by: self.round(land, sign, j.at) }; return }
                j.leg = if j.at.distance(player.at) > if j.away || strict { 26_000.0 } else { 17_000.0 } { Leg::Gone } else { Leg::Climb { lane, to } }
            }
            Leg::Gone => {}
        }
    }
}
/// Stands on the ground with nose and tail.
fn level(j: &mut Jet, ground: &dyn Fn(DVec2) -> f64, dt: f64) { let f = way(j.heading) * NOSE; let slope = ((ground(j.at + f) - ground(j.at - f)) / (2.0 * NOSE)).atan() * 180.0 / PI; j.pitch += (slope - j.pitch) * (1.0 - (-dt / 0.6).exp()); j.bank = 0.0; j.climb = 0.0; }

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    fn lyon() -> Net { let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); Net::new(a, |k| !crate::field::resting(a, k)) }
    const AWAY: Player = Player { at: DVec2::new(0.0, 9_000.0), high: 1_500.0, vel: DVec2::ZERO, on_ground: false, first: false };
    fn day(player: Player, sign: f64, seed: u64, minutes: f64, mut look: impl FnMut(f64, &Field)) -> (Field, Vec<Event>) {
        let ground = |_: DVec2| 240.0; let mut f = Field::new(lyon(), 240.0, sign, seed, &player, &ground); let mut e = vec![]; let dt = 1.0 / 20.0; for i in 0..(minutes * 60.0 / dt) as u32 { f.step(dt, &player, &ground, &mut e); look(i as f64 * dt, &f) } (f, e)
    }
    /// Both directions, with different dice each time.
    #[test] fn an_hour_of_traffic() { std::thread::scope(|s| { let all: Vec<_> = [(1.0, 77), (-1.0, 77), (1.0, 4242), (-1.0, 5), (1.0, 900_913), (-1.0, 31_337)].map(|(sign, seed)| s.spawn(move || hour(sign, seed))).into(); for t in all { t.join().unwrap() } }) }
    fn hour(sign: f64, seed: u64) {
        {
            let mut seen: BTreeMap<u32, Vec<&'static str>> = BTreeMap::new(); let mut last: BTreeMap<u32, (DVec2, f64, f64)> = BTreeMap::new(); let (mut jump, mut near, mut turn) = (0.0f64, f64::MAX, 0.0f64); let mut most = 0; let mut both = 0; let mut air = 0; let mut met = BTreeSet::new();
            let (f, e) = day(AWAY, sign, seed, 60.0, |t, f| {
                for j in &f.jets { let s = seen.entry(j.id).or_default(); if s.last() != Some(&j.stage()) { s.push(j.stage()) }
                    if let Some((at, high, head)) = last.insert(j.id, (j.at, j.high, j.heading)) { let d = at.distance(j.at).hypot(high - j.high); if d > j.speed / 20.0 + 0.8 { println!("{t:.0} s: {} {} jumps {d:.1}", j.id, j.stage()) } jump = jump.max(d - j.speed / 20.0); let h = ((j.heading - head + 540.0).rem_euclid(360.0) - 180.0).abs(); if h > 4.0 { println!("{t:.0} s: {} {} turns {h:.0} at {:.1} m/s", j.id, j.stage(), j.speed) } turn = turn.max(h) } }
                let up: Vec<_> = f.jets.iter().filter(|j| j.aloft()).collect(); for (i, a) in up.iter().enumerate() { for b in &up[..i] { let d = a.at.distance(b.at).hypot(a.high - b.high); if d < 200.0 && met.insert((a.id, b.id, a.stage(), b.stage())) { println!("{t:.0} s: {} {} {:?} and {} {} {:?} are {d:.0} m apart in the air, {:.0} and {:.0} m high", a.id, a.stage(), a.trouble(), b.id, b.stage(), b.trouble(), a.high, b.high); air += 1 } } }
                let down: Vec<_> = f.jets.iter().filter(|j| j.on_ground()).collect(); for (i, a) in down.iter().enumerate() { for b in &down[..i] { let d = a.at.distance(b.at); let room = (a.frame().half + b.frame().half) / 34.2; near = near.min(d / room); if d < 28.0 * room && met.insert((a.id, b.id, a.stage(), b.stage())) { println!("{t:.0} s: {} {} {:.1} m/s and {} {} {:.1} m/s are {d:.0} m apart at {:.0}", a.id, a.stage(), a.speed, b.id, b.stage(), b.speed, a.at) } } }
                let on: Vec<_> = f.jets.iter().filter_map(|j| j.seen(&f.net, 240.0).claims.filter(|_| !matches!(j.leg, Leg::Final { .. }) && !(j.tries > 0 && matches!(j.leg, Leg::Climb { .. })))).collect(); let set: BTreeSet<_> = on.iter().collect(); if set.len() < on.len() { both += 1; if both % 100 == 1 { println!("{t:.0} s: together {}", f.jets.iter().filter(|j| j.seen(&f.net, 240.0).claims.is_some()).map(|j| format!("{} {} {:?} at {:.0} inside {:?}", j.id, j.stage(), j.seen(&f.net, 240.0).claims, j.at, j.inside)).collect::<Vec<_>>().join(", ")) } } most = most.max(f.jets.len());
            });
            let count = |w: &str| seen.values().filter(|s| s.contains(&w)).count(); let stuck = e.iter().filter(|e| matches!(e, Event::Stuck)).count(); let e: Vec<_> = e.iter().filter(|e| !matches!(e, Event::Stuck)).collect(); println!("sign {sign} dice {seed}: {stuck} locked in, {} aircraft, {} landings, {} at a gate, {} starts, {} gone up, {most} at once; jump {jump:.2}, nearest {near:.0}, turn {turn:.1}, two on a runway {both}", seen.len(), e.len(), count("gate"), count("takeoff"), count("climb"));
            for (id, s) in seen.iter().take(14) { println!("  {id}: {}", s.join(" ")) } println!("  left: {}", f.jets.iter().map(|j| format!("{} {} {:.0} s", j.id, j.stage(), j.since)).collect::<Vec<_>>().join(", "));
            println!("  gates that can be left: {}", (0..f.net.gates.len()).filter(|&g| f.departure(g).is_some()).count()); assert!(e.len() >= 10 && count("climb") >= 8, "too little happens"); assert!(jump < 0.8 && turn < 4.0 && near > 28.0 && both == 0 && stuck <= 1 && air == 0, "{air} near misses");
        }
    }
    /// Traffic at every large airport neither hangs nor grows.
    #[test] fn traffic_at_every_large_airport() {
        for a in common::world::airports().iter().filter(|a| a.major()) { let begun = std::time::Instant::now(); print!("{}: ", a.icao); let net = Net::new(a, |k| !crate::field::resting(a, k)); print!("{} gates, {} lanes, ", net.gates.len(), net.lanes.len());
            let ground = |_: DVec2| 240.0; for sign in [1.0, -1.0] { let mut f = Field::new(Net::new(a, |k| !crate::field::resting(a, k)), 240.0, sign, 7, &AWAY, &ground); let mut e = vec![]; let mut most = 0; let mut kinds: [BTreeMap<u32, BTreeSet<&'static str>>; 3] = Default::default(); let mut near = [f64::MAX; 3]; for _ in 0..25 * 60 * 10 { f.step(0.1, &AWAY, &ground, &mut e); most = most.max(f.jets.len()); assert!(f.jets.iter().filter(|j| j.frame().size == 2).count() < 2, "one A380 at a time");
                for (i, a) in f.jets.iter().enumerate() { kinds[a.frame().size as usize].entry(a.id).or_default().insert(a.stage()); if a.on_ground() { for b in f.jets[..i].iter().filter(|b| b.on_ground()) { let k = a.frame().size.max(b.frame().size) as usize; near[k] = near[k].min(a.at.distance(b.at) * 34.2 / (a.frame().half + b.frame().half)) } } } }
                let rooms: Vec<_> = (0..3).map(|n| f.net.gates.iter().filter(|g| g.room == n).count()).collect(); let went = |k: usize, w: &str| kinds[k].values().filter(|s| s.contains(w)).count(); println!("\n   {most} jets, {} landings, {} locked, gates {rooms:?}; long ones: {} seen, {} started, {} landed; A380: {} seen, {} started, {} landed; nearest {near:.0?}", e.iter().filter(|e| matches!(e, Event::Touch { .. })).count(), e.iter().filter(|e| matches!(e, Event::Stuck)).count(), kinds[1].len(), went(1, "takeoff"), went(1, "roll"), kinds[2].len(), went(2, "takeoff"), went(2, "roll")); assert!(most < 60) } println!("{:.1} s", begun.elapsed().as_secs_f32()) }
    }
    /// With somebody in the tower who answers after a while nothing gets stuck, and without an answer nobody moves or lands.
    #[test] fn everybody_waits_for_the_tower() {
        let answer = |w: Wish| match w { Wish::Land => Permit::Land, Wish::Push => Permit::Push, Wish::Taxi => Permit::Taxi, Wish::Cross => Permit::Cross, Wish::Depart => Permit::LineUp, Wish::TakeOff => Permit::TakeOff, Wish::Approach => Permit::Approach, Wish::Divert => Permit::Divert }; let ground = |_: DVec2| 240.0;
        for (sign, seed) in [(1.0, 77), (-1.0, 5)] { let mut f = Field::new(lyon(), 240.0, sign, seed, &AWAY, &ground); f.command(); let (mut e, mut wishes, mut gone, mut near) = (vec![], BTreeMap::new(), BTreeSet::new(), f64::MAX);
            for _ in 0..60 * 60 * 20 { f.step(0.05, &AWAY, &ground, &mut e); for j in &mut f.jets { if let Some(w) = j.wish && j.waited > 9.0 { *wishes.entry(format!("{w:?}")).or_insert(0) += 1; j.told(answer(w)) } if j.stage() == "climb" { gone.insert(j.id); } } let down: Vec<DVec2> = f.jets.iter().filter(|j| j.on_ground()).map(|j| j.at).collect(); for (i, a) in down.iter().enumerate() { for b in &down[..i] { near = near.min(a.distance(*b)) } } }
            let landed = e.iter().filter(|e| matches!(e, Event::Touch { .. })).count(); println!("sign {sign}: {landed} landed, {} went up, nearest {near:.0} m, asked {wishes:?}; {}", gone.len(), f.jets.iter().map(|j| format!("{} {:?}", j.stage(), j.wish)).collect::<Vec<_>>().join(", ")); assert!(landed >= 9 && gone.len() >= 7 && near > 28.0 && ["Land", "Push", "Taxi", "Depart", "TakeOff"].iter().all(|w| wishes.contains_key(*w))) }
        let mut f = Field::new(lyon(), 240.0, 1.0, 77, &AWAY, &ground); f.luck = 0.0; f.command(); let mut e = vec![]; let mut round = BTreeSet::new(); for _ in 0..15 * 60 * 20 { f.step(0.05, &AWAY, &ground, &mut e); for j in &f.jets { if matches!(j.stage(), "climb" | "hold" | "guided") { round.insert(j.id); } } } let landed = e.iter().filter(|e| matches!(e, Event::Touch { .. })).count(); println!("silence: {landed} landed, {} went round, {} wait", round.len(), f.jets.iter().filter(|j| j.wish.is_some()).count()); assert!(landed <= 1 && round.len() >= 3 && f.jets.iter().any(|j| j.wish == Some(Wish::Push)) && !f.jets.iter().any(|j| j.stage() == "push"));
    }
    /// Those who have to wait fly round on their racetrack, one above the other, and all come in in the end; a storm sends some round again, and with bad luck somebody needs help.
    #[test] fn some_circle_some_come_back_and_some_need_help() {
        let ground = |_: DVec2| 240.0; let mut all = BTreeMap::<&str, u32>::new(); let mut troubled = BTreeSet::new(); let mut saved = BTreeSet::new();
        for (sign, seed, gusts, strict) in [(1.0, 5, 0.0, false), (-1.0, 99, 38.0, false), (1.0, 321, 0.0, true)] {
            let mut f = Field::new(lyon(), 240.0, sign, seed, &AWAY, &ground); f.gusts = gusts; f.luck = 3.0; if strict { f.command() } let mut e = vec![]; let mut last: BTreeMap<u32, (DVec2, f64, &str)> = BTreeMap::new(); let mut close = f64::MAX; let mut far = 0.0f64; let fix = f.fix(f.land, sign);
            for k in 0..70 * 60 * 20 { f.step(0.05, &AWAY, &ground, &mut e); f.jets.iter_mut().for_each(|j| if let Some(w) = j.wish && j.waited > 9.0 { j.told(match w { Wish::Land if j.id % 5 == 0 && j.tries == 0 && j.left().is_some_and(|l| l > 7_000.0) && j.circled == 0.0 => Permit::Circle, Wish::Land => Permit::Land, Wish::Push => Permit::Push, Wish::Taxi => Permit::Taxi, Wish::Cross => Permit::Cross, Wish::Depart => Permit::LineUp, Wish::TakeOff => Permit::TakeOff, Wish::Approach => Permit::Approach, Wish::Divert => Permit::Divert }) });
                for j in &f.jets { if j.trouble().is_some() { troubled.insert((seed, j.id)); if j.stage() == "roll" { saved.insert((seed, j.id)); } } if j.stage() == "hold" { far = far.max(j.at.distance(fix)) }
                    if let Some((at, high, was)) = last.insert(j.id, (j.at, j.high, j.stage())) { let d = at.distance(j.at).hypot(high - j.high); assert!(d < j.speed * 0.05 + 1.2, "{seed}, {:.0} s: {} jumps {d:.1} m from {was} to {}", k as f64 * 0.05, j.id, j.stage()); if was != j.stage() { *all.entry(j.stage()).or_insert(0) += 1; if was == "climb" && j.stage() == "join" { *all.entry("back").or_insert(0) += 1 } } } }
                let up: Vec<_> = f.jets.iter().filter(|j| j.stage() == "hold").collect(); if k % 20 == 0 { for (i, a) in up.iter().enumerate() { for b in &up[..i] { close = close.min(a.at.distance(b.at).hypot((a.high - b.high) * 5.0)) } } } }
            println!("{seed}: {} landed, at most {far:.0} m from the fix, circling ones {close:.0} m apart (height counted five times), still there: {}", e.iter().filter(|e| matches!(e, Event::Touch { .. })).count(), f.jets.iter().filter(|j| j.aloft()).map(|j| format!("{} {} {:.0} s", j.id, j.stage(), j.circled)).collect::<Vec<_>>().join(", ")); assert!((strict || far < 16_000.0) && close > if strict { 200.0 } else { 500.0 });
        }
        println!("{all:?}, in trouble {}, landed of them {}", troubled.len(), saved.len()); assert!(all["hold"] >= 4 && all["join"] >= 4 && all["back"] >= 3 && troubled.len() >= 3 && saved.len() * 3 >= troubled.len() * 2);
    }
    /// The controller turns somebody away from the runway, down and onto the approach, and sends one who leaves on his way.
    #[test] fn they_fly_the_headings_they_are_given() {
        let ground = |_: DVec2| 240.0; let mut f = Field::new(lyon(), 240.0, 1.0, 77, &AWAY, &ground); f.command(); f.luck = 0.0; f.inbound(&AWAY); let id = f.jets.last().unwrap().id; let mut e = vec![]; let run = |f: &mut Field, s: f64, e: &mut Vec<Event>| for _ in 0..(s * 20.0) as u32 { f.step(0.05, &AWAY, &ground, e) }; fn it(f: &mut Field, id: u32) -> &mut Jet { f.jets.iter_mut().find(|j| j.id == id).unwrap() }
        run(&mut f, 10.0, &mut e); let j = it(&mut f, id); assert_eq!((j.stage(), j.wish), ("guided", Some(Wish::Approach))); let start = j.heading; let to = (start + 80.0).rem_euclid(360.0).round(); j.told(Permit::Turn(to as u16)); j.told(Permit::Level(4_000)); j.told(Permit::Speed(200)); run(&mut f, 100.0, &mut e); assert!(it(&mut f, id).wish.is_none()); run(&mut f, 130.0, &mut e);
        let j = it(&mut f, id); println!("heading {:.0} for {to}, {:.0} ft, {:.0} kt", j.heading, j.high / 0.3048, j.speed / 0.5144); assert!((j.heading - to).abs() < 3.0 && (j.high / 0.3048 - 4_000.0).abs() < 120.0 && (j.speed / 0.5144 - 200.0).abs() < 5.0);
        j.told(Permit::Approach); let mut landed = false; for _ in 0..1_800 { run(&mut f, 1.0, &mut e); let j = it(&mut f, id); if j.wish == Some(Wish::Land) { j.told(Permit::Land) } if j.stage() == "roll" { landed = true; break } } assert!(landed, "{}", it(&mut f, id).stage());
        let k = f.jets.len(); let mut j = f.make(DVec2::new(3_000.0, 3_000.0), 90.0, 0, 0); (j.high, j.speed, j.out, j.course) = (1_000.0, 90.0, true, Some(200.0)); let id = j.id; j.leg = Leg::Climb { lane: 0, to: 90.0 }; f.jets.push(j); let _ = k; it(&mut f, id).told(Permit::Turn(300)); run(&mut f, 100.0, &mut e); let j = it(&mut f, id); assert_eq!(j.stage(), "guided"); assert!((j.heading - 300.0).abs() < 3.0); j.told(Permit::Own); run(&mut f, 60.0, &mut e); let j = it(&mut f, id); assert_eq!(j.stage(), "climb"); assert!((j.heading - 200.0).abs() < 3.0, "{}", j.heading);
    }
    #[test] fn they_wait_for_the_player_on_the_runway() {
        let l = lyon().lanes; let longest = if l[0].length > l[1].length { 0 } else { 1 }; let here = Player { at: l[longest].at(60.0), high: 240.0, vel: DVec2::ZERO, on_ground: true, first: false };
        let mut ups = 0; day(here, 1.0, 77, 12.0, |_, f| { ups += f.jets.iter().filter(|j| j.stage() == "takeoff" || f.net.lanes[longest].holds(j.at, 60.0) && j.on_ground()).count() }); assert_eq!(ups, 0);
        let there = Player { at: l[1 - longest].at(60.0), high: 240.0, vel: DVec2::ZERO, on_ground: true, first: false }; let mut round = 0; let (_, e) = day(there, 1.0, 77, 6.0, |_, f| round += f.jets.iter().any(|j| j.stage() == "climb") as u32); assert!(e.is_empty() && round > 0, "they go round");
    }
}
