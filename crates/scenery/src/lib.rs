//! Airfields, buildings and trees, brought in around the camera and let go behind it. See docs/PLAN.md.
mod bridge;
pub mod cab;
pub mod crew;
mod desk;
mod field;
mod grass;
mod greens;
mod house;
mod landmark;
mod jet;
mod look;
mod mirror;
mod parked;
mod life;
mod puff;
mod rays;
mod roads;
mod shape;
mod sock;
pub mod taxi;
mod traffic;
mod tree;
mod wood;
use bevy::{camera::{primitives::Aabb, visibility::{NoAutoAabb, VisibilityRange}}, light::NotShadowCaster, math::{DVec2, DVec3}, mesh::MeshTag, platform::collections::HashMap, prelude::*, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use common::{Eye, Frame, Land, Loading, MapPos, Quality, Settings, Stage, geo::{self, Tile}, world::{Airport, Building, Canopy, GROUND_ZOOM, Heights, Job, Photo, airports}};
use look::{HALFWAY, Paints, Pavement, Reach, With};
pub use field::resting;
use std::{sync::Arc, time::Instant};

pub struct SceneryPlugin;
impl Plugin for SceneryPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((look::LookPlugin, rays::RayPlugin, grass::GrassPlugin, greens::GreensPlugin)).init_resource::<mirror::Mirror>().add_observer(traffic::turn).add_observer(puff::turn).add_systems(Startup, mirror::hang).init_resource::<Scenery>().init_resource::<Reach>().init_resource::<parked::Fleet>().init_resource::<traffic::Busy>().init_resource::<puff::Smoke>().init_resource::<bridge::Bridges>().init_resource::<roads::Roads>()
            .add_observer(afresh).add_observer(mark).init_resource::<life::Life>().init_resource::<landmark::Landmarks>()
            .add_systems(Update, ((cab::sit, cab::furnish, cab::open, traffic::fly).chain(), puff::kick, puff::burn, bridge::reach.run_if(common::replay::live)).chain().in_set(Frame::Camera)).add_systems(Update, (puff::drift, traffic::shine, cab::show).in_set(Frame::View))
            .add_systems(Update, (fields, houses, woods, copse, sock::blow, parked::dress, (parked::shine, parked::flood), (roads::lay, roads::drive, roads::park, life::waters, life::sail, life::herds, life::birds, life::folk, landmark::raise, landmark::turn).chain(), look::follow, report.run_if(in_state(Stage::Loading))).chain().run_if(resource_exists::<Land>).in_set(Frame::View))
            .add_systems(Update, mirror::look.after(look::follow).run_if(resource_exists::<Land>).in_set(Frame::View))
            .add_systems(Update, make_room.in_set(Frame::View))
            .init_resource::<crew::Crew>().add_systems(OnEnter(Stage::Loading), crew::dismiss).add_systems(OnEnter(Stage::Menu), crew::dismiss).add_systems(Update, (crew::work.run_if(common::replay::live).after(bridge::reach).in_set(Frame::Camera), crew::pose.in_set(Frame::View)).run_if(in_state(Stage::Flying)))
            .add_systems(OnEnter(Stage::Loading), |mut s: ResMut<Scenery>| s.since = None);
    }
}

/// Taken away for the player.
#[derive(Component)] struct Aside;
/// The aircraft parked on the gate the player starts from gives way, and with it what stood under its wings and before its nose.
fn make_room(setup: Res<common::Setup>, stage: Res<State<Stage>>, time: Res<Time<Real>>, mut wait: Local<f32>, mut commands: Commands, mut there: Query<(Entity, &Name, &parked::Parked, &MapPos, &mut Visibility, Has<Aside>)>) {
    *wait -= time.delta_secs(); if *wait > 0.0 && !stage.is_changed() { return } *wait = 0.3;
    let place = match &setup.start { common::Start::Stand { airport, stand } if *stage.get() != Stage::Menu => airports().iter().find(|a| a.icao == *airport).and_then(|a| a.places().get(*stand).map(|s| (s.lat, s.lon, s.heading, a.elevation_m))), _ => None };
    let spot = place.map(|(lat, lon, h, high)| (geo::to_map(lat, lon, high), geo::attitude(lat, lon, h, 0.0, 0.0).inverse()));
    for (e, name, what, at, mut seen, away) in &mut there {
        if name.as_str() != "parked aircraft" { continue }
        let gone = spot.is_some_and(|(p, turn)| { let d = turn * (at.0 - p); let (side, along) = (d.x.abs(), d.z.abs()); if what.0.starts_with("parked/") { side.hypot(along) < 26.0 } else { what.0.starts_with("ramp/") && side < 20.5 && along < 32.0 } });
        if gone != away { *seen = if gone { Visibility::Hidden } else { Visibility::Inherited }; if gone { commands.entity(e).try_insert(Aside); } else { commands.entity(e).try_remove::<Aside>(); } }
    }
}

