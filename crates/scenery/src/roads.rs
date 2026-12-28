//! Cars, lorries, coaches and trains on the real roads and rails of the map, cars that stand in car parks, and the bridges all of them need.
use crate::{Step, around, away, done, field::{self, Lamp}, got, look::Paints, parked::Parked, shape::Sheet};
use bevy::{math::{DQuat, DVec2, DVec3}, platform::collections::HashMap, prelude::*, tasks::AsyncComputeTaskPool};
use common::{Eye, Land, MapPos, Paused, Quality, Settings, Stage, Sun, geo::{self, Tile}, world::{Carries, Job, Streets, World, inside}};
use std::collections::VecDeque;

/// Roads are known this far around the camera, and cars are about this far; those who appear while flying do so no nearer than `FRESH`.
pub(crate) const REACH: f64 = 4_200.0; const CARS: f64 = 3_000.0; const FRESH: f64 = 900.0; pub(crate) const ZOOM: u8 = 14;
/// Higher than this above the ground nobody makes out a car.
const HIGH: f64 = 2_800.0;
/// Models with their length in metres.
type Model = (&'static str, f32);
/// Mostly silver, white, grey and black, as on any road.
const SMALL: [Model; 16] = [("hatchback_black", 4.3), ("hatchback_silver", 4.3), ("hatchback_silver", 4.3), ("hatchback_red", 4.3), ("hondacrvsilver", 4.6), ("vwgolfsilver", 4.2), ("tcamryblack", 4.8), ("tcamryblue", 4.8), ("tcamryred", 4.8), ("tcamrysilver", 4.8), ("hondacrvblack", 4.6), ("hondacrvred", 4.6), ("hondacrvsilver", 4.6), ("bmw3silver", 4.5), ("volvoxc90s1", 4.8), ("VWPassat_S1", 4.8)];
const VANS: [Model; 7] = [("vantransitwhite1", 4.7), ("vanwhite1", 4.7), ("van_red", 5.4), ("van_silver", 5.4), ("van_blue_dirty", 5.4), ("minibusblue1", 4.6), ("minibuswhite1", 4.7)];
const HEAVY: [Model; 6] = [("BlueContainerTruck", 8.2), ("DPostTruck", 10.9), ("Norberttruck", 16.4), ("Norberttruck", 16.4), ("tourbus1", 11.8), ("motorhome", 7.8)];

/// Throws dice; the same start gives the same row.
pub struct Dice(pub u64);
impl Default for Dice { fn default() -> Self { Self(0x9E37_79B9_7F4A_7C15) } }
impl Dice {
    pub fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
    pub fn of<T: Copy>(&mut self, all: &[T]) -> T { all[((self.f() * all.len() as f32) as usize).min(all.len() - 1)] }
}

/// Where ways meet: a place to a tenth of a metre.
type Joint = (i64, i64);
fn joint(p: &(f64, f64, f32)) -> Joint { ((p.0 * 1e6).round() as i64, (p.1 * 1e6).round() as i64) }
/// One way with everything needed to drive along it.
pub struct Path { at: Vec<DVec3>, sum: Vec<f32>, /// How fast each corner can be taken.
    fast: Vec<f32>, up: DVec3, ends: [Joint; 2], pub carries: Carries, width: f32, lanes: u8, one_way: i8, level: i8 }
impl Path {
    fn long(&self) -> f32 { *self.sum.last().unwrap() }
    /// The place this far along and the way it points there.
    fn point(&self, s: f32) -> (DVec3, DVec3) {
        let k = self.sum.partition_point(|&v| v <= s).clamp(1, self.at.len() - 1); let (a, b) = (self.at[k - 1], self.at[k]); let part = (self.sum[k] - self.sum[k - 1]).max(1e-3);
        (a.lerp(b, ((s - self.sum[k - 1]) / part) as f64), (b - a).normalize_or(DVec3::X))
    }
    fn open(&self, along: bool) -> bool { self.one_way == 0 || (self.one_way > 0) == along }
    fn busy(&self) -> f32 { if self.level < 0 { return 0.0 } match self.carries { Carries::Motorway => 0.022, Carries::Main => 0.0085, Carries::Local => 0.0022, _ => 0.0 } }
}
/// The roads of one tile.
pub struct Net { paths: Vec<Path>, /// Running total of how many cars belong on them.
    busy: Vec<f32>, /// Metres of railway.
    rails: f32, /// Street lamps of towns.
    glow: Sheet, lots: Vec<(f64, f64, f32, Model)>, centre: DVec3, decks: Sheet }

#[cfg(test)] impl Net { pub(crate) fn size(&self) -> usize { self.glow.tri.len() + self.decks.tri.len() + self.lots.len() } }
pub(crate) fn build(t: Tile, s: &Streets, world: &World) -> Net {
    let (lat, lon) = t.lat_lon(0.5, 0.5); let centre = geo::to_map(lat, lon, world.rough(lat, lon).unwrap_or(300.0)); let up = geo::up_at(centre); let mut decks = Sheet::default();
    let paths: Vec<Path> = s.ways.iter().filter(|w| w.line.len() > 1).map(|w| {
        let at: Vec<DVec3> = w.line.iter().map(|p| geo::to_map(p.0, p.1, if p.2 > 0.0 { p.2 as f64 } else { world.rough(p.0, p.1).unwrap_or(0.0) })).collect();
        let mut sum = vec![0.0f32]; for p in at.windows(2) { sum.push(sum[sum.len() - 1] + p[0].distance(p[1]).max(0.01) as f32) }
        let top = (w.kmh / 3.6).max(4.0); let fast = (0..at.len()).map(|i| { if i == 0 || i + 1 == at.len() { return top } let (a, b) = (at[i] - at[i - 1], at[i + 1] - at[i]); let bend = a.angle_between(b) as f32; let r = (a.length() + b.length()) as f32 / 2.0 / bend.max(1e-3); (2.4 * r).sqrt().clamp(3.0, top) }).collect();
        if w.level > 0 { deck(&mut decks, &at, centre, up, w.width_m, matches!(w.carries, Carries::Train | Carries::FastTrain), |p| { let (la, lo, h) = geo::from_map(p); world.rough(la, lo).map(|g| h - g) }) }
        Path { at, sum, fast, up, ends: [joint(&w.line[0]), joint(w.line.last().unwrap())], carries: w.carries, width: w.width_m, lanes: w.lanes, one_way: w.one_way, level: w.level }
    }).collect();
    let mut glow = Sheet::default(); let mut n = 0u32;
    for (w, p) in s.ways.iter().zip(&paths) {
        if p.level < 0 || !(w.town && matches!(w.carries, Carries::Main | Carries::Local)) { continue } let every = if w.carries == Carries::Main { 30.0 } else { 38.0 }; let mut x = every * 0.5;
        while x < p.long() { let (at, dir) = p.point(x); n += 1; let side = dir.cross(p.up).normalize_or(DVec3::X) * (p.width as f64 / 2.0 + 0.8) * if n % 2 == 0 { 1.0 } else { -1.0 }; let old = n.wrapping_mul(2_654_435_769) >> 30 != 0; let warm = if old { Vec3::new(1.0, 0.60, 0.22) } else { Vec3::new(1.0, 0.84, 0.62) }; field::lamp(&mut glow, (at + side + p.up * 6.5 - centre).as_vec3(), p.up.as_vec3(), Lamp::Street, 950.0, warm, 0.0); x += every }
    }
    let mut total = 0.0; let busy = paths.iter().map(|p| { total += p.busy() * p.long(); total }).collect(); let rails = paths.iter().filter(|p| matches!(p.carries, Carries::Train | Carries::FastTrain) && p.level >= 0).map(Path::long).sum();
    // Car parks overlap on the map, cars do not.
    let mut taken: HashMap<(i64, i64), Vec<(f64, f64)>> = HashMap::new(); let lots = s.lots.iter().flat_map(|l| lot(l)).filter(|l| { let q = (l.0 * 111_200.0, l.1 * 78_000.0); let k = ((q.0 / 5.0).floor() as i64, (q.1 / 5.0).floor() as i64); let free = (-1..=1).all(|a| (-1..=1).all(|b| taken.get(&(k.0 + a, k.1 + b)).is_none_or(|v| v.iter().all(|o| (o.0 - q.0).hypot(o.1 - q.1) > 2.45)))); if free { taken.entry(k).or_default().push(q) } free }).collect();
    Net { rails, glow, lots, paths, busy, centre, decks }
}
/// The road of a bridge with its walls, and pillars where it stands high.
fn deck(s: &mut Sheet, at: &[DVec3], centre: DVec3, up: DVec3, width: f32, rail: bool, above: impl Fn(DVec3) -> Option<f64>) {
    let up = up.as_vec3(); let road = if rail { Vec4::new(0.16, 0.14, 0.125, 1.0) } else { Vec4::new(0.085, 0.087, 0.092, 1.0) }; let stone = Vec4::new(0.36, 0.35, 0.33, 1.0); let mut last = 1e9;
    for p in at.windows(2) {
        let (a, b) = ((p[0] - centre).as_vec3(), (p[1] - centre).as_vec3()); let long = a.distance(b); if long < 0.05 { continue } let along = (b - a) / long; let side = along.cross(up).normalize_or(Vec3::X); let top = side.cross(along).normalize_or(Vec3::Y); let mid = (a + b) / 2.0; let half = along * (long / 2.0 + 0.25); let w = width / 2.0 + 0.9;
        s.block(mid - top * 0.10, side * w, top * 0.10, -half, road); s.block(mid - top * 0.75, side * (w + 0.15), top * 0.55, -half, stone);
        for e in [-1.0, 1.0] { s.block(mid + side * e * (w + 0.05) + top * 0.35, side * 0.14, top * 0.55, -half, stone * Vec4::new(1.15, 1.15, 1.15, 1.0)) }
        let mut x = 0.0; while x < long { let q = p[0].lerp(p[1], (x / long) as f64); if last > 26.0 && let Some(h) = above(q) && h > 4.0 { last = 0.0; let h = h as f32 + 1.0; s.block((q - centre).as_vec3() - up * (h / 2.0 + 1.2), side * (w * 0.55), up * (h / 2.0), -along * 0.55, stone * Vec4::new(0.9, 0.9, 0.9, 1.0)) } x += 4.0; last += 4.0 }
    }
}
/// Rows of cars in a car park, along its longest side. Not every place is taken.
fn lot(ring: &[(f64, f64)]) -> Vec<(f64, f64, f32, Model)> {
    let o = ring[0]; let k = DVec2::new(111_320.0 * o.0.to_radians().cos(), 111_200.0); let flat: Vec<DVec2> = ring.iter().map(|p| DVec2::new(p.1 - o.1, p.0 - o.0) * k).collect(); let n = flat.len();
    let Some(along) = (0..n).map(|i| flat[(i + 1) % n] - flat[i]).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).and_then(|a| a.try_normalize()) else { return vec![] }; let across = along.perp(); let pairs: Vec<(f64, f64)> = flat.iter().map(|p| (p.x, p.y)).collect();
    let span = |d: DVec2| flat.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.dot(d)), b.max(p.dot(d)))); let ((x0, x1), (y0, y1)) = (span(along), span(across)); let mut dice = Dice((o.0 * 1e7) as u64 ^ ((o.1 * 1e7) as u64) << 21 | 1); let full = 0.35 + 0.5 * dice.f(); let mut out = vec![];
    if x1 - x0 > 700.0 || y1 - y0 > 700.0 { return out }
    // Two rows nose to nose, then the lane.
    let mut row = 0; let mut y = y0 + 3.2; while y < y1 - 2.4 {
        let mut x = x0 + 1.8; while x < x1 - 1.5 {
            if dice.f() < full { let p = along * x + across * y; if [(1.1, 2.4), (-1.1, 2.4), (1.1, -2.4), (-1.1, -2.4)].iter().all(|&(a, b)| { let q = p + along * a + across * b; inside(&pairs, q.x, q.y) }) {
                let way = if (row % 2 == 0) == (dice.f() < 0.85) { across } else { -across }; let m = if dice.f() < 0.12 { dice.of(&VANS) } else { dice.of(&SMALL) }; out.push((o.0 + p.y / k.y, o.1 + p.x / k.x, way.x.atan2(way.y).to_degrees() as f32, m)) } }
            x += 2.6;
        }
        y += if row % 2 == 0 { 5.1 } else { 11.2 }; row += 1;
    }
    out
}

