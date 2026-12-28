//! Everything there is to hear. An aircraft's own sound file says what plays and when ([`effects`]); the [`mixer`] places it around the ears.
mod effects;
mod mixer;
pub mod voice;

use bevy::{math::DVec3, prelude::*};
use common::*;
use effects::{Effect, Source, Wish};
use fdm::{Node, Props, plist::Paths};
use kira::{backend::{Backend, DefaultBackend, Renderer}, sound::{PlaybackState, static_sound::StaticSoundHandle}};
use mixer::{CLEAR, Doppler, Heard, Mixer, Shelf, To, change, far_cutoff, over, reach};
use std::{collections::HashMap, path::{Path, PathBuf}};

pub struct SoundPlugin;
impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_non_send::<Speakers>().add_systems(Startup, open).add_systems(OnEnter(Stage::Flying), begin).add_systems(Update, play.in_set(Frame::View));
    }
}
/// Empty without a sound device, and while pictures are drawn without a window.
#[derive(Default)] struct Speakers(Option<Player<Output>>, /// They write to a [`Tape`].
    bool);
/// Put this in to have everything heard written here instead, frame by frame, for films: left and right by turns, [`Tape::RATE`] a second.
#[derive(Resource, Default)] pub struct Tape(pub Vec<f32>);
impl Tape { pub const RATE: u32 = 48_000; }
static TAPING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A loudspeaker, or a tape. The lock is there only because the engine wants to be able to share it.
enum Output { Speaker(DefaultBackend), Tape(std::sync::Mutex<Option<Renderer>>) }
impl Backend for Output {
    type Settings = (); type Error = ();
    fn setup(_: (), buffer: usize) -> Result<(Self, u32), ()> {
        if TAPING.load(std::sync::atomic::Ordering::Relaxed) { return Ok((Self::Tape(default()), Tape::RATE)) }
        DefaultBackend::setup(default(), buffer).map(|(b, rate)| (Self::Speaker(b), rate)).map_err(|_| ())
    }
    fn start(&mut self, renderer: Renderer) -> Result<(), ()> { match self { Self::Speaker(b) => b.start(renderer).map_err(|_| ()), Self::Tape(t) => { *t.get_mut().unwrap() = Some(renderer); Ok(()) } } }
}
fn open(mut speakers: NonSendMut<Speakers>, canvas: Option<Res<Canvas>>, tape: Option<Res<Tape>>) {
    if canvas.is_some() && tape.is_none() { return }
    speakers.1 = tape.is_some(); TAPING.store(tape.is_some(), std::sync::atomic::Ordering::Relaxed);
    speakers.0 = Player::new();
    if speakers.0.is_none() { warn!("No sound device was found; the simulator stays silent.") }
}
fn begin(mut speakers: NonSendMut<Speakers>) { if let Some(p) = &mut speakers.0 { p.age = 0.0 } }
fn play(mut speakers: NonSendMut<Speakers>, aircraft: Option<NonSend<fgsys::Aircraft>>, mut cues: MessageReader<Cue>, stage: Res<State<Stage>>, paused: Res<Paused>, flight: Res<Flight>, eye: Res<Eye>, settings: Res<Settings>, mut strikes: MessageReader<Strike>, time: Res<Time>, tape: Option<ResMut<Tape>>, traffic: Res<Traffic>, mut said: MessageReader<radio::Say>, (replay, canvas): (Res<Replay>, Option<Res<Canvas>>)) {
    // A video of a replay begins or is done: the sound goes elsewhere, and what was noted of the flight goes with it.
    if canvas.is_none() && speakers.1 != tape.is_some() {
        let notes: Vec<_> = speakers.0.take().map_or_else(Vec::new, |mut p| { p.hush(); p.voices.iter_mut().map(|v| std::mem::take(&mut v.notes)).collect() }); speakers.1 = tape.is_some(); TAPING.store(speakers.1, std::sync::atomic::Ordering::Relaxed); speakers.0 = Player::new();
        if let (Some(p), Some(a)) = (&mut speakers.0, &aircraft) && let Some(file) = a.sounds() { p.board(&a.props, &file, &a.paths); for (v, n) in p.voices.iter_mut().zip(notes) { v.notes = n } }
    }
    let Some(p) = &mut speakers.0 else { said.clear(); return cues.clear() };
    match &aircraft { None => p.leave(), Some(a) if a.is_added() => { p.leave(); if let Some(file) = a.sounds() { p.board(&a.props, &file, &a.paths) } } _ => {} }
    for s in said.read() { p.talk.want(s.voice, &s.spoken) }
    p.hear(&Scene { flying: *stage.get() == Stage::Flying, loading: *stage.get() == Stage::Loading, paused: if replay.on { !replay.playing } else { paused.0 }, replay: &replay, flight: &flight, eye: &eye, settings: &settings, others: &traffic.planes, strikes: &strikes.read().map(|s| s.0 as f64).collect::<Vec<_>>() }, time.delta_secs_f64().min(0.1));
    for c in cues.read() { p.cue(*c) }
    if let Some(mut tape) = tape && let Output::Tape(t) = p.mixer.manager.backend_mut() && let Some(r) = t.get_mut().unwrap() {
        let from = tape.0.len(); tape.0.resize(from + (time.delta_secs_f64() * Tape::RATE as f64).round() as usize * 2, 0.0); r.on_start_processing(); r.process(&mut tape.0[from..], 2);
    }
}

