//! An airfield as its controllers know it: who works there, which runway suits the wind, who is on it, and the ways between stands and runways.
use bevy::math::DVec2;
use common::{geo, world::{Airport, Runway, Stand, Surface, airports, inside}};
use scenery::taxi::{Net, heading, way};

/// Fields with a control tower, and what their controllers are called on the radio: the tower, the ground controller where there is one of his own, and who leads aircraft in and out.
const TOWERS: [(&str, &str, bool, &str); 105] = [
    ("LFLL", "Lyon", true, "Lyon"), ("LFLP", "Annecy", false, "Chambéry"), ("LFLB", "Chambéry", false, "Chambéry"), ("LFMN", "Nice", true, "Nice"), ("LFMD", "Cannes", false, "Nice"), ("LFKJ", "Ajaccio", false, "Ajaccio"), ("LFKB", "Bastia", false, "Bastia"), ("LFKC", "Calvi", false, "Ajaccio"), ("LFKF", "Figari", false, "Ajaccio"),
    ("LFBH", "La Rochelle", false, "La Rochelle"), ("LFAT", "Le Touquet", false, "Lille"), ("LFPG", "De Gaulle", true, "De Gaulle"), ("LSGG", "Geneva", true, "Geneva"), ("LSGS", "Sion", false, "Sion"), ("LSZH", "Zurich", true, "Zurich"), ("LEPA", "Palma", true, "Palma"), ("LEMH", "Menorca", false, "Menorca"), ("LEIB", "Ibiza", true, "Ibiza"), ("LEBL", "Barcelona", true, "Barcelona"),
    ("EHAM", "Schiphol", true, "Schiphol"), ("EHRD", "Rotterdam", false, "Rotterdam"), ("EHLE", "Lelystad", false, "Schiphol"),
    ("EDDF", "Frankfurt", true, "Langen"), ("EDDM", "Munich", true, "Munich"), ("EDDB", "Berlin", true, "Bremen"), ("EDDH", "Hamburg", true, "Bremen"), ("EDDL", "Düsseldorf", true, "Langen"), ("EDDK", "Köln-Bonn", true, "Langen"), ("EDDS", "Stuttgart", true, "Langen"), ("EDDP", "Leipzig", true, "Munich"), ("EDDN", "Nuremberg", true, "Munich"), ("EDDV", "Hannover", true, "Bremen"),
    ("LOWW", "Vienna", true, "Vienna"), ("LOWI", "Innsbruck", true, "Innsbruck"), ("LOWS", "Salzburg", true, "Salzburg"), ("LOWG", "Graz", false, "Graz"), ("LOWK", "Klagenfurt", false, "Klagenfurt"),
    ("LIRF", "Fiumicino", true, "Roma"), ("LIMC", "Malpensa", true, "Milano"), ("LIML", "Linate", true, "Milano"), ("LIPZ", "Venezia", true, "Venezia"), ("LIPE", "Bologna", true, "Bologna"), ("LIRN", "Napoli", true, "Napoli"), ("LICC", "Catania", false, "Catania"), ("LICJ", "Palermo", false, "Palermo"), ("LIMF", "Torino", false, "Torino"),
    ("LIEO", "Olbia", false, "Olbia"), ("EBBR", "Brussels", true, "Brussels"), ("EBCI", "Charleroi", true, "Brussels"), ("EBAW", "Antwerp", false, "Brussels"), ("EBOS", "Ostend", false, "Ostend"), ("EGLL", "Heathrow", true, "Heathrow"), ("EGKK", "Gatwick", true, "Gatwick"), ("EGSS", "Stansted", true, "Essex"), ("EGCC", "Manchester", true, "Manchester"),
    ("EGPH", "Edinburgh", true, "Edinburgh"), ("EGPF", "Glasgow", true, "Glasgow"), ("EGBB", "Birmingham", true, "Birmingham"), ("EGGW", "Luton", true, "Essex"), ("EIDW", "Dublin", true, "Dublin"), ("EICK", "Cork", false, "Cork"), ("EINN", "Shannon", false, "Shannon"), ("EKCH", "Kastrup", true, "Copenhagen"), ("ESSA", "Arlanda", true, "Stockholm"),
    ("ESGG", "Landvetter", false, "Göteborg"), ("ENGM", "Gardermoen", true, "Oslo"), ("ENBR", "Flesland", true, "Flesland"), ("ENTC", "Tromsø", false, "Tromsø"), ("EFHK", "Helsinki", true, "Helsinki"), ("EFRO", "Rovaniemi", false, "Rovaniemi"), ("BIKF", "Keflavik", true, "Keflavik"), ("LEMD", "Madrid", true, "Madrid"), ("LEMG", "Malaga", true, "Malaga"),
    ("LEAL", "Alicante", true, "Alicante"), ("LEZL", "Sevilla", false, "Sevilla"), ("LPPT", "Lisboa", true, "Lisboa"), ("LPPR", "Porto", true, "Porto"), ("LPFR", "Faro", true, "Faro"), ("LPMA", "Madeira", false, "Madeira"), ("GCTS", "Tenerife South", true, "Canarias"), ("GCLP", "Canarias", true, "Canarias"), ("EPWA", "Okecie", true, "Warszawa"),
    ("EPKK", "Balice", true, "Krakow"), ("LKPR", "Ruzyne", true, "Praha"), ("LZIB", "Stefanik", true, "Bratislava"), ("LHBP", "Budapest", true, "Budapest"), ("LROP", "Otopeni", true, "Bucuresti"), ("LBSF", "Sofia", true, "Sofia"), ("LJLJ", "Ljubljana", false, "Ljubljana"), ("LDZA", "Zagreb", true, "Zagreb"), ("LDDU", "Dubrovnik", false, "Dubrovnik"),
    ("LDSP", "Split", true, "Split"), ("LYBE", "Beograd", true, "Beograd"), ("EETN", "Tallinn", true, "Tallinn"), ("EVRA", "Riga", true, "Riga"), ("EYVI", "Vilnius", true, "Vilnius"), ("UKBB", "Boryspil", true, "Kyiv"), ("LGAV", "Athinai", true, "Athinai"), ("LGTS", "Makedonia", true, "Thessaloniki"), ("LGSR", "Santorini", false, "Santorini"),
    ("LGKR", "Kerkira", false, "Kerkira"), ("LCLK", "Larnaca", true, "Nicosia"), ("LMML", "Luqa", true, "Malta"), ("LATI", "Tirana", true, "Tirana"), ("LYTV", "Tivat", false, "Tivat")];
