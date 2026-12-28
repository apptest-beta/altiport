//! The pilot's hand: what is under the mouse, and pressing, turning and dragging it.
use crate::{Hangar, Plane};
use bevy::{input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit}, prelude::*, window::PrimaryWindow};
use common::*;
use fgmodel::{Button, Moves};
use fgsys::switches;
use common::Command;

/// The control held down, with which button, and how far the mouse has moved since the last click it was turned by.
#[derive(Default)] pub struct Hand { held: Option<(usize, Button)>, drag: f32, /// The hand is on the throttle, and this is where it has pushed it.
    throttle: Option<f64>, /// The hand is on the flaps lever. Clicked and not moved, it goes this many stops when it is let go.
    flaps: Option<(MouseButton, i32)> }
/// Mouse travel that turns a held knob by one click.
const DRAG: f32 = 14.0;
/// Arm's length from the pilot; beyond that only big things such as doors are reached, from outside.
const REACH: f32 = 3.0;

pub fn hands(mut hand: Local<Hand>, mut hangar: NonSendMut<Hangar>, aircraft: Option<NonSend<fgsys::Aircraft>>, mut hover: ResMut<Hover>, mouse: Res<Mouse>, buttons: Res<ButtonInput<MouseButton>>, keys: Res<ButtonInput<KeyCode>>, (scroll, motion): (Res<AccumulatedMouseScroll>, Res<AccumulatedMouseMotion>),
    time: Res<Time>, eye: Res<Eye>, flight: Res<Flight>, stage: Res<State<Stage>>, setup: Res<Setup>, window: Query<&Window, With<PrimaryWindow>>, mut cues: MessageWriter<Cue>, mut ask: MessageWriter<Do>) {
    let (Some(plane), Some(aircraft)) = (&mut hangar.0, aircraft) else { hand.held = None; hover.0 = None; return };
    let vm = &aircraft.vm; let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let set = sim::aircraft(&setup.aircraft).set; let jet = switches::airliner(set); let tall = window.iter().next().map_or(900.0, |w| w.height()); let flying = *stage.get() == Stage::Flying;
    let free = !mouse.on_ui && !mouse.looking && flying; let thrust = || format!("Throttle  {}", flight.thrust_word()); let flaps = || format!("Flaps  {}", flight.flap_word());
    if let Some(at) = &mut hand.throttle {
        if !buttons.pressed(MouseButton::Left) || !flying { hand.throttle = None; return }
        *at = (*at - (motion.delta.y / (tall * 0.42)) as f64).clamp(if flight.on_ground && switches::reverses(set) { -0.58 } else { 0.0 }, 1.0);
        if motion.delta.y != 0.0 { ask.write(Do(Command::ThrottleSet(if jet { rest(*at) } else { *at }))); } hover.0 = Some(thrust()); return
    }
    if let Some((button, by)) = hand.flaps {
        // One stop for every finger's width of the screen: pulling the lever back lets the flaps out.
        if !buttons.pressed(button) || !flying { if flying && by != 0 { ask.write(Do(Command::Flaps(by))); } hand.flaps = None; return }
        hand.drag += motion.delta.y; let step = tall * 0.04; let far = (hand.drag / step).trunc(); if far != 0.0 { hand.drag -= far * step; hand.flaps = Some((button, 0)); ask.write(Do(Command::Flaps(far as i32))); }
        hover.0 = Some(flaps()); return
    }
    if let Some((control, button)) = hand.held {
        let key = match button { Button::Left => MouseButton::Left, Button::Middle => MouseButton::Middle, Button::Right => MouseButton::Right };
        if !buttons.pressed(key) || *stage.get() != Stage::Flying { plane.model.release(vm, control, button); hand.held = None }
        else {
            plane.model.hold(vm, time.delta_secs_f64());
            if plane.model.controls[control].turns {
                // A lever follows the hand up and down only; sideways movement used to push it about.
                let lever = plane.model.controls[control].lever; let step = lever.unwrap_or(DRAG); hand.drag += if lever.is_some() { -motion.delta.y } else { motion.delta.x - motion.delta.y }; let clicks = (hand.drag / step).trunc();
                if clicks != 0.0 { hand.drag -= clicks * step; plane.model.turn(vm, control, clicks as f64, shift) }
            }
        }
    }
    let look = window.iter().next().filter(|_| free && hand.held.is_none()).and_then(|w| Some(ray(&eye, w.cursor_position()?, w.size()))); let under = hand.held.map(|h| h.0).or_else(|| plane.under(&eye, &flight, look?));
    // The big levers are easy to get hold of: close by is enough, unless something else is there.
    let moves = match under { Some(c) => plane.model.controls[c].moves, None => look.map_or(Moves::Other, |r| plane.near(&eye, &flight, r)) };
    let text = match moves { Moves::Throttle => Some(thrust()), Moves::Flaps => Some(flaps()), Moves::Other => under.and_then(|c| plane.model.describe(vm, c)) };
    if hover.0 != text { hover.0 = text }
    let line = scroll.delta.y as f64 * if scroll.unit == MouseScrollUnit::Line { 1.0 } else { 0.02 };
    match moves {
        Moves::Throttle => {
            if line != 0.0 { if jet { if scroll.delta.y.abs() > 0.4 { ask.write(Do(Command::ThrottleNotch(line.signum() as i32))); } } else { ask.write(Do(Command::Throttle(line * 0.05))); } }
            if buttons.just_pressed(MouseButton::Left) { hand.throttle = Some(aircraft.lever(0)); cues.write(Cue::Tooth); } return
        }
        Moves::Flaps => {
            if scroll.delta.y.abs() > 0.4 { ask.write(Do(Command::Flaps(-line.signum() as i32))); }
            // A click lets them out by one, and at the end brings them back by one.
            let out = if shift || flight.flap_stop >= flight.flap_last { -1 } else { 1 };
            for (button, by) in [(MouseButton::Left, out), (MouseButton::Middle, -1)] { if buttons.just_pressed(button) { hand.flaps = Some((button, by)); hand.drag = 0.0; break } } return
        }
        Moves::Other => {}
    }
    let Some(control) = under.filter(|_| free && hand.held.is_none()) else { return };
    if line != 0.0 { plane.model.turn(vm, control, line, shift) }
    for (key, button) in [(MouseButton::Left, Button::Left), (MouseButton::Middle, Button::Middle)] {
        if buttons.just_pressed(key) { plane.model.press(vm, control, button, shift); hand.held = Some((control, button)); hand.drag = 0.0; cues.write(Cue::Click); break }
    }
}
/// Where the levers come to rest for a hand that is here: a notch holds them until the hand has gone well past it, then lets go.
fn rest(at: f64) -> f64 {
    const HOLD: f64 = 0.045; const EASE: f64 = 0.02;
    for (n, _) in switches::NOTCHES { let d = at - n; if n == 0.0 && d < 0.0 { continue } if d.abs() <= HOLD { return n } if d.abs() < HOLD + EASE { return n + d.signum() * (d.abs() - HOLD) / EASE * (HOLD + EASE) } } at
}
/// What an airliner's thrust levers sound like, however they are moved: teeth on the way, and a clunk in every notch.
pub fn notches(flight: Res<Flight>, stage: Res<State<Stage>>, mut last: Local<Option<f64>>, mut cues: MessageWriter<Cue>) {
    if *stage.get() != Stage::Flying || flight.notch.is_empty() { *last = None; return }
    let v = if flight.notch == "REV" { -0.05 + flight.throttle * 0.5 } else { flight.throttle }; let Some(was) = last.replace(v) else { return }; if v == was { return }
    if switches::NOTCHES.iter().any(|&(n, _)| was < n && v >= n || was > n && v <= n) { cues.write(Cue::Notch); } else if (v * 28.0).floor() != (was * 28.0).floor() { cues.write(Cue::Tooth); }
}
/// From the eye through a point of the window, map frame.
fn ray(eye: &Eye, cursor: Vec2, window: Vec2) -> Vec3 {
    let up = (eye.fov.to_radians() * 0.5).tan(); let p = cursor / window * 2.0 - 1.0;
    eye.rot.as_quat() * Vec3::new(p.x * up * window.x / window.y, -p.y * up, -1.0).normalize()
}

