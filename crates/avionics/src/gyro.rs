//! The gyroscopic instruments: attitude, directional gyro, the older heading indicator and the turn indicator.
use crate::env::Now;
use crate::util::{Power, Spec, compass, preset, preset_bool, signed};
use crate::Instrument;
use fdm::Node;

/// One frame of a gyro's rotor. `drive` is the share of full speed its suction or current can hold; `up` and `down`
/// are the seconds to reach and lose full speed. Returns the new speed, 0 to 1.
fn spin_step(spin: f64, drive: f64, up: f64, down: f64, serviceable: bool, dt: f64) -> f64 {
    if !serviceable {
        return 0.0; // a broken gyro stops dead
    }
    let decay = dt / down;
    let mut spin = spin - decay;
    let step = decay + dt / up * drive;
    if spin + step <= drive {
        spin += step;
    }
    spin.clamp(0.0, 1.0)
}

/// Spin-up and spin-down times, from the file unless a property already says.
fn times(spec: &Spec, root: &Node) -> (Node, Node) {
    let gyro = root.child("gyro");
    (
        preset(gyro.child("spin-up-sec"), spec.number("gyro/spin-up-sec", 4.0)),
        preset(gyro.child("spin-down-sec"), spec.number("gyro/spin-down-sec", 180.0)),
    )
}

/// Settles a tumbled gyro slowly, or at once when caged.
fn re_erect(tumble: f64, caged: bool, dt: f64) -> f64 {
    let step = dt / if caged { 1.0 } else { 300.0 };
    if tumble.abs() > step { tumble - step.copysign(tumble) } else { tumble }
}

pub struct Attitude {
    serviceable: Node,
    suction: Node,
    min_vacuum: Node,
    spin: Node,
    up: Node,
    down: Node,
    spin_threshold: f64,
    max_roll_error: f64,
    max_pitch_error: f64,
    tumble_flag: Node,
    tumble: Node,
    caged: Node,
    internal_pitch: Node,
    internal_roll: Node,
    pitch: Node,
    roll: Node,
}
impl Attitude {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "attitude-indicator");
        let config = root.child("config");
        let limit = |name: &str, default: f64| config.find(name).filter(|n| n.has_value()).map_or_else(|| spec.number(&format!("limits/{name}"), default), |n| n.get());
        let (up, down) = times(spec, &root);
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            suction: spec.source("suction", "/systems/vacuum/suction-inhg"),
            min_vacuum: preset(root.child("minimum-vacuum"), spec.number("minimum-vacuum", 4.5)),
            spin: root.child("spin"),
            up,
            down,
            spin_threshold: limit("spin-thresh", 0.8),
            max_roll_error: limit("max-roll-error-deg", 40.0),
            max_pitch_error: limit("max-pitch-error-deg", 12.0),
            tumble_flag: config.child("tumble-flag"),
            tumble: root.child("tumble-norm"),
            caged: root.child("caged-flag"),
            internal_pitch: root.child("internal-pitch-deg"),
            internal_roll: root.child("internal-roll-deg"),
            pitch: root.child("indicated-pitch-deg"),
            roll: root.child("indicated-roll-deg"),
        }
    }
}
impl Instrument for Attitude {
    fn settle(&mut self) {
        self.spin.set(1.0);
        self.tumble.set(0.0);
    }
    fn update(&mut self, now: &Now) {
        let drive = self.suction.get() / self.min_vacuum.get().max(0.1);
        let spin = if now.snap { self.spin.get() } else { spin_step(self.spin.get(), drive, self.up.get(), self.down.get(), self.serviceable.bool(), now.dt) };
        self.spin.set(spin);
        let (mut roll, caged) = (now.roll, self.caged.bool());
        if self.tumble_flag.bool() {
            let mut tumble = self.tumble.get();
            // Banking past 45 degrees knocks the gyro over, the more the further.
            if roll.abs() > 45.0 {
                let target = ((roll.abs() - 45.0) / 45.0).powi(2).copysign(roll);
                if target.abs() > tumble.abs() {
                    tumble = target.clamp(-1.0, 1.0);
                }
            }
            tumble = re_erect(tumble, caged, now.dt);
            roll += tumble * 45.0;
            self.tumble.set(tumble);
        }
        if caged {
            self.internal_roll.set(0.0);
            self.internal_pitch.set(0.0);
            return;
        }
        // A slow rotor follows the horizon sluggishly. The original takes this step once a frame at about 60 a second.
        let ratio = spin.powi(6) * now.dt * 60.0;
        let roll = signed(now.lag_angle(self.internal_roll.get(), roll, ratio));
        let pitch = now.lag(self.internal_pitch.get(), now.pitch, ratio);
        self.internal_roll.set(roll);
        self.internal_pitch.set(pitch);
        let lost = ((self.spin_threshold - spin) / self.spin_threshold).max(0.0).powi(2);
        self.roll.set(roll + lost * self.max_roll_error);
        self.pitch.set(pitch + lost * self.max_pitch_error);
    }
}

