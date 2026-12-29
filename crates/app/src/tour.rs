//! The whole simulator, drawn without a window: one flight from the runway into the mountains, with a picture at each step.
use bevy::prelude::*;
use common::{shot::Snap, *};
use pilot::{Cameras, ViewKind};

/// Follows the first of the other aircraft for which this holds: from where (right, up, back, metres), and how wide the view is.
#[derive(Resource)] struct Watch { which: fn(&Other) -> bool, from: bevy::math::DVec3, fov: f32, id: Option<u32> }
/// Looks from one place to another: latitude, longitude, and metres above the ground.
#[derive(Resource)] struct Look([f64; 3], [f64; 3], f32);
fn watch(l: Option<Res<Look>>, land: Option<Res<Land>>, w: Option<ResMut<Watch>>, traffic: Res<Traffic>, mut eye: ResMut<Eye>) {
    if let (Some(l), Some(land)) = (l, land) { use bevy::math::DQuat; let at = |p: [f64; 3]| geo::to_map(p[0], p[1], land.ground(p[0], p[1]).height + p[2]); let (pos, to) = (at(l.0), at(l.1)); let level = geo::level(l.0[0], l.0[1]); let d = level.inverse() * (to - pos); *eye = Eye { pos, rot: (level * DQuat::from_rotation_y(-d.x.atan2(-d.z)) * DQuat::from_rotation_x(d.y.atan2(d.x.hypot(d.z)))).normalize(), fov: l.2, inside: false, cut: eye.cut }; return }
    let Some(mut w) = w else { return }; let Some(o) = traffic.planes.iter().find(|o| w.id == Some(o.id)).or_else(|| traffic.planes.iter().find(|o| (w.which)(o))) else { return }; let cut = w.id.replace(o.id) != Some(o.id);
    use bevy::math::DQuat; let (lat, lon, _) = geo::from_map(o.pos); let level = geo::level(lat, lon); let f = level.inverse() * (o.rot * bevy::math::DVec3::NEG_Z); let around = level * DQuat::from_rotation_y(-f.x.atan2(-f.z)); let d = around.inverse() * (around * -w.from);
    *eye = Eye { pos: o.pos + around * w.from, rot: (around * DQuat::from_rotation_y(-d.x.atan2(-d.z)) * DQuat::from_rotation_x(d.y.atan2(d.x.hypot(d.z)))).normalize(), fov: w.fov, inside: false, cut: cut || eye.cut };
}
/// Goes to the nearest thing of this name and looks at it: metres back, metres up, and how wide the view is.
#[derive(Resource)] struct Spy(&'static str, f64, f64, f32, Option<Entity>);
fn spy(spy: Option<ResMut<Spy>>, things: Query<(Entity, &Name, &MapPos, &Transform)>, mut eye: ResMut<Eye>, flight: Res<Flight>) {
    let Some(mut s) = spy else { return }; let name = s.0; let found = s.4.and_then(|e| things.get(e).ok()).or_else(|| things.iter().filter(|t| t.1.as_str() == name && t.2.0.distance(flight.pos) > 15.0).min_by(|a, b| a.2.0.distance_squared(flight.pos).total_cmp(&b.2.0.distance_squared(flight.pos)))); let Some((e, _, at, turn)) = found else { let mut all: std::collections::BTreeMap<&str, u32> = default(); for t in &things { *all.entry(t.1.as_str()).or_default() += 1 } warn_once!("no {name} among {all:?}"); return }; let cut = s.4 != Some(e); s.4 = Some(e);
    let level = geo::up_at(at.0); let f = (turn.rotation * Vec3::NEG_Z).as_dvec3(); let side = f.cross(level).normalize_or(bevy::math::DVec3::X); let f = level.cross(side).normalize(); let pos = at.0 + (f * 0.75 + side * 0.66) * s.1 + level * s.2; let look = Transform::default().looking_to((at.0 + level * 0.8 - pos).as_vec3(), level.as_vec3()).rotation; *eye = Eye { pos, rot: look.as_dquat(), fov: s.3, inside: false, cut: cut || eye.cut };
}
/// With STOCK set: once a second, how much geometry and how many pictures there are, and the largest ones that are new. For finding out what fills the memory.
fn stock(meshes: Res<Assets<Mesh>>, images: Res<Assets<Image>>, all: Query<Entity>, named: Query<(&Mesh3d, Option<&Name>, Option<&ChildOf>)>, mut known: Local<std::collections::HashSet<AssetId<Mesh>>>, mut next: Local<Option<std::time::Instant>>) {
    if next.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0) { return } *next = Some(std::time::Instant::now());
    let (mut n, mut fresh) = (0, vec![]); for (id, m) in meshes.iter() { let c = m.try_attribute(Mesh::ATTRIBUTE_POSITION).map_or(0, |a| a.len()); n += c; if known.insert(id) { fresh.push((c, id)) } } fresh.sort_by_key(|f| std::cmp::Reverse(f.0));
    let bytes: usize = images.iter().map(|(_, i)| i.data.as_ref().map_or(0, |d| d.len())).sum();
    println!("stock: {} meshes with {:.1} M corners, {} pictures {} MB, {} things; new {}: {:?}", meshes.len(), n as f64 / 1e6, images.len(), bytes / 1_000_000, all.iter().count(), fresh.len(), fresh.iter().take(3).map(|f| (f.0, named.iter().find(|q| q.0.id() == f.1).and_then(|q| q.1.map(|n| n.to_string())))).collect::<Vec<_>>());
}
/// `only` limits the tour to pictures whose name contains it.
/// A camera that stands beside the player's aircraft: from where and to where, metres right, ahead and up of it.
#[derive(Resource)] struct Beside([f64; 3], [f64; 3], f32);
fn beside(b: Option<Res<Beside>>, flight: Res<Flight>, mut eye: ResMut<Eye>) {
    let Some(b) = b else { return }; let at = |p: [f64; 3]| scenery::crew::beside(&flight.0, p[0], p[1], p[2]); let (from, to) = (at(b.0), at(b.1)); let up = geo::up_at(from); let d = (to - from).normalize(); let right = d.cross(up).normalize(); eye.pos = from; eye.rot = bevy::math::DQuat::from_mat3(&bevy::math::DMat3::from_cols(right, right.cross(d), -d)); eye.fov = b.2;
}
/// Drives the aircraft over the ground for a picture, as nobody sits at the controls: metres a second.
#[derive(Resource)] struct Taxi(f64);
fn taxi(t: Option<Res<Taxi>>, mut towed: ResMut<Towed>) { if let Some(t) = t { towed.0 = Some(sim::Tow { speed: t.0, steer: 0.0 }) } }
pub fn run(only: Option<String>) {
    let mut app = shot::app(1920, 1080);
    crate::parts(&mut app); if std::env::var_os("STOCK").is_some() { app.add_systems(Last, stock); } app.add_systems(Update, (watch, spy, beside, taxi).chain().after(Frame::Camera).before(Frame::Place));
    let look = |view: ViewKind| move |w: &mut World| w.resource_mut::<Cameras>().view = view;
    let begin = |start: Start| move |w: &mut World| { w.resource_mut::<Cameras>().view = ViewKind::Cockpit; w.resource_mut::<Setup>().start = start.clone(); w.resource_mut::<NextState<Stage>>().set(Stage::Loading) };
    // Another aircraft at an hour of a July day, UTC.
    let with = move |id: &'static str, hours: f64, start: Start| move |w: &mut World| { { let mut s = w.resource_mut::<Setup>(); s.aircraft = id.into(); s.livery = None } w.resource_mut::<Clock>().0 = sim::Clock { year: 2026, month: 7, day: 14, hours }; begin(start.clone())(w) };
    // The rest of the ground may arrive in flight, but not in a picture. Time stands still until it has.
    // An airliner at one of the stands that a boarding bridge is meant for, seen from ahead on its left.
    let gate = move |icao: &'static str, nth: usize| move |w: &mut World| {
        let a = common::world::airports().iter().find(|a| a.icao == icao).unwrap(); let near = |s: &common::world::Stand| a.bridges.iter().map(|b| geo::distance_bearing((s.lat, s.lon), b.1).0).fold(f64::MAX, f64::min); let all = a.places(); let mut some: Vec<usize> = (a.stands.len()..all.len()).collect(); if some.is_empty() { some = (0..all.len()).collect() } some.sort_by(|&i, &j| near(all[i]).total_cmp(&near(all[j])));
        w.insert_resource(Beside([-20.0, 42.0, 9.0], [-5.0, 12.0, 0.0], 60.0)); w.insert_resource(Weather::presets().remove(1)); with("a320", 9.0, Start::Stand { airport: icao.into(), stand: some[nth] })(w); w.resource_mut::<Setup>().cold = true; w.resource_mut::<Cameras>().view = ViewKind::Orbit };
    let flying = |w: &mut World| { if *w.resource::<State<Stage>>().get() != Stage::Flying { return false } let done = w.resource::<terrain::Ground>().settled(); w.resource_mut::<Paused>().0 = !done; done };
    let under = move |sky: usize, view: ViewKind, start: Start| move |w: &mut World| { w.insert_resource(Weather::presets().remove(sky)); with("c172p", 9.0, start.clone())(w); w.resource_mut::<Cameras>().view = view };
    let traffic = move |name: &'static str, hours: f64, which: fn(&Other) -> bool, from: (f64, f64, f64), fov: f32| Snap::new(name, move |w: &mut World| { with("c172p", hours, Start::Stand { airport: "LFLL".into(), stand: 5 })(w); w.resource_mut::<Cameras>().view = ViewKind::Orbit; w.remove_resource::<Look>(); w.insert_resource(Watch { which, from: from.into(), fov, id: None }) })
        .when(move |w: &mut World| flying(w) && w.resource::<Traffic>().planes.iter().any(which)).within(330).settle(24);
    let jets = move |name: &'static str, icao: &'static str, hours: f64, which: fn(&Other) -> bool, from: (f64, f64, f64), fov: f32| Snap::new(name, move |w: &mut World| { w.remove_resource::<Beside>(); w.remove_resource::<Look>(); w.insert_resource(Weather::presets().remove(1)); with("a320", hours, Start::Stand { airport: icao.into(), stand: 0 })(w); w.resource_mut::<Cameras>().view = ViewKind::Orbit; w.insert_resource(Watch { which, from: from.into(), fov, id: None }) })
        .when(move |w: &mut World| flying(w) && w.resource::<Traffic>().planes.iter().any(which)).within(330).settle(900);
    let also = move |name: &'static str, which: fn(&Other) -> bool, from: (f64, f64, f64), fov: f32| Snap::new(name, move |w: &mut World| w.insert_resource(Watch { which, from: from.into(), fov, id: None })).settle(300);
    let look_at = |a: [f64; 3], b: [f64; 3], fov: f32| move |w: &mut World| { w.remove_resource::<Spy>(); w.insert_resource(Look(a, b, fov)) }; let start = |lat: f64, lon: f64, alt_ft: f64, heading: f64| Start::Air { lat, lon, alt_ft, heading, kt: 100.0 };
    let snaps = if geo::here() == geo::Country::Netherlands { vec![
        Snap::new("tour/nl1-menu", |_| {}).settle(120),
        Snap::new("tour/nl2-canals", with("c172p", 9.0, start(52.3585, 4.9080, 1_250.0, 318.0))).when(flying).within(300).settle(150),
        Snap::new("tour/nl2b-canals-chase", look(ViewKind::Chase)).settle(90),
        Snap::new("tour/nl2c-canals-ring", look_at([52.3655, 4.8885, 190.0], [52.3745, 4.8850, 0.0], 55.0)).settle(200),
        Snap::new("tour/nl2d-canals-near", look_at([52.3692, 4.8868, 26.0], [52.3718, 4.8858, 6.0], 55.0)).settle(200),
        Snap::new("tour/nl2e-boat", |w: &mut World| { w.remove_resource::<Look>(); w.insert_resource(Spy("boat", 40.0, 14.0, 50.0, None)) }).settle(150),
        Snap::new("tour/nl2f-tower", look_at([52.3440, 4.9080, 120.0], [52.3360, 4.8880, 40.0], 50.0)).settle(200),
        Snap::new("tour/nl3-schiphol-stand", { let go = with("a320", 8.0, Start::Stand { airport: "EHAM".into(), stand: 0 }); move |w: &mut World| { w.remove_resource::<Look>(); w.remove_resource::<Spy>(); go(w) } }).when(flying).within(300).settle(200),
        Snap::new("tour/nl3b-schiphol-orbit", look(ViewKind::Orbit)).settle(90),
        Snap::new("tour/nl3c-schiphol-above", look_at([52.2985, 4.7760, 330.0], [52.3085, 4.7630, 0.0], 55.0)).settle(200),
        Snap::new("tour/nl3e-schiphol-pier", look_at([52.3098, 4.7690, 26.0], [52.3088, 4.7655, 8.0], 50.0)).settle(100),
        Snap::new("tour/nl3d-schiphol-tower", look_at([52.3110, 4.7690, 60.0], [52.3075, 4.7620, 30.0], 50.0)).settle(200),
        Snap::new("tour/nl8-wet-night", { let go = with("a320", 21.5, Start::Stand { airport: "EHAM".into(), stand: 0 }); move |w: &mut World| { w.remove_resource::<Look>(); w.insert_resource(Weather::presets().remove(7)); go(w) } }).when(flying).within(200).settle(200),
        Snap::new("tour/nl8b-wet-night-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/nl8c-wet-morning", { let go = with("a320", 4.6, Start::Stand { airport: "EHAM".into(), stand: 0 }); move |w: &mut World| go(w) }).when(flying).within(200).settle(120),
        Snap::new("tour/nl8d-wet-morning-orbit", |w: &mut World| { w.resource_mut::<Cameras>().view = ViewKind::Orbit }).settle(60),
        Snap::new("tour/nl8e-fair", |w: &mut World| w.insert_resource(Weather::presets().remove(1))).settle(60),
        Snap::new("tour/nl4-kinderdijk", with("dr400", 9.0, start(51.8935, 4.6290, 750.0, 145.0))).when(move |w: &mut World| { w.remove_resource::<Look>(); flying(w) }).within(300).settle(200),
        Snap::new("tour/nl4b-mills", look_at([51.8776, 4.6372, 14.0], [51.8803, 4.6420, 11.0], 45.0)).settle(200),
        Snap::new("tour/nl4c-mill", |w: &mut World| { w.remove_resource::<Look>(); w.insert_resource(Spy("mill", 48.0, 9.0, 45.0, None)) }).settle(150),
        Snap::new("tour/nl5-turbines", with("c172p", 9.0, start(52.3800, 5.2900, 900.0, 110.0))).when(move |w: &mut World| { w.remove_resource::<Spy>(); flying(w) }).within(300).settle(200),
        Snap::new("tour/nl6-night", { let go = with("dhc6", 20.7, start(52.3500, 4.9000, 1_500.0, 340.0)); go }).when(flying).within(300).settle(200),
        Snap::new("tour/nl7-schiphol-final", with("a320", 8.0, Start::Final { airport: "EHAM".into(), runway: "06".into(), nm: 1.5 })).when(flying).within(300).settle(200),
    ] } else { vec![
        Snap::new("tour/01-menu", |_| {}).settle(120),
        Snap::new("tour/61a-menu", |_| {}).settle(700),
        Snap::new("tour/61b-regions", |w: &mut World| w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Open(ui::act::Fold::Airfield))).settle(300),
        Snap::new("tour/61c-britain", |w: &mut World| { let i = ui::act::REGIONS.iter().position(|r| r.title.starts_with("Britain")).unwrap_or(0); w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Region(i)) }).settle(400),
        Snap::new("tour/02-courchevel-cockpit", begin(Start::Runway { airport: "LFLJ".into(), runway: "04".into() })).when(flying).within(150).settle(90),
        Snap::new("tour/02b-courchevel-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/03-courchevel-final", begin(Start::Final { airport: "LFLJ".into(), runway: "22".into(), nm: 1.0 })).when(flying).within(150).settle(90),
        Snap::new("tour/03b-courchevel-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/06-annecy-runway", begin(Start::Runway { airport: "LFLP".into(), runway: "22".into() })).when(flying).within(150).settle(90),
        Snap::new("tour/04-mont-blanc", begin(Start::Air { lat: 45.905, lon: 6.78, alt_ft: 11_500.0, heading: 140.0, kt: 100.0 })).when(flying).within(150).settle(90),
        Snap::new("tour/05-annecy", begin(Start::Air { lat: 45.83, lon: 6.21, alt_ft: 5_500.0, heading: 340.0, kt: 100.0 })).when(flying).within(150).settle(90),
        Snap::new("tour/05b-annecy-wing", look(ViewKind::WingLeft)).settle(60),
        Snap::new("tour/07-robin-cockpit", with("dr400", 8.0, Start::Runway { airport: "LFLP".into(), runway: "22".into() })).when(flying).within(150).settle(90),
        Snap::new("tour/07b-robin-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/07c-robin-air", with("dr400", 8.0, Start::Air { lat: 45.83, lon: 6.21, alt_ft: 5_500.0, heading: 160.0, kt: 100.0 })).when(flying).within(150).settle(90),
        Snap::new("tour/08-otter-cockpit", with("dhc6", 8.0, Start::Runway { airport: "LFLJ".into(), runway: "04".into() })).when(flying).within(150).settle(90),
        Snap::new("tour/08b-otter-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/08c-otter-chase", with("dhc6", 8.0, Start::Final { airport: "LFLJ".into(), runway: "22".into(), nm: 1.0 })).when(flying).within(150).settle(1),
        Snap::new("tour/08d-otter-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/09-night-runway", with("c172p", 20.6, Start::Runway { airport: "LFLP".into(), runway: "22".into() })).when(flying).within(150).settle(90),
        Snap::new("tour/09b-night-lights", |w| { w.write_message(Do(sim::Command::Light(sim::Light::Landing))); }).settle(60),
        Snap::new("tour/09c-night-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/09d-night-sunset", with("c172p", 19.55, Start::Air { lat: 45.83, lon: 6.21, alt_ft: 5_500.0, heading: 340.0, kt: 100.0 })).when(flying).within(150).settle(90),
        Snap::new("tour/09e-night-dusk", |w| { w.resource_mut::<Clock>().0.hours = 20.0 }).settle(60),
        Snap::new("tour/09f-night-dark", |w| { w.resource_mut::<Clock>().0.hours = 20.4 }).settle(60),
        Snap::new("tour/09g-night-late", |w| { w.resource_mut::<Clock>().0.hours = 22.5 }).settle(60),
        Snap::new("tour/10-path-cockpit", under(1, ViewKind::Cockpit, Start::Final { airport: "LFLP".into(), runway: "04".into(), nm: 3.0 })).when(flying).within(150).settle(90),
        Snap::new("tour/10b-path-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/11-rain-cockpit", under(6, ViewKind::Cockpit, Start::Air { lat: 45.83, lon: 6.21, alt_ft: 4_500.0, heading: 160.0, kt: 100.0 })).when(flying).within(150).settle(240),
        Snap::new("tour/11b-rain-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/12-snow-cockpit", under(5, ViewKind::Cockpit, Start::Runway { airport: "LFLJ".into(), runway: "04".into() })).when(flying).within(150).settle(120),
        Snap::new("tour/12b-snow-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/13-porter-cockpit", { let go = with("pc6", 8.0, Start::Runway { airport: "LFKX".into(), runway: "15".into() }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(1)); go(w) } }).when(flying).within(150).settle(150),
        Snap::new("tour/13b-porter-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/13c-porter-chase", with("pc6", 8.0, Start::Final { airport: "LFKX".into(), runway: "15".into(), nm: 1.0 })).when(flying).within(150).settle(90),
        Snap::new("tour/13d-porter-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/14-airliner-cockpit", with("a320", 8.0, Start::Runway { airport: "LFLP".into(), runway: "04".into() })).when(flying).within(200).settle(240),
        Snap::new("tour/36a-levers-idle", { let go = with("a320", 8.0, Start::Runway { airport: "LFLL".into(), runway: "35L".into() }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().turn_head(0.95, -0.72, 0.62) } }).when(flying).within(200).settle(200),
        Snap::new("tour/36b-levers-climb", |w: &mut World| { w.resource_mut::<Cameras>().turn_head(0.95, -0.72, 0.62); for c in [common::Command::ThrottleNotch(1), common::Command::Flaps(1)] { w.write_message(common::Do(c)); } }).settle(12),
        Snap::new("tour/36c-levers-toga", |w: &mut World| { for c in [common::Command::ThrottleTo(1.0), common::Command::Flaps(9)] { w.write_message(common::Do(c)); } }).settle(120),
        Snap::new("tour/36d-cockpit-toga", |w: &mut World| w.resource_mut::<Cameras>().look_ahead()).settle(60),
        Snap::new("tour/14b-airliner-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/14c-airliner-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/16-needles", { let go = with("c172p", 10.0, Start::Air { lat: 45.925, lon: 6.845, alt_ft: 10_500.0, heading: 135.0, kt: 95.0 }); move |w: &mut World| { go(w); *w.resource_mut::<common::Weather>() = common::Weather::presets().swap_remove(0) } }).when(flying).within(200).settle(20),
        Snap::new("tour/16-needles-chase", look(ViewKind::Chase)).settle(30),
        Snap::new("tour/17-aravis", { let go = with("c172p", 16.0, Start::Air { lat: 45.925, lon: 6.475, alt_ft: 7_800.0, heading: 75.0, kt: 95.0 }); move |w: &mut World| { go(w); *w.resource_mut::<common::Weather>() = common::Weather::presets().swap_remove(0) } }).when(flying).within(200).settle(20),
        Snap::new("tour/17-aravis-chase", look(ViewKind::Chase)).settle(30),
        Snap::new("tour/18-casse", { let go = with("c172p", 10.0, Start::Air { lat: 45.440, lon: 6.795, alt_ft: 11_500.0, heading: 150.0, kt: 95.0 }); move |w: &mut World| { go(w); *w.resource_mut::<common::Weather>() = common::Weather::presets().swap_remove(0) } }).when(flying).within(200).settle(20),
        Snap::new("tour/18-casse-chase", look(ViewKind::Chase)).settle(30),
        Snap::new("tour/15-lyon-stand", with("a320", 8.0, Start::Stand { airport: "LFLL".into(), stand: 0 })).when(flying).within(200).settle(200),
        Snap::new("tour/15-lyon-stand-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/15b-lyon-runway", with("a320", 8.0, Start::Runway { airport: "LFLL".into(), runway: "35L".into() })).when(flying).within(200).settle(200),
        Snap::new("tour/15c-lyon-final", { let go = with("a320", 8.0, Start::Final { airport: "LFLL".into(), runway: "35L".into(), nm: 4.0 }); move |w: &mut World| go(w) }).when(flying).within(200).settle(60),
        Snap::new("tour/15c-lyon-final-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/15d-lyon-above", { let go = with("c172p", 9.0, Start::Air { lat: 45.7165, lon: 5.0885, alt_ft: 1_900.0, heading: 310.0, kt: 95.0 }); move |w: &mut World| go(w) }).when(flying).within(200).settle(20),
        Snap::new("tour/15d-lyon-above-chase", look(ViewKind::Chase)).settle(30),
        traffic("tour/19-traffic-final", 8.0, |o| !o.on_ground && o.vel.y < -2.0, (-34.0, 4.0, -46.0), 38.0),
        traffic("tour/19b-traffic-touch", 8.0, |o| o.on_ground && o.vel.length() > 58.0, (-26.0, 3.0, 40.0), 45.0),
        traffic("tour/19c-traffic-taxi", 15.0, |o| o.on_ground && o.awake && (4.0..14.0).contains(&o.vel.length()), (30.0, 6.0, -44.0), 45.0),
        traffic("tour/19d-traffic-climb", 17.0, |o| !o.on_ground && o.vel.y > 5.0 && o.pos.y > 420.0, (40.0, -9.0, -30.0), 42.0),
        traffic("tour/19e-traffic-night", 20.7, |o| !o.on_ground && o.vel.y < -2.0 && o.pos.y < 330.0, (-20.0, 5.0, -90.0), 40.0),
        Snap::new("tour/21-lake", with("c172p", 9.0, Start::Air { lat: 45.875, lon: 6.150, alt_ft: 2_250.0, heading: 150.0, kt: 95.0 })).when(flying).within(200).settle(150),
        Snap::new("tour/21b-lake-chase", look(ViewKind::Chase)).settle(80),
        Snap::new("tour/21c-boat", |w: &mut World| w.insert_resource(Spy("boat", 34.0, 9.0, 45.0, None))).settle(150),
        Snap::new("tour/21d-boats", |w: &mut World| w.insert_resource(Spy("boat", 300.0, 90.0, 50.0, None))).settle(120),
        Snap::new("tour/21e-gulls", |w: &mut World| w.insert_resource(Spy("gull", 16.0, 3.0, 50.0, None))).settle(60),
        Snap::new("tour/21f-herd", |w: &mut World| w.insert_resource(Spy("animal", 22.0, 5.0, 50.0, None))).settle(200),
        Snap::new("tour/22-road", { let go = with("c172p", 9.0, Start::Stand { airport: "LFLL".into(), stand: 3 }); move |w: &mut World| { w.remove_resource::<Spy>(); go(w); w.insert_resource(Spy("car", 26.0, 8.0, 50.0, None)) } }).when(flying).within(200).settle(200),
        Snap::new("tour/22b-roads", |w: &mut World| w.insert_resource(Spy("car", 170.0, 75.0, 55.0, None))).settle(150),
        Snap::new("tour/22c-parking", |w: &mut World| w.insert_resource(Spy("standing car", 45.0, 16.0, 50.0, None))).settle(150),
        Snap::new("tour/22d-train", |w: &mut World| w.insert_resource(Spy("train", 95.0, 22.0, 50.0, None))).settle(150),
        Snap::new("tour/22e-somebody", |w: &mut World| w.insert_resource(Spy("somebody", 7.0, 1.4, 45.0, None))).settle(150),
        Snap::new("tour/22f-road-night", { let go = with("c172p", 20.6, Start::Stand { airport: "LFLL".into(), stand: 3 }); move |w: &mut World| { w.remove_resource::<Spy>(); go(w); w.insert_resource(Spy("car", 170.0, 60.0, 55.0, None)) } }).when(flying).within(200).settle(200),
        Snap::new("tour/23-terminal", { let go = with("c172p", 9.0, Start::Stand { airport: "LFLL".into(), stand: 3 }); move |w: &mut World| { w.remove_resource::<Spy>(); go(w); w.insert_resource(Look([45.7135, 5.0835, 230.0], [45.7185, 5.0775, 0.0], 52.0)) } }).when(flying).within(200).settle(200),
        Snap::new("tour/20-bridge", move |w: &mut World| { with("c172p", 8.5, Start::Stand { airport: "LFLL".into(), stand: 3 })(w); w.resource_mut::<Cameras>().view = ViewKind::Orbit; w.insert_resource(Look([45.71525, 5.07711, 11.0], [45.71581, 5.07768, 3.0], 48.0)) }).when(flying).within(200).settle(60),
        Snap::new("tour/20-bridge-b", |w: &mut World| { w.insert_resource(Look([45.7150, 5.0795, 30.0], [45.7159, 5.0780, 0.0], 50.0)) }).settle(60),
        Snap::new("tour/15e-lyon-night", { let go = with("a320", 20.6, Start::Stand { airport: "LFLL".into(), stand: 1 }); move |w: &mut World| go(w) }).when(flying).within(200).settle(200),
        Snap::new("tour/15e-lyon-night-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/25-sign", { let go = with("c172p", 9.0, Start::Stand { airport: "LFLL".into(), stand: 3 }); move |w: &mut World| { w.remove_resource::<Spy>(); go(w); let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let h = &a.holds[1]; let from = geo::offset(h.lat, h.lon, h.heading + 180.0, 24.0); let to = geo::offset(h.lat, h.lon, h.heading + 70.0, 30.0); w.insert_resource(Look([from.0, from.1, 2.6], [to.0, to.1, 0.5], 55.0)) } }).when(flying).within(200).settle(260),
        Snap::new("tour/24-wet-night", { let go = with("a320", 20.6, Start::Stand { airport: "LFLL".into(), stand: 1 }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(7)); go(w); w.resource_mut::<Cameras>().view = ViewKind::Orbit } }).when(flying).within(200).settle(200),
        Snap::new("tour/24a-wet-night-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/24b-wet-rain", |w: &mut World| w.insert_resource(Weather::presets().remove(6))).settle(150),
        Snap::new("tour/24c-wet-day", { let go = with("a320", 8.0, Start::Stand { airport: "LFLL".into(), stand: 1 }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(7)); go(w); w.resource_mut::<Clock>().0.hours = 8.0 } }).when(flying).within(200).settle(200),
        Snap::new("tour/24d-wet-orbit", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/24e-wet-runway", { let go = with("a320", 8.0, Start::Runway { airport: "LFLL".into(), runway: "35L".into() }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(7)); go(w) } }).when(flying).within(200).settle(200),
        Snap::new("tour/24f-wet-chase", look(ViewKind::Chase)).settle(60),
        // One map: the chart of all of it, flights far from both old countries, and the frame's zero moving in flight, before and after which the picture should be the same.
        Snap::new("tour/31a-chart", |w: &mut World| { w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Open(ui::act::Fold::Airfield)); w.resource_mut::<ui::act::Desk>().field = ui::chart::View { lat: 47.6, lon: 4.6, scale: 1_500.0 } }).settle(900),
        Snap::new("tour/31b-chart-alps", |w: &mut World| w.resource_mut::<ui::act::Desk>().field = ui::chart::View { lat: 45.9, lon: 6.2, scale: 320.0 }).settle(60),
        Snap::new("tour/31c-luxembourg", { let go = with("c172p", 9.0, Start::Air { lat: 49.56, lon: 6.12, alt_ft: 3_800.0, heading: 10.0, kt: 100.0 }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(1)); go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(200),
        Snap::new("tour/31d-high", { let go = with("a320", 9.0, Start::Air { lat: 48.4, lon: 5.6, alt_ft: 34_000.0, heading: 350.0, kt: 280.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(200),
        Snap::new("tour/31e-annecy", { let go = with("c172p", 16.0, Start::Air { lat: 45.85, lon: 6.17, alt_ft: 3_600.0, heading: 170.0, kt: 100.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/31f-moved", |w: &mut World| { w.resource_mut::<Paused>().0 = true; common::move_home(w, 46.7, 7.4) }).settle(3),
        Snap::new("tour/32a-ajaccio", { let go = with("c172p", 9.0, Start::Air { lat: 41.895, lon: 8.76, alt_ft: 2_200.0, heading: 35.0, kt: 100.0 }); move |w: &mut World| { w.resource_mut::<Paused>().0 = false; go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/32b-calvi", { let go = with("a320", 16.0, Start::Air { lat: 42.60, lon: 8.78, alt_ft: 2_500.0, heading: 175.0, kt: 170.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/32c-ouessant", { let go = with("c172p", 13.0, Start::Air { lat: 48.44, lon: -5.12, alt_ft: 1_800.0, heading: 40.0, kt: 100.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/33a-palma-stand", { let go = with("a320", 9.0, Start::Stand { airport: "LEPA".into(), stand: 0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/33b-palma", { let go = with("a320", 15.0, Start::Air { lat: 39.515, lon: 2.62, alt_ft: 2500.0, heading: 60.0, kt: 170.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/33c-soller", { let go = with("c172p", 10.0, Start::Air { lat: 39.815, lon: 2.66, alt_ft: 2200.0, heading: 120.0, kt: 100.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/33d-ibiza", { let go = with("c172p", 16.0, Start::Air { lat: 38.89, lon: 1.415, alt_ft: 1500.0, heading: 10.0, kt: 100.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/34a-zurich-stand", { let go = with("a320", 9.0, Start::Stand { airport: "LSZH".into(), stand: 0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/34b-matterhorn", { let go = with("pc6", 9.0, Start::Air { lat: 46.03, lon: 7.7, alt_ft: 12500.0, heading: 205.0, kt: 110.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/34c-sion", { let go = with("c172p", 14.0, Start::Air { lat: 46.205, lon: 7.25, alt_ft: 3200.0, heading: 65.0, kt: 100.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/34d-geneva", { let go = with("a320", 15.0, Start::Air { lat: 46.17, lon: 6.06, alt_ft: 3500.0, heading: 50.0, kt: 170.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/35a-nice-stand", { let go = with("a320", 9.0, Start::Stand { airport: "LFMN".into(), stand: 0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/35b-nice", { let go = with("a320", 16.0, Start::Air { lat: 43.63, lon: 7.27, alt_ft: 2000.0, heading: 280.0, kt: 170.0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/35c-paris-stand", { let go = with("a320", 10.0, Start::Stand { airport: "LFPG".into(), stand: 0 }); move |w: &mut World| { go(w); w.resource_mut::<Cameras>().view = ViewKind::Chase } }).when(flying).within(240).settle(300),
        Snap::new("tour/37a-above-lyon", |w: &mut World| { let i = common::world::airports().iter().position(|a| a.icao == "LFLL").unwrap(); w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Visit(i)); }).when(|w: &mut World| w.resource::<terrain::Ground>().settled()).within(200).settle(260),
        Snap::new("tour/37b-above-geneva", |w: &mut World| { let i = common::world::airports().iter().position(|a| a.icao == "LSGG").unwrap(); w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Visit(i)); }).when(|w: &mut World| w.resource::<terrain::Ground>().settled()).within(200).settle(260),
        Snap::new("tour/37c-above-schiphol", |w: &mut World| { let i = common::world::airports().iter().position(|a| a.icao == "EHAM").unwrap(); w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Visit(i)); }).when(|w: &mut World| w.resource::<terrain::Ground>().settled()).within(200).settle(260),
        Snap::new("tour/37d-above-picked", |w: &mut World| { let i = common::world::airports().iter().position(|a| a.icao == "LFLL").unwrap(); w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Visit(i)); w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Stand(4)); }).when(|w: &mut World| w.resource::<terrain::Ground>().settled()).within(200).settle(260),
        Snap::new("tour/37e-above-courchevel", |w: &mut World| { let i = common::world::airports().iter().position(|a| a.icao == "LFLJ").unwrap(); w.resource_mut::<ui::act::Acts>().0.push(ui::act::Act::Visit(i)); }).when(|w: &mut World| w.resource::<terrain::Ground>().settled()).within(200).settle(260),
        Snap::new("tour/38a-window", with("a320", 9.0, Start::Final { airport: "LFLL".into(), runway: "35L".into(), nm: 4.0 })).when(flying).within(240).settle(60),
        Snap::new("tour/38b-engineleft", look(ViewKind::EngineLeft)).settle(40),
        Snap::new("tour/38c-engineright", look(ViewKind::EngineRight)).settle(40),
        Snap::new("tour/38d-wingleft", look(ViewKind::WingLeft)).settle(40),
        Snap::new("tour/38e-wingright", look(ViewKind::WingRight)).settle(40),
        Snap::new("tour/38f-gear", look(ViewKind::Gear)).settle(40),
        Snap::new("tour/39a-window-cessna", with("c172p", 9.0, Start::Final { airport: "LFLP".into(), runway: "22".into(), nm: 2.0 })).when(flying).within(240).settle(60),
        Snap::new("tour/39b-engineleft", look(ViewKind::EngineLeft)).settle(40),
        Snap::new("tour/39c-engineright", look(ViewKind::EngineRight)).settle(40),
        Snap::new("tour/39d-wingleft", look(ViewKind::WingLeft)).settle(40),
        Snap::new("tour/39e-wingright", look(ViewKind::WingRight)).settle(40),
        Snap::new("tour/39f-gear", look(ViewKind::Gear)).settle(40),
        Snap::new("tour/40a-cloud-cockpit", { let go = with("a320", 9.0, Start::Air { lat: 45.70, lon: 5.08, alt_ft: 2_700.0, heading: 100.0, kt: 210.0 }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(2)); go(w) } }).when(flying).within(240).settle(150),
        Snap::new("tour/40b-cloud-wing", look(ViewKind::WingLeft)).settle(60),
        Snap::new("tour/40c-cloud-chase", look(ViewKind::Chase)).settle(60),
        Snap::new("tour/40d-cloud-cessna", { let go = with("c172p", 9.0, Start::Air { lat: 45.70, lon: 5.08, alt_ft: 2_700.0, heading: 100.0, kt: 100.0 }); move |w: &mut World| go(w) }).when(flying).within(240).settle(150),
        Snap::new("tour/41a-gate-lyon", move |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let near = |s: &common::world::Stand| a.bridges.iter().map(|b| geo::distance_bearing((s.lat, s.lon), b.1).0).fold(f64::MAX, f64::min); let all = a.places(); let stand = (a.stands.len()..all.len()).min_by(|&i, &j| near(all[i]).total_cmp(&near(all[j]))).unwrap(); println!("gate {} of {}", stand + 1, a.icao); w.insert_resource(Weather::presets().remove(1)); with("a320", 9.0, Start::Stand { airport: "LFLL".into(), stand })(w); w.resource_mut::<Setup>().cold = true; w.resource_mut::<Cameras>().view = ViewKind::Orbit }).when(flying).within(240).settle(200),
        Snap::new("tour/41b-gate-palma", move |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LEPA").unwrap(); let near = |s: &common::world::Stand| a.bridges.iter().map(|b| geo::distance_bearing((s.lat, s.lon), b.1).0).fold(f64::MAX, f64::min); let all = a.places(); let stand = (a.stands.len()..all.len()).min_by(|&i, &j| near(all[i]).total_cmp(&near(all[j]))).unwrap(); println!("gate {} of {}", stand + 1, a.icao); w.insert_resource(Weather::presets().remove(1)); with("a320", 9.0, Start::Stand { airport: "LEPA".into(), stand })(w); w.resource_mut::<Setup>().cold = true; w.resource_mut::<Cameras>().view = ViewKind::Orbit }).when(flying).within(240).settle(200),
        Snap::new("tour/41c-gate-nice", move |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFMN").unwrap(); let near = |s: &common::world::Stand| a.bridges.iter().map(|b| geo::distance_bearing((s.lat, s.lon), b.1).0).fold(f64::MAX, f64::min); let all = a.places(); let stand = (a.stands.len()..all.len()).min_by(|&i, &j| near(all[i]).total_cmp(&near(all[j]))).unwrap(); println!("gate {} of {}", stand + 1, a.icao); w.insert_resource(Weather::presets().remove(1)); with("a320", 9.0, Start::Stand { airport: "LFMN".into(), stand })(w); w.resource_mut::<Setup>().cold = false; w.resource_mut::<Cameras>().view = ViewKind::Chase }).when(flying).within(240).settle(200),
        Snap::new("tour/41d-gate-cockpit", |w: &mut World| { w.resource_mut::<Setup>().cold = false; w.resource_mut::<Cameras>().view = ViewKind::Cockpit }).settle(60),
        // The ground crew at a gate and, from an open stand, a push back in moments.
        Snap::new("tour/42a-crew-come", { let go = with("a320", 9.0, Start::Stand { airport: "LFLL".into(), stand: 5 }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(1)); go(w); w.resource_mut::<Setup>().cold = true; w.resource_mut::<Cameras>().view = ViewKind::Orbit; w.insert_resource(Beside([34.0, 34.0, 11.0], [4.0, 0.0, 0.0], 60.0)) } }).when(flying).within(240).settle(200),
        Snap::new("tour/42b-crew-asked", |w: &mut World| for id in ["crew-fuel-half", "crew-load", "crew-stairs", "crew-power"] { w.write_message(common::radio::Ask(id)); }).when(|w: &mut World| w.resource::<scenery::crew::Crew>().at_work() >= 5).within(200).settle(10),
        Snap::new("tour/42c-crew-right", |w: &mut World| w.insert_resource(Beside([30.0, -8.0, 5.0], [4.0, 4.0, -1.0], 60.0))).settle(30),
        Snap::new("tour/42d-crew-left", |w: &mut World| w.insert_resource(Beside([-26.0, 27.0, 5.0], [0.0, 10.0, -1.0], 55.0))).settle(30),
        Snap::new("tour/42e-tug", |w: &mut World| w.insert_resource(Beside([-9.0, 24.0, -1.4], [0.0, 16.0, -2.8], 50.0))).settle(30),
        Snap::new("tour/42f-above", |w: &mut World| w.insert_resource(Beside([0.0, -30.0, 70.0], [0.0, 0.0, 0.0], 60.0))).settle(30),
        Snap::new("tour/43-0", { let go = with("a320", 9.0, Start::Stand { airport: "LFLL".into(), stand: 5 }); move |w: &mut World| { w.insert_resource(Weather::presets().remove(1)); go(w); w.resource_mut::<Setup>().cold = true; w.resource_mut::<Cameras>().view = ViewKind::Orbit; w.insert_resource(Beside([24.0, 15.0, 1.0], [4.0, 14.0, -1.0], 55.0)) } }).when(flying).within(240).settle(200),
        Snap::new("tour/43a-push", |w: &mut World| { w.write_message(common::radio::Ask("crew-push-1")); w.write_message(common::radio::Ask("crew-push-1")); w.insert_resource(Beside([-22.0, 34.0, 4.0], [0.0, 12.0, -2.0], 50.0)) }).when(|w: &mut World| matches!(w.resource::<scenery::crew::Crew>().stage, scenery::crew::Stage::Brake)).within(200).settle(20),
        Snap::new("tour/43b-pushing", |w: &mut World| { w.write_message(common::Do(common::Command::ParkingBrake)); }).when(|w: &mut World| matches!(w.resource::<scenery::crew::Crew>().stage, scenery::crew::Stage::Pushing)).within(60).settle(1300),
        Snap::new("tour/43c-turned", |w: &mut World| w.insert_resource(Beside([0.0, 0.0, 85.0], [0.0, 1.0, 0.0], 60.0))).when(|w: &mut World| matches!(w.resource::<scenery::crew::Crew>().stage, scenery::crew::Stage::Halt)).within(200).settle(10),
        Snap::new("tour/43d-let-go", |w: &mut World| { w.write_message(common::Do(common::Command::ParkingBrake)); w.insert_resource(Beside([18.0, 40.0, 5.0], [0.0, 12.0, -2.0], 55.0)) }).when(|w: &mut World| matches!(w.resource::<scenery::crew::Crew>().stage, scenery::crew::Stage::Gone)).within(60).settle(240),
        Snap::new("tour/43e-bye", |w: &mut World| { w.remove_resource::<Beside>(); w.resource_mut::<Cameras>().view = ViewKind::Cockpit }).settle(900),
        Snap::new("tour/44a-bridge-there", move |w: &mut World| { w.insert_resource(Beside([-20.0, 42.0, 9.0], [-5.0, 12.0, 0.0], 60.0)); let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let near = |s: &common::world::Stand| a.bridges.iter().map(|b| geo::distance_bearing((s.lat, s.lon), b.1).0).fold(f64::MAX, f64::min); let all = a.places(); let stand = (a.stands.len()..all.len()).min_by(|&i, &j| near(all[i]).total_cmp(&near(all[j]))).unwrap(); w.insert_resource(Weather::presets().remove(1)); with("a320", 9.0, Start::Stand { airport: "LFLL".into(), stand })(w); w.resource_mut::<Setup>().cold = true; w.resource_mut::<Cameras>().view = ViewKind::Orbit }).when(flying).within(240).settle(900),
        Snap::new("tour/44b-bridge-away", |w: &mut World| { w.write_message(common::radio::Ask("crew-bridge")); }).settle(1500),
        Snap::new("tour/44c-bridge-back", |w: &mut World| { w.write_message(common::radio::Ask("crew-bridge")); }).settle(1500),
        Snap::new("tour/45a-lift", { let go = with("a320", 9.0, Start::Stand { airport: "LFLL".into(), stand: 5 }); move |w: &mut World| { go(w); w.resource_mut::<Setup>().cold = true; w.resource_mut::<Cameras>().view = ViewKind::Orbit; w.insert_resource(Beside([19.0, 32.0, 2.5], [6.0, 14.0, 0.0], 45.0)) } }).when(flying).within(240).settle(100),
        Snap::new("tour/45b-lift-up", |w: &mut World| { w.write_message(common::radio::Ask("crew-load")); }).when(|w: &mut World| w.resource::<scenery::crew::Crew>().at_work() >= 3).within(200).settle(10),
        Snap::new("tour/45c-back-off", |w: &mut World| { w.write_message(common::radio::Ask("crew-clear")); w.write_message(common::Do(common::Command::ParkingBrake)); w.write_message(common::Do(common::Command::Chocks(false))); }).when(|w: &mut World| !w.resource::<common::radio::Handling>().busy).within(200).settle(10),
        Snap::new("tour/45d-far", |w: &mut World| { w.insert_resource(Taxi(-2.2)); w.insert_resource(Beside([-14.0, -22.0, 6.0], [0.0, 30.0, -3.0], 55.0)) }).settle(1500),
        Snap::new("tour/45e-ahead", |w: &mut World| { w.insert_resource(Taxi(2.0)); w.resource_scope(|w, mut h: Mut<common::radio::Handling>| w.resource_mut::<scenery::crew::Crew>().arrive(&mut h)); w.insert_resource(Beside([-3.0, 17.0, 0.5], [0.0, 60.0, -4.0], 40.0)) }).when(|w: &mut World| w.resource::<scenery::crew::Crew>().guiding()).within(60).settle(200),
        Snap::new("tour/45f-slow", |_: &mut World| ()).when(|w: &mut World| w.resource::<scenery::crew::Crew>().sign() == Some(scenery::crew::Sign::Slow)).within(60).settle(20),
        Snap::new("tour/45g-stop", |_: &mut World| ()).when(|w: &mut World| w.resource::<scenery::crew::Crew>().sign() == Some(scenery::crew::Sign::Stop)).within(60).settle(20),
        Snap::new("tour/45h-parked", |w: &mut World| { w.insert_resource(Taxi(0.0)); w.write_message(common::Do(common::Command::ParkingBrake)); }).when(|w: &mut World| w.resource::<common::radio::Handling>().parked).within(60).settle(500),
        Snap::new("tour/46a-cessna", { let go = with("c172p", 9.0, Start::Stand { airport: "LFLP".into(), stand: 0 }); move |w: &mut World| { w.remove_resource::<Taxi>(); go(w); w.resource_mut::<Cameras>().view = ViewKind::Orbit; w.insert_resource(Beside([-9.0, 13.0, 3.0], [1.0, 1.0, 0.0], 55.0)) } }).when(flying).within(240).settle(60),
        Snap::new("tour/46b-cessna-fuel", |w: &mut World| { w.write_message(common::radio::Ask("crew-fuel-full")); }).when(|w: &mut World| w.resource::<scenery::crew::Crew>().at_work() >= 1).within(200).settle(10),
        Snap::new("tour/47a-menu-tower", |w: &mut World| { w.remove_resource::<Beside>(); w.resource_mut::<Setup>().start = Start::Stand { airport: "LFLL".into(), stand: 5 }; w.resource_mut::<NextState<Stage>>().set(Stage::Menu) }).settle(120),
        Snap::new("tour/47b-tower", |w: &mut World| { w.insert_resource(Weather::presets().remove(1)); w.resource_mut::<Clock>().0 = sim::Clock { year: 2026, month: 7, day: 14, hours: 8.0 }; let k = common::world::airports().iter().position(|a| a.icao == "LFLL").unwrap(); w.resource_mut::<ui::Acts>().0.push(ui::Act::Control(k)) }).when(move |w: &mut World| flying(w) && !w.resource::<common::radio::Movements>().all.is_empty()).within(330).settle(200),
        Snap::new("tour/47c-called", |_: &mut World| ()).when(|w: &mut World| { let id = w.resource::<common::radio::Movements>().all.iter().find(|m| m.wish == Some(common::radio::Wish::Land)).map(|m| m.id); if id.is_some() { w.resource_mut::<common::radio::Duty>().picked = id } id.is_some() }).within(200).settle(260),
        Snap::new("tour/47d-answered", |w: &mut World| { w.write_message(common::radio::Ask("duty-land")); }).settle(900),
        Snap::new("tour/47e-desk", |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let s = &a.cab.as_ref().unwrap().0; let h = scenery::cab::outlook(a); let (p, q) = (geo::offset(s.lat, s.lon, h + 180.0, 2.6), geo::offset(s.lat, s.lon, h, 3.2)); w.insert_resource(Look([p.0, p.1, 30.75], [q.0, q.1, 29.6], 78.0)) }).settle(60),
        Snap::new("tour/47f-screens", |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let s = &a.cab.as_ref().unwrap().0; let h = scenery::cab::outlook(a); let (p, q) = (geo::offset(s.lat, s.lon, h, 1.3), geo::offset(s.lat, s.lon, h, 3.1)); w.insert_resource(Look([p.0, p.1, 30.45], [q.0, q.1, 29.95], 62.0)) }).settle(60),
        Snap::new("tour/47g-outside", |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let s = &a.cab.as_ref().unwrap().0; let p = geo::offset(s.lat, s.lon, 60.0, 45.0); w.insert_resource(Look([p.0, p.1, 33.0], [s.lat, s.lon, 28.0], 35.0)) }).settle(120),
        Snap::new("tour/47h-night", |w: &mut World| { w.remove_resource::<Look>(); w.resource_mut::<Clock>().0.hours = 21.0; }).settle(200),
        Snap::new("tour/47i-night-desk", |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let s = &a.cab.as_ref().unwrap().0; let h = scenery::cab::outlook(a); let (p, q) = (geo::offset(s.lat, s.lon, h + 215.0, 2.3), geo::offset(s.lat, s.lon, h + 20.0, 3.2)); w.insert_resource(Look([p.0, p.1, 30.75], [q.0, q.1, 29.75], 72.0)) }).settle(90),
        Snap::new("tour/47j-night-outside", |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(); let s = &a.cab.as_ref().unwrap().0; let p = geo::offset(s.lat, s.lon, 60.0, 45.0); w.insert_resource(Look([p.0, p.1, 33.0], [s.lat, s.lon, 28.0], 35.0)) }).settle(90),
        Snap::new("tour/47k-night-end", |w: &mut World| { w.remove_resource::<Look>(); }).settle(5),
        Snap::new("tour/48a-nice", |w: &mut World| { w.resource_mut::<Clock>().0.hours = 15.0; let k = common::world::airports().iter().position(|a| a.icao == "LFMN").unwrap(); w.resource_mut::<ui::Acts>().0.push(ui::Act::Control(k)) }).when(move |w: &mut World| flying(w) && !w.resource::<common::radio::Movements>().all.is_empty()).within(330).settle(300),
        Snap::new("tour/48b-nice-outside", |w: &mut World| { let a = common::world::airports().iter().find(|a| a.icao == "LFMN").unwrap(); let s = &a.cab.as_ref().unwrap().0; let p = geo::offset(s.lat, s.lon, 230.0, 160.0); w.insert_resource(Look([p.0, p.1, 45.0], [s.lat, s.lon, 15.0], 45.0)) }).settle(200),
        // Moving bridges at Schiphol and Geneva, the guided flight, what breaks, and the flight watched again.
        Snap::new("tour/49a-schiphol", { let go = gate("EHAM", 5); move |w: &mut World| { go(w); w.insert_resource(Beside([-30.0, 30.0, 7.0], [-4.0, 8.0, 3.0], 55.0)) } }).when(flying).within(330).settle(1500),
        Snap::new("tour/49d-schiphol-close", |w: &mut World| { w.insert_resource(Beside([-7.0, 25.0, 1.8], [-6.0, 12.0, 3.4], 70.0)) }).settle(60),
        Snap::new("tour/49b-schiphol-above", |w: &mut World| { w.remove_resource::<Beside>(); let f = w.resource::<common::Flight>().clone(); let p = geo::offset(f.lat, f.lon, f.heading + 200.0, 150.0); w.insert_resource(Look([p.0, p.1, 60.0], [f.lat, f.lon, 0.0], 55.0)) }).settle(200),
        Snap::new("tour/49c-geneva", gate("LSGG", 0)).when(flying).within(330).settle(1500),
        Snap::new("tour/49e-geneva-close", |w: &mut World| { w.insert_resource(Beside([-3.5, 27.0, 1.8], [-10.0, 12.0, 3.6], 70.0)) }).settle(60),
        Snap::new("tour/49f-geneva-ground", |w: &mut World| { w.insert_resource(Beside([14.0, 20.0, 5.0], [3.0, 2.0, 0.0], 62.0)) }).settle(60),
        Snap::new("tour/49g-paris", { let go = gate("LFPG", 3); move |w: &mut World| { go(w); w.insert_resource(Beside([-30.0, 34.0, 9.0], [-4.0, 8.0, 2.0], 60.0)) } }).when(flying).within(330).settle(1100),
        Snap::new("tour/49h-nice", { let go = gate("LFMN", 2); move |w: &mut World| { go(w); w.insert_resource(Beside([-30.0, 34.0, 9.0], [-4.0, 8.0, 2.0], 60.0)) } }).when(flying).within(330).settle(1100),
        Snap::new("tour/49j-nice-above", |w: &mut World| { w.remove_resource::<Beside>(); let f = w.resource::<common::Flight>().clone(); let p = geo::offset(f.lat, f.lon, f.heading + 40.0, 75.0); w.insert_resource(Look([p.0, p.1, 60.0], [f.lat, f.lon, 0.0], 60.0)) }).settle(200),
        Snap::new("tour/49i-palma", { let go = gate("LEPA", 4); move |w: &mut World| { w.remove_resource::<Look>(); go(w); w.insert_resource(Beside([-30.0, 34.0, 9.0], [-4.0, 8.0, 2.0], 60.0)) } }).when(flying).within(330).settle(1100),
        Snap::new("tour/50a-faults", |w: &mut World| { w.remove_resource::<Look>(); w.resource_mut::<Paused>().0 = true; w.resource_mut::<ui::act::Desk>().go(ui::act::Screen::Paused); w.resource_mut::<ui::Acts>().0.push(ui::Act::Open(ui::Fold::Faults)) }).settle(60),
        // The pilots' radio: asked, answered, and closed again.
        jets("tour/56a-giant", "EHAM", 10.0, |o| common::liner::liner_of(o.id).frame.size == 2, (-62.0, 14.0, -78.0), 50.0),
        also("tour/56b-giant-close", |o| common::liner::liner_of(o.id).frame.size == 2, (-24.0, 1.0, -52.0), 62.0),
        also("tour/56c-long", |o| common::liner::liner_of(o.id).frame.size == 1 && !o.awake, (-46.0, 10.0, -58.0), 50.0),
        also("tour/56d-long-side", |o| common::liner::liner_of(o.id).frame.size == 1 && !o.awake, (62.0, 5.0, 8.0), 52.0),
        also("tour/56e-long-gear", |o| common::liner::liner_of(o.id).frame.size == 1 && !o.awake, (17.0, -0.5, 9.0), 55.0),
        also("tour/56f-apron", |o| common::liner::liner_of(o.id).frame.size == 1 && !o.awake, (-120.0, 45.0, -140.0), 55.0),
        jets("tour/56g-night", "EHAM", 22.5, |o| common::liner::liner_of(o.id).frame.size == 1 && o.on_ground, (-60.0, 16.0, -70.0), 55.0),
        also("tour/56h-night-apron", |o| common::liner::liner_of(o.id).frame.size > 0 && o.on_ground, (-150.0, 55.0, -160.0), 58.0),
        also("tour/56i-night-high", |o| common::liner::liner_of(o.id).frame.size > 0 && o.on_ground, (-420.0, 210.0, -520.0), 60.0),
        // The rest of Europe.
        Snap::new("tour/57a-munich-above", { let go = gate("EDDM", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([48.3405, 11.756, 1050.0], [48.3545, 11.788, 450.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/57b-munich-final", { let go = with("a320", 9.0, Start::Final { airport: "EDDM".into(), runway: "08L".into(), nm: 2.0 }); move |w: &mut World| { w.remove_resource::<Watch>(); w.remove_resource::<Beside>(); w.remove_resource::<Look>(); w.insert_resource(Weather::presets().remove(1)); go(w) } }).when(flying).within(420).settle(60),
        Snap::new("tour/57c-munich-gate", { let go = gate("EDDM", 4); move |w: &mut World| { w.remove_resource::<Watch>(); w.remove_resource::<Look>(); go(w) } }).when(flying).within(420).settle(200),
        Snap::new("tour/57d-frankfurt-above", { let go = gate("EDDF", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([50.029, 8.53, 700.0], [50.048, 8.572, 105.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/57e-frankfurt-gate", { let go = gate("EDDF", 6); move |w: &mut World| { w.remove_resource::<Watch>(); w.remove_resource::<Look>(); go(w) } }).when(flying).within(420).settle(200),
        Snap::new("tour/57f-vienna-above", { let go = gate("LOWW", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([48.102, 16.54, 700.0], [48.12, 16.566, 180.0], 60.0)) } }).when(flying).within(420).settle(400),
        // The same pier from four distances; they need 57f in the same run.
        Snap::new("tour/57f1-pier-350", look_at([48.12089, 16.57189, 290.0], [48.12350, 16.57450, 185.0], 40.0)).settle(150),
        Snap::new("tour/57f2-pier-800", look_at([48.11752, 16.56852, 425.0], [48.12350, 16.57450, 185.0], 40.0)).settle(150),
        Snap::new("tour/57f3-pier-1400", look_at([48.11304, 16.56404, 605.0], [48.12350, 16.57450, 185.0], 40.0)).settle(150),
        Snap::new("tour/57f4-pier-2600", look_at([48.10407, 16.55507, 965.0], [48.12350, 16.57450, 185.0], 40.0)).settle(150),
        Snap::new("tour/57g-innsbruck-final", { let go = with("a320", 9.0, Start::Final { airport: "LOWI".into(), runway: "26".into(), nm: 4.0 }); move |w: &mut World| { w.remove_resource::<Watch>(); w.remove_resource::<Beside>(); w.remove_resource::<Look>(); w.insert_resource(Weather::presets().remove(1)); go(w) } }).when(flying).within(420).settle(60),
        Snap::new("tour/57h-innsbruck-above", { let go = gate("LOWI", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([47.253, 11.315, 1000.0], [47.2605, 11.348, 580.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/57i-salzburg-above", { let go = gate("LOWS", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([47.812, 13.0, 950.0], [47.792, 13.004, 430.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/57j-berlin-above", { let go = gate("EDDB", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([52.352, 13.48, 550.0], [52.3645, 13.508, 45.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/58a-heathrow-above", { let go = gate("EGLL", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([51.459, -0.485, 600.0], [51.4715, -0.456, 25.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/58b-heathrow-gate", { let go = gate("EGLL", 5); move |w: &mut World| { w.remove_resource::<Watch>(); w.remove_resource::<Look>(); go(w) } }).when(flying).within(420).settle(200),
        Snap::new("tour/58c-rome-above", { let go = gate("LIRF", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([41.783, 12.225, 600.0], [41.796, 12.25, 3.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/58d-madrid-above", { let go = gate("LEMD", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([40.456, -3.593, 1200.0], [40.472, -3.57, 600.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/58e-lisbon-above", { let go = gate("LPPT", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([38.76, -9.145, 600.0], [38.774, -9.13, 105.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/58f-athens-above", { let go = gate("LGAV", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([37.921, 23.925, 650.0], [37.936, 23.945, 90.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/58g-prague-above", { let go = gate("LKPR", 0); move |w: &mut World| { w.remove_resource::<Watch>(); go(w); w.remove_resource::<Beside>(); w.insert_resource(Look([50.09, 14.248, 900.0], [50.105, 14.264, 370.0], 60.0)) } }).when(flying).within(420).settle(400),
        Snap::new("tour/58h-madeira-final", { let go = with("a320", 11.0, Start::Final { airport: "LPMA".into(), runway: "05".into(), nm: 2.0 }); move |w: &mut World| { w.remove_resource::<Watch>(); w.remove_resource::<Beside>(); w.remove_resource::<Look>(); w.insert_resource(Weather::presets().remove(1)); go(w) } }).when(flying).within(420).settle(60),
        Snap::new("tour/55a-atc", move |w: &mut World| { w.remove_resource::<Beside>(); w.remove_resource::<Watch>(); with("a320", 10.0, Start::Stand { airport: "LFLL".into(), stand: 3 })(w) }).when(|w: &mut World| { let mut r = w.resource_mut::<common::radio::Radio>(); if r.station.is_empty() || r.tower.is_empty() { return false } r.open = true; true }).within(240).settle(30),
        Snap::new("tour/55b-atc-asked", |w: &mut World| { let id = w.resource::<common::radio::Radio>().tower[0].id; w.write_message(common::radio::Ask(id)); }).settle(700),
        Snap::new("tour/55c-atc-closed", |w: &mut World| { w.resource_mut::<common::radio::Radio>().open = false; let id = w.resource::<common::radio::Radio>().tower.first().map(|c| c.id); if let Some(id) = id { w.write_message(common::radio::Ask(id)); } }).settle(420),
        // The flight computer and the clearance: a plan to Geneva filed over the radio, then the pages it fills.
        Snap::new("tour/59a-file", move |w: &mut World| { w.remove_resource::<Beside>(); w.remove_resource::<Watch>(); w.remove_resource::<Look>(); with("a320", 10.0, Start::Stand { airport: "LFLL".into(), stand: 3 })(w) }).when(|w: &mut World| { let mut r = w.resource_mut::<common::radio::Radio>(); if r.station.is_empty() || !r.tower.iter().any(|c| c.id == "file") { return false } r.open = true; w.write_message(common::radio::Ask("file")); true }).within(300).settle(40),
        Snap::new("tour/59b-cleared", |w: &mut World| { let id = w.resource::<common::radio::Radio>().tower.iter().find(|c| c.words.contains("Gen") || c.words.contains("LSGG")).map(|c| c.id).unwrap_or("file0"); w.write_message(common::radio::Ask(id)); }).settle(1100),
        Snap::new("tour/59c-init", |w: &mut World| { w.resource_mut::<common::radio::Radio>().open = false; w.resource_mut::<common::Computer>().open = true; w.write_message(common::Tap("init".into())); }).settle(150),
        Snap::new("tour/59d-fpln", |w: &mut World| { w.write_message(common::Tap("f-pln".into())); }).settle(150),
        Snap::new("tour/59e-typed", |w: &mut World| { for k in ["perf", "1", "5", "0"] { w.write_message(common::Tap(k.into())); } }).settle(150),
        Snap::new("tour/59f-cockpit", |w: &mut World| { w.resource_mut::<common::Computer>().open = false; w.resource_mut::<Cameras>().view = ViewKind::Cockpit; }).settle(200),
        Snap::new("tour/59g-push", |w: &mut World| { w.resource_mut::<common::radio::Radio>().open = true; w.write_message(common::radio::Typed("request push and start".into())); }).settle(700),
        // The same from the tower: somebody wants a clearance, gets it by a key; another is guided by typed words.
        Snap::new("tour/60a-wants", |w: &mut World| { w.resource_mut::<common::Computer>().open = false; let k = common::world::airports().iter().position(|a| a.icao == "LFLL").unwrap(); w.resource_mut::<ui::Acts>().0.push(ui::Act::Control(k)) }).when(move |w: &mut World| { if !flying(w) { return false } let id = w.resource::<common::radio::Movements>().all.iter().find(|m| m.stage == "gate" && m.wish == Some(common::radio::Wish::Push)).map(|m| m.id); if id.is_some() { w.resource_mut::<common::radio::Duty>().picked = id } id.is_some() }).within(500).settle(500),
        Snap::new("tour/60b-cleared", |w: &mut World| { w.write_message(common::radio::Ask("duty-clear")); }).settle(1000),
        Snap::new("tour/60c-typed", |_: &mut World| ()).when(|w: &mut World| { let m = w.resource::<common::radio::Movements>().all.iter().find(|m| matches!(m.stage, "final" | "join" | "hold" | "guided") && m.nm > 5.0).map(|m| (m.id, m.call.clone())); if let Some((id, call)) = &m { w.resource_mut::<common::radio::Duty>().picked = Some(*id); w.write_message(common::radio::Typed(format!("{call}, turn left heading 330, climb and maintain 4k feet"))); } m.is_some() }).within(400).settle(900),
        Snap::new("tour/60d-later", |_: &mut World| ()).settle(1500),
        Snap::new("tour/51a-flight", move |w: &mut World| { w.resource_mut::<Paused>().0 = false; w.remove_resource::<Beside>(); with("a320", 14.0, Start::Air { lat: 45.86, lon: 6.35, alt_ft: 9_500.0, heading: 100.0, kt: 250.0 })(w) }).when(flying).within(330).settle(900),
        Snap::new("tour/51b-replay", |w: &mut World| { w.resource_mut::<ui::Acts>().0.push(ui::Act::Replay) }).settle(240),
        Snap::new("tour/52a-guide", |w: &mut World| { let k = common::world::airports().iter().position(|a| a.icao == "LFLL").unwrap(); w.resource_mut::<ui::Acts>().0.push(ui::Act::Control(k)) }).when(move |w: &mut World| { if !flying(w) { return false } let id = w.resource::<common::radio::Movements>().all.iter().find(|m| matches!(m.stage, "final" | "climb" | "hold" | "join")).map(|m| m.id); if id.is_some() { w.resource_mut::<common::radio::Duty>().picked = id } id.is_some() }).within(330).settle(200),
        Snap::new("tour/52b-ask", |w: &mut World| { w.write_message(common::radio::Ask("duty-ask")); }).settle(120),
        Snap::new("tour/52c-told", |w: &mut World| { w.write_message(common::radio::Ask("ask-height")); }).settle(420),
        // Somebody sent into the holding pattern, and with TROUBLE=1 in the environment somebody who needs help.
        Snap::new("tour/52d-hold", |w: &mut World| { let id = w.resource::<common::radio::Movements>().all.iter().find(|m| matches!(m.stage, "final" | "join" | "hold") && m.nm > 4.0).map(|m| m.id).or(w.resource::<common::radio::Duty>().picked); if let Some(id) = id { w.resource_mut::<common::radio::Duty>().picked = Some(id); w.write_message(common::radio::Order(id, common::radio::Permit::Circle)); } }).when(|w: &mut World| { let id = w.resource::<common::radio::Movements>().all.iter().find(|m| m.stage == "hold").map(|m| m.id); if id.is_some() { w.resource_mut::<common::radio::Duty>().picked = id } id.is_some() }).within(200).settle(240),
        Snap::new("tour/52e-trouble", |_: &mut World| ()).when(|w: &mut World| { let id = w.resource::<common::radio::Movements>().all.iter().find(|m| m.trouble.is_some()).map(|m| m.id); if id.is_some() { w.resource_mut::<common::radio::Duty>().picked = id } id.is_some() }).within(300).settle(240),
        // The settings of the picture.
        Snap::new("tour/52f-settings", |w: &mut World| { w.resource_mut::<Paused>().0 = true; w.resource_mut::<ui::act::Desk>().go(ui::act::Screen::Paused); w.resource_mut::<ui::Acts>().0.push(ui::Act::Open(ui::act::Fold::Settings)) }).settle(90),
        Snap::new("tour/52g-settings-picture", |w: &mut World| { let mut all = w.query::<&mut bevy::ui::ScrollPosition>(); for mut s in all.iter_mut(w) { s.0.y = 900.0 } }).settle(30),
        // One's own emergency on the way to Lyon: before it, once the engine burns, and after the call.
        Snap::new("tour/53a-before", move |w: &mut World| { w.remove_resource::<Beside>(); w.remove_resource::<Look>(); w.insert_resource(Weather::presets().remove(1)); with("a320", 9.0, Start::Air { lat: 45.60, lon: 5.12, alt_ft: 5_000.0, heading: 350.0, kt: 220.0 })(w) }).when(flying).within(330).settle(300),
        Snap::new("tour/53b-fire", |w: &mut World| { w.resource_mut::<ui::Acts>().0.push(ui::Act::Break(sim::Fault::Fire)) }).settle(900),
        Snap::new("tour/53c-fire-outside", look(ViewKind::Orbit)).settle(60),
        Snap::new("tour/53f-fire-side", |w: &mut World| { w.insert_resource(Beside([38.0, -34.0, 9.0], [6.0, -10.0, 0.0], 65.0)) }).settle(40),
        Snap::new("tour/53g-fire-near", |w: &mut World| { w.insert_resource(Beside([17.0, -9.0, 2.0], [5.8, 1.0, 0.0], 55.0)) }).settle(40),
        Snap::new("tour/53h-fire-trail", |w: &mut World| { w.insert_resource(Beside([34.0, 30.0, 10.0], [2.0, -45.0, -3.0], 60.0)) }).settle(40),
        Snap::new("tour/53d-mayday", |w: &mut World| { w.remove_resource::<Beside>(); w.resource_mut::<Cameras>().view = ViewKind::Cockpit; w.write_message(common::radio::Ask("mayday")); }).settle(500),
        Snap::new("tour/53e-roger", |_: &mut World| ()).settle(500),
        // The same view again and again: nothing may flicker between them.
        Snap::new("tour/54a-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/54b-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/54c-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/54d-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/54e-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/54f-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/54g-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/54h-steady", look(ViewKind::Orbit)).settle(41),
        Snap::new("tour/31g-moved-later", |_: &mut World| ()).settle(400),
    ] };
    shot::run(app, snaps.into_iter().filter(|s| only.as_ref().is_none_or(|o| o.split(',').any(|o| s.name().contains(o)))).collect());
}