struct Car { body: Entity, lamps: Entity, tile: Tile, path: usize, along: bool, s: f32, v: f32, /// How much of the limit this driver uses.
    temper: f32, lane: f32, long: f32, next: Option<(Tile, usize, bool)>, /// How fast the bend into the next road can be taken.
    bend: f32, /// Left over from the last change of roads, so that nobody jumps.
    slip: DVec3, front: DVec3, rear: DVec3, high: Option<f64> }
struct Train { bodies: Vec<(Entity, f32, f32)>, tile: Tile, path: usize, along: bool, s: f32, v: f32, trail: VecDeque<DVec3>, long: f32 }
type Asked = Step<Job<Streets>, Net>;
#[derive(Resource, Default)] pub struct Roads { asked: HashMap<Tile, Asked>, nets: HashMap<Tile, Net>, joints: HashMap<Joint, Vec<(Tile, usize, bool)>>, cars: Vec<Car>, trains: Vec<Train>, stood: HashMap<(Tile, u32), Entity>, stood_at: DVec3, dice: Dice, wait: f32, lamps: HashMap<u32, Handle<Mesh>>, /// Everything has been filled once.
    begun: bool }
impl Roads { pub fn count(&self) -> (usize, usize, usize) { (self.cars.len(), self.trains.len(), self.stood.len()) } }

