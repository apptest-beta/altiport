//! Every view: cockpit, outside, the tripods, the free camera, and the slow circle behind the menu.
use crate::{Action, Input, response::{approach, ease}, view::*};
use bevy::{ecs::system::SystemParam, input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit}, math::{DQuat, DVec3}, prelude::*, window::{CursorGrabMode, CursorOptions, PrimaryWindow}};
use common::{Replay, radio::{Duty, Movements}, Above, Overlook, Eye, Flight, Hover, Land, Mouse, MouseFlies, Notice, Paused, Settings, Setup, Stage, Start, geo, sim, world};
use fgsys::Aircraft;

/// The ways of looking.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ViewKind { #[default] Cockpit, Chase, /// From a passenger's window, left and right: the engine and the wing.
    EngineLeft, EngineRight, WingLeft, WingRight, /// Under the belly, behind the wheels.
    Gear, Orbit, FlyBy, Tower, Drone }
impl ViewKind {
    pub const ALL: [ViewKind; 11] = [Self::Cockpit, Self::Chase, Self::EngineLeft, Self::EngineRight, Self::WingLeft, Self::WingRight, Self::Gear, Self::Orbit, Self::FlyBy, Self::Tower, Self::Drone];
    /// Through a cabin window: the engine or the wing, and whether on the right.
    fn window(self) -> Option<(bool, bool)> { match self { Self::EngineLeft => Some((true, false)), Self::EngineRight => Some((true, true)), Self::WingLeft => Some((false, false)), Self::WingRight => Some((false, true)), _ => None } }
    /// Whether one sits inside the aircraft.
    pub fn inside(self) -> bool { self == Self::Cockpit || self.window().is_some() }
    pub fn name(self) -> &'static str { match self { Self::Cockpit => "Cockpit", Self::Chase => "Chase", Self::Orbit => "Orbit", Self::EngineLeft => "Left engine", Self::EngineRight => "Right engine", Self::WingLeft => "Left wing", Self::WingRight => "Right wing", Self::Gear => "Gear", Self::FlyBy => "Fly-by", Self::Tower => "Tower", Self::Drone => "Free camera" } }
}
/// What the cameras remember from frame to frame. Set `view` to change views.
#[derive(Resource, Default)]
pub struct Cameras {
    pub view: ViewKind,
    shown: Option<ViewKind>,
    /// Where the pilot has turned their head or the outside camera, radians, and how far they zoomed (1 is as set).
    yaw: f64, pitch: f64, zoom: f64,
    now_yaw: f64, now_pitch: f64, now_zoom: f64,
    lean: DVec3, /// The controller looks after the aircraft they talk to, until they look elsewhere.
    watching: bool, follow: bool, followed: Option<u32>,
    closeup: Option<usize>,
    head: Spring,
    airborne_vs: f64,
    rough: f64,
    heading: f64,
    chase: Spring,
    distance: f64,
    spot: DVec3,
    drone: DVec3,
    menu_at: DVec3, menu_turn: f64, /// Where the view of an airfield from above has got to.
    over: Option<Above>, floor: f64,
    /// Where the aircraft was, to notice when it is put somewhere else.
    last: DVec3,
    /// The left seat of the aircraft with this id.
    seat: Option<(String, sim::View)>,
    time: f64, /// The view from before the replay.
    before: Option<ViewKind>,
}
/// The map frame has moved.
pub(crate) fn turn(m: On<common::Moved>, mut c: ResMut<Cameras>) {
    let c = &mut *c; for p in [&mut c.spot, &mut c.drone, &mut c.menu_at, &mut c.last] { if *p != DVec3::ZERO { *p = m.turn.point(*p) } }
    for v in [&mut c.chase.pos, &mut c.chase.vel] { *v = m.turn.rot * *v }
}
impl Cameras {
    /// Forgets how the head was turned and zoomed.
    /// Turns the head, for pictures: radians to the right and up, and how much closer.
    pub fn turn_head(&mut self, yaw: f64, pitch: f64, zoom: f64) { (self.yaw, self.pitch, self.zoom) = (yaw, pitch, zoom) }
    pub fn look_ahead(&mut self) { (self.yaw, self.pitch, self.zoom, self.lean, self.closeup, self.distance) = (0.0, 0.0, 1.0, DVec3::ZERO, None, 1.0) }
}