/// Airports between mountains, where nobody is led by headings and heights: the crew finds its own way down.
const VALLEYS: [&str; 9] = ["LPMA", "LYTV", "LDDU", "LOWI", "LSGS", "LFLP", "LFLB", "LFKC", "LFKJ"];
pub fn towered(a: &Airport) -> bool { TOWERS.iter().any(|t| t.0 == a.icao) }
fn office(a: &Airport) -> Option<&'static (&'static str, &'static str, bool, &'static str)> { TOWERS.iter().find(|t| t.0 == a.icao) }
/// The name used on the radio.
pub fn name(a: &Airport) -> &str { office(a).map_or_else(|| match a.icao.as_str() { "LFLE" => "Challes", "LFHU" => "Alpe d'Huez", "LFTZ" => "La Môle", "LFEY" => "Île d'Yeu", "LESB" => "Son Bonet", _ => a.name.split(' ').next().unwrap_or(&a.name) }, |t| t.1) }
/// The name of a destination: the city where the radio only knows the field, as in "Rome Fiumicino" or "Copenhagen".
pub fn city(a: &Airport) -> &str { if a.name.starts_with(name(a)) || office(a).is_none() || a.icao.starts_with("LS") { name(a) } else { &a.name } }
pub fn approach_name(a: &Airport) -> &str { office(a).map_or(name(a), |t| t.3) }
pub fn has_ground(a: &Airport) -> bool { office(a).is_some_and(|t| t.2) }
pub fn valley(a: &Airport) -> bool { VALLEYS.contains(&a.icao.as_str()) }

