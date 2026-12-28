//! The room at the top of the control tower, where the player works as a controller.
//! Desk, lamp, binoculars and the like are models from Poly Haven (CC0), made by `tools/props.mjs`. The screens are alive: what is on them is where the aircraft really are.
use crate::{look::{Kind, Room, With as Made}, parked::Parked};
use bevy::{asset::RenderAssetUsages, image::ImageSampler, light::NotShadowCaster, math::DVec3, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use canvas::{Canvas, Fonts, Painter};
use common::{Clock, Land, MapPos, Setup, Start, Weather, geo, radio::{Duty, Movements, Wish}, world::{Airport, airports}};
use std::fmt::Write;

/// How high the eyes of somebody are who stands at the desks, above the floor.
const EYES: f64 = 1.68;
/// The way from the tower to where most happens: the middle of the runways.
pub fn outlook(a: &Airport) -> f64 {
    let Some((s, _)) = &a.cab else { return 0.0 }; let n = a.runways.len().max(1) as f64; let mid = a.runways.iter().map(|r| r.at(r.length_m() * 0.5, 0.0)).fold((0.0, 0.0), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n)); geo::distance_bearing((s.lat, s.lon), mid).1
}
/// A place in the cab in the picture's frame: metres right and ahead of its middle for somebody who looks out to the runways, and above the floor.
pub fn at(a: &Airport, ground: f64, right: f64, ahead: f64, up: f64) -> Option<DVec3> {
    let (s, floor) = a.cab.as_ref()?; let h = outlook(a); let p = geo::offset(s.lat, s.lon, h + 90.0, right); let p = geo::offset(p.0, p.1, h, ahead); Some(geo::to_map(p.0, p.1, ground + floor + up))
}
/// Keeps the controller's eye in the cab.
pub fn sit(mut duty: ResMut<Duty>, setup: Res<Setup>, land: Option<Res<Land>>) {
    if !duty.on { return } let Start::Stand { airport, .. } = &setup.start else { return }; let Some(a) = airports().iter().find(|a| a.icao == *airport) else { return }; let Some((s, _)) = &a.cab else { return };
    let ground = land.as_ref().map(|l| l.ground(s.lat, s.lon).height).filter(|h| (h - a.elevation_m).abs() < 60.0).unwrap_or(a.elevation_m); let seat = at(a, ground, 0.0, 0.85, EYES).map(|p| (p, outlook(a))); if duty.seat != seat { duty.seat = seat }
}

