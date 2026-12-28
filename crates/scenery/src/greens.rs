//! Follow the greens: lamps let into the ground light up along the way the controllers have allowed, ahead of the player only, and a red bar where one has to wait.
use crate::{field::{self, Lamp}, look::{Burning, Lamps}, shape::Sheet};
use bevy::{light::NotShadowCaster, math::DVec2, prelude::*};
use common::{Flight, Frame, Land, MapPos, Stage, Sun, Weather, geo, radio::Cleared, world::airports};

/// Metres from lamp to lamp, how far ahead they burn, and how close before the nose they go out.
const APART: f64 = 15.0; const AHEAD: f64 = 400.0; const NOSE: f64 = 8.0;
const GREEN: Vec3 = Vec3::new(0.03, 1.0, 0.30); const RED: Vec3 = Vec3::new(1.0, 0.04, 0.015);

pub struct GreensPlugin;
impl Plugin for GreensPlugin { fn build(&self, app: &mut App) { app.add_systems(Update, shine.in_set(Frame::View)); } }

/// The allowed way in metres east and north of its beginning.
#[derive(Default)] pub struct Path { from: (f64, f64), scale: (f64, f64), points: Vec<DVec2>, far: Vec<f64>, /// It ends before a runway, where one waits.
    bar: bool }
impl Path {
    pub fn new(way: &[(f64, f64)]) -> Self {
        let Some(&from) = way.first() else { return Self::default() }; let scale = (111_320.0 * from.0.to_radians().cos(), 111_140.0); let mut p = Self { from, scale, ..default() };
        for &q in way { let d = p.local(q); if p.points.last().is_none_or(|l| l.distance(d) > 0.05) { p.far.push(p.far.last().zip(p.points.last()).map_or(0.0, |(f, l)| f + l.distance(d))); p.points.push(d) } }
        p.bar = way.last().is_some_and(|&q| waits(q)); p
    }
    fn local(&self, q: (f64, f64)) -> DVec2 { DVec2::new((q.1 - self.from.1) * self.scale.0, (q.0 - self.from.0) * self.scale.1) }
    fn lat_lon(&self, p: DVec2) -> (f64, f64) { (self.from.0 + p.y / self.scale.1, self.from.1 + p.x / self.scale.0) }
    fn long(&self) -> f64 { self.far.last().copied().unwrap_or(0.0) }
    /// The place so many metres along, and the direction there.
    fn at(&self, s: f64) -> (DVec2, DVec2) { let i = self.far.partition_point(|f| *f <= s).clamp(1, self.points.len() - 1); let (a, b) = (self.points[i - 1], self.points[i]); let long = self.far[i] - self.far[i - 1]; (a.lerp(b, ((s - self.far[i - 1]) / long).clamp(0.0, 1.0)), (b - a) / long) }
    /// How far along the aircraft is, and how far beside. A way may cross itself, so the search begins where the aircraft was.
    fn progress(&self, at: DVec2, was: f64) -> (f64, f64) {
        let look = |from: f64, to: f64| (1..self.points.len()).filter(|&i| self.far[i] >= from && self.far[i - 1] <= to).map(|i| { let (a, d) = (self.points[i - 1], self.points[i] - self.points[i - 1]); let t = ((at - a).dot(d) / d.length_squared()).clamp(0.0, 1.0); (self.far[i - 1] + t * d.length(), at.distance(a + d * t)) }).min_by(|a, b| a.1.total_cmp(&b.1));
        match look(was - 40.0, was + 120.0) { Some(n) if n.1 < 40.0 => n, _ => look(0.0, f64::MAX).unwrap_or((0.0, f64::MAX)) }
    }
}
/// Whether the end of a way is a place to wait before a runway, and not a parking place or the runway itself.
fn waits(q: (f64, f64)) -> bool {
    let Some(a) = airports().iter().find(|a| a.near(q.0, q.1)) else { return false }; if a.places().iter().any(|s| geo::distance_bearing((s.lat, s.lon), q).0 < 12.0) { return false }
    let beside = |r: &common::world::Runway| { let (x, y) = r.along_right(q.0, q.1); (x > -150.0 && x < r.length_m() + 150.0).then_some(y.abs() - r.width_m / 2.0) }; !a.runways.iter().any(|r| r.contains(q.0, q.1)) && a.runways.iter().filter_map(beside).any(|d| d > 0.0 && d < 150.0)
}
/// The lamps that burn when the aircraft is so far along: their distances along the way.
fn burning(p: &Path, s: f64) -> std::ops::Range<i64> { let first = ((s + NOSE) / APART).ceil() as i64; let last = ((s + AHEAD).min(p.long()) / APART).floor() as i64; first..(last + 1).max(first) }

