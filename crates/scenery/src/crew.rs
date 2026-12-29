//! The people and vehicles that look after the player's aircraft: fuel, food and bags, stairs or the boarding bridge, current from the ground, the tug that pushes it back,
//! and somebody with two wands who says good-bye and shows the way onto a stand. All the models are other people's work, see docs/credits/crew.md.
//! Places round the aircraft are in metres to its right and ahead of it, from the middle of the stand (x, y).
use crate::{bridge::Bridges, life::{self, Figure, PHASES}, parked::Parked, taxi::{Net, heading, way}};
use bevy::{math::{DVec2, DVec3}, prelude::*, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use common::{Clock, Command, Do, Flight, Land, MapPos, Paused, Setup, Start, Steady, Towed, Traffic, geo, radio::{Ask, Choice, Cleared, Handling, Radio, Say, Voice}, sim, world::airports};

/// A place to stand: where, and which way the nose points.
#[derive(Clone, Copy, Debug)] pub struct Place { pub lat: f64, pub lon: f64, pub heading: f64 }
impl Place {
    pub fn at(&self, p: DVec2) -> (f64, f64) { let (lat, lon) = geo::offset(self.lat, self.lon, self.heading, p.y); geo::offset(lat, lon, self.heading + 90.0, p.x) }
    pub fn see(&self, lat: f64, lon: f64) -> DVec2 { let (d, b) = geo::distance_bearing((self.lat, self.lon), (lat, lon)); let a = (b - self.heading).to_radians(); DVec2::new(a.sin(), a.cos()) * d }
}
fn part(a: f64) -> f64 { (a + 540.0).rem_euclid(360.0) - 180.0 }

/// A line to drive along, a point about every half metre.
#[derive(Clone, Debug, Default)] pub struct Line { points: Vec<DVec2>, step: f64 }
impl Line {
    /// Goes through these corners, cutting each with a bend of this radius where there is room for it.
    pub fn new(corners: &[DVec2], radius: f64) -> Self {
        let n = corners.len(); let mut fine = vec![corners[0]];
        for i in 1..n.saturating_sub(1) {
            let (a, c, b) = (corners[i - 1], corners[i], corners[i + 1]); let (u, v) = ((c - a).normalize_or_zero(), (b - c).normalize_or_zero()); let turn = u.angle_to(v); if turn.abs() < 0.02 || !turn.is_finite() { fine.push(c); continue }
            let cut = (radius * (turn.abs() / 2.0).tan()).min(c.distance(a) * 0.5).min(c.distance(b) * 0.5); let r = cut / (turn.abs() / 2.0).tan(); let from = c - u * cut; let mid = from + u.perp() * r * turn.signum(); let k = ((turn.abs() * r / 0.5).ceil() as usize).max(2);
            for j in 0..=k { fine.push(mid + DVec2::from_angle(turn * j as f64 / k as f64).rotate(from - mid)) }
        }
        fine.push(corners[n - 1]); let long: f64 = fine.windows(2).map(|w| w[0].distance(w[1])).sum(); let pieces = (long / 0.5).round().max(1.0); let step = long / pieces; let (mut points, mut left) = (vec![fine[0]], step);
        for w in fine.windows(2) { let l = w[0].distance(w[1]); let mut s = left; while s <= l + 1e-9 { points.push(w[0].lerp(w[1], (s / l.max(1e-9)).min(1.0))); s += step } left = s - l }
        points.truncate(pieces as usize); points.push(corners[n - 1]); Self { points, step }
    }
    pub fn length(&self) -> f64 { self.points.len().saturating_sub(1) as f64 * self.step }
    pub fn at(&self, s: f64) -> DVec2 { let n = self.points.len(); if n < 2 { return self.points.first().copied().unwrap_or_default() } let u = (s / self.step.max(1e-9)).max(0.0); let i = (u as usize).min(n - 2); self.points[i] + (self.points[i + 1] - self.points[i]) * (u - i as f64) }
    /// Which way it goes there, degrees from ahead to the right.
    pub fn way(&self, s: f64) -> f64 { let l = self.length(); let (a, b) = ((s - 1.2).clamp(0.0, l), (s + 1.2).clamp(0.0, l)); heading(self.at(b) - self.at(a)) }
}

/// From the middle of the stand ahead to the nose wheel. Every airliner stops with its nose at the same place, so this is the same for all of them.
const NOSE_WHEEL: f64 = 13.8;
/// What the crew has to know of the aircraft: between its nose wheel and its main wheels, half its span, how far its tail is behind the middle of the stand, and how much further back and out its doors are than an A320's.
#[derive(Clone, Copy, Debug)] pub struct Body { pub between: f64, pub half: f64, pub tail: f64, pub door: (f64, f64) }
pub const SMALL: Body = Body { between: 12.64, half: 17.9, tail: 18.8, door: (0.0, 0.0) };
impl Body {
    pub fn of(id: &str) -> Self { match common::liner::flown(id) { Some((f, _)) if f.size > 0 => Self { between: f.base, half: f.half, tail: f.nose + f.tail - common::liner::A320.nose, door: (f.door[0], f.door[1]) }, _ => SMALL } }
    fn main(&self) -> f64 { NOSE_WHEEL - self.between }
}
/// How the tug turns the nose wheel to bring the main wheels back along a line, degrees to the right. `s` is how far they have come on it.
pub fn steer(line: &Line, s: &mut f64, main: DVec2, ahead: f64, b: &Body) -> f64 {
    let near = |u: f64| line.at(u).distance_squared(main); let mut best = *s; for k in 0..=12 { let u = (*s + k as f64 * 0.25).min(line.length()); if near(u) < near(best) { best = u } } *s = best;
    // Aims at a point some metres on; beyond its end the line goes straight on.
    let aim = *s + 7.0 * b.between / SMALL.between; let over = aim - line.length(); let to = if over > 0.0 { line.at(line.length()) + way(line.way(line.length())) * over } else { line.at(aim) }; let d = to - main; let right = d.dot(way(ahead + 90.0)); (b.between * 2.0 * right / d.length_squared().max(1.0)).atan().to_degrees().clamp(-58.0, 58.0)
}
/// One way to be pushed: the line for the main wheels from the stand, and where the nose points in the end, true degrees.
#[derive(Clone, Debug)] pub struct Push { pub line: Line, pub face: f64 }
/// All the ways off a place, tail first onto the taxi line behind it. Nothing may stand where wings and tail swing round.
pub fn pushes(net: &Net, place: &Place, b: &Body) -> Vec<Push> {
    let more = b.half - SMALL.half; let longer = b.between - SMALL.between; let b = *b;
    let here = net.local(place.lat, place.lon); let back = -way(place.heading); let own = |p: DVec2| { let d = p - here; DVec2::new(d.dot(way(place.heading + 90.0)), d.dot(way(place.heading))) };
    let room = |from: DVec2, to: DVec2, wide: f64| (0..=10).all(|i| { let p = from.lerp(to, i as f64 / 10.0); net.stands.iter().all(|s| s.distance(here) < 6.0 || s.distance(p) > wide) });
    let mut found: Vec<(f64, DVec2)> = net.pieces().filter_map(|(a, b)| { let t = (b - a).normalize_or_zero(); let cross = back.perp_dot(t); if cross.abs() < 0.4 { return None } let u = (a - here).perp_dot(t) / cross; let q = here + back * u; let along = (q - a).dot(t); (u > 24.0 && u < 150.0 && along > -1.0 && along < a.distance(b) + 1.0).then_some((u, t)) }).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0)); let mut out: Vec<Push> = vec![]; let first = found.first().map(|f| f.0);
    for (u, t) in found.into_iter().filter(|f| Some(f.0) == first || f.0 < first.unwrap() + 45.0) { let q = here + back * u;
        for face in [t, -t] { let h = heading(face); if out.iter().any(|o| part(o.face - h).abs() < 40.0) { continue }
            // Where stands lie at a slant one way round is a hairpin; only what ends well is offered.
            let push = |d: f64| { let e = q - face * d; if !(room(q, e, 38.0 + more) && room(here + back * u * 0.7, q, 34.0 + more)) { return None } let p = Push { line: Line::new(&[own(here), own(q), own(e)], 17.0), face: h }; let (off, turned, worst) = rehearse(&p, place, &b); (off < 2.0 && turned < 6.0 && worst < 3.0).then_some(p) };
            if let Some(p) = [52.0, 60.0, 44.0, 36.0].into_iter().map(|d| d + longer * 2.0).find_map(push) { out.push(p) } } }
    out
}
/// Rolls a make-believe airliner back along a line the way the tug does. Returns how far from the line's end it stops, how many degrees its nose is off, and how far beside the line it came.
fn rehearse(w: &Push, place: &Place, b: &Body) -> (f64, f64, f64) {
    let (mut p, mut h, mut s, mut turned, mut worst) = (DVec2::new(0.0, b.main()), 0.0f64, 0.0, 0.0f64, 0.0f64); let dt = 1.0 / 20.0;
    for _ in 0..20 * 400 { let want = steer(&w.line, &mut s, p, h, b); turned += (want - turned).clamp(-14.0 * dt, 14.0 * dt); let left = w.line.length() - s; if left < 0.35 { break } let v = pace(left, turned); p -= way(h) * v * dt; h -= (v / b.between * turned.to_radians().tan()).to_degrees() * dt; let k = (s / w.line.step) as usize; worst = worst.max((k.saturating_sub(24)..(k + 24).min(w.line.points.len())).map(|k| w.line.points[k].distance(p)).fold(f64::MAX, f64::min)) }
    (p.distance(w.line.at(w.line.length())), part(h + place.heading - w.face).abs(), worst)
}
/// How fast it is pushed, metres a second: slower round bends, and gently to a stop.
fn pace(left: f64, turned: f64) -> f64 { (0.5 * left).sqrt().clamp(0.25, if turned.abs() > 18.0 { 1.25 } else { 1.7 }) }
/// Straight back, for places that no line leads past.
fn straight(place: &Place) -> Push { Push { line: Line::new(&[DVec2::ZERO, DVec2::new(0.0, -42.0)], 1.0), face: place.heading } }