/// What the ears need to know about one frame.
struct Scene<'a> { replay: &'a Replay, others: &'a [Other], flying: bool, loading: bool, paused: bool, flight: &'a sim::Flight, eye: &'a Eye, settings: &'a Settings, /// How far away lightning struck since the last frame, metres.
    strikes: &'a [f64] }
struct Voice { effect: Effect, playing: Option<(StaticSoundHandle, Heard)>, notes: Notes }
/// How loud and how high an effect was, for a replay; a new beginning is marked.
#[derive(Default)] struct Notes { run: u32, of: Track<(f32, f32, bool)>, heard: f64 }
impl Notes {
    fn note(&mut self, r: &Replay, w: Wish) {
        if self.run != r.run { *self = Self { run: r.run, ..Default::default() } } let last = self.of.last().copied(); let quiet = last.is_none_or(|l| l.1.0 <= 0.0);
        match w { Wish::Silence => if !quiet { self.of.push(r.end, (0.0, 1.0, false)) }, Wish::Sound { volume, pitch, start } => { let (v, p) = (volume.max(1e-4) as f32, pitch as f32); if start || quiet || last.is_some_and(|l| r.end - l.0 > 0.07 && ((l.1.0 - v).abs() > 0.015 || (l.1.1 / p - 1.0).abs() > 0.004)) { self.of.push(r.end, (v, p, start || quiet)) } } }
        self.of.trim(r.from);
    }
    fn hear(&mut self, r: &Replay) -> Wish {
        let before = std::mem::replace(&mut self.heard, r.at); if self.run != r.run { return Wish::Silence } let Some((a, _)) = self.of.at(r.at) else { return Wish::Silence }; if a.1.0 <= 0.0 { return Wish::Silence }
        // Slow motion sounds deeper, but not as deep as it should.
        Wish::Sound { volume: a.1.0 as f64, pitch: a.1.1 as f64 * r.rate.powf(0.6), start: r.at > before && r.at - before < 1.0 && self.of.began(before, r.at, |n| n.2) }
    }
}
/// An airliner passing by: the whine of its engines and their roar, both recorded from afar.
#[derive(Default)] struct Passing { playing: [Option<(StaticSoundHandle, Heard)>; 2], doppler: Doppler, on_ground: bool }
impl Passing { fn hush(&mut self) { for p in &mut self.playing { if let Some((mut h, _)) = p.take() { h.stop(over(150)) } } } }
fn jet(n: usize) -> PathBuf { sim::root().join("assets-src/aircraft/x-a320/A320-family/Sounds").join(["SASA/CFM56B/external/cfm-idleDist.wav", "SASA/CFM56B/external/cfm-rumbleDist.wav", "Effects/tires-screech-asphalt.wav"][n]) }
struct Player<B: Backend> {
    mixer: Mixer<B>, shelf: Shelf, voices: Vec<Voice>,
    /// Seconds since this flight began.
    age: f64, doppler: Doppler, passing: HashMap<u32, Passing>,
    /// More than 1 when a door or window is open, for aircraft that tell.
    doors: Option<Node>,
    /// The aircraft brings its own recordings from inside, which are dull already.
    own_inside: bool,
    /// Seconds until a thunder arrives, and how loud it will be.
    thunders: Vec<(f64, f64)>, dice: u32, last_hover: std::time::Instant,
    /// What plays while a flight is loading: its file, and the sound once it was read.
    song: Option<(PathBuf, Option<StaticSoundHandle>)>,
    /// Controllers and ground crew.
    talk: voice::Talk,
}
/// In the first moments of a flight the systems are still settling, and switches jump to where they belong without a click.
const QUIET_START: f64 = 0.5;
fn cessna(name: &str) -> PathBuf { sim::root().join("assets-src/aircraft/c172p/Sounds").join(name) }
fn airbus(name: &str) -> PathBuf { sim::root().join("assets-src/aircraft/x-a320/A320-family/Sounds").join(name) }
fn own(name: &str) -> PathBuf { sim::root().join("assets/sound").join(name) }
const SONGS: [&str; 2] = ["music/horizons.ogg", "music/where-stars-fall.ogg"];
fn thunder(n: u32) -> PathBuf { sim::root().join(format!("assets-src/fgdata/Sounds/thunder{}.wav", 1 + n % 3)) }
/// Recording, loudness and speed.
fn recording(c: Cue) -> (PathBuf, f64, f64) {
    match c { Cue::Hover => (cessna("scroll.wav"), 0.25, 1.5), Cue::Click => (cessna("click.wav"), 0.7, 1.0), Cue::Open => (cessna("click2.wav"), 0.6, 1.1), Cue::Close => (cessna("click2.wav"), 0.5, 0.85), Cue::Shutter => (own("shutter.wav"), 0.8, 1.0), Cue::Notch => (airbus("SASA/A320_flaplever.wav"), 0.85, 1.3), Cue::Tooth => (airbus("Cockpit/knob.wav"), 0.22, 0.8) }
}
const CUES: [Cue; 7] = [Cue::Notch, Cue::Tooth, Cue::Hover, Cue::Click, Cue::Open, Cue::Close, Cue::Shutter];

