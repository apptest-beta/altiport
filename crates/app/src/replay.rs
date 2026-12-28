//! Watching the flight again: keeps how the aircraft moved, shows it, and makes videos of it from the window.
use bevy::{prelude::*, render::{render_resource::TextureFormat, view::screenshot::{Screenshot, ScreenshotCaptured}}, time::TimeUpdateStrategy};
use common::*;
use std::{collections::BTreeMap, io::Write, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Arc, atomic::{AtomicU64, Ordering::Relaxed}, mpsc::{Receiver, Sender, channel}}, time::{Duration, Instant}};

/// How the aircraft moved.
#[derive(Resource, Default)] pub struct Flown { run: u32, tape: Track<sim::Flight>, shown: bool }
impl Flown {
    pub fn note(&mut self, r: &Replay, f: &sim::Flight) {
        if self.run != r.run { *self = Self { run: r.run, ..default() } }
        if self.tape.last().is_some_and(|l| r.end - l.0 < 1.0 / 30.0 - 1e-6) { return } self.tape.push(r.end, f.clone()); self.tape.trim(r.from);
    }
    /// Puts the past or, afterwards, the present into `f`; false if there is nothing to do.
    pub fn show(&mut self, r: &Replay, f: &mut sim::Flight) -> bool {
        if !r.on { if !std::mem::take(&mut self.shown) { return false } if let Some(l) = self.tape.last() { *f = l.1.clone() } return true }
        if self.run != r.run || self.tape.0.is_empty() { return true }
        if !self.shown { self.shown = true; self.tape.push(r.end + 1e-6, f.clone()) }
        *f = match self.tape.at(r.at) { None => self.tape.0[0].1.clone(), Some((a, None)) => a.1.clone(), Some((a, Some(b))) => between(&a.1, &b.1, (b.0 - a.0).max(1e-6), ((r.at - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0)) }; true
    }
}
/// The map frame has moved.
pub fn turn(m: On<Moved>, mut f: ResMut<Flown>) { for (_, f) in &mut f.tape.0 { f.pos = m.turn.point(f.pos); f.rot = m.turn.rot * f.rot; f.vel = m.turn.rot * f.vel } }
fn between(a: &sim::Flight, b: &sim::Flight, dt: f64, u: f64) -> sim::Flight {
    // Put somewhere else in the meantime.
    if a.pos.distance(b.pos) > 60.0 + a.vel.length().max(b.vel.length()) * dt * 2.0 { return if u < 0.5 { a.clone() } else { b.clone() } }
    let mix = |x: f64, y: f64| x + (y - x) * u; let round = |x: f64, y: f64| { let d = (y - x + 180.0).rem_euclid(360.0) - 180.0; (x + d * u).rem_euclid(360.0) };
    let (u2, u3) = (u * u, u * u * u); let pos = a.pos * (2.0 * u3 - 3.0 * u2 + 1.0) + a.vel * dt * (u3 - 2.0 * u2 + u) + b.pos * (3.0 * u2 - 2.0 * u3) + b.vel * dt * (u3 - u2);
    sim::Flight { pos, rot: a.rot.slerp(b.rot, u), vel: a.vel.lerp(b.vel, u), spin: a.spin.lerp(b.spin, u), g: a.g.lerp(b.g, u), lat: mix(a.lat, b.lat), lon: mix(a.lon, b.lon), alt_ft: mix(a.alt_ft, b.alt_ft), agl_ft: mix(a.agl_ft, b.agl_ft),
        heading: round(a.heading, b.heading), heading_mag: round(a.heading_mag, b.heading_mag), track: round(a.track, b.track), pitch: mix(a.pitch, b.pitch), roll: mix(a.roll, b.roll),
        ias_kt: mix(a.ias_kt, b.ias_kt), tas_kt: mix(a.tas_kt, b.tas_kt), gs_kt: mix(a.gs_kt, b.gs_kt), vs_fpm: mix(a.vs_fpm, b.vs_fpm), throttle: mix(a.throttle, b.throttle), ..a.clone() }
}

const FPS: u32 = 60;
struct Shot { n: u64, size: (u32, u32), bgr: bool, data: Vec<u8> }
enum Bit { Shot(Shot), Sound(Vec<f32>) }
/// A video being made. The game's clock goes by the video's while it lasts, so that every picture is there however long it takes to draw.
#[derive(Resource)] struct Saving { until: f64, wait: u32, since: Instant, send: Option<Sender<Bit>>, asked: u64, came: Arc<AtomicU64>, written: Arc<AtomicU64>, done: std::sync::Mutex<Receiver<Result<PathBuf, String>>>, closing: Option<Instant> }

pub fn plug(app: &mut App) { app.init_resource::<Flown>().add_observer(turn).add_systems(Last, save); }

fn save(world: &mut World) {
    if let Some(long) = world.resource_mut::<Replay>().save.take() && !world.contains_resource::<Saving>() && world.resource::<Replay>().on {
        let (send, take) = channel(); let (say, done) = channel(); let (came, written) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0))); let count = written.clone();
        std::thread::spawn(move || { let _ = say.send(keep(take, &folder(), &count)); });
        let mut r = world.resource_mut::<Replay>(); r.saving = true; r.stop = false; r.playing = false; if r.end - r.at < 1.0 { r.rewind(); r.playing = false } let until = (r.at + long).min(r.end);
        world.insert_resource(Saving { until, wait: 45, since: Instant::now(), send: Some(send), asked: 0, came, written, done: std::sync::Mutex::new(done), closing: None });
        world.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos(1_000_000_000 / FPS as u64))); world.insert_resource(Bare); world.insert_resource(sound::Tape::default()); return
    }
    let Some(mut s) = world.remove_resource::<Saving>() else { return };
    let heard = world.get_resource_mut::<sound::Tape>().map(|mut t| std::mem::take(&mut t.0)).unwrap_or_default();
    if s.closing.is_none() {
        // The page has to go, and the sounds have to be read, before the first picture.
        if s.wait > 0 || s.since.elapsed() < Duration::from_millis(1500) { s.wait = s.wait.saturating_sub(1); if s.wait == 0 { std::thread::sleep(Duration::from_millis(8)) } world.insert_resource(s); return }
        let mut r = world.resource_mut::<Replay>(); let over = r.stop || !r.on || r.at >= s.until - 1e-6;
        if !over {
            r.playing = true; let send = s.send.clone().unwrap(); if s.asked > 0 { let _ = send.send(Bit::Sound(heard)); }
            let n = s.asked; s.asked += 1; let came = s.came.clone();
            world.spawn(Screenshot::primary_window()).observe(move |shot: On<ScreenshotCaptured>| { let i = &shot.image; let bgr = matches!(i.texture_descriptor.format, TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb); came.fetch_add(1, Relaxed); let _ = send.send(Bit::Shot(Shot { n, size: (i.width(), i.height()), bgr, data: i.data.clone().unwrap_or_default() })); });
            // Pictures that wait to be written fill the memory.
            let t = Instant::now(); while s.came.load(Relaxed).saturating_sub(s.written.load(Relaxed)) > 10 && t.elapsed() < Duration::from_secs(5) { std::thread::sleep(Duration::from_millis(1)) }
        } else {
            r.playing = false; r.saving = false; r.stop = false; s.closing = Some(Instant::now());
            world.insert_resource(TimeUpdateStrategy::Automatic); world.remove_resource::<Bare>(); world.remove_resource::<sound::Tape>();
        }
        world.insert_resource(s); return
    }
    if s.came.load(Relaxed) >= s.asked || s.closing.unwrap().elapsed() > Duration::from_secs(4) { s.send = None }
    let result = s.done.lock().unwrap().try_recv();
    match result {
        Ok(Ok(file)) => { info!("video saved: {}", file.display()); world.write_message(Notice(format!("Video saved in Videos, Altiport: {}", file.file_name().unwrap_or_default().to_string_lossy()))); }
        Ok(Err(e)) => { warn!("video: {e}"); world.write_message(Notice(format!("The video could not be saved: {e}"))); }
        Err(std::sync::mpsc::TryRecvError::Disconnected) => { world.write_message(Notice("The video could not be saved.".into())); }
        Err(_) => { world.insert_resource(s); }
    }
}
fn folder() -> PathBuf { std::env::var_os("USERPROFILE").map_or_else(|| sim::root().join("shots"), |p| PathBuf::from(p).join("Videos")).join("Altiport") }
fn quiet(name: &str) -> Command { let mut c = Command::new(name); c.args(["-v", "error", "-y"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()); #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } c }
/// Writes pictures and sound down as they come, and joins them at the end.
fn keep(take: Receiver<Bit>, to: &Path, written: &AtomicU64) -> Result<PathBuf, String> {
    let words = |e: std::io::Error| e.to_string(); std::fs::create_dir_all(to).map_err(words)?; let file = (1..).map(|n| to.join(format!("Replay {n}.mp4"))).find(|f| !f.exists()).unwrap();
    let (mute, raw) = (file.with_extension("mute.mp4"), file.with_extension("f32")); let tidy = || for f in [&mute, &raw] { let _ = std::fs::remove_file(f); };
    // The graphics card writes videos fastest, if it has one of these left.
    let fast = quiet("ffmpeg").args(["-f", "lavfi", "-i", "color=s=640x360:d=0.1", "-c:v", "h264_nvenc", "-f", "null", "-"]).status().map_err(|_| "the program ffmpeg is missing".to_string())?.success();
    let mut pipe = None; let mut size = (0, 0); let mut early: BTreeMap<u64, Shot> = BTreeMap::new(); let mut next = 0; let mut sound = std::io::BufWriter::new(std::fs::File::create(&raw).map_err(words)?);
    let mut put = |s: Shot, pipe: &mut Option<std::process::Child>| -> Result<(), String> {
        if pipe.is_none() {
            size = s.size; let mut c = quiet("ffmpeg"); c.args(["-f", "rawvideo", "-pix_fmt", if s.bgr { "bgra" } else { "rgba" }, "-s", &format!("{}x{}", size.0, size.1), "-r", &FPS.to_string(), "-i", "-", "-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2,scale=out_color_matrix=bt709"]);
            if fast { c.args(["-c:v", "h264_nvenc", "-preset", "p5", "-rc", "vbr", "-cq", "18", "-b:v", "0"]); } else { c.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18"]); }
            *pipe = Some(c.args(["-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709"]).arg(&mute).stdin(Stdio::piped()).spawn().map_err(words)?);
        }
        // The window changed its size on the way.
        if s.size != size || s.data.len() != (size.0 * size.1 * 4) as usize { return Ok(()) }
        pipe.as_mut().unwrap().stdin.as_mut().unwrap().write_all(&s.data).map_err(words)
    };
    for b in take { match b {
        Bit::Sound(v) => for x in v { sound.write_all(&x.to_le_bytes()).map_err(words)? },
        Bit::Shot(s) => { early.insert(s.n, s); while let Some(s) = early.remove(&next) { next += 1; let r = put(s, &mut pipe); written.fetch_add(1, Relaxed); if let Err(e) = r { tidy(); return Err(e) } } }
    } }
    sound.flush().map_err(words)?; drop(sound); let Some(mut p) = pipe else { tidy(); return Err("no picture came".into()) }; drop(p.stdin.take()); if !p.wait().map_err(words)?.success() { tidy(); return Err("the pictures could not be written".into()) }
    let ok = quiet("ffmpeg").arg("-i").arg(&mute).args(["-f", "f32le", "-ar", &sound::Tape::RATE.to_string(), "-ac", "2", "-i"]).arg(&raw).args(["-c:v", "copy", "-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart"]).arg(&file).status().is_ok_and(|s| s.success());
    if !ok { let _ = std::fs::remove_file(&file); std::fs::rename(&mute, &file).map_err(words)? } tidy(); Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{DQuat, DVec3};
    /// A steady turn is watched again at a hundredth of its speed without a jerk, and the present comes back.
    #[test] fn the_past_is_smooth_and_the_present_returns() {
        let fly = |t: f64| { let a = t * 0.2; sim::Flight { pos: DVec3::new(300.0 * a.sin(), t, -300.0 * a.cos()), vel: DVec3::new(60.0 * a.cos(), 1.0, 60.0 * a.sin()), rot: DQuat::from_rotation_y(-a), heading: (358.0 + a.to_degrees()).rem_euclid(360.0), ..default() } };
        let (mut r, mut f) = (Replay::default(), Flown::default()); for _ in 0..600 { r.wind(1.0 / 60.0, false); f.note(&r, &fly(r.end)) } let present = fly(99.0); let mut now = present.clone();
        r.open(); r.at = 1.0; let mut last: Option<DVec3> = None; for _ in 0..500 { r.at += 0.0002; assert!(f.show(&r, &mut now)); assert!(now.pos.distance(fly(r.at).pos) < 0.01, "{}", now.pos.distance(fly(r.at).pos)); if let Some(l) = last { let d = now.pos.distance(l); assert!((d - 0.012).abs() < 0.002, "{d}") } last = Some(now.pos) }
        r.close(); assert!(f.show(&r, &mut now)); assert_eq!(now.pos, present.pos); assert!(!f.show(&r, &mut now));
    }
    /// Pictures that come out of order, with sound, end up as a video. Needs ffmpeg.
    #[test] fn a_video_is_written() {
        let to = std::env::temp_dir().join("altiport-video-test"); let _ = std::fs::remove_dir_all(&to); let (send, take) = channel(); let count = AtomicU64::new(0);
        for n in [1u64, 0, 2, 4, 3, 5, 6, 7, 8, 9] { send.send(Bit::Shot(Shot { n, size: (321, 180), bgr: true, data: vec![(n * 20) as u8; 321 * 180 * 4] })).unwrap(); send.send(Bit::Sound(vec![0.1; 1600])).unwrap() } drop(send);
        let f = keep(take, &to, &count).unwrap(); assert!(f.ends_with("Replay 1.mp4") && std::fs::metadata(&f).unwrap().len() > 1000); assert_eq!((count.load(Relaxed), std::fs::read_dir(&to).unwrap().count()), (10, 1)); let _ = std::fs::remove_dir_all(&to);
    }
}
