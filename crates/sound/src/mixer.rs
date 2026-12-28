//! Plays recordings: six groups with their own loudness and dullness, and the arithmetic of hearing from a distance.
use crate::effects::Source;
use bevy::math::{DQuat, DVec3};
use kira::{AudioManager, AudioManagerSettings, Decibels, Easing, Tween, backend::Backend, effect::{compressor::CompressorBuilder, filter::{FilterBuilder, FilterHandle}}, sound::static_sound::{StaticSoundData, StaticSoundHandle}, track::{MainTrackBuilder, TrackBuilder, TrackHandle}};
use std::{collections::HashMap, path::PathBuf, sync::mpsc::{Receiver, Sender, channel}, time::Duration};

pub fn over(ms: u64) -> Tween { Tween { duration: Duration::from_millis(ms), easing: Easing::Linear, ..Default::default() } }
fn decibels(gain: f64) -> Decibels { if gain < 0.001 { Decibels::SILENCE } else { Decibels((20.0 * gain.log10()) as f32) } }

/// Above this the filters let everything through that matters.
pub const CLEAR: f64 = 16000.0;
struct Group { track: TrackHandle, filter: FilterHandle, gain: f64, cutoff: f64 }
impl Group {
    fn set(&mut self, gain: f64, cutoff: f64) {
        if (gain - self.gain).abs() > 1e-3 { self.gain = gain; self.track.set_volume(decibels(gain), over(60)) }
        if (cutoff / self.cutoff).ln().abs() > 0.01 { self.cutoff = cutoff; self.filter.set_cutoff(cutoff, over(60)) }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To { Aircraft(Source), Interface, Music, /// Controllers and ground crew.
    Radio }
pub struct Mixer<B: Backend> { pub manager: AudioManager<B>, groups: [Group; 6], master: f64, paused: bool }
impl<B: Backend> Mixer<B> where B::Settings: Default {
    /// `None` on a computer that cannot play sound.
    pub fn new() -> Option<Self> {
        // Engine, wind and rain together may exceed full scale: loud moments are held back a little.
        let mut manager = AudioManager::<B>::new(AudioManagerSettings { main_track_builder: MainTrackBuilder::new().volume(Decibels::SILENCE).with_effect(CompressorBuilder::new().threshold(-10.0).ratio(4.0)), capacities: Default::default(), internal_buffer_size: 128, backend_settings: B::Settings::default() }).ok()?;
        let mut group = || { let mut t = TrackBuilder::new(); let filter = t.add_effect(FilterBuilder::new().cutoff(CLEAR)); Some(Group { track: manager.add_sub_track(t).ok()?, filter, gain: 1.0, cutoff: CLEAR }) };
        let groups = [group()?, group()?, group()?, group()?, group()?, group()?];
        Some(Self { manager, groups, master: 0.0, paused: false })
    }
}
impl<B: Backend> Mixer<B> {
    fn group(&mut self, to: To) -> &mut Group { &mut self.groups[match to { To::Aircraft(Source::Engine) => 0, To::Aircraft(Source::Outside) => 1, To::Aircraft(Source::Cabin) => 2, To::Interface => 3, To::Music => 4, To::Radio => 5 }] }
    pub fn set(&mut self, to: To, gain: f64, cutoff: f64) { self.group(to).set(gain, cutoff) }
    pub fn master(&mut self, gain: f64) { let gain = gain * 0.7; if (gain - self.master).abs() > 1e-3 { self.master = gain; self.manager.main_track().set_volume(decibels(gain), over(60)) } }
    /// Holds everything but the interface and the music where it is.
    pub fn pause(&mut self, paused: bool) {
        if self.paused == paused { return }
        self.paused = paused;
        for i in [0, 1, 2, 5] { let t = &mut self.groups[i].track; if paused { t.pause(over(80)) } else { t.resume(over(80)) } }
    }
    pub fn play(&mut self, to: To, data: &StaticSoundData, looped: bool, now: Heard) -> Option<StaticSoundHandle> {
        let mut d = data.volume(decibels(now.gain)).playback_rate(now.rate).panning(now.pan as f32);
        if looped { d = d.loop_region(..).fade_in_tween(over(60)) }
        self.group(to).track.play(d).ok()
    }
}
/// Changes a playing sound, but only when the difference could be heard.
pub fn change(h: &mut StaticSoundHandle, was: &mut Heard, now: Heard) {
    if (now.gain - was.gain).abs() > 0.002 { was.gain = now.gain; h.set_volume(decibels(now.gain), over(40)) }
    if (now.rate - was.rate).abs() > 0.0005 { was.rate = now.rate; h.set_playback_rate(now.rate, over(40)) }
    if (now.pan - was.pan).abs() > 0.01 { was.pan = now.pan; h.set_panning(now.pan as f32, over(40)) }
}

/// How one sound reaches the ears: loudness, speed of playing, and -1 left to 1 right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard { pub gain: f64, pub rate: f64, pub pan: f64 }
/// Loudness and side of something at `from`, or `None` beyond `far`. The fall-off is FlightGear's.
pub fn reach(from: DVec3, near: f64, far: f64, ears: DVec3, facing: DQuat) -> Option<(f64, f64)> {
    let way = facing.inverse() * (from - ears); let d = way.length();
    if d > far { return None }
    // Both ears hear everything a little, and what is right at the head has no side.
    let pan = way.x / d.max(0.8) * 0.65;
    Some((near / (near + 0.3 * (d.max(near) - near)), pan))
}
/// The change of pitch as the aircraft comes nearer or goes away.
#[derive(Default)]
pub struct Doppler { last: Option<f64>, speed: f64 }
impl Doppler {
    pub fn step(&mut self, distance: f64, dt: f64, jump: bool) -> f64 {
        let last = self.last.replace(distance);
        let (Some(last), false) = (last, jump) else { self.speed = 0.0; return 1.0 };
        if dt > 0.0 { self.speed += ((distance - last) / dt - self.speed) * (1.0 - (-dt / 0.08).exp()) }
        (340.0 / (340.0 + self.speed.clamp(-170.0, 600.0))).clamp(0.4, 2.0)
    }
}
/// Air swallows high tones on the way.
pub fn far_cutoff(distance: f64) -> f64 { (CLEAR / (1.0 + distance / 400.0)).max(400.0) }

/// Reads recordings on another thread and keeps the ones in use.
pub struct Shelf { files: HashMap<PathBuf, Option<StaticSoundData>>, send: Sender<(PathBuf, StaticSoundData)>, receive: Receiver<(PathBuf, StaticSoundData)> }
impl Default for Shelf { fn default() -> Self { let (send, receive) = channel(); Self { files: HashMap::new(), send, receive } } }
impl Shelf {
    pub fn fetch(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        let mut new = vec![];
        for f in files { if !self.files.contains_key(&f) { self.files.insert(f.clone(), None); new.push(f) } }
        if new.is_empty() { return }
        let send = self.send.clone();
        let read = move || for f in new { match StaticSoundData::from_file(&f) { Ok(d) => if send.send((f, d)).is_err() { return }, Err(e) => bevy::log::warn!("{} cannot be played: {e}", f.display()) } };
        if let Err(e) = std::thread::Builder::new().name("sounds".into()).spawn(read) { bevy::log::warn!("Sounds cannot be loaded: {e}") }
    }
    pub fn keep(&mut self, used: impl Fn(&PathBuf) -> bool) { self.files.retain(|f, _| used(f)) }
    pub fn update(&mut self) { for (f, d) in self.receive.try_iter() { if let Some(place) = self.files.get_mut(&f) { *place = Some(d) } } }
    pub fn get(&self, f: &PathBuf) -> Option<&StaticSoundData> { self.files.get(f)?.as_ref() }
    #[cfg(test)] pub fn wait(&mut self) { for _ in 0..600 { self.update(); if self.files.values().all(Option::is_some) { return } std::thread::sleep(Duration::from_millis(50)) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn distance_and_side() {
        let (g, pan) = reach(DVec3::new(10.0, 0.0, 0.0), 60.0, 6000.0, DVec3::ZERO, DQuat::IDENTITY).unwrap(); assert!(g == 1.0 && pan > 0.6);
        let (g, pan) = reach(DVec3::new(0.0, 0.0, -600.0), 60.0, 6000.0, DVec3::ZERO, DQuat::IDENTITY).unwrap(); assert!((g - 60.0 / 222.0).abs() < 1e-9 && pan == 0.0);
        assert!(reach(DVec3::X * 101.0, 1.0, 100.0, DVec3::ZERO, DQuat::IDENTITY).is_none());
        // Looking back swaps the sides.
        assert!(reach(DVec3::X * 10.0, 60.0, 6000.0, DVec3::ZERO, DQuat::from_rotation_y(std::f64::consts::PI)).unwrap().1 < -0.6);
    }
    #[test] fn a_passing_aircraft_drops_in_pitch() {
        let mut d = Doppler::default(); let (mut coming, mut going) = (0.0, 0.0);
        for i in 0..400 { let t = i as f64 * 0.02 - 4.0; let r = d.step((50.0 * t).hypot(40.0), 0.02, false); if i == 60 { coming = r } if i == 399 { going = r } }
        assert!(coming > 1.12 && going < 0.9, "{coming} {going}"); assert_eq!(d.step(5000.0, 0.02, true), 1.0, "a new view is not a movement");
    }
}
