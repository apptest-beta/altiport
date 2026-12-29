//! Airfields: pavement and painted lines laid onto the ground, lamps, and the small things that stand beside a runway.
use crate::shape::{self, Lay, Sheet};
use bevy::{math::{DVec2, DVec3}, prelude::*};
use common::{geo::{self, Tile}, world::{Airport, EndPaint, GROUND_ZOOM, Lights, Photo, Runway, Surface}};
use std::sync::Arc;

/// What `pavement.wesl` tells apart by the whole part of the colour's alpha; the fraction is how worn by tyres the place is.
#[derive(Clone, Copy, PartialEq)] enum Coat { Apron, Runway, Black, White, Yellow, Red, /// Lies under all the others.
    Bed, /// Oil and rubber where airliners stand, and what their wheels leave along the taxi lines. Both only darken what they lie on.
    Stain, Track }
pub struct Made { /// The map position that everything is measured from.
    pub centre: DVec3, pub ground: Sheet, /// Oil and rubber on it.
    pub marks: Sheet, pub lamps: Sheet, pub posts: Sheet, /// Lit boards.
    pub signs: Sheet, /// Feet of the windsock masts.
    pub socks: Vec<Vec3>, /// Other people's aircraft: the name of its file, where its wheels stand, and how it is turned on the map. Large buildings come the same way.
    pub parked: Vec<(String, Vec3, Quat)>, /// Lights on masts beside large stands, and which way they point.
    pub floods: Vec<(Vec3, Quat)>, /// Their light on the ground.
    pub lit: Option<Light> }
/// Light on the ground seen from above, a texel every four metres: where its corner is, metres east and south of the airport, how many texels wide and high, and lux for every thousand candela, as pairs of half floats: from the lamps that face the stand, and from those that face all other ways.
pub struct Light { pub corner: Vec2, pub size: UVec2, pub lux: Vec<u8> }
impl Light { pub const STEP: f32 = 4.0;
    fn new(masts: &[(Vec2, Vec2)]) -> Option<Self> {
        const REACH: f32 = 170.0; if masts.is_empty() { return None } let (lo, hi) = masts.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), m| (a.min(m.0), b.max(m.0))); let corner = lo - REACH; let size = ((hi - lo + 2.0 * REACH) / Self::STEP).ceil().as_uvec2().max(UVec2::ONE).min(UVec2::splat(4096)); let mut sum = vec![[0f32; 2]; (size.x * size.y) as usize];
        for &(foot, target) in masts { let top = foot.extend(crate::parked::MAST); let aim = (target.extend(0.0) - top).normalize(); let from = ((foot - REACH - corner) / Self::STEP).max(Vec2::ZERO).as_uvec2(); let to = ((foot + REACH - corner) / Self::STEP).as_uvec2().min(size - 1);
            for y in from.y..=to.y { for x in from.x..=to.x { let at = corner + (Vec2::new(x as f32, y as f32) + 0.5) * Self::STEP; let d = at.extend(0.0) - top; let r = d.length(); let angle = d.angle_between(aim); let cone = ((1.15f32 - angle) / 0.6).clamp(0.0, 1.0); let fade = (1.0 - (r / 130.0).powi(4)).max(0.0); let s = &mut sum[(y * size.x + x) as usize]; s[0] += 1_000.0 * cone * cone * fade * fade * (-d.z / r) / (r * r);
                // Reflectors spread the rest evenly: hardly less at sixty metres than below the mast.
                let flat = at.distance(foot.lerp(target, 0.6)) / 78.0; s[1] += 0.17 * (-flat * flat).exp() * (1.0 - (at.distance(foot) / REACH).powi(8)).max(0.0) } } }
        Some(Self { corner, size, lux: sum.iter().flat_map(|v| [half(v[0]), half(0.34 * (1.0 - (-v[1] / 0.34).exp()))]).flat_map(u16::to_le_bytes).collect() })
    } }
/// A small positive number in sixteen bits.
fn half(v: f32) -> u16 { if v < 6.2e-5 { return 0 } let b = v.min(60_000.0).to_bits(); (((b >> 23) as i32 - 112) << 10) as u16 | (b >> 13 & 0x3ff) as u16 }
/// Every tile an airfield needs heights and photos of.
pub fn tiles(a: &Airport) -> Vec<Tile> {
    let near = a.runways.iter().flat_map(|r| [-600.0, 0.0, r.length_m(), r.length_m() + 600.0].map(|x| r.at(x, 0.0))).chain(a.pavement.iter().flat_map(|p| p[0].iter().copied())).chain(a.windsocks.iter().copied());
    let mut all: Vec<_> = near.flat_map(|(lat, lon)| [-0.0004, 0.0004].into_iter().flat_map(move |d| [-0.0005, 0.0005].map(|e| Tile::at(lat + d, lon + e, GROUND_ZOOM)))).collect();
    // Between the ends as well.
    for r in &a.runways { let mut x = 0.0; while x < r.length_m() { for side in [-60.0, 60.0] { let (lat, lon) = r.at(x, side); all.push(Tile::at(lat, lon, GROUND_ZOOM)) } x += 100.0 } }
    // Wide aprons have tiles in their middle, and long edges cross tiles without a corner in them.
    for area in &a.pavement { let ring = &area[0]; for (k, p) in ring.iter().enumerate() { let q = ring[(k + 1) % ring.len()]; let n = (geo::distance_bearing(*p, q).0 / 60.0).ceil().max(1.0); for i in 0..n as usize { let t = i as f64 / n; all.push(Tile::at(p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t, GROUND_ZOOM)) } }
        let (lo, hi) = ring.iter().fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(l, h), p| ((l.0.min(p.0), l.1.min(p.1)), (h.0.max(p.0), h.1.max(p.1)))); let (from, to) = (Tile::at(hi.0, lo.1, GROUND_ZOOM), Tile::at(lo.0, hi.1, GROUND_ZOOM));
        for y in from.y..=to.y { for x in from.x..=to.x { let t = Tile { z: GROUND_ZOOM, x, y }; let (lat, lon) = t.lat_lon(0.5, 0.5); if common::world::inside(ring, lat, lon) { all.push(t) } } } }
    for (_, s) in &a.models { all.push(Tile::at(s.lat, s.lon, GROUND_ZOOM)) }
    all.sort_by_key(|t| (t.y, t.x)); all.dedup(); all
}

/// Colours of the pavement that were already looked up, by cells of two metres.
type Seen = std::cell::RefCell<bevy::platform::collections::HashMap<[i32; 2], Vec3>>;
struct Painter<'a> { lay: Lay, photos: &'a [Arc<Photo>], centre: DVec3, field: (f64, f64), sheet: Sheet, seen: &'a Seen, /// One colour for all, instead of the photo's.
    even: Option<Vec3>, /// Counts metres ahead and to the right from here, looking this way; the last tells one stand from another.
    from: Option<((f64, f64), f64, f32, f64)>, /// Oil and rubber, and the stands that they lie around.
    marks: Sheet, spots: &'a [(f64, f64)], /// What the aprons round the stands look like on the whole: there the photo shows aircraft and their shade.
    tone: Option<Vec3> }