/// What stands was built for the old map frame, and much of it knows its place by more than its entity. It all comes back within seconds, from memory.
fn afresh(_: On<common::Moved>, old: Query<Entity, bevy::prelude::With<Ours>>, mut commands: Commands, mut s: ResMut<Scenery>, mut life: ResMut<life::Life>, mut roads: ResMut<roads::Roads>, mut marks: ResMut<landmark::Landmarks>, mut busy: ResMut<traffic::Busy>, mut bridges: ResMut<bridge::Bridges>, mut lawns: ResMut<grass::Lawns>, mut traffic: ResMut<common::Traffic>) {
    for e in &old { commands.entity(e).try_despawn(); }
    *s = Scenery { since: s.since, ..default() }; *life = default(); *roads = default(); *marks = default(); *busy = default(); *bridges = default(); *lawns = default(); *traffic = default();
}
/// Marks what `afresh` clears away: everything this part of the game puts on the map.
#[derive(Component)] pub(crate) struct Ours;
fn mark(new: On<Add<MapPos>>, theirs: Query<(), bevy::prelude::With<common::Steady>>, mut commands: Commands) { if !theirs.contains(new.entity) { commands.entity(new.entity).try_insert(Ours); } }

/// How far airfields and buildings are drawn; tiles are let go a little further out. Buildings lose their balconies beyond `PLAIN`.
const FIELDS: f64 = 14_000.0; const HOUSES: f64 = 6_000.0; const PLAIN: f32 = 1_300.0; const HOUSE_ZOOM: u8 = 15;
/// Scenery waits its turn behind ground at the same distance.
const LATER: f32 = 300.0;

/// Something on its way: downloads, then work on another thread, then entities.
enum Step<J, M> { Asked(J), Making(Task<M>), Up(Vec<Entity>), Empty }
impl<J, M> Step<J, M> { fn ready(&self) -> bool { matches!(self, Step::Up(_) | Step::Empty) } fn making(&self) -> bool { matches!(self, Step::Making(_)) } }
type Houses = Step<(Job<Vec<Building>>, Job<Photo>), house::Made>;
struct Woods { jobs: (Job<Canopy>, Job<Heights>, Job<Photo>), houses: Vec<Job<Vec<Building>>> }
struct Grove { step: Step<Woods, wood::Made>, centre: DVec3, trees: Vec<wood::Tree>, /// Cattle on its meadows.
    herd: Vec<wood::Beast>, /// Near enough for its trees to throw shadows.
    shady: bool }
/// What is being brought in or already stands.
#[derive(Resource, Default)] pub struct Scenery { fields: HashMap<usize, Step<Vec<(Job<Heights>, Job<Photo>)>, field::Made>>, houses: HashMap<Tile, Houses>, woods: HashMap<Tile, Grove>, /// Tree models near the camera.
    close: HashMap<(Tile, u32), Entity>, copse_at: DVec3, since: Option<Instant> }
impl Scenery {
    /// Nothing within the drawn distance is still on its way.
    pub fn settled(&self) -> bool { !(self.houses.is_empty() && self.woods.is_empty()) && self.fields.values().all(Step::ready) && self.houses.values().all(Step::ready) && self.woods.values().all(|w| w.step.ready()) }
    pub fn trees(&self) -> usize { self.woods.values().map(|w| w.trees.len()).sum() }
    pub fn models(&self) -> usize { self.close.len() }
}

