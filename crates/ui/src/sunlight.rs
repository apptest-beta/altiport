//! Clock time in each country, and when the sun rises and sets.
use common::sim::Clock;

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn day_of_year(c: &Clock) -> f64 { (0..c.month as usize - 1).map(|m| [31.0, 28.0, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0, 31.0][m]).sum::<f64>() + c.day as f64 }
/// 0 for Sunday.
fn weekday(year: i32, month: u32, day: u32) -> u32 { let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4]; let y = if month < 3 { year - 1 } else { year }; (y + y / 4 - y / 100 + y / 400 + t[month as usize - 1] + day as i32).rem_euclid(7) as u32 }
/// Hours that French clocks are ahead of UTC: summer time runs between the last Sundays of March and October.
pub fn ahead(c: &Clock) -> f64 {
    let last_sunday = 31 - weekday(c.year, c.month, 31);
    match c.month { 4..=9 => 2.0, 3 if c.day >= last_sunday => 2.0, 10 if c.day < last_sunday => 2.0, _ => 1.0 }
}
/// The same for the clocks at a place, by the country of the nearest airfield. All of Europe changes its clocks on the same days, but for Iceland, which never does.
pub fn ahead_at(c: &Clock, lat: f64, lon: f64) -> f64 { ahead(c) + match crate::act::land_of(lat, lon) { "BI" => -ahead(c), "EG" | "EI" | "LP" | "GC" => -1.0, "EF" | "EE" | "EV" | "EY" | "LR" | "LB" | "LG" | "LC" | "UK" => 1.0, _ => 0.0 } }
pub fn local(c: &Clock, lat: f64, lon: f64) -> f64 { (c.hours + ahead_at(c, lat, lon)).rem_euclid(24.0) }
pub fn clock_face(hours: f64) -> String { let m = (hours * 60.0).round() as u32 % 1440; format!("{:02}:{:02}", m / 60, m % 60) }

/// Clock times at which the sun stands `degrees` above the horizon in the morning and in the evening.
pub fn sun_at(c: &Clock, lat: f64, lon: f64, degrees: f64) -> Option<(f64, f64)> {
    let g = std::f64::consts::TAU / 365.0 * (day_of_year(c) - 0.5);
    let tilt = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin();
    let equation = 229.18 * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin() - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
    let spot = (lat, lon); let lat = lat.to_radians(); let h = (degrees.to_radians().sin() - lat.sin() * tilt.sin()) / (lat.cos() * tilt.cos());
    if !(-1.0..=1.0).contains(&h) { return None }
    let (noon, half) = (12.0 - lon / 15.0 - equation / 60.0 + ahead_at(c, spot.0, spot.1), h.acos().to_degrees() / 15.0);
    Some((noon - half, noon + half))
}
pub fn day(c: &Clock, lat: f64, lon: f64) -> Option<(f64, f64)> { sun_at(c, lat, lon, -0.833) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn annecy_almanac() {
        // Published times for Annecy: 14 July 05:56 and 21:22, 21 December 08:13 and 16:52.
        let at = |month, day| day_(Clock { year: 2026, month, day, hours: 10.0 });
        fn day_(c: Clock) -> (f64, f64) { day(&c, 45.9, 6.13).unwrap() }
        let (up, down) = at(7, 14); assert!((up - 5.93).abs() < 0.1 && (down - 21.37).abs() < 0.1, "{up} {down}");
        let (up, down) = at(12, 21); assert!((up - 8.22).abs() < 0.1 && (down - 16.87).abs() < 0.1, "{up} {down}");
    }
    #[test] fn summer_time() {
        let a = |month, day| ahead(&Clock { year: 2026, month, day, hours: 0.0 });
        assert_eq!([a(3, 28), a(3, 29), a(7, 1), a(10, 24), a(10, 25), a(12, 25)], [1.0, 2.0, 2.0, 2.0, 1.0, 1.0]);
        assert_eq!(clock_face(23.999), "00:00");
        let c = |month| Clock { year: 2026, month, day: 1, hours: 12.0 };
        assert_eq!([local(&c(7), 45.72, 5.08), local(&c(7), 48.35, 11.78), local(&c(1), 48.35, 11.78)], [14.0, 14.0, 13.0], "Lyon, Munich");
    }
}
