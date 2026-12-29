//! The look: chart paper and ink, one accent, two typefaces. Sizes are for a picture 900 units high; [`fit`] scales them to the window.
use crate::act::Act;
use bevy::{prelude::*, text::LineHeight};
use common::MainCamera;

pub const PAPER: Color = Color::srgb(0.945, 0.957, 0.957);
/// Paper under the mouse, and paper that is sunk in: slider tracks, unselected choices.
pub const SHADE: Color = Color::srgb(0.878, 0.902, 0.906);
pub const RULE: Color = Color::srgb(0.745, 0.788, 0.800);
pub const INK: Color = Color::srgb(0.086, 0.133, 0.169);
pub const FAINT: Color = Color::srgb(0.302, 0.373, 0.412);
/// The magenta that aeronautical charts print airfields and airspace in. Only for what is chosen, and for flying.
pub const MAGENTA: Color = Color::srgb(0.722, 0.063, 0.451);
pub const MAGENTA_DARK: Color = Color::srgb(0.573, 0.035, 0.349);
pub const WHITE: Color = Color::WHITE;

/// Width of the first leaf of the chart, and of the one that unfolds from it.
pub const LEAF: f32 = 400.0;
pub const FOLD: f32 = 640.0;
/// Distance of everything from the edge of a leaf.
pub const MARGIN: f32 = 32.0;

/// `sign` is Tanklager, drawn after a hand-painted sign in the Valais; `text` is B612, made for Airbus cockpit displays in Toulouse.
#[derive(Resource, Clone)]
pub struct Fonts { sign: Handle<Font>, text: Handle<Font>, bold: Handle<Font> }
impl FromWorld for Fonts {
    fn from_world(world: &mut World) -> Self { let a = world.resource::<AssetServer>(); Self { sign: a.load("ui/Tanklager-Original.ttf"), text: a.load("ui/B612-Regular.ttf"), bold: a.load("ui/B612-Bold.ttf") } }
}
impl Fonts {
    fn set(&self, font: &Handle<Font>, s: impl Into<String>, size: f32, colour: Color, line: f32) -> (Text, TextFont, TextColor, LineHeight) {
        (Text::new(s), TextFont { font: font.clone().into(), font_size: FontSize::Px(size), ..default() }, TextColor(colour), LineHeight::RelativeToFont(line))
    }
    /// Names and things to press.
    pub fn sign(&self, s: impl Into<String>, size: f32, colour: Color) -> (Text, TextFont, TextColor, LineHeight) { self.set(&self.sign, s, size, colour, 1.08) }
    pub fn text(&self, s: impl Into<String>, size: f32, colour: Color) -> (Text, TextFont, TextColor, LineHeight) { self.set(&self.text, s, size, colour, 1.45) }
    pub fn bold(&self, s: impl Into<String>, size: f32, colour: Color) -> (Text, TextFont, TextColor, LineHeight) { self.set(&self.bold, s, size, colour, 1.45) }
}

/// Something to press. What it does is also what it is known by when a page is drawn again, so focus stays where it was.
#[derive(Component, Clone)] #[require(Node, BackgroundColor, Outline)] pub struct Press { pub act: Act, pub look: Look }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look { /// A line of the page that opens something.
    Row, /// The one big button.
    Fly, /// Quiet text.
    Link, /// One of several; true for the one that holds.
    Choice(bool), /// A symbol on the map; true for the chosen airfield.
    Symbol(bool), /// A place on an airfield seen from above; true for the one chosen.
    Pin(bool), /// A line on dark glass.
    Glass, /// Half of a switch on dark glass; true for the one that holds.
    Half(bool), /// A key of the flight computer.
    Key }
/// Keeps the mouse for itself, so that nothing behind it is clicked.
#[derive(Component)] pub struct Solid;
/// A part of a page that the wheel moves.
#[derive(Component)] pub struct Scrolls;

pub fn column(gap: f32) -> Node { Node { flex_direction: FlexDirection::Column, row_gap: px(gap), ..default() } }
pub fn row(gap: f32) -> Node { Node { column_gap: px(gap), align_items: AlignItems::Center, ..default() } }
pub fn rule() -> impl Bundle { (Node { height: px(1), width: percent(100), flex_shrink: 0.0, ..default() }, BackgroundColor(RULE)) }

