//! The pages: a chart folded so that one leaf stands at the left edge, and a second leaf that unfolds from it.
use crate::{act::*, chart::{ChartMaterial, Which, map}, controls::Bindings, deeds::{DEEDS, Judge, Records}, live::{self, Live as LiveWeather}, input::slider, section::{SectionMaterial, TOP}, style::*, sunlight, values::*};
use bevy::prelude::*;
use common::{Clock, Flight, Loading, MouseFlies, Paused, Quality, Settings, Setup, Start, Weather, geo, sim, world::{self, Airport, Surface}};

#[derive(Component)] pub struct Page;
/// The second leaf.
#[derive(Component)] pub struct Unfolding;
/// The line under the time slider, coloured like the sky through the day.
#[derive(Component)] pub struct DayTrack;
/// A line that fills as one part of the simulator loads.
#[derive(Component)] pub struct Part4(&'static str);
#[derive(Component)] pub struct NearestLine;

/// Everything a page is drawn from.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Sources<'w> { fonts: Res<'w, Fonts>, planes: Res<'w, Planes>, setup: Res<'w, Setup>, clock: Res<'w, Clock>, weather: Res<'w, Weather>, settings: Res<'w, Settings>, bindings: Res<'w, Bindings>, flight: Res<'w, Flight>, paused: Res<'w, Paused>, records: Res<'w, Records>, judge: Res<'w, Judge>, live: Res<'w, LiveWeather> }

/// The side views, which are not in a format the engine reads by itself.
#[derive(Resource, Default)] pub struct Planes(Vec<(&'static str, Handle<Image>, Vec2)>);
/// Pixels per metre in those pictures, and the empty border around them.
const DRAWN: f32 = 72.0;
pub fn load_planes(mut planes: ResMut<Planes>, mut images: ResMut<Assets<Image>>) {
    for m in sim::AIRCRAFT {
        let Ok(p) = image::open(sim::root().join(format!("assets/ui/{}.png", m.id))) else { warn!("no drawing of the {}", m.name); continue };
        let p = p.to_rgba8(); let (w, h) = p.dimensions();
        let i = Image::new(bevy::render::render_resource::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, bevy::render::render_resource::TextureDimension::D2, p.into_raw(), bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::RENDER_WORLD);
        planes.0.push((m.id, images.add(i), Vec2::new(w as f32, h as f32) / if m.seats > 100 { DRAWN / 2.0 } else { DRAWN }));
    }
}
/// The drawing of an aircraft at so many units per metre.
fn drawing(p: &mut ChildSpawnerCommands, s: &Sources, id: &str, scale: f32) {
    if let Some((_, image, size)) = s.planes.0.iter().find(|x| x.0 == id) { p.spawn((ImageNode::new(image.clone()), Node { width: px(size.x * scale), height: px(size.y * scale), flex_shrink: 0.0, ..default() })); }
}

pub fn build(mut commands: Commands, mut desk: ResMut<Desk>, s: Sources, old: Query<Entity, With<Page>>, lists: Query<&ScrollPosition, With<Scrolls>>, mut charts: ResMut<Assets<ChartMaterial>>, mut sections: ResMut<Assets<SectionMaterial>>) {
    if s.paused.is_changed() && desk.screen == Screen::Flight { desk.stale = true }
    if !std::mem::take(&mut desk.stale) { return }
    // A list stays where the player scrolled it to when one of its lines changes.
    desk.scrolled = if desk.drawn == desk.fold { lists.iter().next().map_or(0.0, |l| l.0.y) } else { 0.0 }; desk.drawn = desk.fold;
    for e in &old { commands.entity(e).despawn() }
    let root = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    let mut page = commands.spawn((Page, root, GlobalZIndex(10)));
    match desk.screen {
        Screen::Photo | Screen::Tower | Screen::Replay => {}
        Screen::Flight => { if s.paused.0 { page.with_children(|p| paused_tag(p, &s.fonts)); } }
        Screen::Field => { page.with_children(|p| {
            p.spawn((crate::above::Country, Solid, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), overflow: Overflow::clip(), ..default() })).with_children(|p| crate::above::pins(p, &s.fonts, &desk, &s.setup));
            leaf(p, |p| { crate::above::leaf(p, &s.fonts, &desk, &s.setup, &s.settings); space(p); set_out(p, &s.fonts, &s.setup); p.spawn(Node { height: px(28), flex_shrink: 0.0, ..default() }); });
        }); }
        Screen::Map => { page.with_children(|p| knee(p, &s, &mut charts)); }
        Screen::Loading => { page.insert(Solid); page.with_children(|p| { map(p, &mut charts, Which::Wide, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }); leaf(p, |p| loading(p, &s)); }); }
        screen => {
            // Over a flight that stands still the whole picture is behind glass: no click may reach the cockpit.
            if screen != Screen::Menu { page.insert(Solid); }
            page.with_children(|p| {
                leaf(p, |p| match screen { Screen::Menu => menu(p, &s, &desk, &mut charts), Screen::Paused => stopped(p, &s, &desk, &mut charts), Screen::Landed => landed(p, &s, &desk, &mut charts), _ => over(p, &s, &mut charts) });
                if let Some(fold) = desk.fold { second(p, &s, &desk, fold, &mut charts, &mut sections) }
            });
        }
    }
}
fn leaf(p: &mut ChildSpawnerCommands, content: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((Solid, Node { width: px(LEAF), height: percent(100), flex_shrink: 0.0, ..column(0.0) }, BackgroundColor(PAPER), BoxShadow::new(Color::srgba(0.05, 0.08, 0.10, 0.35), px(3), px(0), px(0), px(14)))).with_children(content);
}
fn second(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk, fold: Fold, charts: &mut Assets<ChartMaterial>, sections: &mut Assets<SectionMaterial>) {
    p.spawn((Unfolding, Solid, Node { width: px(FOLD * ease(desk.unfolded)), height: percent(100), flex_shrink: 0.0, overflow: Overflow::clip(), ..default() }, BackgroundColor(PAPER))).with_children(|p| {
        p.spawn(Node { width: px(FOLD), height: percent(100), flex_shrink: 0.0, ..column(0.0) }).with_children(|p| match fold {
            Fold::Deeds => deeds(p, s, desk),
            Fold::Airfield => airfields(p, s, desk, charts), Fold::Aircraft => aircraft(p, s, desk), Fold::Conditions => conditions(p, s, sections),
            Fold::Settings => settings(p, s, desk), Fold::Controls => controls(p, s, desk), Fold::Credits => credits(p, s, desk), Fold::Faults => faults(p, s),
        });
        // The crease of the fold.
        let ink = |a: f32| INK.with_alpha(a);
        p.spawn((Node { position_type: PositionType::Absolute, left: px(0), width: px(26), height: percent(100), ..default() }, BackgroundGradient::from(LinearGradient::to_right(vec![ColorStop::new(ink(0.30), percent(0)), ColorStop::new(ink(0.08), percent(12)), ColorStop::new(ink(0.0), percent(100))]))));
    });
}
fn ease(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
pub fn unfold(mut desk: ResMut<Desk>, time: Res<Time<Real>>, mut leaves: Query<&mut Node, With<Unfolding>>) {
    if desk.fold.is_none() || desk.unfolded >= 1.0 { return }
    desk.unfolded = (desk.unfolded + time.delta_secs().min(0.05) / 0.24).min(1.0);
    for mut n in &mut leaves { n.width = px(FOLD * ease(desk.unfolded)) }
}

/// One of the three lines of the menu that say what will be flown.
fn choice_row(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk, fold: Fold, title: &str, lines: &[Live], plane: Option<&str>) {
    let open = desk.fold == Some(fold); let f = &s.fonts;
    p.spawn((Press { act: Act::Open(fold), look: Look::Row }, Node { padding: UiRect::axes(px(MARGIN), px(11)), flex_shrink: 0.0, ..column(3.0) })).with_children(|p| {
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, ..default() }).with_children(|p| {
            p.spawn((f.sign(title, 28.0, INK), TextLayout::no_wrap())); p.spawn(f.text(if open { "Close" } else { "Change" }, 14.0, if open { MAGENTA_DARK } else { FAINT }));
        });
        for l in lines { p.spawn((*l, f.text("", 15.0, FAINT))); }
        if let Some(id) = plane { p.spawn(Node { margin: UiRect::top(px(8)), height: px(66), align_items: AlignItems::FlexEnd, ..default() }).with_children(|p| drawing(p, s, id, match id { "a320" => 5.0, "b789" => 3.6, "b78x" => 3.4, "a359" => 3.5, "a388" => 2.8, "dhc6" => 11.0, _ => 21.0 })); }
        if open { p.spawn((Node { position_type: PositionType::Absolute, right: px(0), top: px(0), bottom: px(0), width: px(5), ..default() }, BackgroundColor(MAGENTA))); }
    });
}
fn fly(p: &mut ChildSpawnerCommands, f: &Fonts, label: &str, act: Act) {
    p.spawn((Press { act, look: Look::Fly }, Node { height: px(68), margin: UiRect::horizontal(px(MARGIN)), padding: UiRect::horizontal(px(20)), align_items: AlignItems::Center, flex_shrink: 0.0, ..default() })).with_child(f.sign(label, 34.0, WHITE));
}
/// The two ways to spend an evening, side by side: in the air, or in the tower nearest to what is chosen.
fn set_out(p: &mut ChildSpawnerCommands, f: &Fonts, setup: &Setup) {
    p.spawn(Node { margin: UiRect::horizontal(px(MARGIN)), height: px(68), column_gap: px(8), flex_shrink: 0.0, ..default() }).with_children(|p| {
        p.spawn((Press { act: Act::Fly, look: Look::Fly }, Node { flex_grow: 1.0, padding: UiRect::horizontal(px(20)), align_items: AlignItems::Center, ..default() })).with_child(f.sign("Fly", 34.0, WHITE));
        let Some(a) = crate::tower::nearest(setup) else { return }; let i = world::airports().iter().position(|o| o.icao == a.icao).unwrap_or(0);
        p.spawn((Press { act: Act::Control(i), look: Look::Row }, Node { padding: UiRect::horizontal(px(14)), border: UiRect::all(px(2)), justify_content: JustifyContent::Center, flex_shrink: 0.0, ..column(1.0) }, BorderColor::all(MAGENTA))).with_children(|p| { p.spawn((f.sign("Be the controller", 20.0, MAGENTA_DARK), TextLayout::no_wrap())); p.spawn((f.text(a.name.split(' ').next().unwrap_or(&a.name), 12.5, FAINT), TextLayout::no_wrap())); });
    });
}
fn space(p: &mut ChildSpawnerCommands) { p.spawn(Node { flex_grow: 1.0, ..default() }); }
fn strip(p: &mut ChildSpawnerCommands, charts: &mut Assets<ChartMaterial>, high: f32) { map(p, charts, Which::Strip, Node { width: percent(100), height: px(high), flex_shrink: 0.0, ..default() }) }

