//! The airliner's flight computer on the page: its own screen, live, with the keys round it as they stand in the cockpit. While it is open, whatever is typed goes into it.
use crate::{act::{Act, Desk, Screen}, controls::Bindings, guide::key, style::*};
use bevy::{input::keyboard::KeyboardInput, prelude::*};
use common::{Bare, Computer, Stage};

#[derive(Component)] pub struct ComputerPage;
/// Something being written, to be said on the radio.
#[derive(Resource, Default)] pub struct Typing { pub on: bool, pub text: String }

/// What a key of the real keyboard is on the flight computer.
pub fn tap(code: KeyCode, text: Option<&str>) -> Option<String> {
    use KeyCode::*; let named = match code { Backspace | Delete => "CLR", ArrowUp => "up", ArrowDown => "down", ArrowLeft => "left", ArrowRight => "right", Space => "SP", NumpadDecimal => "DOT", _ => "" }; if !named.is_empty() { return Some(named.into()) }
    let c = text?.chars().next()?; Some(match c { '/' | '\\' => "SLASH".into(), '.' | ',' => "DOT".into(), '+' | '-' => "PLUSMINUS".into(), c if c.is_ascii_alphanumeric() => c.to_ascii_uppercase().to_string(), _ => return None })
}
/// Every key pressed in this frame, and what it would write.
pub fn strokes(from: &mut MessageReader<KeyboardInput>) -> Vec<(KeyCode, Option<String>)> { from.read().filter(|k| k.state.is_pressed()).map(|k| (k.key_code, k.text.as_ref().map(|t| t.to_string()))).collect() }

const BODY: Color = Color::srgb(0.27, 0.31, 0.35); const EDGE: Color = Color::srgb(0.17, 0.20, 0.23); const CAP: Color = Color::srgb(0.10, 0.115, 0.13); const PRINT: Color = Color::srgb(0.90, 0.93, 0.94);
/// Width of the screen on the page; it is 1024 by 864 dots.
const WIDE: f32 = 372.0; const HIGH: f32 = WIDE * 864.0 / 1024.0;
fn cap(p: &mut ChildSpawnerCommands, f: &Fonts, label: &str, tap: &str, w: f32, h: f32, size: f32) {
    p.spawn((Press { act: Act::Tap(tap.into()), look: Look::Key }, Node { width: px(w), height: px(h), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(px(1)).with_bottom(px(2)), border_radius: BorderRadius::all(px(4)), flex_shrink: 0.0, ..default() }, BorderColor::all(EDGE), BackgroundColor(CAP))).with_child((f.bold(label, size, PRINT), TextLayout::justify(Justify::Center)));
}

