//! The page of somebody who works in the tower: a strip of paper for every aircraft, what may be told to the one in hand, and what was said. The names stand over the aircraft in the picture too.
use crate::{act::{Act, Desk, Screen}, computer::{Typing, field}, signs::seen, style::*};
use bevy::prelude::*;
use common::{Bare, Eye, MainCamera, Paused, Setup, radio::{Choice, Duty, Line, Movement, Movements, Radio, Trouble, Voice, Wish}, world::{Airport, airports}};

#[derive(Component)] pub struct Strips;
/// The name that goes with an aircraft in the picture.
#[derive(Component)] pub struct Tag(u32, bool, bool);

/// The airports whose tower one can work in, nearest to this place first.
pub fn towers(lat: f64, lon: f64) -> Vec<&'static Airport> { let away = |a: &Airport| common::geo::distance_bearing((lat, lon), (a.lat, a.lon)).0; let mut v: Vec<_> = airports().iter().filter(|a| a.cab.is_some()).collect(); v.sort_by(|a, b| away(a).total_cmp(&away(b))); v }
/// The one that goes with what is set up in the menu.
pub fn nearest(setup: &Setup) -> Option<&'static Airport> { let p = crate::act::start_place(setup); towers(p.0, p.1).into_iter().next() }

/// Where a flight is and what it is about, in a few words.
fn about(m: &Movement) -> String {
    let after = |s: &str| if m.held { "holds position".into() } else { s.to_string() };
    if let Some(t) = m.trouble && matches!(m.stage, "final" | "join" | "climb") { let what = match t { Trouble::Engine => "engine failure", Trouble::Smoke => "smoke on board", Trouble::Fuel => "nearly out of fuel", Trouble::Birds => "hit by birds", Trouble::Gear => "gear trouble", Trouble::Ill => "sick passenger" }; return format!("{}: {what}{}{}", if t.mayday() { "MAYDAY" } else { "PAN-PAN" }, if m.stage == "final" { format!(", {:.0} nm", m.nm.max(0.0)) } else { String::new() }, if m.cleared { ", cleared to land" } else { "" }) }
    match (m.stage, m.wish) {
        ("hold", w) => { let high = format!("{} ft", crate::style::thousands((m.alt_ft / 100.0).round() * 100.0)); match w { Some(Wish::Divert) => format!("{high}, wants to go to {}", m.to), Some(_) => format!("{high}, wants to come in"), None => format!("circles at {high}") } }
        ("guided", w) => { let what = format!("{:.0} ft, {:.0} kt, heading {:03.0}", (m.alt_ft / 100.0).round() * 100.0, m.kt, m.heading); if m.close { format!("TOO CLOSE. {what}") } else { match w { Some(Wish::Divert) => format!("low on fuel, wants to go to {}", m.to), Some(_) => format!("wants to come in, {what}"), None if m.out => format!("{what}, to {}", m.dest), None => what } } }
        ("climb", _) if m.out && !m.dest.is_empty() => format!("climbs away, to {}", m.dest),
        ("join", _) => "on the way to the approach".into(), ("away", _) => format!("flies to {}", m.to),
        ("final", w) => format!("{:.0} nm, {}", m.nm.max(0.0), if m.cleared { "cleared to land" } else if w.is_some() { "wants to land" } else { "on approach" }),
        ("roll", _) => "slows down on the runway".into(), ("gate", _) => "wants to push back".into(),
        ("in", Some(Wish::Taxi)) => "is off the runway, wants a stand".into(), (_, Some(Wish::Taxi)) => "wants to taxi".into(), (_, Some(Wish::Cross)) => format!("wants to cross {}", m.cross), (_, Some(Wish::Depart)) => "is ready for departure".into(),
        ("in", _) => after(&if m.stand.is_empty() { "taxies in".into() } else { format!("taxies to stand {}", m.stand) }), ("push", _) => after("is pushed back"), ("out", _) => after("taxies out"),
        ("takeoff", Some(_)) => "is lined up and waits".into(), ("takeoff", _) => "takes off".into(), _ => "climbs away".into() }
}
/// The same, for somebody at a gate who may not have a clearance yet.
fn wants(m: &Movement, duty: &Duty) -> String { if m.stage == "gate" && m.wish == Some(Wish::Push) && !m.dest.is_empty() && !duty.briefed.contains(&m.id) { format!("wants clearance to {}", m.dest) } else { about(m) } }
/// Something that could be typed to a flight now.
fn example(m: &Movement, duty: &Duty) -> String {
    match m.stage { "gate" if wants(m, duty).contains("clearance") => format!("cleared to {}, runway {}", m.dest, m.runway), "gate" => "push back approved, facing west".into(), "in" | "push" => "hold position".into(), "out" if !m.runway.is_empty() => format!("runway {}, cleared for take-off", m.runway), "final" | "roll" => format!("runway {}, cleared to land", m.runway), _ => "turn left heading 330, climb and maintain 5,000".into() }
}
/// Who gets a strip, in the order in which a controller thinks of them: in the air, on the runway, on the ground. Those asleep at their gates have none.
fn board(all: &[Movement]) -> Vec<(&'static str, Vec<&Movement>)> {
    let pick = |f: fn(&Movement) -> bool| all.iter().filter(|m| f(m)).collect::<Vec<_>>(); let mut air = pick(|m| matches!(m.stage, "final")); air.sort_by(|a, b| a.nm.total_cmp(&b.nm)); let mut stack = pick(|m| matches!(m.stage, "hold" | "join" | "away" | "guided")); stack.sort_by(|a, b| a.alt_ft.total_cmp(&b.alt_ft)); let runway = pick(|m| matches!(m.stage, "roll" | "takeoff" | "climb")); let mut ground = pick(|m| matches!(m.stage, "in" | "push" | "out") || m.stage == "gate" && m.wish.is_some());
    ground.sort_by(|a, b| b.wish.is_some().cmp(&a.wish.is_some()).then(a.id.cmp(&b.id))); [("Coming in", air), ("In the air", stack), ("Runway", runway), ("On the ground", ground)].into_iter().filter(|b| !b.1.is_empty()).collect()
}
/// The next one to turn to: whoever has waited longest, or the next on the board.
pub fn next(all: &[Movement], now: Option<u32>, by: i32) -> Option<u32> {
    if by == 0 { return all.iter().filter(|m| m.wish.is_some() && Some(m.id) != now).max_by(|a, b| { let u = |m: &Movement| m.waited + if m.trouble.is_some() { 600.0 } else if m.wish == Some(Wish::Land) { 60.0 } else { 0.0 }; u(a).total_cmp(&u(b)) }).map(|m| m.id).or(now) }
    let v: Vec<u32> = board(all).into_iter().flat_map(|b| b.1).map(|m| m.id).collect(); if v.is_empty() { return None } let n = v.len() as i32; Some(v[match now.and_then(|p| v.iter().position(|i| *i == p)) { Some(i) => (i as i32 + by).rem_euclid(n), None if by > 0 => 0, None => n - 1 } as usize])
}
fn time(s: f64) -> String { format!("{}:{:02}", s as u32 / 60, s as u32 % 60) }

