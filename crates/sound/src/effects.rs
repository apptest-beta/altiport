//! The sounds an aircraft's own files describe: when each one plays, how loud and how high. The rules are those of FlightGear's
//! `xmlsound.cxx`, so the recordings behave the way their authors tuned them. Nothing here makes a noise.
use bevy::math::DVec3;
use fdm::{Node, Props, plist::{self, Paths}};
use fgsys::expr::{Cond, Expr};
use std::path::{Path, PathBuf};

/// Where a sound comes from, which decides how it changes between the seat and the outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Engine, Outside, Cabin }
impl Source {
    /// The files do not say, but their authors name things alike.
    fn guess(name: &str, file: &str) -> Self {
        let n = format!("{name} {file}").to_lowercase(); let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
        if has(&["engine-repair", "click", "dial", "switch", "door", "window", "fan"]) { Self::Cabin }
        else if has(&["engine", "engstart", "crank", "cough", "killed", "prop", "starter", "shutdown", "fullpower"]) { Self::Engine }
        else if has(&["wind", "rumble", "roll", "squeal", "screech", "gear", "scratch", "rain", "thunder", "pontoon", "crash", "damage", "heater"]) { Self::Outside }
        else { Self::Cabin }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode { Once, Looped, /// Plays while its property is changing.
    InTransit }
#[derive(Clone, Debug)]
enum From { One, Prop(Node), Expr(Expr), /// Seconds it has been playing, and seconds it had been silent when it began.
    Playing, Silent }
/// One `<volume>` or `<pitch>` line.
#[derive(Clone, Debug)]
struct Part { from: From, shape: Option<fn(f64) -> f64>, factor: f64, offset: f64, min: f64, max: f64, minus: bool }
impl Part {
    fn read(p: &Props, n: &Node, offset: f64) -> Result<Self, String> {
        let text = |k: &str| n.find(k).map_or(String::new(), |n| n.str().trim().to_string());
        let num = |k: &str, or: f64| n.find(k).filter(|n| n.has_value()).map_or(or, |n| n.get());
        let from = if let Some(e) = n.find("expression") { From::Expr(Expr::first(p, &e)?) }
            else if !text("property").is_empty() { From::Prop(p.node(&text("property"))) }
            else { match text("internal").as_str() { "dt_play" => From::Playing, "dt_stop" => From::Silent, _ => From::One } };
        let shape: Option<fn(f64) -> f64> = match text("type").as_str() { "inv" => Some(|v| if v == 0.0 { 1e99 } else { 1.0 / v }), "abs" => Some(f64::abs), "sqrt" => Some(|v| v.abs().sqrt()), "log" => Some(|v| (v.abs() + 1e-9).log10()), "ln" => Some(|v| (v.abs() + 1e-9).ln()), _ => None };
        let factor = num("factor", 1.0);
        Ok(Self { from, shape, factor: factor.abs(), offset: num("offset", offset), min: num("min", 0.0), max: num("max", 0.0), minus: factor < 0.0 })
    }
    fn all(p: &Props, n: &Node, tag: &str, offset: f64) -> Result<Vec<Self>, String> { n.children_named(tag).iter().map(|c| Self::read(p, c, offset)).collect() }
    /// The value after shape, factor and limits.
    fn value(&self, e: &Effect) -> f64 {
        let v = match &self.from { From::One => 1.0, From::Prop(n) => n.get(), From::Expr(x) => x.get(), From::Playing => e.playing_for, From::Silent => e.silent_before };
        let v = self.shape.map_or(v, |f| f(v)) * self.factor;
        // Zero means that no limit was given.
        if self.max != 0.0 && v > self.max { self.max } else { v.max(self.min) }
    }
}

pub struct Effect {
    pub name: String, pub file: PathBuf, pub source: Source,
    /// Body axes, metres from the model's zero.
    pub place: DVec3,
    /// Full loudness up to `near`; clicks and the like cannot be heard beyond `far`.
    pub near: f64, pub far: f64,
    mode: Mode, property: Option<Node>, condition: Option<Cond>, delay: f64, volume: Vec<Part>, pitch: Vec<Part>,
    active: bool, playing_for: f64, silent_for: f64, silent_before: f64, still_for: f64, last: Option<f64>,
}
/// What an effect wants in this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish { Silence, Sound { volume: f64, pitch: f64, /// It begins in this frame.
    start: bool } }

