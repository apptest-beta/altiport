//! Slip ball, magnetic compass, clock and radar altimeter.
use crate::env::Now;
use crate::util::{Spec, compass, preset, preset_bool, put_str, signed};
use crate::Instrument;
use fdm::Node;

pub struct SlipBall {
    serviceable: Node,
    override_: Node,
    ball: Node,
}
impl SlipBall {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "slip-skid-ball");
        Self { serviceable: preset_bool(root.child("serviceable"), true), override_: root.child("override"), ball: root.child("indicated-slip-skid") }
    }
}
impl Instrument for SlipBall {
    fn update(&mut self, now: &Now) {
        if self.serviceable.bool() && !self.override_.bool() {
            let target = now.accel.y / (-now.accel.z).max(1.0) * 10.0;
            self.ball.set(now.lag(self.ball.get(), target, now.dt));
        }
    }
}

/// A card floating in fluid: it dips towards the field, leans with acceleration and lags.
pub struct Compass {
    serviceable: Node,
    pitch_offset: Node,
    deviation: Option<Node>,
    /// Deviation card as (compass heading, error), when the file has a table.
    table: Vec<(f64, f64)>,
    viscosity: Node,
    indicated: Node,
    roll: Node,
    pitch: Node,
    rate: f64,
}
impl Compass {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "magnetic-compass");
        let path = spec.text("deviation", "");
        let table: Vec<(f64, f64)> = (0..)
            .map_while(|i| {
                let at = |f: &str| spec.text(&format!("deviation/table/entry[{i}]/{f}"), "").parse().ok();
                Some((at("ind")?, at("dep")?))
            })
            .collect();
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            pitch_offset: root.child("pitch-offset-deg"),
            deviation: (!path.is_empty() && table.is_empty()).then(|| spec.props.node(&path)),
            table,
            viscosity: preset(root.child("fluid-viscosity"), spec.number("fluid-viscosity", 8.2)),
            indicated: root.child("indicated-heading-deg"),
            roll: root.child("roll-deg"),
            pitch: root.child("pitch-deg"),
            rate: 0.0,
        }
    }
    fn card_error(&self, heading: f64) -> f64 {
        if let Some(n) = &self.deviation {
            return n.get();
        }
        let h = compass(heading);
        let above = self.table.iter().position(|&(x, _)| x > h);
        match above {
            Some(0) => self.table[0].1,
            Some(i) => {
                let ((x0, y0), (x1, y1)) = (self.table[i - 1], self.table[i]);
                y0 + (y1 - y0) * (h - x0) / (x1 - x0)
            }
            None => self.table.last().map_or(0.0, |e| e.1),
        }
    }
}
/// The heading the card settles on: the magnetic field, with its dip `mu`, seen on a card tilted by `theta` and `phi` (radians).
pub fn card_heading(psi: f64, theta: f64, phi: f64, mu: f64) -> f64 {
    let a = phi.cos() * psi.sin() * mu.cos() - phi.sin() * theta.cos() * mu.sin() - phi.sin() * theta.sin() * mu.cos() * psi.cos();
    let b = theta.cos() * psi.cos() * mu.cos() - theta.sin() * mu.sin();
    a.atan2(b).to_degrees()
}
impl Instrument for Compass {
    fn update(&mut self, now: &Now) {
        if !self.serviceable.bool() {
            return;
        }
        // The float leans about 4 degrees for every g along or across.
        let phi = now.roll.to_radians() - 0.07 * now.accel.y / 32.0;
        let theta = (now.pitch + self.pitch_offset.get()).to_radians() - 0.07 * now.accel.x / 32.0;
        let down = (-now.accel.z).max(1.0);
        // Card tilt as drawn, smoothed by the fluid.
        let damping = 5.0 / 8.0 * self.viscosity.get() * 10.0;
        let keep = if now.snap { 0.0 } else { (1.0 - 2.0 / (damping + 1.0)).max(0.0).powf(now.dt * 60.0) };
        let smooth = |node: &Node, target: f64| node.set(target + (node.get() - target) * keep);
        smooth(&self.roll, phi.to_degrees() * (now.accel.y / down * 10.0).abs());
        smooth(&self.pitch, -theta.to_degrees() * (now.accel.x / down * 10.0).abs());

        let mut target = card_heading(now.heading_mag.to_radians(), theta, phi, now.dip.to_radians());
        target -= self.card_error(target);
        let old = self.indicated.get();
        if now.snap {
            self.rate = 0.0;
            self.indicated.set(compass(target));
        } else {
            self.rate = now.lag(self.rate, signed(target - old), now.dt / 5.0);
            self.indicated.set(compass(old + self.rate * now.dt));
        }
    }
}