pub struct DirectionalGyro {
    power: Power,
    /// Suction and the least of it that spins the rotor up; electric gyros have none.
    vacuum: Option<(Node, Node)>,
    source: Node,
    spin: Node,
    up: Node,
    down: Node,
    min_spin: Node,
    yaw_factor: Node,
    yaw_limit: Node,
    g_factor: Node,
    g_lower: Node,
    g_upper: Node,
    g_tumble: Node,
    g_filter: Node,
    offset: Node,
    align: Node,
    error: Node,
    caged: Node,
    tumble_flag: Node,
    tumble: Node,
    latitude_nut: Node,
    drift: Node,
    wander: Node,
    indicated: Node,
    bug: Node,
    bug_error: Node,
    nav_course: Node,
    nav_error: Node,
    last_heading: f64,
    last_shown: f64,
    last_g: f64,
    /// Heading at the moment of caging, to be taken out again on release.
    caged_at: Option<f64>,
    started: bool,
}
impl DirectionalGyro {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "heading-indicator-dg");
        let suction = spec.text("suction", "");
        let power = if suction.is_empty() { Power::new(spec, &root, "/systems/electrical/outputs/DG") } else { Power::new(spec, &root, &suction) };
        let vacuum = (!suction.is_empty()).then(|| (spec.props.node(&suction), preset(root.child("minimum-vacuum"), spec.number("minimum-vacuum", 4.5))));
        let limits = root.child("limits");
        let limit = |name: &str, default: f64| preset(limits.child(name), spec.number(&format!("limits/{name}"), default));
        let (up, down) = times(spec, &root);
        let p = &spec.props;
        Self {
            power,
            vacuum,
            source: spec.source("heading-source", "/orientation/heading-deg"),
            spin: root.child("spin"),
            up,
            down,
            min_spin: preset(root.child("gyro").child("minimum-spin"), spec.number("gyro/minimum-spin-norm", 0.9)),
            yaw_factor: limit("yaw-error-factor", 0.033),
            yaw_limit: limit("yaw-limit-rate", 5.0),
            g_factor: limit("g-error-factor", 0.033),
            g_lower: limit("g-limit-lower", -0.5),
            g_upper: limit("g-limit-upper", 1.5),
            g_tumble: limit("g-limit-tumble-factor", 1.5),
            g_filter: limit("g-filter-time", 10.0),
            offset: preset(root.child("offset-deg"), 0.0),
            align: preset(root.child("align-deg"), 0.0),
            error: root.child("error-deg"),
            caged: root.child("caged-flag"),
            tumble_flag: root.child("tumble-flag"),
            tumble: root.child("tumble-norm"),
            latitude_nut: root.child("latitude-nut-setting"),
            drift: root.child("drift-per-hour-deg"),
            wander: root.child("transport-wander-per-hour-deg"),
            indicated: root.child("indicated-heading-deg"),
            bug: p.node("/autopilot/settings/heading-bug-deg"),
            bug_error: root.child("heading-bug-error-deg"),
            nav_course: p.node("/instrumentation/nav/radials/selected-deg"),
            nav_error: root.child("nav1-course-error-deg"),
            last_heading: 0.0,
            last_shown: 0.0,
            last_g: 1.0,
            caged_at: None,
            started: false,
        }
    }
}
impl Instrument for DirectionalGyro {
    fn settle(&mut self) {
        self.spin.set(1.0);
        self.offset.set(0.0);
        self.error.set(0.0);
        self.tumble.set(0.0);
        self.tumble_flag.set_bool(false);
        // A pilot sets the dial to the compass before taking off.
        self.align.set(0.0);
        self.started = false;
    }
    fn update(&mut self, now: &Now) {
        let mut heading = self.source.get();
        if !self.started {
            (self.last_heading, self.last_shown, self.last_g, self.started) = (heading, heading, now.g, true);
            if now.snap {
                self.align.set(signed(-now.magvar));
            }
        }
        let on = self.power.on();
        let drive = match &self.vacuum {
            Some((suction, least)) => on as u8 as f64 * suction.get() / least.get().max(0.1),
            None => on as u8 as f64,
        };
        let spin = if now.snap { self.spin.get() } else { spin_step(self.spin.get(), drive, self.up.get(), self.down.get(), true, now.dt) };
        self.spin.set(spin);
        let caged = self.caged.bool();
        let factor = if caged { 0.0 } else { spin.powi(6) };
        // The Earth turns under the gyro (unless the latitude nut cancels it), and flying east or west does too.
        let latitude = now.lat.to_radians();
        let drift = (-15.0 * latitude.sin() + 15.0 * self.latitude_nut.get().to_radians().sin()) * factor;
        let wander = -now.east_fps * 0.592484 * latitude.tan() / 60.0 * factor;
        self.drift.set(drift);
        self.wander.set(wander);
        let mut offset = self.offset.get() + (drift + wander) * now.dt / 3600.0;
        // A slow or caged rotor is dragged round with the case.
        if spin < self.min_spin.get() || caged {
            offset += signed(self.last_heading - heading) * (1.0 - factor) * now.dt;
            if caged && self.caged_at.is_none() {
                self.caged_at = Some(heading);
            }
        }
        self.last_heading = heading;
        if !caged && let Some(at) = self.caged_at.take() {
            offset += at - heading;
        }
        offset = signed(offset);
        self.offset.set(offset);

        let mut error = self.error.get();
        if now.yaw_rate.abs() > self.yaw_limit.get() {
            error -= self.yaw_factor.get() * now.yaw_rate * now.dt * factor;
        }
        let filter = self.g_filter.get();
        let g = if filter > 0.0 { now.lag(self.last_g, now.g, now.dt * filter) } else { now.g };
        self.last_g = g;
        let (lower, upper) = (self.g_lower.get(), self.g_upper.get());
        if g > upper || g < lower {
            error += self.g_factor.get() * g * now.dt * factor;
        }
        let (tumble_low, tumble_high) = (lower * self.g_tumble.get(), upper * self.g_tumble.get());
        let exceed = if g > tumble_high { g / tumble_high } else if g < tumble_low { g / tumble_low } else { 0.0 };
        if exceed > 0.0 && !caged && !now.snap {
            self.tumble_flag.set_bool(true);
        }
        if self.tumble_flag.bool() {
            let mut tumble = self.tumble.get().max(exceed / 2.0).clamp(-1.0, 1.0);
            tumble = re_erect(tumble, caged, now.dt);
            if tumble.abs() < 0.01 {
                tumble = 0.0;
                self.tumble_flag.set_bool(false);
            }
            error += tumble * 720.0 * now.dt;
            self.tumble.set(tumble);
        }
        error = signed(error);
        self.error.set(error);

        heading = signed(now.lag_angle(self.last_shown, heading, now.dt * 100.0 * factor));
        self.last_shown = heading;
        let shown = compass(heading + offset + self.align.get() + error);
        self.indicated.set(shown);
        if self.bug.has_value() {
            self.bug_error.set(signed(self.bug.get() - shown));
        }
        if self.nav_course.has_value() {
            self.nav_error.set(signed(self.nav_course.get() - shown));
        }
    }
}

