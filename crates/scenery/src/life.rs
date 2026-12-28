//! Boats on the lakes and rivers, cattle on the meadows, gulls, and people who walk about on the airfields.
use crate::{Scenery, Step, around, away, done, got, parked::{self, Parked}, roads::Dice};
use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, math::{DVec2, DVec3}, mesh::VertexAttributeValues, platform::collections::HashMap, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}, tasks::AsyncComputeTaskPool};
use common::{Air, Eye, Land, MapPos, Paused, Settings, Stage, Sun, geo::{self, Tile}, world::{Job, Water, airports}};

pub(crate) const SHORE: f64 = 9_000.0; pub(crate) const WATER_ZOOM: u8 = 12;
/// Metres east and north of the map's zero point; good enough for steering.
fn flat(lat: f64, lon: f64) -> DVec2 { let h = geo::home(); DVec2::new((lon - h.1) * 111_320.0 * h.0.to_radians().cos(), (lat - h.0) * 111_200.0) }
fn round(p: DVec2) -> (f64, f64) { let h = geo::home(); (h.0 + p.y / 111_200.0, h.1 + p.x / (111_320.0 * h.0.to_radians().cos())) }

type Which = (i64, i64);
struct Pond { rings: Vec<Vec<(f64, f64)>>, /// Its banks sorted into strips from south to north, so that a point is only compared with the few beside it.
    strips: Vec<Vec<[DVec2; 2]>>, lo: DVec2, hi: DVec2, levels: Vec<f32>, flowing: bool, km2: f64 }
