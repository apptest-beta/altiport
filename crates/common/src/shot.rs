//! Pictures without a window, for judging work by eye. An example makes an [`app`], adds its plugins, and hands [`run`] a list of
//! [`Snap`]s; every picture lands in `shots/<name>.png` and the program ends by itself. One run can take many pictures.
use crate::*;
use bevy::{app::ScheduleRunnerPlugin, diagnostic::DiagnosticsStore, render::{RenderPlugin, diagnostic::RenderDiagnosticsPlugin, render_resource::{TextureFormat, TextureUsages}, view::screenshot::{Screenshot, save_to_disk}}, time::TimeUpdateStrategy, window::ExitCondition, winit::WinitPlugin};
use std::time::{Duration, Instant};

type Set = Box<dyn FnMut(&mut World) + Send + Sync>;
type Ready = Box<dyn FnMut(&mut World) -> bool + Send + Sync>;
pub struct Snap { name: String, set: Set, ready: Option<Ready>, settle: u32, patience: u64 }
impl Snap {
    /// `set` arranges the scene (put the camera somewhere, change the clock), then 30 frames pass before the picture.
    pub fn new(name: impl Into<String>, set: impl FnMut(&mut World) + Send + Sync + 'static) -> Self { Self { name: name.into(), set: Box::new(set), ready: None, settle: 30, patience: 60 } }
    /// First wait, for at most 60 seconds (or [`Self::within`]), until this holds: ground loaded, model loaded…
    pub fn when(mut self, ready: impl FnMut(&mut World) -> bool + Send + Sync + 'static) -> Self { self.ready = Some(Box::new(ready)); self }
    pub fn name(&self) -> &str { &self.name }
    pub fn within(mut self, seconds: u64) -> Self { self.patience = seconds; self }
    pub fn settle(mut self, frames: u32) -> Self { self.settle = frames; self }
}
/// Everything a windowless picture needs, with `CommonPlugin` already in. Each frame counts as 1/60 s.
pub fn app(width: u32, height: u32) -> App {
    let mut app = App::new();
    app.add_plugins(engine()
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .set(RenderPlugin { synchronous_pipeline_compilation: true, ..renderer() })
        .disable::<WinitPlugin>())
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(16_667)));
    let mut image = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let canvas = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.insert_resource(Canvas(canvas)).add_plugins((CommonPlugin, RenderDiagnosticsPlugin));
    app
}
/// Puts the camera at a place, looking along a heading and pitch.
pub fn look(world: &mut World, lat: f64, lon: f64, alt_m: f64, heading: f64, pitch: f64, fov: f32) {
    *world.resource_mut::<Eye>() = Eye { pos: geo::to_map(lat, lon, alt_m), rot: geo::attitude(lat, lon, heading, pitch, 0.0), fov, inside: false, cut: true };
}
/// `rest` is a pause after every frame, which the queue asks for (ALTIPORT_GENTLE, milliseconds) while the player is in a game.
#[derive(Resource)] struct Roll { snaps: Vec<Snap>, step: Step, since: Instant, frames: u32, rest: Duration }
enum Step { Set, Wait, Settle, Save(Entity) }
pub fn run(mut app: App, snaps: Vec<Snap>) {
    let mut snaps = snaps; snaps.reverse();
    let rest = Duration::from_millis(std::env::var("ALTIPORT_GENTLE").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
    app.insert_resource(Roll { snaps, step: Step::Set, since: Instant::now(), frames: 0, rest }).add_systems(Last, roll.after(settle_eye)).run();
}
fn roll(world: &mut World) {
    let Some(mut r) = world.remove_resource::<Roll>() else { return };
    r.frames += 1;
    match r.step {
        Step::Set => match r.snaps.last_mut() {
            None => { world.write_message(AppExit::Success); }
            Some(s) => { (s.set)(world); r.step = Step::Wait; r.since = Instant::now(); r.frames = 0 }
        },
        Step::Wait => {
            let s = r.snaps.last_mut().unwrap(); let ready = s.ready.as_mut().is_none_or(|f| f(world)); let late = r.since.elapsed() > Duration::from_secs(s.patience);
            if late && !ready { println!("{}: not ready after {} s, taking the picture anyway", s.name, s.patience) }
            if ready || late { r.step = Step::Settle; r.since = Instant::now(); r.frames = 0 } else { std::thread::sleep(Duration::from_millis(4)) }
        }
        Step::Settle => if r.frames >= r.snaps.last().unwrap().settle {
            let s = r.snaps.last().unwrap(); println!("{}: {:.1} ms a frame on the processor side", s.name, r.since.elapsed().saturating_sub(r.rest * r.frames).as_secs_f64() * 1000.0 / r.frames as f64);
            // What each render pass costs on the graphics card, dearest first.
            let mut passes: Vec<_> = world.resource::<DiagnosticsStore>().iter().filter_map(|d| Some((d.path().as_str().strip_suffix("/elapsed_gpu")?.trim_start_matches("render/").to_string(), d.smoothed()?))).collect();
            passes.sort_by(|a, b| b.1.total_cmp(&a.1)); println!("  graphics card: {}", passes.iter().filter(|p| p.1 > 0.02).take(14).map(|p| format!("{} {:.2}", p.0, p.1)).collect::<Vec<_>>().join(", "));
            let path = sim::root().join("shots").join(format!("{}.png", s.name)); if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
            let canvas = world.resource::<Canvas>().0.clone(); r.step = Step::Save(world.spawn(Screenshot::image(canvas)).observe(save_to_disk(path)).id()); r.since = Instant::now();
        },
        // The engine removes the request once the picture is written.
        Step::Save(e) => if world.get_entity(e).is_err() { r.snaps.pop(); r.step = Step::Set } else if r.since.elapsed() > Duration::from_secs(20) { println!("the picture never arrived"); world.write_message(AppExit::error()); },
    }
    std::thread::sleep(r.rest);
    world.insert_resource(r);
}