/// The simpler vacuum heading indicator, with a steady drift of a turn a day.
pub struct HeadingIndicator {
    serviceable: Node,
    suction: Node,
    spin: Node,
    offset: Node,
    indicated: Node,
    bug: Node,
    bug_error: Node,
    last: f64,
    started: bool,
}
impl HeadingIndicator {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "heading-indicator");
        let magvar = spec.props.get("/environment/magnetic-variation-deg");
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            suction: spec.source("suction", "/systems/vacuum/suction-inhg"),
            spin: root.child("spin"),
            offset: preset(root.child("offset-deg"), -magvar),
            indicated: root.child("indicated-heading-deg"),
            bug: root.child("heading-bug-deg"),
            bug_error: root.child("heading-bug-error-deg"),
            last: 0.0,
            started: false,
        }
    }
}
impl Instrument for HeadingIndicator {
    fn settle(&mut self) {
        self.spin.set(1.0);
        self.started = false;
    }
    fn update(&mut self, now: &Now) {
        if !self.started {
            (self.last, self.started) = (now.heading, true);
            if now.snap {
                self.offset.set(-now.magvar);
            }
        }
        let spin = if now.snap { self.spin.get() } else { spin_step(self.spin.get(), self.suction.get() / 5.0, 4.0, 180.0, self.serviceable.bool(), now.dt) };
        self.spin.set(spin);
        let offset = self.offset.get() - now.dt * 0.25 / 60.0;
        self.offset.set(offset % 360.0);
        self.last = compass(now.lag_angle(self.last, now.heading, now.dt * 100.0 * spin.powi(6)));
        let shown = compass(self.last + offset);
        self.indicated.set(shown);
        self.bug_error.set(signed(self.bug.get() - shown));
    }
}

