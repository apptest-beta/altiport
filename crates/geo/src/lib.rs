//! Where things are. Angles are degrees, lengths metres, heights metres above sea level (sea level is taken as the WGS84 ellipsoid).
//!
//! The **map frame** is the one frame everything shares: 64-bit metres, zero at [`home`], **x east, y up, z south** (the same
//! handedness as Bevy). The Earth really curves inside it: 50 km out, sea level is about 196 m below `y = 0`.
//! An aircraft's **body axes** are x right, y up, z back, so forward is -z, as for a Bevy camera.
use glam::{DMat3, DQuat, DVec3};
use std::sync::atomic::{AtomicPtr, Ordering};

const A: f64 = 6378137.0;
const E2: f64 = 0.006_694_379_990_14;
/// Whose maps show a place. They are all parts of one world: one can fly from any to any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum Country { #[default] France, Netherlands }
impl Country {
    pub const ALL: [Country; 2] = [Country::France, Country::Netherlands];
    /// Short name for files.
    pub fn code(self) -> &'static str { match self { Country::France => "fr", Country::Netherlands => "nl" } }
    /// Whose surveys to ask for a place. France's reach over the border and know where they end, so it is the answer for everywhere else.
    pub fn at(lat: f64, lon: f64) -> Self { if (50.74..53.76).contains(&lat) && (3.07..7.24).contains(&lon) && dutch(lat, lon) { Country::Netherlands } else { Country::France } }
}
/// The Dutch border, on the ground to about half a kilometre and well outside the islands at sea (OpenStreetMap, ODbL).
fn dutch(a: f64, o: f64) -> bool {
    const LAND: [(f64, f64); 352] = [(51.550, 3.081), (51.449, 3.295), (51.341, 3.384), (51.334, 3.385), (51.315, 3.358), (51.303, 3.378), (51.298, 3.366), (51.287, 3.381), (51.277, 3.376), (51.257, 3.407), (51.260, 3.417), (51.245, 3.427), (51.246, 3.528), (51.287, 3.515), (51.284, 3.538), (51.296, 3.563), (51.287, 3.582), (51.306, 3.590), (51.288, 3.640), (51.264, 3.774), (51.256, 3.795), (51.214, 3.791), (51.211, 3.860), (51.223, 3.889), (51.214, 3.890), (51.208, 3.878), (51.200, 3.886), (51.208, 3.919), (51.215, 3.916), (51.220, 3.929), (51.212, 3.936), (51.216, 3.959), (51.245, 4.015), (51.245, 4.062), (51.293, 4.166), (51.354, 4.242), (51.374, 4.218), (51.378, 4.335), (51.358, 4.341), (51.354, 4.385), (51.364, 4.431), (51.371, 4.425), (51.375, 4.432), (51.421, 4.384), (51.427, 4.395), (51.442, 4.397), (51.447, 4.379), (51.478, 4.476), (51.482, 4.538), (51.473, 4.548), (51.450, 4.530), (51.423, 4.535), (51.433, 4.575), (51.422, 4.641), (51.426, 4.670), (51.444, 4.667), (51.452, 4.693), (51.500, 4.753), (51.504, 4.779), (51.481, 4.842), (51.461, 4.836), (51.459, 4.844), (51.449, 4.823), (51.422, 4.828), (51.422, 4.841), (51.417, 4.836), (51.431, 4.767), (51.415, 4.771), (51.409, 4.789), (51.415, 4.900), (51.394, 4.921), (51.444, 5.005), (51.472, 5.011), (51.487, 5.039), (51.471, 5.046), (51.471, 5.079), (51.431, 5.105), (51.393, 5.071), (51.347, 5.132), (51.315, 5.134), (51.310, 5.163), (51.323, 5.200), (51.305, 5.242), (51.268, 5.226), (51.261, 5.238), (51.263, 5.336), (51.276, 5.346), (51.262, 5.417), (51.300, 5.483), (51.295, 5.516), (51.266, 5.556), (51.222, 5.560), (51.198, 5.653), (51.185, 5.658), (51.184, 5.767), (51.172, 5.780), (51.169, 5.770), (51.163, 5.779), (51.151, 5.778), (51.168, 5.824), (51.162, 5.833), (51.145, 5.856), (51.114, 5.808), (51.105, 5.832), (51.097, 5.832), (51.091, 5.796), (51.080, 5.805), (51.072, 5.797), (51.061, 5.800), (51.062, 5.774), (51.035, 5.758), (51.023, 5.776), (51.000, 5.768), (50.962, 5.720), (50.955, 5.731), (50.961, 5.751), (50.952, 5.759), (50.926, 5.728), (50.909, 5.723), (50.911, 5.699), (50.880, 5.679), (50.871, 5.644), (50.846, 5.639), (50.820, 5.654), (50.812, 5.694), (50.780, 5.699), (50.760, 5.682), (50.756, 5.688), (50.765, 5.720), (50.757, 5.739), (50.783, 5.774), (50.756, 5.808), (50.765, 5.845), (50.753, 5.849), (50.770, 5.886), (50.756, 5.890), (50.751, 5.902), (50.762, 5.961), (50.753, 5.983), (50.754, 6.021), (50.774, 6.028), (50.802, 5.976), (50.811, 5.986), (50.801, 6.004), (50.814, 6.025), (50.846, 6.019), (50.857, 6.055), (50.847, 6.074), (50.872, 6.088), (50.893, 6.075), (50.921, 6.094), (50.935, 6.018), (50.953, 6.017), (50.957, 6.005), (50.983, 6.027), (50.979, 5.968), (50.988, 5.955), (50.975, 5.897), (51.002, 5.906), (51.018, 5.879), (51.037, 5.878), (51.051, 5.866), (51.053, 5.892), (51.067, 5.913), (51.035, 5.938), (51.035, 5.958), (51.061, 5.970), (51.084, 5.998), (51.097, 6.037), (51.135, 6.092), (51.149, 6.163), (51.158, 6.175), (51.173, 6.139), (51.186, 6.181), (51.194, 6.165), (51.170, 6.100), (51.172, 6.082), (51.221, 6.068), (51.223, 6.086), (51.243, 6.073), (51.275, 6.124), (51.333, 6.169), (51.335, 6.194), (51.339, 6.190), (51.360, 6.226), (51.390, 6.214), (51.400, 6.227), (51.400, 6.205), (51.475, 6.224), (51.527, 6.200), (51.539, 6.177), (51.567, 6.157), (51.593, 6.121), (51.606, 6.091), (51.656, 6.118), (51.674, 6.032), (51.709, 6.026), (51.717, 6.045), (51.738, 5.994), (51.738, 5.955), (51.749, 5.952), (51.770, 5.992), (51.774, 5.982), (51.783, 5.990), (51.785, 5.975), (51.798, 5.979), (51.811, 5.948), (51.817, 5.958), (51.824, 5.945), (51.837, 5.963), (51.831, 5.994), (51.843, 6.036), (51.865, 6.063), (51.849, 6.101), (51.841, 6.167), (51.862, 6.167), (51.870, 6.145), (51.886, 6.137), (51.892, 6.103), (51.905, 6.154), (51.892, 6.191), (51.883, 6.184), (51.869, 6.210), (51.874, 6.280), (51.868, 6.299), (51.849, 6.306), (51.851, 6.347), (51.835, 6.363), (51.827, 6.402), (51.853, 6.409), (51.862, 6.388), (51.874, 6.391), (51.854, 6.473), (51.885, 6.544), (51.882, 6.561), (51.918, 6.684), (51.896, 6.722), (51.899, 6.732), (51.930, 6.789), (51.959, 6.799), (51.964, 6.829), (51.986, 6.830), (52.028, 6.753), (52.040, 6.688), (52.070, 6.695), (52.082, 6.748), (52.093, 6.745), (52.095, 6.755), (52.119, 6.761), (52.120, 6.855), (52.130, 6.873), (52.156, 6.880), (52.176, 6.908), (52.181, 6.951), (52.225, 6.985), (52.235, 7.061), (52.241, 7.066), (52.274, 7.029), (52.292, 7.026), (52.352, 7.072), (52.374, 7.072), (52.399, 7.059), (52.403, 7.036), (52.429, 7.011), (52.467, 6.992), (52.466, 6.978), (52.444, 6.962), (52.435, 6.942), (52.450, 6.853), (52.460, 6.854), (52.464, 6.753), (52.486, 6.698), (52.521, 6.705), (52.553, 6.681), (52.549, 6.716), (52.563, 6.726), (52.562, 6.767), (52.589, 6.719), (52.615, 6.727), (52.627, 6.710), (52.648, 6.753), (52.653, 6.873), (52.640, 6.919), (52.646, 6.976), (52.633, 7.040), (52.643, 7.056), (52.810, 7.072), (52.838, 7.093), (52.850, 7.087), (52.942, 7.182), (53.007, 7.217), (53.081, 7.199), (53.113, 7.203), (53.122, 7.183), (53.138, 7.179), (53.177, 7.204), (53.180, 7.227), (53.188, 7.208), (53.198, 7.218), (53.215, 7.217), (53.332, 7.188), (53.324, 7.062), (53.332, 6.995), (53.349, 6.994), (53.394, 6.952), (53.457, 6.916), (53.469, 6.858), (53.494, 6.820), (53.576, 6.637), (53.567, 6.614), (53.599, 6.544), (53.749, 6.403), (53.728, 6.263), (53.707, 6.196), (53.701, 5.980), (53.667, 5.839), (53.680, 5.655), (53.669, 5.465), (53.655, 5.400), (53.624, 5.323), (53.568, 5.014), (53.523, 4.889), (53.480, 4.809), (53.433, 4.758), (53.379, 4.626), (53.321, 4.539), (53.282, 4.509), (53.232, 4.493), (53.152, 4.421), (53.040, 4.345), (53.005, 4.331), (52.954, 4.328), (52.867, 4.361), (52.776, 4.315), (52.592, 4.280), (52.526, 4.221), (52.480, 4.206), (52.434, 4.209), (52.331, 4.130), (52.266, 4.063), (52.185, 3.938), (52.157, 3.818), (52.107, 3.724), (52.047, 3.665), (51.980, 3.638), (51.917, 3.524), (51.879, 3.421), (51.844, 3.361), (51.787, 3.308), (51.722, 3.288), (51.645, 3.143), (51.601, 3.102)];
    let mut c = false; for i in 0..LAND.len() { let (p, q) = (LAND[i], LAND[(i + 1) % LAND.len()]); if (p.0 > a) != (q.0 > a) && o < (q.1 - p.1) * (a - p.0) / (q.0 - p.0) + p.1 { c = !c } } c
}
/// The part of the world one can fly in: south, west, north, east.
pub const MAP: [f64; 4] = [27.0, -25.0, 71.5, 41.0];
/// The map frame: its zero, and the turn from Earth-centred axes into its own.
struct Frame { home: (f64, f64), zero: DVec3, turn: DMat3 }
impl Frame { fn new(lat: f64, lon: f64) -> Self { Self { home: (lat, lon), zero: ecef(lat, lon, 0.0), turn: axes(lat, lon).transpose() } } }
/// Old frames are never freed: another thread may still be reading one, and there is one for every hundred kilometres flown.
static FRAME: AtomicPtr<Frame> = AtomicPtr::new(std::ptr::null_mut());
fn frame() -> &'static Frame {
    let p = FRAME.load(Ordering::Acquire); if !p.is_null() { return unsafe { &*p } }
    let first = Box::into_raw(Box::new(Frame::new(45.7, 6.5)));
    match FRAME.compare_exchange(std::ptr::null_mut(), first, Ordering::AcqRel, Ordering::Acquire) { Ok(_) => unsafe { &*first }, Err(won) => { drop(unsafe { Box::from_raw(first) }); unsafe { &*won } } }
}
/// How positions and directions of the old map frame become those of the new one.
#[derive(Clone, Copy, Debug)] pub struct Turn { pub rot: DQuat, pub by: DVec3 }
impl Turn { pub fn point(&self, p: DVec3) -> DVec3 { self.rot * p + self.by } }
/// Moves the map frame's zero. "Up" is only up near it, so it comes along on a long flight. Whoever keeps places in the map frame has to turn them:
/// in the game `common` calls this and tells everyone.
pub fn rehome(lat: f64, lon: f64) -> Turn {
    let old = frame(); let new = Box::leak(Box::new(Frame::new(lat, lon))); let turn = new.turn * old.turn.transpose(); let by = new.turn * (old.zero - new.zero);
    FRAME.store(new, Ordering::Release); Turn { rot: DQuat::from_mat3(&turn).normalize(), by }
}
/// Whose maps show the ground around the frame's zero.
/// Whether a place is in the lowlands, where weather comes in from the sea: neither the Alps, the Pyrenees nor Corsica. The Balearics and Barcelona count as low.
pub fn low(lat: f64, lon: f64) -> bool { !((42.9..48.0).contains(&lat) && (4.6..16.4).contains(&lon) || corsica(lat, lon) || (42.0..45.6).contains(&lat) && lon > 2.0 || (42.0..43.4).contains(&lat) && lon < 4.6) }
/// Whether a place is on Corsica.
pub fn corsica(lat: f64, lon: f64) -> bool { (41.2..43.2).contains(&lat) && (8.3..9.8).contains(&lon) }
pub fn here() -> Country { let h = home(); Country::at(h.0, h.1) }
/// Latitude and longitude of the map frame's zero.
pub fn home() -> (f64, f64) { frame().home }