/// Each piece's file, how much further right, up and back it stands than the vehicle's middle, how far it rises when the vehicle does its work, and for arms how many degrees they turn meanwhile about a hinge this far up and back.
type Piece = (&'static str, [f32; 3], f32, Option<(f32, [f32; 2])>);
/// A vehicle in its pieces.
struct Kind { pieces: &'static [Piece], /// The orange lamp on its roof, right, up and back.
    lamp: [f32; 3], speed: f64 }
const FUEL: usize = 0; const FOOD: usize = 1; const BELT: usize = 2; const BAGS: usize = 3; const STAIRS: usize = 4;
const KINDS: [Kind; 5] = [
    // Its author has it facing the tail; the hose hangs from the wing beside it and is there only while it runs.
    Kind { pieces: &[("crew/fuel", [-11.2, 0.0, 2.97], 0.0, None)], lamp: [0.0, 3.2, 3.6], speed: 4.0 },
    Kind { pieces: /* the box goes up on its scissors, the platform before it down to the door's sill, and the legs to the ground */ &[("crew/catering", [0.0; 3], 0.0, None), ("crew/catering-box", [0.0, 0.42, 0.0], 2.09, None), ("crew/catering-platform", [0.0, 3.07, 0.0], 0.34, None), ("crew/catering-arm-top", [0.0, 1.17, 0.0], 2.09, Some((17.0, [1.31, -2.271]))), ("crew/catering-arm-bottom", [0.0, 1.17, 0.0], 0.0, Some((-17.0, [1.237, -2.271]))), ("crew/catering-lift", [0.0, 0.40, 0.0], -0.38, None)], lamp: [0.0, 3.2, -3.9], speed: 4.0 },
    Kind { pieces: &[("crew/belt", [-6.2, 0.0, -7.93], 0.0, None)], lamp: [0.0, 1.6, 0.0], speed: 3.0 },
    Kind { pieces: &[("ramp/tractor2-gen", [0.0; 3], 0.0, None), ("ramp/cart1-gen", [0.0, 0.0, 4.4], 0.0, None), ("ramp/cart1-gen", [0.0, 0.0, 8.3], 0.0, None)], lamp: [0.0, 1.9, 0.0], speed: 4.0 },
    Kind { pieces: &[("crew/stairs", [4.65, 0.0, 0.0], 0.0, None)], lamp: [0.0, 6.2, 0.0], speed: 3.0 },
];
/// How the pieces of a kind are turned against the way it drives.
const TURNED: [f32; 5] = [180.0, 0.0, 90.0, 0.0, -90.0];
/// Where a vehicle stops at an aircraft and which way it then points, by way of which corners. Everybody comes along behind the stands from the right.
fn path(kind: usize, a320: bool, b: &Body) -> Vec<DVec2> {
    let p = DVec2::new; if !a320 { let x = b.half + 3.2; return vec![p(70.0, -26.0), p(x, -26.0), p(x, -0.5)] }
    if b.half < 20.0 { return match kind { FUEL => vec![p(120.0, -47.0), p(13.6, -47.0), p(13.6, 3.0)], FOOD => vec![p(120.0, -47.0), p(18.6, -47.0), p(18.6, 14.54), p(6.62, 14.54)], BELT => vec![p(120.0, -47.0), p(18.0, -47.0), p(18.0, -7.93), p(6.2, -7.93)], BAGS => vec![p(120.0, -47.0), p(9.2, -47.0), p(9.2, -13.5)], _ => vec![p(120.0, -47.0), p(-18.4, -47.0), p(-18.4, 14.0), p(-4.65, 14.0)] } }
    // The big ones: behind their longer tails, under their higher wings, and to doors further back and out.
    let lane = -(b.tail + 28.2); let (back, out) = b.door; let hold = 18.8 - 0.63 * (18.8 + b.tail); let clear = b.half + 1.5;
    match kind { FUEL => vec![p(120.0, lane), p(b.half * 0.62, lane), p(b.half * 0.62, -9.0)], FOOD => vec![p(120.0, lane), p(clear, lane), p(clear, 14.54 - back), p(6.62 + out, 14.54 - back)], BELT => vec![p(120.0, lane), p(17.0, lane), p(17.0, hold), p(6.2 + out, hold)], BAGS => vec![p(120.0, lane), p(9.4 + out, lane), p(9.4 + out, hold - 5.6)], _ => vec![p(120.0, lane), p(-clear, lane), p(-clear, 14.0 - back), p(-4.65 - out, 14.0 - back)] }
}
#[derive(Clone, Copy, PartialEq, Debug)] enum Doing { Coming, /// Seconds it has been at work.
    There(f32), /// Backwards as it came, up to the lane behind the stand, and then away.
    Backing, Going }
struct Truck { kind: usize, root: Entity, parts: Vec<Entity>, lamp: Entity, line: Line, away: Line, s: f64, v: f64, doing: Doing, up: f32, place: Place, /// Still out of sight, until the one before it has gone ahead.
    held: bool }
impl Truck { fn stands(&self) -> (DVec2, f64) { match self.doing { Doing::Going => (self.away.at(self.s), self.away.way(self.s)), _ => (self.line.at(self.s), self.line.way(self.s)) } } }

/// What the one with the wands shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)] pub enum Sign { Rest, Ahead, Left, Right, Slow, Stop, Bye, Walk }
const SIGNS: [Sign; 8] = [Sign::Rest, Sign::Ahead, Sign::Left, Sign::Right, Sign::Slow, Sign::Stop, Sign::Bye, Sign::Walk];
/// How far each arm is lifted out sideways from hanging down, and how much further its lower half, in degrees; the one on their own left first.
fn arms(sign: Sign, t: f32) -> [(f32, f32); 2] {
    let beckon = (88.0, 62.0 + 42.0 * t.sin()); let still = (6.0, 0.0);
    match sign { Sign::Rest | Sign::Walk => [still; 2], Sign::Ahead => [beckon; 2], /* to the pilot's left is to their right */ Sign::Left => [beckon, (90.0, 0.0)], Sign::Right => [(90.0, 0.0), beckon], Sign::Slow => { let a = (52.0 + 24.0 * t.sin(), 0.0); [a; 2] } Sign::Stop => [(150.0, 36.0); 2], Sign::Bye => [still, (158.0 + 8.0 * t.sin(), 6.0)] }
}
const SHOULDER: Vec3 = Vec3::new(0.205, 1.50, 0.0); const ELBOW: f32 = 0.31; const HAND: f32 = 0.66;
/// The figure faces -z, so its own right is +x.
fn lift(p: Vec3, (upper, lower): (f32, f32)) -> Vec3 {
    let side = p.x.signum(); let q = Vec3::new(p.x * side, p.y, p.z) - SHOULDER; let turn = |q: Vec3, a: f32| { let (s, c) = a.to_radians().sin_cos(); Vec3::new(q.x * c - q.y * s, q.x * s + q.y * c, q.z) };
    let down = -q.y; let bent = if down > ELBOW { let e = Vec3::new(0.05, -ELBOW, 0.0); e + turn(q - e, lower * ((down - ELBOW) / 0.06).clamp(0.0, 1.0)) } else { q };
    let much = ((down + 0.07) / 0.16).clamp(0.0, 1.0); let r = turn(bent, upper * much) + SHOULDER; Vec3::new(r.x * side, r.y, r.z)
}
/// Whether a corner of the resting figure belongs to an arm.
fn arm(p: Vec3) -> bool { let x = p.x.abs(); p.y > 0.66 && p.y < 1.56 && x > if p.y > 1.30 { 0.185 } else if p.y > 1.05 { 0.225 } else { 0.215 } }
fn posed(sign: Sign, t: f32, p: Vec3) -> Vec3 { if sign == Sign::Walk { return life::stride(t, p) } if !arm(p) { return p } let a = arms(sign, t); lift(p, a[(p.x > 0.0) as usize]) }

