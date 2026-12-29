//! The air around the aircraft: wind that follows the mountains, gusts, thermals, temperature.
use bevy::{math::DVec3, prelude::*};
use common::{Air, Cloud, Eye, Flight, Land, Setup, Stage, Sun, Traffic, Wake, Weather, geo};

/// Slow, smooth, never repeating within a flight: -1 to 1.
fn sway(t: f64, seed: f64) -> f64 { ((t * 0.31 + seed * 7.3).sin() + (t * 0.73 + seed * 3.1).sin() * 0.6 + (t * 1.37 + seed * 11.7).sin() * 0.35 + (t * 2.9 + seed * 5.9).sin() * 0.18) / 2.13 }

/// Share of the wind aloft that is left this far above the ground. Below ridge height the valleys are sheltered as well.
pub fn wind_share(agl_m: f64, above_sea_m: f64) -> f64 {
    let ground = ((agl_m.max(1.0) / 0.5).ln() / (300.0f64 / 0.5).ln()).clamp(0.12, 1.0);
    let valley = if { let h = geo::home(); geo::low(h.0, h.1) } { 1.0 } else { 0.35 + 0.65 * ((above_sea_m - 700.0) / 2000.0).clamp(0.0, 1.0) };
    ground * valley
}
/// How fast air rises that blows (east, north) over ground sloping (dh/dx, dh/dy). It follows the slope close to the ground and less and less above it.
pub fn slope_lift(wind: (f64, f64), slope: (f64, f64), agl_m: f64) -> f64 {
    let up = wind.0 * slope.0 + wind.1 * slope.1;
    // Air that falls behind a ridge spreads out and tears off instead of following the ground all the way down.
    let up = if up < 0.0 { up * 0.7 } else { up };
    // It must slide past at ground level, so the very lowest metres rise less.
    (up * (agl_m / 40.0).clamp(0.0, 1.0) * (-agl_m / 700.0).exp()).clamp(-9.0, 9.0)
}

/// Half the distance between the two whirls behind an airliner, and how thick their cores are, metres.
const APART: f64 = 13.4; const CORE: f64 = 3.0;
/// How the air moves at a place because airliners have flown by: down between the two whirls, up outside, m/s.
pub fn wake(wakes: &[Wake], at: DVec3, up: DVec3) -> DVec3 {
    let mut sum = DVec3::ZERO; let mut share = 0.0;
    for w in wakes {
        let way = at - w.at; if way.length_squared() > 150.0 * 150.0 { continue } let near = 1.0 - way.dot(w.dir).abs() / 75.0; if near <= 0.0 { continue }
        let side = w.dir.cross(up).normalize_or_zero(); let (s, h) = (way.dot(side), way.dot(up)); let whirl = w.whirl * (1.0 - w.age / Wake::LIFE).max(0.0).powf(0.7) / std::f64::consts::TAU;
        // The right one turns against the clock seen from behind, the left one with it.
        let turn = |s: f64, sign: f64| { let r = s * s + h * h + CORE * CORE; (up * s - side * h) * (sign * whirl / r) }; sum += (turn(s - APART, 1.0) + turn(s + APART, -1.0)) * near; share += near;
    }
    // Pieces overlap; between them their mean holds.
    sum / share.max(1.0)
}
/// Half the wing span, metres.
fn half_span(aircraft: &str) -> f64 { if let Some((f, _)) = common::liner::flown(aircraft) { return f.half } match aircraft { "dhc6" => 9.9, "pc6" => 7.9, "dr400" => 4.4, _ => 5.5 } }