impl Pond {
    fn new(w: &Water) -> Self {
        let rings: Vec<Vec<(f64, f64)>> = w.rings.iter().map(|r| r.iter().map(|q| flat(q.0, q.1).into()).collect()).collect(); let (lo, hi) = rings[0].iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), &p| (a.min(p.into()), b.max(p.into())));
        let r = &rings[0]; let km2 = (0..r.len()).map(|i| DVec2::from(r[i]).perp_dot(r[(i + 1) % r.len()].into())).sum::<f64>().abs() / 2e6;
        let sides = rings.iter().map(Vec::len).sum::<usize>(); let mut strips = vec![vec![]; (sides / 4).clamp(1, 1024)]; let last = strips.len() - 1; let strip = |y: f64| (((y - lo.y) / (hi.y - lo.y).max(1e-6) * strips_of(last)) as usize).min(last);
        for r in &rings { for i in 0..r.len() { let (a, b): (DVec2, DVec2) = (r[i].into(), r[(i + 1) % r.len()].into()); for s in &mut strips[strip(a.y.min(b.y))..=strip(a.y.max(b.y))] { s.push([a, b]) } } }
        Self { strips, lo, hi, levels: if w.flowing { w.levels[0].clone() } else { vec![w.level_m] }, flowing: w.flowing, km2, rings }
    }
    fn holds(&self, p: DVec2) -> bool {
        if p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() { return false } let last = self.strips.len() - 1; let k = (((p.y - self.lo.y) / (self.hi.y - self.lo.y).max(1e-6) * strips_of(last)) as usize).min(last);
        self.strips[k].iter().filter(|[a, b]| (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x).count() % 2 == 1
    }
    fn level(&self, p: DVec2) -> f32 { if self.levels.len() == 1 { return self.levels[0] } let k = (0..self.levels.len()).min_by(|&a, &b| DVec2::from(self.rings[0][a]).distance_squared(p).total_cmp(&DVec2::from(self.rings[0][b]).distance_squared(p))).unwrap_or(0); self.levels[k] }
}
#[cfg(test)] pub(crate) fn ponds(all: &[Water]) -> usize { all.iter().filter(|w| w.rings.first().is_some_and(|r| r.len() > 3)).map(|w| Pond::new(w).strips.iter().map(Vec::len).sum::<usize>()).sum() }
fn strips_of(last: usize) -> f64 { (last + 1) as f64 }
/// All water around, and which of it touches each square kilometre: a country full of ditches has thousands.
#[derive(Default)] struct Waters { all: HashMap<Which, (Pond, Vec<Tile>)>, cells: HashMap<(i32, i32), Vec<Which>> }
impl Waters {
    const CELL: f64 = 1_000.0;
    fn cell(p: DVec2) -> (i32, i32) { ((p.x / Self::CELL).floor() as i32, (p.y / Self::CELL).floor() as i32) }
    fn add(&mut self, name: Which, pond: Pond, tile: Tile) {
        if let Some(p) = self.all.get_mut(&name) { p.1.push(tile); return }
        let ((x0, y0), (x1, y1)) = (Self::cell(pond.lo), Self::cell(pond.hi)); for x in x0..=x1 { for y in y0..=y1 { self.cells.entry((x, y)).or_default().push(name) } } self.all.insert(name, (pond, vec![tile]));
    }
    fn forget(&mut self, gone: &[Tile]) {
        let before = self.all.len(); self.all.retain(|_, p| { p.1.retain(|t| !gone.contains(t)); !p.1.is_empty() }); if self.all.len() == before { return }
        let all = &self.all; self.cells.retain(|_, c| { c.retain(|n| all.contains_key(n)); !c.is_empty() });
    }
    fn at(&self, p: DVec2) -> Option<&Pond> { self.cells.get(&Self::cell(p))?.iter().map(|n| &self.all[n].0).find(|w| w.holds(p)) }
}
/// Model, metres of length, speed in m/s, how far it keeps from the shore, whether it sails, and how wide its wake is.
#[derive(Clone, Copy)] struct Craft { name: &'static str, long: f32, speed: f32, room: f64, sails: bool, wake: f32 }
const fn craft(name: &'static str, long: f32, speed: f32, room: f64, sails: bool, wake: f32) -> Craft { Craft { name, long, speed, room, sails, wake } }
const LAKE: [Craft; 11] = [craft("SailBoatUnderSail", 11.7, 2.9, 90.0, true, 5.0), craft("SailBoatUnderSail", 11.7, 2.5, 90.0, true, 5.0), craft("lake-sailingboat", 12.6, 2.7, 80.0, true, 5.0), craft("red-sailing-boat", 20.5, 3.4, 150.0, true, 7.0), craft("blue-sailing-boat", 20.5, 3.6, 150.0, true, 7.0), craft("SailBoat_38feet", 11.1, 2.6, 90.0, true, 5.0), craft("Optimist", 2.5, 1.5, 50.0, true, 1.6),
    craft("small-red-yacht", 11.1, 9.0, 120.0, false, 22.0), craft("small-clear-yacht", 11.1, 10.0, 120.0, false, 22.0), craft("small-black-yacht", 11.1, 8.0, 120.0, false, 20.0), craft("Dutch_Master", 37.7, 5.0, 160.0, false, 26.0)];
const RIVER: [Craft; 4] = [craft("Binnenschiff", 106.4, 3.4, 38.0, false, 30.0), craft("River_Ambassador", 110.0, 4.2, 40.0, false, 32.0), craft("small-clear-yacht", 11.1, 6.0, 28.0, false, 14.0), craft("small-red-yacht", 11.1, 5.5, 28.0, false, 14.0)];
struct Boat { body: Entity, craft: Craft, at: DVec2, heading: f64, aim: f64, level: f64, think: f32, phase: f32 }
struct Flock { at: DVec3, way: f64, high: f64, birds: Vec<(Entity, Vec3, f32)> }
struct Walker { body: Entity, who: usize, ends: [(f64, f64); 2], part: f32, there: bool, rest: f32, phase: f32, shown: usize }
pub(crate) type Figure = (Vec<Handle<Mesh>>, Handle<StandardMaterial>);
#[derive(Resource, Default)] pub struct Life { jobs: HashMap<Tile, Step<Job<Vec<Water>>, Vec<(Which, Pond)>>>, ponds: Waters, boats: Vec<Boat>, wake: Option<(Handle<Mesh>, Handle<StandardMaterial>)>, dice: Dice, wait: f32,
    herd: HashMap<(Tile, u32), Entity>, herd_at: DVec3, flocks: Vec<Flock>, gull: Option<Figure>, folk: HashMap<usize, Vec<Walker>>, people: HashMap<usize, Option<Figure>> }
impl Life { pub fn count(&self) -> (usize, usize, usize, usize) { (self.boats.len(), self.herd.len(), self.flocks.iter().map(|f| f.birds.len()).sum(), self.folk.values().map(Vec::len).sum()) } }