fn menu(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk, charts: &mut Assets<ChartMaterial>) {
    let f = &s.fonts;
    strip(p, charts, 128.0);
    p.spawn((f.sign("Altiport", 52.0, INK), Node { margin: UiRect::new(px(MARGIN), px(0), px(16), px(6)), ..default() }));
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(0), px(6)), column_gap: px(6), row_gap: px(6), flex_wrap: FlexWrap::Wrap, flex_shrink: 0.0, ..default() }).with_children(|p| { let at = start_place(&s.setup); choice(p, f, REGIONS[region_of(at.0, at.1)].title, true, Act::Open(Fold::Airfield)); choice(p, f, &format!("{} more regions", REGIONS.len() - 1), false, Act::Open(Fold::Airfield)); });
    let place = match &s.setup.start { Start::Air { .. } => "In the air".into(), _ => airfield(&desk.airfield).map_or("No airfield".to_string(), |(_, a)| a.name.clone()) };
    choice_row(p, s, desk, Fold::Airfield, &place, &[Live::Start], None);
    p.spawn(Node { padding: UiRect::horizontal(px(MARGIN)), ..default() }).with_children(|p| { p.spawn(rule()); });
    let m = sim::aircraft(&s.setup.aircraft);
    choice_row(p, s, desk, Fold::Aircraft, m.name, &[Live::Fuelled], Some(m.id));
    p.spawn(Node { padding: UiRect::horizontal(px(MARGIN)), ..default() }).with_children(|p| { p.spawn(rule()); });
    choice_row(p, s, desk, Fold::Conditions, &s.weather.name, &[Live::When, Live::Sky], None);
    p.spawn(Node { padding: UiRect::horizontal(px(MARGIN)), ..default() }).with_children(|p| { p.spawn(rule()); });
    choice_row(p, s, desk, Fold::Deeds, "Challenges and tours", &[], None);
    space(p);
    set_out(p, f, &s.setup);
    p.spawn(Node { padding: UiRect::axes(px(MARGIN), px(16)), column_gap: px(18), flex_shrink: 0.0, ..default() }).with_children(|p| {
        link(p, f, "Settings", Act::Open(Fold::Settings)); link(p, f, "Controls", Act::Open(Fold::Controls)); link(p, f, "Credits", Act::Open(Fold::Credits)); link(p, f, "Quit", Act::Quit);
    });
}

/// Landings with a score, then flights for the view. A click starts one.
fn deeds(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk) {
    let f = &s.fonts; head(p, s, "Challenges and tours");
    scroller(p, desk, |p| for (title, words, scored) in [("Landings", "Touch down on the painted blocks, on the centre line, and softly. 1,000 points are perfect.", true), ("Tours", "No score. You start in the air with the best of the view ahead.", false)] {
        section_title(p, f, title); p.spawn((f.text(words, 14.0, FAINT), Node { margin: UiRect::vertical(px(8)), flex_shrink: 0.0, ..default() }));
        for (i, d) in DEEDS.iter().enumerate().filter(|(_, d)| d.scored() == scored) {
            p.spawn((Press { act: Act::Deed(i), look: Look::Row }, Node { padding: UiRect::axes(px(10), px(9)), margin: UiRect::horizontal(px(-10)), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(20), flex_shrink: 0.0, ..default() })).with_children(|p| {
                p.spawn(Node { flex_shrink: 1.0, ..column(1.0) }).with_children(|p| { p.spawn(f.sign(d.name, 22.0, INK)); p.spawn(f.text(d.about, 14.0, INK)); p.spawn(f.text(sim::aircraft(d.aircraft).name, 14.0, FAINT)); });
                if scored { p.spawn(Node { width: px(96), align_items: AlignItems::FlexEnd, flex_shrink: 0.0, ..column(0.0) }).with_children(|p| match s.records.of(d.id) { Some(b) => { p.spawn(f.sign(thousands(b as f64), 26.0, MAGENTA)); p.spawn(f.text("your best", 13.0, FAINT)); } None => { p.spawn(f.text("Not flown", 14.0, FAINT)); } }); }
            });
        }
    });
}
fn head(p: &mut ChildSpawnerCommands, s: &Sources, title: &str) {
    p.spawn((s.fonts.sign(title, 38.0, INK), Node { margin: UiRect::new(px(MARGIN), px(MARGIN), px(30), px(14)), flex_shrink: 0.0, ..default() }));
}
fn body() -> Node { Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(0), px(24)), ..column(0.0) } }