/// Every tile whose nearest edge is within `reach`, with that distance.
fn around(eye: DVec3, zoom: u8, reach: f64) -> Vec<(Tile, f64)> {
    let (lat, lon, _) = geo::from_map(eye); let (x, y) = Tile::units(lat, lon, zoom); let width = Tile::at(lat, lon, zoom).width(); let n = (reach / width).ceil() as i64; let mut out = vec![];
    for j in -n..=n { for i in -n..=n { let (tx, ty) = (x.floor() as i64 + i, y.floor() as i64 + j); if tx < 0 || ty < 0 { continue }
        let gap = |p: f64, t: i64| (t as f64 - p).max(p - t as f64 - 1.0).max(0.0); let d = DVec2::new(gap(x, tx), gap(y, ty)).length() * width; if d < reach { out.push((Tile { z: zoom, x: tx as u32, y: ty as u32 }, d)) } } }
    out
}
fn away(t: Tile, eye: (f64, f64)) -> f64 { let (x, y) = Tile::units(eye.0, eye.1, t.z); let gap = |p: f64, t: u32| (t as f64 - p).max(p - t as f64 - 1.0).max(0.0); DVec2::new(gap(x, t.x), gap(y, t.y)).length() * t.width() }
fn got<T>(j: &Job<T>) -> Option<Option<Arc<T>>> { j.poll().map(Result::ok) }
/// The result of a task, once.
fn done<J, M>(s: &mut Step<J, M>) -> Option<M> { let Step::Making(t) = s else { return None }; block_on(poll_once(t)) }
fn drop_all(commands: &mut Commands, e: &[Entity]) { for &e in e { commands.entity(e).try_despawn(); } }

fn fields(mut s: ResMut<Scenery>, eye: Res<Eye>, land: Res<Land>, paints: Res<Paints>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut skins: ResMut<Assets<With<Pavement>>>, mut images: ResMut<Assets<Image>>, mirror: Res<mirror::Mirror>) {
    let (lat, lon, _) = geo::from_map(eye.pos);
    for (k, a) in airports().iter().enumerate() {
        let d = geo::distance_bearing((lat, lon), (a.lat, a.lon)).0;
        if d > FIELDS * 1.25 { if let Some(Step::Up(e)) = s.fields.remove(&k) { drop_all(&mut commands, &e) } continue }
        if d < FIELDS && !s.fields.contains_key(&k) { let jobs = field::tiles(a).into_iter().map(|t| (land.heights(t, d as f32), land.photo(t, 1, d as f32))).collect(); s.fields.insert(k, Step::Asked(jobs)); }
        let Some(step) = s.fields.get_mut(&k) else { continue };
        if let Step::Asked(jobs) = step {
            for (h, p) in jobs.iter() { h.priority(d as f32); p.priority(d as f32) }
            if !jobs.iter().all(|(h, p)| h.poll().is_some() && p.poll().is_some()) { continue }
            let (h, p): (Vec<_>, Vec<_>) = jobs.iter().map(|(h, p)| (got(h).flatten(), got(p).flatten())).unzip(); let (h, p): (Vec<_>, Vec<_>) = (h.into_iter().flatten().collect(), p.into_iter().flatten().collect());
            if h.is_empty() { warn!("no ground for {}; it stays unpaved", a.icao); *step = Step::Empty; continue }
            *step = Step::Making(AsyncComputeTaskPool::get().spawn(async move { field::build(a, h, &p) })); continue
        }
        let Some(m) = done(step) else { continue }; let at = MapPos(m.centre); let mut e = vec![];
        let (floods, lit) = match &m.lit { None => default(), Some(l) => { let i = Image::new(bevy::render::render_resource::Extent3d { width: l.size.x, height: l.size.y, depth_or_array_layers: 1 }, bevy::render::render_resource::TextureDimension::D2, l.lux.clone(), bevy::render::render_resource::TextureFormat::Rg16Float, bevy::asset::RenderAssetUsages::RENDER_WORLD); (look::Floods { frame: { let w = l.size.as_vec2() * field::Light::STEP; Vec4::new(l.corner.x, l.corner.y, 1.0 / w.x, 1.0 / w.y) }, near: 1e6, on: 1.0, ..default() }, images.add(i)) } };
        if !m.ground.is_empty() { let skin = skins.add(With { base: StandardMaterial::default(), extension: Pavement { look: look::Look { altitude: a.elevation_m as f32, ..default() }, stuff: paints.stuff.clone(), relief: paints.relief.clone(), pool: default(), mirror: mirror.picture.clone(), floods, lit } }); e.push(commands.spawn((Name::new(format!("{} pavement", a.icao)), Mesh3d(meshes.add(m.ground.mesh())), MeshMaterial3d(skin), NotShadowCaster, at)).id()) }
        if !m.marks.is_empty() { e.push(commands.spawn((Name::new("oil and rubber"), Mesh3d(meshes.add(m.marks.mesh())), MeshMaterial3d(paints.marks.clone()), NotShadowCaster, VisibilityRange::abrupt(0.0, 12_000.0), at)).id()) }
        if !m.lamps.is_empty() { e.push(commands.spawn((Name::new("runway lamps"), Mesh3d(meshes.add(m.lamps.mesh())), MeshMaterial3d(paints.lamps.clone()), NotShadowCaster, common::mirrored(), at)).id()) }
        if !m.posts.is_empty() { e.push(commands.spawn((Name::new("lamp posts"), Mesh3d(meshes.add(m.posts.mesh())), MeshMaterial3d(paints.plain.clone()), common::mirrored(), VisibilityRange::abrupt(0.0, 4_000.0), at)).id()) }
        if !m.signs.is_empty() { e.push(commands.spawn((Name::new("taxiway signs"), Mesh3d(meshes.add(m.signs.mesh())), MeshMaterial3d(paints.signs.clone()), NotShadowCaster, common::mirrored(), VisibilityRange::abrupt(0.0, 3_000.0), at)).id()) }
        e.extend(m.socks.iter().map(|foot| sock::raise(&mut commands, &mut meshes, &paints, m.centre + foot.as_dvec3()))); 
        e.extend(m.floods.iter().map(|(at, turn)| commands.spawn((Name::new("apron light"), parked::Flood, common::mirrored(), SpotLight { color: Color::srgb(1.0, 0.87, 0.70), intensity: 0.0, range: 130.0, radius: 0.4, outer_angle: 1.15, inner_angle: 0.55, ..default() }, Visibility::Hidden, MapPos(m.centre + at.as_dvec3()), Transform::from_rotation(*turn))).id()));
        e.extend(m.parked.iter().map(|(kind, at, turn)| commands.spawn((Name::new("parked aircraft"), parked::Parked(kind.clone()), MapPos(m.centre + at.as_dvec3()), Transform::from_rotation(*turn))).id())); *step = Step::Up(e);
    }
}

