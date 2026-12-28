//! Pitot, static and vacuum systems, and the instruments that live on them.
use crate::env::Now;
use crate::util::{Spec, preset, preset_bool};
use crate::Instrument;
use fdm::Node;

const INHG_TO_PA: f64 = 3386.388158;
const FEET: f64 = 0.3048;
/// Sea level pressure and density of the standard atmosphere.
const P0: f64 = 101325.0;
const RHO0: f64 = 1.225;
/// Gas constant, heat capacity and ratio of specific heats of air.
const R: f64 = 287.05287;
const GAMMA: f64 = 1.4;
const CP: f64 = 1004.685;
const KT: f64 = 1852.0 / 3600.0;

/// Altitude in feet at which the standard atmosphere has this pressure.
fn pressure_altitude_ft(inhg: f64) -> f64 {
    288.15 / 0.0065 * (1.0 - (inhg.max(0.1) / 29.921260).powf(0.190263)) / FEET
}

/// The static pressure an instrument feels. A port the aircraft's rules have not filled yet reads the outside air.
fn felt(port: &Node, now: &Now) -> f64 {
    let p = port.get();
    if p > 0.0 { p } else { now.pressure_inhg }
}

pub struct Pitot {
    serviceable: Node,
    total: Node,
    measured: Node,
    mach: Node,
    cas: Node,
    alpha: Node,
    beta: Node,
    stall_factor: f64,
}
impl Pitot {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("systems", "pitot");
        let p = &spec.props;
        let stall = spec.number("stall-deg", 60.0).to_radians().cos();
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            total: root.child("total-pressure-inhg"),
            measured: root.child("measured-total-pressure-inhg"),
            mach: p.node("/velocities/mach"),
            cas: p.node("/velocities/airspeed-kt"),
            alpha: p.node("/orientation/alpha-deg"),
            beta: p.node("/orientation/side-slip-deg"),
            stall_factor: if stall < 0.0 { 60f64.to_radians().cos() } else { stall },
        }
    }
}
impl Instrument for Pitot {
    fn update(&mut self, now: &Now) {
        if !self.serviceable.bool() {
            return;
        }
        let p = now.pressure_inhg;
        // How much of the airflow meets the tube head on; past the stall angle it only feels static pressure.
        let ahead = self.alpha.get().to_radians().cos() * self.beta.get().to_radians().cos().abs();
        let (mut total, mut measured) = (p, p);
        if ahead > self.stall_factor {
            if self.mach.has_value() {
                let mach = self.mach.get();
                total = p * (1.0 + 0.2 * mach * mach * ahead * ahead).powf(3.5);
                // Behind a normal shock wave (Rayleigh) when supersonic.
                measured = if mach > 1.0 { p * (1.2 * mach * mach).powf(3.5) * (2.8 / 2.4 * mach * mach - 0.4 / 2.4).powf(-2.5) } else { total };
            } else {
                // Without a Mach number, the impact pressure the calibrated airspeed stands for.
                let v = self.cas.get().max(0.0) * KT * ahead;
                let qc = P0 * ((1.0 + RHO0 * v * v / (7.0 * P0)).powf(3.5) - 1.0);
                total = p + qc / INHG_TO_PA;
                measured = total;
            }
        }
        self.total.set(total);
        self.measured.set(measured);
    }
}

pub struct Static {
    serviceable: Node,
    out: Node,
    mach: Node,
    alpha: Node,
    beta: Node,
    tau: f64,
    error: f64,
    /// 0 sheltered port, 1 on the fuselage (sideslip), 2 on the pitot tube (sideslip and angle of attack).
    kind: i32,
}
impl Static {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("systems", "static");
        let p = &spec.props;
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            out: root.child("pressure-inhg"),
            mach: p.node("/velocities/mach"),
            alpha: p.node("/orientation/alpha-deg"),
            beta: p.node("/orientation/side-slip-deg"),
            tau: spec.number("tau", 1.0).max(0.0),
            error: spec.number("error-factor", 0.0).clamp(0.0, 1.0),
            kind: spec.number("type", 0.0) as i32,
        }
    }
}
impl Instrument for Static {
    fn update(&mut self, now: &Now) {
        if !self.serviceable.bool() {
            return; // a blocked port keeps what it had
        }
        let mut p = now.pressure_inhg;
        let beta = self.beta.get().to_radians();
        let across = match self.kind {
            1 => beta.sin(),
            2 => (1.0 - (beta.cos() * self.alpha.get().to_radians().cos()).powi(2)).max(0.0).sqrt(),
            _ => 0.0,
        };
        // Position error: part of the impact pressure of the cross flow reaches the port.
        let mach = self.mach.get();
        p += p * ((1.0 + 0.2 * mach * mach * across * across).powf(3.5) - 1.0) * self.error;
        // Zero has never been filled.
        let before = if self.out.get() > 0.0 { self.out.get() } else { p };
        self.out.set(if self.tau > 0.0 { now.lag(before, p, now.dt / self.tau) } else { p });
    }
}