/// Length in metres and rise in per cent from the first end to the second.
fn strip_of(r: &world::Runway) -> (f64, f64) { let l = geo::distance_bearing((r.ends[0].0, r.ends[0].1), (r.ends[1].0, r.ends[1].1)).0; (l, (r.ends[1].2 - r.ends[0].2) / l.max(1.0) * 100.0) }
fn about_runway(r: &world::Runway, metric: bool) -> String {
    let (l, slope) = strip_of(r);
    let what = match r.surface { Surface::Asphalt => "asphalt", Surface::Grass => "grass", Surface::Gravel => "gravel", Surface::Snow => "snow", _ => "natural ground" };
    let mut t = format!("Runway {}/{}: {} of {what}", r.names.0, r.names.1, height(l, metric));
    if slope.abs() > 0.7 { t += &format!(", rising {:.1} % towards the {}", slope.abs(), compass_word(geo::distance_bearing((r.ends[0].0, r.ends[0].1), (r.ends[1].0, r.ends[1].1)).1 + if slope < 0.0 { 180.0 } else { 0.0 })) }
    t += ".";
    if let Some(l) = r.land_only { let (down, up) = if l == 0 { (&r.names.0, &r.names.1) } else { (&r.names.1, &r.names.0) }; t += &format!(" Land on {down}, take off on {up}.") }
    t
}
fn compass_word(deg: f64) -> &'static str { ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"][((deg.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8] }

fn airfields(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk, charts: &mut Assets<ChartMaterial>) {
    let (f, metric) = (&s.fonts, s.settings.metric); let aloft = matches!(s.setup.start, Start::Air { .. });
    p.spawn(Node { width: percent(100), flex_grow: 1.0, flex_basis: px(0), min_height: px(260), ..default() }).with_children(|p| {
        map(p, charts, Which::Field, Node { width: percent(100), height: percent(100), ..default() });
        zoomers(p, f, false);
    });
    let here = airfield(&desk.airfield).map(|(_, a)| a);
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(18), px(22)), flex_shrink: 0.0, ..column(8.0) }).with_children(|p| {
        // All of them in the menu itself pushed "Fly" off the page.
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6), row_gap: px(6), flex_shrink: 0.0, ..default() }).with_children(|p| { let at = start_place(&s.setup); let on = region_of(at.0, at.1); for (i, r) in REGIONS.iter().enumerate() { choice(p, f, r.title, i == on, Act::Region(i)) } }); p.spawn(rule());
        // Names for the keyboard, and for airfields hidden under each other on the map.
        if world::airports().len() > 1 { p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(16), ..default() }).with_children(|p| for (i, a) in world::airports().iter().enumerate().filter(|(_, a)| here.is_none_or(|h| region_of(a.lat, a.lon) == region_of(h.lat, h.lon))) {
            let on = here.is_some_and(|h| h.icao == a.icao);
            p.spawn((Press { act: Act::Visit(i), look: Look::Link }, Node { padding: UiRect::axes(px(4), px(2)), margin: UiRect::left(px(-4)), ..default() })).with_child(f.sign(a.name.clone(), 18.0, if on { MAGENTA } else { INK }));
        }); p.spawn(rule()); }
        match here {
            Some(a) => about_field(p, f, a, metric),
            None => { p.spawn(f.text("This map has no airfields yet. You can start in the air anywhere on it.", 15.0, FAINT)); }
        }
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6), row_gap: px(6), margin: UiRect::top(px(8)), ..default() }).with_children(|p| {
            if let Some(a) = here {
                if let Some((i, _)) = airfield(&a.icao) { choice(p, f, "Pick a spot from above", false, Act::Visit(i)) }
                for r in usable(a, false) { let on = matches!(&s.setup.start, Start::Runway { runway, .. } if *runway == r); choice(p, f, &format!("Take off on {r}"), on, Act::Runway(r)); }
                if !a.stands.is_empty() { choice(p, f, "Parked", matches!(s.setup.start, Start::Stand { .. }), Act::Parking) }
                for r in usable(a, true) { let on = matches!(&s.setup.start, Start::Final { runway, .. } if *runway == r); choice(p, f, &format!("Landing on {r}"), on, Act::Final(r)); }
            }
            choice(p, f, "In the air", aloft, Act::Airborne);
        });
        // What can be set for this kind of start. The room is kept, so that the map above does not jump.
        p.spawn(Node { height: px(94), ..column(0.0) }).with_children(|p| match &s.setup.start {
            Start::Stand { stand, .. } => if let Some(a) = here.filter(|a| a.places().len() > 1) { setting(p, f, &format!("Stand {} of {}", stand + 1, a.places().len()), |p| { choice(p, f, "Previous", false, Act::NextStand(-1)); choice(p, f, "Next", false, Act::NextStand(1)) }) },
            Start::Final { .. } => dial(p, f, "Distance from the runway", Dial::Final),
            Start::Air { .. } => { dial(p, f, "Height (click the map for the place)", Dial::Height); dial(p, f, "Heading", Dial::Heading) }
            Start::Runway { .. } => {}
        });
    });
}
fn about_field(p: &mut ChildSpawnerCommands, f: &Fonts, a: &Airport, metric: bool) {
    p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, ..default() }).with_children(|p| { p.spawn(f.sign(a.name.clone(), 34.0, INK)); p.spawn(f.text(format!("{}, {} above the sea, {:.3} MHz", a.icao, height(a.elevation_m, metric), a.frequency), 15.0, FAINT)); });
    if !a.about.is_empty() { p.spawn(f.text(a.about.clone(), 15.0, INK)); }
    for r in a.runways.iter().take(2) { p.spawn(f.text(about_runway(r, metric), 15.0, INK)); }
}
fn zoomers(p: &mut ChildSpawnerCommands, f: &Fonts, follow: bool) {
    p.spawn(Node { position_type: PositionType::Absolute, right: px(14), top: px(14), ..column(6.0) }).with_children(|p| {
        for (sign, closer) in [("+", true), ("−", false)] { p.spawn((Press { act: Act::Zoom(closer), look: Look::Choice(false) }, Solid, Node { width: px(36), height: px(36), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(px(1)), ..default() }, BorderColor::all(RULE), Backed)).with_child(f.bold(sign, 20.0, INK)); }
        if follow { p.spawn((Press { act: Act::Follow, look: Look::Choice(false) }, Node { width: px(36), height: px(36), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(px(1)), ..default() }, BorderColor::all(RULE), Backed)).with_child((Node { width: px(12), height: px(12), border: UiRect::all(px(2)), border_radius: BorderRadius::MAX, ..default() }, BorderColor::all(MAGENTA), BackgroundColor(PAPER))); }
    });
}
/// Buttons that lie on the chart need paper under them.
#[derive(Component)] pub struct Backed;
pub fn back(mut all: Query<&mut BackgroundColor, (With<Backed>, Changed<BackgroundColor>)>) { for mut b in &mut all { if b.0 == Color::NONE { b.0 = PAPER } } }