/// The lakes and rivers around the camera.
pub fn waters(mut life: ResMut<Life>, eye: Res<Eye>, land: Res<Land>) {
    let here = geo::from_map(eye.pos); let here = (here.0, here.1); let l = &mut *life;
    let gone: Vec<Tile> = l.jobs.keys().filter(|t| away(**t, here) > SHORE * 1.3).copied().collect(); if !gone.is_empty() { l.jobs.retain(|t, _| !gone.contains(t)); l.ponds.forget(&gone) }
    for (t, d) in around(eye.pos, WATER_ZOOM, SHORE) { l.jobs.entry(t).or_insert_with(|| Step::Asked(land.water(t, d as f32 + 1_200.0))); }
    for (&t, job) in l.jobs.iter_mut() { 
        if let Step::Asked(j) = job { let Some(all) = got(j) else { continue }; *job = Step::Making(AsyncComputeTaskPool::get().spawn(async move { all.iter().flat_map(|a| a.iter()).filter_map(|w| { let p = w.rings.first().filter(|r| r.len() > 3)?[0]; Some((((p.0 * 1e6) as i64, (p.1 * 1e6) as i64), Pond::new(w))) }).collect() })); return }
        let Some(made) = done(job) else { continue }; for (name, pond) in made { l.ponds.add(name, pond, t) } *job = Step::Empty; return
    }
}
/// Foam: two arms that spread from the bow and the churned water between them.
fn foam() -> Image {
    const W: usize = 128; const H: usize = 512; let mut dice = Dice(77); let grain: Vec<f32> = (0..W * H / 16).map(|_| dice.f()).collect(); let mut d = Vec::with_capacity(W * H * 4);
    for y in 0..H { for x in 0..W { let v = y as f32 / H as f32; let u = (x as f32 + 0.5) / W as f32 - 0.5; let g = |c: f32, w: f32| (-((u - c) / w).powi(2)).exp(); let arm = 0.03 + 0.40 * v; let n = |s: usize| grain[((y / s) * (W / 4) + x / s) % grain.len()];
        let a = ((g(arm, 0.018 + 0.035 * v) + g(-arm, 0.018 + 0.035 * v)) * 0.75 * (1.0 - v).powf(1.3) + g(0.0, 0.05 + 0.05 * v) * (1.0 - v).powi(2) * 0.95) * (0.55 + 0.35 * n(2) + 0.3 * n(4)); d.extend([238, 244, 246, (a.clamp(0.0, 1.0) * 235.0) as u8]) } }
    Image::new(Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 }, TextureDimension::D2, d, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}
