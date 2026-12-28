//! Comm and navigation radios, ADF, DME, marker lamps and transponder.
use crate::env::Now;
use crate::navdata::{Kind, Navaid, tuned};
use crate::util::{Power, Spec, compass, preset, preset_bool, preset_int, put_str, signed};
use crate::Instrument;
use fdm::Node;

const M_PER_NM: f64 = 1852.0;
const KT_PER_FPS: f64 = 0.592484;

/// Slant distance in nautical miles and true bearing to the station.
fn to_station(now: &Now, s: &Navaid) -> (f64, f64) {
    (now.pos.distance(s.pos) / M_PER_NM, geo::distance_bearing((now.lat, now.lon), (s.lat, s.lon)).1)
}
/// Is the station within its rated range and above the radio horizon?
fn heard(now: &Now, s: &Navaid, distance_nm: f64) -> bool {
    let horizon = 5.0 + 1.23 * ((now.alt_ft - s.elevation_ft).max(0.0).sqrt() + 10.0);
    distance_nm < s.range_nm.min(horizon)
}

/// One frequency of a comm radio, kept as a number, a channel and the text shown on the display. Whichever changes leads.
struct Channel { mhz: Node, channel: Node, text: Node, last: (f64, f64) }
impl Channel {
    fn new(root: &Node, which: &str, mhz: f64) -> Self {
        let f = root.child("frequencies");
        Self { mhz: preset(f.child(&format!("{which}-mhz")), mhz), channel: f.child(&format!("{which}-channel")), text: f.child(&format!("{which}-mhz-fmt")), last: (f64::NAN, f64::NAN) }
    }
    /// 8.33 kHz spacing: every 25 kHz step holds one wide channel and three narrow ones, named .005, .010 and .015 above it.
    fn update(&mut self) {
        let (mut mhz, mut n) = (self.mhz.get(), self.channel.get().round());
        if (mhz, n) == self.last { return }
        if mhz != self.last.0 && !mhz.is_nan() {
            let khz = ((mhz - 118.0) * 1000.0).round().clamp(0.0, 18_990.0);
            n = (khz / 25.0).floor() * 4.0 + ((khz % 25.0) / 5.0).round().min(3.0);
        } else {
            n = n.rem_euclid(3040.0);
        }
        mhz = 118.0 + (n / 4.0).floor() * 0.025 + (n % 4.0) * 0.005;
        self.mhz.set(mhz);
        self.channel.set_int(n as i32);
        put_str(&self.text, &format!("{mhz:.3}"));
        self.last = (mhz, n);
    }
}
pub struct Comm { power: Power, selected: Channel, standby: Channel, volume: Node, quality: Node }
impl Comm {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "comm");
        let supply = format!("/systems/electrical/outputs/comm[{}]", spec.index());
        Self { power: Power::new(spec, &root, &supply), selected: Channel::new(&root, "selected", 125.2), standby: Channel::new(&root, "standby", 118.6), volume: preset(root.child("volume"), 0.7), quality: root.child("signal-quality-norm") }
    }
}
impl Instrument for Comm {
    fn update(&mut self, _: &Now) {
        self.selected.update();
        self.standby.update();
        self.quality.set((self.power.on() && self.volume.get() > 0.0) as u8 as f64);
    }
}