fn often(p: &mut ChildSpawnerCommands, s: &Sources, label: &str, own: bool) { let now = if own { s.settings.faults } else { s.settings.alarms }; setting(p, &s.fonts, label, |p| for (n, w) in [(0, "Never"), (1, "Now and then"), (2, "Often")] { choice(p, &s.fonts, w, now == n, Act::Often(own, n)) }) }
/// Something breaks at the press of a button, or by chance.
fn faults(p: &mut ChildSpawnerCommands, s: &Sources) {
    let f = &s.fonts; head(p, s, "Emergencies");
    p.spawn(Node { padding: UiRect::horizontal(px(MARGIN)), ..column(6.0) }).with_children(|p| {
        p.spawn((f.text("Choose what breaks, then fly on. Call mayday on the radio (it is the first thing on the list once something is broken) and everybody else makes way for you.", 15.0, FAINT), Node { margin: UiRect::bottom(px(8)), ..default() }));
        for x in common::sim::Fault::ALL { if x.fits(&s.setup.aircraft) { let on = s.flight.faults.contains(&x); setting(p, f, x.name(), |p| choice(p, f, if on { "Broken" } else { "Break it now" }, on, Act::Break(x))) } }
        p.spawn(Node { margin: UiRect::vertical(px(10)), ..default() }).with_children(|p| choice(p, f, "Repair everything", false, Act::Mend));
        often(p, s, "By chance, while you fly", true);
    });
}
fn dial(p: &mut ChildSpawnerCommands, f: &Fonts, label: &str, d: Dial) {
    setting(p, f, label, |p| { slider(p, d, px(210), None); p.spawn(Node { width: px(82), justify_content: JustifyContent::FlexEnd, ..default() }).with_child((Live::Dial(d), f.text("", 15.0, INK), TextLayout::no_wrap())); });
}
fn switch(p: &mut ChildSpawnerCommands, s: &Sources, label: &str, flag: Flag, words: (&str, &str)) {
    let on = *flag.of(&mut s.settings.clone()); setting(p, &s.fonts, label, |p| { choice(p, &s.fonts, words.0, !on, Act::Flag(flag, false)); choice(p, &s.fonts, words.1, on, Act::Flag(flag, true)) });
}

fn aircraft(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk) {
    let (f, metric) = (&s.fonts, s.settings.metric);
    head(p, s, "Aircraft");
    /// Units per metre: all three at one scale, so that their sizes can be compared.
    const SCALE: f32 = 16.0;
    // The list gives way before the choices below it do: they must stay in sight however many aircraft there are.
    p.spawn((Scrolls, ScrollPosition(Vec2::new(0.0, desk.scrolled)), Solid, Node { overflow: Overflow::scroll_y(), flex_grow: 1.0, flex_basis: px(0), min_height: px(0), ..column(0.0) })).with_children(|p| {
    for (i, m) in sim::AIRCRAFT.iter().enumerate() {
        let on = m.id == s.setup.aircraft;
        p.spawn((Press { act: Act::Aircraft(i), look: Look::Row }, Node { padding: UiRect::axes(px(MARGIN), px(if on { 12 } else { 8 })), column_gap: px(24), align_items: AlignItems::Center, flex_shrink: 0.0, ..default() })).with_children(|p| {
            p.spawn(Node { width: px(256), flex_shrink: 0.0, ..default() }).with_children(|p| drawing(p, s, m.id, if m.seats > 100 { 248.0 / common::liner::flown(m.id).map_or(37.6, |(f, _)| (f.nose + f.tail) as f32) } else { SCALE }));
            p.spawn(Node { flex_shrink: 1.0, ..column(3.0) }).with_children(|p| {
                p.spawn(f.sign(m.name, 26.0, if on { MAGENTA } else { INK }));
                // Only the chosen one tells its story, so that all of them fit on the page.
                if !on { p.spawn(f.text(format!("{} seats, {}, takes off in {}", m.seats, speed(m.cruise_kt as f64, metric), height(m.takeoff_m as f64, metric)), 14.0, FAINT)); return }
                p.spawn(f.text(m.about, 14.0, INK));
                p.spawn(f.text(format!("Cruises at {}, stalls at {}. Takes off in {}, flies {} on full tanks. {} seats.", speed(m.cruise_kt as f64, metric), speed(m.stall_kt as f64, metric), height(m.takeoff_m as f64, metric), distance(m.range_nm as f64 * 1852.0, metric), m.seats), 14.0, FAINT));
            });
            if on { p.spawn((Node { position_type: PositionType::Absolute, left: px(0), top: px(0), bottom: px(0), width: px(5), ..default() }, BackgroundColor(MAGENTA))); }
        });
    }
    // A scale bar, as on a chart.
    p.spawn(Node { margin: UiRect::new(px(MARGIN + 6.0), px(0), px(8), px(0)), flex_shrink: 0.0, ..row(10.0) }).with_children(|p| {
        p.spawn((Node { width: px(SCALE * 5.0), height: px(7), border: UiRect::new(px(1.5), px(1.5), px(0), px(1.5)), ..default() }, BorderColor::all(INK))); p.spawn(f.text(if metric { "5 m (the airliner is drawn smaller)" } else { "16 ft (the airliner is drawn smaller)" }, 14.0, INK));
    });
    });
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(0), px(26)), flex_shrink: 0.0, ..column(0.0) }).with_children(|p| {
        let paints = sim::aircraft(&s.setup.aircraft).paints; let now = s.setup.livery.as_deref().and_then(|l| paints.iter().position(|p| p.0 == l)).unwrap_or(0);
        if !paints.is_empty() { p.spawn(rule()); setting(p, f, "Paint", |p| {
            // Six airlines are wider than the page, so they may take a second line.
            p.spawn(Node { max_width: px(518), flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::FlexEnd, column_gap: px(6), row_gap: px(6), margin: UiRect::vertical(px(3)), ..default() })
                .with_children(|p| for (i, (_, name)) in paints.iter().enumerate() { choice(p, f, name, i == now, Act::Paint(i)) });
        }) }
        p.spawn(rule()); dial(p, f, "Fuel", Dial::Fuel);
        let aloft = !matches!(s.setup.start, Start::Runway { .. } | Start::Stand { .. });
        if aloft { setting(p, f, "Engine", |p| { p.spawn(f.text("Running, as you start in the air", 15.0, FAINT)); }) }
        else { setting(p, f, "Engine", |p| { choice(p, f, "Running", !s.setup.cold, Act::Cold(false)); choice(p, f, "Everything switched off", s.setup.cold, Act::Cold(true)) }) }
    });
}