/// What lies on the desk: the model, before which direction, metres to the right and outwards, and which way it is turned, degrees clockwise.
const RING: f64 = 2.62;
fn round(turn: f64, right: f64, ahead: f64) -> (f64, f64) { let (s, c) = turn.to_radians().sin_cos(); let r = RING + ahead; (r * s + right * c, r * c - right * s) }
const THINGS: [(&str, f64, f64, f64, f64); 7] = [("binoculars", 0.0, 0.20, 0.20, 24.0), ("office_notepads", -32.0, -0.10, 0.20, 6.0), ("binder_notebook", 32.0, 0.10, 0.20, -12.0), ("stationery_supplies", 64.0, -0.10, 0.22, 10.0), ("binder_notebook", -64.0, 0.05, 0.20, 9.0), ("desk_lamp_arm_01", 96.0, 0.20, 0.17, 160.0), ("korean_fire_extinguisher_01", 150.0, 0.0, 0.9, 0.0)];
/// What the screens show.
#[derive(Clone, Copy, PartialEq, Debug)] enum Shows { Air, Ground, Weather, Strips, Runways, Waiting }
impl Shows { const ALL: [Self; 6] = [Self::Air, Self::Ground, Self::Weather, Self::Strips, Self::Runways, Self::Waiting];
    /// The large screens from left to right.
    const LARGE: [Self; 13] = [Self::Weather, Self::Strips, Self::Ground, Self::Air, Self::Runways, Self::Air, Self::Ground, Self::Strips, Self::Weather, Self::Air, Self::Ground, Self::Runways, Self::Strips];
    /// The panels that lie in the desk, before every other one.
    const SMALL: [Self; 6] = [Self::Runways, Self::Waiting, Self::Weather, Self::Waiting, Self::Runways, Self::Waiting];
    fn back(self) -> &'static str { match self { Self::Air => "#06193f", Self::Ground => "#23804c", Self::Weather => "#0b2c86", Self::Strips => "#dfe7eb", Self::Runways => "#0a2f9c", Self::Waiting => "#101a24" } } }
const SIZE: (u32, u32) = (960, 600);

#[derive(Component)] pub struct Furniture;
#[derive(Component)] pub struct Shown { what: Shows, image: Handle<Image>, task: Option<Task<Vec<u8>>>, wait: f32 }

/// Fits the room out when somebody goes to work in it, and clears it when they have left.
#[allow(clippy::too_many_arguments)]
pub fn furnish(duty: Res<Duty>, setup: Res<Setup>, land: Option<Res<Land>>, old: Query<Entity, With<Furniture>>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<StandardMaterial>>, mut rooms: ResMut<Assets<Made<Room>>>, mut images: ResMut<Assets<Image>>, mut stands: Local<Option<(String, DVec3)>>) {
    let place = if duty.on { if let Start::Stand { airport, .. } = &setup.start { airports().iter().find(|a| a.icao == *airport && a.cab.is_some()) } else { None } } else { None };
    // The ground below may still get finer; then everything moves with it.
    let key = place.zip(duty.seat).map(|(a, s)| (a.icao.clone(), s.0)); if key.as_ref().map(|k| (&k.0, k.1)) == stands.as_ref().map(|k| (&k.0, k.1)) { return } *stands = key; for e in &old { commands.entity(e).despawn() }
    let (Some(a), Some((s, _)), true) = (place, place.and_then(|a| a.cab.as_ref()), duty.seat.is_some()) else { return }; let ground = land.as_ref().map(|l| l.ground(s.lat, s.lon).height).filter(|h| (h - a.elevation_m).abs() < 60.0).unwrap_or(a.elevation_m); let look = outlook(a);
    let turned = |deg: f64, tip: f64| geo::attitude(s.lat, s.lon, look + deg, tip, 0.0).as_quat(); let mut put = |right: f64, ahead: f64, up: f64, turn: f64, tip: f64| at(a, ground, right, ahead, up).map(|p| (Furniture, MapPos(p), Transform::from_rotation(turned(turn, tip)), Visibility::default()));
    for (name, desk, right, ahead, turn) in THINGS { let (x, y) = round(desk, right, ahead); let up = if name.contains("extinguisher") { 0.02 } else { crate::desk::top((RING + ahead) as f32) as f64 + if name.contains("desk_lamp") { 0.09 } else if name == "stationery_supplies" { 0.07 } else { 0.0 } }; if let Some(b) = put(x, y, up, desk + turn, 0.0) { commands.spawn((b, Name::new("cab"), Parked(format!("cab/{name}")))); } }
    let mut room = |kind: f32, glass: bool| rooms.add(Made { base: StandardMaterial { alpha_mode: if glass { AlphaMode::Blend } else { AlphaMode::Opaque }, double_sided: glass, cull_mode: if glass { None } else { Some(bevy::render::render_resource::Face::Back) }, ..default() }, extension: Room { room: Kind { kind, night: 0.0, low: 0.0, spare: 0.0 } } });
    // The screens light the room at night, each in its own colour. By day the sun is ten thousand times stronger.
    for (way, c, lm) in [(-80.0, Color::srgb(0.70, 0.84, 1.0), 26.0), (-40.0, Color::srgb(0.45, 0.72, 1.0), 26.0), (0.0, Color::srgb(0.50, 0.95, 0.78), 26.0), (40.0, Color::srgb(0.50, 0.74, 1.0), 26.0), (80.0, Color::srgb(0.66, 0.86, 1.0), 26.0)] { let (x, y) = round(way, 0.0, -0.02); if let Some((f, p, t, v)) = put(x, y, 1.42, 0.0, 0.0) { commands.spawn((f, p, t, v, PointLight { color: c, intensity: lm, range: 5.0, radius: 0.35, ..default() })); } }
    { let (x, y) = round(96.0, 0.35, -0.06); if let Some((f, p, t, v)) = put(x, y, 1.40, 0.0, 0.0) { commands.spawn((f, p, t, v, PointLight { color: Color::srgb(1.0, 0.74, 0.46), intensity: 60.0, range: 4.0, radius: 0.05, ..default() })); } }
    if let Some((f, p, t, v)) = put(0.0, -1.2, 4.2, 0.0, 0.0) { commands.spawn((f, p, t, v, PointLight { color: Color::srgb(0.70, 0.80, 1.0), intensity: 34.0, range: 9.0, radius: 0.4, ..default() })); }
    // The same tower again, with windows one can look through, and the glass that belongs in them.
    if let Some((_, m)) = a.models.iter().find(|m| m.0 == TOWER) { commands.spawn((Furniture, common::mirrored(), NotShadowCaster, Mesh3d(meshes.add(crate::desk::panes())), MeshMaterial3d(room(1.0, true)), MapPos(geo::to_map(m.lat, m.lon, ground)), Transform::from_rotation(geo::attitude(m.lat, m.lon, m.heading, 0.0, 0.0).as_quat()), Visibility::default())); }
    if let Some((_, m)) = a.models.iter().find(|m| m.0 == TOWER) { commands.spawn((Furniture, Parked(format!("buildings/{TOWER}-open")), MapPos(geo::to_map(m.lat, m.lon, ground)), Transform::from_rotation(geo::attitude(m.lat, m.lon, m.heading, 0.0, 0.0).as_quat()), Visibility::default())); }
    let Some(b) = put(0.0, 0.0, 0.0, 0.0, 0.0) else { return };
    // Glass over a lamp of its own: as bright by day as by night, but by day the sky shows in it too.
    let faces = Shows::ALL.map(|what| { let image = images.add(Image::new_fill(Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 }, TextureDimension::D2, &[8, 20, 24, 255], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)); if let Some(mut i) = images.get_mut(&image) { i.sampler = ImageSampler::linear() }
        (what, paints.add(StandardMaterial { base_color: Color::linear_rgb(0.004, 0.004, 0.005), emissive: LinearRgba::rgb(1.0, 1.0, 1.0), emissive_texture: Some(image.clone()), perceptual_roughness: 0.22, reflectance: 0.35, ..default() }), image) });
    commands.spawn((b, common::mirrored(), Mesh3d(meshes.add(crate::desk::desk())), MeshMaterial3d(room(0.0, false)))).with_children(|c| {
        let (large, small) = (meshes.add(Rectangle::new(crate::desk::SCREEN.x, crate::desk::SCREEN.y)), meshes.add(Rectangle::new(crate::desk::PANEL.x, crate::desk::PANEL.y))); let mut n = 0;
        for k in -crate::desk::EACH_WAY..=crate::desk::EACH_WAY { let face = |what: Shows| MeshMaterial3d(faces.iter().find(|f| f.0 == what).unwrap().1.clone());
            c.spawn((common::mirrored(), NotShadowCaster, Mesh3d(large.clone()), face(Shows::LARGE[(k + crate::desk::EACH_WAY) as usize]), crate::desk::screen(k)));
            if crate::desk::touch(k) { c.spawn((common::mirrored(), NotShadowCaster, Mesh3d(small.clone()), face(Shows::SMALL[n]), crate::desk::panel(k))); n += 1 } }
        for (what, _, image) in faces.iter().cloned() { c.spawn((Shown { what, image, task: None, wait: 0.0 }, Transform::default(), Visibility::default())); }
    });
}

