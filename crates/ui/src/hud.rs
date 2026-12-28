//! What lies over the picture in flight: figures, the name of the thing under the mouse, messages, and photographs.
use crate::{act::{Desk, Screen}, style::*};
use bevy::{prelude::*, render::view::screenshot::{Screenshot, save_to_disk}, window::PrimaryWindow};
use common::{Canvas, Flight, Hover, Mouse, Notice, Settings, sim};

#[derive(Component)] pub struct Readouts;
#[derive(Component, Clone, Copy)] pub enum Figure { Speed, Height, Ground, Climb, Heading }
#[derive(Component)] pub struct Label;
/// The cross that stands in for the pointer while the mouse steers: its place is how far the steering wheel is turned and pushed.
#[derive(Component)] pub struct Stick;
#[derive(Component)] pub struct StickDot;
/// From the middle to the stop, in hundredths of the picture's height, and the length of the cross's arms.
const STICK: f32 = 40.0; const ARM: f32 = 13.0;
/// The throttle: a bar and its figure.
#[derive(Component)] pub struct Lever;
#[derive(Component)] pub struct LeverBar;
#[derive(Component)] pub struct LeverText;
/// Where an airliner's levers have a notch, and one bar for each stop of the flaps lever.
#[derive(Component)] pub struct Tick;
#[derive(Component)] pub struct Pip(u8);
#[derive(Component)] pub struct FlapText;
/// Keeps the longest words' place free, so that the bar stands still while they change.
#[derive(Component)] pub struct Room;
const LEVER: f32 = 170.0;
#[derive(Component)] pub struct Messages;
/// Seconds a message still stays.
#[derive(Component)] pub struct Message(f32);
#[derive(Component)] pub struct Hint;
/// Where the label under the mouse goes in pictures, which have no mouse.
#[derive(Resource)] pub struct Finger(pub Vec2);

