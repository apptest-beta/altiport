//! Where every moving part of the aircraft was, for watching the flight again. Glass screens are not kept: they show what they showed last.
use common::{Replay, Track};
use fgmodel::{Material, Model, Now};
use bevy::math::{Affine3A, Mat3, Quat, Vec3};

/// Most parts only turn and shift, which takes a third of the room.
enum Pose { Stiff(Vec3, [i16; 4]), Any(Box<Affine3A>) }
impl Pose {
    fn of(m: &Affine3A) -> Self {
        let (s, r, t) = m.to_scale_rotation_translation(); let q = r.normalize().to_array().map(|c| (c * 32767.0).round() as i16);
        let p = Self::Stiff(t, q); if s.abs_diff_eq(Vec3::ONE, 2e-3) && p.place().matrix3.abs_diff_eq(m.matrix3, 2e-3) { p } else { Self::Any(Box::new(*m)) }
    }
    fn turn(q: &[i16; 4]) -> Quat { Quat::from_array(q.map(|c| c as f32)).normalize() }
    fn place(&self) -> Affine3A { match self { Self::Stiff(t, q) => Affine3A::from_rotation_translation(Self::turn(q), *t), Self::Any(m) => **m } }
    fn towards(&self, next: &Self, u: f32) -> Affine3A { match (self, next) { (Self::Stiff(a, p), Self::Stiff(b, q)) => Affine3A::from_rotation_translation(Self::turn(p).slerp(Self::turn(q), u), a.lerp(*b, u)), _ => if u < 0.5 { self.place() } else { next.place() } } }
}
#[derive(Clone, PartialEq)] struct Dress { visible: bool, uv: Mat3, material: Option<Material>, text: String }
impl Dress { fn of(n: &Now) -> Self { Self { visible: n.visible, uv: n.uv, material: n.material.clone(), text: n.text.clone() } } fn is(&self, n: &Now) -> bool { self.visible == n.visible && self.uv == n.uv && self.material == n.material && self.text == n.text } }

#[derive(Default)]
pub struct Tape { run: Option<u32>, /// How everything was when the flight began.
    base: Vec<Now>, poses: Vec<Track<Pose>>, dresses: Vec<Track<Dress>>, levels: Track<Vec<f32>>, /// Parts that changed since the last note.
    fresh: Vec<bool>, noted: f64, trimmed: f64, count: usize, /// The present, while the past is shown.
    kept: Option<(Vec<Now>, Vec<f32>)> }
/// Notes a second.
const RATE: f64 = 30.0;
/// About a hundred megabytes.
const MOST: usize = 3_200_000;
fn levels(m: &Model) -> Vec<f32> { m.lamps.iter().map(|l| l.level).chain(m.glows.iter().map(|g| g.level)).collect() }
fn light(m: &mut Model, to: &[f32]) { let n = m.lamps.len(); for (l, v) in m.lamps.iter_mut().zip(to) { l.level = *v } for (g, v) in m.glows.iter_mut().zip(to.iter().skip(n)) { g.level = *v } }

