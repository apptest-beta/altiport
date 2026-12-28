//! Where the sun and moon stand, and how bright the camera should see the world by their light.
use bevy::{math::DVec3, prelude::*};
use common::{Clock, Eye, geo};

/// Days since noon on 1 January 2000, UTC.
pub fn days(c: &common::sim::Clock) -> f64 {
    let (y, m) = if c.month <= 2 { (c.year - 1, c.month + 12) } else { (c.year, c.month) };
    (365.25 * (y + 4716) as f64).floor() + (30.6001 * (m + 1) as f64).floor() + c.day as f64 + (2 - y / 100 + y / 400) as f64 - 1524.5 + c.hours / 24.0 - 2_451_545.0
}
/// How far the sky has turned over a longitude, in radians.
pub fn sidereal(d: f64, lon: f64) -> f64 { (280.46062 + 360.985_647_37 * d + lon).to_radians() }
/// Height and true bearing in degrees of something at an ecliptic longitude and latitude (radians), seen from a place.
pub fn seen(d: f64, lon_ecl: f64, lat_ecl: f64, lat: f64, lon: f64) -> (f64, f64) {
    let tilt = (23.439 - 4e-7 * d).to_radians();
    let ra = (lon_ecl.sin() * tilt.cos() - lat_ecl.tan() * tilt.sin()).atan2(lon_ecl.cos());
    let dec = (lat_ecl.sin() * tilt.cos() + lat_ecl.cos() * tilt.sin() * lon_ecl.sin()).asin();
    let hour = sidereal(d, lon) - ra; let la = lat.to_radians();
    let up = (la.sin() * dec.sin() + la.cos() * dec.cos() * hour.cos()).asin();
    let from_south = hour.sin().atan2(hour.cos() * la.sin() - dec.tan() * la.cos());
    (up.to_degrees(), geo::compass(from_south.to_degrees() + 180.0))
}
/// Good to a hundredth of a degree (Astronomical Almanac's short formula).
pub fn sun_at(c: &common::sim::Clock, lat: f64, lon: f64) -> (f64, f64) {
    let d = days(c); let g = (357.528 + 0.985_600_3 * d).to_radians();
    seen(d, (280.46 + 0.985_647_4 * d + 1.915 * g.sin() + 0.02 * (2.0 * g).sin()).to_radians(), 0.0, lat, lon)
}
/// Good to about a degree, and the lit share of its face.
pub fn moon_at(c: &common::sim::Clock, lat: f64, lon: f64) -> (f64, f64, f64) {
    let d = days(c); let r = |a: f64, b: f64| (a + b * d).to_radians();
    let (l, m, f) = (r(218.316, 13.176_396), r(134.963, 13.064_993), r(93.272, 13.229_350));
    let (lo, la) = (l + 6.289f64.to_radians() * m.sin(), 5.128f64.to_radians() * f.sin());
    let s = r(280.46, 0.985_647_4); let (h, b) = seen(d, lo, la, lat, lon); (h, b, (1.0 - (lo - s).cos()) / 2.0)
}
/// A direction in the map frame.
pub fn towards(lat: f64, lon: f64, height: f64, bearing: f64) -> DVec3 { geo::attitude(lat, lon, bearing, height, 0.0) * DVec3::NEG_Z }

/// The exposure a photographer would set for this height of the sun: open shade and snow both keep detail by day, and dusk still looks like dusk.
pub fn exposure(height: f32, moon: f32) -> f32 {
    const T: [(f32, f32); 10] = [(-18.0, 0.0), (-12.0, 0.4), (-9.0, 3.1), (-6.0, 6.5), (-4.0, 8.4), (0.0, 10.6), (4.0, 12.0), (12.0, 13.0), (30.0, 13.7), (90.0, 14.1)];
    let ev = if height <= T[0].0 { T[0].1 } else { T.windows(2).find(|w| height <= w[1].0).map_or(T[9].1, |w| w[0].1 + (w[1].1 - w[0].1) * (height - w[0].0) / (w[1].0 - w[0].0)) };
    ev + moon * ((-6.0 - height) / 8.0).clamp(0.0, 1.0)
}
/// What shines now: the sun, or the moon once the sun is well down.
#[derive(Resource, Clone, Copy, Debug, Default)] pub struct Shine { pub dir: Vec3, pub lux: f32, pub is_moon: bool, /// The dim light of dusk, stars and moon, which is there before the last of the sun is gone.
    pub night_dir: Vec3, pub night_lux: f32 }