/// One direction of a runway: its place in the airport's list, and the end where it is flown from, 0 or 1.
pub type End = (usize, usize);
pub fn runway_name(a: &Airport, (lane, end): End) -> &str { let r = &a.runways[lane]; if end == 0 { &r.names.0 } else { &r.names.1 } }
/// What an aircraft needs of a runway.
#[derive(Clone, Copy, Debug)] pub struct Need { pub airliner: bool, pub long_m: f64 }
/// Which way the airliners of `scenery::traffic` go here: 1 in the direction the runways are listed, -1 against it. They land on one runway and start from another.
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Flow { pub sign: f64, pub start: usize, pub land: usize }
/// The same choice that the traffic makes when it appears: the player's runway decides, then the wind aloft.
pub fn flow(a: &Airport, chosen: Option<&str>, wind_from: f64, wind_kt: f64) -> Option<Flow> {
    if !a.major() { return None } let mut by: Vec<usize> = (0..a.runways.len()).collect(); by.sort_by(|x, y| a.runways[*y].length_m().total_cmp(&a.runways[*x].length_m()));
    let given = chosen.and_then(|c| a.runways.iter().find_map(|r| if r.names.0 == c { Some(1.0) } else if r.names.1 == c { Some(-1.0) } else { None }));
    let sign = given.unwrap_or_else(|| if wind_kt < 4.0 { -1.0 } else if (wind_from - a.runways[0].heading(0)).to_radians().cos() > 0.0 { 1.0 } else { -1.0 }); Some(Flow { sign, start: by[0], land: *by.get(1).unwrap_or(&by[0]) })
}
/// Knots of wind on the nose when flying off from this end.
pub fn headwind(r: &Runway, end: usize, from: f64, kt: f64) -> f64 { (from - r.heading(end)).to_radians().cos() * kt }
/// The directions one may use now, the best first: into the wind, long enough, not against the traffic.
pub fn runways(a: &Airport, wind: (f64, f64), need: Need, landing: bool, flow: Option<Flow>) -> Vec<End> {
    let all: Vec<End> = (0..a.runways.len()).flat_map(|l| [(l, 0), (l, 1)]).filter(|&(l, e)| a.runways[l].land_only.is_none_or(|o| (o as usize == e) == landing)).collect();
    let against = |(l, e): End| flow.is_some_and(|f| (l == f.start || l == f.land) && (if e == 0 { 1.0 } else { -1.0 }) != f.sign);
    let fits = |(l, _): End| { let r = &a.runways[l]; r.length_m() >= need.long_m && (!need.airliner || r.surface == Surface::Asphalt && r.width_m >= 30.0) };
    let mut good: Vec<End> = all.iter().copied().filter(|&e| fits(e) && !against(e)).collect(); if good.is_empty() { good = all.iter().copied().filter(|&e| fits(e)).collect() } if good.is_empty() { good = all }
    let score = |(l, e): End| { let r = &a.runways[l]; let head = headwind(r, e, wind.0, wind.1); let cross = ((wind.0 - r.heading(e)).to_radians().sin() * wind.1).abs();
        head - 0.4 * cross + if r.surface == Surface::Asphalt { 4.0 } else { 0.0 } + (r.length_m() / 1000.0).min(3.0) * 0.5 + flow.map_or(0.0, |f| if l == if landing { f.land } else { f.start } { 4.0 } else { 0.0 }) };
    good.sort_by(|x, y| score(*y).total_cmp(&score(*x))); good
}

/// Another aircraft, as seen from the tower. Its speed is east and north, metres per second.
#[derive(Clone, Copy, Debug)] pub struct Plane { pub at: (f64, f64), pub high_m: f64, pub vel: DVec2, pub on_ground: bool }
/// Why a runway cannot be given away.
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Taken { /// Somebody is on it.
    On, /// Somebody is about to land on it, so many metres out.
    Final(f64), /// Somebody has just left it and is still close ahead.
    Leaving }

