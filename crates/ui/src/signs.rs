//! Signs in the picture: names of mountains, towns and airfields, and gates that show the way down to a runway. N turns them off.
use crate::{act::{Desk, Screen, airfield}, chart::Atlas, deeds::{DEEDS, From}, guide::Guide, style::*};
use bevy::{light::NotShadowCaster, prelude::*};
use common::{Air, Eye, Flight, Land, MainCamera, MapPos, Settings, Setup, Start, geo, world::{self, Runway}};

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Kind { Airfield, Peak, Town }
struct Thing { name: String, kind: Kind, lat: f64, lon: f64, at: bevy::math::DVec3 }
/// Everything that has a name, once the map is read.
#[derive(Resource, Default)] pub struct Things(Vec<Thing>);
pub fn forget(_: On<common::Moved>, mut t: ResMut<Things>) { t.0.clear() }
#[derive(Component)] pub struct Sign(usize);
#[derive(Component)] pub struct Far;

/// Metres at which a name is still worth reading.
fn reach(k: Kind) -> f64 { match k { Kind::Airfield => 45_000.0, Kind::Peak => 26_000.0, Kind::Town => 9_000.0 } }
const MOST: usize = 6;

/// Where a place is in the picture: right and up from the middle, in halves of its height; `None` behind the camera.
pub fn seen(eye: &Eye, at: bevy::math::DVec3) -> Option<Vec2> {
    let r = (eye.rot.inverse() * (at - eye.pos)).as_vec3(); if r.z > -1.0 { return None }
    Some(Vec2::new(r.x, r.y) / (-r.z * (eye.fov.to_radians() / 2.0).tan()))
}
/// From the cockpit only what lies in the windscreen can be seen, not what is behind the panel or the roof.
fn through_glass(eye: &Eye, flight: &Flight, at: bevy::math::DVec3) -> bool {
    if !eye.inside { return true }
    let d = (flight.rot.inverse() * (at - eye.pos)).normalize(); let (up, side) = (d.y.asin().to_degrees(), d.x.atan2(-d.z).to_degrees()); (-4.0..11.0).contains(&up) && side.abs() < 38.0
}
/// Whether a mountain stands between, looked up every few hundred metres. `spare` metres of rock are let pass.
fn hidden(atlas: &Atlas, eye: &Eye, t: &Thing, spare: f64) -> bool {
    const STEP: f64 = 230.0; let (lat, lon, h) = geo::from_map(eye.pos); let end = geo::from_map(t.at).2; let away = t.at.distance(eye.pos); let steps = (away * 0.97 / STEP) as usize; let mut unknown = 0.0;
    for i in 1..=steps {
        let d = i as f64 * STEP; let k = d / away;
        // The Earth bulges up into the line.
        let line = h + (end - h) * k - d * (away - d) / (2.0 * 6_371_000.0);
        match atlas.height(lat + (t.lat - lat) * k, lon + (t.lon - lon) * k) { Some(g) => if g as f64 > line + spare { return true }, None => unknown += STEP }
    }
    // Beyond the edge of the map nobody knows what stands there.
    unknown > 10_000.0
}
/// About how wide a sign will be, before it was ever laid out.
fn wide(t: &Thing) -> f32 { t.name.chars().count() as f32 * match t.kind { Kind::Airfield => 8.6, Kind::Peak => 7.4, Kind::Town => 6.9 } + if t.kind == Kind::Airfield { 14.0 } else { 0.0 } }

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn names(mut commands: Commands, desk: Res<Desk>, settings: Res<Settings>, eye: Res<Eye>, flight: Res<Flight>, atlas: Res<Atlas>, f: Res<Fonts>, time: Res<Time<Real>>, scale: Res<UiScale>, camera: Query<&Camera, With<MainCamera>>,
    mut things: ResMut<Things>, mut wait: Local<f32>, mut signs: Query<(Entity, &Sign, &mut Node, &ComputedNode, &Children)>, mut far: Query<&mut Text, With<Far>>, air: Option<Res<Air>>, guide: Query<&ComputedNode, With<Guide>>) {
    if things.0.is_empty() && atlas.ready() { gather(&mut things, &atlas) }
    let on = settings.signs && desk.screen == Screen::Flight;
    if !on { for (e, ..) in &signs { commands.entity(e).despawn() } *wait = 0.0; return }
    let room = camera.iter().find_map(|c| c.logical_viewport_size()).unwrap_or(Vec2::new(1600.0, 900.0)) / scale.0;
    let place = |at| seen(&eye, at).map(|p| Vec2::new(room.x * 0.5 + p.x * room.y * 0.5, room.y * 0.5 - p.y * room.y * 0.5));
    *wait -= time.delta_secs();
    if *wait <= 0.0 || eye.cut {
        *wait = 0.35; let sight = air.map_or(f64::INFINITY, |a| a.visibility_m * 1.3); let there = |i: usize| signs.iter().any(|s| s.1.0 == i);
        // The page with the keys lies over the upper right corner.
        let page = guide.iter().map(|g| g.size.y * g.inverse_scale_factor).fold(0.0, f32::max) + 32.0; let covered = |p: Vec2, half: f32| page > 32.0 && p.x + half > room.x - 350.0 && p.y - 62.0 < page;
        let mut good: Vec<(f64, usize, Vec2)> = things.0.iter().enumerate().filter_map(|(i, t)| {
            let away = t.at.distance(eye.pos); if away > reach(t.kind).min(sight) || away < 250.0 { return None }
            let p = place(t.at)?; if p.x < 30.0 || p.x > room.x - 30.0 || p.y < 60.0 || p.y > room.y - 60.0 || !through_glass(&eye, &flight, t.at) || covered(p, wide(t) * 0.5) { return None }
            // Airfields first; then what is near for its kind. A name that is already there keeps its place against one that is hardly nearer.
            Some((away / reach(t.kind) - if t.kind == Kind::Airfield { 1.0 } else { 0.0 } - if there(i) { 0.1 } else { 0.0 }, i, p))
        }).collect();
        good.sort_by(|a, b| a.0.total_cmp(&b.0)); let mut chosen: Vec<(usize, Vec2)> = vec![];
        for (_, i, p) in good {
            if chosen.len() == MOST { break } let t = &things.0[i];
            if chosen.iter().all(|c| (c.1.x - p.x).abs() > (wide(t) + wide(&things.0[c.0])) * 0.5 + 12.0 || (c.1.y - p.y).abs() > 62.0) && !hidden(&atlas, &eye, t, if there(i) { 160.0 } else { 90.0 }) { chosen.push((i, p)) }
        }
        for (e, s, ..) in &signs { if !chosen.iter().any(|c| c.0 == s.0) { commands.entity(e).despawn() } }
        for (i, _) in chosen { if !signs.iter().any(|s| s.1.0 == i) { put(&mut commands, &f, i, &things.0[i]) } }
    }
    for (_, s, mut n, size, children) in &mut signs {
        let t = &things.0[s.0]; let Some(p) = place(t.at) else { if n.display != Display::None { n.display = Display::None } continue };
        let size = size.size * size.inverse_scale_factor; n.left = px(p.x - size.x * 0.5); n.top = px(p.y - size.y);
        // Its size is known only after it was laid out once.
        n.display = Display::Flex; let words = distance(t.at.distance(eye.pos), settings.metric);
        for &c in children { if let Ok(mut far) = far.get_mut(c) && far.0 != words { far.0 = words.clone() } }
    }
}
fn put(commands: &mut Commands, f: &Fonts, i: usize, t: &Thing) {
    let shade = TextShadow { offset: Vec2::new(1.0, 1.5), color: Color::srgba(0.0, 0.03, 0.06, 0.8) }; let field = t.kind == Kind::Airfield;
    commands.spawn((Sign(i), Node { position_type: PositionType::Absolute, left: px(-500), align_items: AlignItems::Center, ..column(0.0) }, GlobalZIndex(2))).with_children(|p| {
        if field { p.spawn((Node { padding: UiRect::axes(px(7), px(0)), ..default() }, BackgroundColor(PAPER))).with_child((f.sign(t.name.clone(), 17.0, MAGENTA_DARK), TextLayout::no_wrap())); }
        else { p.spawn((f.bold(t.name.clone(), if t.kind == Kind::Peak { 14.0 } else { 13.0 }, WHITE), TextLayout::no_wrap(), shade)); }
        p.spawn((Far, f.text("", 12.0, WHITE), TextLayout::no_wrap(), shade));
        // A line down to the place itself.
        p.spawn((Node { width: px(1.5), height: px(if field { 34.0 } else { 20.0 }), ..default() }, BackgroundColor(if field { MAGENTA } else { WHITE.with_alpha(0.8) })));
    });
}
fn gather(things: &mut Things, atlas: &Atlas) {
    for a in world::airports() { things.0.push(Thing { name: a.name.clone(), kind: Kind::Airfield, lat: a.lat, lon: a.lon, at: geo::to_map(a.lat, a.lon, a.elevation_m + 10.0) }) }
    for p in atlas.places() {
        let kind = match p.kind.as_str() { "peak" => Kind::Peak, "town" => Kind::Town, _ => continue }; let ground = atlas.height(p.lat, p.lon).unwrap_or(0.0) as f64;
        let name = p.ele.filter(|_| kind == Kind::Peak).map_or(p.name.clone(), |e| format!("{} {}", p.name, thousands(e))); things.0.push(Thing { name, kind, lat: p.lat, lon: p.lon, at: geo::to_map(p.lat, p.lon, p.ele.unwrap_or(ground) + if kind == Kind::Peak { 15.0 } else { 40.0 }) })
    }
    // An airfield called like its town needs no second sign.
    let fields: Vec<_> = things.0.iter().filter(|t| t.kind == Kind::Airfield).map(|t| (t.name.clone(), t.lat, t.lon)).collect();
    things.0.retain(|t| t.kind != Kind::Town || !fields.iter().any(|(n, lat, lon)| n.starts_with(&t.name) && geo::distance_bearing((t.lat, t.lon), (*lat, *lon)).0 < 3_000.0));
}