fn conditions(p: &mut ChildSpawnerCommands, s: &Sources, sections: &mut Assets<SectionMaterial>) {
    let (f, metric) = (&s.fonts, s.settings.metric);
    head(p, s, "Time and weather");
    p.spawn(Node { padding: UiRect::horizontal(px(MARGIN)), flex_shrink: 0.0, ..column(8.0) }).with_children(|p| {
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, ..default() }).with_children(|p| { p.spawn((Live::Dial(Dial::Time), f.sign("", 44.0, INK))); p.spawn((Live::Daylight, f.text("", 15.0, FAINT))); choice(p, f, "Now", false, Act::Now); });
        slider(p, Dial::Time, percent(100), Some(BackgroundGradient::default()));
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, margin: UiRect::vertical(px(8)), ..default() }).with_children(|p| for (i, m) in sunlight::MONTHS.iter().enumerate() {
            let on = s.clock.month as usize == i + 1;
            p.spawn((Press { act: Act::Month(i as u32 + 1), look: Look::Choice(on) }, Node { width: px(43), height: px(32), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() })).with_child(f.text(&m[..3], 14.0, if on { WHITE } else { INK }));
        });
        p.spawn(rule());
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6), row_gap: px(6), margin: UiRect::top(px(12)), ..default() }).with_children(|p| { choice(p, f, live::NAME, s.live.on, Act::Live); for (i, w) in { let p = start_place(&s.setup); Weather::presets_at(p.0, p.1) }.iter().enumerate() { choice(p, f, &w.name, !s.live.on && w.name == s.weather.name, Act::Preset(i)) } });
        let w = &s.weather;
        let words = if s.live.asking() { "Asking for the weather at the airfield…".into() } else if s.live.on { format!("At {} now. {}", s.live.from, sky_words(w, metric)) } else { sky_words(w, metric) };
        p.spawn((f.text(words, 15.0, INK), Node { margin: UiRect::vertical(px(8)), min_height: px(66), ..default() }));
    });
    // The cut through the mountains fills the rest of the leaf, with a height scale.
    p.spawn((MaterialNode(sections.add(SectionMaterial::default())), Node { width: percent(100), flex_grow: 1.0, flex_basis: px(0), min_height: px(180), overflow: Overflow::clip(), ..default() })).with_children(|p| for km in 1..=6 {
        let m = km as f32 * 1000.0;
        p.spawn(Node { position_type: PositionType::Absolute, right: px(0), bottom: percent(m / TOP * 100.0), width: px(70), height: px(1), ..default() }).insert(BackgroundColor(INK.with_alpha(0.45)));
        p.spawn((f.text(height(m as f64, metric), 14.0, INK), TextLayout::no_wrap(), Node { position_type: PositionType::Absolute, right: px(10), bottom: percent(m / TOP * 100.0), ..default() }));
    });
}
/// The weather in a sentence or two, as a forecaster would say it.
fn sky_words(w: &Weather, metric: bool) -> String {
    let mut t = if w.wind_kt < 3.0 { "Calm.".into() } else { format!("Wind from the {} at {}", compass_word(w.wind_from as f64), speed(w.wind_kt as f64, metric)) + &if w.gust_kt > w.wind_kt + 3.0 { format!(", gusting {}.", speed(w.gust_kt as f64, metric)) } else { ".".into() } };
    t += &format!(" {:.0} °C at sea level, pressure {:.0} hPa, visibility {}.", w.temperature_c, w.qnh_hpa, distance(w.visibility_km as f64 * 1000.0, metric));
    if let Some(l) = w.layers.iter().filter(|l| l.cover > 0.05).min_by(|a, b| a.base_m.total_cmp(&b.base_m)) { t += &format!(" Lowest cloud at {}.", height(l.base_m as f64, metric)) }
    if w.snow_line_m < 4_500.0 { t += &format!(" Snow above {}.", height(w.snow_line_m as f64, metric)) }
    t
}
/// Colours the time slider: night, twilight, day.
pub fn colour_day(mut tracks: Query<(&mut BackgroundGradient, Ref<DayTrack>)>, clock: Res<Clock>, setup: Res<Setup>) {
    for (mut g, new) in &mut tracks {
        if !new.is_added() && !clock.is_changed() && !setup.is_changed() { continue }
        let (lat, lon, _) = start_place(&setup); let c = |r, g, b| Color::srgb(r, g, b);
        let (night, dusk, day) = (c(0.15, 0.21, 0.29), c(0.79, 0.62, 0.60), c(0.70, 0.83, 0.90));
        let mut stops = vec![ColorStop::new(night, percent(0))];
        if let (Some(dark), Some(sun)) = (sunlight::sun_at(&clock, lat, lon, -9.0), sunlight::sun_at(&clock, lat, lon, -0.8)) {
            for (h, colour) in [(dark.0, night), (sun.0, dusk), (sun.0 + 0.9, day), (sun.1 - 0.9, day), (sun.1, dusk), (dark.1, night)] { stops.push(ColorStop::new(colour, percent((h / 24.0 * 100.0) as f32))) }
        }
        stops.push(ColorStop::new(night, percent(100)));
        let new = BackgroundGradient::from(LinearGradient::to_right(stops)); if *g != new { *g = new }
    }
}