pub struct Clock {
    serviceable: Node,
    offset: Node,
    /// Seconds since midnight UTC, and the zone, from whichever of these the simulator provides.
    day_seconds: Node,
    time: [Node; 3],
    month: Node,
    zone: Node,
    /// Counted here when nobody says what time it is.
    own_seconds: f64,
    sec: Node,
    min: Node,
    hour: Node,
    local_hour: Node,
    text: Node,
    short: Node,
    local_short: Node,
}
impl Clock {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "clock");
        let p = &spec.props;
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            offset: preset(root.child("offset-sec"), 0.0),
            day_seconds: p.node("/sim/time/utc/day-seconds"),
            time: ["hour", "minute", "second"].map(|n| p.node(&format!("/sim/time/utc/{n}"))),
            month: p.node("/sim/time/utc/month"),
            zone: p.node("/sim/time/local-offset"),
            own_seconds: 12.0 * 3600.0,
            sec: root.child("indicated-sec"),
            min: root.child("indicated-min"),
            hour: root.child("indicated-hour"),
            local_hour: root.child("local-hour"),
            text: root.child("indicated-string"),
            short: root.child("indicated-short-string"),
            local_short: root.child("local-short-string"),
        }
    }
}
impl Instrument for Clock {
    fn update(&mut self, now: &Now) {
        if !self.serviceable.bool() {
            put_str(&self.text, "");
            return;
        }
        self.own_seconds += now.dt;
        let [h, m, s] = &self.time;
        let utc = if self.day_seconds.has_value() {
            self.day_seconds.get()
        } else if h.has_value() {
            h.get() * 3600.0 + m.get() * 60.0 + s.get()
        } else {
            self.own_seconds
        };
        // Central European time: an hour ahead of UTC, two in summer.
        let zone = if self.zone.has_value() {
            self.zone.get()
        } else if (4.0..=10.0).contains(&self.month.get()) {
            7200.0
        } else {
            3600.0
        };
        let shown = utc.floor() as i64 + self.offset.get() as i64;
        let t = shown.rem_euclid(86400);
        let (hour, min, sec) = (t / 3600, t / 60 % 60, t % 60);
        let local = (hour + zone as i64 / 3600).rem_euclid(24);
        if self.sec.has_value() && self.sec.get() as i64 == shown && self.local_hour.get() as i64 == local {
            return;
        }
        self.sec.set_int(shown as i32);
        self.min.set_int(min as i32);
        self.hour.set_int(hour as i32);
        self.local_hour.set_int(local as i32);
        put_str(&self.text, &format!("{hour:02}:{min:02}:{sec:02}"));
        put_str(&self.short, &format!("{hour:02}:{min:02}"));
        put_str(&self.local_short, &format!("{local:02}:{min:02}"));
    }
}

/// Height above the ground straight below, within the set's range.
pub struct RadarAltimeter {
    serviceable: Node,
    height: Node,
    max_m: f64,
}
impl RadarAltimeter {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "radar-altimeter");
        Self { serviceable: preset_bool(root.child("serviceable"), true), height: root.child("radar-altitude-ft"), max_m: spec.number("max-range-m", 1500.0) }
    }
}
impl Instrument for RadarAltimeter {
    fn update(&mut self, now: &Now) {
        if self.serviceable.bool() {
            // Banked or pitched, the beam meets the ground further away.
            let lean = (now.pitch.to_radians().cos() * now.roll.to_radians().cos()).max(0.5);
            self.height.set((now.agl_ft / lean).clamp(0.0, self.max_m / 0.3048));
        }
    }
}