pub fn spawn(mut commands: Commands, f: Res<Fonts>) {
    let shade = TextShadow { offset: Vec2::new(1.0, 1.5), color: Color::srgba(0.0, 0.03, 0.06, 0.75) };
    commands.spawn((Readouts, Node { position_type: PositionType::Absolute, left: px(28), bottom: px(24), column_gap: px(30), display: Display::None, ..default() }, GlobalZIndex(5))).with_children(|p| {
        for (what, label) in [(Figure::Speed, "Airspeed"), (Figure::Height, "Height"), (Figure::Ground, "Above ground"), (Figure::Climb, "Climb"), (Figure::Heading, "Heading")] {
            p.spawn(Node { min_width: px(96), ..column(0.0) }).with_children(|p| { p.spawn((what, f.bold("", 22.0, WHITE), TextLayout::no_wrap(), shade)); p.spawn((f.text(label, 14.0, WHITE), shade)); });
        }
    });
    commands.spawn((Stick, Node { position_type: PositionType::Absolute, left: percent(50), top: percent(50), width: px(0), height: px(0), display: Display::None, ..default() }, GlobalZIndex(5))).with_children(|p| {
        // A small ring marks the middle.
        p.spawn((Node { position_type: PositionType::Absolute, left: px(-5), top: px(-5), width: px(10), height: px(10), border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(5)), ..default() }, BorderColor::all(WHITE.with_alpha(0.55))));
        p.spawn((StickDot, Node { position_type: PositionType::Absolute, width: px(0), height: px(0), ..default() })).with_children(|p| for (thick, color) in [(4.5, Color::srgba(0.0, 0.03, 0.06, 0.55)), (2.0, WHITE)] {
            let long = ARM * 2.0 + if thick > 3.0 { 2.5 } else { 0.0 };
            for (w, h) in [(long, thick), (thick, long)] { p.spawn((Node { position_type: PositionType::Absolute, left: px(-w * 0.5), top: px(-h * 0.5), width: px(w), height: px(h), ..default() }, BackgroundColor(color))); }
        });
    });
    commands.spawn((Lever, Node { position_type: PositionType::Absolute, width: percent(100), bottom: px(20), padding: UiRect::right(px(28)), justify_content: JustifyContent::FlexEnd, display: Display::None, ..default() }, GlobalZIndex(5))).with_children(|p| {
        p.spawn((Node { padding: UiRect::axes(px(12), px(6)), column_gap: px(10), align_items: AlignItems::Center, border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.03, 0.06, 0.45)))).with_children(|p| {
            p.spawn((f.text("Throttle", 14.0, WHITE), TextLayout::no_wrap()));
            p.spawn((Node { width: px(LEVER), height: px(8), border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(WHITE.with_alpha(0.25)))).with_child((LeverBar, Node { height: percent(100), width: px(0), border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(WHITE)))
                .with_children(|p| for at in [0.625, 0.805] { p.spawn((Tick, Node { position_type: PositionType::Absolute, left: px(LEVER * at - 1.0), top: px(-4), width: px(2), height: px(16), display: Display::None, ..default() }, BackgroundColor(WHITE.with_alpha(0.8)))); });
            p.spawn((Room, Node { min_width: px(60), ..default() })).with_child((LeverText, f.bold("0 %", 18.0, WHITE), TextLayout::no_wrap()));
            p.spawn((Node { margin: UiRect::left(px(14)), ..default() }, f.text("Flaps", 14.0, WHITE), TextLayout::no_wrap()));
            p.spawn(Node { column_gap: px(3), ..default() }).with_children(|p| for i in 1..=6 { p.spawn((Pip(i), Node { width: px(16), height: px(8), border_radius: BorderRadius::all(px(2)), ..default() }, BackgroundColor(WHITE))); });
            p.spawn(Node { min_width: px(54), ..default() }).with_child((FlapText, f.bold("0", 18.0, WHITE), TextLayout::no_wrap()));
        });
    });
    commands.spawn((Label, Node { position_type: PositionType::Absolute, padding: UiRect::axes(px(9), px(3)), display: Display::None, ..default() }, BackgroundColor(PAPER), GlobalZIndex(8))).with_child((f.text("", 15.0, INK), TextLayout::no_wrap()));
    commands.spawn((Messages, Node { position_type: PositionType::Absolute, width: percent(100), top: px(26), align_items: AlignItems::Center, ..column(8.0) }, GlobalZIndex(12)));
    commands.spawn((Hint, Node { position_type: PositionType::Absolute, width: percent(100), bottom: px(36), justify_content: JustifyContent::Center, display: Display::None, ..default() }, GlobalZIndex(12))).with_child((Node { padding: UiRect::axes(px(16), px(7)), ..default() }, BackgroundColor(PAPER), children![f.text("F12 takes the photo, Esc brings everything back", 15.0, INK)]));
}

