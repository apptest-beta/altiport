//! The real weather and the real time.
use crate::act::{Desk, start_place};
use bevy::prelude::*;
use common::{Cloud, Land, Layer, Notice, Setup, Weather, sim, world::{Job, Report}};

pub const NAME: &str = "Live weather";
#[derive(Resource, Default)] pub struct Live { /// The player wants it.
    pub on: bool, job: Option<Job<Report>>, /// Whose weather it is.
    pub from: String }
impl Live {
    pub fn asking(&self) -> bool { self.job.is_some() }
    /// Forgets a question under way, not the wish.
    pub fn hush(&mut self) { self.job = None }
    pub fn off(&mut self) { *self = Self::default() }
    pub fn ask(&mut self, land: Option<&Land>, setup: &Setup) { let (lat, lon, _) = start_place(setup); self.on = true; self.job = land.map(|l| l.report(lat, lon)) }
}
/// Asked again for every flight, for the weather moves on and the airfield may be another. A challenge brings its own weather.
pub fn renew(mut live: ResMut<Live>, desk: Res<Desk>, land: Option<Res<Land>>, setup: Res<Setup>) { if desk.deed.is_some() { live.hush() } else if live.on { live.ask(land.as_deref(), &setup) } }
pub fn arrive(mut live: ResMut<Live>, mut weather: ResMut<Weather>, mut desk: ResMut<Desk>, mut notices: MessageWriter<Notice>) {
    if desk.deed.is_some() { return if live.asking() { live.hush() } }
    let Some(r) = live.job.as_ref().and_then(|j| j.poll()) else { return };
    live.job = None; desk.stale = true;
    match r { Ok(r) => { live.from = r.airfield.clone(); *weather = weather_of(&r) } Err(e) => { live.off(); warn!("live weather: {e}"); notices.write(Notice("The live weather could not be fetched. The weather stays as it was.".into())); } }
}
pub fn now() -> sim::Clock {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()); let (year, month, day) = date((s / 86_400) as i64); sim::Clock { year, month, day, hours: (s % 86_400) as f64 / 3600.0 }
}
/// Year, month and day of so many days after 1 January 1970, counted in years that begin in March.
fn date(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468; let era = z.div_euclid(146_097); let doe = z.rem_euclid(146_097); let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 }); ((yoe + era * 400 + (month <= 2) as i64) as i32, month as u32, day as u32)
}

/// Turns figures into a sky.
pub fn weather_of(r: &Report) -> Weather {
    let storm = r.code >= 95; let fog = matches!(r.code, 45 | 48); let mut layers = vec![];
    // Rising air cools by a degree every 125 m faster than its dew point does; where they meet is the foot of the clouds.
    let base = (r.elevation_m + (125.0 * (r.temperature_c - r.dew_point_c)).max(200.0)).min(3_600.0) as f32; let mut top = base;
    if !fog && (r.low > 0.08 || storm) {
        let cover = r.low as f32; let kind = if storm { Cloud::Storm } else if cover < 0.75 { Cloud::Cumulus } else { Cloud::Stratus };
        top = base + match kind { Cloud::Storm => 7_000.0, Cloud::Cumulus => 500.0 + 900.0 * cover, _ => 1_100.0 }; layers.push(Layer { kind, base_m: base, top_m: top, cover: if storm { cover.max(0.5) } else { cover } });
    }
    if r.mid > 0.1 { let base_m = if storm { 4_300.0 } else { (top + 400.0).max(4_300.0) }; layers.push(Layer { kind: Cloud::Stratus, base_m, top_m: base_m + 550.0, cover: r.mid as f32 }) }
    if r.high > 0.1 { layers.push(Layer { kind: Cloud::Cirrus, base_m: 9_000.0, top_m: 9_600.0, cover: r.high as f32 }) }
    // In fog the figure is that of the fog, and the air above it is clear.
    let far = if fog { 60.0 } else { r.visibility_m / 1000.0 };
    let falling = (r.falling_mmh / 8.0).sqrt().min(1.0) as f32; let snow = r.snow_share > 0.5; let gust = ((r.gust_kt - r.ground_kt).max(0.0) * 1.6).min(30.0);
    Weather { name: NAME.into(), wind_from: r.wind_from as f32, wind_kt: r.wind_kt.min(70.0) as f32, gust_kt: gust as f32, turbulence: (0.04 + r.wind_kt / 110.0 + gust / 60.0 + if storm { 0.35 } else { 0.0 }).min(1.0) as f32, humidity: r.humidity as f32,
        rain: if snow { 0.0 } else { falling }, snowfall: if snow { falling } else { 0.0 }, lightning: if storm { 0.7 } else { 0.0 }, layers, visibility_km: far.clamp(0.4, 120.0) as f32,
        temperature_c: (r.temperature_c + r.elevation_m * 0.0065) as f32, qnh_hpa: r.qnh_hpa as f32, snow_line_m: r.snow_line_m as f32, fog_top_m: if fog { r.elevation_m as f32 + 280.0 } else { 0.0 }, puddles: if !snow && r.humidity > 0.93 && r.low > 0.6 { 0.35 } else { 0.0 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Report { Report { elevation_m: 456.0, temperature_c: 6.7, dew_point_c: 4.5, humidity: 0.86, qnh_hpa: 1031.0, wind_from: 12.0, wind_kt: 39.0, visibility_m: 9280.0, freezing_m: 3190.0, snow_line_m: 950.0, code: 1, ..default() } }
    #[test] fn figures_become_a_sky() {
        let w = weather_of(&report()); assert!(w.layers.is_empty() && w.rain == 0.0 && (w.temperature_c - 9.66).abs() < 0.1 && w.snow_line_m == 950.0);
        let w = weather_of(&Report { code: 95, low: 0.9, mid: 0.8, high: 1.0, falling_mmh: 8.0, gust_kt: 30.0, ..report() });
        assert!(w.layers.len() == 3 && w.layers[0].kind == Cloud::Storm && w.rain == 1.0 && w.lightning > 0.0); assert!(w.layers.iter().all(|l| l.top_m > l.base_m));
        let w = weather_of(&Report { code: 73, low: 1.0, falling_mmh: 2.0, snow_share: 1.0, ..report() }); assert!(w.rain == 0.0 && w.snowfall == 0.5 && w.layers[0].kind == Cloud::Stratus);
        let w = weather_of(&Report { code: 45, low: 1.0, visibility_m: 100.0, ..report() }); assert!(w.fog_top_m > 700.0 && w.visibility_km > 50.0);
    }
    #[test] fn the_calendar_is_right() { assert_eq!((date(0), date(11_016), date(20_812)), ((1970, 1, 1), (2000, 2, 29), (2026, 12, 25))) }
}
