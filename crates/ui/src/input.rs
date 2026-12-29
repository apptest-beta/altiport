//! Mouse and keyboard on the interface. The engine's own buttons only know the mouse in a window, so hits are found here from where things were drawn.
use crate::{above::Country, act::{Act, Acts, Desk, Fold, Screen, airborne, airfield, pause}, chart::{MapView, View, Which}, controls::Bindings, style::*, values::{Dial, Model}};
use bevy::{input::mouse::{AccumulatedMouseScroll, MouseScrollUnit}, prelude::*, ui::{CalculatedClip, ComputedStackIndex, UiGlobalTransform}, window::PrimaryWindow};
use bevy::input::keyboard::KeyboardInput;
use crate::computer::{Typing, strokes, tap};
use common::{radio::{Duty, Movements, Radio, Typed}, Computer, Cue, Mouse, Notice, Paused, Stage, Start, Tap};

#[derive(Resource, Default)]
pub struct Pointer {
    /// What the mouse is on, what it went down on, and what the keyboard would press.
    pub over: Option<Entity>, pub held: Option<Entity>, pub focus: Option<Entity>,
    /// The last input came from the keyboard, so the focus is worth showing.
    pub keyboard: bool,
    /// The thing with the focus, to find it again after the page was drawn afresh.
    known: Option<Known>,
    at: Option<Vec2>, dragged: f32,
}
#[derive(Clone, PartialEq)] enum Known { Act(Act), Dial(Dial) }
/// A slider; the mouse may take hold of it anywhere.
#[derive(Component, Clone, Copy)] #[require(Node, Outline)] pub struct Slide(pub Dial);
/// The part of a slider that shows how far it is, and its handle.
#[derive(Component)] pub struct Fill(pub Dial);
#[derive(Component)] pub struct Knob(pub Dial);

type Drawn<'a> = (Entity, &'a ComputedNode, &'a UiGlobalTransform, &'a ComputedStackIndex, &'a InheritedVisibility, Option<&'a CalculatedClip>);
fn hit(d: &(Entity, &ComputedNode, &UiGlobalTransform, &ComputedStackIndex, &InheritedVisibility, Option<&CalculatedClip>), at: Vec2) -> bool {
    d.4.get() && d.1.size.x > 0.0 && d.1.contains_point(*d.2, at) && d.5.is_none_or(|c| c.contains_point(at))
}
/// Centre-based place of a point inside a node, in interface units.
fn inside(node: &ComputedNode, t: &UiGlobalTransform, at: Vec2) -> Vec2 { t.try_inverse().map_or(Vec2::ZERO, |i| i.transform_point2(at)) * node.inverse_scale_factor }

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn mouse(window: Query<&Window, With<PrimaryWindow>>, buttons: Res<ButtonInput<MouseButton>>, wheel: Res<AccumulatedMouseScroll>, mut p: ResMut<Pointer>, mut shared: ResMut<Mouse>, mut acts: ResMut<Acts>, mut desk: ResMut<Desk>, mut model: Model, mut cues: MessageWriter<Cue>,
    targets: Query<(Drawn, Option<&Press>, Option<&Slide>, Option<&MapView>, Has<Country>), Or<(With<Press>, With<Slide>, With<MapView>, With<Solid>)>>, mut scrolls: Query<(Drawn, &mut ScrollPosition), With<Scrolls>>) {
    // While the player looks around, the mouse belongs to the view.
    shared.menu = !matches!(desk.screen, Screen::Flight | Screen::Photo);
    let at = if shared.looking { None } else { window.iter().next().and_then(|w| w.physical_cursor_position()) };
    let top = at.and_then(|at| targets.iter().filter(|t| hit(&t.0, at)).max_by_key(|t| t.0.3.0));
    let (over, country) = (top.as_ref().map(|t| t.0.0), desk.screen == Screen::Field && top.as_ref().is_some_and(|t| t.4 || matches!(t.1, Some(Press { look: Look::Pin(_), .. })))); shared.on_ui = over.is_some() || p.held.is_some();
    if over != p.over { if top.as_ref().is_some_and(|t| t.1.is_some()) { cues.write(Cue::Hover); } p.over = over }
    let last = std::mem::replace(&mut p.at, at);
    let Some(at) = at else { p.held = None; return };
    if last.is_some_and(|l| l != at) { p.keyboard = false }

    if buttons.just_pressed(MouseButton::Left) { p.held = over; p.dragged = 0.0; p.focus = None; p.known = None; p.keyboard = false }
    let moved = last.map_or(Vec2::ZERO, |l| at - l);
    if country && buttons.pressed(MouseButton::Right) && let Some(v) = &mut desk.above { v.swing(moved) }
    if let Some(held) = p.held && let Ok((d, press, slide, map, country)) = targets.get(held) {
        if country { let high = d.1.size.y; if let Some(v) = &mut desk.above { v.drag(moved, high) } }
        p.dragged += moved.length();
        if let Some(s) = slide { let (low, high, _) = s.0.range(); let x = inside(d.1, d.2, at).x / (d.1.size.x * d.1.inverse_scale_factor - KNOB) + 0.5; s.0.set(&mut model, low + (high - low) * x as f64) }
        if let Some(m) = map && p.dragged > 4.0 && let Some(v) = held_view(m.0, &mut desk) { v.slide(-moved * d.1.inverse_scale_factor); if m.0 == Which::Knee { desk.following = false } }
        if buttons.just_released(MouseButton::Left) {
            if let Some(b) = press && over == Some(held) { acts.0.push(b.act.clone()) }
            // A click on open country puts a start in the air there.
            if let Some(m) = map && m.0 == Which::Field && p.dragged <= 4.0 && matches!(model.setup.start, Start::Air { .. }) {
                let (lat, lon) = desk.field.place(inside(d.1, d.2, at)); model.setup.start = airborne(&model.setup, lat, lon, airfield(&desk.airfield).map(|(_, a)| a));
            }
        }
    }
    if !buttons.pressed(MouseButton::Left) { p.held = None }

    let turned = wheel.delta.y * if wheel.unit == MouseScrollUnit::Line { 1.0 } else { 0.02 };
    if turned != 0.0 && country { if let Some(v) = &mut desk.above { v.near(turned as f64) } } else if turned != 0.0 {
        // Over a map, or over a symbol lying on it, the wheel zooms about the mouse.
        if let Some((d, _, _, Some(m), _)) = targets.iter().filter(|t| t.3.is_some() && hit(&t.0, at)).max_by_key(|t| t.0.3.0) && let Some(v) = held_view(m.0, &mut desk) {
            let from = inside(d.1, d.2, at); let before = v.scale; v.zoom(turned as f64);
            if !(m.0 == Which::Knee && desk.following) && let Some(v) = held_view(m.0, &mut desk) { let k = (before / v.scale) as f32; v.slide(from * k - from) }
        } else if let Some((d, mut s)) = scrolls.iter_mut().filter(|t| hit(&t.0, at)).max_by_key(|t| t.0.3.0) { s.0.y = scrolled(d.1, s.0.y - turned * 60.0) }
    }
}
fn scrolled(n: &ComputedNode, y: f32) -> f32 { y.clamp(0.0, ((n.content_size.y - n.size.y) * n.inverse_scale_factor).max(0.0)) }
fn held_view(w: Which, desk: &mut Desk) -> Option<&mut View> { match w { Which::Field => Some(&mut desk.field), Which::Knee => Some(&mut desk.knee), _ => None } }