/// The next road from a junction: rather straight on, rather a large one, never back.
fn choose(nets: &HashMap<Tile, Net>, joints: &HashMap<Joint, Vec<(Tile, usize, bool)>>, from: (Tile, usize, bool), dice: &mut Dice) -> Option<((Tile, usize, bool), f32)> {
    let p = &nets.get(&from.0)?.paths[from.1]; let end = p.ends[from.2 as usize]; let dir = if from.2 { p.point(p.long()).1 } else { -p.point(0.0).1 }; let rail = matches!(p.carries, Carries::Train | Carries::FastTrain);
    let mut all = vec![]; for &(t, k, along) in joints.get(&end)? {
        if (t, k) == (from.0, from.1) { continue } let Some(q) = nets.get(&t).map(|n| &n.paths[k]) else { continue }; if !q.open(along) || rail != matches!(q.carries, Carries::Train | Carries::FastTrain) { continue }
        let to = if along { q.point(0.0).1 } else { -q.point(q.long()).1 }; let angle = dir.angle_between(to) as f32; if rail && angle > 0.5 || angle > 2.6 { continue }
        let size = match q.carries { Carries::Motorway => 4.0, Carries::Main => 3.0, _ => 1.0 }; all.push(((t, k, along), angle, size * (-angle * 1.4).exp()));
    }
    let mut left = dice.f() * all.iter().map(|a| a.2).sum::<f32>(); all.iter().find(|a| { left -= a.2; left <= 0.0 }).or(all.last()).map(|a| (a.0, a.1))
}