pub struct TurnIndicator {
    power: Power,
    spin: Node,
    up: Node,
    down: Node,
    valid_from: Node,
    valid: Node,
    rate: Node,
    most: f64,
}
impl TurnIndicator {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "turn-indicator");
        let gyro = root.child("gyro");
        let (up, down) = times(spec, &root);
        Self {
            power: Power::new(spec, &root, "/systems/electrical/outputs/turn-coordinator"),
            spin: gyro.child("spin"),
            up,
            down,
            valid_from: preset(gyro.child("gyro-spin-valid-norm"), spec.number("gyro/gyro-spin-valid-norm", 0.93)),
            valid: root.child("is-valid"),
            rate: root.child("indicated-turn-rate"),
            most: spec.number("max-indicated-degsec", 6.0),
        }
    }
}
impl Instrument for TurnIndicator {
    fn settle(&mut self) {
        self.spin.set(1.0);
    }
    fn update(&mut self, now: &Now) {
        let drive = self.power.on() as u8 as f64;
        let spin = if now.snap { self.spin.get() } else { spin_step(self.spin.get(), drive, self.up.get(), self.down.get(), true, now.dt) };
        self.spin.set(spin);
        self.valid.set_bool(spin >= self.valid_from.get());
        let response = 1.0 - (1.0 - spin).powi(3);
        // The tilted gimbal feels a little of the roll as well as the turn.
        let (yaw, roll) = (now.yaw_rate, 0.15 * now.roll_rate);
        let sign = if roll.abs() > yaw.abs() { roll } else { yaw };
        let rate = (response * yaw.hypot(roll)).copysign(sign).clamp(-self.most, self.most);
        // A stopped rotor lets the needle fall to one side.
        let target = rate - (1.0 - response) * self.most;
        self.rate.set(now.lag(self.rate.get(), target, now.dt * 0.5));
    }
}