/// A way over the ground with the places on it where a runway begins, metres from its start.
#[derive(Clone, Debug, Default)] pub struct Route { pub points: Vec<DVec2>, pub far: Vec<f64>, pub stops: Vec<(f64, usize)>, pub total: f64 }
impl Route {
    const STEP: f64 = 6.0;
    pub fn new(p: &Place, corners: &[DVec2]) -> Self {
        let mut points: Vec<DVec2> = vec![]; for w in corners.windows(2) { let long = w[0].distance(w[1]); let n = (long / Self::STEP).ceil().max(1.0) as usize; for k in 0..n { points.push(w[0].lerp(w[1], k as f64 / n as f64)) } } points.extend(corners.last());
        let mut far = vec![0.0]; for w in points.windows(2) { far.push(far[far.len() - 1] + w[0].distance(w[1])) } far.truncate(points.len()); let total = far.last().copied().unwrap_or(0.0); let mut r = Route { points, far, stops: vec![], total };
        for (k, l) in p.net.lanes.iter().enumerate() {
            let half = p.a.runways[k].width_m / 2.0; let on = |q: DVec2| { let (a, s) = l.along_right(q); s.abs() < half + 2.0 && a > -5.0 && a < l.length + 5.0 }; let side = |q: DVec2| l.along_right(q).1.abs();
            let mut i = 0; while i < r.points.len() {
                let Some(j) = (i..r.points.len()).find(|&j| on(r.points[j])) else { break }; let out = |far: f64| (i..j).rev().find(|&n| side(r.points[n]) >= far || r.far[j] - r.far[n] > 260.0);
                // Where the line across the taxiway is, if the map has it; otherwise at the usual distance.
                let painted = (i..j).rev().take_while(|&n| r.far[j] - r.far[n] < 260.0).filter_map(|n| { let near = p.holds.iter().filter(|h| h.1 == k).map(|h| h.0.distance(r.points[n])).fold(f64::MAX, f64::min); (near < 9.0).then_some((n, near)) }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|n| n.0);
                if let Some(n) = painted.or_else(|| out(if half >= 20.0 { 90.0 } else { half + 28.0 })) .or_else(|| out(half + 12.0)) { r.stops.push((r.far[n], k)) } else if j > 0 { r.stops.push((r.far[i], k)) }
                // On to where it is well off this runway again.
                i = (j..r.points.len()).find(|&n| side(r.points[n]) > half + 25.0).unwrap_or(r.points.len());
            }
        }
        r.stops.sort_by(|a, b| a.0.total_cmp(&b.0)); r
    }
    pub fn at(&self, s: f64) -> DVec2 { if self.points.is_empty() { return DVec2::ZERO } let i = self.far.partition_point(|f| *f < s).clamp(1.min(self.points.len() - 1), self.points.len() - 1); if i == 0 { return self.points[0] } let long = (self.far[i] - self.far[i - 1]).max(1e-6); self.points[i - 1].lerp(self.points[i], ((s - self.far[i - 1]) / long).clamp(0.0, 1.0)) }
    /// How far along the nearest point is, looking first around where one was; and how far away the way is.
    pub fn progress(&self, at: DVec2, was: f64) -> (f64, f64) {
        let look = |from: f64, to: f64| (0..self.points.len()).filter(|&i| self.far[i] >= from && self.far[i] <= to).map(|i| (self.far[i], self.points[i].distance(at))).min_by(|a, b| a.1.total_cmp(&b.1)); let near = look(was - 40.0, was + 160.0); let r = match near { Some(n) if n.1 < 40.0 => n, _ => look(0.0, f64::MAX).unwrap_or((0.0, f64::MAX)) };
        (r.0, r.1)
    }
    /// The points up to `to` metres.
    pub fn until(&self, to: f64) -> Vec<DVec2> { let n = self.far.partition_point(|f| *f < to); let mut v = self.points[..n].to_vec(); if n > 0 { v.push(self.at(to)) } v }
}

/// The airfield with its taxiways.
pub struct Place { pub k: usize, pub a: &'static Airport, pub net: Net, /// Lines to wait at, with the runway behind each.
    pub holds: Vec<(DVec2, usize)>, /// Whether a landing is guided down by a beam at each end of each runway.
    pub beams: Vec<[bool; 2]> }