macro_rules! nodes {
    ($name:ident: $($field:ident = $path:literal),* $(,)?) => {
        struct $name { $($field: Node),* }
        impl $name { fn new(root: &Node) -> Self { Self { $($field: root.child($path)),* } } }
    };
}
nodes!(NavOut:
    in_range = "in-range", to = "to-flag", from = "from-flag", is_loc = "nav-loc", has_gs = "has-gs", gs_in_range = "gs-in-range",
    deflection = "heading-needle-deflection", deflection_norm = "heading-needle-deflection-norm", cross = "crosstrack-error-m",
    gs = "gs-needle-deflection", gs_deg = "gs-needle-deflection-deg", gs_norm = "gs-needle-deflection-norm", gs_direct = "gs-direct-deg", gs_climb = "gs-rate-of-climb", gs_climb_fpm = "gs-rate-of-climb-fpm",
    quality = "signal-quality-norm", ident = "nav-id", distance = "nav-distance", target = "radials/target-radial-deg", reciprocal = "radials/reciprocal-radial-deg",
    actual = "radials/actual-deg", heading = "heading-deg", aux = "radials/target-auto-hdg-deg",
);
/// VOR and ILS receiver.
pub struct Nav { power: Power, selected: Node, standby: Node, fmt: [Node; 2], obs: Node, out: NavOut, tuned: Option<(f64, Option<&'static Navaid>, Option<&'static Navaid>)>, retune: f64 }
impl Nav {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "nav");
        let supply = format!("/systems/electrical/outputs/nav[{}]", spec.index());
        let f = root.child("frequencies");
        Self {
            power: Power::new(spec, &root, &supply),
            // Chambéry's localizer, and the VOR west of it.
            selected: preset(f.child("selected-mhz"), 109.5), standby: preset(f.child("standby-mhz"), 115.4),
            fmt: [f.child("selected-mhz-fmt"), f.child("standby-mhz-fmt")],
            obs: preset(root.child("radials/selected-deg"), 0.0), out: NavOut::new(&root), tuned: None, retune: 0.0,
        }
    }
    fn silent(&self, now: &Now) {
        let o = &self.out;
        for n in [&o.in_range, &o.to, &o.from, &o.is_loc, &o.has_gs, &o.gs_in_range] { n.set_bool(false) }
        for n in [&o.deflection, &o.gs] { n.set(now.lag(n.get(), 0.0, now.dt * 3.0)) }
        for n in [&o.deflection_norm, &o.gs_deg, &o.gs_norm, &o.cross, &o.gs_climb, &o.gs_climb_fpm, &o.quality, &o.distance] { n.set(0.0) }
        put_str(&o.ident, "");
    }
}
impl Instrument for Nav {
    fn update(&mut self, now: &Now) {
        for (n, t) in [&self.selected, &self.standby].into_iter().zip(&self.fmt) { put_str(t, &format!("{:.2}", n.get())) }
        self.obs.set(compass(self.obs.get()));
        let mhz = self.selected.get();
        self.retune -= now.dt;
        if self.retune <= 0.0 || self.tuned.is_none_or(|(f, ..)| f != mhz) {
            self.retune = 5.0;
            self.tuned = Some((mhz, tuned(mhz, now.pos, &[Kind::Vor, Kind::Localizer]), tuned(mhz, now.pos, &[Kind::GlideSlope])));
        }
        let on = self.power.on();
        let Some((_, Some(station), slope)) = self.tuned.filter(|_| on) else { return self.silent(now) };
        let (distance, bearing) = to_station(now, station);
        if !heard(now, station, distance) { return self.silent(now) }
        let o = &self.out;
        let loc = station.kind == Kind::Localizer;
        // Everything a VOR shows is relative to the station's own north.
        let radial = compass(bearing + 180.0 - if loc { 0.0 } else { station.course });
        let target = if loc { compass(station.course) } else { self.obs.get() };
        o.in_range.set_bool(true);
        o.is_loc.set_bool(loc);
        o.quality.set(1.0);
        put_str(&o.ident, station.ident);
        o.distance.set(distance * M_PER_NM);
        o.actual.set(radial);
        o.heading.set(bearing);
        o.target.set(target);
        o.reciprocal.set(compass(radial + 180.0));
        // Off course, positive when the needle is right of centre.
        let mut off = signed(radial + 180.0 - target);
        // A localizer only knows left and right of its beam, never to or from.
        let ahead = loc || off.abs() < 90.0;
        if off.abs() > 90.0 { off = 180f64.copysign(off) - off }
        if !loc && !ahead { off = -off }
        let scale = if loc { 20.0 / station.width.max(1.0) } else { 1.0 };
        let deflection = (off * scale).clamp(-10.0, 10.0);
        o.deflection.set(now.lag(o.deflection.get(), deflection, now.dt * 4.0));
        o.deflection_norm.set(o.deflection.get() / 10.0);
        // The true heading that leads back onto the course: up to thirty degrees towards the needle, less what the wind pushes aside.
        let drift = if now.east_fps.hypot(now.north_fps) > 60.0 { signed(now.east_fps.atan2(now.north_fps).to_degrees() - now.heading) } else { 0.0 };
        o.aux.set(compass(target + if loc { 0.0 } else { station.course } + (o.deflection.get() * 3.0).clamp(-30.0, 30.0) - drift));
        o.cross.set(distance * M_PER_NM * off.to_radians().sin());
        o.to.set_bool(ahead);
        o.from.set_bool(!ahead);
        let slope = slope.map(|s| (s, to_station(now, s).0)).filter(|&(s, d)| loc && heard(now, s, d) && signed(bearing - station.course).abs() < 35.0);
        o.has_gs.set_bool(slope.is_some());
        o.gs_in_range.set_bool(slope.is_some());
        if let Some((s, d)) = slope {
            let height = (now.alt_ft - s.elevation_ft) * 0.3048;
            let slant = (d * M_PER_NM).max(1.0);
            let angle = (height / slant).clamp(-1.0, 1.0).asin().to_degrees();
            let deg = (s.width - angle).clamp(-0.7, 0.7);
            o.gs_direct.set(angle);
            o.gs_deg.set(deg);
            o.gs.set(now.lag(o.gs.get(), deg * 5.0, now.dt * 4.0));
            o.gs_norm.set(o.gs.get() / 3.5);
            // Climb that brings the aircraft back to the beam, for autopilots.
            let speed = now.east_fps.hypot(now.north_fps);
            let climb = -speed * (s.width - (s.width - angle).clamp(-1.0, 1.0) * 5.0).to_radians().sin();
            o.gs_climb.set(climb);
            o.gs_climb_fpm.set(climb * 60.0);
        } else {
            o.gs.set(0.0);
            o.gs_deg.set(0.0);
            o.gs_norm.set(0.0);
        }
    }
}

