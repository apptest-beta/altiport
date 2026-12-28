//! The weather at this moment, from open-meteo.com (CC BY 4.0, no key). Only the places of airfields are sent.
use crate::{Airport, Inner, airports};
use serde::Deserialize;

/// Measured and modelled values near one airfield. Shares are 0 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub airfield: String, pub elevation_m: f64, pub temperature_c: f64, pub dew_point_c: f64, pub humidity: f64,
    /// Water falling in millimetres per hour, and how much of it is snow at the airfield.
    pub falling_mmh: f64, pub snow_share: f64,
    /// What the sky is like, as the World Meteorological Organization numbers it: 45 and 48 are fog, 95 and more thunderstorms.
    pub code: u32,
    pub low: f64, pub mid: f64, pub high: f64, pub qnh_hpa: f64,
    /// Wind at about 3,000 m, true degrees it comes from and knots.
    pub wind_from: f64, pub wind_kt: f64,
    /// At the airfield itself.
    pub ground_kt: f64, pub gust_kt: f64,
    pub visibility_m: f64, pub freezing_m: f64,
    /// Snow lies above this height, by what lies at airfields between 300 and 2,000 m.
    pub snow_line_m: f64,
}
const FIELDS: &str = "temperature_2m,dew_point_2m,relative_humidity_2m,precipitation,snowfall,snow_depth,weather_code,cloud_cover_low,cloud_cover_mid,cloud_cover_high,pressure_msl,wind_speed_10m,wind_gusts_10m,visibility,freezing_level_height,wind_speed_700hPa,wind_direction_700hPa";

impl Inner {
    /// At the airfield nearest to a place.
    pub(crate) fn report(&self, lat: f64, lon: f64) -> Result<Report, String> {
        let all = airports(); let near = all.iter().enumerate().min_by(|a, b| away(a.1, lat, lon).total_cmp(&away(b.1, lat, lon))).ok_or("this map has no airfields")?.0;
        let list = |f: fn(&Airport) -> f64| all.iter().map(|a| format!("{:.3}", f(a))).collect::<Vec<_>>().join(",");
        let url = format!("https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current={FIELDS}&wind_speed_unit=kn&timezone=UTC", list(|a| a.lat), list(|a| a.lon));
        let mut r = read(&self.download(&url)?, near)?; r.airfield = all[near].name.clone(); Ok(r)
    }
}
fn away(a: &Airport, lat: f64, lon: f64) -> f64 { geo::distance_bearing((lat, lon), (a.lat, a.lon)).0 }

