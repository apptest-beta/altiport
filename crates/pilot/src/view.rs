//! The geometry of the cameras: where a head, a chase plane or a tripod puts the eye, and how a head moves.
use bevy::math::{DQuat, DVec3};
use common::geo;

/// Heading and pitch in radians of a direction given in a place's own level axes (x east, y up, z south).
pub fn angles(d: DVec3) -> (f64, f64) { (d.x.atan2(-d.z), d.y.atan2(d.x.hypot(d.z))) }
/// Camera axes for a level frame: no roll ever, so the horizon stays flat.
pub fn horizon(level: DQuat, heading: f64, pitch: f64) -> DQuat { level * DQuat::from_rotation_y(-heading) * DQuat::from_rotation_x(pitch) }
/// The level frame at a point of the map.
pub fn level_at(p: DVec3) -> DQuat { let (lat, lon, _) = geo::from_map(p); geo::level(lat, lon) }
/// Looking from one map point at another with the horizon level.
pub fn look_at(from: DVec3, to: DVec3) -> DQuat {
    let level = level_at(from);
    let (h, p) = angles(level.inverse() * (to - from));
    horizon(level, h, p)
}
/// The eye of someone sitting in the aircraft: `seat` and `head` in body axes, `yaw` to the right and `pitch` up from straight ahead.
pub fn seated(pos: DVec3, rot: DQuat, seat: DVec3, head: DVec3, yaw: f64, pitch: f64) -> (DVec3, DQuat) {
    // Turning the neck also carries the eyes a little round and forward of the headrest.
    let neck = DVec3::new(yaw.sin() * 0.07, 0.0, (1.0 - yaw.cos()) * -0.03);
    (pos + rot * (seat + head + neck), (rot * DQuat::from_rotation_y(-yaw) * DQuat::from_rotation_x(pitch)).normalize())
}
/// Lifts a point that would be less than `clear` metres above the ground.
pub fn above(p: DVec3, clear: f64, ground: impl Fn(f64, f64) -> f64) -> DVec3 {
    let (lat, lon, h) = geo::from_map(p);
    let floor = ground(lat, lon) + clear;
    if h >= floor { p } else { p + geo::level(lat, lon) * DVec3::Y * (floor - h) }
}

/// A weight on a damped spring, stepped finely enough to behave the same at any frame rate.
#[derive(Clone, Copy, Default, Debug)]
pub struct Spring { pub pos: DVec3, pub vel: DVec3 }
impl Spring {
    /// `hz` is how quickly it swings, `damping` 1 settles without overshoot.
    pub fn step(&mut self, target: DVec3, hz: f64, damping: f64, dt: f64) -> DVec3 {
        let dt = dt.clamp(0.0, 0.2);
        let n = (dt * 240.0).ceil().max(1.0);
        let (h, w) = (dt / n, std::f64::consts::TAU * hz);
        for _ in 0..n as u32 {
            self.vel += ((target - self.pos) * w * w - self.vel * 2.0 * damping * w) * h;
            self.pos += self.vel * h;
        }
        self.pos
    }
}

/// Where the head hangs for what the body feels (`g` in body axes): pushed down in a pull-up, back under power.
pub fn head_target(g: DVec3, amount: f64) -> DVec3 { (-(g - DVec3::Y) * 0.035 * amount).clamp_length_max(0.05) }