impl<B: Backend> Player<B> where B::Settings: Default {
    fn new() -> Option<Self> {
        let mut shelf = Shelf::default(); shelf.fetch(CUES.map(|c| recording(c).0).into_iter().chain((0..3).map(thunder)).filter(|f| f.is_file()));
        Some(Self { mixer: Mixer::new()?, shelf, voices: vec![], age: 0.0, doppler: Doppler::default(), passing: HashMap::new(), doors: None, own_inside: false, thunders: vec![], dice: 0x2545_F491, last_hover: std::time::Instant::now(), song: None, talk: default() })
    }
}
impl<B: Backend> Player<B> {
    /// Takes on an aircraft's sounds.
    fn board(&mut self, props: &Props, file: &Path, paths: &Paths) {
        let (mut effects, mut problems) = effects::read(props, file, paths);
        let (extra, more) = effects::read(props, &own("surroundings.xml"), paths);
        problems.extend(more); effects.extend(extra.into_iter().filter(|x| !effects.iter().any(|e| e.name == x.name)).collect::<Vec<_>>());
        for p in problems { debug!("Sound: {p}") }
        let always: Vec<_> = CUES.map(|c| recording(c).0).into_iter().chain((0..3).map(thunder)).collect();
        let always: Vec<_> = always.into_iter().chain((0..3).map(jet)).collect(); self.shelf.keep(|f| always.contains(f) || effects.iter().any(|e| e.file == *f));
        self.shelf.fetch(effects.iter().map(|e| e.file.clone()));
        self.own_inside = effects.iter().any(|e| e.source == Source::Engine && e.file.file_stem().is_some_and(|s| { let s = s.to_string_lossy(); s.ends_with("-int") || s.ends_with("internal") }));
        self.doors = props.find("/sim/model/c172p/sound/volume-boost-doors");
        self.voices = effects.into_iter().map(|effect| Voice { effect, playing: None, notes: Notes::default() }).collect(); self.age = 0.0;
    }
    /// Aircraft of others.
    fn pass(&mut self, s: &Scene, dt: f64) {
        self.passing.retain(|id, p| { let there = s.others.iter().any(|o| o.id == *id && o.awake); if !there { p.hush() } there }); if s.others.is_empty() { return } self.shelf.fetch((0..3).map(jet).filter(|f| f.is_file()));
        for o in s.others.iter().filter(|o| o.awake) {
            let p = self.passing.entry(o.id).or_insert_with(|| Passing { on_ground: o.on_ground, ..Default::default() }); let away = o.pos.distance(s.eye.pos); let doppler = p.doppler.step(away, dt, s.eye.cut); let power = o.power as f64; let wall = if s.eye.inside { 0.3 } else { 1.0 };
            for (n, (near, far, gain, rate)) in [(45.0, 2_600.0, 0.55 + 0.35 * power, 0.88 + 0.35 * power), (110.0, 9_000.0, 0.9 * power * power, 0.85 + 0.2 * power)].into_iter().enumerate() {
                // What is too quiet to hear is not played.
                let heard = reach(o.pos, near, far, s.eye.pos, s.eye.rot).map(|(g, pan)| Heard { gain: gain * g * wall * ((far - away) / (far * 0.2)).clamp(0.0, 1.0), rate: rate * doppler, pan }).filter(|h| h.gain > 0.004);
                match (heard, &mut p.playing[n]) { (None, playing) => if let Some((mut h, _)) = playing.take() { h.stop(over(200)) }, (Some(now), Some((h, was))) => change(h, was, now), (Some(now), playing) => *playing = self.shelf.get(&jet(n)).and_then(|d| self.mixer.play(To::Aircraft(Source::Outside), d, true, now)).map(|h| (h, now)) }
            }
            if o.on_ground && !p.on_ground && let Some((g, pan)) = reach(o.pos, 40.0, 2_500.0, s.eye.pos, s.eye.rot) && let Some(d) = self.shelf.get(&jet(2)) { self.mixer.play(To::Aircraft(Source::Outside), d, false, Heard { gain: 0.8 * g * wall, rate: 0.9, pan }); }
            p.on_ground = o.on_ground;
        }
    }
    /// Begins with the loading page and dies away as the flight begins.
    fn music(&mut self, on: bool) {
        if !on { if let Some((file, sound)) = self.song.take() { if let Some(mut h) = sound { h.stop(over(2_500)) } self.shelf.keep(|f| *f != file) } return }
        if self.song.is_none() { let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as usize); let file = own(SONGS[now % SONGS.len()]); if !file.is_file() { return } self.song = Some((file, None)) }
        let Some((file, sound)) = &mut self.song else { return }; if sound.is_some() { return }
        // An aircraft that comes aboard clears the shelf of what it does not know.
        self.shelf.fetch([file.clone()]); if let Some(d) = self.shelf.get(file) { *sound = self.mixer.play(To::Music, d, true, Heard { gain: 1.0, rate: 1.0, pan: 0.0 }) }
    }
    fn hush(&mut self) { for p in self.passing.values_mut() { p.hush() } self.passing.clear(); for v in &mut self.voices { if let Some((mut h, _)) = v.playing.take() { h.stop(over(120)) } } }
    fn leave(&mut self) { if !self.voices.is_empty() { self.hush(); self.voices.clear(); self.doors = None } }
    fn random(&mut self) -> f64 { let d = &mut self.dice; *d ^= *d << 13; *d ^= *d >> 17; *d ^= *d << 5; *d as f64 / u32::MAX as f64 }

    fn hear(&mut self, s: &Scene, dt: f64) {
        self.shelf.update();
        // Loudness is felt as roughly the square of the setting.
        let loud = |v: f32| (v as f64).clamp(0.0, 1.0).powi(2);
        self.mixer.master(loud(s.settings.volume)); self.mixer.set(To::Interface, loud(s.settings.interface_volume), CLEAR); self.mixer.set(To::Music, loud(s.settings.music_volume), CLEAR); self.mixer.set(To::Radio, loud(s.settings.radio_volume), CLEAR); self.music(s.loading);
        if !s.flying { self.hush(); self.talk.hush(); self.thunders.clear(); self.mixer.pause(false); return }
        self.mixer.pause(s.paused);
        let distance = (s.flight.pos - s.eye.pos).length();
        let doppler = self.doppler.step(distance, dt, s.eye.cut || s.paused || s.eye.inside);
        if s.paused { return }
        let open = self.doors.as_ref().map_or(0.0, |d| ((d.get() - 1.0) / 0.35).clamp(0.0, 1.0));
        // Walls let low tones through; an open window lets in the rest.
        let through = |closed: f64| closed * (CLEAR / closed).powf(open);
        let (engine, around, cabin) = if s.eye.inside { (if self.own_inside { CLEAR } else { through(2600.0) }, through(6000.0), CLEAR) } else { let c = far_cutoff(distance); (c, c, c.min(1800.0)) };
        // Whoever speaks is heard above the engine.
        if s.replay.on { self.talk.hush() } self.talk.step(dt, &mut self.mixer); let under = 1.0 - 0.75 * self.talk.dip * loud(s.settings.radio_volume).min(1.0);
        self.mixer.set(To::Aircraft(Source::Engine), under * loud(s.settings.engine_volume), engine);
        self.mixer.set(To::Aircraft(Source::Outside), under * loud(s.settings.outside_volume), around);
        self.mixer.set(To::Aircraft(Source::Cabin), if s.eye.inside { 1.0 } else { 0.15 }, cabin);

        self.age += dt; self.pass(s, dt);
        for v in &mut self.voices {
            if self.age < QUIET_START && !s.replay.on { v.effect.settle(); continue }
            let running = v.playing.as_ref().is_some_and(|(h, _)| h.state() != PlaybackState::Stopped);
            let place: DVec3 = s.flight.pos + s.flight.rot * v.effect.place;
            let wish = if s.replay.on { v.notes.hear(s.replay) } else { let w = v.effect.step(dt, running); v.notes.note(s.replay, w); w };
            let heard = match wish { Wish::Silence => None, Wish::Sound { volume, pitch, start } => reach(place, v.effect.near, v.effect.far, s.eye.pos, s.eye.rot).map(|(gain, pan)| (Heard { gain: volume * gain, rate: pitch * doppler, pan }, start)) };
            match (heard, &mut v.playing) {
                (None, playing) => if let Some((mut h, _)) = playing.take() { h.stop(over(60)) }
                (Some((now, _)), Some((h, was))) if running => change(h, was, now),
                // A loop that could not begin because it was too far away or still loading begins now; a single sound has had its moment.
                (Some((now, start)), playing) if start || v.effect.looped() => *playing = self.shelf.get(&v.effect.file).and_then(|d| self.mixer.play(To::Aircraft(v.effect.source), d, v.effect.looped(), now)).map(|h| (h, now)),
                _ => v.playing = None,
            }
        }
        // Sound takes three seconds for a kilometre.
        self.thunders.extend(s.strikes.iter().map(|away| (away / 340.0, (900.0 / away).sqrt().clamp(0.12, 0.85))));
        for t in &mut self.thunders { t.0 -= dt }
        while let Some(i) = self.thunders.iter().position(|t| t.0 <= 0.0) {
            let (_, gain) = self.thunders.swap_remove(i); let (which, rate, pan) = ((self.random() * 3.0) as u32, 0.75 + 0.35 * gain, self.random() - 0.5);
            if let Some(d) = self.shelf.get(&thunder(which)) { self.mixer.play(To::Aircraft(Source::Outside), d, false, Heard { gain, rate, pan }); }
        }
    }
    fn cue(&mut self, c: Cue) {
        // Sweeping over a list would otherwise rattle.
        if matches!(c, Cue::Hover) { if self.last_hover.elapsed().as_millis() < 45 { return } self.last_hover = std::time::Instant::now() }
        let (file, gain, rate) = recording(c);
        if let Some(d) = self.shelf.get(&file) { self.mixer.play(To::Interface, d, false, Heard { gain, rate, pan: 0.0 }); }
    }
}

#[cfg(test)]
mod tests;