fn houses(mut s: ResMut<Scenery>, eye: Res<Eye>, land: Res<Land>, paints: Res<Paints>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let here = geo::from_map(eye.pos); let here = (here.0, here.1);
    s.houses.retain(|t, step| { let keep = away(*t, here) < HOUSES * 1.2; if !keep && let Step::Up(e) = step { drop_all(&mut commands, e) } keep });
    for (t, d) in around(eye.pos, HOUSE_ZOOM, HOUSES) { let d = d as f32 + LATER; match s.houses.get(&t) { None => { s.houses.insert(t, Step::Asked((land.buildings(t, d), land.photo(t, 1, d)))); } Some(Step::Asked((b, p))) => { b.priority(d); p.priority(d) } _ => () } }
    let mut busy = s.houses.values().filter(|h| h.making()).count(); let mut placed = 0;
    for (&t, step) in s.houses.iter_mut() {
        if let Step::Asked((b, p)) = step {
            let (Some(b), Some(p)) = (got(b), got(p)) else { continue }; let Some(b) = b.filter(|b| !b.is_empty()) else { *step = Step::Empty; continue }; if busy >= 2 { continue }
            busy += 1; *step = Step::Making(AsyncComputeTaskPool::get().spawn(async move { house::build(t, &b, p.as_deref()) })); continue
        }
        // One tile a frame, so that the picture never stutters.
        if placed > 0 { continue } let Some(m) = done(step) else { continue }; placed += 1; let mut e = vec![];
        for (sheet, range) in [(m.near, VisibilityRange::abrupt(0.0, PLAIN)), (m.far, VisibilityRange::abrupt(PLAIN, 1e6))] { if !sheet.is_empty() { e.push(commands.spawn((Name::new("houses"), Mesh3d(meshes.add(sheet.mesh())), MeshMaterial3d(paints.house.clone()), common::mirrored(), VisibilityRange { use_aabb: true, ..range }, MapPos(m.centre))).id()) } }
        *step = Step::Up(e);
    }
}