/// Earth-centred coordinates.
pub fn ecef(lat: f64, lon: f64, h: f64) -> DVec3 {
    let ((s, c), (sl, cl)) = (lat.to_radians().sin_cos(), lon.to_radians().sin_cos());
    let n = A / (1.0 - E2 * s * s).sqrt();
    DVec3::new((n + h) * c * cl, (n + h) * c * sl, (n * (1.0 - E2) + h) * s)
}
/// Latitude, longitude and height of an Earth-centred point.
pub fn from_ecef(p: DVec3) -> (f64, f64, f64) {
    let r = p.x.hypot(p.y);
    let (mut lat, mut h) = ((p.z / (r * (1.0 - E2))).atan(), 0.0);
    for _ in 0..5 {
        let s = lat.sin();
        let n = A / (1.0 - E2 * s * s).sqrt();
        h = r / lat.cos() - n;
        lat = (p.z / (r * (1.0 - E2 * n / (n + h)))).atan();
    }
    (lat.to_degrees(), p.y.atan2(p.x).to_degrees(), h)
}
/// East, up and south at a place, in Earth-centred axes.
fn axes(lat: f64, lon: f64) -> DMat3 {
    let ((s, c), (sl, cl)) = (lat.to_radians().sin_cos(), lon.to_radians().sin_cos());
    DMat3::from_cols(DVec3::new(-sl, cl, 0.0), DVec3::new(c * cl, c * sl, s), DVec3::new(s * cl, s * sl, -c))
}
pub fn to_map(lat: f64, lon: f64, h: f64) -> DVec3 { let f = frame(); f.turn * (ecef(lat, lon, h) - f.zero) }
/// Latitude, longitude and height of a point in the map frame.
pub fn from_map(p: DVec3) -> (f64, f64, f64) { let f = frame(); from_ecef(f.turn.transpose() * p + f.zero) }
/// Turns a place's own level axes (x east, y up, z south) into the map frame. "Up" in Chamonix is not quite "up" in Annecy.
pub fn level(lat: f64, lon: f64) -> DQuat { DQuat::from_mat3(&(frame().turn * axes(lat, lon))).normalize() }
/// The local up direction at a point in the map frame.
pub fn up_at(p: DVec3) -> DVec3 { let (lat, lon, _) = from_map(p); level(lat, lon) * DVec3::Y }
/// Body axes to map frame, for a true heading, pitch (nose up positive) and roll (right wing down positive).
pub fn attitude(lat: f64, lon: f64, heading: f64, pitch: f64, roll: f64) -> DQuat {
    level(lat, lon) * DQuat::from_rotation_y(-heading.to_radians()) * DQuat::from_rotation_x(pitch.to_radians()) * DQuat::from_rotation_z(-roll.to_radians())
}
/// Any angle as a compass shows it: 0 up to, but never quite, 360.
pub fn compass(deg: f64) -> f64 { let d = deg.rem_euclid(360.0); if d >= 360.0 { 0.0 } else { d } }
/// True heading (0 to 360), pitch and roll: the inverse of [`attitude`].
pub fn heading_pitch_roll(lat: f64, lon: f64, rot: DQuat) -> (f64, f64, f64) {
    let q = level(lat, lon).inverse() * rot;
    let (f, r, u) = (q * DVec3::NEG_Z, q * DVec3::X, q * DVec3::Y);
    (compass(f.x.atan2(-f.z).to_degrees()), f.y.clamp(-1.0, 1.0).asin().to_degrees(), (-r.y).atan2(u.y).to_degrees())
}
/// Distance in metres and true bearing in degrees from one place to another.
pub fn distance_bearing(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let d = axes(a.0, a.1).transpose() * (ecef(b.0, b.1, 0.0) - ecef(a.0, a.1, 0.0));
    let (dla, dlo) = ((b.0 - a.0).to_radians(), (b.1 - a.1).to_radians());
    let h = (dla / 2.0).sin().powi(2) + a.0.to_radians().cos() * b.0.to_radians().cos() * (dlo / 2.0).sin().powi(2);
    // The chord above is exact for bearing; the arc is what a map or a DME-less pilot measures.
    let arc = if d.length() < 50e3 { d.length() } else { 2.0 * 6_371_008.8 * h.sqrt().asin() };
    (arc, compass(d.x.atan2(-d.z).to_degrees()))
}
/// The place `metres` away on a true bearing.
pub fn offset(lat: f64, lon: f64, bearing: f64, metres: f64) -> (f64, f64) {
    let b = bearing.to_radians();
    let s = lat.to_radians().sin();
    let w = 1.0 - E2 * s * s;
    let (m, n) = (A * (1.0 - E2) / w.powf(1.5), A / w.sqrt());
    (lat + (metres * b.cos() / m).to_degrees(), lon + (metres * b.sin() / (n * lat.to_radians().cos())).to_degrees())
}

