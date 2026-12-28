//! An airfield from above, as it really lies there: every stand and runway end can be clicked to start from it.
use crate::{act::{Act, Desk, Screen, airfield, usable}, signs::seen, style::*, values::Live};
use bevy::{math::DVec3, prelude::*};
use common::{Above, Eye, Land, MainCamera, Overlook, Settings, Setup, Start, geo, world::{self, Airport}};

/// The open country behind the pins, which the mouse drags about.
#[derive(Component)] pub struct Country;
#[derive(Component, Clone, Copy, PartialEq, Debug)] pub enum Spot { Stand(usize), /// An end of a runway: which runway, which end.
    End(usize, usize) }

/// The view of a whole airfield: its longest runway lies across the picture.
pub fn whole(a: &Airport) -> Above {
    let long = a.runways.iter().max_by(|x, y| x.length_m().total_cmp(&y.length_m()));
    // The stands are what one comes to choose from; a grass strip without any is seen from end to end.
    let mut around: Vec<(f64, f64)> = a.places().iter().map(|s| (s.lat, s.lon)).collect(); if around.len() < 4 { around.extend(a.runways.iter().flat_map(|r| r.ends.iter().map(|e| (e.0, e.1)))) } if around.is_empty() { around.push((a.lat, a.lon)) }
    let span = |f: fn(&(f64, f64)) -> f64| { let (lo, hi) = around.iter().map(f).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v))); ((lo + hi) * 0.5, lo, hi) };
    let ((lat, s, n), (lon, w, e)) = (span(|p| p.0), span(|p| p.1)); let wide = geo::distance_bearing((s, w), (n, e)).0;
    // From the side on which the stands lie, so that the runway is behind them.
    let turn = long.map_or(0.0, |r| { let across = r.heading(0) + 90.0; let (_, to) = geo::distance_bearing((lat, lon), { let m = r.at(r.length_m() * 0.5, 0.0); (m.0, m.1) }); if (to - across).to_radians().cos() < 0.0 { across + 180.0 } else { across } });
    Above { lat, lon, away: (wide * 1.3).clamp(500.0, 6_500.0), turn: turn.rem_euclid(360.0), tilt: 52.0 }
}

/// Tells the camera what to show.
pub fn look(desk: Res<Desk>, mut over: ResMut<Overlook>) { let want = desk.above.filter(|_| desk.screen == Screen::Field); if over.0 != want { over.0 = want } }

/// The leaf at the left: what field it is, and what was chosen on it.
pub fn leaf(p: &mut ChildSpawnerCommands, f: &Fonts, desk: &Desk, setup: &Setup, settings: &Settings) {
    let Some((_, a)) = airfield(&desk.airfield) else { return };
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(22), px(0)), ..column(10.0) }).with_children(|p| {
        link(p, f, "Back to the map", Act::Leave);
        p.spawn(f.sign(a.name.clone(), 40.0, INK)); p.spawn(f.text(format!("{}, {} above the sea, {:.3} MHz", a.icao, height(a.elevation_m, settings.metric), a.frequency), 14.0, FAINT));
        p.spawn(rule());
        p.spawn(f.text(if a.places().is_empty() { "Click a runway to start on it." } else if a.places().len() > a.stands.len() { "Click a gate or stand to start parked there, or a runway to start on it." } else { "Click a stand to start parked there, or a runway to start on it." }, 15.0, INK));
        p.spawn(f.text("Drag to move, wheel to come closer, right button to turn.", 14.0, FAINT));
        p.spawn(rule());
        p.spawn(f.text("You start", 14.0, FAINT)); p.spawn((Live::Start, f.sign("", 24.0, MAGENTA_DARK)));
        let landings = usable(a, true); if !landings.is_empty() {
            p.spawn((f.text("Or in the air, about to land", 14.0, FAINT), Node { margin: UiRect::top(px(10)), ..default() }));
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6), row_gap: px(6), ..default() }).with_children(|p| for r in landings { let on = matches!(&setup.start, Start::Final { runway, .. } if *runway == r); choice(p, f, &r, on, Act::Final(r.clone())) });
        }
    });
}

