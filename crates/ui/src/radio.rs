//! The radio in the corner of the picture: who one is tuned to, what was said, and what may be asked for, each with a number. When it is closed, whoever speaks is still written there for a few seconds.
use crate::{act::{Act, Desk, Screen}, computer::{Typing, field}, controls::Bindings, guide::key, style::*};
use bevy::prelude::*;
use common::{Bare, Cue, Stage, radio::{Line, Radio, Say, Side, Voice}};

#[derive(Component)] pub struct RadioPage;
/// Lines that were heard while the page was closed, with the seconds they still stay.
#[derive(Resource, Default)] pub struct Heard { lines: Vec<(Line, f32)>, /// How much has been said so far, to know when the page is out of date.
    count: u64 }

/// J opens and closes the page, another key turns it to the other side. Pictures without anything written on them close it.
#[allow(clippy::too_many_arguments)]
pub fn open(mut radio: ResMut<Radio>, desk: Res<Desk>, stage: Res<State<Stage>>, bare: Option<Res<Bare>>, keys: Res<ButtonInput<KeyCode>>, b: Res<Bindings>, mut cues: MessageWriter<Cue>) {
    if *stage.get() != Stage::Flying || bare.is_some() || desk.screen == Screen::Photo { if radio.open { radio.open = false } return }
    if !shown(&desk) || b.learning() { return }
    if b.hit("Radio", KeyCode::KeyJ, &keys) { radio.open = !radio.open; cues.write(if radio.open { Cue::Open } else { Cue::Close }); }
    else if radio.open && b.hit("RadioSide", KeyCode::Comma, &keys) { radio.side = match radio.side { Side::Tower => Side::Crew, Side::Crew => Side::Tower }; cues.write(Cue::Click); }
}
fn shown(desk: &Desk) -> bool { matches!(desk.screen, Screen::Flight | Screen::Map) }
/// Seconds one needs to read it, and no shorter than it takes to say.
fn stay(text: &str) -> f32 { (5.0 + text.split_whitespace().count() as f32 * 0.55).clamp(8.0, 34.0) }
pub fn hear(mut said: MessageReader<Say>, mut heard: ResMut<Heard>, stage: Res<State<Stage>>, time: Res<Time<Real>>, paused: Res<common::Paused>) {
    if *stage.get() != Stage::Flying { said.clear(); if !heard.lines.is_empty() { heard.lines.clear() } return }
    if !paused.0 && !heard.lines.is_empty() { let dt = time.delta_secs().min(0.1); for l in &mut heard.lines { l.1 -= dt } heard.lines.retain(|l| l.1 > 0.0) }
    for s in said.read() { heard.count += 1; heard.lines.push((Line { voice: s.voice, station: s.station.clone(), text: s.text.clone() }, stay(&s.text))); if heard.lines.len() > 3 { heard.lines.remove(0); } }
}
/// The last lines that have room on the page, the oldest first.
fn recent<'a>(all: impl DoubleEndedIterator<Item = &'a Line>) -> Vec<&'a Line> { let mut room = 560i32; let mut v = vec![]; for l in all.rev().take(5) { room -= l.text.len() as i32 + 45; if room < 0 && !v.is_empty() { break } v.push(l) } v.reverse(); v }