/// Keys of the interface. Runs before anything else reads the keyboard; keys meant for a page never reach the aircraft.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn keys(mut keys: ResMut<ButtonInput<KeyCode>>, mut p: ResMut<Pointer>, mut desk: ResMut<Desk>, mut acts: ResMut<Acts>, mut model: Model, mut paused: ResMut<Paused>, (bindings, moves, duty, radio, mut typing, mut computer, mut pressed, mut typed, mut taps, mut notices): (Res<Bindings>, Res<Movements>, Res<Duty>, Res<Radio>, ResMut<Typing>, ResMut<Computer>, MessageReader<KeyboardInput>, MessageWriter<Typed>, MessageWriter<Tap>, MessageWriter<Notice>), stage: Res<State<Stage>>, mut next: ResMut<NextState<Stage>>, mut cues: MessageWriter<Cue>, mut commands: Commands,
    targets: Query<(Drawn, Option<&Press>, Option<&Slide>), Or<(With<Press>, With<Slide>)>>, mut scrolls: Query<(Drawn, &mut ScrollPosition), With<Scrolls>>) {
    use KeyCode::*;
    let strokes = strokes(&mut pressed);
    // The next key belongs to the binding being taught.
    if bindings.learning() { return }
    if *stage.get() != Stage::Flying || !matches!(desk.screen, Screen::Flight | Screen::Tower) { if typing.on { *typing = default() } }
    // Something is being written: every key belongs to it.
    else if typing.on {
        for (code, text) in strokes { match code { Enter | NumpadEnter => { if !typing.text.trim().is_empty() { typed.write(Typed(typing.text.trim().to_string())); } *typing = default(); cues.write(Cue::Click); break } Escape => { *typing = default(); break } Backspace => { typing.text.pop(); } _ => if let Some(t) = text && typing.text.len() < 160 { typing.text.extend(t.chars().filter(|c| !c.is_control())) } } }
        return keys.reset_all()
    }
    else if computer.open && computer.have && desk.screen == Screen::Flight {
        for (code, text) in strokes { if code == Escape { computer.open = false; cues.write(Cue::Close); } else if let Some(k) = tap(code, text.as_deref()) { taps.write(Tap(k)); cues.write(Cue::Click); } }
        // Nothing typed here reaches the aircraft.
        return keys.reset_all()
    }
    // A page that was drawn afresh has new parts; the focus goes to the one that does the same.
    if p.focus.is_some_and(|f| !targets.contains(f)) { p.focus = p.known.as_ref().and_then(|k| targets.iter().find(|t| *k == known(t.1, t.2)).map(|t| t.0.0)) }
    if keys.just_pressed(F12) { crate::hud::photograph(&mut commands); cues.write(Cue::Shutter); keys.reset(F12) }
    match desk.screen {
        Screen::Replay => {
            // A video being made can only be ended. Otherwise the keys for the cameras go on to the pilot's seat.
            if model.replay.saving { if keys.just_pressed(Escape) { model.replay.stop = true } keys.reset_all(); return }
            for (k, a) in [(Escape, Some(Act::EndReplay)), (Space, Some(Act::Play)), (ArrowLeft, None), (ArrowRight, None)] { if keys.just_pressed(k) { match a { Some(a) => acts.0.push(a), None => model.replay.skip(if k == ArrowLeft { -5.0 } else { 5.0 }) } } keys.reset(k) }
        }
        Screen::Loading => if keys.just_pressed(Escape) { next.set(Stage::Menu) },
        Screen::Flight | Screen::Map | Screen::Photo | Screen::Tower if *stage.get() == Stage::Flying => {
            let map = desk.screen == Screen::Map;
            if keys.just_pressed(Escape) { if matches!(desk.screen, Screen::Flight | Screen::Tower) { pause(&mut desk, &mut paused); cues.write(Cue::Open); } else { desk.go(Screen::Flight); cues.write(Cue::Close); } keys.reset(Escape) }
            else if bindings.hit("PhotoMode", F10, &keys) { let s = if desk.screen == Screen::Photo { Screen::Flight } else { Screen::Photo }; desk.go(s) }
            else if desk.screen == Screen::Tower {
                // Nothing typed here reaches the aircraft that is parked below.
                let by = if keys.just_pressed(Tab) { Some(0) } else if keys.just_pressed(ArrowDown) { Some(1) } else if keys.just_pressed(ArrowUp) { Some(-1) } else { None }; if let Some(by) = by && let Some(id) = crate::tower::next(&moves.all, duty.picked, by) { acts.0.push(Act::Pick(id)) }
                if keys.just_pressed(Enter) || keys.just_pressed(NumpadEnter) { typing.on = true }
                for (i, k) in [Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9].into_iter().enumerate() { if keys.just_pressed(k) && let Some(c) = radio.tower.get(i) { acts.0.push(Act::Ask(c.id)) } }
                keys.reset_all(); return
            }
            else if keys.just_pressed(Enter) && radio.open && radio.side == common::radio::Side::Tower && !radio.station.is_empty() { typing.on = true; keys.reset(Enter) }
            else if !map && !computer.away && bindings.hit("Computer", KeyD, &keys) { if computer.have { computer.open = true; cues.write(Cue::Open); return keys.reset_all() } notices.write(Notice("This aircraft has no flight computer. File a flight plan over the radio (J)".into())); }
            else if bindings.hit("Map", KeyM, &keys) { desk.go(if map { Screen::Flight } else { Screen::Map }); cues.write(if map { Cue::Close } else { Cue::Open }); }
            if bindings.hit("Names", KeyN, &keys) { model.settings.signs = !model.settings.signs; cues.write(Cue::Click); }
        }
        _ => {}
    }
    if !desk.takes_keys() { return }
    let busy = keys.get_just_pressed().next().is_some(); if desk.sudden(busy) { return keys.reset_all() }
    let hand = |k: &ButtonInput<KeyCode>, list: &[KeyCode]| list.iter().any(|&x| k.just_pressed(x));
    let mut all: Vec<_> = targets.iter().filter(|t| t.0.4.get() && t.0.1.size.x > 0.0 && !matches!(t.1, Some(Press { look: Look::Symbol(_) | Look::Pin(_), .. }))).collect(); all.sort_by_key(|t| t.0.3.0);
    let here = p.focus.and_then(|f| all.iter().position(|t| t.0.0 == f)); let slide = here.and_then(|i| all[i].2);
    let back = keys.any_pressed([ShiftLeft, ShiftRight]);
    let step = if hand(&keys, &[ArrowDown]) || (hand(&keys, &[Tab]) && !back) || (slide.is_none() && hand(&keys, &[ArrowRight])) { 1 } else if hand(&keys, &[ArrowUp]) || hand(&keys, &[Tab]) || (slide.is_none() && hand(&keys, &[ArrowLeft])) { -1 } else { 0 };
    if step != 0 && !all.is_empty() {
        let i = match here { Some(i) => (i as i32 + step).rem_euclid(all.len() as i32) as usize, None if step > 0 => 0, None => all.len() - 1 };
        let t = &all[i]; p.focus = Some(t.0.0); p.known = Some(known(t.1, t.2)); p.keyboard = true; cues.write(Cue::Hover);
        // Bring it into the visible part of the list it is in.
        for (d, mut s) in &mut scrolls {
            let (c, half) = (t.0.2.translation - d.2.translation, d.1.size * 0.5); if c.x.abs() > half.x || t.0.5.is_none() { continue }
            let (mine, k) = (t.0.1.size.y * 0.5 + 12.0, d.1.inverse_scale_factor);
            let over = if c.y + mine > half.y { c.y + mine - half.y } else if c.y - mine < -half.y { c.y - mine + half.y } else { 0.0 };
            if over != 0.0 { s.0.y = scrolled(d.1, s.0.y + over * k) }
        }
    }
    if let Some(Slide(d)) = slide { let by = hand(&keys, &[ArrowRight]) as i32 - hand(&keys, &[ArrowLeft]) as i32; if by != 0 { let v = d.get(&model) + d.range().2 * by as f64; d.set(&mut model, v) } }
    if hand(&keys, &[Enter, NumpadEnter, Space]) {
        if let Some(b) = here.and_then(|i| all[i].1) { acts.0.push(b.act.clone()) }
        else if !hand(&keys, &[Space]) && (desk.screen != Screen::Landed || keys.just_pressed(Enter)) { acts.0.push(match desk.screen { Screen::Paused => Act::Resume, Screen::Over | Screen::Landed => Act::Restart, _ => Act::Fly }) }
    }
    if keys.just_pressed(Escape) { if desk.fold.is_some() { acts.0.push(Act::Shut) } else if matches!(desk.screen, Screen::Paused | Screen::Landed) { acts.0.push(Act::Resume) } else if desk.screen == Screen::Field { acts.0.push(Act::Leave) } }
    keys.reset_all();
}
fn known(press: Option<&Press>, slide: Option<&Slide>) -> Known { match (press, slide) { (Some(p), _) => Known::Act(p.act.clone()), (_, Some(s)) => Known::Dial(s.0), _ => Known::Act(Act::Shut) } }