#[allow(clippy::too_many_arguments)]
pub fn sail(mut life: ResMut<Life>, time: Res<Time>, paused: Res<Paused>, stage: Res<State<Stage>>, eye: Res<Eye>, land: Res<Land>, sun: Res<Sun>, air: Res<Air>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, mut bodies: Query<(&mut MapPos, &mut Transform)>) {
    let Life { ponds, boats, wake, dice, wait, .. } = &mut *life; let dt = if paused.0 { 0.0 } else { time.delta_secs().min(0.1) }; let (lat, lon, h) = geo::from_map(eye.pos); let me = flat(lat, lon); let shown = h - land.rough(lat, lon).unwrap_or(h) < 4_500.0;
    boats.retain(|b| { let keep = shown && b.at.distance(me) < SHORE && ponds.at(b.at).is_some(); if !keep { commands.entity(b.body).try_despawn(); } keep }); *wait -= time.delta_secs();
    let free = |p: DVec2, way: f64, room: f64| { let d = DVec2::new(way.sin(), way.cos()); let s = d.perp() * room * 0.6; let mut far = 0.0; for k in 1..=8 { let q = p + d * room * 0.5 * k as f64; if [q, q + s, q - s].iter().any(|q| ponds.at(*q).is_none()) { break } far = k as f64 } far };
    if *wait <= 0.0 && shown && !ponds.all.is_empty() {
        *wait = 0.25; let first = *stage.get() == Stage::Loading; let day = 1.0 - 0.85 * sun.night as f64; let mut near: Vec<_> = ponds.all.iter().filter(|(_, p)| { let q = me.clamp(p.0.lo, p.0.hi); q.distance(me) < SHORE * 0.85 && p.0.km2 > if p.0.flowing { 0.03 } else { 0.25 } }).collect(); near.sort_by_key(|p| *p.0);
        let lakes: f64 = near.iter().filter(|p| !p.1.0.flowing).map(|p| p.1.0.km2.min(30.0)).sum(); let rivers: f64 = near.iter().filter(|p| p.1.0.flowing).map(|p| p.1.0.km2).sum(); let want = [((1.0 + lakes * 1.3).min(22.0) * if lakes > 0.0 { day } else { 0.0 }) as usize, (rivers * 3.0).min(6.0).round() as usize];
        for _ in 0..if first { 40 } else { 2 } {
            let river = dice.f() < if want[0] == 0 { 1.0 } else if want[1] == 0 { 0.0 } else { 0.3 }; if boats.iter().filter(|b| (b.craft.room < 45.0) == river).count() >= want[river as usize] { continue }
            let some: Vec<_> = near.iter().filter(|p| p.1.0.flowing == river).collect(); if some.is_empty() { continue } let pond = &some[((dice.f() * some.len() as f32) as usize).min(some.len() - 1)].1.0; let craft = if river { dice.of(&RIVER) } else { dice.of(&LAKE) };
            let at = if river { let r = &pond.rings[0]; let k = (dice.f() * (r.len() - 1) as f32) as usize; let (a, b) = (DVec2::from(r[k]), DVec2::from(r[k + 1])); let n = (b - a).perp().normalize_or(DVec2::X); let side = if pond.holds(a.lerp(b, 0.5) + n * 5.0) { n } else { -n }; a.lerp(b, 0.5) + side * craft.room * (1.05 + 0.5 * dice.f() as f64) } else { let (lo, hi) = (pond.lo.max(me - SHORE), pond.hi.min(me + SHORE)); lo + (hi - lo) * DVec2::new(dice.f() as f64, dice.f() as f64) };
            let far = at.distance(me); if far > SHORE * 0.95 || !first && far < 1_300.0 || !pond.holds(at) || (0..8).any(|k| free(at, k as f64 * 0.785, craft.room) < 1.0 && !river) || boats.iter().any(|b| b.at.distance(at) < 160.0) { continue }
            let heading = (0..16).map(|k| k as f64 * 0.3927 + dice.f() as f64 * 0.3).max_by(|a, b| free(at, *a, craft.room).total_cmp(&free(at, *b, craft.room))).unwrap(); if free(at, heading, craft.room) < 3.0 { continue }
            let (sheet, paint) = wake.get_or_insert_with(|| { let mut m = Plane3d::new(Vec3::Y, Vec2::new(0.5, 0.5)).mesh().build(); m.duplicate_vertices(); m.compute_flat_normals(); (meshes.add(m), paints.add(StandardMaterial { base_color_texture: Some(images.add(foam())), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.75, reflectance: 0.3, depth_bias: 60.0, ..default() })) }).clone();
            let level = pond.level(at) as f64; let run = craft.long * if craft.sails { 2.2 } else if craft.long > 50.0 { 2.6 } else { 7.5 };
            let body = commands.spawn((Name::new("boat"), MapPos(eye.pos), Transform::default(), Visibility::Inherited)).with_children(|c| { c.spawn((Parked(format!("boats/{}", craft.name)), Transform::default(), Visibility::default())); }).id();
            commands.spawn((Name::new("wake"), Mesh3d(sheet), MeshMaterial3d(paint), NotShadowCaster, ChildOf(body), Transform::from_xyz(0.0, 0.14, run / 2.0 - craft.long * 0.48).with_scale(Vec3::new(craft.wake, 1.0, run))));
            boats.push(Boat { body, craft, at, heading, aim: heading, level, think: dice.f(), phase: dice.f() * 6.0 });
        }
    }
    let wind = DVec2::new(air.wind.x, -air.wind.z); let t = time.elapsed_secs();
    for b in boats.iter_mut() {
        b.think -= dt; if b.think < 0.0 { b.think = 1.2 + dice.f(); let wander = if b.craft.room < 45.0 { 0.0 } else { (dice.f() as f64 - 0.5) * 0.35 };
            // Of all the ways onward the one with most water ahead, and rather straight on.
            b.aim = (-6..=6).map(|k| b.heading + k as f64 * 0.24 + wander).max_by(|x, y| { let score = |w: f64| free(b.at, w, b.craft.room) - (w - b.heading).abs() * 1.1; score(*x).total_cmp(&score(*y)) }).unwrap();
            if let Some(p) = ponds.at(b.at) { b.level += (p.level(b.at) as f64 - b.level) * 0.5 } }
        let turn = (b.aim - b.heading).clamp(-1.0, 1.0) * (b.craft.speed as f64 / b.craft.long.max(8.0) as f64).min(0.35); b.heading += turn * dt as f64; let ahead = DVec2::new(b.heading.sin(), b.heading.cos()); b.at += ahead * (b.craft.speed * dt) as f64;
        let Ok((mut pos, mut place)) = bodies.get_mut(b.body) else { continue }; let (la, lo) = round(b.at); let small = (6.0 / b.craft.long).min(1.0) as f64; let swell = (t * 1.3 + b.phase).sin() as f64 * 1.6 * small;
        // The wind leans on the sails.
        let heel = if b.craft.sails { let side = wind.perp_dot(ahead); (side * 2.2).clamp(-16.0, 16.0) } else { -turn.to_degrees() * 0.4 }; pos.0 = geo::to_map(la, lo, b.level + (t * 0.9 + b.phase).sin() as f64 * 0.05 * small); place.rotation = geo::attitude(la, lo, b.heading.to_degrees(), swell * 0.5 + if b.craft.speed > 7.5 { 2.5 } else { 0.0 }, heel + swell).as_quat();
    }
}