#[allow(clippy::too_many_arguments)]
pub fn blow(traffic: Res<Traffic>, setup: Res<Setup>, time: Res<Time>, weather: Res<Weather>, flight: Res<Flight>, eye: Res<Eye>, sun: Res<Sun>, land: Option<Res<Land>>, stage: Res<State<Stage>>, mut air: ResMut<Air>) {
    let here = if *stage.get() == Stage::Flying { flight.pos } else { eye.pos };
    let (lat, lon, alt) = geo::from_map(here); let t = time.elapsed_secs_f64();
    let height = |lat: f64, lon: f64| land.as_ref().map_or(0.0, |l| l.ground(lat, lon).height);
    let ground = height(lat, lon); let agl = (alt - ground).max(0.0);
    // The slope over some hundred metres; single rocks do not turn the wind.
    const STEP: f64 = 220.0;
    let side = |bearing: f64| { let (a, b) = geo::offset(lat, lon, bearing, STEP); height(a, b) };
    let slope = ((side(90.0) - side(270.0)) / (2.0 * STEP), (side(0.0) - side(180.0)) / (2.0 * STEP));

    let share = wind_share(agl, alt); let bumpy = weather.turbulence as f64;
    let gust = weather.gust_kt as f64 * (0.5 + 0.5 * sway(t, 1.0)).powi(2) * share;
    let speed = (weather.wind_kt as f64 * share + gust) * 0.514444;
    let to = (weather.wind_from as f64 + 180.0 + 14.0 * bumpy * sway(t * 0.5, 2.0)).to_radians();
    let (east, north) = (to.sin() * speed, to.cos() * speed);
    let mut up = slope_lift((east, north), slope, agl);
    // Warm air rises in columns a few hundred metres wide by day, stronger under cumulus, with weak sinking in between.
    let cumulus = weather.layers.iter().filter(|l| l.kind == Cloud::Cumulus).map(|l| l.cover as f64).fold(0.0, f64::max);
    let heat = (sun.height as f64 / 45.0).clamp(0.0, 1.0) * (0.35 + cumulus) * (1.0 - weather.humidity as f64 * 0.5) * (weather.fog_top_m < 1.0) as u8 as f64;
    let column = ((here.x / 610.0).sin() * (here.z / 540.0 + 1.3).sin() + 0.5 * (here.x / 270.0 + 2.1).sin() * (here.z / 310.0).sin()) / 1.5;
    up += heat * if column > 0.0 { 3.4 * column * column } else { 0.5 * column } * (agl / 250.0).clamp(0.0, 1.0) * (1.0 - (agl - 1500.0) / 900.0).clamp(0.0, 1.0);

    let cover = |l: &common::Layer| if alt > l.base_m as f64 && alt < l.top_m as f64 { l.cover as f64 } else { 0.0 };
    let fog = weather.fog_top_m > 0.0 && alt < weather.fog_top_m as f64;
    let in_cloud = if fog { 1.0 } else { weather.layers.iter().map(cover).fold(0.0, |a, c| if c > 0.8 { c } else { a }) };
    // Nothing falls above the clouds it comes from.
    let falls = crate::fall::share(&weather, alt) as f64; let (rain, snowfall) = (weather.rain as f64 * falls, weather.snowfall as f64 * falls);
    // Two places on the wings feel it; the difference rolls the aircraft.
    let (mut stir, mut roll) = (DVec3::ZERO, 0.0);
    if !traffic.wakes.is_empty() { let above = geo::up_at(here); let out = half_span(&setup.aircraft) * 0.6; let wing = flight.rot * DVec3::X * out; let (left, right) = (wake(&traffic.wakes, here - wing, above), wake(&traffic.wakes, here + wing, above)); let lift = flight.rot * DVec3::Y;
        stir = geo::level(lat, lon).inverse() * ((left + right) / 2.0); roll = ((left - right).dot(lift) / (2.0 * out)).clamp(-1.2, 1.2); }
    air.0 = common::sim::Air {
        roll, wind: DVec3::new(east, up, -north) + stir, turbulence: (bumpy * (0.35 + 0.65 * share) + (slope.0.hypot(slope.1) * speed / 40.0) * (-agl / 500.0).exp()).clamp(0.0, 1.0),
        sea_level_c: weather.temperature_c as f64, qnh_hpa: weather.qnh_hpa as f64, humidity: weather.humidity as f64,
        rain: if alt < weather.snow_line_m as f64 { rain } else { 0.0 }, snowfall: if alt < weather.snow_line_m as f64 { snowfall } else { (snowfall + rain).min(1.0) },
        in_cloud, visibility_m: if in_cloud > 0.8 { 60.0 } else { weather.visibility_km as f64 * 1000.0 },
        snow_cover_m: if ground > weather.snow_line_m as f64 { 0.3 } else { 0.0 }, sun_height: sun.height as f64,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn wind_grows_with_height_and_valleys_are_calm() { assert!(wind_share(2.0, 600.0) < 0.15 && wind_share(300.0, 600.0) < 0.4 && wind_share(500.0, 3000.0) == 1.0); }
    #[test] fn ridges_lift_on_the_windward_side_only() {
        let west = (10.0, 0.0);
        assert!(slope_lift(west, (0.5, 0.0), 80.0) > 4.0 && slope_lift(west, (-0.5, 0.0), 80.0) < -2.5 && slope_lift(west, (0.5, 0.0), 3000.0) < 0.1 && slope_lift(west, (0.0, 0.5), 80.0) == 0.0);
        assert_eq!(slope_lift(west, (0.5, 0.0), 0.0), 0.0);
    }
    #[test] fn behind_an_airliner_the_air_sinks_and_turns() {
        let up = DVec3::Y; let line: Vec<Wake> = (0..20).map(|k| Wake { at: DVec3::new(0.0, 0.0, k as f64 * 60.0), dir: DVec3::NEG_Z, age: 10.0, whirl: 290.0 }).collect();
        let at = |x: f64, y: f64, z: f64| wake(&line, DVec3::new(x, y, z), up); let mid = at(0.0, 0.0, 600.0); println!("middle {mid:.1}, outside {:.1}, core's edge {:.1}", at(25.0, 0.0, 600.0), at(16.4, 0.0, 600.0));
        assert!(mid.y < -4.0 && mid.y > -9.0 && mid.x.abs() < 1e-9 && at(25.0, 0.0, 600.0).y > 1.0 && at(-25.0, 0.0, 600.0).y > 1.0);
        // Even all along, though it is made of pieces.
        assert!((0..60).all(|z| (at(0.0, 0.0, 600.0 + z as f64).y - mid.y).abs() < 0.6)); assert!(at(0.0, 120.0, 600.0).length() < 0.3 && at(0.0, 0.0, 1500.0) == DVec3::ZERO);
        // A small aeroplane in the right-hand whirl: outside goes up, inside goes down, so it rolls to the left.
        let (l, r) = (at(13.4 - 3.3, 0.0, 600.0), at(13.4 + 3.3, 0.0, 600.0)); assert!((l.y - r.y) / 6.6 < -0.8, "{l} {r}");
    }
    #[test] fn sway_stays_in_bounds() { assert!((0..20000).all(|i| sway(i as f64 * 0.1, 3.0).abs() <= 1.0)) }
}