struct Guide { root: Entity, body: Entity, wands: [Entity; 2], at: (f64, f64), heading: f64, sign: Sign, phase: f32, shown: Option<(Sign, usize)>, seen: bool }

/// How far the push has come.
#[derive(Clone, Copy, PartialEq, Debug, Default)] pub enum Stage { #[default] Idle, /// Waits for vehicles and bridge to be clear of the aircraft.
    Clearing, /// The tug takes the nose wheel.
    Hooking(f32), /// The pilot has to let the brake go.
    Brake, Pushing, /// Stands still at the end, or because the pilot wants to; until the brake is set.
    Halt, Unhooking(f32), Gone }
#[derive(Resource, Default)] pub struct Crew {
    /// The stand the aircraft is on, or was pushed off.
    place: Option<Place>, begun: bool, a320: bool, size: Option<Body>, trucks: Vec<Truck>, ways: Vec<Push>, looking: Option<Task<Vec<Push>>>, chosen: Option<Push>, pub stage: Stage, s: f64, turned: f64, ended: bool, warned: bool,
    /// The tug: its body and lamp, where it is on its way home, and how far it has come.
    tug: Option<(Entity, Entity)>, /// On its way to an aircraft that has come in, tail first, metres still to go.
    coming: Option<(Line, f64)>, home: Option<(Place, Line, f64)>, tug_at: Option<((f64, f64), f64)>,
    guide: Option<Guide>, figures: Vec<(Sign, Option<Figure>)>, wand: Option<(Handle<Mesh>, Handle<StandardMaterial>)>, bulb: Option<(Handle<Mesh>, Handle<StandardMaterial>)>,
    /// How full the tanks shall be, and how full the pump has made them.
    fuel: Option<f64>, pumped: Option<f64>, power: bool, flown: bool, greeted: bool, /// Where the arriving pilot is being shown to.
    goal: Option<Place>, halted: f32, last: Option<(f64, f64)>, since: f64, clock: f64 }

impl Crew { /// For pictures: as if the aircraft had flown here.
    pub fn arrive(&mut self, handling: &mut Handling) { self.flown = true; handling.parked = false }
    pub fn sign(&self) -> Option<Sign> { self.guide.as_ref().map(|g| g.sign) } pub fn guiding(&self) -> bool { self.goal.is_some() }
    /// How many vehicles stand at the aircraft and work.
    pub fn at_work(&self) -> usize { self.trucks.iter().filter(|t| matches!(t.doing, Doing::There(s) if s > 11.0)).count() } }
fn say(says: &mut MessageWriter<Say>, text: impl Into<String>, spoken: &str) { says.write(Say { voice: Voice::Crew, station: "Ground crew".into(), text: text.into(), spoken: spoken.into() }); }
fn compass(h: f64) -> &'static str { ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"][((h + 22.5).rem_euclid(360.0) / 45.0) as usize % 8] }

/// Everything is cleared away when a flight begins or ends.
pub fn dismiss(mut crew: ResMut<Crew>, mut towed: ResMut<Towed>, mut bridges: ResMut<Bridges>, mut commands: Commands) { empty(&mut crew, &mut commands); towed.0 = None; bridges.away = false }
fn empty(c: &mut Crew, commands: &mut Commands) {
    for t in c.trucks.drain(..) { commands.entity(t.root).try_despawn(); } if let Some((e, _)) = c.tug { commands.entity(e).try_despawn(); } if let Some(g) = &c.guide { commands.entity(g.root).try_despawn(); }
    let (figures, wand, bulb) = (std::mem::take(&mut c.figures), c.wand.take(), c.bulb.take()); *c = Crew { figures, wand, bulb, ..default() };
}
/// Metres from the middle to a wing tip.
fn span(id: &str) -> f64 { match id { "dhc6" => 9.9, "pc6" => 7.9, "dr400" => 4.4, _ => 5.5 } }