pub fn figures(bare: Option<Res<common::Bare>>, desk: Res<Desk>, settings: Res<Settings>, flight: Res<Flight>, eye: Option<Res<common::Eye>>, mut root: Query<&mut Node, With<Readouts>>, mut texts: Query<(&Figure, &mut Text)>) {
    // From outside there are no gauges to read.
    let on = (settings.readouts || eye.is_some_and(|e| !e.inside)) && matches!(desk.screen, Screen::Flight | Screen::Map) && bare.is_none();
    for mut n in &mut root { let d = if on { Display::Flex } else { Display::None }; if n.display != d { n.display = d } }
    if !on { return }
    let (f, metric) = (&flight, settings.metric);
    for (what, mut t) in &mut texts {
        let s = match what {
            Figure::Speed => speed(f.ias_kt.max(0.0), metric), Figure::Height => height((f.alt_ft * 0.3048 / 5.0).round() * 5.0, metric), Figure::Ground => height(f.agl_ft.max(0.0) * 0.3048, metric),
            Figure::Climb => { let up = |v: f64| if v >= 0.05 { "+" } else { "" }; if metric { let v = f.vs_fpm * 0.00508; format!("{}{v:.1} m/s", up(v)).replace('-', "−") } else { let v = (f.vs_fpm / 50.0).round() * 50.0; format!("{}{} ft/min", up(v), thousands(v)) } }
            Figure::Heading => format!("{:03.0}°", if f.heading_mag.round() < 1.0 { 360.0 } else { f.heading_mag.round() }),
        };
        if t.0 != s { t.0 = s }
    }
}
pub fn stick(mouse: Res<Mouse>, desk: Res<Desk>, mut root: Query<&mut Node, (With<Stick>, Without<StickDot>)>, mut dot: Query<&mut Node, With<StickDot>>) {
    let d = if mouse.flies && desk.screen == Screen::Flight { Display::Flex } else { Display::None }; for mut n in &mut root { if n.display != d { n.display = d } }
    if d == Display::None { return }
    for mut n in &mut dot { let (l, t) = (vh(STICK * mouse.at.x), vh(STICK * mouse.at.y)); if n.left != l || n.top != t { n.left = l; n.top = t } }
}
/// How far the throttle is pushed and the flaps are out, in every view. Reverse thrust counts below nothing, in the accent colour. A notch, or a stop of the flaps, lights up when it is reached.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn lever(bare: Option<Res<common::Bare>>, desk: Res<Desk>, flight: Res<Flight>, time: Res<Time<Real>>, mut lit: Local<(&'static str, f32, u8, f32)>, mut root: Query<&mut Node, (With<Lever>, Without<LeverBar>)>, mut bar: Query<(&mut Node, &mut BackgroundColor), (With<LeverBar>, Without<Pip>)>,
    mut ticks: Query<&mut Node, (With<Tick>, Without<Lever>, Without<LeverBar>)>, mut room: Query<&mut Node, (With<Room>, Without<Lever>, Without<LeverBar>, Without<Tick>, Without<Pip>)>, mut pips: Query<(&Pip, &mut Node, &mut BackgroundColor), (Without<Lever>, Without<LeverBar>, Without<Tick>)>, mut words: Query<(&mut Text, &mut TextColor, Has<LeverText>), Or<(With<LeverText>, With<FlapText>)>>) {
    let d = if desk.screen == Screen::Flight && bare.is_none() { Display::Flex } else { Display::None }; for mut n in &mut root { if n.display != d { n.display = d } }
    if d == Display::None { return }
    let fade = time.delta_secs() * 2.5; lit.1 = (lit.1 - fade).max(0.0); lit.3 = (lit.3 - fade).max(0.0);
    if lit.0 != flight.notch { if !matches!(flight.notch, "" | "MAN") { lit.1 = 1.0 } lit.0 = flight.notch } if lit.2 != flight.flap_stop { lit.2 = flight.flap_stop; lit.3 = 1.0 }
    let glow = |by: f32| Color::from(WHITE.mix(&MAGENTA, by * 0.8));
    let v = (flight.throttle as f32).clamp(-1.0, 1.0); let (w, c) = (px((LEVER * v.abs()).round()), if v < 0.0 || flight.notch == "REV" { MAGENTA } else { glow(lit.1) });
    for (mut n, mut b) in &mut bar { if n.width != w { n.width = w } if b.0 != c { b.0 = c } }
    let jet = if flight.notch.is_empty() { Display::None } else { Display::Flex }; for mut n in &mut ticks { if n.display != jet { n.display = jet } }
    let wide = px(if flight.notch.is_empty() { 60.0 } else { 232.0 }); for mut n in &mut room { if n.min_width != wide { n.min_width = wide } }
    for (p, mut n, mut b) in &mut pips { let d = if p.0 <= flight.flap_last { Display::Flex } else { Display::None }; if n.display != d { n.display = d } let c = if p.0 <= flight.flap_stop { glow(if p.0 == flight.flap_stop { lit.3 } else { 0.0 }) } else { WHITE.with_alpha(0.25) }; if b.0 != c { b.0 = c } }
    let thrust = format!("{}{}", flight.thrust_word(), if flight.autothrust { "  A/THR" } else { "" });
    for (mut t, mut c, which) in &mut words { let (s, g) = if which { (thrust.clone(), glow(lit.1)) } else { (flight.flap_word(), glow(lit.3)) }; if t.0 != s { t.0 = s } if c.0 != g { c.0 = g } }
}
/// The name of the switch or instrument under the mouse, beside it and never off the picture.
#[allow(clippy::type_complexity)]
pub fn label(desk: Res<Desk>, hover: Res<Hover>, mouse: Res<Mouse>, finger: Option<Res<Finger>>, scale: Res<UiScale>, window: Query<&Window, With<PrimaryWindow>>, camera: Query<&Camera, With<common::MainCamera>>, mut tag: Query<(&mut Node, &ComputedNode, &Children), With<Label>>, mut texts: Query<&mut Text>) {
    let at = finger.map(|f| f.0).or_else(|| window.iter().next().and_then(|w| w.cursor_position()));
    let show = hover.0.as_ref().filter(|s| !s.is_empty() && desk.screen == Screen::Flight && !mouse.on_ui && !mouse.looking).zip(at);
    for (mut n, computed, children) in &mut tag {
        let Some((words, at)) = show else { if n.display != Display::None { n.display = Display::None } continue };
        if let Some(mut t) = children.first().and_then(|&c| texts.get_mut(c).ok()) && t.0 != *words { t.0 = words.clone() }
        let room = camera.iter().find_map(|c| c.logical_viewport_size()).unwrap_or(Vec2::new(1600.0, 900.0)) / scale.0; let size = computed.size * computed.inverse_scale_factor;
        let mut p = at / scale.0 + Vec2::new(18.0, 16.0);
        if p.x + size.x > room.x - 8.0 { p.x = at.x / scale.0 - size.x - 12.0 } if p.y + size.y > room.y - 8.0 { p.y = at.y / scale.0 - size.y - 10.0 }
        let (l, t) = (px(p.x.max(8.0).round()), px(p.y.max(8.0).round()));
        if n.left != l || n.top != t || n.display != Display::Flex { n.left = l; n.top = t; n.display = Display::Flex }
    }
}
pub fn messages(mut commands: Commands, mut new: MessageReader<Notice>, desk: Res<Desk>, f: Res<Fonts>, time: Res<Time<Real>>, mut root: Query<(Entity, &mut Node, Option<&Children>), With<Messages>>, mut old: Query<(Entity, &mut Message, &Children)>, texts: Query<&Text>) {
    let Some((root, mut node, children)) = root.iter_mut().next() else { return };
    let d = if desk.screen == Screen::Photo { Display::None } else { Display::Flex }; if node.display != d { node.display = d }
    let dt = time.delta_secs().min(0.1);
    for (e, mut m, _) in &mut old { m.0 -= dt; if m.0 <= 0.0 { commands.entity(e).try_despawn() } }
    let mut count = children.map_or(0, |c| c.len());
    for Notice(s) in new.read() {
        // Said again, it only stays longer.
        if let Some((_, mut m, _)) = old.iter_mut().find(|(_, _, c)| c.first().and_then(|&c| texts.get(c).ok()).is_some_and(|t| t.0 == *s)) { m.0 = stay(s); continue }
        if count >= 3 && let Some(&first) = children.and_then(|c| c.first()) { commands.entity(first).try_despawn(); }
        count += 1;
        let tag = commands.spawn((Message(stay(s)), Node { max_width: px(620), padding: UiRect::axes(px(16), px(7)), ..default() }, BackgroundColor(PAPER))).with_child(f.text(s.clone(), 16.0, INK)).id();
        commands.entity(root).add_child(tag);
    }
}
/// Long enough to read.
fn stay(s: &str) -> f32 { (2.5 + s.len() as f32 * 0.05).clamp(3.5, 10.0) }

/// Says for a moment how to leave the empty picture.
pub fn hint(desk: Res<Desk>, time: Res<Time<Real>>, mut left: Local<f32>, mut was: Local<bool>, mut hints: Query<&mut Node, With<Hint>>) {
    let photo = desk.screen == Screen::Photo; if photo && !*was { *left = 2.5 }
    *was = photo; if *left > 0.0 { *left -= time.delta_secs() }
    let d = if photo && *left > 0.0 { Display::Flex } else { Display::None }; for mut n in &mut hints { if n.display != d { n.display = d } }
}
/// Saves what is on screen under the next free name in `photos`.
pub fn photograph(commands: &mut Commands) {
    let dir = sim::root().join("photos"); if let Err(e) = std::fs::create_dir_all(&dir) { warn!("no photo: {e}"); return }
    let Some(path) = (1..10_000).map(|i| dir.join(format!("altiport-{i:04}.png"))).find(|p| !p.exists()) else { return };
    commands.queue(move |world: &mut World| { let shot = world.get_resource::<Canvas>().map_or_else(Screenshot::primary_window, |c| Screenshot::image(c.0.clone())); world.spawn(shot).observe(save_to_disk(path)); });
}
