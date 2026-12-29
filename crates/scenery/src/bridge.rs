//! Boarding bridges: they stand where they do in reality, reach for the door of an airliner that has arrived, and draw back before it leaves.
use crate::{field::resting, parked::Parked, traffic::Busy};
use bevy::{math::DVec2, prelude::*};
use common::{Flight, Land, MapPos, Paused, Stage, geo, world::airports};
use std::f32::consts::FRAC_PI_2;

/// The model's measures, metres along it: the round house where it turns, the hinge, the middle of the cab, and how far the front of the cab reaches from there.
const HOUSE: f32 = 2.04; const HINGE: Vec3 = Vec3::new(3.548, 3.945, 0.0); const CAB: f32 = 14.335; const FRONT: f64 = 2.55; const LONGER: f32 = 16.0;
/// The front left door of an A320: ahead of the middle, out from it and up from the ground.
const DOOR: [f64; 3] = [12.9, 1.98, 3.42];
/// Seconds from standing aside to touching the aircraft.
const REACHING: f32 = 38.0;
const PARTS: [&str; 8] = ["house", "neck", "tunnel2", "tunnel3", "tunnel4", "joint", "legs", "cab"];
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Pose { /// How the tunnel is turned against the house, how it climbs, how much longer it is than at its shortest, and how the cab is turned against the tunnel.
    pub turn: f32, pub climb: f32, pub longer: f32, pub cab: f32, /// Some bridges are longer than the model reaches: their tunnels are drawn out by this.
    pub stretch: f32 }
impl Pose {
    /// Reaches from the round house (at 0, 0; `base` is the way its fixed part points) to a cab there that faces `facing`; `up`: how much higher the floor is wanted there. Headings in degrees.
    pub fn to(cab: DVec2, base: f64, facing: f64, up: f64) -> Self {
        let way = cab.x.atan2(cab.y).to_degrees(); let long = cab.length(); let part = |a: f64| ((a + 540.0).rem_euclid(360.0) - 180.0).to_radians() as f32;
        Self { turn: part(way - base), climb: (up / long.max(12.0)).atan() as f32, longer: (long as f32 - (CAB - HOUSE)).clamp(0.0, LONGER), cab: part(facing - way), stretch: ((long as f32 - HINGE.x + HOUSE) / (CAB + LONGER - HINGE.x)).max(1.0) }
    }
    /// The same for a bridge hung this much higher than the model's own round house: the wheels stay on the ground.
    pub fn hung(&self, part: usize, lift: f32) -> Transform { let mut t = self.place(part); if PARTS[part] == "legs" { t.translation.y -= lift } t }
    /// Where each part stands, in the model's own measures.
    pub fn place(&self, part: usize) -> Transform {
        let about = |p: Vec3, r: Quat| Transform::from_translation(p - r * p).with_rotation(r); let turn = about(Vec3::X * HOUSE, Quat::from_rotation_y(-self.turn)); let climb = about(HINGE, Quat::from_rotation_z(self.climb)); let out = |by: f32| Transform::from_xyz(self.longer * by, 0.0, 0.0);
        let s = self.stretch; let drawn = Transform::from_xyz(HINGE.x * (1.0 - s), 0.0, 0.0).with_scale(Vec3::new(s, 1.0, 1.0)); let end = Transform::from_xyz(self.longer + (s - 1.0) * (CAB + self.longer - HINGE.x), 0.0, 0.0);
        match PARTS[part] { "house" => Transform::IDENTITY, "neck" => turn, "tunnel2" => turn * climb * drawn, "tunnel3" => turn * climb * drawn * out(0.5), "tunnel4" => turn * climb * drawn * out(1.0), "joint" => turn * climb * end, "legs" => turn * end, _ => turn * climb * end * about(Vec3::X * CAB, Quat::from_rotation_y(-self.cab)) }
    }
}
/// How high the floor of the model's round house is.
const FLOOR: f64 = 3.92; /// From the round house to the middle of the cab at the least.
const SHORTEST: f64 = 12.4;
struct Bridge { root: Entity, /// How far it is hung above where the model stands by itself.
    lift: f64, parts: Vec<Entity>, base: f64, /// The spot it serves, where its cab is wanted there, and where it waits; east and north of the house.
    spot: Option<usize>, /// The door is that of an aircraft standing here.
    at: Option<(f64, f64)>, docked: DVec2, aside: DVec2, facing: f64, up: f64, /// The long airliner that rests here for good, if one does.
    rests: Option<&'static common::liner::Frame>, /// How much further back, out and up the door is that it last reached for.
    door: [f64; 3], now: f32, drawn: Option<Pose> }