/// Fetches roads around the camera and lets go of those behind.
pub fn lay(mut r: ResMut<Roads>, eye: Res<Eye>, land: Res<Land>, paints: Res<Paints>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let here = geo::from_map(eye.pos); let here = (here.0, here.1); let r = &mut *r; let mut gone = vec![];
    r.asked.retain(|t, step| { let keep = away(*t, here) < REACH * 1.25; if !keep { gone.push(*t); if let Step::Up(e) = step { for &e in e.iter() { commands.entity(e).try_despawn(); } } } keep });
    if !gone.is_empty() { for t in &gone { r.nets.remove(t); } r.joints.retain(|_, v| { v.retain(|j| !gone.contains(&j.0)); !v.is_empty() }) }
    for (t, d) in around(eye.pos, ZOOM, REACH) { let d = d as f32 + 900.0; match r.asked.get(&t) { None => { r.asked.insert(t, Step::Asked(land.streets(t, d))); } Some(Step::Asked(j)) => j.priority(d), _ => () } }
    let mut busy = r.asked.values().filter(|s| s.making()).count();
    for (&t, step) in r.asked.iter_mut() {
        if let Step::Asked(j) = step { let Some(s) = got(j) else { continue }; let Some(s) = s else { *step = Step::Empty; continue }; if busy >= 2 { continue } busy += 1; let world = land.0.clone(); *step = Step::Making(AsyncComputeTaskPool::get().spawn(async move { build(t, &s, &world) })); continue }
        let Some(mut n) = done(step) else { continue }; let mut e = vec![];
        for (k, p) in n.paths.iter().enumerate() { r.joints.entry(p.ends[0]).or_default().push((t, k, true)); r.joints.entry(p.ends[1]).or_default().push((t, k, false)) }
        if !n.decks.is_empty() { e.push(commands.spawn((Name::new("bridges"), Mesh3d(meshes.add(std::mem::take(&mut n.decks).mesh())), MeshMaterial3d(paints.plain.clone()), MapPos(n.centre))).id()) }
        if !n.glow.is_empty() { e.push(commands.spawn((Name::new("street lamps"), Mesh3d(meshes.add(std::mem::take(&mut n.glow).mesh())), MeshMaterial3d(paints.lamps.clone()), bevy::light::NotShadowCaster, MapPos(n.centre))).id()) }
        r.nets.insert(t, n); *step = Step::Up(e); r.stood_at = DVec3::splat(f64::MAX); break;
    }
}

