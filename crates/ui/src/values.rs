//! The things that sliders and switches change, and how they read in words.
use bevy::{ecs::system::SystemParam, prelude::*};
use common::{Replay, Clock, Loading, Quality, Settings, Setup, Start, Weather};
use crate::{act, style::{distance, height, speed, thousands}, sunlight};

/// What the player can change.
#[derive(SystemParam)]
pub struct Model<'w> { pub settings: ResMut<'w, Settings>, pub setup: ResMut<'w, Setup>, pub clock: ResMut<'w, Clock>, pub weather: ResMut<'w, Weather>, pub replay: ResMut<'w, Replay>, pub loading: Res<'w, Loading>, pub track: Res<'w, crate::chart::Track> }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dial { /// Where a replay is.
    Moment, Sharp, Time, Fuel, Final, Height, Heading, Fov, Scale, Volume, Engine, Outside, Interface, Radio, Music, Head, Sensitivity }
impl Dial {
    /// Lowest, highest, step.
    pub fn range(self) -> (f64, f64, f64) {
        match self {
            Dial::Time => (0.0, 24.0, 0.25), Dial::Fuel => (0.05, 1.0, 0.05), Dial::Final => (1.0, 10.0, 0.5), Dial::Height => (3_000.0, 16_000.0, 500.0), Dial::Heading => (0.0, 355.0, 5.0),
            Dial::Fov => (35.0, 90.0, 1.0), Dial::Scale => (0.5, 1.0, 0.05), Dial::Moment => (0.0, 1.0, 1e-4), _ => (0.0, 1.0, 0.05),
        }
    }
    pub fn get(self, m: &Model) -> f64 {
        let s = &m.settings;
        match self {
            Dial::Time => { let (lat, lon, _) = act::start_place(&m.setup); sunlight::local(&m.clock, lat, lon) } Dial::Fuel => m.setup.fuel, Dial::Moment => { let r = &m.replay; ((r.at - r.from) / (r.end - r.from).max(1e-3)).clamp(0.0, 1.0) }
            Dial::Final => if let Start::Final { nm, .. } = m.setup.start { nm } else { 3.0 },
            Dial::Height => if let Start::Air { alt_ft, .. } = m.setup.start { alt_ft } else { 9_000.0 },
            Dial::Heading => if let Start::Air { heading, .. } = m.setup.start { heading } else { 0.0 },
            Dial::Sharp => s.sharpness as f64, Dial::Fov => s.fov as f64, Dial::Scale => s.render_scale as f64, Dial::Volume => s.volume as f64, Dial::Engine => s.engine_volume as f64, Dial::Outside => s.outside_volume as f64,
            Dial::Interface => s.interface_volume as f64, Dial::Radio => s.radio_volume as f64, Dial::Music => s.music_volume as f64, Dial::Head => s.head_motion as f64, Dial::Sensitivity => s.sensitivity as f64,
        }
    }
    pub fn set(self, m: &mut Model, v: f64) {
        let (low, high, step) = self.range(); let v = ((v / step).round() * step).clamp(low, high);
        if (self.get(m) - v).abs() < step * 1e-3 { return }
        let s = &mut m.settings;
        match self {
            Dial::Time => { let (lat, lon, _) = act::start_place(&m.setup); let ahead = sunlight::ahead_at(&m.clock, lat, lon); m.clock.hours = (v.min(23.99) - ahead).rem_euclid(24.0) }
            Dial::Fuel => m.setup.fuel = v, Dial::Moment => { let r = &mut m.replay; r.at = r.from + (r.end - r.from) * v }
            Dial::Final => if let Start::Final { nm, .. } = &mut m.setup.start { *nm = v },
            Dial::Height => if let Start::Air { alt_ft, .. } = &mut m.setup.start { *alt_ft = v },
            Dial::Heading => if let Start::Air { heading, .. } = &mut m.setup.start { *heading = v },
            Dial::Sharp => s.sharpness = v as f32, Dial::Fov => s.fov = v as f32, Dial::Scale => s.render_scale = v as f32, Dial::Volume => s.volume = v as f32, Dial::Engine => s.engine_volume = v as f32, Dial::Outside => s.outside_volume = v as f32,
            Dial::Interface => s.interface_volume = v as f32, Dial::Radio => s.radio_volume = v as f32, Dial::Music => s.music_volume = v as f32, Dial::Head => s.head_motion = v as f32, Dial::Sensitivity => s.sensitivity = v as f32,
        }
    }
    fn words(self, m: &Model) -> String {
        let v = self.get(m);
        match self {
            Dial::Time => sunlight::clock_face(v), Dial::Final => distance(v * 1852.0, m.settings.metric), Dial::Height => height(v * 0.3048, m.settings.metric),
            Dial::Heading => format!("{:03.0}°", if v == 0.0 { 360.0 } else { v }), Dial::Fov => format!("{v:.0}°"), _ => format!("{:.0} %", v * 100.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Flag { SoftShadows, Vivid, Glow, Fullscreen, Vsync, InvertMouse, InvertPitch, AutoRudder, Damage, Mixture, Fuel, Ice, Metric, Readouts, Guide, Signs, Traffic }
impl Flag { pub fn of(self, s: &mut Settings) -> &mut bool { match self { Flag::SoftShadows => &mut s.soft_shadows, Flag::Vivid => &mut s.vivid, Flag::Glow => &mut s.glow, Flag::Fullscreen => &mut s.fullscreen, Flag::Vsync => &mut s.vsync, Flag::InvertMouse => &mut s.invert_mouse, Flag::InvertPitch => &mut s.invert_pitch, Flag::AutoRudder => &mut s.auto_rudder, Flag::Damage => &mut s.damage, Flag::Mixture => &mut s.auto_mixture, Flag::Fuel => &mut s.endless_fuel, Flag::Ice => &mut s.engine_ice, Flag::Metric => &mut s.metric, Flag::Readouts => &mut s.readouts, Flag::Guide => &mut s.guide, Flag::Signs => &mut s.signs, Flag::Traffic => &mut s.traffic } } }
/// How much is done for the pilot, set with one press.
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Aid { Easy, Middle, Real }
impl Aid {
    pub fn set(self, s: &mut Settings) { (s.auto_rudder, s.auto_mixture, s.endless_fuel, s.damage, s.engine_ice, s.signs) = match self { Aid::Easy => (true, true, true, false, false, true), Aid::Middle => (true, true, false, true, false, true), Aid::Real => (false, false, false, true, true, false) } }
    pub fn holds(self, s: &Settings) -> bool { let mut t = s.clone(); self.set(&mut t); t == *s }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Part { Terrain, Trees, Clouds, Shadows, Shade, Mirrors }
impl Part { pub fn of(self, s: &mut Settings) -> &mut Quality { match self { Part::Terrain => &mut s.terrain, Part::Trees => &mut s.trees, Part::Clouds => &mut s.clouds, Part::Shadows => &mut s.shadows, Part::Shade => &mut s.shade, Part::Mirrors => &mut s.mirrors } } }

/// Text that follows what it describes.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Live { Moment, Dial(Dial), Start, Fuelled, When, Sky, Daylight, Progress, Note(&'static str), Flown }
impl Live {
    pub fn words(self, m: &Model) -> String {
        let (s, metric) = (&m.setup, m.settings.metric);
        match self {
            Live::Dial(d) => d.words(m),
            Live::Moment => { let r = &m.replay; let t = |s: f64| format!("{}:{:02}", s as u32 / 60, s as u32 % 60); format!("{} of {}", t(r.at - r.from), t(r.end - r.from)) }
            Live::Start => match &s.start {
                Start::Runway { runway, .. } => format!("On runway {runway}, ready for take-off"),
                Start::Stand { stand, airport } => format!("Parked {} {}", if crate::act::airfield(airport).is_some_and(|(_, a)| *stand >= a.stands.len()) { "at gate" } else { "on stand" }, stand + 1),
                Start::Final { runway, nm, .. } => format!("{} from landing on runway {runway}", distance(nm * 1852.0, metric)),
                Start::Air { alt_ft, heading, .. } => format!("In the air at {}, heading {:03.0}°", height(alt_ft * 0.3048, metric), if *heading < 0.5 { 360.0 } else { *heading }),
            },
            Live::Fuelled => format!("Tanks {:.0} % full, {}", s.fuel * 100.0, if s.cold && matches!(s.start, Start::Runway { .. } | Start::Stand { .. }) { "everything switched off" } else { "engine running" }),
            Live::When => { let c = &m.clock; format!("{} {}, {}", c.day, sunlight::MONTHS[(c.month as usize - 1) % 12], sunlight::clock_face({ let (lat, lon, _) = act::start_place(&m.setup); sunlight::local(c, lat, lon) })) }
            Live::Sky => { let w = &m.weather; format!("Wind {:03.0}° {}, {} visibility", w.wind_from, speed(w.wind_kt as f64, metric), distance(w.visibility_km as f64 * 1000.0, metric)) }
            Live::Daylight => { let (lat, lon, _) = act::start_place(s); match sunlight::day(&m.clock, lat, lon) { Some((up, down)) => format!("Sunrise {}, sunset {}", sunlight::clock_face(up), sunlight::clock_face(down)), None => String::new() } }
            Live::Progress => format!("{:.0} %", m.loading.fraction() * 100.0),
            Live::Note(part) => m.loading.0.get(part).map_or("Waiting".into(), |(f, note)| if *f >= 1.0 { "Ready".into() } else if note.is_empty() { format!("{:.0} %", f * 100.0) } else { note.clone() }),
            Live::Flown => { let t = &m.track; format!("{} in {}\nHighest {}\nFastest {}", distance(t.metres, metric), minutes(t.seconds), height(t.highest_ft * 0.3048, metric), speed(t.fastest_kt, metric)) }
        }
    }
}
fn minutes(s: f64) -> String { let m = (s / 60.0).round() as u32; match m { 0 => format!("{s:.0} seconds"), 1 => "1 minute".into(), 2..60 => format!("{m} minutes"), _ => format!("{} h {:02} min", thousands((m / 60) as f64), m % 60) } }

pub fn keep_words(m: Model, mut all: Query<(&Live, &mut Text)>) { for (l, mut t) in &mut all { let s = l.words(&m); if t.0 != s { t.0 = s } } }