pub struct Vacuum {
    serviceable: Node,
    rpm: Vec<Node>,
    scale: f64,
    suction: Node,
}
impl Vacuum {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("systems", "vacuum");
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            rpm: spec.all("rpm").iter().map(|path| spec.props.node(path)).collect(),
            scale: spec.number("scale", 1.0),
            suction: root.child("suction-inhg"),
        }
    }
}
impl Instrument for Vacuum {
    fn update(&mut self, now: &Now) {
        // The pump follows whichever engine turns fastest.
        let rpm = self.rpm.iter().fold(0.0f64, |m, n| m.max(n.get() * self.scale));
        let suction = if self.serviceable.bool() && rpm > 0.0 {
            let most = 5.39 - 1.0 / (rpm * 0.00111);
            (now.pressure_inhg * rpm / (rpm + 4875.0)).min(most).max(0.0)
        } else {
            0.0
        };
        self.suction.set(suction);
    }
}

pub struct Airspeed {
    serviceable: Node,
    total: Node,
    static_port: Node,
    speed: Node,
    tas: Node,
    mach: Node,
    /// Overspeed needle: limit kt, limit Mach, altitude from which Mach rules, and where the result goes.
    limit: Option<(Node, Node, Node, Node, Node)>,
}
impl Airspeed {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "airspeed-indicator");
        let limit = spec.flag("has-overspeed-indicator").then(|| {
            (
                preset(root.child("ias-limit"), spec.number("ias-limit", 248.0)),
                preset(root.child("mach-limit"), spec.number("mach-limit", 0.48)),
                preset(root.child("alt-threshold"), spec.number("alt-threshold", 13200.0)),
                spec.source("pressure-alt-source", "/instrumentation/altimeter/pressure-alt-ft"),
                root.child("airspeed-limit-kt"),
            )
        });
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            total: spec.source("total-pressure", "/systems/pitot/total-pressure-inhg"),
            static_port: spec.source("static-pressure", "/systems/static/pressure-inhg"),
            speed: root.child("indicated-speed-kt"),
            tas: root.child("true-speed-kt"),
            mach: root.child("indicated-mach"),
            limit,
        }
    }
}
impl Instrument for Airspeed {
    fn update(&mut self, now: &Now) {
        if !self.serviceable.bool() {
            return;
        }
        let p = felt(&self.static_port, now);
        let total = if self.total.get() > 0.0 { self.total.get() } else { p };
        // Impact pressure, not dynamic pressure, gives calibrated airspeed.
        let qc = ((total - p) * INHG_TO_PA).max(0.0);
        let cas = (7.0 * P0 / RHO0 * ((1.0 + qc / P0).powf(1.0 / 3.5) - 1.0)).sqrt() / KT;
        let speed = now.lag(self.speed.get(), cas, now.dt * 50.0);
        self.speed.set(speed);

        let (pa, rho) = ((p * INHG_TO_PA).max(0.001), (now.density_slugft3 * 515.378819).max(0.001));
        let tas = (7.0 * pa / rho * ((1.0 + qc / pa).powf(1.0 / 3.5) - 1.0)).sqrt();
        let sound = (GAMMA * R * (now.temperature_c + 273.15).max(1.0)).sqrt();
        self.mach.set(tas / sound);
        self.tas.set(tas / KT);
        if let Some((ias, mach, threshold, altitude, out)) = &self.limit {
            let above = altitude.get() > threshold.get() && self.mach.get() > 0.0;
            out.set(if above { speed / self.mach.get() * mach.get() } else { ias.get() });
        }
    }
}

pub struct Altimeter {
    serviceable: Node,
    port: Node,
    inhg: Node,
    hpa: Node,
    /// The setting of the last frame, to see which of the two scales was turned.
    setting: f64,
    indicated: Node,
    pressure_alt: Node,
    mode_c: Option<Node>,
    mode_s: Option<Node>,
    tau: f64,
    quantum: f64,
    raw: f64,
    kollsman: f64,
}
const HPA_PER_INHG: f64 = INHG_TO_PA / 100.0;
impl Altimeter {
    pub fn new(spec: &Spec, default_name: &str, quantum: f64) -> Self {
        let root = spec.root("instrumentation", default_name);
        let (inhg, hpa) = (root.child("setting-inhg"), root.child("setting-hpa"));
        let setting = if inhg.has_value() { inhg.get() } else if hpa.has_value() { hpa.get() / HPA_PER_INHG } else { 29.921260 };
        inhg.set(setting);
        hpa.set(setting * HPA_PER_INHG);
        let encode = |path: &str, default: bool| spec.text(path, "").parse().unwrap_or(default);
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            port: spec.source("static-pressure", "/systems/static/pressure-inhg"),
            inhg,
            hpa,
            setting,
            indicated: root.child("indicated-altitude-ft"),
            pressure_alt: root.child("pressure-alt-ft"),
            mode_c: encode("encode-mode-c", true).then(|| root.child("mode-c-alt-ft")),
            mode_s: encode("encode-mode-s", false).then(|| root.child("mode-s-alt-ft")),
            tau: spec.number("tau", 0.1),
            quantum: spec.number("quantum", quantum),
            raw: 0.0,
            kollsman: 0.0,
        }
    }
    /// Takes over whichever setting the knob or a script changed.
    fn read_setting(&mut self) {
        if (self.inhg.get() - self.setting).abs() > 1e-6 {
            self.setting = self.inhg.get();
            self.hpa.set(self.setting * HPA_PER_INHG);
        } else if (self.hpa.get() - self.setting * HPA_PER_INHG).abs() > 1e-4 {
            self.setting = self.hpa.get() / HPA_PER_INHG;
            self.inhg.set(self.setting);
        }
    }
}
impl Instrument for Altimeter {
    fn update(&mut self, now: &Now) {
        self.read_setting();
        if !self.serviceable.bool() {
            return;
        }
        let ratio = if self.tau > 0.0 { now.dt / self.tau } else { 100.0 };
        self.raw = now.lag(self.raw, pressure_altitude_ft(felt(&self.port, now)), ratio);
        if let Some(c) = &self.mode_c {
            c.set(100.0 * (self.raw / 100.0).round());
        }
        if let Some(s) = &self.mode_s {
            s.set(10.0 * (self.raw / 10.0).round());
        }
        self.kollsman = now.lag(self.kollsman, pressure_altitude_ft(self.setting), ratio);
        let alt = if self.quantum > 0.0 { self.quantum * (self.raw / self.quantum).round() } else { self.raw };
        self.pressure_alt.set(alt);
        self.indicated.set(alt - self.kollsman);
    }
}