/// Two headlamps and two red ones, for a vehicle of this length.
fn lights(long: f32) -> Sheet {
    let mut s = Sheet::default(); let (h, w) = if long > 7.0 { (0.95, 0.95) } else { (0.66, 0.66) };
    for x in [-w, w] { field::lamp(&mut s, Vec3::new(x, h, -long / 2.0 - 0.05), Vec3::new(0.0, 0.02, -1.0).normalize(), Lamp::Road, 5200.0, Vec3::new(1.0, 0.93, 0.80), 0.0); field::lamp(&mut s, Vec3::new(x, h + 0.1, long / 2.0 + 0.05), Vec3::new(0.0, 0.02, 1.0).normalize(), Lamp::Road, 420.0, Vec3::new(1.0, 0.03, 0.015), 0.0) }
    s
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drive(mut roads: ResMut<Roads>, time: Res<Time>, paused: Res<Paused>, stage: Res<State<Stage>>, eye: Res<Eye>, land: Res<Land>, sun: Res<Sun>, settings: Res<Settings>, paints: Res<Paints>, mut meshes: ResMut<Assets<Mesh>>, mut commands: Commands, mut bodies: Query<(&mut MapPos, &mut Transform, &mut Visibility)>, mut bulbs: Query<&mut Visibility, Without<MapPos>>) {
    let Roads { nets, joints, cars, trains, dice, wait, lamps, begun, .. } = &mut *roads; let dt = if paused.0 { 0.0 } else { time.delta_secs().min(0.1) };
    let (lat, lon, h) = geo::from_map(eye.pos); let above = h - land.rough(lat, lon).unwrap_or(h - 100.0); let shown = above < HIGH; let night = sun.height < 3.0;
    let cap = match settings.trees { Quality::Low => 70, Quality::Medium => 140, Quality::High => 240, Quality::Ultra => 380 } as f32; let hour = 1.0 - 0.6 * sun.night;
    let drop = |commands: &mut Commands, c: &Car| commands.entity(c.body).try_despawn();
    cars.retain(|c| { let keep = shown && nets.contains_key(&c.tile) && c.front.distance_squared(eye.pos) < (CARS * 1.12).powi(2); if !keep { drop(&mut commands, c) } keep });
    trains.retain(|t| { let keep = nets.contains_key(&t.tile) && t.trail.front().is_some_and(|p| p.distance_squared(eye.pos) < (REACH * 1.6).powi(2)); if !keep { for b in &t.bodies { commands.entity(b.0).try_despawn(); } } keep });
    // New ones appear where nobody can see them do it.
    *wait -= time.delta_secs();
    if *wait <= 0.0 && shown && !nets.is_empty() {
        *wait = 0.2; let first = !*begun || *stage.get() == Stage::Loading; let mut near: Vec<_> = nets.iter().map(|(t, n)| (*t, n)).collect(); near.sort_by_key(|n| (n.0.x, n.0.y)); let total: f32 = near.iter().map(|n| n.1.busy.last().copied().unwrap_or(0.0)).sum(); let want = (total * hour * 0.55).min(cap) as usize; let mut tries = if first { 900 } else { 24 };
        while cars.len() < want && tries > 0 && total > 0.0 {
            tries -= 1; let mut x = dice.f() * total; let Some((tile, net)) = near.iter().find(|n| { let b = n.1.busy.last().copied().unwrap_or(0.0); if x < b { true } else { x -= b; false } }) else { continue }; let k = net.busy.partition_point(|&b| b < x).min(net.paths.len() - 1); let p = &net.paths[k]; if p.busy() == 0.0 { continue }
            let along = if p.one_way == 0 { dice.f() < 0.5 } else { p.one_way > 0 }; let s = dice.f() * p.long(); let (at, dir) = p.point(s); let far = at.distance(eye.pos); if far > CARS || !first && far < FRESH || cars.iter().any(|c| c.front.distance_squared(at) < 400.0) { continue }
            let (heavy, van) = match p.carries { Carries::Motorway => (0.20, 0.36), Carries::Main => (0.09, 0.26), _ => (0.02, 0.18) }; let u = dice.f(); let (name, long) = if u < heavy { dice.of(&HEAVY) } else if u < van { dice.of(&VANS) } else { dice.of(&SMALL) }; let dir = if along { dir } else { -dir };
            let lane = if long > 7.0 { 0.0 } else { dice.f() }; let v = p.fast.iter().copied().fold(f32::MAX, f32::min).min(20.0); let bulbs = lamps.entry((long * 10.0) as u32).or_insert_with(|| meshes.add(lights(long).mesh())).clone(); let mut bulb = Entity::PLACEHOLDER;
            let body = commands.spawn((Name::new("car"), MapPos(at), Transform::default(), Visibility::Inherited)).with_children(|c| { c.spawn((Parked(format!("cars/{name}")), Transform::default(), Visibility::default())); bulb = c.spawn((Mesh3d(bulbs), MeshMaterial3d(paints.lamps.clone()), bevy::light::NotShadowCaster, if night { Visibility::Inherited } else { Visibility::Hidden })).id(); }).id();
            let mut car = Car { body, lamps: bulb, tile: *tile, path: k, along, s, v, temper: 0.86 + 0.22 * dice.f() - if long > 7.0 { 0.12 } else { 0.0 }, lane, long, next: None, bend: 0.0, slip: DVec3::ZERO, front: at, rear: at - dir * long as f64 * 0.6, high: None };
            if let Some((n, angle)) = choose(nets, joints, (*tile, k, along), dice) { car.next = Some(n); car.bend = corner(angle) } cars.push(car);
        }
        let rails: f32 = near.iter().map(|n| n.1.rails).sum(); let want = ((rails / 5_000.0).ceil() as usize).min(3);
        if trains.len() < want && rails > 1_500.0 && (first || dice.f() < 0.12) {
            let all: Vec<_> = near.iter().flat_map(|(t, n)| n.paths.iter().enumerate().filter(|(_, p)| matches!(p.carries, Carries::Train | Carries::FastTrain) && p.level >= 0 && p.long() > 60.0).map(|(k, _)| (*t, k))).collect();
            if !all.is_empty() { let (tile, k) = dice.of(&all); let p = &nets[&tile].paths[k]; let along = dice.f() < 0.5; let s = p.long() * 0.5; let (at, dir) = p.point(s); let dir = if along { dir } else { -dir };
                if (first || at.distance(eye.pos) > FRESH * 1.3) && trains.iter().all(|t| t.trail[0].distance(at) > 900.0) {
                    let (name, one, n) = if p.carries == Carries::FastTrain { ("FrecciaRossa", 124.0, 1) } else { ("LINT", 42.5, if dice.f() < 0.4 { 2 } else { 1 }) };
                    let bodies = (0..n).map(|i| { let e = commands.spawn((Name::new("train"), Parked(format!("trains/{name}")), MapPos(at), Transform::default(), Visibility::Inherited)).id(); (e, i as f32 * (one + 0.6), one) }).collect::<Vec<_>>(); let long = n as f32 * (one + 0.6);
                    trains.push(Train { bodies, tile, path: k, along, s, v: 15.0, trail: (0..=(long / 3.0) as usize + 2).map(|i| at - dir * i as f64 * 3.0).collect(), long });
                } }
        }
        if first && !cars.is_empty() { *begun = true }
    }
    if dt == 0.0 { return }
    // Who drives on the same lane, in order.
    let mut rows: HashMap<(Tile, usize, bool, bool), Vec<(f32, f32, f32)>> = HashMap::new(); let left = |c: &Car, p: &Path| p.lanes >= if p.one_way == 0 { 4 } else { 2 } && c.lane > 0.62;
    for c in cars.iter() { let p = &nets[&c.tile].paths[c.path]; rows.entry((c.tile, c.path, c.along, left(c, p))).or_default().push((if c.along { c.s } else { p.long() - c.s }, c.v, c.long)) }
    let mut lost = vec![];
    for (i, c) in cars.iter_mut().enumerate() {
        let p = &nets[&c.tile].paths[c.path]; let long = p.long(); let run = if c.along { c.s } else { long - c.s }; let fast_lane = left(c, p);
        let mut want = p.fast[0].max(p.fast[p.fast.len() - 1]).max(8.0) * c.temper;
        // Bends ahead, the next junction, and whoever drives in front.
        let from = p.sum.partition_point(|&v| v <= c.s); for n in 0..7 { let k = if c.along { from + n } else { let Some(k) = from.checked_sub(n + 1) else { break }; k }; if k >= p.sum.len() { break } let d = ((p.sum[k] - c.s).abs() - 4.0).max(0.0); want = want.min((p.fast[k].powi(2) + 5.0 * d).sqrt()) }
        let end = if c.next.is_some() { c.bend } else { 0.5 }; want = want.min((end * end + 4.2 * (long - run - 2.0).max(0.0)).sqrt());
        let ahead = rows[&(c.tile, c.path, c.along, fast_lane)].iter().filter(|o| o.0 > run + 0.01).min_by(|a, b| a.0.total_cmp(&b.0)).map(|o| (o.0 - run - (o.2 + c.long) / 2.0, o.1)).or_else(|| { let n = c.next?; let q = &nets.get(&n.0)?.paths[n.1]; let _ = q; rows.get(&(n.0, n.1, n.2, fast_lane))?.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|o| (long - run + o.0 - (o.2 + c.long) / 2.0, o.1)) });
        if let Some((gap, v)) = ahead { want = want.min((v + (gap - 3.0 - 1.1 * c.v) * 0.4).max(0.0)) }
        c.v += (want - c.v).clamp(-6.0 * dt, 1.9 * dt); let mut step = c.v * dt; let before = place(p, c.s, c.along, c.lane); let mut run = run + step;
        if run >= long {
            let Some(n) = c.next.filter(|n| nets.contains_key(&n.0)) else { if p.one_way == 0 && c.long < 8.0 { c.along = !c.along; c.s = if c.along { 0.5 } else { long - 0.5 }; c.slip += before - place(p, c.s, c.along, c.lane); c.next = choose(nets, joints, (c.tile, c.path, c.along), dice).map(|(n, a)| { c.bend = corner(a); n }) } else { lost.push(i) } continue };
            step = run - long; (c.tile, c.path, c.along) = n; let q = &nets[&n.0].paths[n.1]; run = step.min(q.long()); let s = if n.2 { run } else { q.long() - run }; c.slip += before - place(q, s, n.2, c.lane);
            let next = choose(nets, joints, n, dice); c.next = next.map(|n| n.0); c.bend = next.map_or(0.0, |n| corner(n.1));
        }
        let p = &nets[&c.tile].paths[c.path]; c.s = if c.along { run } else { p.long() - run }; c.slip *= (-(c.v * dt / 7.0) as f64).exp(); let mut at = place(p, c.s, c.along, c.lane) + c.slip; let far = at.distance(eye.pos);
        // Close by, the wheels stand on the very ground that is drawn.
        if p.level == 0 && far < 1_100.0 { let (la, lo, h) = geo::from_map(at); let g = land.ground(la, lo); if g.exact { let off = c.high.get_or_insert(g.height - h); *off += (g.height - h - *off) * (dt as f64 * 6.0).min(1.0); at += p.up * *off } } else if let Some(off) = &mut c.high { *off *= 1.0 - (dt as f64).min(1.0); at += p.up * *off }
        // From afar the ground is drawn more coarsely.
        at += p.up * (0.02 + (far * 0.0006).min(1.2)); let axles = c.long as f64 * 0.6; c.front = at; let mut back = c.front - c.rear; if back.length_squared() < 0.01 { back = if c.along { p.point(c.s).1 } else { -p.point(c.s).1 } } let dir = back.normalize(); c.rear = c.front - dir * axles;
        if let Ok((mut pos, mut t, mut seen)) = bodies.get_mut(c.body) { let mid = c.front - dir * axles / 2.0; pos.0 = mid; t.rotation = Transform::default().looking_to(dir.as_vec3(), p.up.as_vec3()).rotation; seen.set_if_neq(if p.level < 0 { Visibility::Hidden } else { Visibility::Inherited }); }
        if let Ok(mut seen) = bulbs.get_mut(c.lamps) { seen.set_if_neq(if night { Visibility::Inherited } else { Visibility::Hidden }); }
    }
    for i in lost.into_iter().rev() { drop(&mut commands, &cars[i]); cars.swap_remove(i); }
    trains.retain_mut(|t| {
        let p = &nets[&t.tile].paths[t.path]; let top = p.fast.iter().copied().fold(f32::MAX, f32::min).max(12.0); t.v += (top - t.v).clamp(-0.8 * dt, 0.5 * dt); let mut run = if t.along { t.s } else { p.long() - t.s } + t.v * dt; let mut up = p.up; let mut hidden = p.level < 0;
        while run >= nets[&t.tile].paths[t.path].long() { run -= nets[&t.tile].paths[t.path].long(); let Some((n, _)) = choose(nets, joints, (t.tile, t.path, t.along), dice) else { for b in &t.bodies { commands.entity(b.0).try_despawn(); } return false }; (t.tile, t.path, t.along) = n; up = nets[&n.0].paths[n.1].up; hidden = nets[&n.0].paths[n.1].level < 0 }
        let p = &nets[&t.tile].paths[t.path]; t.s = if t.along { run } else { p.long() - run }; let (at, dir) = p.point(t.s); let right = if t.along { dir } else { -dir }.cross(p.up).normalize_or(DVec3::X); let nose = at + right * if p.lanes > 1 { -2.1 } else { 0.0 } + p.up * 0.25;
        if t.trail[0].distance(nose) > 3.0 { t.trail.push_front(nose); while t.trail.len() > (t.long / 3.0) as usize + 4 { t.trail.pop_back(); } }
        // The place on the track this far behind the nose.
        let behind = |d: f32| { let mut left = d as f64; let mut last = nose; for q in &t.trail { let part = last.distance(*q); if part >= left && part > 1e-6 { return last.lerp(*q, left / part) } left -= part; last = *q } last };
        for &(e, from, long) in &t.bodies { let (a, b) = (behind(from + long * 0.12), behind(from + long * 0.88)); if let Ok((mut pos, mut tr, mut seen)) = bodies.get_mut(e) { pos.0 = (a + b) / 2.0; tr.rotation = Transform::default().looking_to((a - b).as_vec3().normalize_or(Vec3::NEG_Z), up.as_vec3()).rotation; seen.set_if_neq(if hidden { Visibility::Hidden } else { Visibility::Inherited }); } }
        true
    });
}
/// Metres a second for a bend of so many radians between two roads.
fn corner(angle: f32) -> f32 { (13.0 / (angle.max(0.05) * 0.75)).clamp(3.8, 40.0) }
/// Where a car drives: on the right, or on its lane.
fn place(p: &Path, s: f32, along: bool, lane: f32) -> DVec3 {
    let (at, dir) = p.point(s); let right = if along { dir } else { -dir }.cross(p.up).normalize_or(DVec3::X); let half = p.width / 2.0;
    let off = if p.one_way != 0 { let n = p.lanes.max(1) as f32; if n < 2.0 { 0.0 } else { half - p.width / n * (0.5 + if lane > 0.62 { 1.0 } else { 0.0 }) } } else if p.lanes >= 4 { half * if lane > 0.62 { 0.27 } else { 0.75 } } else { (half * 0.5).clamp(0.9, 2.0) };
    at + right * off as f64
}

