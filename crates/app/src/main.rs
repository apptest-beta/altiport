//! Altiport: a flight simulator over France and the Netherlands. This program joins the parts; docs/PLAN.md explains them.
//!   altiport                    play
//!   altiport --pictures [name]  draw the whole simulator without a window and save pictures to shots/tour
//!   altiport --film [name]      fly the scenes of film.rs and save them as videos with sound to shots/film
//!   altiport --fly [LFLP 22]    start on that runway at once, engine running
//!   altiport --pace             measure the frame rate in the real window (see pace.rs)
//!   altiport --trial            try the replay and its videos with the window hidden (see trial.rs)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)] mod crash;
mod computer;
mod film;
mod flight;
mod pace;
mod sample;
mod replay;
mod tour;
mod trial;

use bevy::{prelude::*, window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowResolution}};
use common::*;

/// Every part of the simulator, with or without a window.
fn parts(app: &mut App) {
    app.add_plugins((sky::SkyPlugin, terrain::TerrainPlugin, scenery::SceneryPlugin, planeview::PlaneViewPlugin, pilot::PilotSeatPlugin, sound::SoundPlugin, ui::InterfacePlugin, flight::FlightPlugin, atc::AtcPlugin)); replay::plug(app);
}
fn main() -> AppExit {
    #[cfg(windows)] crash::watch();
    // A window without a console has nowhere to print, so the reason for a crash goes into a file.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| { let _ = std::fs::write(sim::root().join("data/last-crash.txt"), format!("{info}\n\n{}", std::backtrace::Backtrace::force_capture())); previous(info) }));
    // `--in nl` anywhere begins in the Netherlands; for pictures and measurements.
    let mut args: Vec<String> = std::env::args().skip(1).collect(); if let Some(k) = args.iter().position(|a| a == "--in") { if args.get(k + 1).is_some_and(|c| c == "nl") { geo::rehome(52.3, 4.9); } args.drain(k..(k + 2).min(args.len())); }
    if args.first().is_some_and(|a| a == "--pictures") { tour::run(args.get(1).cloned()); return AppExit::Success }
    if args.first().is_some_and(|a| a == "--film") { film::run(args.get(1).cloned()); return AppExit::Success }
    let pace = args.first().is_some_and(|a| a == "--pace"); let trial = args.first().is_some_and(|a| a == "--trial"); let mut settings = Settings::load(); if pace { settings = pace::settings(settings) }
    let window = Window { title: "Altiport".into(), resolution: WindowResolution::new(1600, 900), present_mode: present(&settings), mode: if trial { WindowMode::Windowed } else { mode(&settings) }, visible: !trial && std::env::var_os("HIDDEN").is_none(), ..default() };
    let mut app = App::new();
    app.add_plugins(engine().set(WindowPlugin { primary_window: Some(window), ..default() })).add_plugins(CommonPlugin);
    parts(&mut app);
    // The measuring run has its own settings, which must not end up in the pilot's file.
    if pace { app.insert_resource(settings); pace::add(&mut app); return app.add_systems(Update, apply_settings.run_if(resource_changed::<Settings>)).run() }
    if trial { trial::add(&mut app); return app.run() }
    if args.first().is_some_and(|a| a == "--fly") {
        let (airport, runway) = (args.get(1).cloned().unwrap_or("LFLP".into()), args.get(2).cloned().unwrap_or("22".into()));
        // The menu needs a few frames to set itself up first.
        app.add_systems(Update, move |mut n: Local<u32>, mut setup: ResMut<Setup>, mut next: ResMut<NextState<Stage>>| { *n += 1; if *n == 5 { setup.start = Start::Runway { airport: airport.clone(), runway: runway.clone() }; next.set(Stage::Loading) } });
    }
    let end = app.add_systems(Update, apply_settings.run_if(resource_changed::<Settings>)).add_systems(Last, keep_settings).run();
    end
}
fn present(s: &Settings) -> PresentMode { match std::env::var("PRESENT").as_deref() { Ok("mailbox") => return PresentMode::Mailbox, Ok("fifo") => return PresentMode::Fifo, _ => {} } if s.vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync } }
fn mode(s: &Settings) -> WindowMode { if s.fullscreen { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed } }
fn apply_settings(settings: Res<Settings>, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    if window.present_mode != present(&settings) { window.present_mode = present(&settings) }
    if window.mode != mode(&settings) { window.mode = mode(&settings) }
}
/// Writes the choices down once they have stopped changing, not on every frame of a slider being dragged, and before the program closes.
fn keep_settings(settings: Res<Settings>, time: Res<Time<Real>>, closing: MessageReader<AppExit>, mut waiting: Local<Option<f32>>) {
    if settings.is_changed() && !settings.is_added() { *waiting = Some(0.6) }
    let Some(left) = &mut *waiting else { return }; *left -= time.delta_secs();
    if *left <= 0.0 || !closing.is_empty() { settings.save(); *waiting = None }
}