impl Painter<'_> {
    fn grid(at: (f64, f64)) -> DVec2 { Lay::grid(at.0, at.1) }
    /// The pavement's own colour here, from the aerial photo. The darker pixels of a small patch are taken, so that lines and aircraft do not count.
    fn tint(&self, lat: f64, lon: f64) -> Vec3 {
        let t = Tile::at(lat, lon, GROUND_ZOOM); let (x, y) = Tile::units(lat, lon, GROUND_ZOOM);
        let Some(p) = self.photos.iter().find(|p| p.tile == t) else { return Vec3::splat(0.13) };
        let s = p.size as i32; let (i, j) = ((x.fract() * s as f64) as i32, (y.fract() * s as f64) as i32); let mut seen: Vec<[u8; 3]> = vec![];
        for b in -4..=4 { for a in -4..=4 { let k = (((j + b).clamp(0, s - 1) * s + (i + a).clamp(0, s - 1)) * 4) as usize; seen.push([p.rgba[k], p.rgba[k + 1], p.rgba[k + 2]]) } }
        seen.sort_by_key(|c| c.iter().map(|&v| v as u32).sum::<u32>()); let few = &seen[8..36];
        let c = few.iter().fold(Vec3::ZERO, |s, c| s + shape::linear(*c)) / few.len() as f32;
        // Greener than any asphalt means that the outline runs over grass here.
        let grey = c.element_sum() / 3.0; Vec3::splat(grey).lerp(c, 0.6).clamp(Vec3::splat(0.03), Vec3::splat(0.35))
    }
    /// How much rubber lies on a taxi line here: it fades out where the stands end.
    fn busy(&self, lat: f64, lon: f64) -> f32 {
        let east = lat.to_radians().cos() * 111_320.0; let near = self.spots.iter().map(|s| ((s.0 - lat) * 111_150.0).powi(2) + ((s.1 - lon) * east).powi(2)).fold(f64::MAX, f64::min).sqrt(); let t = ((190.0 - near) / 110.0).clamp(0.0, 1.0) as f32; t * t * (3.0 - 2.0 * t)
    }
    /// A trail along a whole line, `wide` metres across. It knows how far along it is, so that its streaks run on from piece to piece.
    fn trail(&mut self, points: &[(f64, f64)], wide: f64, seed: f32) {
        let mut p: Vec<(f64, f64)> = vec![]; for &q in points { if p.last().is_none_or(|l| geo::distance_bearing(*l, q).0 > 0.3) { p.push(q) } } if p.len() < 2 { return }
        let ways: Vec<f64> = p.windows(2).map(|w| geo::distance_bearing(w[0], w[1]).1).collect();
        // Corners lie on the line that halves each bend, so that one piece ends where the next begins.
        let edge = |k: usize| { let (a, b) = (ways[k.max(1) - 1], ways[k.min(ways.len() - 1)]); let bend = (b - a + 540.0).rem_euclid(360.0) - 180.0; let way = a + bend / 2.0; let half = wide / 2.0 / (bend / 2.0).to_radians().cos().max(0.6); [90.0, -90.0].map(|s| Self::grid(geo::offset(p[k].0, p[k].1, way + s, half))) };
        let mut gone = 0.0; for k in 0..ways.len() {
            let far = geo::distance_bearing(p[k], p[k + 1]).0; let mid = ((p[k].0 + p[k + 1].0) / 2.0, (p[k].1 + p[k + 1].1) / 2.0);
            if self.busy(mid.0, mid.1) > 0.0 { let (c, d) = (edge(k), edge(k + 1)); self.from = Some((p[k], ways[k], seed, gone)); self.lay([c[0], c[1], d[1]], Coat::Track, None); self.lay([c[0], d[1], d[0]], Coat::Track, None) }
            gone += far;
        }
        self.from = None;
    }
    /// Grass, going by the photo.
    fn lawn(&self, lat: f64, lon: f64) -> bool { let c = self.tint(lat, lon); c.y > c.x * 1.05 && c.y > c.z * 1.10 }
    fn lay(&mut self, t: shape::Tri, coat: Coat, on: Option<&Runway>) {
        let (photos, centre, field) = (self.photos, self.centre, self.field); let mut lay = std::mem::take(&mut self.lay); let dirty = matches!(coat, Coat::Stain | Coat::Track); let mut sheet = std::mem::take(if dirty { &mut self.marks } else { &mut self.sheet });
        let me = Painter { lay: Lay::default(), photos, centre, field, sheet: Sheet::default(), seen: self.seen, even: self.even, from: self.from, marks: Sheet::default(), spots: self.spots, tone: self.tone }; let east = geo::distance_bearing(field, (field.0, field.1 + 0.001)).0 * 1000.0;
        lay.drape(t, |piece| {
            for &(g, at, normal) in piece {
                let (lat, lon) = Lay::lat_lon(g); let uv = Vec2::new(((lon - field.1) * east) as f32, ((field.0 - lat) * 111_150.0) as f32);
                let (along, right) = match (on, me.from) { (Some(r), _) => r.along_right(lat, lon), (None, Some((o, way, _, start))) => { let (d, b) = geo::distance_bearing(o, (lat, lon)); let b = (b - way).to_radians(); (start + d * b.cos(), d * b.sin()) } _ => (0.0, 1000.0) }; let tint = if coat == Coat::Track { Vec3::splat(me.busy(lat, lon)) } else if coat == Coat::Stain { Vec3::ONE } else if let Some(t) = me.even { t } else { *me.seen.borrow_mut().entry([(uv.x * 0.5).round() as i32, (uv.y * 0.5).round() as i32]).or_insert_with(|| { let c = me.tint(lat, lon); me.tone.map_or(c, |t| c.lerp(t, 0.8 * me.busy(lat, lon))) }) };
                sheet.vertex((at - centre).as_vec3(), normal, uv, Vec2::new(along as f32, right as f32), tint.extend(if coat == Coat::Bed { -1.0 } else { coat as u8 as f32 } + on.map_or(me.from.map_or(0.02, |f| f.2), |r| worn(r, along).clamp(0.02, 0.98))));
            }
            sheet.fan(piece.len() as u32);
        });
        self.lay = lay; *if dirty { &mut self.marks } else { &mut self.sheet } = sheet;
    }
    /// A convex painted shape in runway metres, seen by a pilot who flies away from `end`: first along, then to the right.
    fn mark(&mut self, r: &Runway, end: usize, corners: &[(f64, f64)], coat: Coat) {
        let p: Vec<_> = corners.iter().map(|&(x, y)| Self::grid(if end == 0 { r.at(x, y) } else { r.at(r.length_m() - x, -y) })).collect();
        for k in 1..p.len() - 1 { self.lay([p[0], p[k], p[k + 1]], coat, Some(r)) }
    }
    fn rect(&mut self, r: &Runway, end: usize, from: f64, to: f64, left: f64, right: f64, coat: Coat) { if to > from { self.mark(r, end, &[(from, left), (to, left), (to, right), (from, right)], coat) } }
    /// A painted line through places on the ground, so many metres wide.
    fn line(&mut self, points: &[(f64, f64)], wide: f64, coat: Coat) {
        let east = (self.field.0.to_radians()).cos() * 111_320.0; let flat = |p: (f64, f64)| DVec2::new((p.1 - self.field.1) * east, (p.0 - self.field.0) * 111_150.0); let back = |v: DVec2| Self::grid((self.field.0 + v.y / 111_150.0, self.field.1 + v.x / east));
        let p: Vec<DVec2> = points.iter().map(|&p| flat(p)).collect(); if p.len() < 2 { return }
        let side: Vec<DVec2> = (0..p.len()).map(|k| (p[(k + 1).min(p.len() - 1)] - p[k.saturating_sub(1)]).normalize_or_zero().perp() * wide / 2.0).collect(); let c: Vec<[DVec2; 2]> = p.iter().zip(&side).map(|(p, s)| [back(*p + *s), back(*p - *s)]).collect();
        for w in c.windows(2) { self.lay([w[0][0], w[0][1], w[1][1]], coat, None); self.lay([w[0][0], w[1][1], w[1][0]], coat, None) }
    }
    fn end(&mut self, r: &Runway, e: usize, p: &EndPaint) {
        use Coat::*; let w = r.width_m / 2.0; let side = r.paint.edge.map_or(w - 0.6, |e| e[0] + e[1] / 2.0);
        if let Some(x) = p.line { self.rect(r, e, x, x + 1.0, -w + 0.5, w - 0.5, White) }
        if let Some(x) = p.bar { self.rect(r, e, x, x + 2.0, -side, side, White) }
        if let Some([x, length, n]) = p.stripes {
            let n = n as usize; let pitch = (side - 0.6) / (n as f64 + 0.15); let wide = (pitch * 0.58).min(1.8);
            for k in 0..n { let mid = pitch * (k as f64 + 0.72); for s in [-1.0, 1.0] { self.rect(r, e, x, x + length, s * mid - wide / 2.0, s * mid + wide / 2.0, White) } }
        }
        if let Some([x, tall]) = p.digits {
            let name = if e == 0 { &r.names.0 } else { &r.names.1 }; let (wide, gap) = (tall * 0.36, tall * 0.22);
            for (k, c) in name.chars().filter(char::is_ascii_digit).enumerate() { let left = if k == 0 { -gap / 2.0 - wide } else { gap / 2.0 }; for s in digit(c) { let q: Vec<_> = s.iter().map(|&(a, b)| (x + b * tall, left + a * wide)).collect(); self.mark(r, e, &q, White) } }
        }
        // Beside the centre line's extension on a runway with a single figure pair, the letter stands alone in the middle.
        if let Some([x, tall]) = p.letter { let name = if e == 0 { &r.names.0 } else { &r.names.1 }; let wide = tall * 0.36; for c in name.chars().filter(char::is_ascii_alphabetic) { for s in digit(c) { let q: Vec<_> = s.iter().map(|&(a, b)| (x + b * tall, (a - 0.5) * wide)).collect(); self.mark(r, e, &q, White) } } }
        for &(x, bars) in &p.zones { for s in [-1.0, 1.0] { for k in 0..bars { let mid = s * (9.8 + 2.95 * k as f64); self.rect(r, e, x, x + 22.5, mid - 0.95, mid + 0.95, White) } } }
        if let Some([x, length, mid, wide]) = p.aim { for s in [-1.0, 1.0] { self.rect(r, e, x, x + length, s * mid - wide / 2.0, s * mid + wide / 2.0, White) } }
        for &x in &p.touch { for s in [-1.0, 1.0] { self.rect(r, e, x, x + 23.0, s * 10.5 - 1.6, s * 10.5 + 1.6, White) } }
        for &x in &p.arrows { self.rect(r, e, x.max(0.0), x + 20.0, -0.45, 0.45, White); self.mark(r, e, &[(x + 20.0, -3.0), (x + 30.0, 0.0), (x + 20.0, -1.2)], White); self.mark(r, e, &[(x + 20.0, 1.2), (x + 30.0, 0.0), (x + 20.0, 3.0)], White); self.rect(r, e, x + 20.0, x + 22.0, -1.0, 1.0, White) }
        for &x in &p.chevrons { for s in [-1.0, 1.0] { self.mark(r, e, &[(x + 10.0, 0.0), (x + 8.6, 0.0), (x, s * (w - 1.0)), (x + 1.4, s * (w - 1.0))], Yellow) } }
        for &[x, length, wide] in &p.step { for s in [-1.0, 1.0] { let (a, b) = (s * (side - 1.0), s * (side - 1.0 - wide)); self.rect(r, e, x, x + length, a.min(b), a.max(b), White) } }
    }
}
/// How much rubber lies here: most a little beyond each touchdown point.
fn worn(r: &Runway, along: f64) -> f32 {
    let end = |e: usize| { if r.land_only.is_some_and(|l| l as usize != e) { return 0.0 } let x = if e == 0 { along } else { r.length_m() - along }; let aim = r.paint.ends[e].aim.map_or(r.displaced_m[e] + 90.0, |a| a[0] + 20.0); let far = r.length_m() * 0.11; (-((x - aim - far * 0.4) / far).powi(2)).exp() };
    (end(0) + 0.8 * end(1)).min(1.0) as f32 * if r.length_m() > 1500.0 { 0.95 } else { 0.6 }
}
/// The figures as painted on runways: convex pieces in a box one wide and one tall.
fn digit(c: char) -> Vec<[(f64, f64); 4]> {
    let bar = |y: f64| [(0.0, y), (1.0, y), (1.0, y + 0.09), (0.0, y + 0.09)]; let post = |x: f64, a: f64, b: f64| [(x, a), (x + 0.25, a), (x + 0.25, b), (x, b)];
    let (low, mid, top) = (bar(0.0), bar(0.47), bar(0.91)); let (left, right) = (|a, b| post(0.0, a, b), |a, b| post(0.75, a, b));
    match c {
        '0' => vec![low, top, left(0.09, 0.91), right(0.09, 0.91)], '1' => vec![post(0.38, 0.0, 1.0), [(0.12, 0.80), (0.38, 0.88), (0.38, 1.0), (0.12, 0.88)]],
        '2' => vec![low, top, right(0.62, 0.91), left(0.76, 0.91), [(0.0, 0.09), (0.3, 0.09), (1.0, 0.62), (0.70, 0.62)]], '3' => vec![low, mid, top, right(0.09, 0.47), right(0.56, 0.91), left(0.09, 0.22), left(0.78, 0.91)],
        '4' => vec![post(0.55, 0.0, 1.0), [(0.0, 0.24), (1.0, 0.24), (1.0, 0.33), (0.0, 0.33)], [(0.0, 0.33), (0.24, 0.33), (0.55, 0.86), (0.55, 1.0)]], '5' => vec![low, bar(0.53), top, left(0.62, 0.91), right(0.09, 0.53), left(0.09, 0.22)],
        '6' => vec![low, mid, top, left(0.09, 0.91), right(0.09, 0.47), right(0.78, 0.91)], '7' => vec![top, [(0.28, 0.0), (0.55, 0.0), (1.0, 0.91), (0.74, 0.91)]],
        '8' => vec![low, mid, top, left(0.09, 0.91), right(0.09, 0.47), right(0.56, 0.91)], '9' => vec![low, mid, top, right(0.09, 0.91), left(0.56, 0.91), left(0.09, 0.22)],
        'L' => vec![low, left(0.09, 1.0)], 'C' => vec![low, top, left(0.09, 0.91), right(0.09, 0.27), right(0.73, 0.91)],
        'R' => vec![mid, top, left(0.0, 0.47), left(0.56, 0.91), right(0.56, 0.91), [(0.42, 0.47), (0.74, 0.0), (1.0, 0.0), (0.68, 0.47)]], _ => vec![],
    }
}