#[derive(Resource, Default)] pub struct Bridges { field: Option<usize>, all: Vec<Bridge>, /// What the player's crew was told: to leave the bridge away from the aircraft.
    pub away: bool, /// How far the bridge at the player's own place has come, 0 to 1, and nothing where none can.
    pub own: Option<f32> }

/// Which of an airport's bridges have a place to serve: where two stand beside one, the nearer.
fn serving(a: &common::world::Airport) -> Vec<Option<(Option<usize>, DVec2, DVec2, f64, (f64, f64))>> {
    let mut all: Vec<_> = (0..a.bridges.len()).map(|k| serve(a, k)).collect(); let miss = |k: usize, s: &(Option<usize>, DVec2, DVec2, f64, (f64, f64))| { let h = &a.bridges[k].0; let (d, b) = geo::distance_bearing((h.lat, h.lon), a.bridges[k].1); let b = b.to_radians(); s.1.distance(DVec2::new(b.sin(), b.cos()) * d) };
    for i in 0..all.len() { if all[i].as_ref().is_some_and(|s| (0..all.len()).any(|j| j != i && all[j].as_ref().is_some_and(|o| o.4 == s.4 && (miss(j, o), j) < (miss(i, s), i)))) { all[i] = None } } all
}
/// Chooses for each bridge the aircraft's place whose door is nearest to where the map has its end.
fn serve(a: &common::world::Airport, k: usize) -> Option<(Option<usize>, DVec2, DVec2, f64, (f64, f64))> {
    let (house, end) = (&a.bridges[k].0, a.bridges[k].1); let local = |lat: f64, lon: f64| { let (d, b) = geo::distance_bearing((house.lat, house.lon), (lat, lon)); let b = b.to_radians(); DVec2::new(b.sin(), b.cos()) * d }; let end = local(end.0, end.1);
    a.spots.iter().enumerate().filter(|(_, s)| s.1 > 15.0).map(|(i, s)| (Some(i), &s.0)).chain(a.stands.iter().map(|s| (None, s))).filter_map(|(i, s)| {
        let h = s.heading.to_radians(); let (f, r) = (DVec2::new(h.sin(), h.cos()), DVec2::new(h.cos(), -h.sin())); let cab = local(s.lat, s.lon) + f * DOOR[0] - r * (DOOR[1] + FRONT); let aside = cab + f * 7.0 - r * 8.0;
        // It cannot draw in further than its shortest: then it swings away from the aircraft instead.
        let aside = if aside.length() < SHORTEST { let turned = |d: f64| { let (s, c) = d.to_radians().sin_cos(); let u = cab.normalize_or(f); DVec2::new(u.x * c + u.y * s, u.y * c - u.x * s) * SHORTEST }; if turned(35.0).dot(r) < turned(-35.0).dot(r) { turned(35.0) } else { turned(-35.0) } } else { aside };
        ((11.5..38.0).contains(&cab.length()) && cab.distance(end) < if a.floors[k].is_some() { 21.0 } else { 16.0 }).then_some((cab.distance(end), i, cab, aside, s.heading + 90.0, (s.lat, s.lon)))
    }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, i, c, d, h, at)| (i, c, d, h, at))
}
/// Whether a bridge from this house to a cab there would run through an aircraft on one of the airliners' places: its body, or its wings.
fn crosses(a: &common::world::Airport, k: usize, cab: DVec2) -> bool {
    let house = &a.bridges[k].0; let way = cab.normalize_or(DVec2::Y); let long = cab.length() + 2.0;
    a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&a.stands).any(|s| { let (d, b) = geo::distance_bearing((house.lat, house.lon), (s.lat, s.lon)); if d > 70.0 { return false } let b = b.to_radians(); let at = DVec2::new(b.sin(), b.cos()) * d; let h = s.heading.to_radians(); let (f, r) = (DVec2::new(h.sin(), h.cos()), DVec2::new(h.cos(), -h.sin()));
        (3..=long as i32).any(|m| { let q = way * m as f64 - at; let (ahead, right) = (q.dot(f), q.dot(r).abs()); (-23.0..19.0).contains(&ahead) && right < 4.5 || (-9.0..6.0).contains(&ahead) && right < 19.5 }) })
}
/// Where a bridge that serves nobody waits: as on the map, or drawn in and turned the least that keeps it clear of everybody.
fn idle(a: &common::world::Airport, k: usize) -> DVec2 {
    let house = &a.bridges[k].0; let (d, w) = geo::distance_bearing((house.lat, house.lon), a.bridges[k].1); let to = |deg: f64, long: f64| { let w = deg.to_radians(); DVec2::new(w.sin(), w.cos()) * long }; let mapped = to(w, d.max(SHORTEST)); if !crosses(a, k, mapped) { return mapped }
    (0..=18).flat_map(|n| [1.0, -1.0].map(|s| to(w + s * n as f64 * 10.0, SHORTEST))).find(|c| !crosses(a, k, *c)).unwrap_or(mapped)
}
#[allow(clippy::too_many_arguments)]
pub fn reach(time: Res<Time>, paused: Res<Paused>, stage: Res<State<Stage>>, flight: Res<Flight>, land: Option<Res<Land>>, busy: Res<Busy>, mut b: ResMut<Bridges>, mut commands: Commands, mut places: Query<&mut Transform>, setup: Res<common::Setup>) {
    let Some(land) = land else { return }; let near = if *stage.get() == Stage::Flying { (0..airports().len()).find(|&k| !airports()[k].bridges.is_empty() && geo::distance_bearing((flight.lat, flight.lon), (airports()[k].lat, airports()[k].lon)).0 < 12_000.0) } else { None };
    if b.field != near {
        for b in b.all.drain(..) { commands.entity(b.root).despawn(); } b.field = near; let Some(k) = near else { return }; let a = &airports()[k]; let mut serving = serving(a); let rooms = crate::taxi::rooms(a);
        for k in 0..a.bridges.len() { let hung = a.floors[k]; let lift = hung.map_or(0.0, |f| f - FLOOR);
            let house = &a.bridges[k].0; let ground = land.ground(house.lat, house.lon).height; let base = house.heading; let (spot, place, docked, aside, facing, up) = match serving[k].take() { Some((s, c, d, f, at)) => (s, Some(at), c, d, f, land.ground(at.0, at.1).height + DOOR[2] - ground - FLOOR - lift), None => { let c = idle(a, k); (None, None, c, c, c.x.atan2(c.y).to_degrees(), -lift - if hung.is_some() { 0.6 } else { 0.0 }) } };
            let turn = geo::level(house.lat, house.lon).as_quat() * Quat::from_rotation_y(FRAC_PI_2 - base.to_radians() as f32); let at = geo::to_map(house.lat, house.lon, ground + lift) - (turn * Vec3::X * HOUSE).as_dvec3();
            let mut parts = vec![]; let root = commands.spawn((Name::new("boarding bridge"), MapPos(at), Transform::from_rotation(turn), Visibility::default())).with_children(|c| for p in PARTS { let own = hung.is_none() || !matches!(p, "house"); parts.push(c.spawn((Parked(format!("bridge/{p}")), Transform::default(), if own { Visibility::Inherited } else { Visibility::Hidden })).id()) }).id();
            let now = if spot.is_some_and(|s| resting(a, s) || busy.boarding(s)) { 1.0 } else { 0.0 }; b.all.push(Bridge { root, lift, parts, base, spot, at: place, docked, aside, facing, up, rests: spot.and_then(|s| crate::field::long(a, s, rooms[s])).map(|l| l.frame), door: [0.0; 3], now, drawn: None });
        }
        return
    }
    let away = b.away; let mut mine = None; let Some(k) = b.field else { b.own = None; return }; let dt = if paused.0 { 0.0 } else { time.delta_secs().min(0.1) };
    let here = { let ahead = common::liner::mark(&setup.aircraft); if ahead == 0.0 { (flight.lat, flight.lon) } else { geo::offset(flight.lat, flight.lon, flight.heading, ahead) } }; let ours = common::liner::flown(&setup.aircraft).map(|f| f.0);
    let calm = flight.on_ground && flight.gs_kt < 0.5 && flight.engines.iter().all(|e| !e.running && e.n1 < 12.0);
    for b in &mut b.all {
        let own = b.at.map(|p| geo::distance_bearing(here, p).0); let wanted = match own { /* The player's own aircraft, once its engines are off. */ Some(d) if d < 30.0 && ours.is_some() => d < 3.5 && calm && !away, _ => b.spot.is_some_and(|s| resting(&airports()[k], s) || busy.boarding(s)) }; b.now = (b.now + dt / REACHING * if wanted { 1.0 } else { -1.0 }).clamp(0.0, 1.0); if own.is_some_and(|d| d < 3.5) { mine = Some(b.now) }
        let t = b.now as f64; let t = t * t * (3.0 - 2.0 * t); if let Some(f) = ours.filter(|_| own.is_some_and(|d| d < 3.5)).or(b.rests).or_else(|| b.spot.and_then(|s| busy.visitor(s))) { b.door = f.door } else if t == 0.0 { b.door = [0.0; 3] }
        // The aircraft points a quarter turn to the left of where the cab looks.
        let r = b.facing.to_radians(); let (right, back) = (DVec2::new(r.sin(), r.cos()), DVec2::new(r.cos(), -r.sin())); let docked = b.docked + back * b.door[0] - right * b.door[1]; let cab = b.aside.lerp(docked, t); let pose = Pose::to(cab, b.base, b.facing, b.up + b.door[2] * t); if b.drawn == Some(pose) { continue }
        let mut all = true; for (n, e) in b.parts.iter().enumerate() { if let Ok(mut p) = places.get_mut(*e) { *p = pose.hung(n, b.lift as f32) } else { all = false } } if all { b.drawn = Some(pose) }
    }
    b.own = mine;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn bridges_reach_the_doors_they_serve() {
        let a = airports().iter().find(|a| a.icao == "LFLL").unwrap(); assert_eq!(a.bridges.len(), 8); let mut served = vec![];
        for k in 0..8 { let Some((spot, cab, aside, facing, at)) = serve(a, k) else { println!("bridge {k} serves nobody"); continue }; let base = a.bridges[k].0.heading; let p = Pose::to(cab, base, facing, 0.0);
            println!("bridge {k}: spot {spot:?} at {:.5},{:.5}, {:.1} m, turned {:.0}, cab {:.0}, longer {:.1}, drawn out {:.2}, aside {:.1} m, resting {:?}", at.0, at.1, cab.length(), p.turn.to_degrees(), p.cab.to_degrees(), p.longer, p.stretch, aside.length(), spot.map(|s| resting(a, s)));
            // The front of the cab, brought back to east and north, is at the door.
            let front = p.place(7) * Vec3::new(CAB + FRONT as f32, 0.0, 0.0) - Vec3::X * HOUSE; let b = (base as f32).to_radians(); let got = DVec2::new((front.x * b.sin() + front.z * b.cos()) as f64, (front.x * b.cos() - front.z * b.sin()) as f64); let f = facing.to_radians();
            assert!(got.distance(cab + DVec2::new(f.sin(), f.cos()) * FRONT) < 0.1, "{got} {cab}"); assert!(!served.contains(&at)); served.push(at) }
        assert!(served.len() >= 5);
    }
    #[test] fn schiphol_and_geneva_have_bridges_that_serve() {
        let mut few = false; for (icao, least) in [("EHAM", 30), ("LSGG", 10), ("LFPG", 5), ("LFMN", 5), ("LEPA", 8)] { let a = airports().iter().find(|a| a.icao == icao).unwrap(); let s = serving(a); let n = s.iter().flatten().count(); println!("{icao}: {} bridges, {n} serve", s.len());
            for (k, s) in s.iter().enumerate() { let Some((_, cab, aside, facing, _)) = s else { continue }; let up = DOOR[2] - a.floors[k].unwrap_or(FLOOR); let p = Pose::to(*cab, a.bridges[k].0.heading, *facing, up); if icao == "EHAM" { println!("  {k}: {:.1} m, {:.1} aside, climbs {:.1}, cab {:.0}", cab.length(), aside.length(), p.climb.to_degrees(), p.cab.to_degrees()) } assert!(p.climb.abs() < 0.2) } few |= n < least;
            let idlers: Vec<usize> = (0..s.len()).filter(|&k| s[k].is_none()).collect(); let (d, stuck) = (idlers.iter().filter(|&&k| idle(a, k).length() <= SHORTEST + 0.01).count(), idlers.iter().filter(|&&k| crosses(a, k, idle(a, k))).count()); let through = s.iter().enumerate().filter(|(k, s)| s.as_ref().is_some_and(|s| crosses(a, *k, s.2))).count(); println!("  {} wait, {d} of them drawn in, {stuck} still in somebody's way; {through} wait too close when they serve", idlers.len()) } assert!(!few);
    }
}
