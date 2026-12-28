//! What the rest of the simulator says about the aircraft and the air, read once per frame.
use crate::util::{low_pass, signed};
use fdm::{Node, Props};
use glam::DVec3;

macro_rules! sources {
    ($($field:ident: $path:literal),* $(,)?) => {
        struct Sources { $($field: Node),* }
        impl Sources { fn new(p: &Props) -> Self { Self { $($field: p.node($path)),* } } }
    };
}
sources! {
    lat: "/position/latitude-deg", lon: "/position/longitude-deg", alt: "/position/altitude-ft", agl: "/position/altitude-agl-ft",
    heading: "/orientation/heading-deg", heading_mag: "/orientation/heading-magnetic-deg", pitch: "/orientation/pitch-deg",
    roll: "/orientation/roll-deg", roll_rate: "/orientation/roll-rate-degps", yaw_rate: "/orientation/yaw-rate-degps",
    magvar: "/environment/magnetic-variation-deg", dip: "/environment/magnetic-dip-deg",
    pressure: "/environment/pressure-inhg", temperature: "/environment/temperature-degc", density: "/environment/density-slugft3",
    g: "/accelerations/pilot-g", ax: "/accelerations/pilot/x-accel-fps_sec", ay: "/accelerations/pilot/y-accel-fps_sec",
    az: "/accelerations/pilot/z-accel-fps_sec",
    east: "/velocities/speed-east-fps", north: "/velocities/speed-north-fps", climb: "/velocities/vertical-speed-fps",
}

/// The frame as every instrument sees it. Angles in degrees.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    pub dt: f64,
    /// Set while settling: filters jump to their target and nothing integrates.
    pub snap: bool,
    pub lat: f64, pub lon: f64, pub alt_ft: f64, pub agl_ft: f64,
    /// The aircraft in the map frame of `geo`.
    pub pos: DVec3,
    pub heading: f64, pub heading_mag: f64, pub pitch: f64, pub roll: f64,
    /// Body rates, degrees per second.
    pub roll_rate: f64, pub yaw_rate: f64,
    pub magvar: f64, pub dip: f64,
    pub pressure_inhg: f64, pub temperature_c: f64, pub density_slugft3: f64,
    pub g: f64,
    /// Felt acceleration in body axes, feet per second squared: x forward, y right, z down (-32 in level flight).
    pub accel: DVec3,
    pub east_fps: f64, pub north_fps: f64, pub climb_fps: f64,
}
impl Now {
    /// A low-pass step of `ratio`, or straight to the target while settling.
    pub fn lag(&self, current: f64, target: f64, ratio: f64) -> f64 {
        if self.snap { target } else { low_pass(current, target, ratio) }
    }
    /// The same for angles, taking the short way round. The result is not normalised.
    pub fn lag_angle(&self, current: f64, target: f64, ratio: f64) -> f64 {
        self.lag(current, current + signed(target - current), ratio)
    }
}

pub struct Env {
    from: Sources,
    /// Attitude of the last frame, for rates nobody else provides.
    last: Option<(f64, f64, f64)>,
}
impl Env {
    pub fn new(p: &Props) -> Self {
        Self { from: Sources::new(p), last: None }
    }
    pub fn read(&mut self, dt: f64, snap: bool) -> Now {
        let f = &self.from;
        let or = |n: &Node, default: f64| if n.has_value() { n.get() } else { default };
        let (heading, pitch, roll) = (f.heading.get(), f.pitch.get(), f.roll.get());
        let (mut p, mut r) = (0.0, 0.0);
        if let Some((h0, t0, r0)) = self.last
            && dt > 0.0
        {
            let (dh, dp, dr) = (signed(heading - h0) / dt, (pitch - t0) / dt, signed(roll - r0) / dt);
            p = dr - dh * pitch.to_radians().sin();
            r = dh * pitch.to_radians().cos() * roll.to_radians().cos() - dp * roll.to_radians().sin();
        }
        if dt > 0.0 || snap {
            self.last = Some((heading, pitch, roll));
        }
        let (lat, lon, alt_ft) = (f.lat.get(), f.lon.get(), f.alt.get());
        let magvar = f.magvar.get();
        Now {
            dt, snap, lat, lon, alt_ft, agl_ft: f.agl.get(),
            pos: geo::to_map(lat, lon, alt_ft * 0.3048),
            heading, heading_mag: or(&f.heading_mag, heading - magvar), pitch, roll,
            roll_rate: or(&f.roll_rate, p), yaw_rate: or(&f.yaw_rate, r),
            // The dip in the western Alps.
            magvar, dip: or(&f.dip, 62.0),
            pressure_inhg: or(&f.pressure, 29.921), temperature_c: or(&f.temperature, 15.0), density_slugft3: or(&f.density, 0.0023769),
            g: or(&f.g, 1.0),
            accel: DVec3::new(f.ax.get(), f.ay.get(), or(&f.az, -32.174)),
            east_fps: f.east.get(), north_fps: f.north.get(), climb_fps: f.climb.get(),
        }
    }
}