#[derive(Deserialize)] struct Answer { elevation: f64, current: Current }
#[derive(Deserialize, Default)] #[serde(default)]
struct Current { interval: Option<f64>, temperature_2m: Option<f64>, dew_point_2m: Option<f64>, relative_humidity_2m: Option<f64>, precipitation: Option<f64>, snowfall: Option<f64>, snow_depth: Option<f64>, weather_code: Option<f64>, cloud_cover_low: Option<f64>, cloud_cover_mid: Option<f64>, cloud_cover_high: Option<f64>, pressure_msl: Option<f64>, wind_speed_10m: Option<f64>, wind_gusts_10m: Option<f64>, visibility: Option<f64>, freezing_level_height: Option<f64>,
    #[serde(rename = "wind_speed_700hPa")] aloft_kt: Option<f64>, #[serde(rename = "wind_direction_700hPa")] aloft_from: Option<f64> }

fn read(json: &[u8], near: usize) -> Result<Report, String> {
    let all: Vec<Answer> = serde_json::from_slice(json).map_err(|e| format!("the weather could not be read: {e}"))?;
    let a = all.get(near).ok_or("the weather has no answer for this airfield")?; let c = &a.current;
    let temperature_c = c.temperature_2m.ok_or("the weather has no temperature")?; let share = |v: Option<f64>| v.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    let per_hour = 3600.0 / c.interval.filter(|i| *i > 0.0).unwrap_or(900.0); let falling = c.precipitation.unwrap_or(0.0).max(0.0);
    // A centimetre of fresh snow is about 1.4 mm of water, in the service's own reckoning.
    let snow_share = if falling > 0.0 { (c.snowfall.unwrap_or(0.0) / 0.7 / falling).clamp(0.0, 1.0) } else { 0.0 };
    let freezing_m = c.freezing_level_height.unwrap_or(a.elevation + temperature_c / 0.0065);
    let (bare, white): (Vec<_>, Vec<_>) = all.iter().map(|a| (a.elevation, a.current.snow_depth.unwrap_or(0.0) > 0.02)).partition(|p| !p.1);
    let lowest_white = white.iter().map(|p| p.0).min_by(f64::total_cmp); let highest_bare = bare.iter().map(|p| p.0).filter(|e| lowest_white.is_none_or(|w| *e < w)).max_by(f64::total_cmp);
    let snow_line_m = match (highest_bare, lowest_white) { (Some(b), Some(w)) => (b + w) / 2.0, (None, Some(w)) => w - 200.0, _ => freezing_m.clamp(2300.0, 3100.0) };
    let ground_kt = c.wind_speed_10m.unwrap_or(0.0);
    Ok(Report { airfield: String::new(), elevation_m: a.elevation, temperature_c, dew_point_c: c.dew_point_2m.unwrap_or(temperature_c - 8.0), humidity: share(c.relative_humidity_2m.or(Some(50.0))), falling_mmh: falling * per_hour, snow_share, code: c.weather_code.unwrap_or(0.0) as u32,
        low: share(c.cloud_cover_low), mid: share(c.cloud_cover_mid), high: share(c.cloud_cover_high), qnh_hpa: c.pressure_msl.unwrap_or(1013.25), wind_from: c.aloft_from.unwrap_or(0.0), wind_kt: c.aloft_kt.unwrap_or(ground_kt * 2.0), ground_kt, gust_kt: c.wind_gusts_10m.unwrap_or(ground_kt), visibility_m: c.visibility.unwrap_or(40_000.0), freezing_m, snow_line_m })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Two airfields as the service answered on 25 December 2026, with snowfall written in at the upper one.
    const SAMPLE: &[u8] = br#"[{"elevation":458.0,"current":{"time":"2026-12-25T16:30","interval":900,"temperature_2m":6.7,"relative_humidity_2m":86,"precipitation":0.00,"snowfall":0.00,"snow_depth":0.00,"weather_code":1,"cloud_cover_low":0,"cloud_cover_mid":0,"cloud_cover_high":12,"pressure_msl":1031.0,"wind_speed_10m":0.3,"wind_gusts_10m":1.9,"visibility":9280.00,"freezing_level_height":3190.00,"wind_speed_700hPa":39.0,"wind_direction_700hPa":12,"dew_point_2m":4.5}},
        {"elevation":1990.0,"current":{"interval":900,"temperature_2m":-4.2,"relative_humidity_2m":95,"precipitation":0.50,"snowfall":0.35,"snow_depth":0.87,"weather_code":73,"cloud_cover_low":100,"cloud_cover_mid":null,"cloud_cover_high":44,"pressure_msl":1028.7,"visibility":1200.0}}]"#;
    #[test] fn reads_a_fine_day_and_snowfall() {
        let r = read(SAMPLE, 0).unwrap(); assert_eq!((r.temperature_c, r.qnh_hpa, r.wind_kt, r.falling_mmh, r.code), (6.7, 1031.0, 39.0, 0.0, 1));
        assert_eq!(r.snow_line_m, 1224.0, "between the bare airfield and the white one");
        let r = read(SAMPLE, 1).unwrap(); assert_eq!((r.falling_mmh, r.snow_share, r.low, r.mid), (2.0, 1.0, 1.0, 0.0));
        assert!(read(b"[]", 0).is_err() && read(b"<html>", 0).is_err());
    }
    /// Needs the network.
    #[test] fn asks_the_real_service() {
        let w = crate::World::open(&std::env::temp_dir().join("altiport-none"), false); let r = w.0.report(45.93, 6.10).unwrap(); println!("{r:#?}");
        assert!(r.airfield.contains("Annecy") && (950.0..1060.0).contains(&r.qnh_hpa) && r.elevation_m > 300.0);
    }
}