/// A Web Mercator map tile, numbered as map servers do: y grows southwards.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Tile { pub z: u8, pub x: u32, pub y: u32 }
impl Tile {
    /// A place in tile units at zoom `z`: the whole part is the tile, the fraction the position inside it.
    pub fn units(lat: f64, lon: f64, z: u8) -> (f64, f64) {
        let n = (1u64 << z) as f64;
        ((lon + 180.0) / 360.0 * n, (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n)
    }
    pub fn at(lat: f64, lon: f64, z: u8) -> Self { let (x, y) = Self::units(lat, lon, z); Self { z, x: x as u32, y: y as u32 } }
    /// Latitude and longitude of a point in the tile: `u` 0 to 1 eastwards, `v` 0 to 1 southwards.
    pub fn lat_lon(self, u: f64, v: f64) -> (f64, f64) {
        let n = (1u64 << self.z) as f64;
        ((std::f64::consts::PI * (1.0 - 2.0 * (self.y as f64 + v) / n)).sinh().atan().to_degrees(), (self.x as f64 + u) / n * 360.0 - 180.0)
    }
    pub fn parent(self) -> Self { Self { z: self.z - 1, x: self.x / 2, y: self.y / 2 } }
    /// North-west, north-east, south-west, south-east.
    pub fn children(self) -> [Self; 4] { [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| Self { z: self.z + 1, x: self.x * 2 + i, y: self.y * 2 + j }) }
    /// Width on the ground in metres.
    pub fn width(self) -> f64 { let lat = self.lat_lon(0.5, 0.5).0; std::f64::consts::TAU * A * lat.to_radians().cos() / (1u64 << self.z) as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn the_dutch_border() { for (name, la, lo, ours) in [("Schiphol", 52.308, 4.764, true), ("Maastricht airport", 50.911, 5.777, true), ("Venlo", 51.37, 6.17, true), ("Enschede", 52.22, 6.89, true), ("Texel", 53.12, 4.83, true), ("Vlissingen", 51.44, 3.57, true), ("Düsseldorf airport", 51.289, 6.767, false), ("Weeze airport", 51.602, 6.142, false), ("Antwerp airport", 51.189, 4.460, false), ("Emden", 53.37, 7.2, false), ("Knokke", 51.34, 3.29, false), ("Paris", 48.86, 2.35, false)] { assert_eq!(Country::at(la, lo) == Country::Netherlands, ours, "{name}") } }
    #[test] fn map_round_trip() { let (a, b, h) = from_map(to_map(45.3967, 6.6347, 2008.0)); assert!((a - 45.3967).abs() < 1e-9 && (b - 6.6347).abs() < 1e-9 && (h - 2008.0).abs() < 1e-4); }
    #[test] fn axes_point_the_right_way() {
        let n = to_map(45.71, 6.5, 0.0); let e = to_map(45.7, 6.51, 0.0);
        assert!(n.z < -1000.0 && n.x.abs() < 1.0 && e.x > 700.0 && e.z.abs() < 1.0 && (to_map(45.7, 6.5, 100.0).y - 100.0).abs() < 1e-6);
        let sea = to_map(45.7, 6.5 + 50e3 / 77_900.0, 0.0); assert!((sea.y + 196.0).abs() < 4.0, "{sea}");
    }
    #[test] fn attitude_round_trip() {
        for (h, p, r) in [(0.0, 0.0, 0.0), (90.0, 10.0, 0.0), (224.0, -7.0, 35.0), (359.0, 40.0, -120.0)] {
            let (a, b, c) = heading_pitch_roll(45.4, 6.63, attitude(45.4, 6.63, h, p, r)); assert!(((a - h + 180.0).rem_euclid(360.0) - 180.0).abs() < 1e-6 && (0.0..360.0).contains(&a) && (b - p).abs() < 1e-6 && (c - r).abs() < 1e-6, "{h} {p} {r} -> {a} {b} {c}");
        }
        assert_eq!(compass(-1e-17), 0.0);
        // Heading east, nose up, right wing down.
        let q = attitude(home().0, home().1, 90.0, 10.0, 20.0); assert!((q * DVec3::NEG_Z).x > 0.9 && (q * DVec3::NEG_Z).y > 0.1 && (q * DVec3::X).y < -0.3);
    }
    #[test] fn offsets_and_bearings_agree() { let (la, lo) = offset(45.4, 6.63, 224.0, 5000.0); let (d, b) = distance_bearing((45.4, 6.63), (la, lo)); assert!((d - 5000.0).abs() < 5.0 && (b - 224.0).abs() < 0.1, "{d} {b}"); }
    #[test] fn tiles() { let t = Tile::at(45.3967, 6.6347, 16); let (n, w) = t.lat_lon(0.0, 0.0); let (s, e) = t.lat_lon(1.0, 1.0); assert!(n > 45.3967 && s < 45.3967 && w < 6.6347 && e > 6.6347 && (t.width() - 429.0).abs() < 2.0, "{}", t.width()); assert!(t.children().iter().all(|c| c.parent() == t)); }
}