/// Which animals the numbers of a herd stand for.
const BEASTS: [&str; 4] = ["cow", "cow-grazing", "sheep", "horse"];
/// Stands the cattle that `wood` found meadows for.
pub fn herds(mut life: ResMut<Life>, woods: Res<Scenery>, eye: Res<Eye>, sun: Res<Sun>, mut commands: Commands) {
    const REACH: f32 = 850.0; const STEP: f64 = 40.0; if eye.pos.distance(life.herd_at) < STEP { return } let l = &mut *life; l.herd_at = eye.pos; let mut want = HashMap::new(); let _ = &sun;
    for (t, g) in &woods.woods { let from = (eye.pos - g.centre).as_vec3(); if g.herd.is_empty() { continue } for (k, b) in g.herd.iter().enumerate() { if b.0.distance_squared(from) < REACH * REACH { want.insert((*t, k as u32), (g.centre, *b)); } } }
    // Tiles come in while nobody moves; look again before long.
    if woods.woods.values().any(|g| !g.step.ready()) { l.herd_at += DVec3::Y * (STEP - 1.0) }
    l.herd.retain(|k, e| { let keep = want.remove(k).is_some(); if !keep { commands.entity(*e).try_despawn(); } keep });
    for (k, (centre, (at, turn, kind))) in want { if l.herd.len() > 260 { break } let e = commands.spawn((Name::new("animal"), Parked(format!("animals/{}", BEASTS[kind as usize & 3])), MapPos(centre + at.as_dvec3()), Transform::from_rotation(Quat::from_rotation_y(turn)).with_scale(Vec3::splat(0.92 + 0.16 * (turn * 7.0).fract())), Visibility::default())).id(); l.herd.insert(k, e); }
}