/// Dark glass, so that the picture stays in charge; a light pink for whoever speaks, and the player's own words on a stronger ground.
const GLASS: Color = Color::srgba(0.024, 0.055, 0.082, 0.80); const VOICE: Color = Color::srgb(1.0, 0.60, 0.80); const DIM: Color = Color::srgb(0.66, 0.74, 0.79); const HAIR: Color = Color::srgba(1.0, 1.0, 1.0, 0.14);
/// One line of what was said. The player's own words stand to the right.
fn bubble(p: &mut ChildSpawnerCommands, f: &Fonts, l: &Line, inside: bool) {
    let own = l.voice == Voice::Pilot; let ground = if own { Color::srgba(0.60, 0.05, 0.38, if inside { 0.62 } else { 0.70 }) } else if inside { Color::srgba(1.0, 1.0, 1.0, 0.075) } else { GLASS };
    p.spawn((Node { padding: UiRect::axes(px(12), px(7)), max_width: percent(92), align_self: if own { AlignSelf::FlexEnd } else { AlignSelf::FlexStart }, flex_shrink: 0.0, border_radius: if own { BorderRadius::new(px(10), px(3), px(10), px(10)) } else { BorderRadius::new(px(3), px(10), px(10), px(10)) }, ..column(1.0) }, BackgroundColor(ground))).with_children(|p| { p.spawn(f.bold(if own { "You".to_string() } else { l.station.clone() }, 12.0, if own { WHITE.with_alpha(0.80) } else { VOICE })); p.spawn(f.text(l.text.clone(), 15.0, WHITE)); });
}
/// What was agreed with the controllers, as a pilot would have it on the knee.
fn note(p: &mut ChildSpawnerCommands, f: &Fonts, s: &str) { p.spawn((Node { padding: UiRect::axes(px(11), px(5)), align_self: AlignSelf::FlexStart, border_radius: BorderRadius::all(px(8)), flex_shrink: 0.0, ..default() }, BackgroundColor(Color::srgba(0.05, 0.30, 0.20, 0.80)))).with_child(f.bold(s.to_string(), 13.0, Color::srgb(0.62, 0.98, 0.78))); }
/// "Lyon Ground 121.830" as a name and a frequency.
fn tuned(station: &str) -> (&str, &str) { match station.rsplit_once(' ') { Some((name, mhz)) if mhz.contains('.') && mhz.bytes().all(|c| c.is_ascii_digit() || c == b'.') => (name, mhz), _ => (station, "") } }
fn cap(p: &mut ChildSpawnerCommands, f: &Fonts, label: String, on: bool) { p.spawn((Node { min_width: px(24), height: px(24), padding: UiRect::horizontal(px(7)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(px(6)), flex_shrink: 0.0, ..default() }, BackgroundColor(if on { MAGENTA } else { Color::srgba(1.0, 1.0, 1.0, 0.16) }))).with_child((f.bold(label, 13.0, WHITE), TextLayout::no_wrap())); }

/// What the page shows now, to know when to draw it again.
#[derive(PartialEq, Clone, Default)] pub struct Drawn { open: bool, side: Side, count: u64, lines: usize, station: String, choices: Vec<common::radio::Choice>, keys: Option<(Option<String>, Option<String>)>, typed: (bool, String), note: String, own: bool }
#[allow(clippy::too_many_arguments)]
pub fn page(mut commands: Commands, (radio, typing, cleared, computer): (Res<Radio>, Res<Typing>, Res<common::radio::Cleared>, Res<common::Computer>), heard: Res<Heard>, desk: Res<Desk>, stage: Res<State<Stage>>, bare: Option<Res<Bare>>, f: Res<Fonts>, b: Res<Bindings>, old: Query<Entity, With<RadioPage>>, mut was: Local<Option<Drawn>>) {
    let on = *stage.get() == Stage::Flying && bare.is_none() && shown(&desk) && (radio.open || !heard.lines.is_empty() || !radio.station.is_empty());
    if !on { if was.is_some() || !old.is_empty() { for e in &old { commands.entity(e).despawn() } *was = None } return }
    let now = Drawn { open: radio.open, side: radio.side, count: heard.count, lines: if radio.open { radio.said.len() } else { heard.lines.len() }, station: radio.station.clone(), choices: if radio.open { radio.choices().to_vec() } else { vec![] }, keys: Some((key(&b, "Radio"), key(&b, "RadioSide"))), typed: (typing.on, typing.text.clone()), note: cleared.note.clone(), own: computer.have };
    if was.as_ref() == Some(&now) { return } for e in &old { commands.entity(e).despawn() } *was = Some(now);
    let corner = Node { position_type: PositionType::Absolute, left: px(24), top: px(24), width: px(430), ..column(7.0) }; let (name, mhz) = tuned(&radio.station); let press = key(&b, "Radio").unwrap_or_default();
    if !radio.open {
        // No page, only what was said lately, and how to answer.
        commands.spawn((RadioPage, corner, GlobalZIndex(6))).with_children(|p| {
            for (l, _) in &heard.lines { bubble(p, &f, l, false) }
            if !radio.station.is_empty() { p.spawn((Node { padding: UiRect::new(px(6), px(13), px(6), px(6)), align_self: AlignSelf::FlexStart, border_radius: BorderRadius::all(px(9)), ..row(9.0) }, BackgroundColor(GLASS))).with_children(|p| { cap(p, &f, press.clone(), true); p.spawn(f.text(format!("Talk to {name}"), 14.0, WHITE)); if !mhz.is_empty() { p.spawn(f.text(mhz.to_string(), 14.0, DIM)); } }); }
            if !cleared.note.is_empty() { note(p, &f, &cleared.note) }
        });
        return
    }
    commands.spawn((RadioPage, Solid, Node { padding: UiRect::all(px(14)), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(12)), ..corner }, BorderColor::all(HAIR), BackgroundColor(GLASS.with_alpha(0.86)), GlobalZIndex(6))).with_children(|p| {
        let crew = radio.side == Side::Crew; let title = if crew { "Ground crew" } else if name.is_empty() { "Nobody controls here" } else { name };
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|p| { p.spawn(f.sign(title, 25.0, WHITE)); if !crew && !mhz.is_empty() { p.spawn((Node { padding: UiRect::axes(px(9), px(4)), border_radius: BorderRadius::all(px(7)), flex_shrink: 0.0, ..default() }, BackgroundColor(Color::srgba(0.25, 0.95, 0.62, 0.15)))).with_child((f.bold(mhz.to_string(), 15.0, Color::srgb(0.52, 0.98, 0.74)), TextLayout::no_wrap())); } });
        // Two halves of one switch.
        p.spawn((Node { padding: UiRect::all(px(3)), column_gap: px(3), border_radius: BorderRadius::all(px(9)), ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.08)))).with_children(|p| for (side, name) in [(Side::Tower, "Controllers"), (Side::Crew, "Ground crew")] { let on = radio.side == side;
            p.spawn((Press { act: Act::Side(side), look: Look::Half(on) }, Node { flex_grow: 1.0, flex_basis: px(0), padding: UiRect::vertical(px(6)), justify_content: JustifyContent::Center, border_radius: BorderRadius::all(px(7)), ..default() })).with_child(f.text(name, 14.0, if on { WHITE } else { DIM })); });
        let mine = |l: &&Line| match radio.side { Side::Crew => l.voice == Voice::Crew, Side::Tower => l.voice != Voice::Crew }; for l in recent(radio.said.iter().filter(mine)) { bubble(p, &f, l, true) }
        p.spawn((Node { height: px(1), margin: UiRect::vertical(px(3)), flex_shrink: 0.0, ..default() }, BackgroundColor(HAIR)));
        p.spawn(f.text(if radio.choices().is_empty() { if crew { "Nothing to do for them just now" } else { "Listening" } } else if crew { "Ask them to" } else { "Say" }, 12.5, DIM));
        p.spawn(column(2.0)).with_children(|p| for (i, c) in radio.choices().iter().enumerate().take(9) {
            p.spawn((Press { act: Act::Ask(c.id), look: Look::Glass }, Node { column_gap: px(11), padding: UiRect::axes(px(7), px(6)), margin: UiRect::horizontal(px(-7)), align_items: AlignItems::Center, border_radius: BorderRadius::all(px(8)), ..default() })).with_children(|p| { cap(p, &f, format!("{}", i + 1), false); p.spawn((f.text(c.words.clone(), 15.0, WHITE), Node { flex_shrink: 1.0, ..default() })); });
        });
        if !crew && !radio.station.is_empty() { field(p, &f, &typing, "Or type it: press Enter, write, Enter again"); }
        if !cleared.note.is_empty() { note(p, &f, &cleared.note) } if !crew && computer.have { p.spawn(f.text(format!("{} opens the flight computer", key(&b, "Computer").unwrap_or_default()), 12.0, DIM.with_alpha(0.8))); }
        p.spawn(f.text(format!("{press} closes, {} switches to the {}", key(&b, "RadioSide").unwrap_or_default(), if crew { "controllers" } else { "ground crew" }), 12.0, DIM.with_alpha(0.8)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_station_has_a_name_and_a_frequency() { assert_eq!(tuned("Lyon Ground 121.830"), ("Lyon Ground", "121.830")); assert_eq!(tuned("Annecy"), ("Annecy", "")); assert_eq!(tuned(""), ("", "")) }
    #[test] fn old_lines_make_room_for_a_long_one() {
        let line = |n: usize| Line { voice: Voice::Tower, station: "Lyon Tower".into(), text: "x".repeat(n) }; let v: Vec<Line> = [40, 40, 40, 400].map(line).into(); assert_eq!(recent(v.iter()).len(), 2); let v: Vec<Line> = vec![line(900)]; assert_eq!(recent(v.iter()).len(), 1, "the last line is always there");
        assert!(stay("wind calm") >= 4.0 && stay(&"word ".repeat(40)) > 15.0);
    }
}