impl Place {
    /// Takes a moment for the largest airports; `beams` are latitude, longitude and course of the landing beams.
    pub fn new(k: usize, beams: &[(f64, f64, f64)]) -> Self {
        let a = &airports()[k]; let mut net = Net::new(a, |i| !scenery::resting(a, i)); let at = (net.lat_lon(DVec2::ZERO), net.lat_lon(DVec2::ONE)); net.mend(&|p| { let (la, lo) = (at.0.0 + (at.1.0 - at.0.0) * p.y, at.0.1 + (at.1.1 - at.0.1) * p.x); a.pavement.iter().any(|r| inside(&r[0], la, lo) && !r[1..].iter().any(|h| inside(h, la, lo))) });
        let holds = a.holds.iter().filter_map(|h| { let p = net.local(h.lat, h.lon); let behind = (0..net.lanes.len()).filter(|&l| { let (x, y) = net.lanes[l].along_right(p); x > -120.0 && x < net.lanes[l].length + 120.0 && y.abs() < 170.0 }).min_by(|&x, &y| net.lanes[x].along_right(p).1.abs().total_cmp(&net.lanes[y].along_right(p).1.abs()))?; Some((p, behind)) }).collect();
        let beams = a.runways.iter().map(|r| [0, 1].map(|e| { let h = r.heading(e); beams.iter().any(|b| ((b.2 - h + 540.0).rem_euclid(360.0) - 180.0).abs() < 4.0 && { let (x, y) = r.along_right(b.0, b.1); x > -2_000.0 && x < r.length_m() + 2_000.0 && y.abs() < 120.0 }) })).collect(); Place { k, a, net, holds, beams }
    }
    pub fn local(&self, at: (f64, f64)) -> DVec2 { self.net.local(at.0, at.1) }
    /// The runway somebody at this place is on.
    pub fn on_runway(&self, p: DVec2) -> Option<usize> { (0..self.net.lanes.len()).find(|&k| { let (x, y) = self.net.lanes[k].along_right(p); let r = &self.a.runways[k]; y.abs() < r.width_m / 2.0 + 1.0 && x > -5.0 && x < r.length_m() + 5.0 }) }
    /// Metres still to fly to the start of the runway, and how far to the right of its line; beyond the start it is negative.
    pub fn before(&self, (lane, end): End, p: DVec2) -> (f64, f64) { let l = &self.net.lanes[lane]; let (x, y) = l.along_right(p); if end == 0 { (-x, y) } else { (x - l.length, -y) } }
    /// Whether somebody is on a runway, about to land on it at this end, or has just left.
    pub fn taken(&self, e: End, planes: &[Plane]) -> Option<Taken> {
        let r = &self.a.runways[e.0]; let half = r.width_m / 2.0; let floor = self.a.elevation_m; let dir = way(r.heading(e.1)); let mut out: Option<Taken> = None;
        for p in planes { let at = self.local(p.at); let (d, side) = self.before(e, at); let over = d < 40.0 && d > -r.length_m() - 40.0;
            let why = if p.on_ground { (over && side.abs() < half + 12.0).then_some(Taken::On) }
                else if d > 0.0 && d < 6_000.0 && side.abs() < 150.0 + d * 0.1 && p.vel.dot(dir) > 20.0 && p.high_m < floor + 100.0 + d * 0.09 { Some(Taken::Final(d)) }
                else if d <= 0.0 && side.abs() < 400.0 && p.vel.dot(dir) > 20.0 && p.high_m < floor + 700.0 && d > -r.length_m() - 3_000.0 { if over && p.high_m < floor + 12.0 { Some(Taken::On) } else { Some(Taken::Leaving) } }
                // Somebody lands the other way.
                else if d < -r.length_m() && d > -r.length_m() - 6_000.0 && side.abs() < 600.0 && p.vel.dot(dir) < -20.0 && p.high_m < floor + 400.0 { Some(Taken::Final(-d - r.length_m())) } else { None };
            out = match (out, why) { (None, w) => w, (Some(Taken::On), _) | (_, Some(Taken::On)) => Some(Taken::On), (Some(Taken::Final(a)), Some(Taken::Final(b))) => Some(Taken::Final(a.min(b))), (Some(Taken::Final(a)), _) => Some(Taken::Final(a)), (_, Some(Taken::Final(b))) => Some(Taken::Final(b)), (o, _) => o } }
        out
    }
    /// Whether one may roll across a runway, whichever way it is used.
    pub fn crossable(&self, lane: usize, planes: &[Plane]) -> bool { [0, 1].into_iter().all(|e| !matches!(self.taken((lane, e), planes), Some(Taken::On | Taken::Final(_)))) }