const LINE: &str = "#2f66bd"; const PALE: &str = "#93b8ee"; const LIGHT: &str = "#eef6ff"; const CALL: &str = "#ff7cbc";
fn page(inside: &str) -> String { format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{inside}</svg>") }
fn words(o: &mut String, x: f64, y: f64, size: f64, colour: &str, anchor: &str, t: &str) { let _ = write!(o, "<text x=\"{x:.1}\" y=\"{y:.1}\" fill=\"{colour}\" font-size=\"{size}\" text-anchor=\"{anchor}\">{t}</text>"); }
fn line(o: &mut String, d: &str, colour: &str, wide: f64) { let _ = write!(o, "<path d=\"{d}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"{wide}\"/>"); }
const AIR: [&str; 6] = ["final", "climb", "hold", "join", "guided", "away"];
/// Everybody within twelve miles, north at the top.
fn air(a: &Airport, moves: &Movements) -> String {
    let mut o = String::new(); let (cx, cy, k) = (480.0, 300.0, 23.0 / 1852.0); let to = |lat: f64, lon: f64| { let (d, b) = geo::distance_bearing((a.lat, a.lon), (lat, lon)); let r = b.to_radians(); (cx + d * k * r.sin(), cy - d * k * r.cos()) };
    for n in [4.0, 8.0, 12.0, 16.0] { let r = n * 23.0; let _ = write!(o, "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"{r}\" fill=\"none\" stroke=\"{LINE}\" stroke-width=\"1.5\"/>"); words(&mut o, cx + 6.0, cy - r + 23.0, 20.0, PALE, "start", &format!("{n:.0}")) }
    for r in &a.runways { let ends = [r.at(-14_000.0, 0.0), r.at(r.length_m() + 14_000.0, 0.0)].map(|p| to(p.0, p.1)); line(&mut o, &format!("M {:.1} {:.1} L {:.1} {:.1}", ends[0].0, ends[0].1, ends[1].0, ends[1].1), LINE, 1.5); let e = [r.at(0.0, 0.0), r.at(r.length_m(), 0.0)].map(|p| to(p.0, p.1)); line(&mut o, &format!("M {:.1} {:.1} L {:.1} {:.1}", e[0].0, e[0].1, e[1].0, e[1].1), LIGHT, 3.5) }
    for m in moves.all.iter().filter(|m| AIR.contains(&m.stage)) { let (lat, lon, _) = geo::from_map(m.pos); let (x, y) = to(lat, lon); if !(10.0..950.0).contains(&x) || !(10.0..590.0).contains(&y) { continue } let c = if m.wish.is_some() { CALL } else { LIGHT };
        let _ = write!(o, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"10\" height=\"10\" fill=\"{c}\"/>", x - 5.0, y - 5.0); line(&mut o, &format!("M {x:.1} {y:.1} L {:.1} {:.1}", x + 26.0, y - 18.0), c, 1.5); words(&mut o, x + 29.0, y - 22.0, 27.0, c, "start", &m.call); words(&mut o, x + 29.0, y + 3.0, 23.0, c, "start", &format!("{:03.0}  {:.0}", m.alt_ft / 100.0, m.kt)) }
    words(&mut o, 20.0, 42.0, 30.0, PALE, "start", "Approach"); page(&o)
}
/// The airport from above, runways across the screen.
fn surface(a: &Airport, moves: &Movements) -> String {
    let long = a.runways.iter().max_by(|x, y| x.length_m().total_cmp(&y.length_m())).unwrap(); let turn = (long.heading(0) - 90.0).to_radians(); let raw = |lat: f64, lon: f64| { let (d, b) = geo::distance_bearing((a.lat, a.lon), (lat, lon)); let r = b.to_radians() - turn; (d * r.sin(), -d * r.cos()) };
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN]; for p in a.runways.iter().flat_map(|r| [r.at(0.0, 0.0), r.at(r.length_m(), 0.0)]).chain(a.spots.iter().map(|s| (s.0.lat, s.0.lon))) { let (x, y) = raw(p.0, p.1); b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)] }
    let k = (900.0 / (b[2] - b[0])).min(500.0 / (b[3] - b[1]).max(1.0)); let (mx, my) = ((b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5); let to = |lat: f64, lon: f64| { let (x, y) = raw(lat, lon); (480.0 + (x - mx) * k, 310.0 + (y - my) * k) }; let mut o = String::new();
    let trace = |l: &[(f64, f64)]| { let mut d = String::new(); let mut last = (f64::MAX, f64::MAX); for (i, p) in l.iter().enumerate() { let q = to(p.0, p.1); if i > 0 && i + 1 < l.len() && (q.0 - last.0).hypot(q.1 - last.1) < 3.0 { continue } let _ = write!(d, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, q.0, q.1); last = q } d };
    for l in &a.lines { line(&mut o, &trace(l), "#12402b", (24.0 * k).max(3.2)) } for l in &a.lines { line(&mut o, &trace(l), "#3f9f6b", 0.8) } for r in &a.runways { let wide = (r.width_m * k).max(4.0); line(&mut o, &trace(&[r.at(0.0, 0.0), r.at(r.length_m(), 0.0)]), "#08140f", wide.max(6.0)); for (e, n) in [(-90.0, &r.names.0), (r.length_m() + 90.0, &r.names.1)] { let p = r.at(e, 0.0); let q = to(p.0, p.1); words(&mut o, q.0.clamp(30.0, 930.0), q.1 + 8.0, 24.0, "#e9fff2", "middle", n) } }
    for m in moves.all.iter().filter(|m| !AIR.contains(&m.stage)) { let (lat, lon, _) = geo::from_map(m.pos); let (x, y) = to(lat, lon); let rest = m.stage == "gate" && m.wish.is_none(); let c = if m.wish.is_some() { CALL } else if rest { "#9bd9b6" } else { "#ffffff" }; let _ = write!(o, "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{}\" fill=\"{c}\"/>", if rest { 3.0 } else { 5.5 }); if !rest { let left = x > 700.0; let wide = m.call.len() as f64 * 12.6 + 14.0; let (tx, ty) = (if left { x - 12.0 - wide } else { x + 12.0 }, y - 34.0); let _ = write!(o, "<rect x=\"{tx:.1}\" y=\"{ty:.1}\" width=\"{wide:.1}\" height=\"29\" fill=\"{}\"/>", if m.wish.is_some() { "#ff7cbc" } else { "#0b2a1b" }); words(&mut o, tx + 7.0, ty + 22.0, 22.0, if m.wish.is_some() { "#2a0418" } else { "#ffffff" }, "start", &m.call) } }
    words(&mut o, 20.0, 42.0, 30.0, "#e9fff2", "start", "Ground"); page(&o)
}
fn weather(a: &Airport, w: &Weather, clock: &Clock, duty: &Duty) -> String {
    let mut o = String::new(); let h = clock.hours.rem_euclid(24.0); words(&mut o, 30.0, 52.0, 26.0, PALE, "start", &a.name.replace('&', "and")); words(&mut o, 930.0, 52.0, 26.0, PALE, "end", "UTC"); words(&mut o, 930.0, 150.0, 92.0, LIGHT, "end", &format!("{:02}:{:02}", h as u32, (h.fract() * 60.0) as u32));
    words(&mut o, 30.0, 150.0, 92.0, LIGHT, "start", &format!("{:03.0}/{:02.0}", duty.wind.0, duty.wind.1)); words(&mut o, 30.0, 186.0, 20.0, PALE, "start", "Wind, degrees and knots"); line(&mut o, "M 30 220 L 930 220", LINE, 2.0);
    for (i, (name, v)) in [("QNH", format!("{:.0}", w.qnh_hpa.floor())), ("Visibility", if w.visibility_km >= 10.0 { "10 km+".into() } else { format!("{:.1} km", w.visibility_km) }), ("Landed", duty.landed.to_string()), ("Sent off", duty.departed.to_string())].into_iter().enumerate() { let (x, y) = (30.0 + (i % 2) as f64 * 470.0, 320.0 + (i / 2) as f64 * 150.0); words(&mut o, x, y, 64.0, LIGHT, "start", &v); words(&mut o, x, y + 34.0, 20.0, PALE, "start", name) } page(&o)
}
fn plain(t: &str) -> String { t.replace('&', "and").replace('<', "") }
fn box_(o: &mut String, x: f64, y: f64, w: f64, h: f64, colour: &str) { let _ = write!(o, "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"{colour}\"/>"); }
fn asks(w: Wish) -> &'static str { match w { Wish::Land => "to land", Wish::Push => "push back", Wish::Taxi => "taxi", Wish::Cross => "to cross", Wish::Depart => "departure", Wish::TakeOff => "take-off", Wish::Approach => "approach", Wish::Divert => "to divert" } }
/// Everybody on a strip of their own, blue for those who come in and yellow for those who leave.
fn strips(moves: &Movements) -> String {
    let mut o = String::new(); box_(&mut o, 0.0, 0.0, 960.0, 56.0, "#24414f"); for (x, t) in [(24.0, "Flight"), (300.0, "From, to"), (590.0, "Runway"), (720.0, "Now")] { words(&mut o, x, 38.0, 24.0, "#d9e8ee", "start", t) }
    let mut all: Vec<_> = moves.all.iter().filter(|m| m.stage != "gate" || m.wish.is_some()).collect(); all.sort_by_key(|m| (m.wish.is_none(), !AIR.contains(&m.stage), m.id));
    for (i, m) in all.iter().take(9).enumerate() { let y = 66.0 + i as f64 * 59.0; let leaves = matches!(m.stage, "gate" | "push" | "out" | "takeoff" | "climb"); box_(&mut o, 10.0, y, 940.0, 53.0, if leaves { "#ffe59a" } else { "#b9d8ff" }); box_(&mut o, 10.0, y, 9.0, 53.0, if m.trouble.is_some() { "#d3122e" } else if m.wish.is_some() { "#c2187a" } else if leaves { "#d8a400" } else { "#2f73d0" });
        words(&mut o, 30.0, y + 36.0, 27.0, "#0c1a22", "start", &m.call); let place = plain(if leaves { &m.dest } else { &m.from }); words(&mut o, 300.0, y + 36.0, 23.0, "#2b414d", "start", &place.chars().take(20).collect::<String>()); words(&mut o, 600.0, y + 36.0, 27.0, "#0c1a22", "start", &m.runway);
        let now = match (m.wish, m.stage) { (Some(w), _) => asks(w).to_string(), (None, "final") => format!("{:.0} nm", m.nm.max(0.0)), (None, "hold") => "holds".into(), (None, "roll") => "landed".into(), (None, "takeoff") => "takes off".into(), (None, s) if AIR.contains(&s) => format!("{:.0} ft", (m.alt_ft / 100.0).round() * 100.0), _ => "taxies".into() }; words(&mut o, 720.0, y + 36.0, 25.0, if m.wish.is_some() { "#a01066" } else { "#0c1a22" }, "start", &now) }
    page(&o)
}
/// The runways, who is on them or about to be, and what the wind does there.
fn runways(a: &Airport, moves: &Movements, duty: &Duty) -> String {
    let mut o = String::new(); words(&mut o, 24.0, 44.0, 30.0, LIGHT, "start", "Runways"); words(&mut o, 936.0, 44.0, 26.0, PALE, "end", &format!("{:03.0} / {:.0} kt", duty.wind.0, duty.wind.1)); let high = 530.0 / a.runways.len().clamp(1, 4) as f64;
    for (i, r) in a.runways.iter().take(4).enumerate() { let y = 70.0 + i as f64 * high; let mine = |n: &str| *n == *r.names.0 || *n == *r.names.1; let on = moves.all.iter().find(|m| mine(&m.runway) && matches!(m.stage, "roll" | "takeoff")); let soon = moves.all.iter().filter(|m| mine(&m.runway) && m.stage == "final" && m.nm < 6.0).min_by(|p, q| p.nm.total_cmp(&q.nm));
        let end = moves.all.iter().find(|m| mine(&m.runway)).map_or(0, |m| usize::from(m.runway == r.names.1)); let (state, colour) = match (on, soon) { (Some(m), _) => (m.call.clone(), "#ff5a4f"), (None, Some(m)) => (format!("{}, {:.0} nm", m.call, m.nm.max(0.0)), "#ffc93c"), _ => ("Free".into(), "#43e08a") };
        box_(&mut o, 120.0, y + 8.0, 720.0, (high * 0.30).min(70.0), "#0a1430"); let h = (high * 0.30).min(70.0); for n in 0..18 { let x = 134.0 + n as f64 * 40.0; box_(&mut o, x, y + 6.0 + h * 0.5, 20.0, 3.0, "#c9d8ff"); for e in [y + 6.0, y + 6.0 + h] { box_(&mut o, x, e, 5.0, 5.0, colour) } }
        words(&mut o, 104.0, y + 20.0 + h * 0.5, 34.0, LIGHT, "end", &r.names.0); words(&mut o, 856.0, y + 20.0 + h * 0.5, 34.0, LIGHT, "start", &r.names.1);
        let off = (duty.wind.0 - r.heading(end)).to_radians(); let (head, side) = (duty.wind.1 * off.cos(), duty.wind.1 * off.sin()); words(&mut o, 120.0, y + h + 52.0, 32.0, colour, "start", &state); words(&mut o, 840.0, y + h + 52.0, 24.0, PALE, "end", &format!("{} {:.0} kt, side {:.0} kt", if head < -0.5 { "tail" } else { "head" }, head.abs(), side.abs())) }
    page(&o)
}
/// Whoever waits for a word from the tower, the longest first.
fn waiting(moves: &Movements) -> String {
    let mut o = String::new(); let mut all: Vec<_> = moves.all.iter().filter_map(|m| m.wish.map(|w| (m, w))).collect(); all.sort_by(|p, q| q.0.waited.total_cmp(&p.0.waited)); words(&mut o, 24.0, 58.0, 38.0, PALE, "start", if all.is_empty() { "Nobody waits" } else { "Waiting for you" });
    for (i, (m, w)) in all.iter().take(5).enumerate() { let y = 84.0 + i as f64 * 101.0; box_(&mut o, 16.0, y, 928.0, 90.0, if m.trouble.is_some() { "#8d1226" } else if m.waited > 60.0 { "#7a1550" } else { "#1d4f8f" }); words(&mut o, 40.0, y + 59.0, 42.0, "#ffffff", "start", &m.call); words(&mut o, 500.0, y + 58.0, 36.0, "#cfe2ff", "start", asks(*w)); words(&mut o, 920.0, y + 59.0, 40.0, "#ffffff", "end", &format!("{}:{:02}", m.waited as u32 / 60, m.waited as u32 % 60)) }
    page(&o)
}
const TOWER: &str = "LFLL-BAT-TECH-TOWER";
/// While somebody works in a tower its closed twin is out of sight.
pub fn open(duty: Res<Duty>, mut was: Local<bool>, mut all: Query<(&Parked, &MapPos, &mut Visibility), Without<Furniture>>) {
    if !duty.on && !*was { return } *was = duty.on; for (n, at, mut v) in &mut all { if n.0.len() != "buildings/".len() + TOWER.len() || !n.0.ends_with(TOWER) { continue } let want = if duty.on && duty.seat.is_some_and(|s| s.0.distance(at.0) < 120.0) { Visibility::Hidden } else { Visibility::Inherited }; if *v != want { *v = want } }
}
/// Draws the lists of shapes for a screen; the painting itself happens away from the picture.
fn drawing(svg: &str, back: &str) -> Option<canvas::List> {
    thread_local! { static FONTS: Fonts = Fonts::new(vec![common::sim::root().join("assets/ui")]) } let c = Canvas::new(SIZE, (SIZE.0 as f64, SIZE.1 as f64), FONTS.with(Clone::clone)); c.set_back(back); c.root.svg(svg, &|_, w, _| if w == "bold" { "B612-Bold.ttf".into() } else { "B612-Regular.ttf".into() }).ok()?; Some(c.list(1.0))
}
/// Keeps the screens alive, each once a second and a half and never two in one frame.
#[allow(clippy::too_many_arguments)]
pub fn show(duty: Res<Duty>, setup: Res<Setup>, moves: Res<Movements>, sky: Res<Weather>, clock: Res<Clock>, time: Res<Time<Real>>, mut all: Query<&mut Shown>, mut images: ResMut<Assets<Image>>, sun: Res<common::Sun>, mut rooms: ResMut<Assets<Made<Room>>>) {
    if !duty.on || all.is_empty() { return } let Start::Stand { airport, .. } = &setup.start else { return }; let Some(a) = airports().iter().find(|a| a.icao == *airport) else { return }; let mut one = false;
    let late: Vec<_> = rooms.iter().filter(|r| (r.1.extension.room.night - sun.night).abs() > 0.02).map(|r| r.0).collect(); for id in late { if let Some(mut m) = rooms.get_mut(id) { m.extension.room.night = sun.night } }
    for mut s in &mut all { s.wait -= time.delta_secs();
        if let Some(t) = &mut s.task { if let Some(bytes) = block_on(poll_once(t)) { if let Some(mut i) = images.get_mut(&s.image) { i.data = Some(bytes) } s.task = None } continue }
        if s.wait > 0.0 || one { continue } one = true; s.wait = if s.what == Shows::Weather { 4.0 } else { 1.5 }; let svg = match s.what { Shows::Air => air(a, &moves), Shows::Ground => surface(a, &moves), Shows::Weather => weather(a, &sky, &clock, &duty), Shows::Strips => strips(&moves), Shows::Runways => runways(a, &moves, &duty), Shows::Waiting => waiting(&moves) };
        s.task = drawing(&svg, s.what.back()).map(|l| AsyncComputeTaskPool::get().spawn(async move { Painter::default().paint(&l).to_vec() })) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_tower_stands_clear_of_the_runways_and_near_them() {
        let mut n = 0; for a in airports().iter().filter(|a| a.cab.is_some()) { n += 1; let (s, up) = a.cab.clone().unwrap(); let near = a.runways.iter().map(|r| { let (x, y) = r.along_right(s.lat, s.lon); let past = (-x).max(x - r.length_m()).max(0.0); y.hypot(past) }).fold(f64::MAX, f64::min); println!("{}: {near:.0} m from a runway, looks {:.0}, model at {:?}", a.icao, outlook(a), a.models.iter().find(|m| m.0.contains("TOWER")).map(|m| (m.1.lat, m.1.lon)));
            assert!(near > 150.0 && near < 2_600.0 && up > 20.0 && a.major(), "{}", a.icao); assert!(a.spots.iter().all(|p| geo::distance_bearing((p.0.lat, p.0.lon), (s.lat, s.lon)).0 > 12.0), "{}: an aircraft stands in it", a.icao) }
        assert_eq!(n, 7);
    }
    /// Set LOOK to a folder to see them.
    #[test] fn the_screens_show_who_is_about() {
        let a = airports().iter().find(|a| a.icao == "LFLL").unwrap(); let r = &a.runways[0]; let m = |id: u32, stage: &'static str, p: (f64, f64), wish| common::radio::Movement { id, call: common::radio::flight_name(id).0, spoken: String::new(), stage, wish, waited: 0.0, held: false, cleared: false, runway: "35L".into(), cross: String::new(), stand: String::new(), nm: 5.0, pos: geo::to_map(p.0, p.1, 700.0), kt: 140.0, alt_ft: 2_300.0, ..Default::default() };
        let moves = Movements { field: Some(0), all: vec![m(1, "final", r.at(-9_000.0, 0.0), Some(common::radio::Wish::Land)), m(2, "climb", r.at(12_000.0, 900.0), None), m(3, "out", r.at(900.0, 180.0), None), m(4, "gate", (a.spots[3].0.lat, a.spots[3].0.lon), None)] };
        for (n, what, svg) in [("air", Shows::Air, air(a, &moves)), ("ground", Shows::Ground, surface(a, &moves)), ("weather", Shows::Weather, weather(a, &Weather::default(), &Clock::default(), &Duty::default())), ("strips", Shows::Strips, strips(&moves)), ("runways", Shows::Runways, runways(a, &moves, &Duty { wind: (290.0, 12.0), ..default() })), ("waiting", Shows::Waiting, waiting(&moves))] { let t = std::time::Instant::now(); let l = drawing(&svg, what.back()).unwrap(); assert!(l.items.len() > 4, "{n}: {}", l.items.len()); let b = Painter::default().paint(&l).to_vec(); println!("{n}: {} shapes, {:?}", l.items.len(), t.elapsed()); assert_eq!(b.len(), (SIZE.0 * SIZE.1 * 4) as usize); let light = b.as_chunks::<4>().0.iter().filter(|p| p[1] > 150).count(); assert!(light > 300, "{n} is dark: {light}");
            if let Some(d) = std::env::var_os("LOOK") { image::RgbaImage::from_raw(SIZE.0, SIZE.1, b).unwrap().save(std::path::Path::new(&d).join(format!("cab-{n}.png"))).unwrap() } }
    }
    #[test] fn nothing_stands_in_the_glass() { for (name, desk, right, ahead, _) in THINGS { let (x, y) = round(desk, right, ahead); assert!(x.hypot(y) < 3.6, "{name}"); let f = common::sim::root().join(format!("assets/scenery/cab/{name}.bin")); assert!(f.exists(), "{}", f.display()) } }
}