/// What the page shows, to know when to draw it again.
#[derive(PartialEq, Clone, Default)] pub struct Drawn { strips: Vec<(&'static str, u32, String, bool, bool)>, picked: Option<u32>, choices: Vec<Choice>, said: usize, last: String, count: (u32, u32, u32), paused: bool, typed: (bool, String) }
#[allow(clippy::too_many_arguments)]
pub fn page(mut commands: Commands, desk: Res<Desk>, duty: Res<Duty>, moves: Res<Movements>, (radio, typing): (Res<Radio>, Res<Typing>), paused: Res<Paused>, bare: Option<Res<Bare>>, f: Res<Fonts>, old: Query<Entity, With<Strips>>, mut was: Local<Option<Drawn>>) {
    if desk.screen != Screen::Tower || bare.is_some() { if was.is_some() || !old.is_empty() { for e in &old { commands.entity(e).despawn() } *was = None } return }
    let groups = board(&moves.all); let strips = groups.iter().flat_map(|(g, v)| v.iter().map(|m| (*g, m.id, wants(m, &duty), m.wish.is_some() || m.close, m.waited > 45.0))).collect();
    let now = Drawn { strips, picked: duty.picked, choices: radio.tower.clone(), said: radio.said.len(), last: radio.said.iter().last().map_or(String::new(), |l| l.text.clone()), count: (duty.landed, duty.departed, duty.around), paused: paused.0, typed: (typing.on, typing.text.clone()) };
    if was.as_ref() == Some(&now) { return } for e in &old { commands.entity(e).despawn() } *was = Some(now.clone());
    let place = moves.field.map_or("Tower", |k| airports()[k].name.as_str());
    commands.spawn((Strips, Solid, Node { position_type: PositionType::Absolute, right: px(24), top: px(24), width: px(372), padding: UiRect::axes(px(16), px(12)), ..column(7.0) }, BackgroundColor(PAPER.with_alpha(0.94)), GlobalZIndex(6))).with_children(|p| {
        p.spawn(f.sign(place, 24.0, INK));
        p.spawn(f.text(format!("{} landed, {} sent off{}", now.count.0, now.count.1, match now.count.2 { 0 => String::new(), n => format!(", {n} sent round") }), 13.0, FAINT));
        if groups.is_empty() { p.spawn(f.text("Nobody about yet", 14.0, FAINT)); }
        for (title, all) in &groups {
            p.spawn(rule()); p.spawn(f.text(*title, 12.5, FAINT));
            // A board has only so much room; who wants something always has a place.
            for m in all.iter().take(8) { let on = duty.picked == Some(m.id); let asks = m.wish.is_some() || m.close || m.trouble.is_some();
                p.spawn((Press { act: Act::Pick(m.id), look: Look::Row }, Node { padding: UiRect::axes(px(9), px(4)), margin: UiRect::horizontal(px(-9)), border: UiRect::left(px(4)), flex_shrink: 0.0, ..column(0.0) }, BorderColor::all(if on || asks { MAGENTA } else { RULE }))).with_children(|p| {
                    p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, ..default() }).with_children(|p| { p.spawn((f.bold(m.call.clone(), 15.0, if on { MAGENTA } else { INK }), TextLayout::no_wrap())); if !m.runway.is_empty() { p.spawn((f.bold(m.runway.clone(), 13.0, FAINT), TextLayout::no_wrap())); } });
                    p.spawn(f.text(wants(m, &duty), 13.5, if asks { MAGENTA_DARK } else { FAINT }));
                });
                if on { p.spawn(Node { padding: UiRect::left(px(10)), ..column(1.0) }).with_children(|p| for (i, c) in radio.tower.iter().enumerate().take(9) {
                    p.spawn((Press { act: Act::Ask(c.id), look: Look::Row }, Node { column_gap: px(10), padding: UiRect::axes(px(6), px(3)), align_items: AlignItems::Center, ..default() })).with_children(|p| {
                        p.spawn((Node { min_width: px(26), padding: UiRect::axes(px(6), px(1)), justify_content: JustifyContent::Center, border: UiRect::all(px(1)).with_bottom(px(2)), border_radius: BorderRadius::all(px(3)), flex_shrink: 0.0, ..default() }, BorderColor::all(FAINT), BackgroundColor(WHITE))).with_child((f.bold(format!("{}", i + 1), 13.0, INK), TextLayout::no_wrap()));
                        p.spawn((f.text(c.words.clone(), 14.5, INK), Node { flex_shrink: 1.0, ..default() }));
                    });
                }); }
            }
        }
    });
    // What was said, below at the left, on a dark strip that leaves the runway in sight.
    commands.spawn((Strips, Node { position_type: PositionType::Absolute, left: px(24), bottom: px(24), width: px(520), ..column(6.0) }, GlobalZIndex(6))).with_children(|p| {
        let all: Vec<&Line> = radio.said.iter().filter(|l| l.voice != Voice::Crew && l.voice != Voice::Pilot).collect(); let n = all.len();
        for l in &all[n.saturating_sub(4)..] { let own = !matches!(l.voice, Voice::Other(_)); let dim = if own { 0.75 } else { 1.0 };
            p.spawn((Node { padding: UiRect::axes(px(12), px(6)), margin: UiRect::left(px(if own { 26.0 } else { 0.0 })), align_self: AlignSelf::FlexStart, border_radius: BorderRadius::all(px(4)), ..column(0.0) }, BackgroundColor(Color::srgba(0.0, 0.03, 0.06, 0.86)))).with_children(|p| { p.spawn(f.bold(if own { "You".to_string() } else { l.station.clone() }, 12.5, WHITE.with_alpha(0.75 * dim))); p.spawn(f.text(l.text.clone(), 15.0, WHITE.with_alpha(dim))); });
        }
        let who = duty.picked.and_then(|p| moves.all.iter().find(|m| m.id == p)).map(|m| (m.call.clone(), example(m, &duty))); field(p, &f, &typing, &who.map_or_else(|| "Enter: type to a flight, such as \"Swiss 482, turn left heading 330, descend and maintain 4,000\"".to_string(), |(c, e)| format!("Enter: type to {c}, such as \"{e}\"")));
        p.spawn((Node { padding: UiRect::axes(px(12), px(4)), align_self: AlignSelf::FlexStart, border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.03, 0.06, 0.80)))).with_child(f.text(if now.paused { "Paused" } else { "Tab: who has waited longest.  Right button: look around.  Wheel: binoculars." }, 12.5, WHITE.with_alpha(0.8)));
    });
    let _ = time;
}