/// Outside the air, in lux. Moon and stars are about five times and a hundred times brighter than they are: eyes used to the dark see more than a camera.
const SUN: f32 = 130_000.0; const FULL_MOON: f32 = 1.6; const STARS: f32 = 0.2;
/// How high the light of the night stands, and its strength. Stars and the glow of the air shine from all over the sky, which one lamp stands in for best from high up;
/// as the moon rises and waxes the lamp goes over to where the moon is.
fn night_light(height: f64, moon: f32) -> (f64, f32) {
    let share = (moon / (moon + 0.12)) as f64;
    (60.0 + (height.max(2.0) - 60.0) * share, STARS + FULL_MOON * moon)
}
/// What the whole sky still gives after sunset, in lux. It halves with every degree the sun goes down; the engine's air goes black sooner.
fn dusk(height: f32) -> f32 { 12.0 * (0.72 * (height + 6.0).min(0.0)).exp() * ((-3.0 - height) / 3.0).clamp(0.0, 1.0) }
pub fn shine(clock: &Clock, eye: &Eye) -> (common::Sun, Shine) {
    let (lat, lon, _) = geo::from_map(eye.pos); let (height, bearing) = sun_at(clock, lat, lon); let (mh, mb, lit) = moon_at(clock, lat, lon);
    let dir = towards(lat, lon, height, bearing).as_vec3(); let night = ((-height - 1.0) / 8.0).clamp(0.0, 1.0) as f32;
    let moon = if mh > 0.0 { lit as f32 * (mh as f32 / 25.0).min(1.0) } else { 0.0 };
    // Air left in the way takes most of a low sun.
    let air = (-0.13 / (height.max(0.3).to_radians().sin() as f32 + 0.015)).exp();
    let sun = common::Sun { dir, height: height as f32, lux: if height > -0.6 { SUN * air } else { 0.0 }, night, ev100: exposure(height as f32, moon) };
    let (up, lux) = night_light(mh, moon); let (night_dir, night_lux) = (towards(lat, lon, up, mb).as_vec3(), if height > -3.0 { 0.0 } else { lux + dusk(height as f32) });
    (sun, if height > -9.0 { Shine { dir, lux: SUN, is_moon: false, night_dir, night_lux } } else { Shine { dir: night_dir, lux: night_lux, is_moon: true, night_dir, night_lux } })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(month: u32, day: u32, hours: f64) -> common::sim::Clock { common::sim::Clock { year: 2026, month, day, hours } }
    #[test] fn sun_stands_where_almanacs_say() {
        // Solar noon at 6.5 E on the June solstice: 90 - 45.7 + 23.44 degrees high, due south.
        let noon = 12.0 - 6.5 / 15.0 + 1.8 / 60.0; let (h, b) = sun_at(&at(6, 21, noon), 45.7, 6.5);
        assert!((h - 67.74).abs() < 0.05 && (b - 180.0).abs() < 1.0, "{h} {b}");
        let (h, _) = sun_at(&at(12, 21, 11.53), 45.7, 6.5); assert!((h - 20.87).abs() < 0.1, "{h}");
        // Mid-July morning: low in the north-east; evening: north-west.
        let (h, b) = sun_at(&at(7, 14, 4.5), 45.7, 6.5); assert!((2.0..9.0).contains(&h) && (55.0..70.0).contains(&b), "{h} {b}");
        let (_, b) = sun_at(&at(7, 14, 18.5), 45.7, 6.5); assert!((285.0..305.0).contains(&b), "{b}");
    }
    #[test] fn full_and_new_moon() {
        // Full moon 3 January 2026 10:03 UTC, new moon 18 January 19:52 UTC.
        assert!(moon_at(&at(1, 3, 10.0), 45.7, 6.5).2 > 0.99); assert!(moon_at(&at(1, 18, 19.9), 45.7, 6.5).2 < 0.01);
    }
    #[test] fn a_night_without_a_moon_is_no_sunset() {
        // Light from close above the horizon turns the whole sky brown.
        assert!(night_light(-30.0, 0.0).0 > 45.0); assert!(night_light(1.0, 0.002).0 > 45.0);
        let (height, lux) = night_light(50.0, 1.0); assert!((height - 50.0).abs() < 3.0 && lux > 4.0 * night_light(-30.0, 0.0).1);
        let mut last = night_light(-5.0, 0.0).0; for i in -50..900 { let h = i as f64 / 10.0; let up = night_light(h, if h > 0.0 { (h as f32 / 25.0).min(1.0) } else { 0.0 }).0; assert!((up - last).abs() < 2.5, "{h}: {last} to {up}"); last = up }
    }
    #[test] fn exposure_never_jumps() { let mut last = exposure(-30.0, 0.5); for i in -300..900 { let e = exposure(i as f32 / 10.0, 0.5); assert!((e - last).abs() < 0.12); last = e } }
}