/// Copies of a figure with its corners moved, one for each phase of a movement.
pub(crate) fn poses(name: &str, bend: impl Fn(f32, Vec3) -> Vec3, meshes: &mut Assets<Mesh>, paints: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, scale: f32) -> Option<Figure> {
    let (mesh, picture) = parked::figure(name)?; let base: Vec<Vec3> = match mesh.attribute(Mesh::ATTRIBUTE_POSITION)? { VertexAttributeValues::Float32x3(v) => v.iter().map(|&p| Vec3::from(p) * scale).collect(), _ => return None };
    let all = (0..PHASES + 1).map(|k| { let mut m = mesh.clone(); let at: Vec<[f32; 3]> = base.iter().map(|&p| if k == PHASES { p } else { bend(k as f32 / PHASES as f32 * std::f32::consts::TAU, p) }.into()).collect(); m.insert_attribute(Mesh::ATTRIBUTE_POSITION, at); meshes.add(m) }).collect();
    Some((all, paints.add(StandardMaterial { base_color_texture: picture.map(|p| images.add(p)), perceptual_roughness: 0.85, reflectance: 0.2, cull_mode: None, ..default() })))
}
/// Steps of a movement; the picture after the last one stands still.
pub(crate) const PHASES: usize = 10;
const SPAN: f32 = 1.65;
#[allow(clippy::too_many_arguments)]
pub fn birds(mut life: ResMut<Life>, time: Res<Time>, paused: Res<Paused>, eye: Res<Eye>, land: Res<Land>, sun: Res<Sun>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, mut bodies: Query<(&mut MapPos, &mut Transform, &mut Mesh3d)>) {
    if paused.0 { return } let dt = time.delta_secs().min(0.1); let Life { flocks, gull, dice, .. } = &mut *life; let (lat, lon, h) = geo::from_map(eye.pos); let low = h - land.rough(lat, lon).unwrap_or(h - 9_999.0) < 900.0 && sun.height > -3.0;
    flocks.retain(|f| { let keep = low && f.at.distance(eye.pos) < 1_500.0; if !keep { for b in &f.birds { commands.entity(b.0).try_despawn(); } } keep });
    if low && flocks.len() < 4 {
        let Some((poses, paint)) = gull.get_or_insert_with(|| poses("animals/Seagull_Flying", |t, p| { let out = (p.x.abs() - 0.10 * SPAN).max(0.0); let tip = (p.x.abs() - 0.45 * SPAN).max(0.0); Vec3::new(p.x * (1.0 - 0.10 * t.sin().abs()), p.y + out * 0.75 * t.sin() - tip * 0.9 * (t - 0.9).sin().max(-0.2) + 0.03 * -t.sin(), p.z) }, &mut meshes, &mut paints, &mut images, SPAN).unwrap_or((vec![], default()))).clone().into() else { return }; if poses.is_empty() { return }
        let a = dice.f() as f64 * 360.0; let d = 250.0 + 900.0 * dice.f() as f64; let (la, lo) = geo::offset(lat, lon, a, d); let Some(g) = land.rough(la, lo) else { return }; let high = 25.0 + 110.0 * dice.f() as f64; let at = geo::to_map(la, lo, g + high);
        let n = 7 + (dice.f() * 11.0) as usize; let birds = (0..n).map(|k| { let place = Vec3::new((dice.f() - 0.5) * 42.0, (dice.f() - 0.5) * 11.0, (dice.f() - 0.5) * 42.0); (commands.spawn((Name::new("gull"), Mesh3d(poses[k % PHASES].clone()), MeshMaterial3d(paint.clone()), NotShadowCaster, bevy::camera::visibility::VisibilityRange::abrupt(0.0, 1_300.0), MapPos(at), Transform::default())).id(), place, dice.f()) }).collect(); flocks.push(Flock { at, way: dice.f() as f64 * 6.28, high, birds });
    }
    let Some((poses, _)) = gull else { return }; let t = time.elapsed_secs();
    for f in flocks.iter_mut() {
        f.way += (((t * 0.13 + f.birds[0].2 * 20.0).sin() * 0.22) * dt) as f64; let (la, lo, h) = geo::from_map(f.at); let level = geo::level(la, lo); let mut go = level * DVec3::new(f.way.sin(), 0.0, -f.way.cos()) * 9.5; let from = f.at - eye.pos;
        // They get out of the way of an aircraft.
        if from.length() < 190.0 { go += from.normalize_or(DVec3::Y) * 11.0 + level * DVec3::Y * 3.0 }
        if let Some(g) = land.rough(la, lo) { go += level * DVec3::Y * ((g + f.high - h) * 0.25).clamp(-4.0, 6.0) } f.at += go * dt as f64; let ahead = go.as_vec3().normalize_or(Vec3::NEG_Z);
        for (e, place, luck) in &f.birds { let Ok((mut pos, mut turn, mut mesh)) = bodies.get_mut(*e) else { continue }; let w = t * (0.35 + 0.3 * luck) + luck * 40.0; let drift = *place + Vec3::new(w.sin() * 5.0, (w * 1.3).cos() * 1.8, (w * 0.8).cos() * 5.0); pos.0 = f.at + (level.as_quat() * drift).as_dvec3();
            let side = Vec3::new(w.cos() * 0.22, (w * 1.3).sin() * -0.06, (w * 0.8).sin() * -0.16); let dir = (ahead + level.as_quat() * side).normalize_or(ahead); turn.rotation = Transform::default().looking_to(dir, level.as_quat() * Vec3::Y).rotation * Quat::from_rotation_z(w.sin() * 0.35);
            // Some strokes, then a while of gliding.
            let glide = (t * 0.5 + luck * 30.0).sin() > 0.35; let k = if glide { 1 } else { ((t * 2.9 + luck * 9.0).fract() * PHASES as f32) as usize % PHASES }; if mesh.0 != poses[k] { mesh.0 = poses[k].clone() } }
    }
}