/// `lamp.wesl` reads these from the second texture coordinate.
#[derive(Clone, Copy)] pub enum Lamp { /// Sends its light along the normal, about ten degrees wide.
    Beam, /// Red below a glide angle and white above it.
    Papi, /// Two short flashes a second apart.
    Flash, /// Headlamps and tail lamps: a wide beam that burns when drivers turn their lights on.
    Road, /// A lamp above a street, seen from all round.
    Street, /// A floodlight on its mast.
    Mast, /// One of the two yellow lamps that take turns where a taxiway meets a runway; `more` is 0 for one and 1 for the other.
    Guard }
const WHITE: Vec3 = Vec3::new(1.0, 0.86, 0.66); const RED: Vec3 = Vec3::new(1.0, 0.05, 0.02); const GREEN: Vec3 = Vec3::new(0.05, 1.0, 0.35); const YELLOW: Vec3 = Vec3::new(1.0, 0.62, 0.08);
/// `more` is the PAPI's angle in degrees, and otherwise 1 for lamps that burn by day too.
pub fn lamp(s: &mut Sheet, at: Vec3, dir: Vec3, kind: Lamp, candela: f32, color: Vec3, more: f32) {
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] { s.vertex(at, dir, Vec2::new(x, y), Vec2::new(kind as u8 as f32, candela), color.extend(more)); } s.fan(4);
}