fn woods(mut s: ResMut<Scenery>, eye: Res<Eye>, land: Res<Land>, settings: Res<Settings>, mut reach: ResMut<Reach>, paints: Res<Paints>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    reach.set_if_neq(match settings.trees { Quality::Low => Reach { near: 25.0, far: 1_800.0 }, Quality::Medium => Reach { near: 45.0, far: 2_800.0 }, Quality::High => Reach { near: 70.0, far: 4_200.0 }, Quality::Ultra => Reach { near: 110.0, far: 6_000.0 } });
    let far = reach.far as f64; let here = geo::from_map(eye.pos); let here = (here.0, here.1);
    s.woods.retain(|t, g| { let keep = away(*t, here) < far * 1.15; if !keep && let Step::Up(e) = &g.step { drop_all(&mut commands, e) } keep });
    for (t, d) in around(eye.pos, GROUND_ZOOM, far) { let d = d as f32 + LATER; match s.woods.get(&t).map(|g| &g.step) {
        None => {
            // Houses that stand here may be listed under a neighbour.
            let mut near: Vec<_> = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().map(|&(u, v)| { let (lat, lon) = t.lat_lon(u, v); Tile::at(lat, lon, HOUSE_ZOOM) }).collect(); near.sort_by_key(|t| (t.x, t.y)); near.dedup();
            let step = Step::Asked(Woods { jobs: (land.canopy(t, d), land.heights(t, d), land.photo(t, 0, d)), houses: near.into_iter().map(|t| land.buildings(t, d)).collect() }); s.woods.insert(t, Grove { step, centre: DVec3::ZERO, trees: vec![], herd: vec![], shady: true });
        }
        Some(Step::Asked(w)) => { w.jobs.0.priority(d); w.jobs.1.priority(d); w.jobs.2.priority(d); for h in &w.houses { h.priority(d) } } _ => () } }
    let mut busy = s.woods.values().filter(|g| g.step.making()).count(); let mut placed = 0;
    for (&t, g) in s.woods.iter_mut() {
        // Shadows of single trees cannot be told apart from far away, and drawing them four times over is dear.
        if let Step::Up(e) = &g.step { let shady = away(t, here) < if g.shady { 1_700.0 } else { 1_500.0 }; if shady != g.shady { g.shady = shady; for &e in e { if shady { commands.entity(e).remove::<NotShadowCaster>(); } else { commands.entity(e).insert(NotShadowCaster); } } } continue }
        if let Step::Asked(w) = &g.step {
            let (Some(c), Some(h), Some(p)) = (got(&w.jobs.0), got(&w.jobs.1), got(&w.jobs.2)) else { continue }; if w.houses.iter().any(|h| h.poll().is_none()) { continue }
            let (Some(c), Some(h)) = (c, h) else { g.step = Step::Empty; continue }; if busy >= 3 { continue } let houses: Vec<_> = w.houses.iter().filter_map(|h| got(h).flatten()).collect();
            busy += 1; g.step = Step::Making(AsyncComputeTaskPool::get().spawn(async move {
                let (lat, lon) = t.lat_lon(0.5, 0.5); let fields: Vec<&Airport> = airports().iter().filter(|a| geo::distance_bearing((lat, lon), (a.lat, a.lon)).0 < 4_000.0).collect(); wood::build(t, &c, &h, p.as_deref(), &houses, &fields)
            })); continue
        }
        if placed > 1 { continue } let Some(m) = done(&mut g.step) else { continue }; placed += 1; g.centre = m.centre; g.herd = m.herd; if m.trees.is_empty() { g.step = Step::Empty; continue }
        let bounds = Aabb { center: m.middle.into(), half_extents: m.half.into() }; let mut e = vec![];
        for (k, half) in m.halves.into_iter().enumerate() { if half.is_empty() { continue }
            let end = reach.far * if k == 0 { 1.0 } else { HALFWAY } + 350.0; e.push(commands.spawn((Name::new("trees"), Mesh3d(meshes.add(half.mesh())), MeshMaterial3d(paints.crowns[k].clone()), bounds, NoAutoAabb, VisibilityRange { use_aabb: true, ..VisibilityRange::abrupt(0.0, end) }, MapPos(m.centre))).id()) }
        g.centre = m.centre; g.trees = m.trees; g.step = Step::Up(e);
    }
    if placed > 0 { s.copse_at = DVec3::splat(f64::MAX) }
}