/// The pins on the airfield, made once for each airfield and choice.
pub fn pins(p: &mut ChildSpawnerCommands, f: &Fonts, desk: &Desk, setup: &Setup) {
    let Some((_, a)) = airfield(&desk.airfield) else { return }; let hidden = Node { position_type: PositionType::Absolute, left: px(-500), ..default() };
    for i in 0..a.places().len() {
        let on = matches!(&setup.start, Start::Stand { stand, .. } if *stand == i); let node = Node { width: px(22), height: px(22), border: UiRect::all(px(if on { 3 } else { 2 })), border_radius: BorderRadius::MAX, justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..hidden.clone() };
        p.spawn((Spot::Stand(i), Press { act: Act::Stand(i), look: Look::Pin(on) }, node, BorderColor::all(if on { PAPER } else { MAGENTA }), ZIndex(if on { 2 } else { 0 }))).with_child((f.bold(format!("{}", i + 1), 11.0, if on { WHITE } else { INK }), TextLayout::no_wrap()));
    }
    let open = usable(a, false);
    for (k, r) in a.runways.iter().enumerate() { for (e, name) in [&r.names.0, &r.names.1].into_iter().enumerate() {
        if !open.contains(name) { continue } let on = matches!(&setup.start, Start::Runway { runway, .. } if runway == name);
        p.spawn((Spot::End(k, e), Press { act: Act::Runway(name.clone()), look: Look::Pin(on) }, Node { padding: UiRect::axes(px(9), px(3)), border: UiRect::all(px(2)), ..hidden.clone() }, BorderColor::all(if on { PAPER } else { INK }), ZIndex(3))).with_child((f.sign(name.clone(), 19.0, if on { WHITE } else { INK }), TextLayout::no_wrap()));
    } }
}
/// Keeps every pin over its place on the ground.
#[allow(clippy::type_complexity)]
pub fn follow(desk: Res<Desk>, eye: Res<Eye>, scale: Res<UiScale>, land: Option<Res<Land>>, time: Res<Time<Real>>, camera: Query<&Camera, With<MainCamera>>, mut known: Local<(String, f32, Vec<(Spot, DVec3)>)>, mut pins: Query<(&Spot, &ComputedNode, &mut Node, &mut Visibility, &Children)>, mut words: Query<&mut Visibility, Without<Spot>>) {
    if desk.screen != Screen::Field { return } let Some((_, a)) = airfield(&desk.airfield) else { return };
    // The ground arrives bit by bit, so its height is asked for again now and then.
    let k = &mut *known; k.1 -= time.delta_secs();
    if k.0 != a.icao || k.1 <= 0.0 {
        (k.0, k.1) = (a.icao.clone(), 1.0); let high = |lat, lon| land.as_ref().map(|l| l.ground(lat, lon).height).filter(|h| *h > -500.0).unwrap_or(a.elevation_m); let at = |lat, lon| geo::to_map(lat, lon, high(lat, lon) + 2.0);
        k.2 = a.places().iter().enumerate().map(|(i, s)| (Spot::Stand(i), at(s.lat, s.lon))).chain(a.runways.iter().enumerate().flat_map(|(n, r)| [(n, 0, &r.names.0), (n, 1, &r.names.1)]).filter_map(|(n, e, name)| world::runway_start(a, name).map(|s| (Spot::End(n, e), at(s.0, s.1))))).collect();
    }
    let room = camera.iter().find_map(|c| c.logical_viewport_size()).unwrap_or(Vec2::new(1600.0, 900.0)) / scale.0;
    // Pins grow as one comes closer, and carry their number once it can be read.
    let across = 2.0 * (Above::VIEW.to_radians() * 0.5).tan() * desk.above.map_or(2_000.0, |v| v.away) / room.y as f64; let big = (34.0 / across).clamp(11.0, 26.0) as f32;
    for (spot, size, mut n, mut show, children) in &mut pins {
        let p = k.2.iter().find(|x| x.0 == *spot).and_then(|x| seen(&eye, x.1)).map(|p| Vec2::new(room.x * 0.5 + p.x * room.y * 0.5, room.y * 0.5 - p.y * room.y * 0.5)).filter(|p| p.x > LEAF - 30.0 && p.x < room.x + 30.0 && p.y > -30.0 && p.y < room.y + 30.0);
        let Some(p) = p else { show.set_if_neq(Visibility::Hidden); continue }; show.set_if_neq(Visibility::Inherited);
        let half = if let Spot::Stand(_) = spot { let on = n.border.left == px(3); let b = if on { big.max(20.0) + 6.0 } else { big }; if n.width != px(b) { n.width = px(b); n.height = px(b) } for &c in children { if let Ok(mut w) = words.get_mut(c) { w.set_if_neq(if b >= 19.0 { Visibility::Inherited } else { Visibility::Hidden }); } } Vec2::splat(b * 0.5) } else { size.size * size.inverse_scale_factor * 0.5 };
        let (l, t) = (px(p.x - half.x), px(p.y - half.y)); if n.left != l { n.left = l } if n.top != t { n.top = t }
    }
}

#[cfg(test)] mod tests {
    use super::*;
    /// Every airfield fits into its first picture, and dragging moves the ground with the mouse.
    #[test] fn every_airfield_can_be_looked_at() {
        for a in world::airports() {
            let v = whole(a); assert!(geo::distance_bearing((v.lat, v.lon), (a.lat, a.lon)).0 < 6_000.0, "{}: {v:?}", a.icao); assert!((500.0..=6_500.0).contains(&v.away) && v.turn.is_finite());
            let half = v.away * (Above::VIEW.to_radians() * 0.5).tan() * 2.2; for s in a.places() { let far = geo::distance_bearing((v.lat, v.lon), (s.lat, s.lon)).0; assert!(far < half, "{}: a stand {far:.0} m from the middle of a view of {half:.0} m", a.icao) }
        }
        let v = Above { lat: 45.7, lon: 5.1, away: 1_000.0, turn: 90.0, tilt: 50.0 }; let mut to = v; to.drag(Vec2::new(100.0, 0.0), 900.0); let (far, way) = geo::distance_bearing((v.lat, v.lon), (to.lat, to.lon));
        // Looking east, the ground goes to the right when the middle of the picture goes to the north.
        assert!((far - 100.0 * 2.0 * 1_000.0 * (Above::VIEW.to_radians() * 0.5).tan() / 900.0).abs() < 1.0 && (way < 1.0 || way > 359.0), "{far} {way}");
        to.near(100.0); assert!(to.away >= 150.0); to.near(-100.0); assert!(to.away <= 9_000.0); to.swing(Vec2::new(5_000.0, 5_000.0)); assert!((20.0..=88.0).contains(&to.tilt) && (0.0..360.0).contains(&to.turn));
    }
}