fn section_title(p: &mut ChildSpawnerCommands, f: &Fonts, t: &str) { p.spawn((f.sign(t, 24.0, INK), Node { margin: UiRect::new(px(0), px(0), px(20), px(4)), flex_shrink: 0.0, ..default() })); p.spawn(rule()); }
fn scroller(p: &mut ChildSpawnerCommands, desk: &Desk, content: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((Scrolls, ScrollPosition(Vec2::new(0.0, desk.scrolled)), Solid, Node { overflow: Overflow::scroll_y(), flex_grow: 1.0, flex_basis: px(0), min_height: px(0), ..body() })).with_children(content);
}
fn settings(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk) {
    let f = &s.fonts;
    head(p, s, "Settings");
    scroller(p, desk, |p| {
        section_title(p, f, "Controls");
        setting(p, f, "The mouse flies", |p| for (word, m) in [("Nothing", MouseFlies::Off), ("Nose up and down", MouseFlies::Pitch), ("The steering wheel", MouseFlies::Both)] { choice(p, f, word, s.settings.mouse == m, Act::Mouse(m)) });
        switch(p, s, "Invert mouse up and down", Flag::InvertMouse, ("Off", "On")); dial(p, f, "Mouse speed", Dial::Sensitivity);
        switch(p, s, "Invert gamepad up and down", Flag::InvertPitch, ("Off", "On"));
        setting(p, f, "Keys, buttons and levers", |p| choice(p, f, "Change them", false, Act::Open(Fold::Controls)));
        section_title(p, f, "Help");
        setting(p, f, "How much help you get", |p| for (word, e) in [("Easy", Aid::Easy), ("Middle", Aid::Middle), ("True to life", Aid::Real)] { choice(p, f, word, e.holds(&s.settings), Act::Aid(e)) });
        switch(p, s, "Rudder in turns, steering on the ground", Flag::AutoRudder, ("By hand", "Automatic")); switch(p, s, "Mixture of fuel and air", Flag::Mixture, ("By hand", "Automatic")); switch(p, s, "Fuel", Flag::Fuel, ("Runs out", "Never runs out"));
        switch(p, s, "Hard landings and overspeed", Flag::Damage, ("Do no harm", "Break the aircraft")); switch(p, s, "Ice in the engine (Cessna)", Flag::Ice, ("Never", "In damp, cool air"));
        switch(p, s, "Airliners at large airports", Flag::Traffic, ("None", "Come and go"));
        often(p, s, "Their emergencies, holds and diversions", false); often(p, s, "Faults on your own aircraft", true);
        section_title(p, f, "On screen"); let with_key = |what: &str, id: &str| s.bindings.cap(id).map_or(what.to_string(), |k| format!("{what} ({k})"));
        switch(p, s, "Units", Flag::Metric, ("Feet and knots", "Metres and km/h"));
        switch(p, s, "Speed, height and heading on screen", Flag::Readouts, ("Outside only", "Always"));
        switch(p, s, &with_key("Names of places, way to the runway", "Names"), Flag::Signs, ("Hidden", "Shown"));
        switch(p, s, &with_key("List of keys on screen", "KeyList"), Flag::Guide, ("Hidden", "Shown"));
        section_title(p, f, "Picture");
        const STEPS: [(&str, Quality); 4] = [("Low", Quality::Low), ("Medium", Quality::Medium), ("High", Quality::High), ("Ultra", Quality::Ultra)];
        setting(p, f, "Everything at once", |p| for (word, q) in STEPS { let mut all = s.settings.clone(); all.picture(q); choice(p, f, word, all == *s.settings, Act::Picture(q)) });
        for (label, part) in [("Ground", Part::Terrain), ("Trees and buildings", Part::Trees), ("Clouds", Part::Clouds), ("Shadows", Part::Shadows), ("Soft shade in corners and under things", Part::Shade), ("Reflections on wet ground", Part::Mirrors)] {
            let now = *part.of(&mut s.settings.clone());
            setting(p, f, label, |p| for (word, q) in STEPS { choice(p, f, if q == Quality::Low && matches!(part, Part::Shade | Part::Mirrors) { "Off" } else { word }, q == now, Act::Quality(part, q)) });
        }
        switch(p, s, "Edges of shadows", Flag::SoftShadows, ("Hard, quicker", "Soft")); switch(p, s, "Colours", Flag::Vivid, ("True to life", "Strong")); switch(p, s, "Glow around lamps and the sun", Flag::Glow, ("Off", "On")); dial(p, f, "Sharpness", Dial::Sharp);
        dial(p, f, "Resolution (lower is faster)", Dial::Scale); dial(p, f, "Field of view", Dial::Fov);
        switch(p, s, "Window", Flag::Fullscreen, ("In a window", "Whole screen")); switch(p, s, "Wait for the screen (no tearing)", Flag::Vsync, ("Off", "On"));
        section_title(p, f, "Sound");
        for (label, d) in [("Everything", Dial::Volume), ("Engine and propeller", Dial::Engine), ("Outside the cockpit", Dial::Outside), ("Radio and ground crew", Dial::Radio), ("Menus", Dial::Interface), ("Music while loading", Dial::Music)] { dial(p, f, label, d) }
        section_title(p, f, "Camera"); dial(p, f, "Head movement", Dial::Head);
        p.spawn(Node { margin: UiRect::top(px(20)), ..default() }).with_children(|p| choice(p, f, "Back to the usual settings", false, Act::UsualSettings));
    });
}

fn controls(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk) {
    let (f, l) = (&s.fonts, &s.bindings.list);
    head(p, s, "Controls");
    if l.actions.is_empty() { p.spawn((f.text("The list of controls could not be read. It is written to controls.json in the game's folder each time the game starts. Restart the game to bring it back.", 15.0, INK), Node { margin: UiRect::horizontal(px(MARGIN)), max_width: px(520), ..default() })); return }
    // Says what to do right now, in a place that does not scroll away.
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(0), px(10)), height: px(46), flex_shrink: 0.0, justify_content: JustifyContent::SpaceBetween, ..row(12.0) }).with_children(|p| {
        if s.bindings.learning() { p.spawn(f.bold("Press a key or button, or move a lever.", 15.0, MAGENTA_DARK)); choice(p, f, "Cancel", false, Act::GiveUp) }
        else { p.spawn(f.text("Choose a line, then press its new key or button.", 15.0, FAINT)); choice(p, f, "All usual keys", false, Act::Usual(String::new())) }
    });
    scroller(p, desk, |p| {
        let mut group = "";
        for a in &l.actions {
            if a.group != group { group = &a.group; section_title(p, f, group) }
            let waits = s.bindings.waits(false, &a.id);
            let mut held: Vec<String> = a.shown.clone(); for d in l.devices.values() { if let Some(b) = d.buttons.get(&a.id) { held.push(format!("{} {b}", d.name)) } }
            let words = if waits { "Waiting…".into() } else if held.is_empty() { "Not set".into() } else { held.join(", ") };
            p.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                p.spawn((Press { act: Act::Learn { axis: false, id: a.id.clone() }, look: Look::Row }, Node { flex_grow: 1.0, min_height: px(34), padding: UiRect::axes(px(8), px(5)), margin: UiRect::left(px(-8)), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(16), ..default() })).with_children(|p| {
                    p.spawn(f.text(a.name.clone(), 15.0, INK)); p.spawn(f.bold(words, 15.0, if waits { MAGENTA } else if held.is_empty() { FAINT } else { INK }));
                });
                if a.keys != a.usual { p.spawn((Press { act: Act::Usual(a.id.clone()), look: Look::Link }, Node { padding: UiRect::axes(px(8), px(5)), ..default() })).with_child(f.text("Undo", 14.0, MAGENTA_DARK)); }
            });
        }
        section_title(p, f, "Sticks, levers and pedals");
        if l.devices.is_empty() { p.spawn((f.text("Nothing is plugged in. A gamepad, stick or yoke appears here by itself.", 15.0, FAINT), Node { margin: UiRect::vertical(px(8)), ..default() })); }
        for (id, name) in &l.axes {
            let on = l.devices.iter().find_map(|(key, d)| d.axes.iter().find(|a| a.target == *id).map(|a| (key, d, a))); let waits = s.bindings.waits(true, id);
            let words = if waits { "Waiting…".into() } else { on.map_or("Not set".into(), |(_, d, a)| format!("{} {}", d.name, a.control)) };
            p.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                p.spawn((Press { act: Act::Learn { axis: true, id: id.clone() }, look: Look::Row }, Node { flex_grow: 1.0, min_height: px(34), padding: UiRect::axes(px(8), px(5)), margin: UiRect::left(px(-8)), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(16), ..default() })).with_children(|p| { p.spawn(f.text(name.clone(), 15.0, INK)); p.spawn(f.bold(words, 15.0, if waits { MAGENTA } else if on.is_some() { INK } else { FAINT })); });
                if let Some((key, _, a)) = on { p.spawn((Press { act: Act::Invert { device: key.clone(), control: a.control.clone() }, look: Look::Link }, Node { padding: UiRect::axes(px(8), px(5)), ..default() })).with_child(f.text(if a.invert { "Reversed" } else { "Normal" }, 14.0, if a.invert { MAGENTA_DARK } else { FAINT })); }
            });
        }
    });
}