/// Stands cars into the car parks nearby, renewed whenever the camera has moved on.
pub fn park(mut roads: ResMut<Roads>, eye: Res<Eye>, land: Res<Land>, settings: Res<Settings>, mut commands: Commands) {
    const STEP: f64 = 45.0; if eye.pos.distance(roads.stood_at) < STEP { return } let r = &mut *roads; let (reach, most) = match settings.trees { Quality::Low => (350.0, 120), Quality::Medium => (550.0, 260), Quality::High => (800.0, 480), Quality::Ultra => (1_100.0, 800) };
    let (lat, lon, _) = geo::from_map(eye.pos); let mut near = vec![]; for (t, n) in &r.nets { if away(*t, (lat, lon)) > reach { continue } for (k, l) in n.lots.iter().enumerate() { let d = geo::distance_bearing((lat, lon), (l.0, l.1)).0; if d < reach { near.push((d, (*t, k as u32), *l)) } } }
    near.sort_by(|a, b| a.0.total_cmp(&b.0)); near.truncate(most); let mut waiting = false; let mut want: HashMap<_, _> = near.into_iter().map(|n| (n.1, n.2)).collect();
    r.stood.retain(|k, e| { let keep = want.remove(k).is_some(); if !keep { commands.entity(*e).try_despawn(); } keep });
    for (k, (la, lo, heading, m)) in want { let g = land.ground(la, lo); if !g.exact { waiting = true; continue } let up = DQuat::from_rotation_arc(DVec3::Y, DVec3::new(g.normal[0], g.normal[2], -g.normal[1]).normalize_or(DVec3::Y)); let turn = geo::level(la, lo) * up * DQuat::from_rotation_y(-(heading as f64).to_radians());
        r.stood.insert(k, commands.spawn((Name::new("standing car"), Parked(format!("cars/{}", m.0)), MapPos(geo::to_map(la, lo, g.height + 0.01)), Transform::from_rotation(turn.as_quat()), Visibility::default())).id()); }
    // Ask again soon for those whose ground was still on its way.
    r.stood_at = if waiting { eye.pos + DVec3::Y * (STEP - 4.0) } else { eye.pos };
}