/// The buzz of the engine and the rumble of the wheels as eye offset (metres) and nod and tilt (radians). `engine` and `rough` are 0 to 1.
pub fn shake(t: f64, engine: f64, rough: f64) -> (DVec3, f64, f64) {
    let wave = |f: f64, p: f64| (t * f * std::f64::consts::TAU + p).sin();
    // Unrelated frequencies, so it never looks like a loop.
    let buzz = DVec3::new(wave(17.3, 0.0), wave(23.9, 1.7), 0.0) * 0.00035 * engine;
    let bump = DVec3::new(wave(5.3, 2.0) * wave(2.1, 0.4) * 0.4, wave(9.7, 4.0) * 0.6 + wave(14.1, 1.1) * 0.4, 0.0) * 0.006 * rough;
    let nod = wave(11.3, 0.9) * 0.0022 * rough + wave(19.1, 2.2) * 0.00012 * engine;
    let tilt = wave(7.9, 3.1) * 0.0018 * rough;
    (buzz + bump, nod, tilt)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn body_axes_to_map() {
        let (lat, lon) = (45.4, 6.63);
        let rot = geo::attitude(lat, lon, 90.0, 0.0, 30.0);
        let pos = geo::to_map(lat, lon, 2000.0);
        // Straight ahead from the seat looks east, and leans with the wing.
        let (eye, q) = seated(pos, rot, DVec3::new(-0.2, 0.3, 0.4), DVec3::ZERO, 0.0, 0.0);
        let f = level_at(eye).inverse() * (q * DVec3::NEG_Z);
        assert!(f.x > 0.999 && f.y.abs() < 1e-3, "{f}");
        let (_, p, r) = geo::heading_pitch_roll(lat, lon, q); assert!(p.abs() < 0.1 && (r - 30.0).abs() < 0.1, "{p} {r}");
        // The left seat of an eastbound aircraft is on its north side, behind the zero point.
        let d = level_at(pos).inverse() * (eye - pos); assert!((d - DVec3::new(-0.4, 0.2 * 0.5 + 0.3 * 0.75f64.sqrt(), -0.2 * 0.75f64.sqrt() + 0.3 * 0.5)).abs().max_element() < 1e-3, "{d}");
        // Looking 90 degrees right of east is south.
        let (_, q) = seated(pos, geo::attitude(lat, lon, 90.0, 0.0, 0.0), DVec3::ZERO, DVec3::ZERO, std::f64::consts::FRAC_PI_2, 0.0);
        assert!((level_at(pos).inverse() * (q * DVec3::NEG_Z)).z > 0.999);
    }
    #[test] fn outside_cameras_keep_the_horizon() {
        let a = geo::to_map(45.9, 6.9, 3000.0);
        for (dx, dy, dz) in [(100.0, 0.0, 0.0), (-40.0, 30.0, 70.0), (3.0, -900.0, -5.0)] {
            let b = a + level_at(a) * DVec3::new(dx, dy, dz);
            let q = look_at(a, b);
            assert!((level_at(a).inverse() * (q * DVec3::X)).y.abs() < 1e-9, "rolled");
            assert!((q * DVec3::NEG_Z).dot((b - a).normalize()) > 0.999_99);
        }
    }
    #[test] fn never_underground() {
        let p = geo::to_map(45.4, 6.63, 1500.0);
        let q = above(p, 2.0, |_, _| 1800.0);
        assert!((geo::from_map(q).2 - 1802.0).abs() < 0.01);
        assert_eq!(above(p, 2.0, |_, _| 100.0), p);
    }
    #[test] fn spring_is_stable_and_frame_rate_independent() {
        let run = |fps: f64| {
            let (mut s, mut peak) = (Spring::default(), 0.0f64);
            for _ in 0..(fps * 0.25) as usize { s.step(DVec3::X, 2.2, 0.6, 1.0 / fps); }
            let early = s.pos.x;
            for _ in 0..(fps * 5.0) as usize { s.step(DVec3::X, 2.2, 0.6, 1.0 / fps); peak = peak.max(s.pos.x); }
            (early, s.pos.x, peak)
        };
        let (slow, fast) = (run(20.0), run(200.0));
        for r in [slow, fast] { assert!((r.1 - 1.0).abs() < 1e-6 && r.2 < 1.15, "{r:?}") }
        assert!((slow.0 - fast.0).abs() < 0.03, "{slow:?} {fast:?}");
        // A stall of the program must not throw the head across the cockpit.
        let mut s = Spring::default(); s.step(DVec3::X, 2.2, 0.6, 5.0); assert!(s.pos.x > 0.5 && s.pos.x < 1.2);
    }
    #[test] fn head_and_shake_stay_small() {
        assert_eq!(head_target(DVec3::Y, 1.0), DVec3::ZERO);
        assert!(head_target(DVec3::new(0.0, 3.0, 0.0), 1.0).y < -0.04);
        assert!(head_target(DVec3::new(0.0, 1.0, -0.3), 1.0).z > 0.0, "power pushes the head back");
        assert_eq!(head_target(DVec3::new(0.0, 9.0, 0.0), 0.0), DVec3::ZERO);
        for i in 0..2000 {
            let (o, nod, tilt) = shake(i as f64 * 0.011, 1.0, 0.0);
            assert!(o.length() < 0.001 && nod.abs() < 0.0005 && tilt == 0.0, "gauges must stay readable");
        }
    }
}