/// After its property stops changing, a sound in transit runs on this long, so that it does not stutter.
const TRANSIT_REST: f64 = 0.1;
impl Effect {
    fn read(p: &Props, n: &Node, paths: &Paths, beside: Option<&Path>) -> Result<Self, String> {
        let text = |k: &str| n.find(k).map_or(String::new(), |n| n.str().trim().to_string());
        let num = |k: &str, or: f64| n.find(k).filter(|n| n.has_value()).map_or(or, |n| n.get());
        let (name, path) = (text("name"), text("path"));
        let file = paths.find(&path, beside).ok_or_else(|| format!("{name}: {path} is missing"))?;
        // The files count x backwards, y to the left and z up.
        let at = |k: &str| n.find("position").and_then(|q| q.find(k).or(q.find(&format!("{k}-m")))).map_or(0.0, |n| n.get());
        let condition = n.find("condition").map(|c| Cond::read(p, &c)).transpose()?;
        let property = Some(text("property")).filter(|s| !s.is_empty()).map(|s| p.node(&s));
        if condition.is_none() && property.is_none() { return Err(format!("{name}: nothing says when to play it")) }
        let source = Source::guess(&name, &path);
        // Many files end the engine abruptly at 200 m, though it can be heard for miles and is faint by then anyway.
        let far = num("max-dist", 6000.0).max(if source == Source::Engine { 5000.0 } else { 0.0 });
        Ok(Self {
            source, place: DVec3::new(-at("y"), at("z"), at("x")), near: num("reference-dist", 60.0).max(0.01), far,
            mode: match text("mode").as_str() { "looped" => Mode::Looped, "in-transit" => Mode::InTransit, _ => Mode::Once },
            property, condition, delay: num("delay-sec", 0.0), volume: Part::all(p, n, "volume", 0.0)?, pitch: Part::all(p, n, "pitch", 1.0)?,
            active: false, playing_for: 0.0, silent_for: 0.0, silent_before: 0.0, still_for: f64::MAX, last: None, name, file,
        })
    }
    pub fn looped(&self) -> bool { self.mode != Mode::Once }
    /// Forgets the past: what is already the case when a flight begins is not an event.
    pub fn settle(&mut self) {
        self.active = self.mode == Mode::Once && self.wanted();
        self.last = self.property.as_ref().map(|p| p.get());
        (self.playing_for, self.silent_for, self.silent_before, self.still_for) = (0.0, 0.0, 0.0, f64::MAX);
    }
    fn wanted(&mut self) -> bool {
        if let Some(c) = &self.condition { return c.test() }
        let Some(p) = &self.property else { return false };
        if self.mode != Mode::InTransit { return p.bool() }
        let now = p.get(); let before = self.last.replace(now);
        before.is_some_and(|b| b != now)
    }
    /// `sounding` tells whether the recording is still running.
    pub fn step(&mut self, dt: f64, sounding: bool) -> Wish {
        if self.wanted() { self.still_for = 0.0 }
        else {
            self.still_for += dt;
            if self.mode != Mode::InTransit || self.still_for > TRANSIT_REST || !self.active { self.active = false; self.silent_for += dt; self.playing_for = 0.0; return Wish::Silence }
        }
        if self.active && self.mode == Mode::Once && !sounding { self.silent_for += dt; self.playing_for = 0.0; return Wish::Silence }
        self.playing_for += dt;
        if self.playing_for < self.delay { return Wish::Silence }
        let start = !self.active;
        if start { self.active = true; self.silent_before = self.silent_for; self.silent_for = 0.0 }
        Wish::Sound { volume: self.loudness(), pitch: self.height(), start }
    }
    fn loudness(&self) -> f64 {
        let (mut volume, mut offset, mut expression) = (1.0, 0.0, false);
        for q in &self.volume {
            // An expression replaces the properties after it, and has no offset of its own.
            match q.from { From::Expr(_) => { volume *= q.value(self).max(0.0); expression = true; continue } From::Prop(_) if expression => continue, _ => {} }
            let v = q.value(self);
            if q.minus { volume *= (v + q.offset).max(0.0) } else { offset += q.offset; volume *= v }
        }
        (volume + offset).clamp(0.0, 1.0)
    }
    fn height(&self) -> f64 {
        let (mut pitch, mut offset, mut expression) = (1.0, 0.0, false);
        for q in &self.pitch {
            match q.from { From::Expr(_) => { pitch *= q.value(self); expression = true; continue } From::Prop(_) if expression => continue, _ => {} }
            let v = q.value(self);
            if q.minus { pitch = q.offset - v } else { offset += q.offset; pitch *= v }
        }
        (pitch + offset).clamp(0.02, 4.0)
    }
}