#[allow(clippy::too_many_arguments)]
pub fn page(mut commands: Commands, desk: Res<Desk>, stage: Res<State<Stage>>, mut c: ResMut<Computer>, bare: Option<Res<Bare>>, f: Res<Fonts>, b: Res<Bindings>, old: Query<Entity, With<ComputerPage>>, mut was: Local<Option<Option<AssetId<Image>>>>) {
    if *stage.get() != Stage::Flying && c.open { c.open = false }
    let on = c.open && c.have && *stage.get() == Stage::Flying && bare.is_none() && desk.screen == Screen::Flight; let now = c.glass.as_ref().map(|g| g.id());
    if !on { if was.is_some() || !old.is_empty() { for e in &old { commands.entity(e).despawn() } *was = None } return } if *was == Some(now) { return } for e in &old { commands.entity(e).despawn() } *was = Some(now);
    let press = key(&b, "Computer").unwrap_or_default();
    commands.spawn((ComputerPage, Solid, Node { position_type: PositionType::Absolute, right: px(24), bottom: px(24), padding: UiRect::all(px(14)), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(14)), align_items: AlignItems::Center, ..column(9.0) }, BorderColor::all(EDGE), BackgroundColor(BODY), GlobalZIndex(7))).with_children(|p| {
        p.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|p| { p.spawn(f.bold("Flight computer", 14.0, PRINT)); p.spawn((Press { act: Act::Computer, look: Look::Key }, Node { padding: UiRect::axes(px(9), px(2)), border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(CAP))).with_child(f.text("Close (Esc)", 12.0, PRINT)); });
        // The screen, with a key at each end of its six lines.
        p.spawn(Node { column_gap: px(8), ..default() }).with_children(|p| {
            let side = |p: &mut ChildSpawnerCommands, s: char| { p.spawn(Node { width: px(34), height: px(HIGH), ..default() }).with_children(|p| for i in 0..6 { let y = (165.0 + i as f32 * 118.5) / 864.0 * HIGH; p.spawn(Node { position_type: PositionType::Absolute, top: px(y - 11.0), ..default() }).with_children(|p| cap(p, &f, "–", &format!("{s}{}", i + 1), 34.0, 22.0, 14.0)); }); };
            side(p, 'L');
            let mut glass = p.spawn((Node { width: px(WIDE + 12.0), height: px(HIGH + 4.0), padding: UiRect::all(px(6)).with_top(px(2)).with_bottom(px(2)), border_radius: BorderRadius::all(px(5)), ..default() }, BackgroundColor(Color::BLACK)));
            if let Some(g) = &c.glass { glass.with_child((ImageNode::new(g.clone()), Node { width: px(WIDE), height: px(HIGH), ..default() })); }
            side(p, 'R');
        });
        for row in [[("DIR", "dirto"), ("PROG", "prog"), ("PERF", "perf"), ("INIT", "init"), ("DATA", "data"), ("MENU", "mcdu")], [("F-PLN", "f-pln"), ("RAD NAV", "radnav"), ("FUEL", "fuel-pred"), ("↑", "up"), ("↓", "down"), ("→", "right")]] { p.spawn(row_of(5.0)).with_children(|p| for (label, t) in row { cap(p, &f, label, t, 76.0, 27.0, 12.0) }); }
        p.spawn(Node { column_gap: px(16), ..default() }).with_children(|p| {
            p.spawn(column(4.0)).with_children(|p| for row in [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"], [".", "0", "+/−"]] { p.spawn(row_of(4.0)).with_children(|p| for k in row { cap(p, &f, k, match k { "." => "DOT", "+/−" => "PLUSMINUS", k => k }, 38.0, 25.0, 13.0) }); });
            p.spawn(column(4.0)).with_children(|p| for row in ["ABCDEFGH", "IJKLMNOP", "QRSTUVWX", "YZ/ <"] { p.spawn(row_of(4.0)).with_children(|p| for k in row.chars() { match k { '/' => cap(p, &f, "/", "SLASH", 38.0, 25.0, 13.0), ' ' => cap(p, &f, "Space", "SP", 74.0, 25.0, 12.0), '<' => cap(p, &f, "CLR", "CLR", 74.0, 25.0, 12.0), k => { let k = k.to_string(); cap(p, &f, &k, &k, 35.0, 25.0, 13.0) } } }); });
        });
        p.spawn(f.text(format!("Type on your keyboard, Backspace is CLR. INIT: FROM/TO such as LFLL/LSGG, then the key beside it. {press} opens this again."), 12.0, PRINT.with_alpha(0.75))).insert(Node { max_width: px(470), ..default() });
    });
}
fn row_of(gap: f32) -> Node { Node { column_gap: px(gap), ..default() } }

/// The line one writes on, dark or on paper. `hint` stands there while it is empty.
pub fn field(p: &mut ChildSpawnerCommands, f: &Fonts, t: &Typing, hint: &str) {
    let (text, colour) = if t.on { (format!("{}|", t.text), WHITE) } else { (hint.to_string(), WHITE.with_alpha(0.72)) };
    // The look of a button changes its own ground, so the dark one lies under it.
    p.spawn((Node { border_radius: BorderRadius::all(px(8)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.03, 0.06, 0.86)))).with_children(|p| { p.spawn((Press { act: Act::Type, look: Look::Glass }, Node { flex_grow: 1.0, padding: UiRect::axes(px(11), px(7)), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(8)), ..default() }, BorderColor::all(if t.on { MAGENTA } else { WHITE.with_alpha(0.22) })))
        .with_child((f.text(text, 15.0, colour), Node { flex_shrink: 1.0, ..default() })); });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_keyboard_writes_what_the_computer_has_keys_for() { let t = |c, s: &str| tap(c, Some(s)); assert_eq!(t(KeyCode::KeyA, "a").as_deref(), Some("A")); assert_eq!(t(KeyCode::Slash, "/").as_deref(), Some("SLASH")); assert_eq!(t(KeyCode::Digit7, "/").as_deref(), Some("SLASH"), "on another keyboard"); assert_eq!(t(KeyCode::Backspace, "\u{8}").as_deref(), Some("CLR")); assert_eq!(t(KeyCode::Enter, "\r"), None); assert_eq!(tap(KeyCode::ShiftLeft, None), None) }
}
