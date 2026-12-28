//! How the controls answer: dead zones and curves for devices, the movement of a hand for keys, and the rudder help.
use bevy::math::DVec2;
use common::sim::Flight;

/// Dead zone, then a blend of straight line and cube (`curve` 0 to 1), so small movements stay small.
pub fn curve(v: f64, dead: f64, curve: f64) -> f64 {
    let t = ((v.abs() - dead) / (1.0 - dead).max(1e-3)).clamp(0.0, 1.0);
    v.signum() * ((1.0 - curve) * t + curve * t * t * t)
}
/// Moves `from` towards `to` by at most `step`.
pub fn approach(from: f64, to: f64, step: f64) -> f64 { from + (to - from).clamp(-step, step) }
/// The share of the way to cover in `dt` seconds with time constant `tau`; the same motion at any frame rate.
pub fn ease(dt: f64, tau: f64) -> f64 { 1.0 - (-dt / tau.max(1e-6)).exp() }
/// How far a key may move the stick: the faster the air, the less it takes.
pub fn reach(ias_kt: f64) -> f64 { (65.0 / ias_kt.max(1.0)).clamp(0.4, 1.0) }

/// The same for the elevator. A stick is pushed against the air, which pushes back with the square of its speed: what lifts the nose gently on the approach would tear at the wings in a dive.
pub fn pull(ias_kt: f64) -> f64 { (68.0 / ias_kt.max(1.0)).powi(2).clamp(0.14, 1.0) }

/// One control moved by two keys, the way a hand would: it starts gently, speeds up while held, and drifts back when let go.
#[derive(Clone, Copy, Default, Debug)]
pub struct KeyAxis { pub value: f64, held: f64, last: f64 }
impl KeyAxis {
    /// `dir` is -1, 0 or 1. `rate` is full travels per second once moving, `limit` how far the keys reach.
    pub fn step(&mut self, dir: f64, dt: f64, rate: f64, limit: f64) -> f64 {
        if dir != self.last { self.held = 0.0; self.last = dir }
        if dir == 0.0 {
            // Back to centre: quickly from far out, softly at the end.
            self.value = approach(self.value, 0.0, (0.25 + 2.5 * self.value.abs()) * dt);
        } else {
            self.held += dt;
            let ramp = 0.3 + 0.7 * (self.held / 0.5).min(1.0);
            // Reversing first lets the control run back, which is quicker than pushing.
            let back = if self.value * dir < 0.0 { 2.5 } else { 1.0 };
            self.value = approach(self.value, dir * limit, rate * ramp * back * dt);
        }
        self.value
    }
}

/// The steering wheel held by the mouse: it stays where the mouse puts it, and goes back to the middle when it is let go.
#[derive(Clone, Copy, Default, Debug)]
pub struct MouseStick { pub at: DVec2 }
impl MouseStick {
    /// `moved` in the mouse's own counts, right and down positive. Returns the same directions from -1 to 1.
    pub fn step(&mut self, moved: DVec2, held: bool, dt: f64, sensitivity: f64, spring: DVec2) -> DVec2 {
        // Counts from the middle to the stop: 1950 at the slowest setting, 650 in the middle, 217 at the quickest.
        self.at = (self.at + moved / (650.0 * 3f64.powf(1.0 - 2.0 * sensitivity))).clamp(DVec2::NEG_ONE, DVec2::ONE);
        // An airliner's stick is on springs: seconds for each direction, 0 where it stays put.
        for i in 0..2 { if held && spring[i] > 0.0 && moved[i] == 0.0 { self.at[i] *= 1.0 - ease(dt, spring[i]); if self.at[i].abs() < 0.004 { self.at[i] = 0.0 } } }
        if !held { self.at *= 1.0 - ease(dt, 0.25); if self.at.abs().max_element() < 0.004 { self.at = DVec2::ZERO } }
        // A little room around the middle makes it easy to find.
        DVec2::new(curve(self.at.x, 0.03, 0.55), curve(self.at.y, 0.03, 0.55))
    }
}

/// The sidestick of an airliner that flies by wire. Its computers turn a pushed stick into a rate of roll and hold the bank when it is let go,
/// so for the mouse, whose place means how steeply to bank, somebody has to push the stick until the bank is there.
#[derive(Clone, Copy, Default, Debug)]
pub struct Sidestick { led: bool, out: f64 }
impl Sidestick {
    /// The steepest bank the computers allow, and the one they return to by themselves.
    pub const STEEPEST: f64 = 67.0; const HELD: f64 = 33.0;
    /// `wheel` is the mouse from -1 to 1, `moved` whether it moved sideways, `other` what keys and devices ask for.
    pub fn roll(&mut self, wheel: f64, moved: bool, other: f64, f: &Flight, dt: f64) -> f64 {
        if other.abs() > 0.02 || f.autopilot || f.on_ground { self.led = false } else if moved { self.led = true }
        let want = if f.on_ground { wheel * 0.5 } else if self.led {
            let bank = wheel * Self::STEEPEST; let lead = ((bank.abs() - Self::HELD) / (Self::STEEPEST - Self::HELD)).max(0.0) * bank.signum();
            (lead + (bank - f.roll) * 0.13 + f.spin.z.to_degrees() * 0.018).clamp(-1.0, 1.0)
        } else { 0.0 };
        self.out += (want - self.out) * ease(dt, 0.07); (self.out + other).clamp(-1.0, 1.0)
    }
}
/// How much of an airliner's nose wheel a turn can use before it throws the passengers about: an eighth of a g. The tiller reaches 75 degrees up to 20 kt, 6 at 40 and nothing at 130.
pub fn taxi(gs_kt: f64) -> f64 {
    let v = gs_kt * 0.5144; let reach = if gs_kt < 20.0 { 75.0 } else if gs_kt < 40.0 { 75.0 - (gs_kt - 20.0) * 3.45 } else { 6.0 };
    // Rolling fast, the same pedals move the rudder, which needs its travel.
    if gs_kt > 60.0 { 0.5 } else { ((15.5 / (v * v).max(0.1)).atan().to_degrees() / reach).clamp(0.12, 1.0) }
}

