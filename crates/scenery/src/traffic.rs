//! Puts the airliners of [`crate::jet`] into the picture: their bodies, their lights, the smoke of their tyres and the whirls they leave in the air.
use crate::{jet::{Event, Field, Jet, Player}, parked::{Fleet, Parked}, taxi::{Net, heading, way}};
use bevy::{asset::RenderAssetUsages, render::render_resource::{Extent3d, TextureDimension, TextureFormat}, light::NotShadowCaster, math::{DVec2, DVec3}, platform::collections::HashMap, prelude::*, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}, window::Window};
use common::{liner::{Frame, liner_of}, Moved, Replay, Track, radio::{Duty, Movement, Movements, Order, flight_name}, Air, Canvas, Dust, Eye, Flight, Land, MapPos, Other, Paused, Puff, Settings, Setup, Stage, Start, Sun, Traffic, Wake, Weather, geo, world::airports};

/// Traffic is about while the player is within this many metres of the airport.
const NEAR: f64 = 22_000.0;
#[derive(Resource, Default)] pub struct Busy { field: Option<(usize, Field)>, coming: Option<(usize, Task<Field>)>, bodies: HashMap<u32, Body>, /// Where everybody was, for watching a flight again.
    seen: HashMap<u32, Track<(Other, bool)>>, run: u32 }
/// The map frame has moved.
pub fn turn(m: On<Moved>, mut b: ResMut<Busy>) { for t in b.seen.values_mut() { for (_, (o, _)) in &mut t.0 { o.pos = m.turn.point(o.pos); o.vel = m.turn.rot * o.vel; o.rot = m.turn.rot * o.rot } } }
impl Busy { /// The body of whoever stands at this spot or is on the way to it.
    pub fn visitor(&self, spot: usize) -> Option<&'static Frame> { self.field.as_ref().and_then(|(_, f)| f.jets.iter().find(|j| j.gate().is_some_and(|g| f.net.gates[g].spot == spot)).map(|j| j.frame())) }
    /// Somebody who came by air is being unloaded at this one of the airport's spots.
    pub fn boarding(&self, spot: usize) -> bool { self.field.as_ref().is_some_and(|(_, f)| f.jets.iter().any(|j| j.boarding().is_some_and(|g| f.net.gates[g].spot == spot))) } }
struct Body { old: Option<(Entity, u8)>,  hull: Entity, lamps: Entity, name: String, last: DVec3 }
/// The lights of one aircraft: whether it uses the strong ones, and whether anybody is on board at all.
#[derive(Component, Default)] pub struct Lit { bright: bool, awake: bool, id: u32 }
#[derive(Clone, Copy, PartialEq)] enum Kind { Steady, Beacon, Strobe, Landing }
/// What a strong lamp does to the eye: a soft star around it. It belongs to the bulb with this number.
#[derive(Component)] pub struct Glare(usize);
fn star() -> Image {
    const N: usize = 128; let mut d = Vec::with_capacity(N * N * 4);
    for j in 0..N { for i in 0..N { let (x, y) = ((i as f32 + 0.5) / N as f32 * 2.0 - 1.0, (j as f32 + 0.5) / N as f32 * 2.0 - 1.0); let r = x.hypot(y); let edge = (1.0 - r).clamp(0.0, 1.0); let ray = |a: f32| { let (s, c) = a.sin_cos(); let (u, v) = (x * c + y * s, y * c - x * s); (-(v * 60.0).powi(2)).exp() * (1.0 - u.abs()).max(0.0).powi(3) }; let l = edge * edge * (0.9 * (-(r * 13.0).powi(2)).exp() + 0.10 / (1.0 + (r * 9.0).powi(2)) + 0.10 * (ray(0.4) + ray(1.45) + ray(2.5))); let l = (l.clamp(0.0, 1.0) * 255.0) as u8; d.extend([l, l, l, 255]) } }
    Image::new(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, d, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD)
}
#[derive(Component)] pub struct Bulb { kind: Kind, colour: Vec3, candela: f32, /// The middle of where it shines, and the cosine at the edge.
    to: Vec3, edge: f32 }
