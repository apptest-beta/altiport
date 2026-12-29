//! Measures how smoothly the real window runs: three places, ten seconds each, without waiting for the screen.
//! Environment: QUALITY (Low, Medium, High, Ultra), MIRRORS (the same for the ground's reflections alone), TRAFFIC (off), SCALE (render scale), ONLY (part of a place's name), SKY (number of a weather preset), HOUR (UTC).
use bevy::{diagnostic::DiagnosticsStore, prelude::*};
use common::*;
use pilot::{Cameras, ViewKind};

const SETTLE: f32 = 5.0; const MEASURE: f32 = 6.0;
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)] struct Ends;
#[derive(Resource)] struct Pace { places: Vec<(&'static str, Start, ViewKind)>, at: usize, asked: bool, flying: f32, frames: Vec<f32> }

/// Seconds spent between the marks set through a frame, by the name of the mark that ends each stretch.
#[derive(Resource, Clone)] struct Marks { last: std::time::Instant, spent: Vec<(&'static str, f64)> }
impl Marks { fn mark(&mut self, name: &'static str) { let now = std::time::Instant::now(); let d = (now - self.last).as_secs_f64(); self.last = now; match self.spent.iter_mut().find(|s| s.0 == name) { Some(s) => s.1 += d, None => self.spent.push((name, d)) } } }
fn mark(name: &'static str) -> impl FnMut(&mut World) { move |w: &mut World| { if crate::sample::on() && name.starts_with("draw") { crate::sample::here(name == "draw: handing it over") } w.resource_mut::<Marks>().mark(name) } }

/// The renderer lives in a world of its own; its times are handed over here.
static DRAWN: std::sync::Mutex<Vec<(&'static str, f64)>> = std::sync::Mutex::new(vec![]);

pub fn settings(mut s: Settings) -> Settings {
    // As it is played. Without waiting for the screen, handing over a picture alone took 7 ms here while the graphics driver was recording the desktop; `PRESENT=mailbox` measures that way.
    s.vsync = true;
    if let Some(q) = std::env::var("QUALITY").ok().and_then(|q| serde_json::from_str::<Quality>(&format!("\"{q}\"")).ok()) { s.terrain = q; s.trees = q; s.clouds = q; s.shadows = q }
    if let Some(q) = std::env::var("MIRRORS").ok().and_then(|q| serde_json::from_str::<Quality>(&format!("\"{q}\"")).ok()) { s.mirrors = q } if std::env::var("TRAFFIC").is_ok_and(|t| t == "off") { s.traffic = false }
    if let Some(k) = std::env::var("SCALE").ok().and_then(|k| k.parse().ok()) { s.render_scale = k }
    s
}
pub fn add(app: &mut App) {
    if let Some(w) = std::env::var("SKY").ok().and_then(|n| Weather::presets().into_iter().nth(n.parse().ok()?)) { app.insert_resource(w); }
    if let Some(h) = std::env::var("HOUR").ok().and_then(|h| h.parse::<f64>().ok()) { app.add_systems(Update, move |mut c: ResMut<Clock>, mut done: Local<bool>| if !*done { *done = true; c.0.hours = h }); }
    let only = std::env::var("ONLY").unwrap_or_default();
    let places = if geo::here() == geo::Country::Netherlands { vec![
        ("schiphol stand", Start::Stand { airport: "EHAM".into(), stand: 0 }, ViewKind::Orbit),
        ("amsterdam above", Start::Air { lat: 52.3585, lon: 4.9080, alt_ft: 1_250.0, heading: 318.0, kt: 95.0 }, ViewKind::Chase),
        ("kinderdijk cockpit", Start::Air { lat: 51.8935, lon: 4.6290, alt_ft: 750.0, heading: 145.0, kt: 95.0 }, ViewKind::Cockpit),
    ] } else { vec![
        ("runway cockpit", Start::Runway { airport: "LFLJ".into(), runway: "04".into() }, ViewKind::Cockpit),
        ("valley chase", Start::Final { airport: "LFLJ".into(), runway: "22".into(), nm: 1.0 }, ViewKind::Chase),
        ("annecy cockpit", Start::Air { lat: 45.83, lon: 6.21, alt_ft: 5_500.0, heading: 340.0, kt: 100.0 }, ViewKind::Cockpit),
        ("lyon runway", Start::Runway { airport: "LFLL".into(), runway: "35L".into() }, ViewKind::Cockpit),
        ("frankfurt stand", Start::Stand { airport: "EDDF".into(), stand: 0 }, ViewKind::Orbit),
        ("lyon above", Start::Air { lat: 45.7100, lon: 5.0860, alt_ft: 1_700.0, heading: 345.0, kt: 95.0 }, ViewKind::Chase),
    ] }.into_iter().filter(|p| p.0.contains(&only)).collect();
    crate::sample::start(); time_renderer(app);
    app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin).insert_resource(Pace { places, at: 0, asked: false, flying: 0.0, frames: vec![] }).add_systems(Update, measure.after(Frame::Interface).before(Ends))
        .insert_resource(Marks { last: std::time::Instant::now(), spent: vec![] }).add_systems(First, mark("drawing and waiting")).add_systems(PreUpdate, mark("first"))
        .add_systems(Update, (mark("pre-update").before(Frame::Input), mark("input").after(Frame::Input).before(Frame::Fly), mark("flight").after(Frame::Fly).before(Frame::Camera), mark("camera").after(Frame::Camera).before(Frame::Place),
            mark("placing").after(Frame::Place).before(Frame::View), mark("scenery and aircraft").after(Frame::View).before(Frame::Interface), mark("interface").after(Frame::Interface).in_set(Ends)))
        .add_systems(PostUpdate, (mark("post-update starts").before(TransformSystems::Propagate), mark("moving parts").after(TransformSystems::Propagate).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility), mark("what can be seen").after(bevy::camera::visibility::VisibilitySystems::CheckVisibility))).add_systems(Last, mark("rest of post-update"));
}
/// Stopwatches between the steps of the renderer.
fn time_renderer(app: &mut App) {
    use bevy::render::{Render, RenderApp, RenderSystems as R, ExtractSchedule, renderer::{RenderGraph, RenderGraphSystems as G}};
    let Some(r) = app.get_sub_app_mut(RenderApp) else { return };
    r.insert_resource(Marks { last: std::time::Instant::now(), spent: vec![] }).add_systems(ExtractSchedule, mark("draw: waiting for the game"));
    macro_rules! steps { ($($name:literal $a:ident $b:ident)*) => { r.add_systems(Render, ($(mark($name).after(R::$a).before(R::$b),)*)); } }
    steps! { "draw: copying over" ExtractCommands PrepareAssets "draw: assets" PrepareAssets PrepareMeshes "draw: meshes" PrepareMeshes CreateViews "draw: views" CreateViews Specialize "draw: specialise" Specialize PrepareViews
        "draw: prepare views" PrepareViews Queue "draw: queue" Queue PhaseSort "draw: sort" PhaseSort Prepare "draw: prepare" Prepare Render "draw: render" Render Cleanup }
    // What stays under "draw: render" is showing the picture.
    r.add_systems(RenderGraph, (mark("draw: writing it down").after(G::Render).before(G::Submit), mark("draw: handing it over").after(G::Submit).before(G::Finish)));
    r.add_systems(Render, (|w: &mut World| { let mut m = w.resource_mut::<Marks>(); m.mark("draw: cleanup"); let all = std::mem::take(&mut m.spent); let mut d = DRAWN.lock().unwrap(); for (n, t) in all { match d.iter_mut().find(|s| s.0 == n) { Some(s) => s.1 += t, None => d.push((n, t)) } } }).after(R::PostCleanup));
}
fn measure(mut p: ResMut<Pace>, time: Res<Time<Real>>, stage: Res<State<Stage>>, mut next: ResMut<NextState<Stage>>, mut setup: ResMut<Setup>, mut cameras: ResMut<Cameras>, store: Res<DiagnosticsStore>, window: Single<&Window>, mut marks: ResMut<Marks>, things: Query<(Has<Mesh3d>, &ViewVisibility)>, mut exit: MessageWriter<AppExit>) {
    let Some((name, start, view)) = p.places.get(p.at).cloned() else { exit.write(AppExit::Success); return };
    if !p.asked { if time.elapsed_secs() > 3.0 { setup.start = start; next.set(Stage::Loading); p.asked = true } return }
    if *stage.get() != Stage::Flying { return }
    if p.flying == 0.0 { cameras.view = view }
    p.flying += time.delta_secs(); if p.flying < SETTLE { marks.spent.clear(); DRAWN.lock().unwrap().clear(); crate::sample::forget(); return }
    p.frames.push(time.delta_secs() * 1000.0); if p.flying < SETTLE + MEASURE { return }
    let mut f = std::mem::take(&mut p.frames); f.sort_by(f32::total_cmp); let n = f.len(); let mean = f.iter().sum::<f32>() / n as f32; let slow = &f[n - (n / 100).max(1)..];
    println!("PACE {name}: {:.0} frames a second, slowest hundredth {:.0}, worst frame {:.0} ms, {} x {}", 1000.0 / mean, 1000.0 * slow.len() as f32 / slow.iter().sum::<f32>(), f[n - 1], window.physical_width(), window.physical_height());
    crate::sample::here(false); crate::sample::tell(); let mut spent = marks.spent.clone(); spent.extend(DRAWN.lock().unwrap().iter().copied()); spent.sort_by(|a, b| b.1.total_cmp(&a.1)); for (what, s) in &spent { println!("PACE   {:6.2} ms  {what}", s * 1000.0 / n as f64) }
    println!("PACE   {} meshes, {} in view, {} entities with a place", things.iter().filter(|t| t.0).count(), things.iter().filter(|t| t.0 && t.1.get()).count(), things.iter().count());
    let mut parts: Vec<_> = store.iter().filter(|d| d.path().as_str().starts_with("render/") && d.path().as_str().ends_with("elapsed_gpu")).filter_map(|d| Some((d.average()?, d.path().as_str()))).collect(); parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (ms, path) in parts.iter().take(12) { println!("PACE   {ms:6.2} ms  {path}") }
    p.at += 1; p.asked = false; p.flying = 0.0;
}