/// Rudder for a pilot without pedals: it keeps the ball centred in the air and helps hold the runway on the ground.
#[derive(Clone, Copy, Default, Debug)]
pub struct AutoRudder { integral: f64, out: f64, heading: Option<f64> }
impl AutoRudder {
    /// `busy` while the pilot is using the rudder themself. Returns what to add to the pedals.
    pub fn step(&mut self, f: &Flight, busy: bool, dt: f64) -> f64 {
        let mut want = 0.0;
        if f.on_ground {
            self.integral = 0.0;
            // Only when rolling fast enough to be a take-off or a landing; taxiing stays the pilot's.
            if busy || f.gs_kt < 8.0 || (f.gs_kt < 28.0 && f.throttle < 0.5) { self.heading = None }
            else {
                let held = *self.heading.get_or_insert(f.heading);
                let off = (held - f.heading + 540.0).rem_euclid(360.0) - 180.0;
                if off.abs() > 12.0 { self.heading = None } else { want = (off * 0.05 + f.spin.y * 1.6).clamp(-0.45, 0.45) }
            }
        } else {
            self.heading = None;
            if busy || f.ias_kt < 30.0 { self.integral = approach(self.integral, 0.0, dt) }
            else {
                let ball = -f.g.x;
                self.integral = (self.integral + ball * 1.2 * dt).clamp(-0.4, 0.4);
                want = (ball * 1.2 + self.integral).clamp(-0.6, 0.6);
            }
        }
        if busy { want = 0.0 }
        self.out += (want - self.out) * ease(dt, 0.15);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn curves() {
        assert_eq!(curve(0.05, 0.1, 0.6), 0.0);
        assert!((curve(1.0, 0.1, 0.6) - 1.0).abs() < 1e-9 && (curve(-1.0, 0.1, 0.6) + 1.0).abs() < 1e-9);
        assert!(curve(0.5, 0.0, 0.6) < 0.3 && curve(0.5, 0.0, 0.0) == 0.5);
        let mut last = -1.1; for i in -100..=100 { let v = curve(i as f64 / 100.0, 0.08, 0.7); assert!(v >= last); last = v }
    }
    #[test] fn keys_ramp_up_and_return() {
        let mut k = KeyAxis::default(); let dt = 1.0 / 60.0;
        let first = k.step(1.0, dt, 1.4, 1.0); assert!(first > 0.0 && first < 0.012, "a tap is small: {first}");
        for _ in 0..12 { k.step(1.0, dt, 1.4, 1.0); } assert!(k.value > 0.08 && k.value < 0.3, "never on-off: {}", k.value);
        for _ in 0..120 { k.step(1.0, dt, 1.4, 1.0); } assert_eq!(k.value, 1.0);
        k.step(0.0, dt, 1.4, 1.0); assert!(k.value > 0.9);
        for _ in 0..180 { k.step(0.0, dt, 1.4, 1.0); } assert_eq!(k.value, 0.0);
        let mut fast = KeyAxis::default(); for _ in 0..300 { fast.step(1.0, dt, 1.4, reach(140.0)); } assert!((fast.value - 65.0 / 140.0).abs() < 1e-9);
        assert_eq!(reach(0.0), 1.0);
    }
    #[test] fn keys_move_alike_at_any_frame_rate() {
        let run = |fps: f64| { let mut k = KeyAxis::default(); for _ in 0..(fps * 0.6) as usize { k.step(1.0, 1.0 / fps, 1.0, 1.0); } k.value };
        assert!((run(20.0) - run(200.0)).abs() < 0.05, "{} {}", run(20.0), run(200.0));
    }
    #[test] fn auto_rudder_opposes_the_slip() {
        let mut r = AutoRudder::default();
        let mut f = Flight { ias_kt: 90.0, ..Default::default() }; f.g.x = -0.1;
        for _ in 0..60 { r.step(&f, false, 1.0 / 60.0); } assert!(r.out > 0.1, "right rudder for a ball out to the right: {}", r.out);
        for _ in 0..90 { r.step(&f, true, 1.0 / 60.0); } assert!(r.out.abs() < 1e-3, "the pilot's feet win: {}", r.out);
    }
    #[test] fn auto_rudder_holds_the_runway_but_leaves_taxiing_alone() {
        let mut r = AutoRudder::default(); let dt = 1.0 / 60.0;
        let mut f = Flight { on_ground: true, gs_kt: 40.0, heading: 220.0, throttle: 1.0, ..Default::default() };
        r.step(&f, false, dt); f.heading = 217.0;
        for _ in 0..60 { r.step(&f, false, dt); } assert!(r.out > 0.1, "{}", r.out);
        f.gs_kt = 12.0; f.throttle = 0.2; for _ in 0..90 { r.step(&f, false, dt); } assert!(r.out.abs() < 1e-3);
    }
}