#[derive(Component)] struct Greens;
#[derive(Default)] struct Lit { way: Vec<(f64, f64)>, path: Path, s: f64, shown: Option<(i64, i64, bool, bool)>, paint: Option<Handle<Lamps>> }
#[allow(clippy::too_many_arguments)]
fn shine(mut lit: Local<Lit>, cleared: Res<Cleared>, flight: Res<Flight>, land: Option<Res<Land>>, stage: Res<State<Stage>>, sun: Res<Sun>, weather: Res<Weather>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<Lamps>>, old: Query<Entity, With<Greens>>) {
    let lit = &mut *lit; let Some(land) = land else { return };
    if lit.way != cleared.way { lit.way = cleared.way.clone(); lit.path = Path::new(&lit.way); lit.s = 0.0; lit.shown = None }
    let on = *stage.get() == Stage::Flying && lit.path.points.len() > 1 && flight.on_ground;
    if !on { for e in &old { commands.entity(e).try_despawn(); } lit.shown = None; return }
    let paint = lit.paint.get_or_insert_with(|| paints.add(Lamps { burning: default() })).clone();
    // By day they have to hold their own against sunlit concrete, by night a hundredth of that is plenty.
    let now = Burning { spare: 1.0 - 0.965 * sun.night, haze: 3.0 / (weather.visibility_km.max(0.1) * 1000.0), ..default() };
    if paints.get(&paint).is_some_and(|m| (m.burning.spare - now.spare).abs() > 0.01 || m.burning.haze != now.haze) && let Some(mut m) = paints.get_mut(&paint) { m.burning = now }
    let (s, aside) = lit.path.progress(lit.path.local((flight.lat, flight.lon)), lit.s); lit.s = s; let which = burning(&lit.path, s); let bar = lit.path.bar && lit.path.long() - s < AHEAD;
    // Until the ground is there in full they would float; and who has left the way far behind sees none.
    let near = lit.path.lat_lon(lit.path.at(s).0); let show = (which.start, which.end, bar, land.ground(near.0, near.1).exact && aside < 150.0); if lit.shown == Some(show) && !old.is_empty() { return } if lit.shown == Some(show) && which.is_empty() && !bar { return }
    lit.shown = Some(show); for e in &old { commands.entity(e).try_despawn(); } if !show.3 || which.is_empty() && !bar { return }
    let place = |p: DVec2| { let (lat, lon) = lit.path.lat_lon(p); geo::to_map(lat, lon, land.ground(lat, lon).height + 0.06) }; let centre = place(lit.path.at(s).0); let up = geo::up_at(centre).as_vec3(); let mut sheet = Sheet::default();
    let mut put = |p: DVec2, dir: DVec2, colour: Vec3, power: f32| { let at = place(p); let back = (place(p - dir) - at).as_vec3().normalize_or(Vec3::X); field::lamp(&mut sheet, (at - centre).as_vec3(), (back + up * 0.35).normalize(), Lamp::Mast, power, colour, 0.0) };
    for k in which { let (p, dir) = lit.path.at(k as f64 * APART); put(p, dir, GREEN, 900.0) }
    if bar { let (p, dir) = lit.path.at(lit.path.long()); let side = DVec2::new(dir.y, -dir.x); for k in -5..=5 { put(p + side * k as f64 * 1.8, dir, RED, 1_400.0) } }
    commands.spawn((Name::new("follow the greens"), Greens, Mesh3d(meshes.add(sheet.mesh())), MeshMaterial3d(paint), NotShadowCaster, common::mirrored(), MapPos(centre)));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lyon() -> &'static common::world::Airport { airports().iter().find(|a| a.icao == "LFLL").unwrap() }
    #[test] fn the_greens_burn_ahead_and_never_behind() {
        let (a, b) = ((45.72, 5.08), geo::offset(45.72, 5.08, 90.0, 1_000.0)); let p = Path::new(&[a, b]); assert!((p.long() - 1_000.0).abs() < 5.0);
        let r = burning(&p, 100.0); assert!(r.start as f64 * APART > 105.0 && (r.end - 1) as f64 * APART <= 500.0 && r.end - r.start >= 25); let r = burning(&p, 995.0); assert!(r.is_empty());
        let (s, aside) = p.progress(p.local(geo::offset(45.72, 5.08, 90.0, 300.0)), 280.0); assert!((s - 300.0).abs() < 2.0 && aside < 1.0);
    }
    #[test] fn a_red_bar_only_where_one_waits_for_a_runway() {
        let a = lyon(); let lines = a.holds.iter().filter(|h| waits((h.lat, h.lon))).count(); assert!(lines >= 20 && lines < a.holds.len(), "{lines} of {}: at the lines before a runway, not at those between taxiways", a.holds.len()); let r = &a.runways[0]; assert!(!waits(r.at(500.0, 0.0)), "not on the runway"); let s = a.places()[a.stands.len()]; assert!(!waits((s.lat, s.lon)), "not on a stand");
    }
}