    /// The way from a place to the start of a runway, with the end of the way in the middle of it.
    pub fn way_out(&self, from: DVec2, nose: Option<DVec2>, e: End, need: Need) -> Option<Route> {
        let l = self.net.lanes[e.0]; let sign = if e.1 == 0 { 1.0 } else { -1.0 }; let start = if e.1 == 0 { 0.0 } else { l.length }; let left = |m: f64| if e.1 == 0 { l.length - m } else { m };
        let doors: Vec<_> = self.net.mouths.iter().filter(|m| m.lane == e.0 && m.forward as f64 * sign <= 0.0 && left(m.middle) > need.long_m.min(l.length * 0.6) && (!need.airliner || (m.middle - start).abs() < 900.0)).collect();
        // An airliner wants the whole runway, a small one is content with less, but not with a short piece of it.
        let goals: Vec<(usize, f64)> = doors.iter().map(|m| (m.node, (m.middle - start).abs() * if need.airliner { 3.0 } else { 1.0 })).collect(); let (mut c, g) = self.net.guide(from, nose, &goals)?; let m = doors[g];
        c.push(l.at(m.middle)); c.push(l.at(m.middle + sign * 70.0)); Some(Route::new(self, &c))
    }
    /// The way to a parking place.
    pub fn way_in(&self, from: DVec2, nose: Option<DVec2>, stand: &Stand) -> Option<Route> {
        let at = self.local((stand.lat, stand.lon)); let goals: Vec<(usize, f64)> = self.net.around(at, 90.0).into_iter().take(12).map(|(n, far)| (n, far * 6.0)).collect(); let (mut c, _) = self.net.guide(from, nose, &goals)?; c.push(at); Some(Route::new(self, &c))
    }
    /// The parking place somebody stands on, by its number in [`Airport::places`].
    pub fn stand_at(&self, p: DVec2) -> Option<usize> { self.a.places().iter().enumerate().map(|(i, s)| (i, self.local((s.lat, s.lon)).distance(p))).filter(|s| s.1 < 22.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|s| s.0) }
    /// The nearest free parking places that suit an aircraft, by their numbers in [`Airport::places`]: gates for an airliner, open stands for others.
    /// `half` is half an airliner's span; the wide ones need more room to the next one that stands there, where that can be had.
    pub fn free_stands(&self, from: DVec2, half: Option<f64>, planes: &[Plane]) -> Vec<usize> {
        let room = half.map_or(22.0, |h| h.max(17.1) + 27.9); let all = self.stands_with(room, from, half.is_some(), planes); if all.is_empty() && room > 45.0 { self.stands_with(45.0, from, true, planes) } else { all }
    }
    fn stands_with(&self, room: f64, from: DVec2, airliner: bool, planes: &[Plane]) -> Vec<usize> {
        let places = self.a.places(); let own = self.a.stands.len(); let resting = |s: &Stand| self.a.spots.iter().enumerate().any(|(k, o)| geo::distance_bearing((s.lat, s.lon), (o.0.lat, o.0.lon)).0 < room * 0.7 && scenery::resting(self.a, k));
        let mut all: Vec<(usize, f64)> = places.iter().enumerate().filter(|(i, s)| { let p = self.local((s.lat, s.lon)); let taken = planes.iter().any(|o| o.on_ground && self.local(o.at).distance(p) < room); !taken && (*i < own && !airliner || !resting(s)) && self.net.nearest(p).is_some_and(|n| n.1 < 90.0) })
            .map(|(i, s)| (i, self.local((s.lat, s.lon)).distance(from) + if (i < own) == airliner { 3_000.0 } else { 0.0 })).collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1)); all.into_iter().map(|a| a.0).collect()
    }
    /// The number painted on the ground in front of a stand, if it has one.
    pub fn stand_number(&self, i: usize) -> Option<usize> { scenery::taxi::stand_number(self.a, i) }
    /// Whether an aircraft can only leave this stand tail first: a bridge or a building is before its nose.
    pub fn nose_in(&self, i: usize, airliner: bool) -> bool {
        let places = self.a.places(); let Some(s) = places.get(i) else { return false }; let near = |r: f64| self.a.bridges.iter().any(|b| geo::distance_bearing((s.lat, s.lon), (b.0.lat, b.0.lon)).0 < r); if !airliner { return near(38.0) }
        let paved = |d: f64| { let q = geo::offset(s.lat, s.lon, s.heading, d); self.a.pavement.iter().any(|p| inside(&p[0], q.0, q.1) && !p[1..].iter().any(|h| inside(h, q.0, q.1))) }; near(48.0) || !paved(32.0) || !paved(48.0) || !paved(62.0)
    }
    /// Which way the nose should point once an aircraft is pushed off its stand: along the way out, where that has turned off the stand's own line.
    pub fn face(&self, stand: &Stand, e: End, need: Need) -> Option<f64> {
        let at = self.local((stand.lat, stand.lon)); let back = -way(stand.heading); let r = self.way_out(at, None, e, need)?; let d = (0..60).map(|k| k as f64 * 4.0).find(|&d| d + 60.0 < r.total && (r.at(d + 20.0) - r.at(d)).normalize_or_zero().dot(back) < 0.5)?; Some(heading(r.at(d + 47.0) - r.at(d + 25.0)))
    }
}
/// The landing beams known to the radios: latitude, longitude and true course.
pub fn beams(list: &str) -> Vec<(f64, f64, f64)> { list.lines().filter_map(|l| { let mut w = l.split_whitespace(); if w.next() != Some("LOC") { return None } let w: Vec<&str> = w.collect(); let n = |i: usize| w.get(i).and_then(|v| v.parse::<f64>().ok()); Some((n(2)?, n(3)?, n(6)?)) }).collect() }