pub fn build(a: &Airport, heights: Vec<Arc<common::world::Heights>>, photos: &[Arc<Photo>]) -> Made {
    let centre = geo::to_map(a.lat, a.lon, a.elevation_m); let seen = Seen::default(); let spots: Vec<(f64, f64)> = a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&a.stands).map(|s| (s.lat, s.lon)).collect(); let mut p = Painter { lay: Lay::new(heights), photos, centre, field: (a.lat, a.lon), sheet: Sheet::default(), seen: &seen, even: None, from: None, marks: Sheet::default(), spots: &spots, tone: None };
    if a.major() && !spots.is_empty() { let mut tones: Vec<Vec3> = spots.iter().map(|s| p.tint(s.0, s.1)).collect(); tones.sort_by(|a, b| a.element_sum().total_cmp(&b.element_sum())); p.tone = Some(tones[tones.len() / 2]) }
    for area in &a.pavement {
        let ring = |r: &Vec<(f64, f64)>| r.iter().map(|&q| Painter::grid(q)).collect::<Vec<_>>();
        for t in shape::triangles(&ring(&area[0]), &area[1..].iter().map(ring).collect::<Vec<_>>()) { p.lay(t, Coat::Apron, None) }
    }
    #[cfg(test)] let t0 = std::time::Instant::now();
    if a.major() { bed(&mut p, a); #[cfg(test)] println!("{} bed {} ms", a.icao, t0.elapsed().as_millis()); used(&mut p, a); #[cfg(test)] println!("{} used {} ms", a.icao, t0.elapsed().as_millis()) }
    let (mut lamps, mut posts, mut signs) = (Sheet::default(), Sheet::default(), Sheet::default());
    for r in &a.runways {
        let (length, w) = (r.length_m(), r.width_m / 2.0);
        if r.surface == Surface::Asphalt {
            p.rect(r, 0, 0.0, length, -w, w, Coat::Runway);
            for e in 0..2 { let paint = r.paint.ends[e].clone(); p.end(r, e, &paint) }
            if let Some([first, dash, period, last]) = r.paint.centre { let mut x = first; let half = if r.width_m > 25.0 { 0.2 } else { 0.25 }; while x + dash <= last + 1.0 { p.rect(r, 0, x, x + dash, -half, half, Coat::White); x += period } }
            if let Some([away, wide, from, to]) = r.paint.edge { for s in [-1.0, 1.0] { p.rect(r, 0, from, to.min(length), s * away - wide / 2.0, s * away + wide / 2.0, Coat::White) } }
        } else {
            // A mown strip is marked by flat white boards along its edges.
            for k in 0..=(length / 90.0) as usize { for s in [-1.0, 1.0] { let x = (k as f64 * 90.0).min(length); if let Some((at, up, along, right)) = stand(&p, r, x, s * w) { posts.block(at + up * 0.12, along * 1.1, up * 0.12, right * 0.35, Vec4::new(0.8, 0.8, 0.78, 1.0)) } } }
        }
        if r.lights != Lights::None { light(&p, r, &mut lamps, &mut posts) }
    }
    let paved = |lat: f64, lon: f64| a.pavement.iter().any(|p| common::world::inside(&p[0], lat, lon) && !p[1..].iter().any(|h| common::world::inside(h, lat, lon)));
    for l in &a.lines { p.line(l, 0.16, Coat::Yellow) }
    // Two unbroken lines for those who wait, and two broken ones on the side of the runway.
    for h in &a.holds { for (row, whole) in [(0.0, true), (0.45, true), (0.9, false), (1.35, false)] { for k in -10..10 { if !whole && k % 2 != 0 { continue }
        let at = |across: f64| { let (lat, lon) = geo::offset(h.lat, h.lon, h.heading, row); geo::offset(lat, lon, h.heading + 90.0, across) }; let (from, to) = (at(k as f64), at(k as f64 + 1.0)); if paved(from.0, from.1) && paved(to.0, to.1) { p.line(&[from, to], 0.2, Coat::Yellow) }
    } } }
    if a.runways.iter().any(|r| r.lights != Lights::None) { blue(&p, a, &paved, &mut lamps, &mut posts); if a.major() { green(&p, a, &paved, &mut lamps) } guards(&p, a, &paved, &mut lamps, &mut posts) }
    if a.major() { stands(&mut p, a, &paved) } boards(&p, a, &paved, &mut posts, &mut signs);
    #[cfg(test)] println!("{} painted {} ms", a.icao, t0.elapsed().as_millis());
    let parked = park(&p, a, &mut posts); #[cfg(test)] println!("{} parked {} ms", a.icao, t0.elapsed().as_millis());
    let socks = a.windsocks.iter().filter_map(|&(lat, lon)| Some((geo::to_map(lat, lon, p.lay.height(lat, lon)?) - centre).as_vec3())).collect();
    let (floods, pools) = masts(&p, a, &mut lamps, &mut posts); let lit = Light::new(&pools);
    #[cfg(test)] println!("{} masts {} ms", a.icao, t0.elapsed().as_millis());
    Made { centre, ground: p.sheet, marks: p.marks, lamps, posts, signs, socks, parked, floods, lit }
}
/// What years of traffic leave behind: oil under the engines, rubber where wheels stop, and dark trails along the lines that everybody follows.
fn used(p: &mut Painter, a: &Airport) {
    let all: Vec<_> = a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&a.stands).collect();
    for (k, l) in a.lines.iter().enumerate() { p.trail(l, 10.4, 0.02 + 0.96 * (k as f32 * 0.618).fract()) }
    for (k, s) in all.iter().enumerate() {
        p.from = Some(((s.lat, s.lon), s.heading, 0.02 + 0.96 * (k as f32 * 0.618).fract(), 0.0)); let at = |right: f64, ahead: f64| { let (lat, lon) = geo::offset(s.lat, s.lon, s.heading, ahead); Painter::grid(geo::offset(lat, lon, s.heading + 90.0, right)) };
        if p.lay.height(s.lat, s.lon).is_none() { continue } let c = [at(-9.5, -9.0), at(9.5, -9.0), at(9.5, 19.0), at(-9.5, 19.0)]; p.lay([c[0], c[2], c[1]], Coat::Stain, None); p.lay([c[0], c[3], c[2]], Coat::Stain, None);
    }
    p.from = None;
}
/// The part of a convex shape where the number at its corners is not below zero, straight in between.
fn cut(q: &[(DVec2, f64)]) -> Vec<DVec2> {
    let mut out = vec![]; for k in 0..q.len() { let ((a, u), (b, v)) = (q[k], q[(k + 1) % q.len()]); if u >= 0.0 { out.push(a) } if (u >= 0.0) != (v >= 0.0) { out.push(a.lerp(b, u / (u - v))) } } out
}
/// Concrete round the modelled buildings where the map has none: the photo shows their roofs there, spread out over the ground.
fn bed(p: &mut Painter, a: &Airport) {
    const CELL: f64 = 5.0; const ROUND: f64 = 20.0; let near: Vec<_> = a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&a.stands).collect(); if near.is_empty() { return }
    // The colour of the aprons all round, so that nobody sees where one ends.
    p.even = p.tone;
    for (name, s) in &a.models { let Some([x0, z0, x1, z1]) = crate::parked::plot(name) else { continue }; if (x1 - x0) * (z1 - z0) < 300.0 { continue }
        // Nobody parks near most buildings.
        let reach = 90.0 + 1.5 * ROUND + [x0, x1, z0, z1].iter().fold(0.0f64, |m, v| m.max(v.abs() as f64)) * 1.5; if !near.iter().any(|n| geo::distance_bearing((s.lat, s.lon), (n.lat, n.lon)).0 < reach) { continue }
        let at = |x: f64, z: f64| { let (lat, lon) = geo::offset(s.lat, s.lon, s.heading, -z); geo::offset(lat, lon, s.heading + 90.0, x) }; let (nx, nz) = (((x1 - x0) as f64 + 2.0 * ROUND) / CELL, ((z1 - z0) as f64 + 2.0 * ROUND) / CELL);
        for j in 0..nz.ceil() as i32 { for i in 0..nx.ceil() as i32 { let (x, z) = (x0 as f64 - ROUND + i as f64 * CELL, z0 as f64 - ROUND + j as f64 * CELL); let mid = at(x + CELL / 2.0, z + CELL / 2.0);
            if !near.iter().any(|s| geo::distance_bearing(mid, (s.lat, s.lon)).0 < 85.0) { continue }
            let c = [at(x, z), at(x + CELL, z), at(x + CELL, z + CELL), at(x, z + CELL)]; if p.lay.height(mid.0, mid.1).is_none() { continue } let g = c.map(|q| Painter::grid(q)); p.lay([g[0], g[3], g[2]], Coat::Bed, None); p.lay([g[0], g[2], g[1]], Coat::Bed, None) } }
    }
    #[cfg(test)] let t1 = std::time::Instant::now();
    // The same round every stand: there the map ends at the terminal, and the photo shows its roof and shade.
    let east = geo::distance_bearing((a.lat, a.lon), (a.lat, a.lon + 0.001)).0 * 1000.0; let cell = |lat: f64, lon: f64| [((lon - a.lon) * east / CELL).floor() as i32, ((lat - a.lat) * 111_150.0 / CELL).floor() as i32]; let mut done: bevy::platform::collections::HashSet<[i32; 2]> = default(); let (mut full, mut bare) = (done.clone(), vec![]);
    let boxes: Vec<_> = a.pavement.iter().map(|p| p[0].iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.0), b[1].min(q.1), b[2].max(q.0), b[3].max(q.1)])).collect();
    let paved = |q: (f64, f64)| a.pavement.iter().zip(&boxes).any(|(p, b)| q.0 >= b[0] && q.0 <= b[2] && q.1 >= b[1] && q.1 <= b[3] && common::world::inside(&p[0], q.0, q.1) && !p[1..].iter().any(|h| common::world::inside(h, q.0, q.1)));
    for s in &near { /* half steps, so that none is missed where the stand is turned */ for j in -14..=26 { for i in -16..=16 { let (lat, lon) = geo::offset(s.lat, s.lon, s.heading, j as f64 * CELL / 2.0); let (lat, lon) = geo::offset(lat, lon, s.heading + 90.0, i as f64 * CELL / 2.0); let c = cell(lat, lon); if !done.insert(c) { continue }
        let at = |x: i32, y: i32| (a.lat + (c[1] + y) as f64 * CELL / 111_150.0, a.lon + (c[0] + x) as f64 * CELL / east); let q = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)]; let mid = ((q[0].0 + q[2].0) / 2.0, (q[0].1 + q[2].1) / 2.0);
        if p.lay.height(mid.0, mid.1).is_none() { continue } if paved(mid) && q.iter().all(|&q| paved(q)) { full.insert(c); continue } if p.lawn(mid.0, mid.1) { continue }
        full.insert(c); bare.push(c)
    } } }
    // Laid as whole squares its edge would be a flight of stairs. So every corner is told how much concrete lies round it, and the edge runs where that is half.
    let raw = |x: i32, y: i32| [[x - 1, y - 1], [x, y - 1], [x - 1, y], [x, y]].iter().filter(|c| full.contains(*c)).count() as f64 / 4.0; let much = |x: i32, y: i32| (2.0 * raw(x, y) + raw(x - 1, y) + raw(x + 1, y) + raw(x, y - 1) + raw(x, y + 1)) / 6.0;
    let mut laid: bevy::platform::collections::HashSet<[i32; 2]> = default();
    for c in bare.iter().flat_map(|c| (-1..=1).flat_map(move |x| (-1..=1).map(move |y| [c[0] + x, c[1] + y]))) { if !laid.insert(c) { continue }
        let q = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| (DVec2::new((c[0] + x) as f64, (c[1] + y) as f64), much(c[0] + x, c[1] + y) - 0.5)); let edge = cut(&q); if edge.len() < 3 { continue }
        let g: Vec<_> = edge.iter().map(|v| (a.lat + v.y * CELL / 111_150.0, a.lon + v.x * CELL / east)).collect(); if g.iter().any(|q| p.lay.height(q.0, q.1).is_none()) || g.iter().all(|&q| paved(q)) { continue } let g: Vec<_> = g.into_iter().map(Painter::grid).collect();
        for k in 1..g.len() - 1 { p.lay([g[0], g[k + 1], g[k]], Coat::Bed, None) }
    }
    p.even = None; #[cfg(test)] println!("{} stands' bed {} ms", a.icao, t1.elapsed().as_millis());
}
/// What is painted on a stand for airliners: the red lines that vehicles keep behind, the hatched ground where their gear waits, and its number.
fn stands(p: &mut Painter, a: &Airport, paved: &impl Fn(f64, f64) -> bool) {
    let all: Vec<_> = a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&a.stands).collect();
    for (k, s) in all.iter().enumerate() {
        let gap = all.iter().filter(|o| !std::ptr::eq(**o, *s)).map(|o| geo::distance_bearing((s.lat, s.lon), (o.lat, o.lon)).0).fold(f64::MAX, f64::min); if gap < 34.0 { continue } let half = (gap / 2.0 - 0.4).min(19.6);
        let at = |right: f64, ahead: f64| { let (lat, lon) = geo::offset(s.lat, s.lon, s.heading, ahead); geo::offset(lat, lon, s.heading + 90.0, right) }; let mut line = |p: &mut Painter, from: (f64, f64), to: (f64, f64), wide: f64, coat: Coat| { let (f, t) = (at(from.0, from.1), at(to.0, to.1)); if paved(f.0, f.1) && paved(t.0, t.1) { p.line(&[f, t], wide, coat) } };
        for side in [-1.0, 1.0] { let mut z = -19.0; while z < 18.9 { line(p, (side * half, z), (side * half, z + 3.8), 0.15, Coat::Red); z += 3.8 }
            for n in 0..7 { let z = 7.0 + 1.6 * n as f64; line(p, (side * half, z), (side * (half - 2.6), z + 1.6), 0.11, Coat::Red) } line(p, (side * (half - 2.6), 7.0), (side * (half - 2.6), 18.2), 0.12, Coat::Red); line(p, (side * (half - 2.6), 7.0), (side * half, 7.0), 0.12, Coat::Red) }
        // Read by the pilot who turns in: yellow on a black board.
        let name = format!("{}", k + 1); let (tall, wide, gap) = (2.2, 0.95, 0.35); let whole = name.len() as f64 * (wide + gap) - gap; let (x0, z0) = (2.6, -25.0); let poly = |p: &mut Painter, c: &[(f64, f64)], coat: Coat| { let g: Vec<_> = c.iter().map(|&(x, z)| at(x, z)).collect(); if !g.iter().all(|q| paved(q.0, q.1)) { return } let g: Vec<_> = g.into_iter().map(Painter::grid).collect(); for i in 1..g.len() - 1 { p.lay([g[0], g[i], g[i + 1]], coat, None) } };
        poly(p, &[(x0 - 0.5, z0 - 0.5), (x0 - 0.5, z0 + tall + 0.5), (x0 + whole + 0.5, z0 + tall + 0.5), (x0 + whole + 0.5, z0 - 0.5)], Coat::Black);
        for (n, c) in name.chars().enumerate() { let left = x0 + n as f64 * (wide + gap); for q in digit(c) { let q: Vec<_> = q.iter().map(|&(u, v)| (left + u * wide, z0 + v * tall)).collect(); poly(p, &q, Coat::Yellow) } }
    }
}
/// The red boards beside a taxiway where it meets a runway, with the runway's names on them, lit from behind.
fn boards(p: &Painter, a: &Airport, paved: &impl Fn(f64, f64) -> bool, posts: &mut Sheet, signs: &mut Sheet) {
    for h in &a.holds {
        let Some(r) = a.runways.iter().min_by(|r, q| { let far = |r: &Runway| r.along_right(h.lat, h.lon).1.abs(); far(r).total_cmp(&far(q)) }) else { continue }; let (along, _) = r.along_right(h.lat, h.lon);
        // At an end only the runway that begins there is named; elsewhere both, the one to the left first.
        let name = if along < 250.0 { r.names.0.clone() } else if along > r.length_m() - 250.0 { r.names.1.clone() } else { let left = (r.heading(0) - h.heading).rem_euclid(360.0) > 180.0; if left { format!("{}-{}", r.names.1, r.names.0) } else { format!("{}-{}", r.names.0, r.names.1) } };
        for side in [-90.0, 90.0] {
            let Some(edge) = (8..60).map(|k| k as f64 * 0.5).find(|&d| { let q = geo::offset(h.lat, h.lon, h.heading + side, d); !paved(q.0, q.1) }) else { continue };
            let q = geo::offset(h.lat, h.lon, h.heading + side, edge + 3.2); let Some(foot) = spot(p, q.0, q.1) else { continue }; let turn = geo::attitude(q.0, q.1, h.heading, 0.0, 0.0).as_quat(); let (right, up, back) = (turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z);
            let (tall, wide, gap) = (0.62f32, 0.40f32, 0.13f32); let whole = name.len() as f32 * (wide + gap) - gap; let mid = foot + up * 0.95; let half = whole / 2.0 + 0.28;
            posts.block(mid, right * (half + 0.05), up * 0.50, back * 0.12, Vec4::new(0.05, 0.05, 0.05, 1.0)); for x in [-0.7, 0.7] { posts.block(foot + right * half * x + up * 0.22, right * 0.05, up * 0.24, back * 0.05, Vec4::new(0.35, 0.35, 0.34, 1.0)) }
            let mut board = |x: [f32; 4], y: [f32; 4], out: f32, c: Vec3| { let q: Vec<Vec3> = (0..4).map(|k| mid + right * x[k] + up * y[k] + back * out).collect(); signs.face(&q, c.extend(1.0)) };
            board([-half, half, half, -half], [-0.45, -0.45, 0.45, 0.45], 0.125, Vec3::new(0.62, 0.012, 0.010));
            for (n, c) in name.chars().enumerate() { let left = -whole / 2.0 + n as f32 * (wide + gap); if c == '-' { board([left + 0.06, left + 0.34, left + 0.34, left + 0.06], [-0.05, -0.05, 0.05, 0.05], 0.13, Vec3::splat(0.95)); continue }
                for g in digit(c) { board(g.map(|q| left + q.0 as f32 * wide), g.map(|q| (q.1 as f32 - 0.5) * tall), 0.13, Vec3::splat(0.95)) } }
        }
    }
}
/// A place on the ground as the sheets count it.
fn spot(p: &Painter, lat: f64, lon: f64) -> Option<Vec3> { Some((geo::to_map(lat, lon, p.lay.height(lat, lon)?) - p.centre).as_vec3()) }
/// Blue lamps on both edges of the taxiways, seen from all round.
fn blue(p: &Painter, a: &Airport, paved: &impl Fn(f64, f64) -> bool, lamps: &mut Sheet, posts: &mut Sheet) {
    let mut have: Vec<Vec3> = vec![];
    for l in &a.lines { let mut gone = 0.0; for w in l.windows(2) {
        let (far, way) = geo::distance_bearing(w[0], w[1]); gone += far; if gone < 24.0 { continue } gone = 0.0;
        for side in [-90.0, 90.0] {
            let Some(edge) = (6..40).map(|k| k as f64 * 0.5).find(|&d| { let q = geo::offset(w[0].0, w[0].1, way + side, d); !paved(q.0, q.1) }) else { continue }; let q = geo::offset(w[0].0, w[0].1, way + side, edge + 0.4);
            if a.runways.iter().any(|r| { let (x, y) = r.along_right(q.0, q.1); x > -10.0 && x < r.length_m() + 10.0 && y.abs() < r.width_m / 2.0 + 8.0 }) { continue }
            let Some(at) = spot(p, q.0, q.1) else { continue }; if have.iter().any(|h| h.distance(at) < 14.0) { continue } have.push(at);
            posts.block(at + Vec3::Y * 0.13, Vec3::X * 0.06, Vec3::Y * 0.13, Vec3::NEG_Z * -0.06, Vec4::new(0.03, 0.10, 0.45, 1.0)); lamp(lamps, at + Vec3::Y * 0.32, Vec3::Y, Lamp::Beam, 2600.0, Vec3::new(0.04, 0.16, 1.0), 0.0);
        }
    } }
}
/// Green lamps let into the yellow lines, a string of them that leads from the runway to the stand.
fn green(p: &Painter, a: &Airport, paved: &impl Fn(f64, f64) -> bool, lamps: &mut Sheet) {
    let mut have = bevy::platform::collections::HashSet::new(); let cell = |v: Vec3| ((v.x / 7.0).floor() as i32, (v.z / 7.0).floor() as i32);
    for l in &a.lines { let mut next = 6.0; let mut gone = 0.0; for w in l.windows(2) {
        let (far, way) = geo::distance_bearing(w[0], w[1]); while next < gone + far {
            let q = geo::offset(w[0].0, w[0].1, way, next - gone); next += 15.0; if !paved(q.0, q.1) { continue } let Some(at) = spot(p, q.0, q.1) else { continue };
            let c = cell(at); if (-1..=1).any(|x| (-1..=1).any(|z| have.contains(&(c.0 + x, c.1 + z)))) { continue } have.insert(c); lamp(lamps, at + Vec3::Y * 0.06, Vec3::Y, Lamp::Beam, 4_200.0, Vec3::new(0.03, 1.0, 0.30), 0.0);
        } gone += far;
    } }
}
/// Two yellow lamps on a post on each side of every holding point, taking turns by day and night.
fn guards(p: &Painter, a: &Airport, paved: &impl Fn(f64, f64) -> bool, lamps: &mut Sheet, posts: &mut Sheet) {
    for h in &a.holds { for side in [-90.0, 90.0] {
        let Some(edge) = (8..60).map(|k| k as f64 * 0.5).find(|&d| { let q = geo::offset(h.lat, h.lon, h.heading + side, d); !paved(q.0, q.1) }) else { continue };
        let q = geo::offset(h.lat, h.lon, h.heading + side, edge + 1.3); let Some(foot) = spot(p, q.0, q.1) else { continue }; let turn = geo::attitude(q.0, q.1, h.heading, 0.0, 0.0).as_quat(); let (right, up, back) = (turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z); let black = Vec4::new(0.02, 0.02, 0.02, 1.0);
        posts.block(foot + up * 0.16, right * 0.05, up * 0.16, back * 0.05, Vec4::new(0.75, 0.50, 0.04, 1.0)); posts.block(foot + up * 0.50, right * 0.36, up * 0.19, back * 0.07, black);
        for (k, x) in [-0.18f32, 0.18].into_iter().enumerate() { posts.block(foot + right * x + up * 0.70 + back * 0.10, right * 0.14, up * 0.015, back * 0.14, black); lamp(lamps, foot + right * x + up * 0.50 + back * 0.10, (back + up * 0.06).normalize(), Lamp::Guard, 1_500.0, Vec3::new(1.0, 0.56, 0.04), k as f32) }
    } }
}
/// Which aircraft of `parked.rs` fit a small and a large place; common ones come up more often.
const SMALL: [usize; 7] = [0, 1, 2, 3, 4, 4, 1]; const LARGE: [usize; 7] = [5, 7, 0, 4, 8, 6, 3];
/// Where the airliners begin in the fleet, and how often each airline comes.
const AIRLINERS: usize = 9; const LINES: [usize; 7] = [0, 1, 2, 3, 1, 2, 3];
/// Fills about three places in four, always in the same way, with chocks at the wheels and cones at the wing tips of some.
/// Light masts in front of the large stands, one between every two.
fn masts(p: &Painter, a: &Airport, lamps: &mut Sheet, posts: &mut Sheet) -> (Vec<(Vec3, Quat)>, Vec<(Vec2, Vec2)>) {
    if !a.major() { return default() } let mut out: Vec<(Vec3, Quat)> = vec![]; let mut pools = vec![]; let flat = |lat: f64, lon: f64| Vec2::new(((lon - a.lon) * 111_320.0 * a.lat.to_radians().cos()) as f32, ((a.lat - lat) * 111_150.0) as f32);
    for s in a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&a.stands) {
        let at = |right: f64, ahead: f64| { let (lat, lon) = geo::offset(s.lat, s.lon, s.heading, ahead); let (lat, lon) = geo::offset(lat, lon, s.heading + 90.0, right); (lat, lon) };
        // The corner ahead of the left wing, or of the right one if that is where another aircraft's place or taxi line is.
        let Some((lat, lon)) = [(-19.5, 21.0), (19.5, 21.0), (-19.5, 25.0), (19.5, 25.0)].into_iter().map(|(x, z)| at(x, z)).find(|&(lat, lon)| { let far = |s: &common::world::Stand, m: f64| geo::distance_bearing((lat, lon), (s.lat, s.lon)).0 > m;
            a.spots.iter().all(|(o, room)| far(o, if *room > 15.0 { 20.0 } else { 10.0 })) && a.stands.iter().all(|o| far(o, 20.0)) && a.lines.iter().all(|l| l.iter().all(|&q| geo::distance_bearing((lat, lon), q).0 > 9.0)) }) else { continue };
        let (Some(foot), Some(target)) = (spot(p, lat, lon), spot(p, s.lat, s.lon)) else { continue }; if out.iter().any(|(o, _)| o.distance(foot) < 45.0) { continue }
        let up = geo::up_at(p.centre).as_vec3(); let top = foot + up * crate::parked::MAST; let east = up.any_orthonormal_vector(); let north = up.cross(east); let grey = Vec4::new(0.32, 0.33, 0.34, 1.0);
        let high = crate::parked::MAST; posts.block(foot + up * 0.35, east * 0.55, up * 0.45, north * 0.55, Vec4::new(0.46, 0.45, 0.42, 1.0)); posts.block(foot + up * 0.86, east * 0.32, up * 0.06, north * 0.32, grey * 0.8); posts.block(foot + up * 1.9, east * 0.10, up * 0.42, north * 0.21, Vec4::new(0.55, 0.56, 0.56, 1.0));
        // The pole gets thinner in three steps, with the rungs of a ladder up its back.
        for (from, to, r) in [(0.9, high * 0.36, 0.17f32), (high * 0.36, high * 0.70, 0.13), (high * 0.70, high + 0.3, 0.09)] { posts.block(foot + up * (from + to) / 2.0, east * r, up * (to - from) / 2.0, north * r, grey) } let aim = (target - top).normalize(); let side = aim.cross(up).normalize();
        let level = side.cross(up).normalize(); let rung = Vec4::new(0.22, 0.23, 0.23, 1.0); for k in 0..((high - 3.0) / 0.9) as usize { posts.block(foot + up * (2.8 + 0.9 * k as f32) + level * 0.26, side * 0.20, up * 0.015, level * 0.015, rung) } for x in [-0.20, 0.20] { posts.block(foot + up * (high + 2.4) / 2.0 + level * 0.26 + side * x, side * 0.018, up * (high - 2.4) / 2.0, level * 0.018, rung) }
        // Two beams with three lamps each towards the stand, and one behind for the road.
        let tilt = aim.cross(side); for (y, k) in [(0.0f32, 1.0f32), (0.62, 1.0)] { posts.block(top + up * y, side * 1.35, up * 0.05, level * 0.05, grey); for x in [-1.1, 0.0, 1.1] { let at = top + up * y + side * x + aim * 0.24; posts.block(at, side * 0.30, tilt * 0.20, aim * 0.10, rung); posts.block(at + aim * 0.105, side * 0.26, tilt * 0.16, aim * 0.008, Vec4::new(0.72, 0.74, 0.76, 1.0)); lamp(lamps, at + aim * 0.16, aim, Lamp::Mast, 4_500.0 * k, WHITE, 0.0) } }
        let behind = (Vec3::new(-aim.x, aim.y, -aim.z)).normalize(); posts.block(top + up * 0.3 + behind * 0.22, side * 0.24, behind.cross(side) * 0.16, behind * 0.09, rung); lamp(lamps, top + up * 0.3 + behind * 0.36, behind, Lamp::Mast, 3_000.0, WHITE, 0.0);
        out.push((top + aim * 0.5, Transform::default().looking_to(aim, up).rotation)); pools.push((flat(lat, lon), flat(s.lat, s.lon)));
    }
    (out, pools)
}
/// Whether something stands on this one of the airport's spots for good. The others are for those who come and go.
fn throw(a: &Airport, k: usize) -> u64 { let s = &a.spots[k].0; ((s.lat * 1e6) as i64 as u64 ^ ((s.lon * 1e6) as i64 as u64).rotate_left(17)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40 }
pub fn resting(a: &Airport, k: usize) -> bool { let dice = throw(a, k); !(a.spots.len() > 6 && dice % 4 == 0 || a.spots[k].1 > 15.0 && dice % 4 < 2) }
/// The long airliner that rests on this one of the spots, if it is one of those; `room` as in [`crate::taxi::rooms`]. The A380 never rests: it comes and goes.
pub fn long(a: &Airport, k: usize, room: u8) -> Option<&'static common::liner::Liner> { let dice = throw(a, k); (room > 0 && resting(a, k) && dice / 7 % 3 != 0).then(|| &common::liner::WIDE[(k + (dice / 21 % 7) as usize) % common::liner::WIDE.len()]) }
fn park(p: &Painter, a: &Airport, posts: &mut Sheet) -> Vec<(String, Vec3, Quat)> {
    let mut out = vec![];
    for (name, s) in &a.models { let Some(at) = spot(p, s.lat, s.lon) else { continue }; out.push((format!("buildings/{name}"), at, geo::attitude(s.lat, s.lon, s.heading, 0.0, 0.0).as_quat())) }
    let rooms = crate::taxi::rooms(a);
    for (k, (s, room)) in a.spots.iter().enumerate() {
        let dice = throw(a, k);
        // Gear waits on the hatched ground of the larger stands, whether an aircraft is there or not; every other one has some.
        if *room > 15.0 && dice / 64 % 3 != 0 {
            let at = |right: f64, ahead: f64| { let (lat, lon) = geo::offset(s.lat, s.lon, s.heading, ahead); geo::offset(lat, lon, s.heading + 90.0, right) }; let gap = a.spots.iter().filter(|o| o.1 > 15.0).map(|o| &o.0).chain(&a.stands).map(|o| geo::distance_bearing((s.lat, s.lon), (o.lat, o.lon)).0).filter(|d| *d > 1.0).fold(f64::MAX, f64::min); let half = (gap / 2.0 - 0.4).min(19.6);
            if half > 16.9 { const WAIT: [(&str, f64); 6] = [("cargodolly2uld", 0.0), ("cart1-gen", 0.0), ("gpu-gen", 0.0), ("cart1-gen", 0.0), ("beltloader-gen", 0.0), ("tractor2-gen", 0.0)]; let side = if dice / 256 % 2 == 0 { 1.0 } else { -1.0 };
                for n in 0..2 + (dice / 512 % 2) as usize { let (name, turn) = WAIT[(dice as usize / 1024 + n * 2 + k) % WAIT.len()]; let q = at(side * (half - 1.5), 9.0 + 4.3 * n as f64); if let Some(p) = spot(p, q.0, q.1) { out.push((format!("ramp/{name}"), p, geo::attitude(q.0, q.1, s.heading + turn, 0.0, 0.0).as_quat())) } } }
        }
        if !resting(a, k) { continue }
        let kind = if *room > 15.0 { AIRLINERS + LINES[(k + (dice / 4 % 5) as usize) % LINES.len()] } else if *room > 10.0 { LARGE[(k + (dice / 4 % 3) as usize) % 7] } else { SMALL[(k + (dice / 4 % 3) as usize) % 7] }; let liner = kind >= AIRLINERS;
        let at = |right: f64, ahead: f64| { let (lat, lon) = geo::offset(s.lat, s.lon, s.heading, ahead); let (lat, lon) = geo::offset(lat, lon, s.heading + 90.0, right); spot(p, lat, lon) };
        let (Some(mid), Some(nose), Some(tail), Some(left), Some(right)) = (at(0.0, 0.0), at(0.0, 2.5), at(0.0, -2.5), at(-2.5, 0.0), at(2.5, 0.0)) else { continue };
        let (back, side) = ((tail - nose).normalize(), (right - left).normalize()); let up = back.cross(side).normalize(); let turn = Quat::from_mat3(&Mat3::from_cols(up.cross(back), up, back)).normalize(); let mid = mid.lerp((nose + tail + left + right) / 4.0, 0.5);
        let long = long(a, k, rooms[k]); let behind = long.map_or(0.0, |l| l.frame.back() as f32); let rest = if long.is_some() { at(0.0, -behind as f64).unwrap_or(mid) } else { mid };
        out.push((format!("parked/{}", long.map_or(crate::parked::FLEET[kind], |l| l.file)), rest, turn)); let put = |x: f32, z: f32| mid + turn * if long.is_some() { Vec3::new(x * 1.3 + 1.2 * x.signum(), 0.0, if z > 0.0 { z + behind + 9.0 } else { z }) } else { Vec3::new(x, 0.0, z) };
        // Around an airliner on the ground: name of the vehicle, metres to the right and behind, and how it is turned.
        if liner { let turned = [("beltloader-gen", 6.3, -11.6, 0.0), ("cart1-gen", 12.4, -15.6, 90.0), ("cart1-gen", 12.4, -11.8, 90.0), ("tractor2-gen", 12.4, -19.2, 90.0), ("larfueltruck-white", 12.6, 10.4, 90.0), ("catruckmed-servairstowed", 3.0, 14.4, 180.0), ("gpu-gen", 3.0, -20.4, 90.0), ("airstairs-gen", -6.4, -13.6, 0.0), ("lirq_cobus3000", -13.0, -14.0, 90.0), ("supertug", -6.2, -23.0, 90.0), ("cargodolly2uld", 7.2, 7.4, 0.0), ("boxvan-white", -8.6, 9.0, 90.0)];
            let sets: [&[usize]; 5] = [&[0, 1, 2, 3, 6], &[4, 6, 10], &[0, 1, 5, 6, 9], &[7, 8, 0, 2, 11], &[6, 4, 1, 3]];
            for &n in sets[(dice / 16 % 5) as usize] { let (name, x, z, way) = turned[n]; if long.is_some() && n == 7 { continue } out.push((format!("ramp/{name}"), put(x, z), turn * Quat::from_rotation_y((way as f32).to_radians()))) } }
        if dice / 16 % 2 == 0 && !liner { for x in [-1.0, 1.0] { let q = put(x * if kind > 6 { 1.9 } else { 1.25 }, if kind > 6 { 0.6 } else { 0.15 }); for z in [-0.24, 0.24] { posts.block(q + turn * Vec3::new(0.0, 0.05, z), turn * Vec3::X * 0.16, turn * Vec3::Y * 0.05, turn * Vec3::Z * 0.05, Vec4::new(0.62, 0.42, 0.02, 1.0)) } } }
        if dice / 32 % 3 == 0 { let half = if let Some(l) = long { (l.frame.half as f32 - 0.6) / 1.3 } else if liner { 18.4 } else if kind > 6 { 10.4 } else if kind > 4 { 9.0 } else { 6.1 }; for x in [-half, half] { let q = put(x, 0.4); posts.block(q + up * 0.015, turn * Vec3::X * 0.17, up * 0.015, turn * Vec3::Z * 0.17, Vec4::new(0.03, 0.03, 0.03, 1.0)); for (n, w) in [0.12f32, 0.095, 0.07, 0.045].into_iter().enumerate() { posts.block(q + up * (0.09 + 0.12 * n as f32), turn * Vec3::X * w, up * 0.06, turn * Vec3::Z * w, if n == 2 { Vec4::new(0.8, 0.8, 0.78, 1.0) } else { Vec4::new(0.85, 0.14, 0.01, 1.0) }) } } }
    }
    out
}
/// A spot beside or on a runway: where it is, up, along the runway and to its right.
fn stand(p: &Painter, r: &Runway, along: f64, right: f64) -> Option<(Vec3, Vec3, Vec3, Vec3)> {
    let map = |x: f64, y: f64| { let (lat, lon) = r.at(x, y); Some(geo::to_map(lat, lon, p.lay.height(lat, lon)?)) };
    let at = map(along, right)?; let up = geo::up_at(at).as_vec3(); let ahead = { let ((a, b), (c, d)) = (r.at(along, right), r.at(along + 1.0, right)); (geo::to_map(c, d, 0.0) - geo::to_map(a, b, 0.0)).as_vec3().normalize() };
    Some(((at - p.centre).as_vec3(), up, ahead, ahead.cross(up)))
}
fn light(p: &Painter, r: &Runway, lamps: &mut Sheet, posts: &mut Sheet) {
    // Lamps let into the surface, for landings in fog: the centre line every 15 m, red towards the end, and 900 m of short bars where wheels touch down.
    if r.width_m >= 44.0 { let length = r.length_m();
        for k in 1..(length / 15.0) as usize { let x = k as f64 * 15.0; let Some((at, up, ahead, _)) = stand(p, r, x, 0.35) else { continue }; for e in 0..2 { let (left, dir) = if e == 0 { (length - x, -ahead) } else { (x, ahead) };
            lamp(lamps, at + up * 0.03, (dir + up * 0.06).normalize(), Lamp::Beam, 3500.0, if left < 300.0 || left < 900.0 && k % 2 == 0 { RED } else { WHITE }, 0.0) } }
        for e in 0..2 { for k in 1..=30 { let x = k as f64 * 30.0; for s in [-1.0, 1.0] { for c in 0..3 { let y = s * (9.0 + 1.5 * c as f64); let Some((at, up, ahead, _)) = stand(p, r, if e == 0 { x } else { length - x }, y) else { continue }; lamp(lamps, at + up * 0.03, (if e == 0 { -ahead } else { ahead } + up * 0.08).normalize(), Lamp::Beam, 3500.0, WHITE, 0.0) } } } }
    }
    let (length, w) = (r.length_m(), r.width_m / 2.0 + 1.5); let body = Vec4::new(0.55, 0.33, 0.02, 1.0);
    // Along the edges, every 60 m, each lamp shining both ways: red before a displaced threshold, yellow near the far end.
    let n = (length / 60.0).round() as usize;
    for k in 1..n { for s in [-1.0, 1.0] { let x = length * k as f64 / n as f64; let Some((at, up, ahead, right)) = stand(p, r, x, s * w) else { continue };
        posts.block(at + up * 0.13, right * 0.07, up * 0.13, ahead * 0.07, body);
        for e in 0..2 { let (gone, dir) = if e == 0 { (x, -ahead) } else { (length - x, ahead) }; let color = if gone < r.displaced_m[e] { RED } else if r.lights == Lights::Full && length - gone < 600.0 { YELLOW } else { WHITE }; lamp(lamps, at + up * 0.34, (dir + up * 0.06).normalize(), Lamp::Beam, 8000.0, color, 0.0) }
    } }
    for e in 0..2 {
        let place = |x: f64, y: f64| { let s = if e == 0 { stand(p, r, x, y) } else { stand(p, r, length - x, -y) }?; Some(if e == 0 { s } else { (s.0, s.1, -s.2, -s.3) }) };
        let start = r.displaced_m[e]; let across = (r.width_m / 3.0).round() as usize;
        for k in 0..=across { let y = -w + 2.0 * w * k as f64 / across as f64;
            // Green for those who arrive over this end, red for those who run towards it.
            if let Some((at, up, ahead, _)) = place(start, y) { lamp(lamps, at + up * 0.2, (up * 0.06 - ahead).normalize(), Lamp::Beam, 7000.0, GREEN, 0.0) }
            if let Some((at, up, ahead, _)) = place(-1.5, y) { lamp(lamps, at + up * 0.25, (up * 0.05 + ahead).normalize(), Lamp::Beam, 4000.0, RED, 0.0) }
        }
        for s in [-1.0, 1.0] { if let Some((at, up, ahead, _)) = place(start, s * (w + 6.0)) { lamp(lamps, at + up * 0.6, (up * 0.06 - ahead).normalize(), Lamp::Flash, 12000.0, Vec3::ONE, 1.0) } }
        if let Some(angle) = r.papi[e] {
            for k in 0..4 { let Some((at, up, ahead, right)) = place(start + 300.0, -(w + 14.0 + 9.0 * k as f64)) else { continue };
                posts.block(at + up * 0.45, right * 0.55, up * 0.16, ahead * 0.65, Vec4::new(0.75, 0.24, 0.03, 1.0)); for s in [-1.0, 1.0] { posts.block(at + up * 0.15 + right * 0.4 * s, right * 0.04, up * 0.15, ahead * 0.04, Vec4::new(0.3, 0.3, 0.3, 1.0)) }
                for s in [-0.27, 0.27] { lamp(lamps, at + up * 0.45 + right * s - ahead * 0.68, -ahead, Lamp::Papi, 9000.0, WHITE, angle as f32 + [0.5, 0.17, -0.17, -0.5][k]) } }
        }
        // The lit approach: five lamps across every 30 m, 450 m out from the threshold, and one long bar at 300 m.
        // Large airports have it at every end.
        if r.lights == Lights::Full && (e == 0 || r.width_m >= 44.0) { for k in 1..=15 { let out = 30.0 * k as f64; let half = if k == 10 { 5 } else { 2 }; for c in -half..=half { if let Some((at, up, ahead, _)) = place(start - out, c as f64 * if k == 10 { 2.7 } else { 1.1 }) {
            let tall = if out > start { 0.9 } else { 0.1 }; if out > start { posts.block(at + up * tall * 0.5, Vec3::X * 0.03, up * tall * 0.5, Vec3::Z * 0.03, body) } lamp(lamps, at + up * (tall + 0.1), (up * 0.07 - ahead).normalize(), Lamp::Beam, 15000.0, WHITE, 0.0) } } } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{sim, world::{World, airports}};
    fn made(icao: &str) -> (&'static Airport, Made) {
        let w = World::open(&sim::cache(), false); let a = airports().iter().find(|a| a.icao == icao).unwrap(); let t = tiles(a);
        let (h, p): (Vec<_>, Vec<_>) = t.iter().map(|&t| (w.heights(t, 0.0), w.photo(t, 1, 0.0))).unzip();
        fn wait<T>(j: Vec<common::world::Job<T>>) -> Vec<Arc<T>> { j.iter().map(|j| loop { if let Some(r) = j.poll() { break r.unwrap() } std::thread::sleep(std::time::Duration::from_millis(5)) }).collect() }
        // The photos of an airport nobody has been to are not stored yet: grey ground will do, its shape is what counts.
        let p: Vec<_> = p.iter().zip(&t).map(|(j, &tile)| loop { match j.poll() { Some(Ok(r)) => break r, Some(Err(e)) if e.contains(::world::BROKEN) => { println!("{icao}: no photo of {tile:?}"); break Arc::new(::world::Photo { tile, size: 512, rgba: vec![128; 512 * 512 * 4] }) } Some(Err(e)) => panic!("{e}"), None => std::thread::sleep(std::time::Duration::from_millis(5)) } }).collect();
        let h = wait(h); let begun = std::time::Instant::now(); let m = build(a, h, &p);
        println!("{icao}: {} tiles, {} ground, {} lamp and {} post triangles, {:.0} ms", t.len(), m.ground.tri.len() / 3, m.lamps.tri.len() / 3, m.posts.tri.len() / 3, begun.elapsed().as_secs_f64() * 1000.0); (a, m)
    }
    /// Needs the network the first time.
    #[test] fn courchevel_is_paved_and_painted() {
        let (a, m) = made("LFLJ"); let size = |coat: u8| m.ground.tri.chunks(3).filter(|t| m.ground.color[t[0] as usize].w as u8 == coat).map(|t| { let p = [0, 1, 2].map(|k| m.ground.at[t[k] as usize]); (p[1] - p[0]).cross(p[2] - p[0]).length() / 2.0 }).sum::<f32>();
        println!("runway {:.0} m2, white {:.0} m2, apron {:.0} m2", size(1), size(Coat::White as u8), size(0)); let plan = a.runways[0].length_m() as f32 * a.runways[0].width_m as f32;
        assert!((size(1) / plan - 1.0).abs() < 0.03 && size(Coat::White as u8) > 1200.0 && size(0) > 15_000.0 && m.socks.len() == 2 && m.lamps.is_empty() && m.ground.at.iter().all(|p| p.is_finite() && p.length() < 700.0));
        let falls: Vec<_> = m.ground.tri.chunks(3).map(|t| { let p = [0, 1, 2].map(|k| m.ground.at[t[k] as usize]); (p[1] - p[0]).cross(p[2] - p[0]) }).filter(|n| n.y < 0.0).collect(); println!("{} of {} look down, the largest {:?}", falls.len(), m.ground.tri.len() / 3, falls.iter().min_by(|a, b| a.y.total_cmp(&b.y)));
        // Every face looks up, save for slivers of a few square centimetres where two pieces meet.
        assert!(m.ground.tri.chunks(3).all(|t| { let p = [0, 1, 2].map(|k| m.ground.at[t[k] as usize]); (p[1] - p[0]).cross(p[2] - p[0]).y >= -0.05 }) && falls.len() * 200 < m.ground.tri.len() / 3);
    }
    /// The pavement of every large airport stays within reason. Needs the network the first time.
    #[test] fn large_airports_are_paved() { let all: Vec<_> = airports().iter().filter(|a| a.major()).collect(); let most = std::thread::scope(|s| { let all: Vec<_> = (0..4).map(|k| { let all = &all; s.spawn(move || all.iter().skip(k).step_by(4).map(|a| (made(&a.icao).1.ground.tri.len() / 3, a.icao.clone())).max().unwrap_or_default()) }).collect(); all.into_iter().map(|t| t.join().unwrap()).max().unwrap() }); println!("largest: {most:?}"); /* Frankfurt has 2.66 million and ran at 73 frames a second at its stands, never under 50 (29 December 2026). */ assert!(most.0 < 2_800_000, "{most:?}") }
    fn field_holds() -> usize { airports().iter().map(|a| a.holds.len()).sum() }
    #[test] fn nice_is_paved_behind_its_stands() {
        let (a, m) = made("LFMN"); let c = geo::to_map(a.lat, a.lon, a.elevation_m); let g = &m.ground; let stand = (43.6605262, 7.2069234, 290.6861);
        for d in [0.0, 10.0, 20.0, 30.0, 45.0, 60.0, 80.0, 100.0, 140.0] { let q = geo::offset(stand.0, stand.1, stand.2, -d); let at = (geo::to_map(q.0, q.1, a.elevation_m) - c).as_vec3(); let p = at.xz();
            let hits: Vec<String> = g.tri.chunks(3).filter_map(|t| { let v = [0, 1, 2].map(|k| g.at[t[k] as usize]); let s = |a: Vec3, b: Vec3| (b.xz() - a.xz()).perp_dot(p - a.xz()); let (x, y, z) = (s(v[0], v[1]), s(v[1], v[2]), s(v[2], v[0])); ((x >= 0.0) == (y >= 0.0) && (y >= 0.0) == (z >= 0.0)).then(|| format!("{:.2} up {:+.0} kind {:.1}", v[0].y, (v[1] - v[0]).cross(v[2] - v[0]).normalize().y, g.color[t[0] as usize].w)) }).collect();
            println!("{d} m behind, ground {:.2}: {hits:?}", at.y); }
    }
    #[test] fn lyon_has_room_for_airliners() {
        let (a, m) = made("LFLL"); let count = |w: &str| m.parked.iter().filter(|p| p.0.contains(w)).count(); println!("{} buildings, {} airliners, {} small", count("buildings/"), count("a320"), m.parked.len() - count("buildings/") - count("a320") - count("ramp/"));
        assert!(a.major() && count("buildings/") == 13 && count("a320") + count("/b78") + count("/a35") > 12 && count("/b78") + count("/a35") > 0 && m.socks.len() == 4);
        for t in 0..a.runways.len() { let r = &a.runways[t]; for e in 0..2 { assert!(r.paint.ends[e].letter.is_some() && r.paint.ends[e].zones.len() == 5) } }
        // Nothing of the paved ground was left out for want of heights.
        for area in &a.pavement { for &(lat, lon) in &area[0] { assert!(a.near(lat, lon)); } }
    }
    #[test] fn annecy_is_lit() { let (_, m) = made("LFLP"); println!("{} parked, {} holding points", m.parked.len(), field_holds()); assert!(m.lamps.tri.len() > 600 && m.ground.tri.len() > 10_000 && m.parked.len() > 10 && m.parked.iter().all(|p| (p.2 * Vec3::Y).y > 0.97)); }
}