/// A choice among several, as a small plate.
pub fn choice(p: &mut ChildSpawnerCommands, f: &Fonts, label: &str, on: bool, act: Act) {
    p.spawn((Press { act, look: Look::Choice(on) }, Node { padding: UiRect::axes(px(13), px(7)), border: UiRect::all(px(1)), flex_shrink: 0.0, ..default() }, BorderColor::all(if on { MAGENTA } else { RULE })))
        .with_child(f.text(label, 15.0, if on { WHITE } else { INK }));
}
pub fn link(p: &mut ChildSpawnerCommands, f: &Fonts, label: &str, act: Act) {
    p.spawn((Press { act, look: Look::Link }, Node { padding: UiRect::axes(px(8), px(5)), margin: UiRect::left(px(-8)), ..default() })).with_child(f.text(label, 15.0, INK));
}
/// A line with what a setting is on the left and its choices on the right.
pub fn setting(p: &mut ChildSpawnerCommands, f: &Fonts, label: &str, content: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn(Node { min_height: px(44), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(20), flex_shrink: 0.0, ..default() }).with_children(|p| {
        p.spawn((f.text(label, 15.0, INK), Node { flex_shrink: 1.0, ..default() }));
        p.spawn(Node { column_gap: px(6), align_items: AlignItems::Center, flex_shrink: 0.0, ..default() }).with_children(content);
    });
}

/// Colours of everything that can be pressed, from where the mouse and the keyboard are.
pub fn paint(at: Res<crate::input::Pointer>, mut all: Query<(Entity, &Press, &mut BackgroundColor, &mut Outline)>) {
    for (e, press, mut ground, mut ring) in &mut all {
        let (over, down) = (at.over == Some(e), at.held == Some(e));
        let c = match press.look {
            Look::Row => if down { RULE } else if over { SHADE } else { Color::NONE },
            Look::Glass => if down { MAGENTA.with_alpha(0.75) } else if over { WHITE.with_alpha(0.13) } else { Color::NONE },
            Look::Half(on) => if on { MAGENTA } else if over { WHITE.with_alpha(0.12) } else { Color::NONE },
            Look::Link => if over { SHADE } else { Color::NONE },
            Look::Fly => if over { MAGENTA_DARK } else { MAGENTA },
            Look::Choice(true) => MAGENTA,
            Look::Choice(false) => if over { SHADE } else { Color::NONE },
            Look::Symbol(_) => Color::NONE,
            Look::Key => if down { MAGENTA } else if over { Color::srgb(0.24, 0.27, 0.30) } else { Color::srgb(0.10, 0.115, 0.13) },
            Look::Pin(true) => MAGENTA,
            Look::Pin(false) => if over { Color::srgb(0.98, 0.80, 0.91) } else { PAPER },
        };
        if ground.0 != c { ground.0 = c }
        let r = if at.focus == Some(e) && at.keyboard { Outline::new(px(2), px(3), if press.look == Look::Row { INK } else { MAGENTA }) } else { Outline::new(px(0), px(0), Color::NONE) };
        if *ring != r { *ring = r }
    }
}

/// Everything is drawn for 900 units of height, but never narrower than the leaves need.
pub fn fit(mut scale: ResMut<UiScale>, camera: Query<&Camera, With<MainCamera>>) {
    let Some(size) = camera.iter().find_map(|c| c.logical_viewport_size()) else { return };
    let s = (size.y / 900.0).min(size.x / 1240.0).clamp(0.4, 4.0);
    if (scale.0 - s).abs() > 1e-3 { scale.0 = s }
}

/// Without a window the engine would not know which camera to draw the interface on.
pub fn choose_camera(mut commands: Commands, new: Query<Entity, Added<MainCamera>>) { for e in &new { commands.entity(e).insert(bevy::ui::IsDefaultUiCamera); } }

/// 12,345
pub fn thousands(v: f64) -> String {
    let n = v.round() as i64; let s = n.abs().to_string(); let mut out = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { out.push(',') } out.push(c) }
    if n < 0 { format!("−{out}") } else { out }
}
pub fn height(m: f64, metric: bool) -> String { if metric { format!("{} m", thousands(m)) } else { format!("{} ft", thousands(m / 0.3048)) } }
pub fn distance(m: f64, metric: bool) -> String { let (v, u) = if metric { (m / 1000.0, "km") } else { (m / 1852.0, "nm") }; if v < 9.95 { format!("{v:.1} {u}") } else { format!("{v:.0} {u}") } }
pub fn speed(kt: f64, metric: bool) -> String { if metric { format!("{:.0} km/h", kt * 1.852) } else { format!("{kt:.0} kt") } }
