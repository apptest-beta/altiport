//! WGS84 conversions, metres and degrees.
const A: f64 = 6378137.0; const E2: f64 = 0.006_694_379_990_14;
pub fn to_ecef(lat: f64, lon: f64, h: f64) -> [f64; 3] { let (s, c) = lat.to_radians().sin_cos(); let (sl, cl) = lon.to_radians().sin_cos(); let n = A / (1.0 - E2 * s * s).sqrt(); [(n + h) * c * cl, (n + h) * c * sl, (n * (1.0 - E2) + h) * s] }
pub fn from_ecef(p: [f64; 3]) -> (f64, f64, f64) { let r = p[0].hypot(p[1]); let mut lat = (p[2] / (r * (1.0 - E2))).atan(); let mut h = 0.0; for _ in 0..5 { let s = lat.sin(); let n = A / (1.0 - E2 * s * s).sqrt(); h = r / lat.cos() - n; lat = (p[2] / (r * (1.0 - E2 * n / (n + h)))).atan(); } (lat.to_degrees(), p[1].atan2(p[0]).to_degrees(), h) }
/// East, north and up unit vectors in Earth-centred axes.
pub fn enu(lat: f64, lon: f64) -> [[f64; 3]; 3] { let (s, c) = lat.to_radians().sin_cos(); let (sl, cl) = lon.to_radians().sin_cos(); [[-sl, cl, 0.0], [-s * cl, -s * sl, c], [c * cl, c * sl, s]] }
#[cfg(test)] mod tests { use super::*; #[test] fn round_trip() { let (a, b, h) = from_ecef(to_ecef(45.3967, 6.6347, 2008.0)); assert!((a - 45.3967).abs() < 1e-9 && (b - 6.6347).abs() < 1e-9 && (h - 2008.0).abs() < 1e-4); } }