fn credits(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk) {
    let f = &s.fonts;
    head(p, s, "Credits");
    scroller(p, desk, |p| {
        section_title(p, f, "Aircraft");
        for m in sim::AIRCRAFT { p.spawn((f.text(format!("{}: {}", m.name, m.credit), 15.0, INK), Node { margin: UiRect::top(px(8)), ..default() })); }
        section_title(p, f, "Land and maps");
        for t in ["Heights and aerial photos of France: © IGN, December 2026, Licence Ouverte 2.0.", "Aerial photos of the Netherlands: Beeldmateriaal.nl by PDOK, CC BY 4.0. Heights: AHN, CC0. Houses and their years: Kadaster, BAG, public domain. Roads, railways and water: Kadaster, TOP10NL, CC BY 4.0.", "Photos, map and heights of Switzerland and heights around it: © swisstopo (SWISSIMAGE, swissALTIRegio, base map). Heights of Swiss woods: BAFU, national forest inventory (LFI).", "Spain: Obra derivada de PNOA, MDT, MDSn, IGR Redes de Transporte e IGR Hidrografía, CC-BY 4.0 scne.es. Houses of the Balearics: Obra derivada de BTIB 2018 CC-BY icgib.org.", "Rest of Europe: heights from Mapterhorn, https://mapterhorn.com, which joins the national laser surveys and Copernicus DEM. Houses, roads, water, woods and airports: © OpenStreetMap contributors (ODbL), tiles by OpenFreeMap and OpenMapTiles. Aerial photos: basemap.at (CC BY 4.0), the survey offices of the German states (GeoBasis-DE), Regionalverband Ruhr, Stadt Köln, Digitaal Vlaanderen, SPW Wallonie, Ministero dell’Ambiente, ČÚZK, GKÚ and NLC, FÖMI, GURS, DGU, Lantmäteriet, Maanmittauslaitos, Maa-amet and the other national surveys.", "Heights elsewhere: Terrain Tiles on the AWS open data registry, from SRTM, EU-DEM and other open sources.", "Satellite pictures outside France: Sentinel-2 cloudless, https://s2maps.eu by EOX IT Services GmbH (contains modified Copernicus Sentinel data 2020), CC BY-NC-SA 4.0.", "Buildings, water and the height of every wood: © IGN, BD TOPO and LiDAR HD, Licence Ouverte 2.0.", "Roads, rivers, names, runway ends, hangars and stands: © OpenStreetMap contributors, Open Database Licence.", "Terminals and towers of Lyon and Schiphol, Amsterdam's landmarks, windmills, turbines, buoys, cars, trains, boats, animals and people: FlightGear scenery library and its contributors, https://flightgear.sourceforge.net/scenery, GPL 2.", "Land cover on the chart: © ESA WorldCover project 2021, contains modified Copernicus Sentinel data, CC BY 4.0.", "Borders, rivers and cities on the overview chart: Natural Earth, public domain."] { p.spawn((f.text(t, 15.0, INK), Node { margin: UiRect::top(px(8)), ..default() })); }
        section_title(p, f, "Sky and ground up close");
        for t in ["Stars: Yale Bright Star Catalogue, 5th edition, by Dorrit Hoffleit and Wayne Warren.", "The moon's face: NASA's Scientific Visualization Studio, CGI Moon Kit.", "Live weather: Open-Meteo.com, CC BY 4.0.", "Cloud noise: Shota Matsuda (takram), three-geospatial, MIT licence.", "Grass, rock, stones, snow, asphalt, walls and roofs: photographs from Poly Haven, CC0."] { p.spawn((f.text(t, 15.0, INK), Node { margin: UiRect::top(px(8)), ..default() })); }
        section_title(p, f, "Radios and flight");
        for t in ["Radio stations: Robin A. Peel, from FlightGear, GPL 2. Airfields: OurAirports, public domain. Not for real navigation.", "Flight model: JSBSim by Jon S. Berndt and the JSBSim team, LGPL."] { p.spawn((f.text(t, 15.0, INK), Node { margin: UiRect::top(px(8)), ..default() })); }
        section_title(p, f, "Sound");
        for t in ["Aircraft: the FlightGear c172p, PAF and DHC-6 teams, with recordings by Gilberto Agostinho, JLWSound, Morsule (CC BY), algefaen (CC BY), JoelAudio (CC BY), DrMinky, datasoundsample, coltures and producerdan.", "Loading music: Horizons and Where Stars Fall by Scott Buckley, www.scottbuckley.com.au, CC BY 4.0, shortened.", "Wind, rain, thunder and tyres: FlightGear authors, GPL 2 or later. Camera shutter: Doitashimashite, public domain."] { p.spawn((f.text(t, 15.0, INK), Node { margin: UiRect::top(px(8)), ..default() })); }
        section_title(p, f, "Lettering");
        for t in ["Tanklager by Ariel Martín Pérez, Tunera Type Foundry, drawn after a painted sign in Visp in the Swiss Alps. SIL Open Font Licence.", "B612 by Intactile Design for Airbus, ENAC and Université de Toulouse III, made for cockpit displays. SIL Open Font Licence."] { p.spawn((f.text(t, 15.0, INK), Node { margin: UiRect::top(px(8)), ..default() })); }
    });
}

fn loading(p: &mut ChildSpawnerCommands, s: &Sources) {
    let f = &s.fonts;
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(40), px(MARGIN)), height: percent(100), ..column(6.0) }).with_children(|p| {
        let title = match &s.setup.start { Start::Air { .. } => { let p = start_place(&s.setup); REGIONS[region_of(p.0, p.1)].title.into() }, Start::Runway { airport, .. } | Start::Stand { airport, .. } | Start::Final { airport, .. } => airfield(airport).map_or(airport.clone(), |(_, a)| a.name.clone()) };
        p.spawn(f.sign(title, 44.0, INK));
        p.spawn((Live::Start, f.text("", 15.0, FAINT)));
        p.spawn(f.text(sim::aircraft(&s.setup.aircraft).name, 15.0, FAINT));
        if let Start::Runway { airport, .. } | Start::Stand { airport, .. } | Start::Final { airport, .. } = &s.setup.start && let Some((_, a)) = airfield(airport) {
            if !a.about.is_empty() { p.spawn((f.text(a.about.clone(), 15.0, INK), Node { margin: UiRect::top(px(18)), ..default() })); }
            if let Some(r) = a.runways.first() { p.spawn(f.text(about_runway(r, s.settings.metric), 15.0, INK)); }
        }
        space(p);
        for (part, name) in Loading::PARTS.into_iter().zip(["Aircraft", "Ground", "Trees and buildings", "Sky"]) {
            p.spawn(Node { margin: UiRect::top(px(14)), ..column(5.0) }).with_children(|p| {
                p.spawn(f.bold(name, 15.0, INK)); p.spawn((Live::Note(part), f.text("", 14.0, FAINT)));
                p.spawn((Node { width: percent(100), height: px(4), ..default() }, BackgroundColor(RULE))).with_child((Part4(part), Node { width: percent(0), height: percent(100), ..default() }, BackgroundColor(MAGENTA)));
            });
        }
        p.spawn(Node { margin: UiRect::top(px(24)), ..default() }).with_children(|p| link(p, f, "Back to the menu", Act::ToMenu));
    });
}
pub fn progress(loading: Res<Loading>, mut bars: Query<(&Part4, &mut Node)>) { for (b, mut n) in &mut bars { let w = percent(loading.0.get(b.0).map_or(0.0, |v| v.0) * 100.0); if n.width != w { n.width = w } } }

