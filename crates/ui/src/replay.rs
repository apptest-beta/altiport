//! The bar under a flight that is watched again: where in it one is, how fast it runs, from where it is seen, and videos of it.
use crate::{act::{Act, Desk, Screen}, input::slider, style::*, values::{Dial, Live}};
use bevy::prelude::*;
use common::{Bare, Replay};

#[derive(Component)] pub struct Bar;
/// The cameras worth a button, by their place in the list of views.
const VIEWS: [(&str, usize); 9] = [("Chase", 1), ("Orbit", 7), ("Fly-by", 8), ("Tower", 9), ("Free", 10), ("Cockpit", 0), ("Engine", 2), ("Wing", 4), ("Gear", 6)];
const SPEEDS: [(&str, f64); 5] = [("Slowest", 0.1), ("Slow", 0.25), ("Half", 0.5), ("Normal", 1.0), ("Fast", 3.0)];
/// What decides how the bar looks.
#[derive(PartialEq, Clone, Copy)] pub struct Drawn { playing: bool, rate: f64, view: usize }
pub fn page(mut commands: Commands, desk: Res<Desk>, r: Res<Replay>, bare: Option<Res<Bare>>, f: Res<Fonts>, old: Query<Entity, With<Bar>>, mut was: Local<Option<Drawn>>) {
    if desk.screen != Screen::Replay || bare.is_some() { if was.is_some() || !old.is_empty() { for e in &old { commands.entity(e).despawn() } *was = None } return }
    let now = Drawn { playing: r.playing, rate: r.rate, view: r.view }; if *was == Some(now) { return } for e in &old { commands.entity(e).despawn() } *was = Some(now);
    commands.spawn((Bar, Node { position_type: PositionType::Absolute, width: percent(100), bottom: px(26), justify_content: JustifyContent::Center, ..default() }, GlobalZIndex(6))).with_children(|p| {
        p.spawn((Solid, Node { width: px(1190), max_width: percent(96), padding: UiRect::axes(px(20), px(12)), ..column(8.0) }, BackgroundColor(PAPER.with_alpha(0.95)))).with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Center, ..row(14.0) }).with_children(|p| {
                choice(p, &f, if now.playing { "Stop" } else { "Play" }, true, Act::Play);
                p.spawn(Node { flex_grow: 1.0, ..default() }).with_children(|p| slider(p, Dial::Moment, percent(100), None));
                p.spawn(Node { width: px(150), justify_content: JustifyContent::FlexEnd, flex_shrink: 0.0, ..default() }).with_child((Live::Moment, f.text("", 15.0, INK), TextLayout::no_wrap()));
            });
            p.spawn(Node { align_items: AlignItems::Center, flex_wrap: FlexWrap::Wrap, row_gap: px(6), ..row(6.0) }).with_children(|p| {
                for (name, i) in VIEWS { choice(p, &f, name, now.view == i, Act::Look(i)) }
                p.spawn(Node { flex_grow: 1.0, ..default() });
                for (name, v) in SPEEDS { choice(p, &f, name, now.rate == v, Act::Rate(v)) }
            });
            p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, ..row(12.0) }).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Center, ..row(6.0) }).with_children(|p| { p.spawn((f.text("Save a video from here:", 15.0, INK), Node { margin: UiRect::right(px(6)), ..default() })); for (name, s) in [("10 seconds", 10.0), ("30 seconds", 30.0), ("To the end", 1e6)] { choice(p, &f, name, false, Act::Film(s)) } });
                link(p, &f, "Back to the flight", Act::EndReplay);
            });
        });
    });
}