type Things<'w, 's> = Query<'w, 's, (&'static mut MapPos, &'static mut Transform, &'static mut Visibility), With<Steady>>;
/// The crew's work, before the camera moves, so that everything is where the aircraft is.
#[allow(clippy::too_many_arguments)]
pub fn work((time, paused, clock): (Res<Time>, Res<Paused>, Res<Clock>), (flight, setup, land, traffic): (Res<Flight>, Res<Setup>, Res<Land>, Res<Traffic>), mut crew: ResMut<Crew>, mut bridges: ResMut<Bridges>, mut towed: ResMut<Towed>, (cleared, mut handling, mut radio): (Res<Cleared>, ResMut<Handling>, ResMut<Radio>),
    mut asks: MessageReader<Ask>, mut says: MessageWriter<Say>, mut dos: MessageWriter<Do>, mut commands: Commands, mut things: Things, mut parts: Query<&mut Transform, Without<Steady>>, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<StandardMaterial>>) {
    let c = &mut *crew; let dt = if paused.0 { 0.0 } else { time.delta_secs_f64().min(0.1) }; let here = { let ahead = common::liner::mark(&setup.aircraft); if ahead == 0.0 { (flight.lat, flight.lon) } else { geo::offset(flight.lat, flight.lon, flight.heading, ahead) } };
    // Set back to the start of the flight, or somewhere else altogether: the crew begins anew as well.
    if c.last.is_some_and(|l| geo::distance_bearing(l, here).0 > 60.0) { empty(c, &mut commands); towed.0 = None; bridges.away = false; *handling = default(); radio.crew.clear() } c.last = Some(here); if !flight.on_ground { c.flown = true }
    if !c.begun { c.begun = true; c.a320 = common::liner::flown(&setup.aircraft).is_some(); c.size = Some(if c.a320 { Body::of(&setup.aircraft) } else { Body { half: span(&setup.aircraft), ..SMALL } }); c.since = time.elapsed_secs_f64();
        if let Start::Stand { .. } = &setup.start && flight.on_ground { settle(c, Place { lat: here.0, lon: here.1, heading: flight.heading }, false, &mut commands, &mut meshes, &mut paints); handling.parked = true; if c.a320 && !flight.engines.iter().any(|e| e.running) { dos.write(Do(Command::Chocks(true))); } } }
    if let Some(t) = &mut c.looking && let Some(w) = block_on(poll_once(t)) { c.ways = w; c.looking = None }
    let own = Place { lat: here.0, lon: here.1, heading: flight.heading }; let rolling = flight.gs_kt > 1.2 && towed.0.is_none();
    // Whoever drives off by themselves is let go.
    if handling.parked && rolling && c.place.is_some_and(|p| p.see(here.0, here.1).length() > 2.5) { handling.parked = false; for t in &mut c.trucks { leave(t) } if c.power { c.power = false; dos.write(Do(Command::GroundPower(false))); } if !matches!(c.stage, Stage::Gone) { c.stage = Stage::Idle } if let Some(g) = &mut c.guide { g.sign = Sign::Bye } c.fuel = None }

    let mut chosen = vec![]; for Ask(id) in asks.read() { chosen.push(*id) }
    for id in chosen { match id {
        "crew-fuel-full" | "crew-fuel-half" => { let want = if id == "crew-fuel-full" { 1.0 } else { 0.5 }; c.fuel = Some(want); send(c, FUEL, &mut commands, &mut meshes, &mut paints); say(&mut says, format!("The fuel truck is on its way. {} it is.", if want > 0.9 { "Full tanks" } else { "Half tanks" }), "one moment please") }
        "crew-load" => { for k in [FOOD, BELT, BAGS] { send(c, k, &mut commands, &mut meshes, &mut paints) } say(&mut says, "Food and bags are coming.", "one moment please") }
        "crew-stairs" => { if c.trucks.iter().any(|t| t.kind == STAIRS && !matches!(t.doing, Doing::Backing | Doing::Going)) { for t in c.trucks.iter_mut().filter(|t| t.kind == STAIRS) { leave(t) } say(&mut says, "Taking the stairs away.", "") } else { send(c, STAIRS, &mut commands, &mut meshes, &mut paints); say(&mut says, "Stairs are coming to the front door.", "one moment please") } }
        "crew-bridge" => { bridges.away = !bridges.away; if bridges.away { say(&mut says, "The bridge is drawing back.", "disconnected") } else { say(&mut says, if flight.engines.iter().any(|e| e.running) { "Engines off first, then the bridge comes to you." } else { "The bridge is coming to your door." }, "connecting") } }
        "crew-power" => { c.power = !c.power; dos.write(Do(Command::GroundPower(c.power))); say(&mut says, if c.power { "Ground power connected." } else { "Ground power disconnected." }, if c.power { "connected" } else { "disconnected" }) }
        "crew-clear" => { for t in &mut c.trucks { leave(t) } say(&mut says, "Everybody is leaving the aircraft.", "") }
        "crew-push-1" | "crew-push-2" | "crew-push-straight" => {
            if cleared.controlled && !cleared.push && !c.warned { c.warned = true; say(&mut says, "We have no clearance yet. Ask the tower page for push back, or tell us again and we go anyway.", "access denied"); continue }
            let place = c.place.unwrap_or(own); let w = match id { "crew-push-1" => order(&c.ways, cleared.face).first().cloned(), "crew-push-2" => order(&c.ways, cleared.face).get(1).cloned(), _ => None }.unwrap_or_else(|| straight(&place));
            c.chosen = Some(w); c.s = 0.0; c.turned = 0.0; c.ended = false; c.stage = Stage::Clearing; bridges.away = true; c.fuel = None; for t in &mut c.trucks { leave(t) } if c.power { c.power = false; dos.write(Do(Command::GroundPower(false))); }
            let clear = c.trucks.is_empty() && bridges.own.is_none_or(|o| o <= 0.0); say(&mut says, if clear { "Good. The tug is taking your nose wheel." } else { "We clear the aircraft first, then the tug takes your nose wheel." }, "one moment please") }
        "crew-halt" => if c.stage == Stage::Pushing { c.stage = Stage::Halt; say(&mut says, "Stopping.", "please hold") } else if c.stage == Stage::Clearing { c.stage = Stage::Idle; bridges.away = false; c.chosen = None; say(&mut says, "Push back cancelled.", "cancelled") },
        "crew-on" => if c.stage == Stage::Halt && !c.ended { c.stage = if flight.parking_brake { Stage::Brake } else { Stage::Pushing }; say(&mut says, "Going on.", "thank you") },
        "crew-let-go" => if c.stage == Stage::Halt { c.ended = true },
        _ => {} } }

    // Fuel runs while the truck is there.
    let pumping = c.trucks.iter().any(|t| t.kind == FUEL && matches!(t.doing, Doing::There(s) if s > 6.0));
    if !pumping { c.pumped = None }
    if let Some(want) = c.fuel && pumping && dt > 0.0 { let now = c.pumped.unwrap_or(flight.fuel_l / flight.fuel_max_l.max(1.0)); let by = dt / if c.a320 { 150.0 } else { 45.0 }; let next = if want > now { (now + by).min(want) } else { (now - by).max(want) };
        if (want - now).abs() < 1e-6 { c.fuel = None; c.pumped = None; for t in c.trucks.iter_mut().filter(|t| t.kind == FUEL) { leave(t) } say(&mut says, format!("Fuelling finished, {:.0} litres on board.", flight.fuel_l), "disconnected thank you") } else { c.pumped = Some(next); dos.write(Do(Command::Fuel(next))); } }

    drive(c, dt, &land, &traffic, &mut commands, &mut things, &mut parts);

    // The push.
    let calm = c.coming.is_none() && c.trucks.iter().all(|t| matches!(t.doing, Doing::Going)) && bridges.own.is_none_or(|o| o <= 0.0); let brake = flight.parking_brake; let mut tow = None;
    match c.stage {
        Stage::Clearing => if calm { c.stage = Stage::Hooking(0.0) },
        Stage::Hooking(t) => { let t = t + dt as f32; c.stage = if t < HOOK { Stage::Hooking(t) } else { dos.write(Do(Command::Chocks(false))); if brake { say(&mut says, "Tug connected, chocks away. Release the parking brake, captain.", "connected"); Stage::Brake } else { say(&mut says, "Tug connected. Here we go.", "connected"); Stage::Pushing } } }
        Stage::Brake => { tow = Some(sim::Tow { speed: 0.0, steer: c.turned }); if !brake { c.stage = Stage::Pushing; say(&mut says, "Brake released, thank you. Pushing back. You can start your engines.", "thank you") } }
        Stage::Pushing => { let place = c.place.unwrap_or(own); let ahead = part(flight.heading - place.heading); let size = c.size.unwrap_or(SMALL); let main = place.see(here.0, here.1) + way(ahead) * size.main(); let w = c.chosen.get_or_insert_with(|| straight(&place)); let want = steer(&w.line, &mut c.s, main, ahead, &size); c.turned += (want - c.turned).clamp(-14.0 * dt, 14.0 * dt);
            // The main wheels begin a little ahead of the stand's middle and end as much ahead of the line's end.
            let left = w.line.length() - c.s; let behind = way(place.heading + ahead + 180.0); let blocked = traffic.planes.iter().any(|o| o.on_ground && o.awake && { let (la, lo, _) = geo::from_map(o.pos); let (d, b) = geo::distance_bearing(here, (la, lo)); let p = way(b) * d; let f = p.dot(behind); f > 0.0 && f < 43.0 + size.tail && p.perp_dot(behind).abs() < 14.1 + size.half });
            if left < 0.35 { c.stage = Stage::Halt; c.ended = true; say(&mut says, "Push back complete. Set the parking brake, captain.", "please hold") }
            let v = if blocked { 0.0 } else { pace(left, c.turned) }; tow = Some(sim::Tow { speed: -v, steer: c.turned }) }
        Stage::Halt => { tow = Some(sim::Tow { speed: 0.0, steer: c.turned }); if c.ended && brake && flight.gs_kt < 0.3 { c.stage = Stage::Unhooking(0.0); say(&mut says, "Brake set, thank you. Taking the tug away.", "thank you") } }
        Stage::Unhooking(t) => { let t = t + dt as f32; if t < HOOK { c.stage = Stage::Unhooking(t); tow = Some(sim::Tow::default()) } else { c.stage = Stage::Gone; c.home = Some(back_home(c, &own)); say(&mut says, format!("Tug disconnected. Watch for the all-clear on your {}. Have a good flight!", if gate_side(c, &own) < 0.0 { "left" } else { "right" }), "disconnected goodbye") } }
        Stage::Idle | Stage::Gone => {} }
    if towed.0 != tow { towed.0 = tow }
    tug(c, dt, &own, &land, &mut things, &mut parts, time.elapsed_secs_f64());

    guide(c, dt, &own, &flight, &traffic, &cleared, &mut handling, &land, &mut says, &mut commands, &mut things, (&mut meshes, &mut paints));

    // Hello, once everything has settled.
    if handling.parked && !c.greeted && time.elapsed_secs_f64() - c.since > 5.0 { c.greeted = true; let h = clock.hours; let (words, hello) = if h < 12.0 { ("Good morning", "good morning") } else if h < 18.0 { ("Good afternoon", "good afternoon") } else { ("Good evening", "good evening") };
        say(&mut says, format!("{words}, captain. The ground crew is here. Open the radio page (J) if you need anything."), hello) }

    let now = Handling { parked: handling.parked && !matches!(c.stage, Stage::Pushing | Stage::Halt | Stage::Unhooking(_) | Stage::Gone), tug: matches!(c.stage, Stage::Brake | Stage::Pushing | Stage::Halt | Stage::Unhooking(_)), pushing: c.stage == Stage::Pushing, pushed: c.stage == Stage::Gone, bridge: bridges.own.is_some_and(|o| o > 0.02), busy: !c.trucks.is_empty() || matches!(c.stage, Stage::Clearing | Stage::Hooking(_)) }; if *handling != now { *handling = now }
    let list = choices(c, &now, &bridges, &cleared, flight.engines.iter().any(|e| e.running)); if radio.crew != list { radio.crew = list }
}
/// Seconds to take hold of the nose wheel or to let it go.
const HOOK: f32 = 9.0;
/// The ways off the stand, the one the controller wants first.
fn order(ways: &[Push], face: Option<f64>) -> Vec<Push> { let mut w = ways.to_vec(); if let Some(f) = face { w.sort_by(|a, b| part(a.face - f).abs().total_cmp(&part(b.face - f).abs())) } w }
/// What can be asked of the crew now.
fn choices(c: &Crew, h: &Handling, bridges: &Bridges, cleared: &Cleared, running: bool) -> Vec<Choice> {
    let mut out = vec![]; let mut add = |id: &'static str, words: String| out.push(Choice { id, words }); let there = |k: usize| c.trucks.iter().any(|t| t.kind == k && !matches!(t.doing, Doing::Backing | Doing::Going));
    match c.stage { Stage::Clearing | Stage::Pushing => { add("crew-halt", if c.stage == Stage::Pushing { "Stop the push" } else { "Cancel the push back" }.into()); return out } Stage::Halt if !c.ended => { add("crew-on", "Go on pushing".into()); add("crew-let-go", "Far enough, take the tug away".into()); return out } Stage::Halt | Stage::Hooking(_) | Stage::Brake | Stage::Unhooking(_) => return out, _ => {} }
    if !h.parked { return out }
    if c.a320 && c.tug.is_some() { let place = c.place.map_or(0.0, |p| p.heading); if c.looking.is_none() { for (k, w) in order(&c.ways, cleared.face).iter().take(2).enumerate() { let side = if part(w.face - place) < 0.0 { "left" } else { "right" }; add(["crew-push-1", "crew-push-2"][k], format!("Push back, nose to the {side} ({})", compass(w.face))) } if c.ways.is_empty() { add("crew-push-straight", "Push back, straight".into()) } } }
    if !there(FUEL) && !running { add("crew-fuel-full", "Fill the tanks".into()); add("crew-fuel-half", "Fuel for half tanks".into()) }
    if c.a320 { if !there(FOOD) { add("crew-load", "Load food and bags".into()) } if bridges.own.is_some() { add("crew-bridge", if bridges.away { "Bring the boarding bridge" } else { "Take the boarding bridge away" }.into()) } else { add("crew-stairs", if there(STAIRS) { "Take the stairs away" } else { "Bring stairs" }.into()) } add("crew-power", if c.power { "Disconnect ground power" } else { "Connect ground power" }.into()) }
    if c.trucks.iter().any(|t| !matches!(t.doing, Doing::Backing | Doing::Going)) { add("crew-clear", "Send everybody away".into()) } out
}
/// The aircraft is on a stand now, with a tug before its nose if it can be pushed, and somebody with a headset beside it.
fn settle(c: &mut Crew, place: Place, landed: bool, commands: &mut Commands, meshes: &mut Assets<Mesh>, paints: &mut Assets<StandardMaterial>) {
    c.place = Some(place); c.stage = Stage::Idle; c.warned = false; c.goal = None; c.home = None; c.ways.clear(); c.chosen = None; c.greeted = false;
    if c.guide.is_none() { let p = place.at(if c.a320 { DVec2::new(-6.2, 21.0) } else { DVec2::new(-3.4, 7.5) }); hire(c, p, place.heading + 180.0, commands, meshes, paints) }
    if c.a320 { if c.tug.is_none() { let e = body(&[("crew/tug", [0.0; 3], 0.0, None)], [0.0, 2.5, -4.6], 0.0, c, commands, meshes, paints); c.tug = Some((e.0, e.2)); c.coming = landed.then(|| { let l = Line::new(&[DVec2::new(0.0, NOSE_WHEEL + 3.9), DVec2::new(0.0, NOSE_WHEEL + 26.0), DVec2::new(62.0, NOSE_WHEEL + 32.0)], 12.0); let s = l.length(); (l, s) }) }
        // The lines round the airport are many; finding the ways off takes a moment.
        let near = airports().iter().map(|a| (geo::distance_bearing((a.lat, a.lon), (place.lat, place.lon)).0, a)).min_by(|a, b| a.0.total_cmp(&b.0)); let size = c.size.unwrap_or(SMALL); if let Some((d, a)) = near && d < 8_000.0 { c.looking = Some(AsyncComputeTaskPool::get().spawn(async move { pushes(&Net::new(a, |_| true), &place, &size) })) } }
}
/// Puts a vehicle together: its body, its pieces and its lamp.
fn body(pieces: &'static [Piece], lamp: [f32; 3], turned: f32, c: &mut Crew, commands: &mut Commands, meshes: &mut Assets<Mesh>, paints: &mut Assets<StandardMaterial>) -> (Entity, Vec<Entity>, Entity) {
    let bulb = c.bulb.get_or_insert_with(|| (meshes.add(Sphere::new(0.13).mesh().ico(2).unwrap()), paints.add(StandardMaterial { base_color: Color::srgb(0.9, 0.35, 0.02), emissive: LinearRgba::rgb(2_600.0, 900.0, 40.0), emissive_exposure_weight: 0.0, perceptual_roughness: 0.3, ..default() }))).clone();
    let (mut parts, mut light) = (vec![], Entity::PLACEHOLDER); let turn = Quat::from_rotation_y(-turned.to_radians());
    let root = commands.spawn((Name::new("ground crew"), Steady, MapPos::default(), Transform::default(), Visibility::Hidden)).with_children(|k| { for (p, at, ..) in pieces { parts.push(k.spawn((Parked(p.to_string()), Transform::from_translation(turn * Vec3::from(*at)).with_rotation(turn), Visibility::default())).id()) } light = k.spawn((Mesh3d(bulb.0), MeshMaterial3d(bulb.1), common::mirrored(), bevy::light::NotShadowCaster, Transform::from_translation(Vec3::from(lamp)))).id(); }).id(); (root, parts, light)
}
fn send(c: &mut Crew, kind: usize, commands: &mut Commands, meshes: &mut Assets<Mesh>, paints: &mut Assets<StandardMaterial>) {
    let Some(place) = c.place else { return }; if c.trucks.iter().any(|t| t.kind == kind && !matches!(t.doing, Doing::Backing | Doing::Going)) { return }
    let k = &KINDS[kind]; let (root, parts, lamp) = body(k.pieces, k.lamp, TURNED[kind], c, commands, meshes, paints); let corners = path(kind, c.a320, &c.size.unwrap_or(SMALL)); let lane = corners[0].y; let x = corners[1].x; let line = Line::new(&corners, 6.5);
    // Out of the lane tail first to the right, and on along behind the stands to the left.
    let away = Line::new(&[DVec2::new(x + 12.0, lane), DVec2::new(-110.0, lane)], 6.5); c.trucks.push(Truck { kind, root, parts, lamp, line, away, s: 0.0, v: 0.0, doing: Doing::Coming, up: 0.0, place, held: false });
}
fn leave(t: &mut Truck) { if !matches!(t.doing, Doing::Backing | Doing::Going) { t.doing = Doing::Backing } }
fn put(e: Entity, place: (f64, f64), heading: f64, high: f64, land: &Land, things: &mut Things) {
    // Stands as level as the ground under it.
    let g = land.ground(place.0, place.1); let Ok((mut at, mut turn, mut seen)) = things.get_mut(e) else { return }; let to = geo::to_map(place.0, place.1, g.height + high); if at.0.distance_squared(to) > 1e-8 { at.0 = to } let r = geo::attitude(place.0, place.1, heading, 0.0, 0.0).as_quat(); if turn.rotation.angle_between(r) > 1e-6 { turn.rotation = r } if g.exact { seen.set_if_neq(Visibility::Inherited); }
}
/// Moves the vehicles on. `busy` says whether something else rolls through this strip: a place to stand and look, which way, how far and how wide.
fn roll(trucks: &mut [Truck], dt: f64, busy: &dyn Fn(&Place, DVec2, DVec2, f64, f64) -> bool) {
    let mut queue: Vec<(DVec2, Doing)> = vec![];
    for t in trucks.iter_mut() {
        let k = &KINDS[t.kind]; let len = t.line.length(); let (at, facing) = t.stands();
        // Behind somebody who came earlier, or before an airliner that rolls past, it waits.
        let dir = way(facing) * if t.doing == Doing::Backing { -1.0 } else { 1.0 }; let near = |p: DVec2, long: f64, wide: f64| { let d = p - at; let f = d.dot(dir); f > -0.5 && f < long && d.perp_dot(dir).abs() < wide };
        let wait = t.doing == Doing::Coming && queue.iter().any(|q| if matches!(q.1, Doing::There(_)) { near(q.0, 7.0, 1.4) } else { near(q.0, 13.5, 3.0) }) || t.doing != Doing::Backing && busy(&t.place, at, dir, 48.0, 24.0); t.held = wait && t.doing == Doing::Coming && t.s < 0.1;
        let (v, down) = match t.doing { Doing::Coming => (k.speed.min((2.0 * 0.5 * (len - t.s)).sqrt() + 0.12), 1.4), Doing::There(_) => (0.0, 1.0), Doing::Backing => (if t.up > 0.01 { 0.0 } else { 1.9f64.min((0.8 * t.s).sqrt() + 0.2) }, 1.0), Doing::Going => (k.speed + 1.5, 1.4) }; let v = if wait { 0.0 } else { v }; t.v += (v - t.v).clamp(-down * dt, 0.7 * dt);
        // Tighter bends are taken slower.
        let bend = part(t.line.way(t.s + 3.0) - t.line.way(t.s)).abs(); if t.doing == Doing::Coming && bend > 8.0 { t.v = t.v.min(2.6) }
        match &mut t.doing { Doing::Coming => { t.s += t.v * dt; if len - t.s < 0.05 { t.s = len; t.v = 0.0; t.doing = Doing::There(0.0) } } Doing::There(s) => { *s += dt as f32; let stay = match t.kind { FOOD => 90.0, BELT | BAGS => 95.0, _ => f32::MAX }; if *s > stay { t.doing = Doing::Backing } }
            Doing::Backing => { t.s -= t.v * dt; if t.s <= lane(&t.line) { t.s = 0.0; t.doing = Doing::Going } } Doing::Going => t.s += t.v * dt }
        let work = matches!(t.doing, Doing::There(s) if s > 2.0); t.up = (t.up + dt as f32 / 9.0 * if work { 1.0 } else { -1.0 }).clamp(0.0, 1.0); queue.push((t.stands().0, t.doing));
    }
}
fn drive(c: &mut Crew, dt: f64, land: &Land, traffic: &Traffic, commands: &mut Commands, things: &mut Things, parts: &mut Query<&mut Transform, Without<Steady>>) {
    c.clock += dt; let clock = c.clock;
    roll(&mut c.trucks, dt, &|place, at, dir, long, wide| traffic.planes.iter().any(|o| o.on_ground && o.awake && { let (la, lo, _) = geo::from_map(o.pos); let d = place.see(la, lo) - at; let f = d.dot(dir); f > 0.0 && f < long && d.perp_dot(dir).abs() < wide }));
    for (n, t) in c.trucks.iter_mut().enumerate() {
        if t.held { continue } let up = t.up * t.up * (3.0 - 2.0 * t.up);
        for ((_, base, rise, arm), e) in KINDS[t.kind].pieces.iter().zip(&t.parts) { if (*rise != 0.0 || arm.is_some()) && let Ok(mut p) = parts.get_mut(*e) { let base = Vec3::from(*base); let (at, turn) = match arm { Some((deg, [y, z])) => { let (hinge, r) = (Vec3::new(0.0, *y, *z), Quat::from_rotation_x((deg * up).to_radians())); (hinge + r * (base - hinge), r) } None => (base, Quat::IDENTITY) }; let at = at + Vec3::Y * rise * up; if p.translation.distance_squared(at) > 1e-8 || p.rotation.angle_between(turn) > 1e-4 { p.translation = at; p.rotation = turn } } }
        if let Ok(mut l) = parts.get_mut(t.lamp) { let on = if (clock + n as f64 * 0.31) % 1.1 < 0.5 && t.v.abs() > 0.05 { 1.0 } else { 0.35 }; if (l.scale.x - on).abs() > 0.01 { l.scale = Vec3::splat(on) } }
        let (at, facing) = t.stands(); put(t.root, t.place.at(at), t.place.heading + facing, 0.0, land, things);
    }
    c.trucks.retain(|t| { let gone = t.doing == Doing::Going && t.s >= t.away.length() - 0.5; if gone { commands.entity(t.root).try_despawn(); } !gone });
}
/// How far along its way in a vehicle has backed out when it can drive off forwards: still on the lane behind the stands, before the first bend.
fn lane(line: &Line) -> f64 { let mut s = 0.0; while s < line.length() && part(line.way(s) - line.way(0.0)).abs() < 3.0 { s += 0.5 } (s - 12.0).max(0.0) }

/// On which side the gate now lies: -1 left, 1 right.
fn gate_side(c: &Crew, own: &Place) -> f64 { c.place.map_or(-1.0, |p| if own.see(p.lat, p.lon).x < 0.0 { -1.0 } else { 1.0 }) }
/// The tug's way back to the stand, as seen from the aircraft it has left.
fn back_home(c: &Crew, own: &Place) -> (Place, Line, f64) {
    let from = DVec2::new(0.0, NOSE_WHEEL); let place = c.place.unwrap_or(*own); let goal = own.see(place.lat, place.lon); let q = own.see_at(&place, c.chosen.as_ref().map_or(DVec2::new(0.0, -40.0), |w| w.line.points.iter().copied().fold(DVec2::ZERO, |a, p| if p.x.abs() < 1.0 && p.y < a.y { p } else { a })));
    let mut corners = vec![from, from + DVec2::Y * 14.0]; if q.y > 32.0 { corners.push(q) } else { corners.push(DVec2::new(gate_side(c, own) * 26.0, NOSE_WHEEL + 20.0)) } corners.push(goal); (*own, Line::new(&corners, 11.0), 0.0)
}
impl Place { /// A point of another place's surroundings, seen from this one.
    fn see_at(&self, other: &Place, p: DVec2) -> DVec2 { let (lat, lon) = other.at(p); self.see(lat, lon) } }
#[allow(clippy::too_many_arguments)]
fn tug(c: &mut Crew, dt: f64, own: &Place, land: &Land, things: &mut Things, parts: &mut Query<&mut Transform, Without<Steady>>, clock: f64) {
    let Some((root, lamp)) = c.tug else { return }; const WAIT: f64 = 3.9;
    // Waits a few metres ahead of the wheel, backs onto it, stays with it, and in the end goes back to the stand.
    let hold = |ahead: f64, turned: f64| { let wheel = own.at(DVec2::new(0.0, NOSE_WHEEL)); let h = own.heading + turned; (geo::offset(wheel.0, wheel.1, h, ahead), h) };
    let ease = |t: f32| { let t = (t / (HOOK - 2.0)).clamp(0.0, 1.0) as f64; t * t * (3.0 - 2.0 * t) };
    let (at, h, busy) = match c.stage { Stage::Idle | Stage::Clearing => { let Some(p) = c.place else { return }; if let Some((line, s)) = &mut c.coming { *s -= 2.6f64.min((0.6 * *s).sqrt() + 0.15) * dt; let r = (p.at(line.at(*s)), p.heading + line.way(*s), true); if *s <= 0.02 { c.coming = None } r } else { (p.at(DVec2::new(0.0, NOSE_WHEEL + WAIT)), p.heading, c.stage == Stage::Clearing) } } Stage::Hooking(t) => { let (p, h) = hold(WAIT * (1.0 - ease(t)), 0.0); (p, h, true) } Stage::Brake | Stage::Pushing | Stage::Halt => { let (p, h) = hold(0.0, c.turned); (p, h, true) } Stage::Unhooking(_) => { c.turned -= c.turned.clamp(-10.0 * dt, 10.0 * dt); let (p, h) = hold(0.0, c.turned); (p, h, true) }
        Stage::Gone => { let Some((from, line, s)) = &mut c.home else { return }; let left = line.length() - *s; let v = 3.6f64.min((0.8 * left).sqrt()).min(0.6 + *s * 0.35); if left > 0.05 { *s += v * dt } (from.at(line.at(*s)), from.heading + line.way(*s), left > 0.3) } };
    c.tug_at = Some((at, h)); put(root, at, h, 0.0, land, things); if let Ok(mut l) = parts.get_mut(lamp) { let on = if busy && clock % 0.9 < 0.45 { 1.0 } else { 0.35 }; if (l.scale.x - on).abs() > 0.01 { l.scale = Vec3::splat(on) } }
}

fn hire(c: &mut Crew, at: (f64, f64), heading: f64, commands: &mut Commands, meshes: &mut Assets<Mesh>, paints: &mut Assets<StandardMaterial>) {
    let wand = c.wand.get_or_insert_with(|| (meshes.add(Capsule3d::new(0.026, 0.42)), paints.add(StandardMaterial { base_color: Color::srgb(1.0, 0.30, 0.04), emissive: LinearRgba::rgb(3_200.0, 620.0, 40.0), emissive_exposure_weight: 0.0, perceptual_roughness: 0.4, ..default() }))).clone();
    let mut kids = vec![]; let root = commands.spawn((Name::new("marshaller"), Steady, MapPos::default(), Transform::default(), Visibility::Hidden)).with_children(|k| { kids.push(k.spawn((Transform::default(), Visibility::default())).id()); for _ in 0..2 { kids.push(k.spawn((Mesh3d(wand.0.clone()), MeshMaterial3d(wand.1.clone()), common::mirrored(), Transform::default())).id()) } }).id();
    c.guide = Some(Guide { root, body: kids[0], wands: [kids[1], kids[2]], at, heading, sign: Sign::Rest, phase: 0.0, shown: None, seen: false });
}
/// What to show a pilot who rolls towards a stand: `p` is where they are as seen from it, `turned` how their nose points against it, `nose` how far ahead of them the wheel is.
pub fn signal(p: DVec2, turned: f64, nose: f64) -> Sign {
    let left = -p.y; if left < 0.7 { return Sign::Stop } let wheel = p + way(turned) * nose; let aim = DVec2::new(0.0, wheel.y + (left * 0.5).clamp(6.0, 16.0)); let off = part(heading(aim - wheel) - turned);
    if off < -9.0 { Sign::Left } else if off > 9.0 { Sign::Right } else if left < 9.0 { Sign::Slow } else { Sign::Ahead }
}
#[allow(clippy::too_many_arguments)]
fn guide(c: &mut Crew, dt: f64, own: &Place, flight: &Flight, traffic: &Traffic, cleared: &Cleared, handling: &mut Handling, land: &Land, says: &mut MessageWriter<Say>, commands: &mut Commands, things: &mut Things, (meshes, paints): (&mut Assets<Mesh>, &mut Assets<StandardMaterial>)) {
    let nose = if c.a320 { NOSE_WHEEL } else { 1.5 };
    // Somebody comes in from the taxiway: the stand they were given, or the one they are heading for.
    if !handling.parked && flight.on_ground && flight.gs_kt < 28.0 && !matches!(c.stage, Stage::Pushing | Stage::Halt | Stage::Unhooking(_) | Stage::Brake | Stage::Hooking(_)) && c.goal.is_none() && c.flown {
        let given = cleared.way.last().copied(); let mut best: Option<(f64, Place)> = None;
        for a in airports().iter().filter(|a| geo::distance_bearing((a.lat, a.lon), (own.lat, own.lon)).0 < 7_000.0) { for s in a.stands.iter().chain(a.spots.iter().enumerate().filter(|(k, s)| s.1 > 15.0 && !crate::field::resting(a, *k)).map(|(_, s)| &s.0)) { let p = own.see(s.lat, s.lon); let d = p.length(); let mine = given.is_some_and(|g| geo::distance_bearing(g, (s.lat, s.lon)).0 < 12.0); if d > if mine { 130.0 } else { 70.0 } || p.y < 12.0 || !mine && (p.x.abs() > 0.55 * p.y || part(s.heading - own.heading).abs() > 80.0) || traffic.planes.iter().any(|o| { let (la, lo, _) = geo::from_map(o.pos); geo::distance_bearing((la, lo), (s.lat, s.lon)).0 < 28.0 }) { continue } let score = d - if mine { 1_000.0 } else { 0.0 }; if best.is_none_or(|b| score < b.0) { best = Some((score, Place { lat: s.lat, lon: s.lon, heading: s.heading })) } } }
        if let Some((_, p)) = best { c.goal = Some(p); /* nothing may stand where the aircraft goes */ if let Some((e, _)) = c.tug.take() { commands.entity(e).try_despawn(); } c.stage = Stage::Idle; c.halted = 0.0; let at = p.at(if c.a320 { DVec2::new(-2.0, 24.0) } else { DVec2::new(0.0, 11.0) }); if let Some(g) = &c.guide { commands.entity(g.root).try_despawn(); } hire(c, at, p.heading + 180.0, commands, meshes, paints); say(says, "Follow the wands onto your stand, captain.", "welcome") }
    }
    if let Some(goal) = c.goal { let p = goal.see(own.lat, own.lon); let turned = part(own.heading - goal.heading); if p.length() > 170.0 { c.goal = None; if let Some(g) = c.guide.take() { commands.entity(g.root).try_despawn(); } } else {
        let mut s = signal(p, turned, nose); if turned.abs() > 100.0 { s = Sign::Rest } let still = flight.gs_kt < 0.4 && p.y > -4.0 && p.x.abs() < 6.0; c.halted = if still { c.halted + dt as f32 } else { 0.0 }; if let Some(g) = &mut c.guide { g.sign = s }
        if c.halted > 2.5 && flight.parking_brake || c.halted > 9.0 { let brake = flight.parking_brake; if let Some((e, _)) = c.tug.take() { commands.entity(e).try_despawn(); } c.flown = false; settle(c, *own, true, commands, meshes, paints); c.greeted = true; handling.parked = true; if let Some(g) = &mut c.guide { g.sign = Sign::Rest } say(says, if brake { "Welcome. You are on the stand, chocks are coming. Engines off when you are ready." } else { "Welcome. Set the parking brake, captain, and shut down when you are ready." }, "welcome") } } }
    let side = gate_side(c, own); let Some(g) = &mut c.guide else { return };
    // Beside the nose while the tug works, then out to where the pilot can see the all-clear.
    if c.goal.is_none() { let walk = match c.stage { Stage::Hooking(_) | Stage::Brake | Stage::Pushing | Stage::Halt | Stage::Unhooking(_) => Some((DVec2::new(-6.6, 18.5), false)), Stage::Gone => Some((DVec2::new(side * 27.0, 22.0), true)), _ => None };
        if let Some((to, last)) = walk && !(last && g.seen) { let to = own.at(to); let (d, b) = geo::distance_bearing(g.at, to); if d > 0.35 && !(g.sign != Sign::Walk && d < 1.6 && !last) { let v = (d * 1.2).min(2.1); g.at = geo::offset(g.at.0, g.at.1, b, (v * dt).min(d)); g.heading += part(b - g.heading) * (dt * 5.0).min(1.0); g.sign = Sign::Walk } else { let b = geo::distance_bearing(g.at, own.at(DVec2::new(0.0, 12.0))).1; g.heading += part(b - g.heading) * (dt * 4.0).min(1.0); g.sign = if last { g.seen = true; Sign::Bye } else { Sign::Rest } } }
        if g.sign == Sign::Bye && geo::distance_bearing(g.at, (own.lat, own.lon)).0 > 260.0 { commands.entity(g.root).try_despawn(); c.guide = None; return } }
    let rate = match g.sign { Sign::Ahead | Sign::Left | Sign::Right => 0.75, Sign::Slow => 0.55, Sign::Bye => 0.35, Sign::Walk => 1.25, _ => 0.0 }; g.phase = (g.phase + dt as f32 * rate).fract(); put(g.root, g.at, g.heading, 0.0, land, things);
}
/// Gives the one with the wands the pose of the moment. Each movement's figures are made when they are first needed.
pub fn pose(mut crew: ResMut<Crew>, mut commands: Commands, mut places: Query<&mut Transform>, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    let c = &mut *crew; let Some(g) = &mut c.guide else { return };
    let sign = g.sign; if !c.figures.iter().any(|f| f.0 == sign) { let f = life::poses("people/airworkerearmuffs1", |t, p| posed(sign, t, p), &mut meshes, &mut paints, &mut images, 0.93); c.figures.push((sign, f)) } else if let Some(next) = SIGNS.into_iter().find(|s| !c.figures.iter().any(|f| f.0 == *s)) { let f = life::poses("people/airworkerearmuffs1", |t, p| posed(next, t, p), &mut meshes, &mut paints, &mut images, 0.93); c.figures.push((next, f)) }
    let Some((all, paint)) = c.figures.iter().find(|f| f.0 == sign).and_then(|f| f.1.as_ref()) else { return }; let k = (g.phase * PHASES as f32) as usize % PHASES; if g.shown == Some((sign, k)) { return } g.shown = Some((sign, k));
    commands.entity(g.body).try_insert((Mesh3d(all[k].clone()), MeshMaterial3d(paint.clone()), common::mirrored())); let t = k as f32 / PHASES as f32 * std::f32::consts::TAU;
    for (n, e) in g.wands.iter().enumerate() { let side = if n == 0 { -1.0 } else { 1.0 }; let hand = |down: f32| { let p = Vec3::new(side * 0.262, SHOULDER.y - down, -0.03); if sign == Sign::Walk { life::stride(t, p) } else { lift(p, arms(sign, t)[n]) } }; let (a, b) = (hand(HAND - 0.12), hand(HAND)); let d = (b - a).normalize_or(-Vec3::Y);
        if let Ok(mut p) = places.get_mut(*e) { *p = Transform::from_translation(b + d * 0.17).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)) } }
}
/// For pictures: a place in the map frame that stands still beside the aircraft.
pub fn beside(flight: &sim::Flight, right: f64, ahead: f64, up: f64) -> DVec3 { let p = Place { lat: flight.lat, lon: flight.lon, heading: flight.heading }.at(DVec2::new(right, ahead)); geo::to_map(p.0, p.1, flight.alt_ft * 0.3048 + up) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_gate_can_be_left_tail_first() {
        for icao in ["LFLL", "LFMN", "LSGG", "LEPA"] { let Some(a) = airports().iter().find(|a| a.icao == icao) else { panic!("{icao}") }; let net = Net::new(a, |_| true); let (mut n, mut ways, mut both) = (0, 0, 0);
            for (s, _) in a.spots.iter().filter(|s| s.1 > 15.0) { n += 1; let place = Place { lat: s.lat, lon: s.lon, heading: s.heading }; let all = pushes(&net, &place, &SMALL); ways += (!all.is_empty()) as usize; both += (all.len() > 1) as usize; for w in all { let (off, turned, worst) = rehearse(&w, &place, &SMALL); assert!(off < 2.0 && turned < 6.0 && worst < 3.0) } }
            println!("{icao}: {n} gates, {ways} with a taxi line to be pushed onto, {both} of them either way"); assert!(n > 0 && ways * 2 > n, "{icao}: {ways} of {n}") }
    }
    #[test] fn a_line_has_even_steps_and_keeps_its_ends() { let l = Line::new(&path(FOOD, true, &SMALL), 6.5); assert!(l.points.windows(2).all(|w| w[0].distance(w[1]) < 0.62) && l.at(l.length()).distance(DVec2::new(6.62, 14.54)) < 0.01 && part(l.way(l.length()) + 90.0).abs() < 1.0, "{:?} {}", l.at(l.length()), l.way(l.length())) }
    /// Nothing drives through the aircraft or through another vehicle at work.
    #[test] fn nobody_drives_through_the_aircraft() {
        // The fuselage, the engines and the tail as boxes: middle, half width, half length.
        let solid = [(0.0, 0.0, 2.0, 18.7), (5.75, 4.5, 1.3, 2.7), (-5.75, 4.5, 1.3, 2.7)]; for k in 0..KINDS.len() { let l = Line::new(&path(k, true, &SMALL), 6.5); let mut s = 0.0; while s < l.length() - 4.0 { let p = l.at(s); assert!(solid.iter().all(|b| (p.x - b.0).abs() > b.2 + 1.3 || (p.y - b.1).abs() > b.3 + 1.3), "{k} at {p}"); s += 0.5 } }
    }
    /// The same around the big ones: middle, half width and half length of the hull and of the engines on one side.
    #[test] fn nobody_drives_through_a_big_one() {
        for (id, wide, engines) in [("b789", 2.9, vec![(9.9, -7.0)]), ("b78x", 2.9, vec![(9.9, -9.6)]), ("a359", 3.0, vec![(10.5, -8.3)]), ("a388", 3.6, vec![(14.9, -0.9), (25.7, -5.4)])] {
            let b = Body::of(id); assert!(b.half > 25.0 && b.main() < -5.0, "{id} {b:?}"); let mid = (18.8 - b.tail) / 2.0; let mut solid = vec![(0.0, mid, wide, (18.8 + b.tail) / 2.0)]; for (x, y) in engines { for s in [-1.0, 1.0] { solid.push((x * s, y, 1.8, 3.4)) } }
            for k in 0..KINDS.len() { let l = Line::new(&path(k, true, &b), 6.5); let mut s = 0.0; while s < l.length() - 4.0 { let p = l.at(s); assert!(solid.iter().all(|b| (p.x - b.0).abs() > b.2 + 1.3 || (p.y - b.1).abs() > b.3 + 1.3), "{id}: {k} at {p}"); s += 0.5 } }
        }
    }
    /// Wide ones need room to turn, but at the large airports most gates have it.
    #[test] fn big_ones_are_pushed_back_too() {
        for (icao, id) in [("EHAM", "b789"), ("LFPG", "a359"), ("EGLL", "a388")] { let a = airports().iter().find(|a| a.icao == icao).unwrap(); let net = Net::new(a, |_| true); let b = Body::of(id); let (mut n, mut ways) = (0, 0);
            for (s, _) in a.spots.iter().filter(|s| s.1 > 15.0).step_by(4) { n += 1; let place = Place { lat: s.lat, lon: s.lon, heading: s.heading }; let all = pushes(&net, &place, &b); ways += (!all.is_empty()) as usize; for w in all { let (off, turned, worst) = rehearse(&w, &place, &b); assert!(off < 2.5 && turned < 7.0 && worst < 4.0, "{id}: {off} {turned} {worst}") } }
            println!("{id} at {icao}: {ways} of {n} gates"); assert!(ways * 3 > n, "{ways} of {n}") }
    }
    #[test] fn the_wands_show_the_way_in() {
        assert_eq!(signal(DVec2::new(0.0, -40.0), 0.0, 13.8), Sign::Ahead); assert_eq!(signal(DVec2::new(8.0, -40.0), 0.0, 13.8), Sign::Left); assert_eq!(signal(DVec2::new(-8.0, -40.0), 0.0, 13.8), Sign::Right); assert_eq!(signal(DVec2::new(0.0, -5.0), 0.0, 13.8), Sign::Slow); assert_eq!(signal(DVec2::new(0.0, -0.4), 0.0, 13.8), Sign::Stop); assert_eq!(signal(DVec2::new(30.0, -30.0), -90.0, 13.8), Sign::Right);
    }
    /// Everybody asked for at once is there at the same time for a while, nobody inside another, and all are gone in the end.
    #[test] fn the_trucks_come_one_after_another() {
        let place = Place { lat: 45.7, lon: 5.1, heading: 0.0 }; let mut all: Vec<Truck> = [FUEL, FOOD, BELT, BAGS, STAIRS].into_iter().map(|kind| { let c = path(kind, true, &SMALL); let (y, x) = (c[0].y, c[1].x); Truck { kind, root: Entity::PLACEHOLDER, parts: vec![], lamp: Entity::PLACEHOLDER, line: Line::new(&c, 6.5), away: Line::new(&[DVec2::new(x + 12.0, y), DVec2::new(-110.0, y)], 6.5), s: 0.0, v: 0.0, doing: Doing::Coming, up: 0.0, place, held: false } }).collect();
        let (mut first, mut most, mut t, mut came) = (None, 0, 0.0, vec![0.0; 5]); while t < 400.0 { roll(&mut all, 0.05, &|_, _, _, _, _| false); t += 0.05; for k in &all { if matches!(k.doing, Doing::There(_)) && came[k.kind] == 0.0 { came[k.kind] = t } } let there = all.iter().filter(|k| matches!(k.doing, Doing::There(_))).count(); most = most.max(there); if there == 5 && first.is_none() { first = Some(t) }
            for i in 0..5 { for j in 0..i { if all[i].held || all[j].held || all[i].doing == Doing::Going || all[j].doing == Doing::Going || all[i].doing == Doing::Backing || all[j].doing == Doing::Backing { continue } let d = all[i].stands().0.distance(all[j].stands().0); assert!(d > 4.5, "{} and {} are {d:.1} m apart at {t:.0} s, {:?} {:?}", all[i].kind, all[j].kind, all[i].stands().0, all[j].stands().0) } } }
        println!("arrived after {came:.0?} s, all there from {first:.0?}"); assert_eq!(most, 5);
    }
    #[test] fn arms_stay_on() { for sign in SIGNS { for k in 0..PHASES { let t = k as f32 * 0.628; for x in [-1.0, 1.0] { let s = posed(sign, t, Vec3::new(x * 0.19, 1.54, 0.0)); assert!(s.distance(Vec3::new(x * 0.19, 1.54, 0.0)) < 0.12, "{sign:?} {s}"); let h = posed(sign, t, Vec3::new(x * 0.26, 0.85, 0.0)); assert!(h.distance(Vec3::new(x * 0.205, 1.5, 0.0)) < 0.80, "{sign:?} {h}") } } } let up = posed(Sign::Stop, 0.0, Vec3::new(0.26, 0.85, 0.0)); assert!(up.y > 1.85, "{up}"); for k in KINDS.iter().flat_map(|k| k.pieces).map(|p| p.0).chain(["crew/tug", "people/airworkerearmuffs1"]) { assert!(sim::root().join(format!("assets/scenery/{k}.bin")).exists(), "{k}") } }
}