/// Stands real models around the camera, renewed whenever it has moved a few metres.
fn copse(mut s: ResMut<Scenery>, eye: Res<Eye>, reach: Res<Reach>, paints: Res<Paints>, mut commands: Commands) {
    const STEP: f64 = 8.0; if eye.pos.distance(s.copse_at) < STEP { return } s.copse_at = eye.pos; let radius = reach.near + STEP as f32 + 12.0; let s = &mut *s; let mut want = HashMap::new();
    for (&t, g) in &s.woods { let from = (eye.pos - g.centre).as_vec3(); if g.trees.is_empty() || from.length() > 450.0 + radius { continue }
        for (k, tree) in g.trees.iter().enumerate() { if (tree.at + Vec3::Y * tree.tall * 0.5).distance_squared(from) < radius * radius { want.insert((t, k as u32), (*tree, g.centre)); } } }
    s.close.retain(|k, e| { let keep = want.remove(k).is_some(); if !keep { commands.entity(*e).try_despawn(); } keep });
    for (k, (t, centre)) in want {
        let tag = t.tint as u32 | ((t.luck * 15.0).round() as u32) << 16 | (t.altitude.clamp(0.0, 4095.0) as u32) << 20; let wide = t.tall * t.wide;
        let e = commands.spawn((Mesh3d(paints.models[t.kind].clone()), MeshMaterial3d(paints.leaf.clone()), MeshTag::new(tag), Transform::from_rotation(Quat::from_rotation_y(t.luck * 137.0)).with_scale(Vec3::new(wide, t.tall, wide)), MapPos(centre + t.at.as_dvec3()))).id(); s.close.insert(k, e);
    }
}

/// The flight may begin once everything within sight of the wheels stands. A slow network must not keep the pilot on the ground for ever.
fn report(mut s: ResMut<Scenery>, eye: Res<Eye>, mut loading: ResMut<Loading>) {
    const NEAR: f64 = 800.0; const PATIENCE: f32 = 40.0; let since = *s.since.get_or_insert_with(Instant::now); let here = geo::from_map(eye.pos); let here = (here.0, here.1);
    let close = |k: usize| { let a = &airports()[k]; geo::distance_bearing(here, (a.lat, a.lon)).0 < 4_000.0 };
    let parts: Vec<bool> = s.fields.iter().filter(|(k, _)| close(**k)).map(|(_, f)| f.ready()).chain(s.houses.iter().filter(|(t, _)| away(**t, here) < NEAR).map(|(_, h)| h.ready())).chain(s.woods.iter().filter(|(t, _)| away(**t, here) < NEAR).map(|(_, w)| w.step.ready())).collect();
    let up = parts.iter().filter(|p| **p).count(); let late = since.elapsed().as_secs_f32() > PATIENCE;
    let share = if late || (up == parts.len() && !parts.is_empty()) { 1.0 } else { up as f32 / parts.len().max(1) as f32 * 0.99 }; loading.report("scenery", share, format!("airfields, villages and woods {up} of {}", parts.len()));
}

#[cfg(test)]
mod place_tests {
    use super::*;
    /// Builds everything that stands round a place, without a window, and says what takes long or grows large. PLACE="46.17,6.06" picks another place. Needs the network the first time.
    #[test] fn a_place_is_built_within_reason() {
        let p: Vec<f64> = std::env::var("PLACE").unwrap_or("46.17,6.06".into()).split(',').map(|v| v.parse().unwrap()).collect(); let w = common::world::World::open(&common::sim::cache(), false); let eye = geo::to_map(p[0], p[1], 1_070.0);
        fn wait<T>(j: common::world::Job<T>, what: &str) -> Option<Arc<T>> { let t = Instant::now(); loop { if let Some(r) = j.poll() { return r.map_err(|e| println!("{what}: {}", e.chars().take(140).collect::<String>())).ok() } if t.elapsed().as_secs() > 25 { println!("{what}: did not come"); return None } std::thread::sleep(std::time::Duration::from_millis(3)) } }
        let mut slow = vec![]; let mut told = |what: String, t: Instant, size: usize| { let ms = t.elapsed().as_millis(); if ms > 800 || size > 300_000 { println!("{what}: {ms} ms, {size}") } if ms > 15_000 || size > 6_000_000 { slow.push(what) } };
        for (t, _) in around(eye, roads::ZOOM, roads::REACH) { println!("roads {t:?}"); if let Some(s) = wait(w.streets(t, 0.0), "streets") { let b = Instant::now(); let n = roads::build(t, &s, &w); told(format!("roads {t:?} of {} ways", s.ways.len()), b, n.size()) } }
        for (t, _) in around(eye, life::WATER_ZOOM, life::SHORE) { println!("water {t:?}"); if let Some(s) = wait(w.water(t, 0.0), "water") { let b = Instant::now(); told(format!("water {t:?}"), b, life::ponds(&s)) } }
        for (t, _) in around(eye, HOUSE_ZOOM, 3_500.0) { println!("houses {t:?}"); if let Some(s) = wait(w.buildings(t, 0.0), "buildings") { let b = Instant::now(); let m = house::build(t, &s, None); told(format!("houses {t:?} of {}", s.len()), b, m.near.tri.len()) } }
        assert!(slow.is_empty(), "{slow:?}");
    }
}