/// Where an A320 carries its lights, in metres right, up and back from the ground below its middle.
const BULBS: [(Kind, [f32; 3], [f32; 3], f32, [f32; 3], f32); 10] = [
    (Kind::Steady, [-17.0, 4.3, 2.6], [1.0, 0.04, 0.02], 45.0, [-0.77, 0.0, -0.64], -0.2), (Kind::Steady, [17.0, 4.3, 2.6], [0.04, 1.0, 0.25], 45.0, [0.77, 0.0, -0.64], -0.2), (Kind::Steady, [0.0, 5.3, 17.9], [1.0, 0.95, 0.85], 30.0, [0.0, 0.0, 1.0], 0.1),
    (Kind::Beacon, [0.0, 6.15, -1.5], [1.0, 0.05, 0.02], 220.0, [0.0, 1.0, 0.0], -0.35), (Kind::Beacon, [0.0, 1.55, 0.5], [1.0, 0.05, 0.02], 220.0, [0.0, -1.0, 0.0], -0.35),
    (Kind::Strobe, [-17.1, 4.3, 2.9], [1.0, 1.0, 1.0], 2_600.0, [-0.8, 0.0, -0.2], -0.9), (Kind::Strobe, [17.1, 4.3, 2.9], [1.0, 1.0, 1.0], 2_600.0, [0.8, 0.0, -0.2], -0.9),
    (Kind::Landing, [-3.1, 2.1, -6.6], [1.0, 0.96, 0.88], 160_000.0, [0.0, -0.05, -1.0], 0.86), (Kind::Landing, [3.1, 2.1, -6.6], [1.0, 0.96, 0.88], 160_000.0, [0.0, -0.05, -1.0], 0.86),
    // On the nose leg.
    (Kind::Landing, [0.0, 1.75, -14.6], [1.0, 0.96, 0.88], 60_000.0, [0.0, -0.05, -1.0], 0.80)];

/// The same bulb on another body, in the order of [`BULBS`].
fn bulb_at(f: &Frame, n: usize) -> Vec3 { let left = |p: [f32; 3]| Vec3::new(-p[0], p[1], p[2]); if f.size == 0 { return BULBS[n].1.into() } match n { 0 => left(f.tip), 1 => f.tip.into(), 2 => f.end.into(), 3 => Vec3::new(0.0, f.top, -1.5), 4 => Vec3::new(0.0, f.belly - 0.1, 0.5), 5 => left(f.tip) + Vec3::new(-0.1, 0.0, 0.3), 6 => Vec3::from(f.tip) + Vec3::new(0.1, 0.0, 0.3), 7 => left(f.root), 8 => f.root.into(), _ => f.leg.into() } }

/// The model for what it does now. The long ones look the same standing and rolling.
fn look(id: u32, way: &str) -> String { let l = liner_of(id); format!("{}/{}", if l.frame.size > 0 && way == "moving" { "parked" } else { way }, l.file) }
fn name(j: &Jet) -> String { look(j.id, if !j.gear { "flying" } else if j.at_gate() { "parked" } else { "moving" }) }
fn clear(busy: &mut Busy, traffic: &mut Traffic, commands: &mut Commands) { for (_, b) in busy.bodies.drain() { if let Some((e, _)) = b.old { commands.entity(e).try_despawn(); } commands.entity(b.hull).try_despawn(); commands.entity(b.lamps).try_despawn(); } busy.field = None; busy.coming = None; if !traffic.planes.is_empty() || !traffic.wakes.is_empty() { *traffic = default() } }