impl Tape {
    /// After the parts have moved.
    pub fn note(&mut self, r: &mut Replay, m: &Model) {
        let n = m.now.len();
        if self.run != Some(r.run) { *self = Self { run: Some(r.run), base: m.now.clone(), poses: (0..n).map(|_| Track::default()).collect(), dresses: (0..n).map(|_| Track::default()).collect(), fresh: vec![false; n], noted: r.end, ..Default::default() } }
        for &i in &m.changed { self.fresh[i] = true }
        if r.end - self.noted < 1.0 / RATE - 1e-6 { return } self.noted = r.end;
        for i in 0..n {
            if !std::mem::take(&mut self.fresh[i]) { continue } let now = &m.now[i];
            if now.visible { self.poses[i].push(r.end, Pose::of(&now.place)); self.count += 1 }
            if !self.dresses[i].last().map_or_else(|| Dress::of(&self.base[i]).is(now), |d| d.1.is(now)) { self.dresses[i].push(r.end, Dress::of(now)) }
        }
        let l = levels(m); if self.levels.last().is_none_or(|k| k.1 != l) { self.levels.push(r.end, l) }
        if self.count > MOST { r.from = r.from.max((r.from + 20.0).min(r.end)) }
        if r.from > self.trimmed + 5.0 { self.trimmed = r.from; for t in &mut self.poses { self.count -= t.trim(r.from) } for t in &mut self.dresses { t.trim(r.from); } self.levels.trim(r.from); }
    }
    /// Puts every part where it was.
    pub fn show(&mut self, r: &Replay, m: &mut Model) {
        m.changed.clear(); if self.run != Some(r.run) || self.base.len() != m.now.len() { return }
        if self.kept.is_none() { self.kept = Some((m.now.clone(), levels(m))) }
        for i in 0..m.now.len() {
            if self.poses[i].0.is_empty() && self.dresses[i].0.is_empty() { continue }
            let now = &mut m.now[i]; let mut changed = false;
            match self.dresses[i].at(r.at) {
                Some((d, _)) => if !d.1.is(now) { (now.visible, now.uv, now.material, now.text) = (d.1.visible, d.1.uv, d.1.material.clone(), d.1.text.clone()); changed = true },
                None => { let b = &self.base[i]; if !self.dresses[i].0.is_empty() && !Dress::of(b).is(now) { (now.visible, now.uv, now.material, now.text) = (b.visible, b.uv, b.material.clone(), b.text.clone()); changed = true } }
            }
            // A part that rested begins to move only just before the next note.
            let place = match self.poses[i].at(r.at) { None => self.base[i].place, Some((a, None)) => a.1.place(), Some((a, Some(b))) => { let gap = b.0 - a.0; let span = if gap < 0.12 { gap } else { 1.0 / RATE }; let u = ((r.at - (b.0 - span)) / span.max(1e-6)).clamp(0.0, 1.0) as f32; if u <= 0.0 { a.1.place() } else { a.1.towards(&b.1, u) } } };
            if now.place != place { now.place = place; changed = true }
            if changed { m.changed.push(i) }
        }
        if let Some((l, _)) = self.levels.at(r.at).or(self.levels.0.front().map(|f| (f, None))) { light(m, &l.1) }
    }
    /// Back to the present; false if that is where it was.
    pub fn end(&mut self, m: &mut Model) -> bool {
        let Some((now, l)) = self.kept.take() else { return false }; m.changed.clear(); if now.len() != m.now.len() { return false }
        for (i, n) in now.into_iter().enumerate() { if m.now[i] != n { m.now[i] = n; m.changed.push(i) } } light(m, &l); true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn model(x: f32, on: bool) -> Now { Now { visible: on, clickable: false, place: Affine3A::from_rotation_translation(Quat::from_rotation_x(x), Vec3::new(x, 0.0, 1.0)), uv: Mat3::IDENTITY, material: None, text: String::new() } }
    /// A lever moves for a second, rests, and a flag drops; the past and then the present come back as they were.
    #[test] fn parts_go_back_and_return() {
        let mut m = Model::default(); m.now = vec![model(0.0, true), model(9.0, true), model(3.0, true)]; let (mut r, mut t) = (Replay::default(), Tape::default());
        for k in 0..240 { r.wind(1.0 / 60.0, false); m.changed.clear(); if k < 60 { m.now[0] = model(k as f32 / 60.0, true); m.changed.push(0) } if k == 120 { m.now[2].visible = false; m.changed.push(2) } t.note(&mut r, &m) }
        let present = m.now.clone(); r.open(); r.at = 0.5; t.show(&r, &mut m); assert!((m.now[0].place.translation.x - 0.483).abs() < 0.02, "{}", m.now[0].place.translation.x); assert!(m.now[2].visible); assert!(m.changed.contains(&0) && !m.changed.contains(&1));
        let mut last = m.now[0].place.translation.x; for k in 0..40 { r.at = 0.5 + k as f64 * 0.004; t.show(&r, &mut m); let x = m.now[0].place.translation.x; assert!(x >= last - 1e-4 && x - last < 0.01, "slow motion is smooth"); last = x }
        r.at = 3.0; t.show(&r, &mut m); assert!(!m.now[2].visible); r.at = 0.0; t.show(&r, &mut m); assert!(t.end(&mut m)); assert!(m.now == present); assert!(!t.end(&mut m));
    }
}