/// Instrument close-ups: head turned right and tipped down (degrees), and zoom.
const CLOSE_UPS: [(f64, f64, f64); 4] = [(0.0, -20.0, 0.55), (27.0, -25.0, 0.52), (-12.0, -31.0, 0.5), (-6.0, -42.0, 0.65)];

#[derive(SystemParam)]
pub(crate) struct Hands<'w> {
    buttons: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    mouse: ResMut<'w, Mouse>,
    hover: Res<'w, Hover>,
    input: Res<'w, Input>,
    flight: Res<'w, Flight>, paused: Res<'w, Paused>,
}
/// What the pointer is held for.
#[derive(Default)] pub(crate) struct Grip { from: Option<Vec2>, look: bool, flew: bool }
/// Whether the mouse may fly now. A parked aircraft leaves the pointer free for its switches, and between the two speeds nothing changes.
fn may_fly(f: &Flight, was: bool) -> bool { f.crashed.is_none() && (!f.on_ground || f.gs_kt > if was { 3.0 } else { 12.0 }) }

/// Turns the mouse, wheel, keys and sticks into where each view looks. Runs in [`common::Frame::Input`].
pub(crate) fn steer(mut replay: ResMut<Replay>, duty: Res<Duty>, mut h: Hands, mut c: ResMut<Cameras>, stage: Res<State<Stage>>, settings: Res<Settings>, time: Res<Time<Real>>, mut notices: MessageWriter<Notice>, mut grip: Local<Grip>, mut window: Query<(&mut Window, &mut CursorOptions), With<PrimaryWindow>>) {
    let dt = time.delta_secs_f64().min(0.1);
    if c.zoom == 0.0 { c.look_ahead(); c.now_zoom = 1.0 }
    let flying = *stage.get() == Stage::Flying;
    let g = &mut *grip;
    if let Ok((mut w, mut cursor)) = window.single_mut() {
        g.flew = !duty.on && flying && settings.mouse != MouseFlies::Off && !h.mouse.free && !h.mouse.menu && !h.paused.0 && w.focused && (may_fly(&h.flight, g.flew) || h.mouse.asked && h.flight.crashed.is_none());
        g.look = flying && w.focused && h.buttons.pressed(MouseButton::Right) && (g.look || h.buttons.just_pressed(MouseButton::Right) && (g.flew || !h.mouse.on_ui));
        // The pointer is hidden and held while the mouse flies or turns the head, and is back where it was afterwards.
        let hold = g.flew || g.look;
        if hold && g.from.is_none() { g.from = Some(w.cursor_position().unwrap_or(Vec2::new(w.width(), w.height()) / 2.0)); cursor.visible = false; cursor.grab_mode = CursorGrabMode::Locked }
        else if !hold && let Some(at) = g.from.take() { cursor.visible = true; cursor.grab_mode = CursorGrabMode::None; if w.focused { w.set_cursor_position(Some(at)) } }
    }
    (h.mouse.looking, h.mouse.flies) = (g.from.is_some(), g.flew && !g.look);
    if !flying { return }
    if duty.on {
        // The controller looks about with the right button held and reaches for the binoculars with the wheel.
        if g.look { let k = (0.0016 + 0.0028 * settings.sensitivity as f64) * c.zoom.min(1.0); c.yaw += h.motion.delta.x as f64 * k; c.pitch -= h.motion.delta.y as f64 * k; c.follow = false }
        c.pitch = c.pitch.clamp(-1.2, 1.2); let wheel = h.scroll.delta.y as f64 * if h.scroll.unit == MouseScrollUnit::Line { 1.0 } else { 0.02 }; if !h.mouse.on_ui { c.zoom = (c.zoom * 0.88f64.powf(wheel)).clamp(0.045, 1.15) } return
    }
    let input = &h.input;
    if replay.on && c.before.is_none() { c.before = Some(c.view) } else if !replay.on && let Some(v) = c.before.take() { c.view = v }
    if let Some(v) = replay.want.take().and_then(|i| ViewKind::ALL.get(i)) { c.view = *v }
    let before = c.view;
    let pick = [Action::ViewCockpit, Action::ViewChase, Action::ViewEngineLeft, Action::ViewEngineRight, Action::ViewWingLeft, Action::ViewWingRight, Action::ViewGear, Action::ViewOrbit, Action::ViewFlyBy, Action::ViewTower, Action::ViewDrone];
    for (a, v) in pick.into_iter().zip(ViewKind::ALL) { if input.pressed_now(a) { c.view = v } }
    let n = ViewKind::ALL.len();
    let at = ViewKind::ALL.iter().position(|&v| v == c.view).unwrap_or(0);
    if input.pressed_now(Action::NextView) { c.view = ViewKind::ALL[(at + 1) % n] }
    if input.pressed_now(Action::PreviousView) { c.view = ViewKind::ALL[(at + n - 1) % n] }
    let n = ViewKind::ALL.iter().position(|&v| v == c.view).unwrap_or(0); if replay.view != n { replay.view = n }
    if c.view != before { notices.write(Notice(format!("{} view", c.view.name()))); }
    // The cockpit key also ends a look at the instruments.
    if input.pressed_now(Action::ResetView) || (input.pressed_now(Action::ViewCockpit) && before == ViewKind::Cockpit) { c.look_ahead() }

    let turn = 0.0016 + 0.0028 * settings.sensitivity as f64;
    if g.look {
        // Turning a camera zoomed far in is slower, so the picture moves at the same pace.
        let k = turn * c.zoom.min(1.0);
        c.yaw += h.motion.delta.x as f64 * k; c.pitch -= h.motion.delta.y as f64 * k;
    }
    // A hat turns the head while held.
    c.yaw += input.hat.x as f64 * 1.8 * dt; c.pitch += input.hat.y as f64 * 1.2 * dt;
    if c.view == ViewKind::Cockpit { c.yaw = c.yaw.clamp(-2.8, 2.8) }
    // Beyond this a passenger would have their head against the wall.
    if c.view.window().is_some() { c.yaw = c.yaw.clamp(-0.75, 0.75); c.pitch = c.pitch.clamp(-0.6, 0.6) }
    c.pitch = c.pitch.clamp(-1.45, 1.45);

    let wheel = h.scroll.delta.y as f64 * if h.scroll.unit == MouseScrollUnit::Line { 1.0 } else { 0.02 };
    let wheel = if h.hover.0.is_none() && !h.mouse.on_ui { wheel } else { 0.0 };
    let keys = input.way(Action::ZoomIn, Action::ZoomOut) * dt * 8.0;
    let step = 0.9f64.powf(wheel + keys);
    match c.view {
        ViewKind::Chase | ViewKind::Orbit => c.distance = (c.distance * step).clamp(0.35, 12.0),
        _ => c.zoom = (c.zoom * step).clamp(0.3, 1.6),
    }

    for (i, a) in [Action::CloseUpFlight, Action::CloseUpRadios, Action::CloseUpEngine, Action::CloseUpSwitches].into_iter().enumerate() {
        if input.pressed_now(a) {
            let again = c.closeup == Some(i) && c.view == ViewKind::Cockpit;
            c.look_ahead(); c.view = ViewKind::Cockpit;
            if !again { c.closeup = Some(i) }
        }
    }
    let step = DVec3::new(input.way(Action::LeanRight, Action::LeanLeft), input.way(Action::HeadUp, Action::HeadDown), input.way(Action::LeanBack, Action::LeanForward)) * 0.35 * dt;
    c.lean = (c.lean + step).clamp(DVec3::new(-0.35, -0.2, -0.35), DVec3::new(0.35, 0.2, 0.3));
}