/// Names over the aircraft. A click on one takes up its strip.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn tags(mut commands: Commands, desk: Res<Desk>, duty: Res<Duty>, moves: Res<Movements>, bare: Option<Res<Bare>>, eye: Res<Eye>, f: Res<Fonts>, scale: Res<UiScale>, camera: Query<&Camera, With<MainCamera>>, mut old: Query<(Entity, &Tag, &mut Node, &ComputedNode)>) {
    if desk.screen != Screen::Tower || bare.is_some() { for (e, ..) in &old { commands.entity(e).despawn() } return }
    let room = camera.iter().find_map(|c| c.logical_viewport_size()).unwrap_or(Vec2::new(1600.0, 900.0)) / scale.0; let look = |m: &Movement| Tag(m.id, duty.picked == Some(m.id), m.wish.is_some()); let wanted: Vec<&Movement> = moves.all.iter().filter(|m| m.stage != "gate" || m.wish.is_some()).collect();
    for (e, t, ..) in &old { if !wanted.iter().any(|m| { let l = look(m); (l.0, l.1, l.2) == (t.0, t.1, t.2) }) { commands.entity(e).despawn() } }
    for m in &wanted { let l = look(m); if old.iter().any(|o| (o.1.0, o.1.1, o.1.2) == (l.0, l.1, l.2)) { continue } let (on, asks) = (l.1, l.2);
        commands.spawn((l, Press { act: Act::Pick(m.id), look: Look::Pin(on) }, Node { position_type: PositionType::Absolute, left: px(-500), padding: UiRect::axes(px(8), px(1)), border: UiRect::all(px(if asks { 2 } else { 1 })), border_radius: BorderRadius::all(px(3)), ..default() }, BorderColor::all(if asks { MAGENTA } else { INK.with_alpha(0.5) }), GlobalZIndex(if on { 4 } else { 2 }))).with_child((f.bold(m.call.clone(), 12.5, if on { WHITE } else { INK }), TextLayout::no_wrap())); }
    for (_, t, mut n, size) in &mut old { let Some(m) = moves.all.iter().find(|m| m.id == t.0) else { continue }; let up = common::geo::up_at(m.pos) * 7.0; let Some(p) = seen(&eye, m.pos + up) else { if n.display != Display::None { n.display = Display::None } continue };
        let size = size.size * size.inverse_scale_factor; n.display = Display::Flex; n.left = px(room.x * 0.5 + p.x * room.y * 0.5 - size.x * 0.5); n.top = px(room.y * 0.5 - p.y * room.y * 0.5 - size.y - 4.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(id: u32, stage: &'static str, wish: Option<Wish>, waited: f64, nm: f64) -> Movement { Movement { id, call: format!("Swiss {id}"), spoken: String::new(), stage, wish, waited, held: false, cleared: false, runway: "35L".into(), cross: "35R".into(), stand: "7".into(), nm, pos: default(), kt: 0.0, alt_ft: 0.0, trouble: None, blown: false, to: String::new(), ..Default::default() } }
    #[test] fn the_board_shows_who_moves_and_tab_finds_who_waits() {
        let all = [m(1, "gate", None, 0.0, 0.0), m(2, "gate", Some(Wish::Push), 90.0, 0.0), m(3, "final", Some(Wish::Land), 40.0, 5.0), m(4, "final", None, 0.0, 2.0), m(5, "takeoff", None, 0.0, 0.0)];
        let b = board(&all); assert_eq!(b.iter().map(|b| (b.0, b.1.iter().map(|m| m.id).collect::<Vec<_>>())).collect::<Vec<_>>(), [("Coming in", vec![4, 3]), ("Runway", vec![5]), ("On the ground", vec![2])]);
        assert_eq!(next(&all, None, 0), Some(3), "who is in the air cannot wait"); assert_eq!(next(&all, Some(3), 0), Some(2)); assert_eq!(next(&all, Some(4), 1), Some(3)); assert_eq!(next(&all, Some(4), -1), Some(2)); assert_eq!(next(&[], None, 1), None);
        assert_eq!(about(&all[2]), "5 nm, wants to land"); let towers = towers(45.7, 5.0); assert_eq!(towers[0].icao, "LFLL"); assert!(towers.len() >= 6, "{}", towers.len());
    }
}