/// One frame of the way down, so many metres before the touchdown point.
#[derive(Component)] pub struct Gate(f64);
/// Deeper than it should look: the tone curve washes out strong colours.
const GATE: Color = Color::linear_rgb(0.55, 0.0, 0.16);
const GATES: usize = 18; const APART: f64 = 450.0;
/// How far before the touchdown point one is, how far to the right, and how far above it.
fn along(r: &Runway, end: usize, f: &Flight) -> (f64, f64, f64) {
    let (x, y) = r.along_right(f.lat, f.lon); let (from_end, right) = if end == 0 { (x, y) } else { (r.length_m() - x, -y) }; (r.aim_m(end) - from_end, right, f.alt_ft * 0.3048 - r.approach(end, 0.0).2)
}
/// The runway an aircraft is coming in to: the one the flight was set up for, or one that lies ahead.
pub fn ahead(f: &Flight, wanted: Option<(&str, &str)>) -> Option<(&'static Runway, usize)> {
    if f.on_ground { return None }
    let fits = |r: &Runway, end: usize| { let (before, right, up) = along(r, end, f); let to = (f.track - r.heading(end)).to_radians().cos(); before > 60.0 && before < 13_000.0 && right.abs() < before * 0.5 + 250.0 && up > -60.0 && up < before * 0.35 + 350.0 && to > 0.35 };
    if let Some((icao, name)) = wanted && let Some((_, a)) = airfield(icao) && let Some(r) = a.runways.iter().find(|r| r.names.0 == name || r.names.1 == name) { let end = (r.names.1 == name) as usize; if (60.0..20_000.0).contains(&along(r, end, f).0) && (f.track - r.heading(end)).to_radians().cos() > 0.0 { return Some((r, end)) } }
    world::airports().iter().filter_map(|a| a.runways.first()).flat_map(|r| [(r, 0), (r, 1)]).filter(|(r, end)| r.land_only.is_none_or(|l| l as usize == *end) && fits(r, *end))
        .min_by(|a, b| { let k = |(r, e): &(&Runway, usize)| { let (before, right, _) = along(r, *e, f); right.abs() + before * 0.3 }; k(a).total_cmp(&k(b)) })
}
/// A frame twice as wide as high, one unit high, made of four bars.
fn frame() -> Mesh {
    const T: f32 = 0.015; let mut m = Cuboid::new(2.0, T, T).mesh().build().translated_by(Vec3::Y * 0.5);
    for (size, at) in [(Vec3::new(2.0, T, T), Vec3::Y * -0.5), (Vec3::new(T, 1.0 + T, T), Vec3::X), (Vec3::new(T, 1.0 + T, T), Vec3::NEG_X)] { let _ = m.merge(&Cuboid::from_size(size).mesh().build().translated_by(at)); }
    m
}
#[allow(clippy::too_many_arguments)]
pub fn gates(mut commands: Commands, desk: Res<Desk>, settings: Res<Settings>, setup: Res<Setup>, flight: Res<Flight>, time: Res<Time<Real>>, land: Option<Res<Land>>, meshes: Option<ResMut<Assets<Mesh>>>, paints: Option<ResMut<Assets<StandardMaterial>>>, mut all: Query<(&Gate, &mut Visibility)>, old: Query<Entity, With<Gate>>, mut now: Local<(Option<(usize, usize)>, f32)>) {
    let (Some(mut meshes), Some(mut paints)) = (meshes, paints) else { return };
    let wanted = match (desk.deed.map(|i| DEEDS[i].from), &setup.start) { (Some(From::Final(a, r, _)), _) => Some((a.to_string(), r.to_string())), (_, Start::Final { airport, runway, .. }) => Some((airport.clone(), runway.clone())), _ => None };
    now.1 -= time.delta_secs();
    if now.1 <= 0.0 || settings.is_changed() {
        now.1 = 0.5;
        let on = settings.signs && matches!(desk.screen, Screen::Flight | Screen::Paused | Screen::Photo | Screen::Map);
        let way = if on { ahead(&flight, wanted.as_ref().map(|w| (w.0.as_str(), w.1.as_str()))) } else { None };
        // A runway is known by where it lies in memory; the list of airfields never moves.
        let id = way.map(|(r, end)| (std::ptr::from_ref(r) as usize, end));
        if id != now.0 {
            now.0 = id; for e in &old { commands.entity(e).despawn() }
            if let Some((r, end)) = way {
                let (mesh, paint) = (meshes.add(frame()), paints.add(StandardMaterial { base_color: GATE, unlit: true, ..default() }));
                for i in 1..=GATES {
                    let before = i as f64 * APART; let (lat, lon, h) = r.approach(end, before); let high = 16.0 + before as f32 * 0.009;
                    // The runway may be hidden behind a ridge; a gate inside the mountain would lead into it.
                    if land.as_ref().is_some_and(|l| l.ground(lat, lon).height > h - high as f64 * 0.5) { break }
                    commands.spawn((Gate(before), Mesh3d(mesh.clone()), MeshMaterial3d(paint.clone()), NotShadowCaster, MapPos(geo::to_map(lat, lon, h + 2.0)), common::Steady, Transform::from_rotation(geo::attitude(lat, lon, r.heading(end), 0.0, 0.0).as_quat()).with_scale(Vec3::new(high, high, high))));
                }
                return;
            }
        }
    }
    // Gates one has passed are done with.
    if let Some((r, end)) = ahead(&flight, wanted.as_ref().map(|w| (w.0.as_str(), w.1.as_str()))) { let (before, ..) = along(r, end, &flight); for (g, mut v) in &mut all { v.set_if_neq(if g.0 < before - 25.0 { Visibility::Inherited } else { Visibility::Hidden }); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(icao: &str, end: usize, before: f64) -> Flight { let r = &airfield(icao).unwrap().1.runways[0]; let (lat, lon, h) = r.approach(end, before); let mut f = Flight::default(); (f.lat, f.lon, f.alt_ft, f.track, f.heading) = (lat, lon, h / 0.3048, r.heading(end), r.heading(end)); f }
    #[test] fn finds_the_runway_ahead() {
        let f = at("LFLP", 1, 5_000.0); let (r, end) = ahead(&f, None).unwrap(); assert_eq!((end, r.names.1.as_str()), (1, "22"));
        let mut away = f.clone(); away.track += 180.0; assert!(ahead(&away, None).is_none(), "flying away from it");
        let f = at("LFLJ", 1, 3_000.0); assert_eq!(ahead(&f, None).unwrap().1, 1); let f = at("LFLJ", 0, 800.0); assert!(ahead(&f, None).is_none_or(|(r, _)| r.names.0 != "04"), "nobody lands downhill at Courchevel");
    }
    #[test] fn the_way_down_meets_the_runway() { for a in world::airports() { let r = &a.runways[0]; for end in 0..2 { let (lat, lon, h) = r.approach(end, 0.0); let (x, y) = r.along_right(lat, lon); assert!(r.contains(lat, lon) && y.abs() < 0.5 && (h - r.height(x)).abs() < 0.2, "{}", a.name); assert!(r.approach(end, 1000.0).2 > h + 40.0) } } }
    #[test] fn a_place_ahead_is_in_the_middle() { let eye = Eye { fov: 60.0, ..default() }; assert!(seen(&eye, bevy::math::DVec3::NEG_Z * 100.0).unwrap().length() < 1e-6); assert!(seen(&eye, bevy::math::DVec3::Z * 100.0).is_none()) }
}