/// Width of a slider's handle.
pub const KNOB: f32 = 14.0;
/// Puts sliders where their values are, and rings the one with the focus.
#[allow(clippy::type_complexity)]
pub fn sliders(model: Model, p: Res<Pointer>, mut parts: ParamSet<(Query<(&Fill, &mut Node)>, Query<(&Knob, &mut Node)>, Query<(Entity, &Slide, &mut Outline)>)>) {
    let share = |d: Dial| { let (low, high, _) = d.range(); ((d.get(&model) - low) / (high - low)).clamp(0.0, 1.0) as f32 * 100.0 };
    for (f, mut n) in &mut parts.p0() { let w = percent(share(f.0)); if n.width != w { n.width = w } }
    for (k, mut n) in &mut parts.p1() { let l = percent(share(k.0)); if n.left != l { n.left = l } }
    for (e, _, mut o) in &mut parts.p2() { let r = if p.focus == Some(e) && p.keyboard { Outline::new(px(2), px(3), MAGENTA) } else { Outline::default() }; if *o != r { *o = r } }
}
/// A slider of a given width. `track` colours its line; without it, the part up to the handle is ink.
pub fn slider(p: &mut ChildSpawnerCommands, dial: Dial, width: Val, track: Option<BackgroundGradient>) {
    let thick = if track.is_some() { 14.0 } else { 4.0 };
    p.spawn((Slide(dial), Node { width, height: px(30), align_items: AlignItems::Center, padding: UiRect::horizontal(px(KNOB * 0.5)), flex_shrink: 0.0, ..default() })).with_children(|p| {
        let mut line = p.spawn((Node { width: percent(100), height: px(thick), ..default() }, BackgroundColor(RULE)));
        match track { Some(t) => { line.insert((t, crate::screens::DayTrack)); } None => { line.with_child((Fill(dial), Node { height: percent(100), ..default() }, BackgroundColor(INK))); } }
        line.with_child((Knob(dial), Node { position_type: PositionType::Absolute, width: px(KNOB), height: px(24), margin: UiRect::left(px(-KNOB * 0.5)), top: px(thick * 0.5 - 12.0), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(3)), ..default() }, BorderColor::all(PAPER), BackgroundColor(MAGENTA)));
    });
}
/// The page with controls is the only one that needs its file watched.
pub fn watch_controls(mut b: ResMut<Bindings>, mut desk: ResMut<Desk>, time: Res<Time<Real>>) { if desk.fold == Some(Fold::Controls) && b.changed(time.delta_secs()) { desk.stale = true } }