fn list_row(p: &mut ChildSpawnerCommands, f: &Fonts, label: &str, act: Act) { p.spawn((Press { act, look: Look::Row }, Node { padding: UiRect::axes(px(MARGIN), px(10)), flex_shrink: 0.0, ..default() })).with_child(f.sign(label, 26.0, INK)); }
fn stopped(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk, charts: &mut Assets<ChartMaterial>) {
    let f = &s.fonts;
    strip(p, charts, 256.0);
    p.spawn((f.sign("Paused", 52.0, INK), Node { margin: UiRect::new(px(MARGIN), px(0), px(16), px(6)), ..default() }));
    p.spawn((Live::Flown, f.text("", 15.0, FAINT), Node { margin: UiRect::new(px(MARGIN), px(MARGIN), px(0), px(18)), ..default() }));
    let tower = desk.duty; if !tower { list_row(p, f, "Watch the flight again", Act::Replay); list_row(p, f, "Emergencies", Act::Open(Fold::Faults)) } for (label, act) in [(if tower { "Start this shift again" } else { "Start this flight again" }, Act::Restart), ("Settings", Act::Open(Fold::Settings)), ("Controls", Act::Open(Fold::Controls)), ("Hide everything for a photo", Act::Photo), ("Back to the menu", Act::ToMenu)] { list_row(p, f, label, act) }
    space(p);
    fly(p, f, if tower { "Back to the tower" } else { "Fly on" }, Act::Resume);
    p.spawn(Node { height: px(MARGIN), flex_shrink: 0.0, ..default() });
}
fn over(p: &mut ChildSpawnerCommands, s: &Sources, charts: &mut Assets<ChartMaterial>) {
    let f = &s.fonts;
    strip(p, charts, 256.0);
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(18), px(20)), ..column(12.0) }).with_children(|p| {
        p.spawn(f.sign("The flight is over", 40.0, INK));
        if let Some(why) = &s.flight.crashed { p.spawn(f.text(why.clone(), 16.0, INK)); }
        p.spawn((Live::Flown, f.text("", 15.0, FAINT)));
    });
    list_row(p, f, "Watch how it happened", Act::Replay); list_row(p, f, "Settings", Act::Open(Fold::Settings)); list_row(p, f, "Back to the menu", Act::ToMenu);
    space(p);
    fly(p, f, "Fly again", Act::Restart);
    p.spawn(Node { height: px(MARGIN), flex_shrink: 0.0, ..default() });
}
/// How the landing of a challenge went.
fn landed(p: &mut ChildSpawnerCommands, s: &Sources, desk: &Desk, charts: &mut Assets<ChartMaterial>) {
    let (f, metric) = (&s.fonts, s.settings.metric); strip(p, charts, 200.0); let Some(l) = &s.judge.last else { return }; let d = desk.deed.map(|i| &DEEDS[i]);
    p.spawn(Node { padding: UiRect::new(px(MARGIN), px(MARGIN), px(16), px(12)), ..column(4.0) }).with_children(|p| {
        p.spawn(f.text(d.map_or("", |d| d.name), 15.0, FAINT)); p.spawn(f.sign(l.word(), 40.0, INK));
        p.spawn(Node { column_gap: px(10), align_items: AlignItems::Baseline, ..default() }).with_children(|p| { p.spawn(f.sign(thousands(l.score() as f64), 64.0, MAGENTA)); p.spawn(f.text("of 1,000", 15.0, FAINT)); });
        let best = d.and_then(|d| s.records.of(d.id)); if s.judge.best { p.spawn(f.bold("Your best so far", 15.0, MAGENTA_DARK)); } else if let Some(b) = best { p.spawn(f.text(format!("Your best is {}", thousands(b as f64)), 15.0, FAINT)); }
        if l.runway.is_none() { p.spawn((f.text("The wheels touched down away from the runway you were given.", 15.0, INK), Node { margin: UiRect::top(px(10)), ..default() })); return }
        for ((name, words, most), got) in [("Precision", l.place(metric), 400), ("Centre line", l.side(metric), 300), ("Softness", l.softness(metric), 300)].into_iter().zip(l.parts()) {
            p.spawn(Node { margin: UiRect::top(px(12)), ..column(3.0) }).with_children(|p| {
                p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|p| { p.spawn(f.bold(name, 15.0, INK)); p.spawn(f.text(format!("{got} of {most}"), 15.0, INK)); });
                p.spawn((Node { width: percent(100), height: px(6), ..default() }, BackgroundColor(RULE))).with_child((Node { width: percent(got as f32 / most as f32 * 100.0), height: percent(100), ..default() }, BackgroundColor(MAGENTA)));
                let mut c = words.chars(); p.spawn(f.text(c.next().map_or(String::new(), |a| a.to_uppercase().collect::<String>() + c.as_str()), 14.0, FAINT));
            });
        }
        if l.bounces > 0 { p.spawn((f.text(format!("{} {}: {} points off", l.bounces, if l.bounces == 1 { "bounce" } else { "bounces" }, l.bounces * 40), 15.0, INK), Node { margin: UiRect::top(px(10)), ..default() })); }
    });
    space(p); list_row(p, f, "Watch the landing again", Act::Replay); list_row(p, f, "Fly on from here", Act::Resume); list_row(p, f, "Choose another", Act::ToMenu);
    p.spawn(Node { height: px(8), flex_shrink: 0.0, ..default() }); fly(p, f, "Try again", Act::Restart); p.spawn(Node { height: px(MARGIN), flex_shrink: 0.0, ..default() });
}
fn paused_tag(p: &mut ChildSpawnerCommands, f: &Fonts) {
    p.spawn(Node { position_type: PositionType::Absolute, width: percent(100), bottom: px(36), justify_content: JustifyContent::Center, ..default() }).with_children(|p| { p.spawn((Node { padding: UiRect::axes(px(16), px(7)), ..default() }, BackgroundColor(PAPER))).with_child(f.sign("Paused", 22.0, INK)); });
}

/// The map in flight, unfolded over the right half of the picture.
fn knee(p: &mut ChildSpawnerCommands, s: &Sources, charts: &mut Assets<ChartMaterial>) {
    let f = &s.fonts;
    p.spawn((Solid, Node { position_type: PositionType::Absolute, right: px(28), top: px(28), bottom: px(28), width: px(700), padding: UiRect::all(px(12)), ..column(0.0) }, BackgroundColor(PAPER), BoxShadow::new(Color::srgba(0.05, 0.08, 0.10, 0.4), px(0), px(3), px(0), px(16)))).with_children(|p| {
        p.spawn(Node { width: percent(100), flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|p| { map(p, charts, Which::Knee, Node { width: percent(100), height: percent(100), ..default() }); zoomers(p, f, true); });
        p.spawn(Node { padding: UiRect::new(px(8), px(8), px(10), px(0)), justify_content: JustifyContent::SpaceBetween, ..row(12.0) }).with_children(|p| { p.spawn((NearestLine, f.bold("", 15.0, INK))); p.spawn(f.text("© OpenStreetMap contributors", 14.0, FAINT)); });
    });
}
/// Distance and bearing to the nearest airfield.
pub fn nearest(flight: Res<Flight>, settings: Res<Settings>, mut lines: Query<&mut Text, With<NearestLine>>) {
    for mut t in &mut lines {
        let best = world::airports().iter().map(|a| (geo::distance_bearing((flight.lat, flight.lon), (a.lat, a.lon)), a)).min_by(|a, b| a.0.0.total_cmp(&b.0.0));
        let s = best.map_or(format!("{:.3}° N, {:.3}° E", flight.lat, flight.lon), |((d, b), a)| format!("{} is {} away, heading {:03.0}°", a.name, distance(d, settings.metric), b));
        if t.0 != s { t.0 = s }
    }
}
