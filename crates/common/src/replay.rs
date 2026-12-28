//! The flight just flown, to be watched again. Whoever draws or sounds something keeps a [`Track`] of it by [`Replay::end`] while flying, and shows it as it was at [`Replay::at`] while [`Replay::on`].
use bevy::prelude::*;
use std::collections::VecDeque;

#[derive(Resource, Clone, Debug)]
pub struct Replay {
    /// Counts flights; a new number means that what was kept of the last one is worth nothing any more.
    pub run: u32,
    /// The oldest and the newest moment kept, in seconds flown.
    pub from: f64, pub end: f64,
    /// Being watched: which moment is on screen, how fast it runs, and whether it runs.
    pub on: bool, pub at: f64, pub rate: f64, pub playing: bool,
    /// A camera asked for by its place in the list of views, and the one in use.
    pub want: Option<usize>, pub view: usize,
    /// Asks for a video of so many seconds of flight; whether one is being made; asks to end it early.
    pub save: Option<f64>, pub saving: bool, pub stop: bool,
}
impl Default for Replay { fn default() -> Self { Self { run: 0, from: 0.0, end: 0.0, on: false, at: 0.0, rate: 1.0, playing: false, want: None, view: 0, save: None, saving: false, stop: false } } }
impl Replay {
    /// Twenty minutes are kept.
    pub const KEPT: f64 = 1200.0;
    /// How far back it begins.
    pub const BACK: f64 = 30.0;
    /// For a new flight.
    pub fn renew(&mut self) { *self = Self { run: self.run + 1, ..default() } }
    pub fn open(&mut self) { self.on = true; self.rate = 1.0; self.want = Some(1); self.rewind() }
    pub fn rewind(&mut self) { self.at = (self.end - Self::BACK).max(self.from); self.playing = true }
    pub fn close(&mut self) { self.on = false; self.playing = false; self.save = None; if self.saving { self.stop = true } }
    pub fn skip(&mut self, by: f64) { self.at = (self.at + by).clamp(self.from, self.end) }
    /// Seconds of the replay that pass in this frame.
    pub fn step(&self, dt: f64) -> f64 { if self.on && self.playing { dt * self.rate } else { 0.0 } }
    /// Once every frame, before anything is shown.
    pub fn wind(&mut self, dt: f64, paused: bool) {
        if self.on { self.at = (self.at + self.step(dt)).clamp(self.from, self.end); if self.at >= self.end { self.playing = false } }
        else if !paused { self.end += dt; self.from = self.from.max(self.end - Self::KEPT) }
    }
}
/// For systems that must not take the past for the present.
pub fn live(r: Option<Res<Replay>>) -> bool { r.is_none_or(|r| !r.on) }

/// The same, and somebody is flying.
pub fn flying(stage: Res<State<crate::Stage>>, r: Option<Res<Replay>>) -> bool { *stage.get() == crate::Stage::Flying && live(r) }

/// What something was, and since when.
#[derive(Clone, Debug)] pub struct Track<T>(pub VecDeque<(f64, T)>);
impl<T> Default for Track<T> { fn default() -> Self { Self(VecDeque::new()) } }
impl<T> Track<T> {
    pub fn push(&mut self, t: f64, v: T) { self.0.push_back((t, v)) }
    pub fn last(&self) -> Option<&(f64, T)> { self.0.back() }
    /// Forgets what is over before this moment; how many entries that were.
    pub fn trim(&mut self, from: f64) -> usize { let mut n = 0; while self.0.len() > 1 && self.0[1].0 <= from { self.0.pop_front(); n += 1 } n }
    /// What held at this moment, and what came next. `None` before the first entry.
    pub fn at(&self, t: f64) -> Option<(&(f64, T), Option<&(f64, T)>)> { let i = self.0.partition_point(|k| k.0 <= t); (i > 0).then(|| (&self.0[i - 1], self.0.get(i))) }
    /// Whether an entry that fits began after the first moment and not after the second.
    pub fn began(&self, after: f64, until: f64, fits: impl Fn(&T) -> bool) -> bool { let i = self.0.partition_point(|k| k.0 <= after); self.0.iter().skip(i).take_while(|k| k.0 <= until).any(|k| fits(&k.1)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn time_is_kept_and_watched() {
        let mut r = Replay::default(); for _ in 0..1300 { r.wind(1.0, false) } assert_eq!((r.from, r.end), (100.0, 1300.0)); r.wind(1.0, true); assert_eq!(r.end, 1300.0);
        r.open(); r.rate = 0.25; r.wind(1.0, true); assert_eq!(r.at, 1270.25); r.rate = 1.0; r.wind(100.0, true); assert!(r.at == r.end && !r.playing); r.skip(-1e9); assert_eq!(r.at, 100.0);
        let mut t = Track::default(); for i in 0..10 { t.push(i as f64, i) } assert_eq!(t.at(3.5).map(|(a, b)| (a.1, b.unwrap().1)), Some((3, 4))); assert!(t.at(-0.1).is_none()); assert_eq!(t.trim(4.5), 4); assert_eq!(t.at(4.6).unwrap().0.1, 4); assert!(t.began(4.0, 5.0, |v| *v == 5) && !t.began(5.0, 5.9, |_| true));
    }
}
