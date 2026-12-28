//! The radio stations and airfields around the area, from `assets/avionics/navaids.txt`.
use glam::DVec3;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Vor, Ndb, Dme, Localizer, GlideSlope, OuterMarker, MiddleMarker, InnerMarker, Airport }

#[derive(Clone, Copy, Debug)]
pub struct Navaid {
    pub kind: Kind,
    pub ident: &'static str,
    /// MHz, or kHz for an NDB. Zero where there is none.
    pub frequency: f64,
    pub lat: f64,
    pub lon: f64,
    pub elevation_ft: f64,
    pub range_nm: f64,
    /// VOR: station declination. DME: distance bias, nm. Localizer and glide slope: true course. Marker: true course.
    pub course: f64,
    /// Localizer: full width of the course sector. Glide slope: its angle. Degrees.
    pub width: f64,
    pub name: &'static str,
    /// Antenna position in the map frame of `geo`.
    pub pos: DVec3,
}

fn parse(line: &'static str) -> Option<Navaid> {
    let mut rest = line;
    let mut word = || {
        let (w, r) = rest.split_once(' ')?;
        rest = r;
        Some(w)
    };
    let kind = match word()? {
        "VOR" => Kind::Vor, "NDB" => Kind::Ndb, "DME" => Kind::Dme, "LOC" => Kind::Localizer, "GS" => Kind::GlideSlope,
        "OM" => Kind::OuterMarker, "MM" => Kind::MiddleMarker, "IM" => Kind::InnerMarker, "APT" => Kind::Airport,
        _ => return None,
    };
    let ident = word()?;
    let mut n = [0.0; 7];
    for v in &mut n {
        *v = word()?.parse().ok()?;
    }
    let [frequency, lat, lon, elevation_ft, range_nm, course, width] = n;
    Some(Navaid { kind, ident, frequency, lat, lon, elevation_ft, range_nm, course, width, name: rest.trim(), pos: geo::to_map(lat, lon, elevation_ft * 0.3048) })
}

/// Every station and airfield, for the radios and for maps.
pub fn navaids() -> &'static [Navaid] {
    static ALL: LazyLock<Vec<Navaid>> = LazyLock::new(|| include_str!("../../../assets/avionics/navaids.txt").lines().filter(|l| !l.starts_with('#')).filter_map(parse).collect());
    &ALL
}

/// The nearest station on a frequency among the kinds wanted.
pub fn tuned(frequency: f64, pos: DVec3, wanted: &[Kind]) -> Option<&'static Navaid> {
    navaids()
        .iter()
        .filter(|n| wanted.contains(&n.kind) && (n.frequency - frequency).abs() < 0.004)
        .min_by(|a, b| a.pos.distance_squared(pos).total_cmp(&b.pos.distance_squared(pos)))
}