impl Plane {
    /// Whether a ray that meets no control passes close by the throttle or the flaps lever.
    pub fn near(&self, eye: &Eye, flight: &Flight, ray: Vec3) -> Moves {
        if !eye.inside { return Moves::Other } let from = self.eye(eye, flight); let ray = flight.rot.inverse().as_quat() * ray;
        for wanted in [Moves::Throttle, Moves::Flaps] {
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for (part, now) in self.model.parts.iter().zip(&self.model.now).filter(|(p, n)| n.clickable && p.control.is_some_and(|c| self.model.controls[c].moves == wanted)) {
                let (a, b) = self.bounds[part.mesh]; for i in 0..8 { let v = now.place.transform_point3(Vec3::select(BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), a, b)); lo = lo.min(v); hi = hi.max(v) }
            }
            if lo.x > hi.x || (hi - lo).max_element() > 0.5 { continue } let room = Vec3::splat(0.012); let (a, b) = ((lo - room - from) / ray, (hi + room - from) / ray); let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
            if near <= far && far > 0.0 && near < REACH { return wanted }
        }
        Moves::Other
    }
    /// The nearest control that a ray from the eye (map frame) meets.
    pub fn under(&self, eye: &Eye, flight: &Flight, ray: Vec3) -> Option<usize> {
        let from = self.eye(eye, flight); let ray = flight.rot.inverse().as_quat() * ray; let mut best = if eye.inside { REACH } else { 40.0 }; let mut found = None;
        for (part, now) in self.model.parts.iter().zip(&self.model.now) {
            let (true, Some(control)) = (now.clickable, part.control) else { continue };
            // Into the part's own axes, where distances along the ray stay the same as long as the ray is not made unit length again.
            let back = now.place.inverse(); if !back.is_finite() { continue }
            let (o, d) = (back.transform_point3(from), back.transform_vector3(ray));
            let (low, high) = self.bounds[part.mesh]; let (a, b) = ((low - o) / d, (high - o) / d);
            if a.min(b).max_element().max(0.0) > a.max(b).min_element().min(best) { continue }
            let mesh = &self.model.meshes[part.mesh]; if mesh.lines { continue }
            for t in mesh.indices.as_chunks::<3>().0 { if let Some(far) = hit(o, d, t.map(|i| Vec3::from(mesh.positions[i as usize]))) && far < best { best = far; found = Some(control) } }
        }
        found
    }
}
/// How far along the ray it meets the triangle, from either side.
fn hit(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (e1, e2) = (b - a, c - a); let p = d.cross(e2); let det = e1.dot(p); if det.abs() < 1e-14 { return None }
    let s = o - a; let u = s.dot(p) / det; let q = s.cross(e1); let v = d.dot(q) / det; let t = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rays_meet_triangles() {
        let t = [Vec3::new(-1.0, -1.0, -2.0), Vec3::new(1.0, -1.0, -2.0), Vec3::new(0.0, 1.0, -2.0)];
        assert!((hit(Vec3::ZERO, Vec3::NEG_Z, t).unwrap() - 2.0).abs() < 1e-6); assert!(hit(Vec3::ZERO, Vec3::Z, t).is_none()); assert!(hit(Vec3::new(1.0, 1.0, 0.0), Vec3::NEG_Z, t).is_none());
    }
    #[test] fn the_middle_of_the_window_is_straight_ahead() {
        let eye = Eye { fov: 60.0, ..default() }; let r = eye.rot.as_quat().inverse() * ray(&eye, Vec2::new(800.0, 500.0), Vec2::new(1600.0, 1000.0)); assert!((r - Vec3::NEG_Z).length() < 1e-5);
        let edge = eye.rot.as_quat().inverse() * ray(&eye, Vec2::new(800.0, 0.0), Vec2::new(1600.0, 1000.0)); assert!((edge.y / -edge.z - 30f32.to_radians().tan()).abs() < 1e-5);
    }
    /// The real cockpit of the A320 with a mouse in it. The levers once worked in every test and in no cockpit, because the parts were looked for by the wrong names.
    #[test] fn a_hand_on_the_real_levers() {
        struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }
        let size = Vec2::new(1600.0, 900.0); let m = sim::aircraft("a320"); let mut a = fgsys::Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
        a.place(&sim::Placement { lat: 46.238, lon: 6.109, alt_m: 430.0, heading: 44.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.4 }).unwrap();
        let mut app = App::new(); app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin)).init_state::<Stage>().add_message::<Cue>().add_message::<Do>().init_resource::<Hover>().init_resource::<Mouse>().init_resource::<ButtonInput<MouseButton>>().init_resource::<ButtonInput<KeyCode>>().init_resource::<AccumulatedMouseMotion>().init_resource::<AccumulatedMouseScroll>().init_resource::<Eye>().init_resource::<Flight>().init_resource::<Setup>();
        app.world_mut().resource_mut::<NextState<Stage>>().set(Stage::Flying); app.world_mut().resource_mut::<Setup>().aircraft = "a320".into();
        let mut w = Window { resolution: (1600u32, 900u32).into(), ..default() }; w.set_cursor_position(Some(size / 2.0)); let window = app.world_mut().spawn((w, PrimaryWindow)).id(); let body = app.world_mut().spawn_empty().id();
        let model = fgmodel::Model::load(&a.props, &a.paths, &a.model()).unwrap(); let seat = a.views()[0].eye; let plane = Plane::new(model, body, default()); app.world_mut().insert_non_send(Hangar(Some(plane))); app.world_mut().insert_non_send(a); app.add_systems(Update, (hands, notches).chain());
        let heard = std::cell::Cell::new(0); let step = |app: &mut App, motion: f32| {
            app.world_mut().resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(0.0, motion); app.update(); heard.set(heard.get() + app.world_mut().resource_mut::<Messages<Cue>>().drain().filter(|c| matches!(c, Cue::Notch)).count()); app.world_mut().resource_mut::<ButtonInput<MouseButton>>().clear(); app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta = Vec2::ZERO;
            let asked: Vec<Command> = app.world_mut().resource_mut::<Messages<Do>>().drain().map(|d| d.0).collect(); let mut a = app.world_mut().remove_non_send::<fgsys::Aircraft>().unwrap(); for c in asked { a.command(c) }
            a.update(&sim::Pilot { inside: true, ..default() }, &sim::Air::default(), &sim::Clock::default(), 1.0 / 60.0); assert_eq!(a.lever(0), a.lever(1), "the levers part"); let f = a.flight().clone(); let mut hangar = app.world_mut().remove_non_send::<Hangar>().unwrap(); hangar.0.as_mut().unwrap().model.update(1.0 / 60.0, seat.as_vec3()); app.world_mut().insert_non_send(hangar); app.world_mut().insert_non_send(a);
            // The captain looks down at the pedestal.
            let look = Transform::default().looking_to(Vec3::new(0.50, -0.50, -0.42), Vec3::Y).rotation.as_dquat(); { let mut e = app.world_mut().resource_mut::<Eye>(); e.pos = f.pos + f.rot * seat; e.rot = f.rot * look; e.fov = 58.0; e.inside = true } *app.world_mut().resource_mut::<Flight>() = common::Flight(f);
            app.world().resource::<Hover>().0.clone().unwrap_or_default()
        };
        let point = |app: &mut App, at: Vec2| { app.world_mut().entity_mut(window).get_mut::<Window>().unwrap().set_cursor_position(Some(at)); let _ = step(app, 0.0); step(app, 0.0) };
        for _ in 0..90 { step(&mut app, 0.0); }
        let (mut levers, mut flaps, mut all) = (vec![], vec![], std::collections::BTreeSet::new());
        for y in 0..45 { for x in 0..80 { let at = Vec2::new(x as f32 * 20.0 + 10.0, y as f32 * 20.0 + 10.0); let words = { app.world_mut().entity_mut(window).get_mut::<Window>().unwrap().set_cursor_position(Some(at)); app.update(); app.world().resource::<Hover>().0.clone().unwrap_or_default() }; if words.starts_with("Throttle") { levers.push(at) } if words.starts_with("Flaps ") { flaps.push(at) } all.insert(words); } }
        println!("{} places on the levers, {} on the flaps lever; {all:?}", levers.len(), flaps.len()); assert!(levers.len() > 25 && flaps.len() > 5); assert!(!all.iter().any(|w| w.starts_with("Thr ") || w.starts_with("Rev ") || w.starts_with("Flaps lever")), "bare names");
        let mut words = std::collections::BTreeSet::new();
        for i in (0..levers.len()).step_by(levers.len() / 6) {
            heard.set(0); assert!(point(&mut app, levers[i]).starts_with("Throttle  IDLE")); app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
            for _ in 0..160 { words.insert(step(&mut app, -3.0)); } for _ in 0..30 { step(&mut app, 0.0); } assert_eq!(step(&mut app, 0.0), "Throttle  TOGA  100 %"); assert_eq!(heard.take(), 3, "one clunk for every notch");
            for _ in 0..66 { step(&mut app, 6.0); } for _ in 0..30 { step(&mut app, 0.0); } assert_eq!(step(&mut app, 0.0), "Throttle  IDLE"); app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left); step(&mut app, 0.0); heard.set(0);
        }
        println!("{words:?}"); for w in ["Throttle  CL  62 %", "Throttle  FLX MCT  80 %"] { assert!(words.contains(w), "{w}") } assert!(!words.iter().any(|w| w.contains("0.")));
        let lever = |app: &App| app.world().non_send::<fgsys::Aircraft>().flight().flap_stop; let from = lever(&app);
        for i in (0..flaps.len()).step_by((flaps.len() / 4).max(1)) {
            let was = lever(&app); assert!(point(&mut app, flaps[i]).starts_with("Flaps  ")); for down in [true, false] { let mut b = app.world_mut().resource_mut::<ButtonInput<MouseButton>>(); if down { b.press(MouseButton::Left) } else { b.release(MouseButton::Left) } step(&mut app, 0.0); } step(&mut app, 0.0);
            let now = lever(&app); println!("a click on the flaps lever: {was} to {now}"); assert_eq!(now, if was == 4 { 3 } else { was + 1 });
        }
        // The lever has moved away from under the pointer by now; look for it again and pull it up all the way.
        let at = (0..45 * 80).map(|i| Vec2::new((i % 80) as f32 * 20.0 + 10.0, (i / 80) as f32 * 20.0 + 10.0)).find(|&at| point(&mut app, at).starts_with("Flaps  ")).unwrap(); point(&mut app, at); app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left); for _ in 0..40 { step(&mut app, -6.0); } assert_eq!(step(&mut app, 0.0), "Flaps  0"); for _ in 0..40 { step(&mut app, 6.0); } assert_eq!(step(&mut app, 0.0), "Flaps  FULL"); let _ = from;
    }
}
