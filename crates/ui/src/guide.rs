//! The keys a pilot needs right now, at the edge of the picture: first how to take off, then how to fly. K hides it.
use crate::{act::{Desk, Screen}, controls::Bindings, style::*};
use bevy::prelude::*;
use common::{Flight, MouseFlies, Settings, Setup};

#[derive(Component)] pub struct Guide;
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Moment { Cold, Parked, Roll, Lift, Fly, Land }

/// Keys belong to actions by their names in the list of controls; several actions share a line.
fn lines(m: Moment) -> (&'static str, &'static [(&'static [&'static str], &'static str)]) {
    match m {
        Moment::Cold => ("Start the engine", &[(&["ReadyToFly"], "Start up for me"), (&["ViewChase"], "Look from outside")]),
        Moment::Parked => ("Ready to go", &[(&["ParkingBrake"], "1. Let the parking brake off"), (&["ThrottleFull"], "2. Full throttle"), (&["RollLeft", "RollRight"], "3. Keep it straight"), (&["PitchUp"], "4. At {off} kt, pull gently")]),
        Moment::Roll => ("Rolling", &[(&["ThrottleFull"], "Full throttle"), (&["RollLeft", "RollRight"], "Keep it straight"), (&["PitchUp"], "At {off} kt, pull gently"), (&["ThrottleCut"], "Throttle idle"), (&["Brakes"], "Brakes")]),
        Moment::Lift => ("Take-off", &[(&["PitchUp"], "Pull gently now"), (&["RollLeft", "RollRight"], "Keep the wings level")]),
        Moment::Land => ("Low and slow", &[(&["ThrottleDown", "ThrottleUp"], "Throttle, hold {down} kt"), (&["FlapsDown"], "Flaps down a notch"), (&["PitchUp"], "Lift the nose just above the ground"), (&["Brakes"], "Brakes, once down")]),
        Moment::Fly => ("Flying", &[(&["PitchDown", "PitchUp"], "Nose down, nose up"), (&["RollLeft", "RollRight"], "Turn left, right"), (&["RudderLeft", "RudderRight"], "Rudder left, right"), (&["ThrottleDown", "ThrottleUp"], "Throttle down, up"), (&["FlapsUp", "FlapsDown"], "Flaps up, down"), (&["TrimDown", "TrimUp"], "Trim, to rest your hand")]),
    }
}
/// An airliner's crew thinks in notches, and in what its computers do.
fn airliner(m: Moment) -> Option<(&'static str, &'static [(&'static [&'static str], &'static str)])> {
    Some(match m {
        Moment::Parked => ("Ready to go", &[(&["FlapsDown"], "1. Flaps to 1"), (&["ParkingBrake"], "2. Let the parking brake off"), (&["ThrottleFull"], "3. TOGA thrust"), (&["RollLeft", "RollRight"], "4. Keep it straight"), (&["PitchUp"], "5. At {off} kt, pull gently")]),
        Moment::Roll => ("Rolling", &[(&["ThrottleFull"], "TOGA thrust"), (&["RollLeft", "RollRight"], "Keep it straight"), (&["PitchUp"], "At {off} kt, pull gently"), (&["ThrottleCut"], "Thrust idle"), (&["ThrottleDown"], "Reverse, pressed twice"), (&["Brakes"], "Brakes")]),
        Moment::Lift => ("Take-off", &[(&["PitchUp"], "Pull gently, to 15 degrees"), (&["Gear"], "Wheels up once it climbs"), (&["ThrottleDown"], "Ease the thrust back at 1,500 ft")]),
        Moment::Land => ("Low and slow", &[(&["FlapsDown"], "Flaps a notch further"), (&["Gear"], "Wheels down"), (&["NotchDown", "NotchUp"], "Thrust a notch down, up"), (&["PitchUp"], "Lift the nose at 30 ft"), (&["ThrottleFull"], "TOGA to go around")]),
        Moment::Fly => ("Flying", &[(&["RollLeft", "RollRight"], "Further out, steeper turn"), (&["PitchDown", "PitchUp"], "Nose down, up; it stays there"), (&["ThrottleFull"], "Full thrust"), (&["NotchDown", "NotchUp"], "Thrust a notch down, up"), (&["FlapsUp", "FlapsDown"], "Flaps up, down"), (&["Gear"], "Wheels up, down"), (&["Autopilot"], "Autopilot")]),
        Moment::Cold => return None,
    })
}
/// The big jets' levers have no notches, but the rest is the same.
fn heavy(m: Moment) -> Option<(&'static str, &'static [(&'static [&'static str], &'static str)])> {
    Some(match m {
        Moment::Parked => ("Ready to go", &[(&["FlapsDown"], "1. Flaps out two stops"), (&["ParkingBrake"], "2. Let the parking brake off"), (&["ThrottleFull"], "3. Full thrust"), (&["RollLeft", "RollRight"], "4. Keep it straight"), (&["PitchUp"], "5. At {off} kt, pull gently")]),
        Moment::Roll => ("Rolling", &[(&["ThrottleFull"], "Full thrust"), (&["RollLeft", "RollRight"], "Keep it straight"), (&["PitchUp"], "At {off} kt, pull gently"), (&["ThrottleCut"], "Thrust idle"), (&["ThrottleDown"], "Reverse, pressed again at idle"), (&["Brakes"], "Brakes")]),
        Moment::Lift => ("Take-off", &[(&["PitchUp"], "Pull gently, to 12 degrees"), (&["Gear"], "Wheels up once it climbs"), (&["ThrottleDown"], "Ease the thrust back at 1,500 ft")]),
        Moment::Land => ("Low and slow", &[(&["FlapsDown"], "Flaps a stop further"), (&["Gear"], "Wheels down"), (&["ThrottleDown", "ThrottleUp"], "Thrust, hold {down} kt"), (&["PitchUp"], "Lift the nose at 40 ft"), (&["ThrottleFull"], "Full thrust to go around")]),
        Moment::Fly => ("Flying", &[(&["RollLeft", "RollRight"], "Further out, steeper turn"), (&["PitchDown", "PitchUp"], "Nose down, up; it stays there"), (&["ThrottleDown", "ThrottleUp"], "Thrust down, up"), (&["FlapsUp", "FlapsDown"], "Flaps up, down"), (&["Gear"], "Wheels up, down"), (&["Autopilot"], "Autopilot")]),
        Moment::Cold => return None,
    })
}
/// The same in every moment.
const ALWAYS: [(&[&str], &str); 5] = [(&["Radio"], "Radio, ground crew"), (&["ViewCockpit", "ViewChase", "ViewOrbit"], "Cockpit, chase, orbit"), (&["NextView"], "Next view"), (&["MouseYoke"], "Mouse steers, on or off"), (&["Reset"], "Start again")];

/// Speeds in knots at which each aircraft lifts off and comes in to land.
fn speeds(aircraft: &str) -> (f64, f64) { match aircraft { "dhc6" => (70.0, 80.0), "dr400" => (54.0, 70.0), "pc6" => (55.0, 65.0), "a320" => (145.0, 137.0), "b789" => (155.0, 147.0), "b78x" => (158.0, 150.0), "a359" => (150.0, 140.0), "a388" => (150.0, 145.0), _ => (55.0, 65.0) } }

pub fn moment(f: &Flight, off: f64, was: Option<Moment>) -> Moment {
    let running = f.engines.iter().any(|e| e.running);
    if f.on_ground { return if !running { Moment::Cold } else if f.gs_kt < 2.0 && f.parking_brake { Moment::Parked } else if f.ias_kt > off - if was == Some(Moment::Lift) { 7.0 } else { 2.0 } && f.throttle > 0.6 { Moment::Lift } else { Moment::Roll } }
    // Two limits each way, so that the page does not flutter between them.
    let slack = if was == Some(Moment::Land) { 1.2 } else { 1.0 };
    if f.agl_ft < 900.0 * slack && f.vs_fpm < -200.0 / slack && f.ias_kt < (off * 1.25).max(90.0) * slack { Moment::Land } else { Moment::Fly }
}

/// How a key is written on its cap.
fn cap(name: &str) -> String { match name { "Up" => "↑".into(), "Down" => "↓".into(), "Left" => "←".into(), "Right" => "→".into(), n => n.replace("PageUp", "PgUp").replace("PageDown", "PgDn") } }
/// A list written before the radio came does not know its keys yet.
pub fn key(b: &Bindings, id: &str) -> Option<String> { b.cap(id).map(cap).or(match id { "Radio" => Some("J".into()), "RadioSide" => Some("Comma".into()), "Computer" => Some("D".into()), _ => None }) }
/// What to press for a line. The mouse and, without help, the pedals stand in for keys.
fn caps(b: &Bindings, s: &Settings, m: Moment, ids: &[&str]) -> Vec<String> {
    let ground = matches!(m, Moment::Parked | Moment::Roll);
    match ids {
        ["PitchDown", "PitchUp"] if s.mouse != MouseFlies::Off => vec!["Mouse ↑↓".into()], ["PitchUp"] if s.mouse != MouseFlies::Off => vec![if s.invert_mouse { "Mouse ↓" } else { "Mouse ↑" }.into()],
        ["RollLeft", "RollRight"] if s.mouse == MouseFlies::Both && (!ground || s.auto_rudder) => vec!["Mouse ←→".into()],
        ["RollLeft", "RollRight"] if ground && !s.auto_rudder => ["RudderLeft", "RudderRight"].iter().filter_map(|id| key(b, id)).collect(), _ => ids.iter().filter_map(|id| key(b, id)).collect(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn guide(mut commands: Commands, desk: Res<Desk>, mut settings: ResMut<Settings>, setup: Res<Setup>, keys: Res<ButtonInput<KeyCode>>, flight: Res<Flight>, mut b: ResMut<Bindings>, f: Res<Fonts>, time: Res<Time<Real>>, old: Query<Entity, With<Guide>>, mut shown: Local<Option<Moment>>, mut set: Local<(MouseFlies, bool, bool)>, mut wish: Local<(Option<Moment>, f32)>) {
    let flying = desk.screen == Screen::Flight;
    if flying && b.hit("KeyList", KeyCode::KeyK, &keys) { settings.guide = !settings.guide }
    if !flying || !settings.guide { if shown.is_some() || !old.is_empty() { for e in &old { commands.entity(e).despawn() } *shown = None } return }
    let (mut off, down) = speeds(&setup.aircraft); if flight.rotate_kt > 0.0 { off = flight.rotate_kt } let now = moment(&flight, off, *shown);
    // A bounce of the wheels is no new moment.
    if wish.0 != Some(now) { *wish = (Some(now), 0.0) } wish.1 += time.delta_secs();
    let is = (settings.mouse, settings.invert_mouse, settings.auto_rudder); let fresh = b.changed(time.delta_secs()) | (std::mem::replace(&mut *set, is) != is); if b.list.actions.is_empty() { b.read() }
    if !fresh && (*shown == Some(now) || (shown.is_some() && wish.1 < 0.7)) { return }
    for e in &old { commands.entity(e).despawn() } *shown = Some(now);
    let (title, own) = Some(()).filter(|_| !flight.notch.is_empty()).and_then(|_| airliner(now)).or_else(|| common::liner::big(&setup.aircraft).then(|| heavy(now)).flatten()).unwrap_or_else(|| lines(now));
    commands.spawn((Guide, Node { position_type: PositionType::Absolute, right: px(24), top: px(24), width: px(318), padding: UiRect::axes(px(16), px(12)), ..column(7.0) }, BackgroundColor(PAPER.with_alpha(0.9)), GlobalZIndex(6))).with_children(|p| {
        p.spawn(f.sign(title, 22.0, MAGENTA));
        let line = |p: &mut ChildSpawnerCommands, ids: &[&str], what: &str| {
            let caps = caps(&b, &settings, now, ids); if caps.is_empty() { return }
            p.spawn(Node { column_gap: px(10), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                p.spawn(Node { width: px(92), column_gap: px(4), justify_content: JustifyContent::FlexEnd, flex_shrink: 0.0, ..default() }).with_children(|p| for c in caps {
                    p.spawn((Node { min_width: px(26), padding: UiRect::axes(px(6), px(1)), justify_content: JustifyContent::Center, border: UiRect::all(px(1)).with_bottom(px(2)), border_radius: BorderRadius::all(px(3)), ..default() }, BorderColor::all(FAINT), BackgroundColor(Color::WHITE))).with_child((f.bold(c, 13.0, INK), TextLayout::no_wrap()));
                });
                p.spawn((f.text(what.replace("{off}", &off.to_string()).replace("{down}", &down.to_string()), 14.0, INK), Node { flex_shrink: 1.0, ..default() }));
            });
        };
        for (ids, what) in own { line(p, ids, what) }
        p.spawn(rule()); for (ids, what) in ALWAYS { line(p, ids, what) }
        p.spawn(f.text(format!("{} hides this list, {} the names, Esc: menu", key(&b, "KeyList").unwrap_or_default(), key(&b, "Names").unwrap_or_default()), 12.5, FAINT));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(change: impl FnOnce(&mut Flight)) -> Moment { let mut f = Flight::default(); f.engines = vec![common::sim::Engine { running: true, ..default() }]; f.throttle = 0.9; f.on_ground = true; change(&mut f); moment(&f, 55.0, None) }
    #[test] fn the_page_fits_the_moment() {
        assert_eq!(at(|f| f.engines[0].running = false), Moment::Cold); assert_eq!(at(|f| f.parking_brake = true), Moment::Parked);
        assert_eq!(at(|f| { f.gs_kt = 30.0; f.ias_kt = 30.0 }), Moment::Roll); assert_eq!(at(|f| { f.gs_kt = 56.0; f.ias_kt = 56.0 }), Moment::Lift);
        assert_eq!(at(|f| { f.on_ground = false; f.agl_ft = 3000.0; f.ias_kt = 100.0 }), Moment::Fly);
        assert_eq!(at(|f| { f.on_ground = false; f.agl_ft = 400.0; f.ias_kt = 65.0; f.vs_fpm = -500.0 }), Moment::Land);
    }
    /// Every line must find its action, or it would silently vanish.
    #[test] fn every_line_has_a_key() {
        let mut b = Bindings::default(); b.read(); if b.list.actions.is_empty() { return }
        for m in [Moment::Cold, Moment::Parked, Moment::Roll, Moment::Lift, Moment::Fly, Moment::Land] { for (ids, what) in lines(m).1.iter().chain(&ALWAYS) { for id in *ids { let k = key(&b, id); println!("{k:?} {what}"); assert!(k.is_some(), "{id}") } } }
    }
}