/// Reads every sound in an aircraft's sound file. What cannot be used is listed in the second part.
pub fn read(p: &Props, file: &Path, paths: &Paths) -> (Vec<Effect>, Vec<String>) {
    let mut problems = vec![];
    let doc = plist::load_private(p, file, paths, &mut problems);
    let mut effects = vec![];
    for n in doc.find("fx").map(|f| f.children()).unwrap_or_default() {
        if n.find("path").is_none() { continue }
        // The Dreamliner's call-outs are voices of unknown origin; only real recordings speak in this game.
        if ["copilot", "tcas"].iter().any(|k| n.name().starts_with(k)) { continue }
        match Effect::read(p, &n, paths, file.parent()) { Ok(e) => effects.push(e), Err(e) => problems.push(e) }
    }
    (effects, problems)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Reads one sound written the way aircraft authors do.
    fn effect(props: &Props, xml: &str) -> Effect {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = sim::root().join(format!("target/sound-tests/{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap(); std::fs::write(dir.join("a.wav"), []).unwrap(); std::fs::write(dir.join("s.xml"), format!("<PropertyList><fx><a><name>a</name><path>a.wav</path>{xml}</a></fx></PropertyList>")).unwrap();
        let (mut e, problems) = read(props, &dir.join("s.xml"), &Paths { aircraft: dir.clone(), name: "x".into(), shared: dir.clone() });
        let _ = std::fs::remove_dir_all(&dir); assert!(problems.is_empty(), "{problems:?}"); e.remove(0)
    }
    fn volume(w: Wish) -> f64 { match w { Wish::Sound { volume, .. } => volume, w => panic!("{w:?}") } }

    #[test] fn volume_and_pitch_follow_properties() {
        let p = Props::new(); p.set("/rpm", 2300.0);
        let mut e = effect(&p, "<mode>looped</mode><condition><greater-than><property>/rpm</property><value>10</value></greater-than></condition><volume><property>/rpm</property><factor>0.000294118</factor><offset>0.205882353</offset><min>0.5</min><max>0.95</max></volume><pitch><property>/rpm</property><factor>0.000434783</factor><max>2</max><offset>0.01</offset></pitch>");
        let Wish::Sound { volume, pitch, start } = e.step(0.02, false) else { panic!() };
        assert!(start && (volume - 0.8824).abs() < 1e-3 && (pitch - 1.01).abs() < 1e-3, "{volume} {pitch}");
        p.set("/rpm", 5.0); assert_eq!(e.step(0.02, true), Wish::Silence);
    }
    #[test] fn once_plays_once_until_its_condition_ends() {
        let p = Props::new(); p.node("/switch").set_bool(true);
        let mut e = effect(&p, "<property>/switch</property>");
        e.settle(); assert_eq!(e.step(0.02, false), Wish::Silence, "already on when the flight began");
        p.node("/switch").set_bool(false); e.step(0.02, false); p.node("/switch").set_bool(true);
        assert!(matches!(e.step(0.02, false), Wish::Sound { start: true, .. })); assert!(matches!(e.step(0.02, true), Wish::Sound { start: false, .. })); assert_eq!(e.step(0.02, false), Wish::Silence, "it has run out");
    }
    #[test] fn in_transit_runs_while_something_moves() {
        let p = Props::new(); p.set("/flap", 0.0);
        let mut e = effect(&p, "<mode>in-transit</mode><property>/flap</property><volume><factor>1.8</factor></volume>");
        assert_eq!(e.step(0.02, false), Wish::Silence);
        for i in 1..10 { p.set("/flap", i as f64 * 0.01); assert_eq!(volume(e.step(0.02, i > 1)), 1.0) }
        assert!(matches!(e.step(0.02, true), Wish::Sound { .. }), "it does not stutter");
        for _ in 0..6 { e.step(0.02, true); } assert_eq!(e.step(0.02, true), Wish::Silence);
    }
    #[test] fn a_long_flight_ends_in_a_loud_squeal() {
        let p = Props::new(); p.node("/wow").set_bool(false);
        let mut e = effect(&p, "<condition><property>/wow</property></condition><volume><internal>dt_stop</internal><factor>0.1</factor><max>1.0</max></volume>");
        for _ in 0..250 { e.step(0.02, false); } p.node("/wow").set_bool(true);
        assert!((volume(e.step(0.02, false)) - 0.5).abs() < 1e-6 && (volume(e.step(0.02, true)) - 0.5).abs() < 1e-6);
    }
    #[test] fn positions_and_kinds() {
        let p = Props::new();
        let e = effect(&p, "<property>/x</property><position><x>-1</x><y>1.5</y><z>0.5</z></position>");
        assert_eq!(e.place, DVec3::new(-1.5, 0.5, -1.0), "ahead, left and up");
        assert_eq!((Source::guess("engine", "Sounds/engine.wav"), Source::guess("wind-left", "Sounds/wind1.wav"), Source::guess("click-magneto-back", "Sounds/keys.wav"), Source::guess("left-window-opening", "a"), Source::guess("stall", "Sounds/stall2.wav")), (Source::Engine, Source::Outside, Source::Cabin, Source::Cabin, Source::Cabin));
    }
}