pub struct Adf { power: Power, khz: Node, mode: Node, bearing: Node, in_range: Node, ident: Node }
impl Adf {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "adf");
        let supply = format!("/systems/electrical/outputs/adf[{}]", spec.index());
        let mode = root.child("mode");
        if !mode.has_value() { mode.set_str("adf") }
        Self { power: Power::new(spec, &root, &supply), khz: preset(root.child("frequencies/selected-khz"), 384.0), mode, bearing: preset(root.child("indicated-bearing-deg"), 90.0), in_range: root.child("in-range"), ident: root.child("ident") }
    }
}
impl Instrument for Adf {
    fn update(&mut self, now: &Now) {
        let station = tuned(self.khz.get(), now.pos, &[Kind::Ndb]).map(|s| (s, to_station(now, s))).filter(|&(s, (d, _))| d < s.range_nm);
        let on = self.power.on();
        self.in_range.set_bool(on && station.is_some());
        put_str(&self.ident, station.filter(|_| on).map_or("", |(s, _)| s.ident));
        // The needle parks at 90 degrees without a signal, and in antenna mode.
        let target = match station { Some((_, (_, bearing))) if on && self.mode.str() != "ant" => compass(bearing - now.heading), _ => 90.0 };
        if on { self.bearing.set(compass(now.lag_angle(self.bearing.get(), target, now.dt * 0.5))) }
    }
}

pub struct Dme { power: Power, props: fdm::Props, source: Node, mhz: Node, distance: Node, speed: Node, minutes: Node, in_range: Node, last: Option<f64> }
impl Dme {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "dme");
        let source = root.child("frequencies/source");
        if !source.has_value() { source.set_str("/instrumentation/nav[0]/frequencies/selected-mhz") }
        Self {
            power: Power::new(spec, &root, "/systems/electrical/outputs/dme"), props: spec.props.clone(), source, mhz: root.child("frequencies/selected-mhz"),
            distance: root.child("indicated-distance-nm"), speed: root.child("indicated-ground-speed-kt"), minutes: root.child("indicated-time-min"), in_range: root.child("in-range"), last: None,
        }
    }
}
impl Instrument for Dme {
    fn update(&mut self, now: &Now) {
        // The set usually follows whichever nav radio its switch points at.
        if let Some(n) = Some(self.source.str()).filter(|s| !s.is_empty()).and_then(|s| self.props.find(&s)) && n.get() > 0.0 { self.mhz.set(n.get()) }
        let found = tuned(self.mhz.get(), now.pos, &[Kind::Dme]).map(|s| (s, to_station(now, s).0)).filter(|&(s, d)| heard(now, s, d));
        let on = self.power.on();
        self.in_range.set_bool(on && found.is_some());
        let Some((station, slant)) = found.filter(|_| on) else {
            for n in [&self.distance, &self.speed, &self.minutes] { n.set(0.0) }
            self.last = None;
            return;
        };
        let distance = (slant - station.course).max(0.0);
        self.distance.set(distance);
        if let Some(last) = self.last && now.dt > 0.0 {
            let speed = (last - distance).abs() / now.dt * 3600.0;
            self.speed.set(now.lag(self.speed.get(), speed.min(999.0), now.dt));
            self.minutes.set(if self.speed.get() > 1.0 { (distance / self.speed.get() * 60.0).min(99.0) } else { 0.0 });
        }
        self.last = Some(distance);
    }
}