/// Where the pilot sits, read once for each aircraft.
fn seat(c: &mut Cameras, aircraft: Option<&Aircraft>, id: &str) -> sim::View {
    if c.seat.as_ref().is_none_or(|s| s.0 != id) { c.seat = aircraft.and_then(|a| a.views().into_iter().find(|v| v.inside)).map(|v| (id.into(), v)) }
    // A left seat of a light aircraft, until the aircraft says where its own is.
    c.seat.as_ref().map_or_else(|| sim::View { name: String::new(), inside: true, eye: DVec3::new(-0.22, 0.3, 0.36), heading: 0.0, pitch: -10.0, fov: 60.0 }, |s| s.1.clone())
}
/// The place the menu shows: where the chosen flight would begin.
fn start_place(s: &Setup) -> (f64, f64) {
    match &s.start {
        Start::Air { lat, lon, .. } => (*lat, *lon),
        // Courchevel, should the airfield be unknown.
        Start::Runway { airport, .. } | Start::Stand { airport, .. } | Start::Final { airport, .. } => world::airports().iter().find(|a| a.icao == *airport).map_or((45.3967, 6.6347), |a| (a.lat, a.lon)),
    }
}

/// Writes [`Eye`]. Runs in [`common::Frame::Camera`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn place(mut eye: ResMut<Eye>, mut c: ResMut<Cameras>, flight: Res<Flight>, aircraft: Option<NonSend<Aircraft>>, setup: Res<Setup>, land: Option<Res<Land>>, settings: Res<Settings>,
    stage: Res<State<Stage>>, (paused, replay): (Res<Paused>, Res<Replay>), input: Res<Input>, time: Res<Time<Real>>, over: Res<Overlook>, duty: Res<Duty>, moves: Res<Movements>) {
    let dt = time.delta_secs_f64().min(0.1);
    let ground = |lat, lon| land.as_ref().map_or(f64::MIN, |l| l.ground(lat, lon).height);
    if *stage.get() == Stage::Menu && let Some(want) = over.0 { return overlook(&mut eye, &mut c, want, ground, dt) }
    c.over = None;
    if *stage.get() == Stage::Menu { return circle(&mut eye, &mut c, start_place(&setup), ground, dt) }
    if duty.on && let Some((at, heading)) = duty.seat { return watch(&mut eye, &mut c, &duty, &moves, at, heading, dt) }
    // While loading, the aircraft at hand may still be the one flown before.
    if *stage.get() == Stage::Loading { c.seat = None }
    let seat = seat(&mut c, aircraft.as_deref(), &setup.aircraft);
    let (seat_heading, seat_pitch) = (seat.heading.to_radians(), seat.pitch.to_radians());
    let view = if *stage.get() == Stage::Loading { ViewKind::Cockpit } else { c.view };
    // Put back on the runway, or a new flight: whatever followed the aircraft starts afresh there.
    let moved = c.last.distance(flight.pos) > 150.0 + flight.vel.length() * dt * 3.0;
    c.last = flight.pos;
    if moved { (c.head, c.rough, c.airborne_vs) = default() }
    c.watching = false; let jumped = moved || c.shown != Some(view);
    let step = if replay.on { replay.step(dt) } else if paused.0 { 0.0 } else { dt };
    c.time += step;
    // Rough size, so that big aircraft are seen from further off.
    let size = match sim::aircraft(&setup.aircraft).seats { 400.. => 6.2, 200.. => 5.2, 100.. => 3.4, 9.. => 1.8, _ => 1.0 };
    let level = level_at(flight.pos);
    let heading = flight.heading.to_radians();
    if jumped {
        if c.shown.is_none() { c.view = ViewKind::Cockpit; c.look_ahead(); c.head = default(); c.rough = 0.0 }
        // Turning the head in one view means nothing in another.
        else { c.look_ahead() }
        (c.now_yaw, c.now_pitch, c.now_zoom) = (c.yaw, c.pitch, c.zoom);
        c.heading = heading;
        match view {
            ViewKind::Chase => c.chase = Spring { pos: chase_offset(level, heading, 0.0, 0.2, 14.0 * size), vel: DVec3::ZERO },
            ViewKind::Orbit => c.yaw = 0.75,
            ViewKind::Tower => c.spot = tower(&flight, ground),
            ViewKind::FlyBy => c.spot = flyby_spot(&flight, ground),
            // Carry on from where the picture was.
            ViewKind::Drone if eye.pos.distance(flight.pos) < 2000.0 => { c.drone = eye.pos; let (h, p) = angles(level_at(eye.pos).inverse() * (eye.rot * DVec3::NEG_Z)); (c.yaw, c.pitch, c.now_yaw, c.now_pitch) = (h, p, h, p) }
            ViewKind::Drone => { c.drone = flight.pos + chase_offset(level, heading, 0.0, 0.2, 14.0 * size); (c.yaw, c.now_yaw) = (heading, heading) }
            _ => {}
        }
    }

    // Quick looks and the pad's stick lie on top of wherever the head was left.
    let (mut yaw, mut pitch, mut zoom) = (c.yaw, c.pitch, c.zoom);
    if view == ViewKind::Cockpit && let Some(i) = c.closeup {
        let (y, p, z) = CLOSE_UPS[i];
        yaw += y.to_radians(); pitch += p.to_radians() - seat_pitch; zoom *= z;
    }
    if input.held(Action::LookLeft) { yaw = -1.6; pitch = 0.0 }
    if input.held(Action::LookRight) { yaw = 1.6; pitch = 0.0 }
    if input.held(Action::LookBack) { yaw = 2.75; pitch = 0.0 }
    if input.held(Action::LookUp) { pitch = 1.0 }
    yaw += input.look.x as f64 * 2.4; pitch += input.look.y as f64 * 1.1;
    let k = ease(dt, 0.07);
    c.now_yaw += (yaw - c.now_yaw) * k;
    c.now_pitch += (pitch - c.now_pitch) * k;
    c.now_zoom += (zoom - c.now_zoom) * ease(dt, 0.1);
    let (yaw, pitch, zoom) = (c.now_yaw, c.now_pitch, c.now_zoom);

    let mut fov = 50.0 * zoom;
    let (pos, rot) = match view {
        ViewKind::Cockpit => {
            let amount = settings.head_motion as f64 * 1.6;
            if step > 0.0 {
                if !flight.on_ground { c.airborne_vs = flight.vs_fpm * 0.00508 }
                else if c.airborne_vs < -0.3 { c.head.vel.y += (c.airborne_vs * 0.12).max(-0.5) * amount; c.rough = 1.0; c.airborne_vs = 0.0 }
                let target = head_target(flight.g, amount);
                c.head.step(target, 2.4, 0.65, step);
                c.head.pos = c.head.pos.clamp_length_max(0.07);
                let surface = land.as_ref().map_or(1.0, |l| match l.ground(flight.lat, flight.lon).surface { world::Surface::Asphalt => 0.35, world::Surface::Water => 0.2, world::Surface::Gravel | world::Surface::Rock => 1.0, _ => 0.8 });
                let rolling = if flight.on_ground { (flight.gs_kt / 45.0).min(1.0) * surface } else { 0.0 };
                // A touchdown leaves a shudder that dies away; rolling keeps its own level.
                c.rough = approach(c.rough, rolling * 0.6, step * 2.5);
            }
            let engine = flight.engines.iter().map(|e| if e.running { 0.35 + 0.65 * flight.throttle.clamp(0.0, 1.0) } else if e.cranking { 0.8 } else { 0.0 }).fold(0.0, f64::max);
            let (shift, nod, tilt) = shake(c.time, engine * amount.min(1.0), c.rough * amount.min(1.0));
            let (pos, rot) = seated(flight.pos, flight.rot, seat.eye, c.head.pos + shift + c.lean, seat_heading + yaw, (seat_pitch + pitch).clamp(-1.5, 1.5));
            fov = settings.fov as f64 * zoom;
            (pos, rot * DQuat::from_rotation_x(nod) * DQuat::from_rotation_z(tilt))
        }
        ViewKind::Chase => {
            let turn = (heading - c.heading + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            c.heading += turn * ease(step, 0.45);
            // The camera has weight: it is left behind under power and catches up, and rises and sinks a moment late.
            let surge = (-flight.g.z * 6.0).clamp(-2.0, 3.0) * size;
            let climb = (flight.vs_fpm * 0.00508 / (flight.gs_kt * 0.5144).max(15.0)).atan().clamp(-0.5, 0.5);
            let want = chase_offset(level, c.heading + yaw, 0.0, 0.2 - 0.5 * climb - pitch, (14.0 * size + surge) * c.distance);
            let off = c.chase.step(want, 2.0, 1.0, if step > 0.0 { step } else { dt });
            let target = flight.pos + level * DVec3::Y * (1.2 * size);
            let pos = above(target + off, 1.5, ground);
            (pos, look_at(pos, target + level * DVec3::Y * (0.6 * size)))
        }
        ViewKind::Orbit => {
            let target = flight.pos + level * DVec3::Y * (0.4 * size);
            let pos = above(target + chase_offset(level, c.heading + yaw, 0.0, 0.15 - pitch, 13.0 * size * c.distance), 1.0, ground);
            (pos, look_at(pos, target))
        }
        ViewKind::EngineLeft | ViewKind::EngineRight | ViewKind::WingLeft | ViewKind::WingRight => {
            let (engine, right) = view.window().unwrap(); let (mut at, mut way, tip) = window(&setup.aircraft, engine); if right { at.x = -at.x; way = -way }
            // The cabin trembles with the engines and the ground, less than the cockpit does.
            let amount = settings.head_motion.min(1.0) as f64 * 0.5; let power = if flight.engines.iter().any(|e| e.running) { 0.35 + 0.65 * flight.throttle.abs().clamp(0.0, 1.0) } else { 0.0 }; let (shift, nod, tilt) = shake(c.time, power * amount, if flight.on_ground { (flight.gs_kt / 60.0).min(1.0) * 0.35 * amount } else { 0.0 });
            fov = 56.0 * zoom; let (pos, rot) = seated(flight.pos, flight.rot, at, shift, way.to_radians() + yaw, tip.to_radians() + pitch); (pos, rot * DQuat::from_rotation_x(nod) * DQuat::from_rotation_z(tilt))
        }
        ViewKind::Gear => {
            let (at, tip) = belly(&setup.aircraft); fov = 58.0 * zoom; let (pos, rot) = seated(flight.pos, flight.rot, at, DVec3::ZERO, yaw, tip.to_radians() + pitch); (above(pos, 0.35, ground), rot)
        }
        ViewKind::FlyBy | ViewKind::Tower => {
            let mut moved = false;
            if view == ViewKind::FlyBy {
                let away = flight.pos - c.spot;
                let passed = away.dot(flight.vel) > 0.0 && away.length() > (flight.gs_kt * 2.5).max(180.0) * size;
                if passed || away.length() > 900.0 { c.spot = flyby_spot(&flight, ground); moved = true }
            }
            let distance = c.spot.distance(flight.pos).max(1.0);
            // A long lens keeps the aircraft a fair size however far it gets.
            fov = (2.0 * (11.0 * size / distance).atan().to_degrees()).clamp(if view == ViewKind::Tower { 3.0 } else { 9.0 }, 55.0) * zoom;
            let rot = look_at(c.spot, flight.pos) * DQuat::from_rotation_y(-(yaw)) * DQuat::from_rotation_x(pitch);
            if moved { eye.cut = true }
            (c.spot, rot)
        }
        ViewKind::Drone => {
            let level = level_at(c.drone);
            let way = horizon(level, yaw, pitch) * DVec3::new(input.way(Action::DroneRight, Action::DroneLeft), 0.0, input.way(Action::DroneBack, Action::DroneForward)) + level * DVec3::Y * input.way(Action::DroneRise, Action::DroneSink);
            let speed = if input.held(Action::DroneFast) { 60.0 } else { 9.0 };
            // It travels with the aircraft, so it can film alongside.
            c.drone = above(c.drone + (way.clamp_length_max(1.0) * speed + flight.vel) * step + way.clamp_length_max(1.0) * speed * (dt - step), 0.5, ground);
            (c.drone, horizon(level_at(c.drone), yaw, pitch))
        }
    };
    let cut = jumped || eye.cut;
    *eye = Eye { pos, rot: rot.normalize(), fov: fov.clamp(3.0, 100.0) as f32, inside: view.inside(), cut };
    c.shown = Some(view);
}

/// From the tower. Whoever is picked is looked at, and followed on the way.
fn watch(eye: &mut Eye, c: &mut Cameras, duty: &Duty, moves: &Movements, at: DVec3, heading: f64, dt: f64) {
    let level = level_at(at); let cut = c.shown.is_some() || !c.watching || c.last.distance(at) > 50.0; if cut { c.look_ahead(); c.now_zoom = 1.0; c.yaw = heading.to_radians(); c.pitch = -0.12; (c.now_yaw, c.now_pitch) = (c.yaw, c.pitch); c.follow = false; c.followed = None } (c.shown, c.watching, c.last) = (None, true, at);
    if duty.picked != c.followed { c.followed = duty.picked; c.follow = duty.picked.is_some() }
    if c.follow && let Some(m) = duty.picked.and_then(|p| moves.all.iter().find(|m| m.id == p)) { let (h, p) = angles(level.inverse() * (m.pos - at)); let turn = (h - c.yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI; c.yaw += turn; c.pitch = p.max(-0.9) }
    let k = ease(dt, if c.follow { 0.28 } else { 0.06 }); c.now_yaw += (c.yaw - c.now_yaw) * k; c.now_pitch += (c.pitch - c.now_pitch) * k; c.now_zoom += (c.zoom - c.now_zoom) * ease(dt, 0.12);
    *eye = Eye { pos: at, rot: horizon(level, c.now_yaw, c.now_pitch).normalize(), fov: (58.0 * c.now_zoom).clamp(2.6, 70.0) as f32, inside: false, cut: cut || eye.cut };
}
/// A seat at a window on the left, just clear of the hull so that nothing of the cabin wall is in the picture: the place, the heading and the pitch in degrees. The A320's are those its makers give.
fn window(aircraft: &str, engine: bool) -> (DVec3, f64, f64) {
    let ((x, y, z), way, tip) = match (aircraft, engine) {
        ("b789" | "b78x", true) => ((-2.95, 1.75, -9.5), 232.0, -14.0), ("b789" | "b78x", false) => ((-2.95, 1.75, 9.5), 305.0, -10.0), ("a359", true) => ((-3.05, 1.75, -12.5), 232.0, -14.0), ("a359", false) => ((-3.05, 1.75, 6.5), 305.0, -10.0), ("a388", true) => ((-3.62, -1.7, -7.0), 235.0, -12.0), ("a388", false) => ((-3.62, 1.0, 14.0), 312.0, -12.0),
        ("a320", true) => ((-2.18, 1.319, -6.79), 240.0, -18.0), ("a320", false) => ((-2.2, 1.319, 3.2), 300.0, -12.0),
        ("dhc6", true) => ((-1.0, 0.6, 2.5), 335.0, 8.0), ("dhc6", false) => ((-1.0, 0.6, 2.5), 310.0, 8.0),
        ("pc6", true) => ((-0.75, 0.6, 4.6), 350.0, -4.0), ("pc6", false) => ((-0.75, 0.6, 5.4), 322.0, 4.0),
        ("dr400", true) => ((-0.62, 0.5, -0.4), 350.0, -8.0), ("dr400", false) => ((-0.62, 0.5, -0.4), 290.0, -14.0),
        (_, true) => ((-0.66, 0.1, 1.05), 350.0, -4.0), (_, false) => ((-0.66, 0.1, 1.3), 305.0, 4.0),
    }; (DVec3::new(x, y, z), way, tip)
}
/// Under the tail, where the wheels are seen to turn, fold and touch.
fn belly(aircraft: &str) -> (DVec3, f64) { let ((y, z), tip) = match aircraft { "a320" => ((-1.9, 8.0), -2.0), "b789" | "b78x" | "a359" => ((-2.1, 13.0), -2.0), "a388" => ((-7.0, 24.0), 0.0), "dhc6" => ((-1.0, 5.0), -3.0), "pc6" => ((-0.6, 9.0), -3.0), "dr400" => ((-0.6, 3.0), -3.0), _ => ((-0.9, 4.2), -3.0) }; (DVec3::new(0.0, y, z), tip) }
/// An airfield from above. The camera glides after what is asked for.
fn overlook(eye: &mut Eye, c: &mut Cameras, want: Above, ground: impl Fn(f64, f64) -> f64, dt: f64) {
    // One comes down to it from a little higher and to one side.
    let cut = c.over.is_none_or(|o| geo::distance_bearing((o.lat, o.lon), (want.lat, want.lon)).0 > want.away * 3.0 + 2_000.0); let mut o = if cut { Above { away: want.away * 1.35, turn: want.turn - 14.0, ..want } } else { c.over.unwrap() };
    let (quick, slow) = (ease(dt, 0.08), ease(dt, 0.35)); let turn = (want.turn - o.turn + 180.0).rem_euclid(360.0) - 180.0;
    o.lat += (want.lat - o.lat) * quick; o.lon += (want.lon - o.lon) * quick; o.away += (want.away - o.away) * slow; o.turn += turn * slow; o.tilt += (want.tilt - o.tilt) * slow; c.over = Some(o); c.shown = None;
    let floor = ground(o.lat, o.lon); let floor = if floor > f64::MIN { floor } else { c.floor }; c.floor = if cut || c.floor == 0.0 { floor } else { c.floor + (floor - c.floor) * slow };
    let at = geo::to_map(o.lat, o.lon, c.floor); let level = level_at(at); let tilt = o.tilt.to_radians(); let facing = horizon(level, o.turn.to_radians(), 0.0);
    // The page lies over the left of the picture; what is looked at stands in the middle of the rest.
    let aside = DVec3::NEG_X * 2.0 * (Above::VIEW.to_radians() * 0.5).tan() * o.away * 200.0 / 900.0;
    let pos = above(at + facing * (DVec3::new(0.0, tilt.sin(), tilt.cos()) * o.away + aside), 40.0, ground);
    *eye = Eye { pos, rot: facing * DQuat::from_rotation_x(-tilt), fov: Above::VIEW as f32, inside: false, cut };
}
/// Behind and above, seen from `elevation` radians over the horizon, along a heading.
fn chase_offset(level: DQuat, heading: f64, turn: f64, elevation: f64, distance: f64) -> DVec3 {
    let e = elevation.clamp(-0.6, 1.35);
    horizon(level, heading + turn, 0.0) * DVec3::new(0.0, e.sin(), e.cos()) * distance
}
/// A tripod a few seconds ahead, beside the flight path.
fn flyby_spot(f: &Flight, ground: impl Fn(f64, f64) -> f64) -> DVec3 {
    let level = level_at(f.pos);
    let ahead = if f.vel.length() > 5.0 { f.vel } else { f.rot * DVec3::NEG_Z * 5.0 };
    let side = ahead.cross(level * DVec3::Y).normalize_or_zero();
    above(f.pos + ahead.normalize() * (ahead.length() * 4.0).clamp(30.0, 420.0) + side * 28.0 + level * DVec3::Y * 4.0, 2.0, ground)
}
/// A tower's height beside the nearest runway, or beside the aircraft where there is none.
fn tower(f: &Flight, ground: impl Fn(f64, f64) -> f64) -> DVec3 {
    let near = world::airports().iter().map(|a| (geo::distance_bearing((f.lat, f.lon), (a.lat, a.lon)).0, a)).filter(|a| a.0 < 12_000.0).min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some(r) = near.and_then(|(_, a)| a.runways.first()) {
        let [a, b] = r.ends;
        let (lat, lon) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let (_, along) = geo::distance_bearing((a.0, a.1), (b.0, b.1));
        let (lat, lon) = geo::offset(lat, lon, along + 90.0, r.width_m + 90.0);
        return geo::to_map(lat, lon, ground(lat, lon).max((a.2 + b.2) / 2.0) + 16.0);
    }
    let (lat, lon) = geo::offset(f.lat, f.lon, f.heading + 70.0, 160.0);
    geo::to_map(lat, lon, ground(lat, lon).max(f.alt_ft * 0.3048 - f.agl_ft * 0.3048) + 14.0)
}

/// The unhurried circle behind the menu.
fn circle(eye: &mut Eye, c: &mut Cameras, (lat, lon): (f64, f64), ground: impl Fn(f64, f64) -> f64, dt: f64) {
    const RADIUS: f64 = 1100.0; const HEIGHT: f64 = 380.0; const SECONDS: f64 = 240.0;
    let floor = ground(lat, lon);
    let want = geo::to_map(lat, lon, if floor > f64::MIN { floor } else { 1900.0 } + 30.0);
    // Glide to a place nearby, cut to one far off.
    let cut = c.shown.is_some() || c.menu_at == DVec3::ZERO || c.menu_at.distance(want) > 4000.0;
    if cut { c.menu_at = want; c.shown = None } else { c.menu_at += (want - c.menu_at) * ease(dt, 1.5) }
    c.menu_turn += dt * std::f64::consts::TAU / SECONDS;
    let level = level_at(c.menu_at);
    let pos = above(c.menu_at + level * DVec3::new(c.menu_turn.cos() * RADIUS, HEIGHT, c.menu_turn.sin() * RADIUS), 60.0, ground);
    *eye = Eye { pos, rot: look_at(pos, c.menu_at), fov: 45.0, inside: false, cut };
}