/// Everything moves. Runs in [`common::Frame::Camera`], so that what is seen and heard of it is of this frame.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly((time, paused, stage, replay): (Res<Time>, Res<Paused>, Res<State<Stage>>, Res<Replay>), (settings, setup, weather, air, cleared): (Res<Settings>, Res<Setup>, Res<Weather>, Res<Air>, Option<Res<common::radio::Cleared>>), (duty, mut orders, mut moves, mut numbers, mut elsewhere): (Res<Duty>, MessageReader<Order>, ResMut<Movements>, Local<HashMap<usize, String>>, Local<HashMap<usize, Vec<(String, f64)>>>), flight: Res<Flight>, land: Option<Res<Land>>, mut busy: ResMut<Busy>, mut traffic: ResMut<Traffic>, mut fleet: ResMut<Fleet>,
    mut puffs: MessageWriter<Puff>, mut commands: Commands, mut hulls: Query<(&mut MapPos, &mut Transform, Option<&mut Lit>)>, mut bulb: Local<Option<(Handle<Mesh>, Handle<Mesh>, Handle<Image>)>>, mut images: ResMut<Assets<Image>>, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<StandardMaterial>>) {
    let busy = &mut *busy; let Some(land) = land else { return };
    if *stage.get() != Stage::Flying || !settings.traffic && !duty.on { orders.clear(); if moves.field.is_some() { *moves = default(); numbers.clear() } return clear(busy, &mut traffic, &mut commands) }
    if replay.on {
        orders.clear(); traffic.planes.clear();
        for (id, b) in &busy.bodies {
            // Who was not there yet waits under the ground.
            let was = busy.seen.get(id).and_then(|t| t.at(replay.at)).map(|(a, next)| { let (mut o, bright) = a.1; if let Some(n) = next { let u = ((replay.at - a.0) / (n.0 - a.0).max(1e-6)).clamp(0.0, 1.0); if n.0 - a.0 < 1.0 { o.pos = o.pos.lerp(n.1.0.pos, u); o.rot = o.rot.slerp(n.1.0.rot, u); o.vel = o.vel.lerp(n.1.0.vel, u) } } (o, bright) });
            for e in [b.hull, b.lamps].into_iter().chain(b.old.map(|o| o.0)) { if let Ok((mut p, mut t, lit)) = hulls.get_mut(e) { match &was { Some((o, bright)) => { p.0 = o.pos - o.rot * DVec3::Y * 3.0; t.rotation = o.rot.as_quat(); if let Some(mut l) = lit { (l.bright, l.awake) = (*bright, o.awake) } } None => { let (_, _, h) = geo::from_map(p.0); if h > -3_000.0 { let up = geo::up_at(p.0); p.0 -= up * 6_000.0 } } } } }
            if let Some((o, _)) = was { traffic.planes.push(o) }
        }
        return
    }
    if busy.run != replay.run { busy.run = replay.run; busy.seen.clear() }
    let (lat, lon, alt) = (flight.lat, flight.lon, flight.alt_ft * 0.3048); let far = |k: usize| geo::distance_bearing((lat, lon), (airports()[k].lat, airports()[k].lon)).0;
    if busy.field.as_ref().is_some_and(|f| far(f.0) > NEAR * 1.3) { *moves = default(); numbers.clear(); clear(busy, &mut traffic, &mut commands) }
    let player = |net: &Net| { let at = net.local(lat, lon); let ground = geo::level(lat, lon).inverse() * flight.vel; Player { at, high: alt, vel: DVec2::new(ground.x, -ground.z), on_ground: flight.on_ground, first: cleared.as_ref().is_some_and(|c| c.mayday) } };
    if busy.field.is_none() {
        if let Some((k, task)) = &mut busy.coming { let Some(f) = block_on(poll_once(task)) else { return }; busy.field = Some((*k, f)); busy.coming = None }
        else { let Some(k) = (0..airports().len()).find(|&k| airports()[k].major() && far(k) < NEAR) else { return }; let a = &airports()[k]; let land = land.clone();
            // The player's runway decides which way everybody goes, then the wind.
            let chosen = match &setup.start { Start::Runway { airport, runway } | Start::Final { airport, runway, .. } if *airport == a.icao => a.runways.iter().find_map(|r| if r.names.0 == *runway { Some(1.0) } else if r.names.1 == *runway { Some(-1.0) } else { None }), _ => None };
            let sign = chosen.unwrap_or_else(|| if weather.wind_kt < 4.0 { -1.0 } else if (weather.wind_from as f64 - a.runways[0].heading(0)).to_radians().cos() > 0.0 { 1.0 } else { -1.0 });
            let net = Net::new(a, |i| !crate::field::resting(a, i) && !(flight.on_ground && { let s = &a.spots[i].0; geo::distance_bearing((lat, lon), (s.lat, s.lon)).0 < 45.0 })); let me = player(&net); let seed = 0x9E37_79B9 ^ (time.elapsed_secs_f64() * 1e3) as u64;
            busy.coming = Some((k, AsyncComputeTaskPool::get().spawn(async move { let origin = net.lat_lon(DVec2::ZERO); let _ = origin; let floor = a.elevation_m; let place = net.lat_lon(DVec2::ZERO); let scale = (net.lat_lon(DVec2::X).1 - place.1, net.lat_lon(DVec2::Y).0 - place.0);
                let ground = move |p: DVec2| land.ground(place.0 + p.y * scale.1, place.1 + p.x * scale.0).height; Field::new(net, floor, sign, seed, &me, &ground) }))); return }
    }
    let Some((k, field)) = &mut busy.field else { return }; let k = *k; let dt = if paused.0 { 0.0 } else { time.delta_secs_f64().min(0.1) }; let me = player(&field.net);
    let place = field.net.lat_lon(DVec2::ZERO); let scale = (field.net.lat_lon(DVec2::X).1 - place.1, field.net.lat_lon(DVec2::Y).0 - place.0); let ground = |p: DVec2| land.ground(place.0 + p.y * scale.1, place.1 + p.x * scale.0).height;
    if duty.on { field.command() } field.luck = if std::env::var_os("TROUBLE").is_some() { 9.0 } else { [0.0, 1.0, 3.0][settings.alarms.min(2) as usize] }; field.gusts = (weather.wind_kt + weather.gust_kt) as f64 * 0.468; for Order(id, p) in orders.read() { if duty.on && let Some(j) = field.jets.iter_mut().find(|j| j.id == *id) { j.told(*p) } }
    let mut events = vec![]; if dt > 0.0 { field.step(dt, &me, &ground, &mut events) }
    let map = |p: DVec2, high: f64| { let (lat, lon) = field.net.lat_lon(p); geo::to_map(lat, lon, high) };
    for e in events { let Event::Touch { at, heading: h, speed, track } = e else { continue }; let (f, side) = (way(h), way(h + 90.0)); for s in [-track, track] { for k in 0..18 { let odd = ((k * 7 + 3) % 18) as f64 / 18.0; let p = at + side * (s + odd * 1.1 - 0.55) + f * (k as f64 * 1.0 - 3.0); let v = f * speed * (0.06 + 0.30 * ((k * 5) % 18) as f64 / 18.0); puffs.write(Puff { at: map(p, ground(p) + 0.35), vel: (map(p + v, 0.0) - map(p, 0.0)).as_vec3() + Vec3::Y * 0.7, kind: Dust::Rubber, size: 1.0 }); } } }

    // What the radio needs to know about them.
    let a = &airports()[k]; let others = elsewhere.entry(k).or_insert_with(|| { let mut v: Vec<_> = airports().iter().filter(|b| b.icao != a.icao && b.major()).map(|b| { let (d, h) = geo::distance_bearing((a.lat, a.lon), (b.lat, b.lon)); (d, match b.name.split([' ', '-', '–']).next().unwrap_or("") { "Genève" => "Geneva", "Zürich" => "Zurich", n => n }.to_string(), h) }).collect(); v.sort_by(|x, y| x.0.total_cmp(&y.0)); v.into_iter().map(|v| (v.1, v.2)).collect() }).clone(); let here = a.name.split([' ', '-', '–']).next().unwrap_or("").to_string(); let next = others.first().map_or(String::new(), |o| o.0.clone()); let far_one = |id: u32| others.get(if others.len() > 1 { 1 + (id as usize * 7 + 3) % (others.len() - 1) } else { 0 }).cloned().unwrap_or_default();
    for j in &mut field.jets { j.course = if j.out { Some(far_one(j.id).1) } else { others.first().map(|o| o.1) } } let names = |lane: usize, sign: f64| a.runways.get(lane).map_or(String::new(), |r| if sign > 0.0 { r.names.0.clone() } else { r.names.1.clone() }); moves.field = Some(k); moves.all.clear();
    let up: Vec<(u32, DVec2, f64, bool)> = field.jets.iter().filter(|j| j.aloft() && j.stage() != "final").map(|j| (j.id, j.at, j.high, j.stage() == "hold")).collect();
    for j in &field.jets { let (call, spoken) = flight_name(j.id); let leaves = j.out || matches!(j.stage(), "gate" | "push" | "out" | "takeoff"); let (d, h) = { let p = field.net.lat_lon(j.at); geo::distance_bearing((a.lat, a.lon), p) }; let stand = j.gate().map_or(String::new(), |g| { let spot = field.net.gates[g].spot; numbers.entry(spot).or_insert_with(|| crate::taxi::stand_number(a, spot).map_or(String::new(), |n| n.to_string())).clone() });
        moves.all.push(Movement { id: j.id, call, spoken, stage: j.stage(), wish: j.wish, waited: j.waited, held: j.held, cleared: j.cleared(), runway: j.runway().or_else(|| j.trouble().map(|_| field.landing())).or_else(|| (j.stage() == "gate").then(|| field.starting())).map_or(String::new(), |(l, s)| names(l, s)), cross: j.crossing().map_or(String::new(), |l| names(l, field.sign())), stand, nm: j.left().unwrap_or(0.0) / 1852.0, pos: map(j.at, j.high + 3.0), kt: j.speed / 0.5144, alt_ft: j.high / 0.3048, trouble: j.trouble(), blown: j.blown, to: next.clone(), from: if leaves { here.clone() } else { far_one(j.id).0 }, dest: if leaves { far_one(j.id).0 } else if j.stage() == "away" { next.clone() } else { here.clone() }, heading: j.heading, vs_fpm: j.climb / 0.3048 * 60.0, fuel_min: j.fuel / 60.0, away: (d / 1852.0, h), out: j.out, unclear: false, first_ft: 0.0,
            close: up.iter().any(|o| o.0 == j.id) && up.iter().any(|o| o.0 != j.id && o.1.distance(j.at) < 5_500.0 && (o.2 - j.high).abs() < 250.0) }) }

    let (ball, quad, star) = bulb.get_or_insert_with(|| (meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()), meshes.add(Rectangle::new(2.0, 2.0)), images.add(star()))).clone();
    traffic.planes.clear(); let mut present = vec![]; let mut fresh = vec![];
    for j in &field.jets {
        present.push(j.id); let (la, lo) = field.net.lat_lon(j.at); let at = geo::to_map(la, lo, j.high); let rot = geo::attitude(la, lo, j.heading, j.pitch, j.bank); let f = way(j.heading) * j.speed; let vel = map(j.at + f, j.high + j.climb) - at; let vel = if j.stage() == "push" { -vel } else { vel };
        traffic.planes.push(Other { id: j.id, pos: at + rot * DVec3::Y * 3.0, vel, rot, power: j.power as f32, on_ground: j.on_ground(), awake: !j.at_gate() });
        { let o = *traffic.planes.last().unwrap(); let t = busy.seen.entry(j.id).or_default(); if dt > 0.0 && t.last().is_none_or(|l| replay.end - l.0 >= 0.2 && (l.1.0.pos.distance_squared(o.pos) > 1e-4 || l.1.0.awake != o.awake || l.1.1 != j.bright())) { if t.last().is_some_and(|l| replay.end - l.0 > 1.0) { let old = t.last().unwrap().1; t.push(replay.end - 0.2, old) } t.push(replay.end, (o, j.bright())); t.trim(replay.from); } }
        let b = busy.bodies.entry(j.id).or_insert_with(|| {
            let lamps = commands.spawn((Name::new("airliner's lights"), Lit { id: j.id, ..default() }, MapPos(at), Transform::from_rotation(rot.as_quat()), Visibility::default())).with_children(|c| for (n, (kind, _, colour, candela, to, edge)) in BULBS.into_iter().enumerate() { let p = bulb_at(liner_of(j.id).frame, n);
                if matches!(kind, Kind::Landing | Kind::Strobe) { c.spawn((Glare(n), Mesh3d(quad.clone()), MeshMaterial3d(paints.add(StandardMaterial { base_color: Color::BLACK, base_color_texture: Some(star.clone()), unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, ..default() })), Transform::from_translation(p), Visibility::Hidden, NotShadowCaster)); }
                c.spawn((Bulb { kind, colour: colour.into(), candela, to: Vec3::from(to).normalize(), edge }, Mesh3d(ball.clone()), common::mirrored(), MeshMaterial3d(paints.add(StandardMaterial { base_color: Color::BLACK, emissive_exposure_weight: 1.0, reflectance: 0.0, ..default() })), Transform::from_translation(p), Visibility::Hidden, NotShadowCaster));
            }).id();
            Body { old: None, hull: commands.spawn((Name::new("airliner"), Parked(name(j)), MapPos(at), Transform::from_rotation(rot.as_quat()))).id(), lamps, name: name(j), last: at }
        });
        // The next look is read from disk in time, so that nothing blinks when it changes.
        for way in ["moving", "flying"] { fleet.fetch(&look(j.id, way)) }
        if b.name != name(j) && fleet.ready(&name(j)) { if let Some((e, _)) = b.old.replace((b.hull, 4)) { commands.entity(e).try_despawn(); } b.hull = commands.spawn((Name::new("airliner"), Parked(name(j)), MapPos(at), Transform::from_rotation(rot.as_quat()))).id(); b.name = name(j) }
        // The former body stays for a few frames, until the new one is on the graphics card.
        if let Some((e, left)) = &mut b.old { *left -= 1; if *left == 0 { commands.entity(*e).try_despawn(); b.old = None } }
        for e in [b.hull, b.lamps].into_iter().chain(b.old.map(|o| o.0)) { if let Ok((mut p, mut t, lit)) = hulls.get_mut(e) { if p.0.distance_squared(at) > 1e-8 { p.0 = at } let r = rot.as_quat(); if t.rotation.angle_between(r) > 1e-6 { t.rotation = r } if let Some(mut l) = lit { let (bright, awake) = (j.bright(), !j.at_gate()); if l.bright != bright || l.awake != awake { l.bright = bright; l.awake = awake } } } }
        // Wings that carry leave two whirls behind their tips.
        if !j.on_ground() && b.last.distance(at) > 60.0 { b.last = at; fresh.push(Wake { at: at + rot * DVec3::Y * 3.5, dir: vel.normalize_or(DVec3::X), age: 0.0, whirl: [20_500.0, 42_000.0, 68_000.0][j.frame().size as usize] / j.speed.max(60.0) }) }
    }
    busy.bodies.retain(|id, b| { let keep = present.contains(id); if !keep { if let Some((e, _)) = b.old { commands.entity(e).try_despawn(); } commands.entity(b.hull).try_despawn(); commands.entity(b.lamps).try_despawn(); } keep });
    // They sink a little, drift with the wind, and die away after two minutes.
    for w in &mut traffic.wakes { w.age += dt; let up = geo::up_at(w.at); let drift = DVec3::new(air.wind.x, 0.0, air.wind.z); w.at += (drift - up * if w.age < 60.0 { 1.8 } else { 0.3 }) * dt }
    traffic.wakes.retain(|w| w.age < Wake::LIFE); traffic.wakes.extend(fresh); let _ = heading;
}