/// Those who work beside airliners, and those one meets at a flying club.
const CREW: [&str; 5] = ["airworker1", "airworker2", "airworker3", "airworker4", "worker1"]; const CLUB: [&str; 11] = ["pilot1", "pilot2", "pilot3", "manjacket1", "manshirt1", "mansuit1", "woman1", "woman2", "woman3", "woman4", "worker2"];
/// One step of a walk: legs swing about the hips, arms against them.
pub(crate) fn stride(t: f32, p: Vec3) -> Vec3 {
    let side = p.x.signum(); let s = (t + if side > 0.0 { std::f32::consts::PI } else { 0.0 }).sin(); let arm = p.x.abs() > 0.215 && p.y > 0.70 && p.y < 1.50; let bob = Vec3::Y * 0.02 * (t * 2.0).cos();
    let swing = |p: Vec3, y: f32, a: f32| { let (sin, cos) = a.sin_cos(); let d = p.y - y; Vec3::new(p.x, y + d * cos - p.z * sin, p.z * cos + d * sin) };
    if arm { return swing(p, 1.42, -0.42 * s * ((1.42 - p.y) / 0.25).clamp(0.0, 1.0)) + bob } let k = ((0.98 - p.y) / 0.16).clamp(0.0, 1.0); if k == 0.0 { return p + bob }
    // The knee bends while the leg comes forward.
    let knee = ((0.52 - p.y) / 0.10).clamp(0.0, 1.0) * 0.55 * (t + if side > 0.0 { std::f32::consts::PI } else { 0.0 } + 1.2).cos().max(0.0); swing(swing(p, 0.50, -knee), 0.94, 0.46 * s * k) + bob
}
#[allow(clippy::too_many_arguments)]
pub fn folk(mut life: ResMut<Life>, time: Res<Time>, paused: Res<Paused>, eye: Res<Eye>, land: Res<Land>, sun: Res<Sun>, settings: Res<Settings>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, mut bodies: Query<(&mut MapPos, &mut Transform, &mut Mesh3d)>) {
    const NEAR: f64 = 2_300.0; let dt = if paused.0 { 0.0 } else { time.delta_secs().min(0.1) }; let (lat, lon, _) = geo::from_map(eye.pos); let l = &mut *life; let _ = &settings;
    for (n, a) in airports().iter().enumerate() {
        let d = geo::distance_bearing((lat, lon), (a.lat, a.lon)).0; if d > NEAR + a.reach.0 * 111_200.0 { if let Some(all) = l.folk.remove(&n) { for w in all { commands.entity(w.body).try_despawn(); } } continue } if l.folk.contains_key(&n) { continue }
        let major = a.major(); let mut dice = Dice((a.lat * 1e6) as u64 | 1); let mut all = vec![]; let places: Vec<_> = a.spots.iter().map(|s| (s.0.lat, s.0.lon, s.0.heading, s.1)).chain(a.stands.iter().map(|s| (s.lat, s.lon, s.heading, 9.0))).collect(); if places.is_empty() { l.folk.insert(n, all); continue }
        for k in 0..if major { 46 } else { 14 } {
            let p = places[(k * 7 + 3) % places.len()]; let who = if major || dice.f() < 0.15 { (dice.f() * CREW.len() as f32) as usize % CREW.len() } else { CREW.len() + (dice.f() * CLUB.len() as f32) as usize % CLUB.len() };
            // Behind or beside the aircraft that stands there, clear of its wings.
            let a0 = p.2 + 180.0 + (dice.f() as f64 - 0.5) * 100.0; let from = geo::offset(p.0, p.1, a0, p.3 + 2.0 + 4.0 * dice.f() as f64); let to = geo::offset(from.0, from.1, p.2 + 90.0 * if dice.f() < 0.5 { 1.0 } else { -1.0 } + (dice.f() as f64 - 0.5) * 30.0, 9.0 + 24.0 * dice.f() as f64);
            let body = commands.spawn((Name::new("somebody"), MapPos(eye.pos), Transform::default(), Visibility::Hidden)).id(); all.push(Walker { body, who, ends: [from, to], part: dice.f(), there: dice.f() < 0.5, rest: dice.f() * 12.0, phase: dice.f(), shown: usize::MAX });
        }
        l.folk.insert(n, all);
    }
    let _ = &sun; let mut made = 0; let people = &mut l.people;
    for w in l.folk.values_mut().flatten() {
        let figure = people.get(&w.who); if figure.is_none() { if made > 0 { continue } made += 1; let name = if w.who < CREW.len() { CREW[w.who] } else { CLUB[w.who - CREW.len()] }; people.insert(w.who, poses(&format!("people/{name}"), stride, &mut meshes, &mut paints, &mut images, 0.95)); continue } let Some(Some((poses, paint))) = figure else { continue };
        let long = geo::distance_bearing(w.ends[0], w.ends[1]).0 as f32; let mut k = PHASES; if w.rest > 0.0 { w.rest -= dt } else { let v = 1.35; w.part += v * dt / long.max(1.0) * if w.there { 1.0 } else { -1.0 }; w.phase = (w.phase + dt * v / 1.45).fract(); k = (w.phase * PHASES as f32) as usize % PHASES; if !(0.0..=1.0).contains(&w.part) { w.part = w.part.clamp(0.0, 1.0); w.there = !w.there; w.rest = 3.0 + 14.0 * l.dice.f() } }
        let at = (w.ends[0].0 + (w.ends[1].0 - w.ends[0].0) * w.part as f64, w.ends[0].1 + (w.ends[1].1 - w.ends[0].1) * w.part as f64); let g = land.ground(at.0, at.1); if !g.exact { continue } let heading = geo::distance_bearing(w.ends[0], w.ends[1]).1 + if w.there { 0.0 } else { 180.0 };
        if w.shown == usize::MAX { commands.entity(w.body).insert((Mesh3d(poses[k].clone()), MeshMaterial3d(paint.clone()), bevy::camera::visibility::VisibilityRange::abrupt(0.0, 520.0), Visibility::Inherited)); w.shown = k; continue }
        let Ok((mut pos, mut turn, mut mesh)) = bodies.get_mut(w.body) else { continue }; let to = geo::to_map(at.0, at.1, g.height); if pos.0.distance_squared(to) > 1e-7 { pos.0 = to; turn.rotation = geo::attitude(at.0, at.1, heading, 0.0, 0.0).as_quat() } if w.shown != k { mesh.0 = poses[k].clone(); w.shown = k }
    }
}