pub struct Markers { power: Power, lamps: [(Kind, Node, f64); 3], clock: f64 }
impl Markers {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "marker-beacon");
        // Dashes per second as the real tones: slow for the outer, faster for the middle, fastest for the inner.
        let lamps = [(Kind::OuterMarker, "outer", 2.0), (Kind::MiddleMarker, "middle", 3.0), (Kind::InnerMarker, "inner", 6.0)].map(|(k, n, r)| (k, root.child(n), r));
        Self { power: Power::new(spec, &root, "/systems/electrical/outputs/nav[0]"), lamps, clock: 0.0 }
    }
}
impl Instrument for Markers {
    fn update(&mut self, now: &Now) {
        self.clock += now.dt;
        let on = self.power.on();
        let below = crate::navaids().iter().filter(|_| on).find(|s| {
            let across = now.pos.distance(s.pos);
            let height = (now.alt_ft - s.elevation_ft).max(0.0) * 0.3048;
            // A fan beam pointing straight up.
            self.lamps.iter().any(|l| l.0 == s.kind) && height < 1500.0 && (across * across - height * height).max(0.0).sqrt() < 150.0 + height * 0.5
        });
        for (kind, lamp, rate) in &self.lamps { lamp.set_bool(below.is_some_and(|s| s.kind == *kind) && (self.clock * rate).fract() < 0.7) }
    }
}

pub struct Transponder { power: Power, code: Node, digits: [Node; 4], knob: Node, button: Node, ident: Node, valid: Node, altitude: Node, source: Node, last: i32, until: f64, clock: f64 }
impl Transponder {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "transponder");
        let code = preset_int(root.child("id-code"), 7000);
        let digits = std::array::from_fn(|i| root.child(&format!("inputs/digit[{i}]")));
        Self {
            power: Power::new(spec, &root, "/systems/electrical/outputs/transponder"), last: -1, digits, code,
            knob: preset_int(root.child("inputs/knob-mode"), 0), button: preset_bool(root.child("inputs/ident-btn"), false), ident: root.child("ident"),
            valid: root.child("altitude-valid"), altitude: root.child("altitude"), source: spec.source("mode-c-altitude", "/instrumentation/encoder/mode-c-alt-ft"), until: 0.0, clock: 0.0,
        }
    }
}
impl Instrument for Transponder {
    fn update(&mut self, now: &Now) {
        self.clock += now.dt;
        let code = self.code.get() as i32;
        if code != self.last {
            for (i, d) in self.digits.iter().enumerate() { d.set_int(code / 10i32.pow(i as u32) % 10) }
        } else {
            let dialled = self.digits.iter().enumerate().map(|(i, d)| (d.get() as i32).clamp(0, 7) * 10i32.pow(i as u32)).sum::<i32>();
            if dialled != code { self.code.set_int(dialled) }
        }
        self.last = self.code.get() as i32;
        let sending = self.power.on() && self.knob.get() >= 4.0;
        if self.button.bool() && sending { self.until = self.clock + 18.0 }
        self.ident.set_bool(sending && self.clock < self.until);
        self.valid.set_bool(sending && self.knob.get() >= 5.0);
        self.altitude.set(if self.valid.bool() { self.source.get() } else { -9999.0 });
    }
}

/// Ground speed in knots.
pub fn ground_speed(now: &Now) -> f64 { now.east_fps.hypot(now.north_fps) * KT_PER_FPS }