#[cfg(test)] mod tests {
    use super::*;
    use common::world::Way;
    fn way(line: &[(f64, f64)], carries: Carries, one_way: i8, level: i8) -> Way { Way { line: line.iter().map(|p| (p.0, p.1, 300.0)).collect(), carries, kmh: 50.0, width_m: 6.0, lanes: 2, one_way, level, town: false } }
    #[test] fn cars_keep_right_and_take_the_right_road() {
        let world = World::open(std::path::Path::new("nowhere"), true); let t = Tile::at(45.7, 5.1, ZOOM); let (a, b, c, d) = ((45.7, 5.1), (45.7, 5.102), (45.7, 5.104), (45.702, 5.102));
        let s = Streets { ways: vec![way(&[a, b], Carries::Main, 0, 0), way(&[b, c], Carries::Main, 0, 1), way(&[d, b], Carries::Motorway, 1, 0)], lots: vec![vec![(45.7, 5.1), (45.7, 5.1008), (45.7005, 5.1008), (45.7005, 5.1)]] };
        let n = build(t, &s, &world); assert!(!n.decks.is_empty() && n.lots.len() > 30, "{} cars stand", n.lots.len());
        // Eastbound cars drive south of the middle.
        let p = &n.paths[0]; let (la, _, _) = geo::from_map(place(p, 50.0, true, 0.0)); assert!(la < 45.7 && (geo::from_map(place(p, 50.0, false, 0.0)).0) > 45.7);
        let mut joints: HashMap<Joint, Vec<(Tile, usize, bool)>> = HashMap::new(); for (k, p) in n.paths.iter().enumerate() { joints.entry(p.ends[0]).or_default().push((t, k, true)); joints.entry(p.ends[1]).or_default().push((t, k, false)) }
        let nets = HashMap::from_iter([(t, n)]); let mut dice = Dice::default();
        // The motorway only leads here, so nobody may turn into it.
        for _ in 0..50 { assert_eq!(choose(&nets, &joints, (t, 0, true), &mut dice).unwrap().0, (t, 1, true)) } assert!(choose(&nets, &joints, (t, 1, true), &mut dice).is_none());
    }
}