#[cfg(test)] mod tests {
    use common::world::inside;
    use super::*;
    #[test] fn every_model_is_there() {
        let all = LAKE.iter().chain(&RIVER).map(|c| format!("boats/{}", c.name)).chain(BEASTS.iter().map(|n| format!("animals/{n}"))).chain(CREW.iter().chain(&CLUB).map(|n| format!("people/{n}"))).chain(["animals/Seagull_Flying".into()]);
        for n in all { let f = common::sim::root().join(format!("assets/scenery/{n}.bin")); assert!(f.exists(), "{} is missing", f.display()) } assert!(parked::figure("people/pilot1").is_some_and(|f| f.1.is_some()) && parked::figure("animals/Seagull_Flying").is_some());
    }
    #[test] fn a_step_keeps_the_feet_near_the_ground() { for k in 0..PHASES { let t = k as f32 / PHASES as f32 * 6.283; for x in [-0.12, 0.12] { let f = stride(t, Vec3::new(x, 0.02, 0.0)); assert!(f.y > -0.06 && f.y < 0.45 && f.z.abs() < 0.75, "{f}") } let head = stride(t, Vec3::new(0.0, 1.75, 0.0)); assert!((head.y - 1.75).abs() < 0.03) } }
    /// The quick way of telling water from land agrees with the plain one, on a ragged shore with islands.
    #[test] fn strips_tell_water_from_land() {
        let mut dice = Dice(5); let ragged = |lat: f64, lon: f64, size: f64, n: usize, dice: &mut Dice| (0..n).map(|k| { let a = k as f64 / n as f64 * std::f64::consts::TAU; let r = size * (0.7 + 0.3 * dice.f() as f64); (lat + r * a.sin(), lon + r * a.cos()) }).collect::<Vec<_>>();
        let rings = vec![ragged(45.7, 6.5, 0.03, 900, &mut dice), ragged(45.705, 6.507, 0.004, 40, &mut dice), ragged(45.69, 6.495, 0.003, 11, &mut dice)]; let w = Water { name: "".into(), levels: rings.iter().map(|r| vec![400.0; r.len()]).collect(), rings, level_m: 400.0, flowing: false };
        let mut all = Waters::default(); all.add((1, 1), Pond::new(&w), Tile::at(45.7, 6.5, WATER_ZOOM)); let (mut wet, mut dry) = (0, 0);
        for _ in 0..20_000 { let p = flat(45.66 + 0.08 * dice.f() as f64, 6.46 + 0.08 * dice.f() as f64); let r = &all.all[&(1, 1)].0.rings; let plain = inside(&r[0], p.x, p.y) && !inside(&r[1], p.x, p.y) && !inside(&r[2], p.x, p.y); assert_eq!(all.at(p).is_some(), plain, "{p}"); if plain { wet += 1 } else { dry += 1 } }
        assert!(wet > 3_000 && dry > 3_000, "{wet} {dry}"); all.forget(&[Tile::at(45.7, 6.5, WATER_ZOOM)]); assert!(all.all.is_empty() && all.cells.is_empty());
    }
    #[test] fn a_pond_has_islands() { let w = Water { name: "".into(), rings: vec![vec![(45.70, 6.50), (45.70, 6.52), (45.72, 6.52), (45.72, 6.50)], vec![(45.709, 6.509), (45.709, 6.511), (45.711, 6.511), (45.711, 6.509)]], level_m: 400.0, levels: vec![vec![400.0; 4], vec![400.0; 4]], flowing: false }; let p = Pond::new(&w); assert!(p.holds(flat(45.703, 6.503)) && !p.holds(flat(45.71, 6.51)) && !p.holds(flat(45.73, 6.51)) && (p.km2 - 3.44).abs() < 0.1, "{}", p.km2); let r = round(flat(45.8, 6.1)); assert!((r.0 - 45.8).abs() < 1e-9 && (r.1 - 6.1).abs() < 1e-9) }
}