#[cfg(test)]
pub fn place(icao: &str) -> Place { let b = beams(&std::fs::read_to_string(common::sim::root().join("assets/avionics/navaids.txt")).unwrap()); Place::new(airports().iter().position(|a| a.icao == icao).unwrap(), &b) }
#[cfg(test)]
mod tests {
    use super::*;
    const BIG: Need = Need { airliner: true, long_m: 2_000.0 }; const SMALL: Need = Need { airliner: false, long_m: 400.0 };
    fn field(icao: &str) -> &'static Airport { airports().iter().find(|a| a.icao == icao).unwrap() }
    #[test] fn the_runway_in_use_follows_the_wind_and_the_length() {
        let a = field("LFMN"); let best = |a: &Airport, w, need, landing, f| runway_name(a, runways(a, w, need, landing, f)[0]).to_string();
        assert!(best(a, (220.0, 15.0), BIG, true, None).starts_with("22")); assert!(best(a, (40.0, 15.0), BIG, true, None).starts_with("04"));
        assert_eq!(best(field("LFLP"), (40.0, 12.0), BIG, false, None).len(), 2, "no airliner on the grass"); assert_eq!(best(field("LFLJ"), (220.0, 20.0), SMALL, true, None), "22"); assert_eq!(best(field("LFLJ"), (220.0, 20.0), SMALL, false, None), "04", "an altiport is left downhill whatever the wind");
        let l = field("LFLL"); let f = flow(l, None, 180.0, 2.0); assert_eq!(f.unwrap().sign, -1.0); assert_eq!(best(l, (175.0, 3.0), BIG, false, f), "35L", "not against the airliners"); assert_eq!(best(l, (175.0, 3.0), BIG, true, f), "35R"); assert_eq!(flow(l, Some("17R"), 0.0, 20.0).unwrap().sign, 1.0);
    }
    #[test] fn a_runway_is_taken_by_who_is_on_it_or_about_to_be() {
        let p = place("LFLL"); let e = (0, 1); let r = &p.a.runways[0]; let dir = way(r.heading(1)); let at = |d: f64, high: f64, v: f64, on_ground| { let q = r.at(r.length_m() + d, 0.0); Plane { at: q, high_m: p.a.elevation_m + high, vel: dir * v, on_ground } };
        assert_eq!(p.taken(e, &[]), None); assert_eq!(p.taken(e, &[at(-500.0, 0.0, 30.0, true)]), Some(Taken::On)); assert!(matches!(p.taken(e, &[at(3000.0, 160.0, 72.0, false)]), Some(Taken::Final(d)) if (d - 3000.0).abs() < 10.0));
        assert_eq!(p.taken(e, &[at(-3000.0, 200.0, 75.0, false)]), Some(Taken::Leaving)); assert_eq!(p.taken((1, 1), &[at(-500.0, 0.0, 30.0, true)]), None, "the other runway is free"); assert_eq!(p.taken(e, &[at(20_000.0, 1000.0, 72.0, false)]), None);
    }
    #[test] fn every_gate_of_the_big_airports_has_a_way_out_and_in() {
        for icao in ["LFLL", "LFMN", "LSGG", "EHAM", "LFPG", "LEPA", "LEBL", "LSZH"] {
            let t = std::time::Instant::now(); let p = place(icao); let built = t.elapsed(); let e = runways(p.a, (0.0, 0.0), BIG, false, flow(p.a, None, 0.0, 0.0))[0]; let l = runways(p.a, (0.0, 0.0), BIG, true, flow(p.a, None, 0.0, 0.0))[0];
            let far = p.net.lanes[l.0].length * if l.1 == 0 { 0.7 } else { 0.3 }; let off = p.net.node(p.net.mouths.iter().filter(|m| m.lane == l.0).min_by(|a, b| (a.middle - far).abs().total_cmp(&(b.middle - far).abs())).unwrap().node); let (mut out, mut home, mut n) = (0, 0, 0); let t = std::time::Instant::now(); let all = p.a.places(); let step = (all.len() / 20).max(1);
            for (i, s) in all.iter().enumerate().step_by(step) { n += 1; let at = p.local((s.lat, s.lon)); if p.way_out(at, None, e, BIG).is_none() || p.way_in(off, None, s).is_none() { println!("  {icao} {i} at {at:.0}: nearest line {:?}", p.net.nearest(at)) } if let Some(r) = p.way_out(at, None, e, BIG) { out += 1; assert!(r.stops.last().is_some_and(|s| s.1 == e.0), "{icao} {i}: a line to wait at before {} in {:?}", runway_name(p.a, e), r.stops) }
                if p.way_in(off, None, s).is_some() { home += 1 } }
            println!("{icao}: {out} out and {home} in of {n}, runway {}, built in {built:?}, {:?} for a pair, beams {:?}", runway_name(p.a, e), t.elapsed() / n, p.beams); assert!(out * 10 >= n * 8 && home * 10 >= n * 8, "{icao}");
        }
    }
    #[test] fn a_gate_with_a_bridge_wants_a_push_and_an_open_stand_does_not() {
        let p = place("LFLL"); let all = p.a.places(); let pushed: Vec<usize> = (0..all.len()).filter(|&i| p.nose_in(i, true)).collect(); println!("{} of {} places at Lyon need a push; {:?} have a number", pushed.len(), all.len(), (0..all.len()).filter_map(|i| p.stand_number(i)).collect::<Vec<_>>());
        assert!(pushed.len() > 5); let i = pushed[pushed.len() - 1]; assert!(p.face(all[i], (0, 1), BIG).is_some()); assert!(!p.nose_in(0, false), "a small aircraft rolls off by itself");
    }
}
#[cfg(test)]
mod islands {
    /// Prints which parts of the taxiway network hang together.
    #[test] fn the_taxiways_hang_together() { for icao in ["LFLL", "LFMN", "LSGG", "LFLP", "LFLB", "LFKB", "LEPA", "LEBL", "LSZH"] { let p = super::place(icao); let parts = p.net.parts(); println!("{icao}: parts {:?}", parts.iter().map(|v| v.len()).collect::<Vec<_>>());
        for v in parts.iter().skip(1).filter(|v| v.len() > 3).take(12) { let gap = v.iter().map(|&a| parts[0].iter().map(|&b| p.net.node(a).distance(p.net.node(b))).fold(f64::MAX, f64::min)).fold(f64::MAX, f64::min); println!("   {} points around {:.0}, {gap:.1} m from the rest", v.len(), p.net.node(v[0])) } } }
}