/// Seen from afar a lamp is smaller than a pixel. It is drawn a pixel wide and dimmer by as much, so the same light arrives and nothing flickers.
pub fn shine(time: Res<Time>, eye: Res<Eye>, sun: Res<Sun>, weather: Res<Weather>, canvas: Option<Res<Canvas>>, images: Res<Assets<Image>>, windows: Query<&Window>, planes: Query<(&MapPos, &Transform, &Lit, &Children), Without<Bulb>>, mut bulbs: Query<(&Bulb, &mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), Without<Glare>>, mut stars: Query<(&Glare, &mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), (Without<Bulb>, Without<Lit>)>, mut paints: ResMut<Assets<StandardMaterial>>) {
    let rows = canvas.and_then(|c| images.get(&c.0).map(|i| i.height())).or(windows.iter().next().map(|w| w.physical_height())).unwrap_or(1080) as f32; let pixel = 2.0 * (eye.fov.to_radians() * 0.5).tan() / rows; let exposure = 1.0 / (sun.ev100.exp2() * 1.2); let t = time.elapsed_secs_f64();
    for (at, turn, lit, children) in &planes {
        let from = turn.rotation.inverse() * (eye.pos - at.0).as_vec3(); let far = from.length(); if far > 26_000.0 { continue } let t = t + lit.id as f64 * 0.37;
        let mut dazzle = [0.0f32; BULBS.len()]; let mut n = 0;
        for c in children { let Ok((b, mut place, mut seen, paint)) = bulbs.get_mut(*c) else { continue };
            let on = match b.kind { Kind::Steady => lit.awake || lit.bright, Kind::Beacon => lit.awake && t % 1.0 < 0.16, Kind::Strobe => lit.bright && { let u = t % 1.05; u < 0.06 || (0.14..0.20).contains(&u) }, Kind::Landing => lit.bright };
            let away = from - place.translation; let far = away.length(); let cos = away.normalize_or_zero().dot(b.to); let facing = ((cos - b.edge) / ((1.0 - b.edge) * if b.kind == Kind::Landing { 0.85 } else { 0.35 })).clamp(0.0, 1.0); let level = if on { facing } else { 0.0 }; dazzle[n] = b.candela * level * level / (far * far).max(1.0) * (-3.0 * far / (weather.visibility_km.max(0.1) * 1000.0)).exp(); n += 1;
            if level < 0.002 { seen.set_if_neq(Visibility::Hidden); continue } seen.set_if_neq(Visibility::Inherited);
            let radius = (far * pixel * if b.kind == Kind::Landing { 2.6 } else { 1.2 }).max(if b.kind == Kind::Landing { 0.2 } else { 0.06 }); if (place.scale.x / radius - 1.0).abs() > 0.02 { place.scale = Vec3::splat(radius) }
            // Haze takes its share on the way.
            let air = (-3.0 * far / (weather.visibility_km.max(0.1) * 1000.0)).exp(); let nits = (b.candela * level * level * air / (std::f32::consts::PI * radius * radius)).min(if b.kind == Kind::Landing { 900.0 } else { 160.0 } / exposure); let light = LinearRgba::rgb(b.colour.x * nits, b.colour.y * nits, b.colour.z * nits);
            if paints.get(&paint.0).is_some_and(|m| (m.emissive.red - light.red).abs() + (m.emissive.green - light.green).abs() > 0.03 * (light.red + light.green)) && let Some(mut m) = paints.get_mut(&paint.0) { m.emissive = light }
        }
        // The brighter a lamp is against its surroundings, the larger the star; by day only the landing lights of somebody close dazzle at all.
        for c in children { let Ok((g, mut place, mut seen, paint)) = stars.get_mut(*c) else { continue };
            let bright = dazzle[g.0].max(1e-9).log10(); let s = ((bright + 3.6 * sun.night - 0.6 * (1.0 - sun.night)) / (2.2 + 2.4 * sun.night)).clamp(0.0, 1.0); if s < 0.02 { seen.set_if_neq(Visibility::Hidden); continue } seen.set_if_neq(Visibility::Inherited);
            let lamp = bulb_at(liner_of(lit.id).frame, g.0); let away = from - lamp; let far = away.length(); let size = (far * (0.3f32 + 3.4 * s * s).to_radians()).max(0.2); place.translation = lamp + away / far * (0.6f32).min(far * 0.3); place.rotation = turn.rotation.inverse() * eye.rot.as_quat(); place.scale = Vec3::splat(size);
            let l = s.sqrt() * 1.6; let colour = Vec3::from(BULBS[g.0].2) * l; let light = LinearRgba::rgb(colour.x, colour.y, colour.z); if let Some(mut m) = paints.get_mut(&paint.0) { m.base_color = light.into() }
        }
    }
}

#[cfg(test)] mod tests {
    /// An airliner without its picture for the air would vanish on take-off.
    #[test] fn every_airliner_has_all_three_shapes() {
        for l in common::liner::WIDE.iter().chain(&common::liner::GIANT) { for way in ["parked", "flying"] { let f = common::sim::root().join(format!("assets/scenery/{way}/{}.bin", l.file)); assert!(f.metadata().is_ok_and(|m| m.len() > 1_000_000), "{} is missing", f.display()) } }
        for way in ["parked", "moving", "flying"] { for n in 0..4 { let f = common::sim::root().join(format!("assets/scenery/{way}/a320-{n}.bin")); assert!(f.metadata().is_ok_and(|m| m.len() > 1_000_000), "{} is missing", f.display()) } }
    }
}