/// A sealed case that leaks through a pinhole: the needle shows the pressure difference, so it lags like a real one.
pub struct VerticalSpeed {
    serviceable: Node,
    port: Node,
    fpm: Node,
    mps: Node,
    kts: Node,
    /// Case pressure (Pa), air density and mass in it, and the flow out of the pinhole (kg/s).
    pressure: f64,
    density: f64,
    mass: f64,
    flow: f64,
}
const CASE_VOLUME: f64 = 1.25e-4;
const ORIFICE_AREA: f64 = 7.853982e-9;
/// Feet per minute per square root of a pascal across the pinhole.
const FPM_PER_ROOT_PA: f64 = 189.145628;
impl VerticalSpeed {
    pub fn new(spec: &Spec) -> Self {
        let root = spec.root("instrumentation", "vertical-speed-indicator");
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            port: spec.source("static-pressure", "/systems/static/pressure-inhg"),
            fpm: root.child("indicated-speed-fpm"),
            mps: root.child("indicated-speed-mps"),
            kts: root.child("indicated-speed-kts"),
            pressure: 0.0,
            density: 0.0,
            mass: 0.0,
            flow: 0.0,
        }
    }
    fn fill(&mut self, pascal: f64, kelvin: f64) {
        self.pressure = pascal;
        self.density = pascal / (kelvin * R);
        self.mass = self.density * CASE_VOLUME;
        self.flow = 0.0;
    }
    fn leak(&mut self, outside: f64, dt: f64) {
        self.mass -= self.flow * dt;
        let density = self.mass / CASE_VOLUME;
        self.pressure *= (density / self.density).powf(GAMMA);
        self.density = density;
        let kelvin = self.pressure / (density * R);
        let diff = self.pressure - outside;
        let sign = if diff > 0.0 { 1.0 } else { -1.0 };
        let mach = if diff.abs() < 0.01 {
            0.0
        } else {
            (2.0 * CP / (GAMMA * R) * ((outside / self.pressure).powf((GAMMA - 1.0) / GAMMA) - 1.0)).abs().sqrt()
        };
        self.flow = sign * self.pressure / kelvin.sqrt() * (GAMMA / R).sqrt() * mach
            * (1.0 + (GAMMA - 1.0) / 2.0 * mach * mach).powf(-(GAMMA + 1.0) / (2.0 * (GAMMA - 1.0)))
            * ORIFICE_AREA;
    }
    fn show(&self, outside: f64) {
        let diff = self.pressure - outside;
        let fpm = diff.signum() * diff.abs().sqrt() * FPM_PER_ROOT_PA;
        self.fpm.set(fpm);
        self.mps.set(fpm / 60.0 * FEET);
        self.kts.set(fpm / 60.0 * 0.592484);
    }
}
impl Instrument for VerticalSpeed {
    fn update(&mut self, now: &Now) {
        if !self.serviceable.bool() {
            return;
        }
        let outside = felt(&self.port, now) * INHG_TO_PA;
        let kelvin = now.temperature_c + 273.15;
        if now.snap {
            // The difference a steady climb at the present rate would have built up.
            let fpm = now.climb_fps * 60.0;
            self.fill(outside + fpm.signum() * (fpm / FPM_PER_ROOT_PA).powi(2), kelvin);
        } else if self.pressure < 1e-3 {
            self.fill(outside, kelvin);
        }
        // Small steps keep the leak stable through a stutter.
        let steps = (now.dt / 0.02).ceil() as u32;
        for _ in 0..steps {
            self.leak(outside, now.dt / steps as f64);
        }
        self.show(outside);
    }
}
