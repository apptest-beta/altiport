//! Trees, modelled here: a trunk with boughs for a spruce or larch, clusters of leaves for a beech or birch. For trees further away
//! the same models are photographed by a small software camera from five heights onto one sheet of pictures.
use crate::shape::Sheet;
use bevy::prelude::*;

/// The kinds of tree, each a row in the sheet of pictures.
pub const KINDS: usize = 10;
pub const SPRUCE: [usize; 3] = [0, 1, 2]; pub const LARCH: [usize; 2] = [3, 4]; pub const BROAD: [usize; 3] = [5, 6, 7]; pub const BIRCH: usize = 8; pub const SHRUB: usize = 9;
/// Heights of the camera above the horizon, degrees.
pub const VIEWS: [f32; 5] = [0.0, 20.0, 42.0, 65.0, 90.0];
/// Pixels along one side of a picture in the sheet, and of the painted boughs.
pub const SHOT: usize = 192; pub const LEAVES: usize = 1024;
/// A picture shows a square this much larger than the tree is tall, with the tree's middle at its centre.
pub const FRAME: f32 = 1.06;

/// A small random generator; trees must come out the same every time.
pub struct Luck(u32);
impl Luck {
    pub fn new(seed: u32) -> Self { Self(seed.wrapping_mul(0x9E37_79B9) | 1) }
    pub fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; (self.0 >> 8) as f32 / (1 << 24) as f32 }
    pub fn within(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}
/// Colour (sRGB) with coverage, and a normal with shade, side by side.
#[derive(Clone)] pub struct Painting { pub wide: usize, pub high: usize, pub color: Vec<[u8; 4]>, pub normal: Vec<[u8; 4]> }

/// Four squares of 512: a spruce bough, a cluster of beech leaves, a larch bough, and bark with a few birch leaves beside it.
pub fn boughs() -> Painting {
    let mut p = Canvas::new(LEAVES); let mut l = Luck::new(5); const Q: f32 = 512.0;
    // Bark first: a full square, so that trunks can use its middle.
    for y in 512..1024 { for x in 512..768 { let ridge = ((x as f32 * 0.21 + (y as f32 * 0.045).sin() * 2.2).sin() * 0.5 + 0.5) * l.within(0.6, 1.0); let c = Vec3::new(0.115, 0.092, 0.072) * (0.5 + 0.9 * ridge); p.dot(x, y, c, Vec3::new((x as f32 * 0.21).cos() * 0.4, 0.0, 1.0), 1.0) } }
    conifer(&mut p, Vec2::ZERO, Q, &mut l, false); conifer(&mut p, Vec2::new(0.0, Q), Q, &mut l, true);
    leaves(&mut p, Vec2::new(Q, 0.0), Q, &mut l, 330, 17.0, Vec3::new(0.085, 0.150, 0.030)); leaves(&mut p, Vec2::new(Q * 1.5, Q), Q / 2.0, &mut l, 150, 9.0, Vec3::new(0.115, 0.165, 0.045));
    p.finish()
}
/// A bough seen from above: its foot at the lower edge, its tip at the upper one, twigs to both sides.
fn conifer(p: &mut Canvas, o: Vec2, q: f32, l: &mut Luck, larch: bool) {
    let at = |x: f32, y: f32| o + Vec2::new(x * q, (1.0 - y) * q); let green = if larch { Vec3::new(0.105, 0.150, 0.040) } else { Vec3::new(0.036, 0.066, 0.028) };
    p.line(at(0.5, 0.0), at(0.5, 0.95), 5.0, 1.5, Vec3::new(0.10, 0.07, 0.045), 0.5);
    let twigs = if larch { 30 } else { 46 };
    for k in 0..twigs { let t = (k as f32 + 0.5) / twigs as f32; let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        // Widest a third of the way out, narrow at the tip.
        let long = 0.46 * (1.0 - t).powf(0.75) * (0.35 + 1.4 * t).min(1.0) * l.within(0.8, 1.05) + 0.02; let lean = 0.75 + 0.5 * t + l.within(-0.12, 0.12); let dir = Vec2::new(side * lean.cos(), lean.sin());
        let foot = Vec2::new(0.5, t * 0.93); let end = foot + dir * long; p.line(at(foot.x, foot.y), at(end.x, end.y), 2.2, 1.0, Vec3::new(0.09, 0.062, 0.04), 0.55);
        let steps = (long * q / if larch { 7.0 } else { 2.0 }) as usize;
        for s in 0..steps { let u = (s as f32 + l.next()) / steps as f32; let from = foot + dir * long * u; let fresh = (u * 1.3 - 0.3).max(0.0);
            for n in 0..if larch { 9 } else { 3 } { let turn = if larch { l.within(0.0, 6.28) } else { let a = dir.to_angle(); a + if n == 2 { l.within(-0.3, 0.3) } else if n == 0 { l.within(0.5, 1.0) } else { l.within(-1.0, -0.5) } };
                let len = if larch { 0.017 } else { 0.024 } * l.within(0.7, 1.15); let tip = from + Vec2::from_angle(turn) * len; let c = green * l.within(0.65, 1.35) * (1.0 + 0.45 * fresh) + Vec3::new(0.012, 0.012, 0.0) * fresh; p.line(at(from.x, from.y), at(tip.x, tip.y), 2.0, 1.1, c, 0.6 + 0.4 * u) } }
    }
}
fn leaves(p: &mut Canvas, o: Vec2, q: f32, l: &mut Luck, n: usize, size: f32, green: Vec3) {
    let mid = o + Vec2::splat(q / 2.0);
    for _ in 0..16 { let a = l.within(0.0, 6.28); p.line(mid, mid + Vec2::from_angle(a) * q * l.within(0.25, 0.42), 3.0, 1.0, Vec3::new(0.08, 0.06, 0.04), 0.5) }
    for k in 0..n { let r = (k as f32 / n as f32).sqrt(); let a = l.within(0.0, 6.28); let ragged = 0.80 + 0.2 * (a * 5.0).sin(); let c = mid + Vec2::from_angle(a) * r * q * 0.45 * ragged; let turn = l.within(0.0, 6.28);
        // Leaves painted later lie on top and catch more light.
        let late = l.next(); let tint = green * (0.55 + 0.75 * late) * l.within(0.85, 1.2); p.leaf(c, Vec2::from_angle(turn), size * l.within(0.8, 1.25), tint, 0.55 + 0.45 * late, l) }
}

/// Paints with soft edges into light, coverage, normal and shade.
struct Canvas { n: usize, color: Vec<Vec4>, normal: Vec<Vec4> }
impl Canvas {
    fn new(n: usize) -> Self { Self { n, color: vec![Vec4::ZERO; n * n], normal: vec![Vec4::ZERO; n * n] } }
    fn put(&mut self, x: usize, y: usize, c: Vec3, n: Vec3, shade: f32, a: f32) {
        let i = y * self.n + x; let (d, m) = (&mut self.color[i], &mut self.normal[i]); *d = *d * (1.0 - a) + c.extend(1.0) * a; *m = *m * (1.0 - a) + n.normalize().extend(shade) * a;
    }
    fn dot(&mut self, x: usize, y: usize, c: Vec3, n: Vec3, shade: f32) { self.put(x, y, c, n, shade, 1.0) }
    /// Every pixel near a shape: `f` gives coverage and the sideways lean of the surface.
    fn sweep(&mut self, lo: Vec2, hi: Vec2, c: Vec3, shade: f32, f: impl Fn(Vec2) -> (f32, Vec2)) {
        let m = self.n as f32 - 1.0; let (a, b) = (lo.floor().clamp(Vec2::ZERO, Vec2::splat(m)), hi.ceil().clamp(Vec2::ZERO, Vec2::splat(m)));
        for y in a.y as usize..=b.y as usize { for x in a.x as usize..=b.x as usize { let (k, lean) = f(Vec2::new(x as f32 + 0.5, y as f32 + 0.5)); if k > 0.0 { self.put(x, y, c * (0.9 + 0.2 * lean.length()), lean.extend(1.0), shade, k.min(1.0)) } } }
    }
    fn line(&mut self, a: Vec2, b: Vec2, wide: f32, tip: f32, c: Vec3, shade: f32) {
        let pad = Vec2::splat(wide + 1.0); let d = b - a; let l = d.length_squared().max(1e-3); let side = d.perp().normalize_or_zero();
        self.sweep(a.min(b) - pad, a.max(b) + pad, c, shade, |p| { let t = ((p - a).dot(d) / l).clamp(0.0, 1.0); let w = wide + (tip - wide) * t; let q = p - a - d * t; (w / 2.0 + 0.5 - q.length(), side * (q.dot(side) / w.max(1.0)) * 0.9 * Vec2::new(1.0, -1.0)) });
    }
    fn leaf(&mut self, mid: Vec2, dir: Vec2, long: f32, c: Vec3, shade: f32, l: &mut Luck) {
        let tilt = Vec2::new(l.within(-0.7, 0.7), l.within(-0.7, 0.7)); let side = dir.perp();
        self.sweep(mid - long, mid + long, c, shade, |p| { let q = p - mid; let (u, v) = (q.dot(dir) / long, q.dot(side)); let w = long * 0.42 * (1.0 - u * u).max(0.0).powf(0.7); (w + 0.5 - v.abs(), tilt + side * (v / long).signum() * 0.25 * Vec2::new(1.0, -1.0)) });
    }
    fn finish(self) -> Painting {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let color = self.color.iter().map(|c| { let k = c.truncate() / c.w.max(1e-4); let s = Srgba::from(LinearRgba::rgb(k.x, k.y, k.z)); [byte(s.red), byte(s.green), byte(s.blue), byte(c.w)] }).collect();
        let normal = self.normal.iter().map(|n| { let a = n.truncate().length().max(1e-4); let k = n.truncate() / a; [byte(k.x * 0.5 + 0.5), byte(k.y * 0.5 + 0.5), byte(k.z * 0.5 + 0.5), byte(n.w / a.min(1.0).max(1e-4))] }).collect();
        let mut p = Painting { wide: self.n, high: self.n, color, normal }; p.bleed(); p
    }
}
impl Painting {
    /// Gives empty pixels the colour of their neighbours, so that edges do not turn dark when the picture is shrunk.
    pub fn bleed(&mut self) {
        let (w, h) = (self.wide, self.high);
        for _ in 0..6 { let had: Vec<bool> = self.color.iter().zip(&self.normal).map(|(c, n)| c[3] > 0 || n[3] > 0).collect();
            for y in 0..h { for x in 0..w { let i = y * w + x; if had[i] { continue }
                let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)]; if let Some(j) = near.into_iter().flatten().find(|&j| had[j]) { let (c, n) = (self.color[j], self.normal[j]); self.color[i] = [c[0], c[1], c[2], 0]; self.normal[i] = [n[0], n[1], n[2], n[3].max(1)] } } } }
    }
}

/// A tree one unit tall, its foot at zero. uv points into [`boughs`]; uv_b holds the shade inside the crown and how far a point sways.
pub fn model(kind: usize) -> Sheet {
    let mut s = Sheet::default(); let mut l = Luck::new(kind as u32 * 77 + 13);
    match kind { 0 => spruce(&mut s, &mut l, 0.17, 21, false), 1 => spruce(&mut s, &mut l, 0.215, 19, false), 2 => spruce(&mut s, &mut l, 0.135, 23, false), 3 => spruce(&mut s, &mut l, 0.19, 15, true), 4 => spruce(&mut s, &mut l, 0.235, 14, true),
        5 => broad(&mut s, &mut l, Vec3::new(0.36, 0.40, 0.36), 0.56, 150, false), 6 => broad(&mut s, &mut l, Vec3::new(0.30, 0.42, 0.30), 0.55, 140, false), 7 => broad(&mut s, &mut l, Vec3::new(0.44, 0.38, 0.42), 0.58, 165, false),
        BIRCH => broad(&mut s, &mut l, Vec3::new(0.20, 0.42, 0.20), 0.56, 110, true), _ => broad(&mut s, &mut l, Vec3::new(0.52, 0.46, 0.52), 0.48, 90, true) }
    s
}
/// `uv` of a place in one of the four squares of the painting.
fn on(square: (f32, f32), x: f32, y: f32) -> Vec2 { (Vec2::new(square.0, square.1) + Vec2::new(x, y).clamp(Vec2::splat(0.004), Vec2::splat(0.996))) * 0.5 }
fn trunk(s: &mut Sheet, to: Vec3, foot: f32, top: f32, from: Vec3) {
    const SIDES: usize = 6; let first = s.at.len() as u32;
    for (p, r, v) in [(from, foot, 1.0), (to, top, 0.0)] { for k in 0..=SIDES { let a = k as f32 / SIDES as f32 * std::f32::consts::TAU; let n = Vec3::new(a.cos(), 0.0, a.sin()); s.vertex(p + n * r, n, on((1.0, 1.0), 0.02 + 0.46 * k as f32 / SIDES as f32, v), Vec2::new(0.75, p.y * p.y), Vec4::ONE); } }
    let n = SIDES as u32 + 1; for k in 0..SIDES as u32 { let (a, b) = (first + k, first + k + 1); s.tri.extend([a, a + n, b, b, a + n, b + n]) }
}
fn spruce(s: &mut Sheet, l: &mut Luck, reach: f32, rings: usize, larch: bool) {
    trunk(s, Vec3::Y * 0.97, 0.0135, 0.002, Vec3::NEG_Y * 0.03); let square = if larch { (0.0, 1.0) } else { (0.0, 0.0) }; let bare = if larch { 0.14 } else { 0.05 };
    for k in 0..rings { let t = bare + (0.97 - bare) * ((k as f32 + 0.3) / rings as f32).powf(0.93); let n = if t > 0.9 { 4 } else { 6 }; let spin = l.within(0.0, 6.28);
        for b in 0..n { let turn = spin + (b as f32 + l.within(-0.25, 0.25)) / n as f32 * std::f32::consts::TAU; let y = t + l.within(-0.012, 0.012);
            let long = reach * ((1.0 - t) / (1.0 - bare)).powf(0.82) * l.within(0.72, 1.12) * if t < bare + 0.08 { 0.8 } else { 1.0 } + 0.018;
            // Low boughs hang and lift their tips again; the youngest at the top point upwards.
            let fall = if larch { 0.25 - 0.75 * t } else { 0.62 - 1.15 * t } + l.within(-0.10, 0.10); let wide = long * if larch { 0.36 } else { 0.42 } + 0.008; bough(s, y, turn, long, fall, wide, square, reach) } }
    // The leader.
    bough(s, 0.93, l.within(0.0, 6.28), 0.075, -1.45, 0.018, square, reach); bough(s, 0.93, l.within(0.0, 6.28) + 1.6, 0.075, -1.45, 0.018, square, reach);
}
/// Three columns by three rows: folded down along its spine, and bent.
fn bough(s: &mut Sheet, y: f32, turn: f32, long: f32, fall: f32, wide: f32, square: (f32, f32), reach: f32) {
    let out = Vec3::new(turn.cos(), 0.0, turn.sin()); let side = Vec3::new(-turn.sin(), 0.0, turn.cos()); let first = s.at.len() as u32;
    for r in 0..3 { let u = r as f32 / 2.0; let drop = -fall * long * (u * 1.25 - 0.45 * u * u); let spine = out * (long * u * fall.cos().max(0.12)) + Vec3::Y * (y + drop);
        for c in -1..=1i32 { let hang = wide * 0.30 * c.unsigned_abs() as f32 * (0.4 + 0.6 * u); let p = spine + side * (wide * c as f32) - Vec3::Y * hang;
            // Lit like the cone that the whole tree fills, a little ruffled by the bough itself.
            let n = (Vec3::new(p.x, 0.0, p.z) / reach * 0.75 + Vec3::Y * 0.62 + side * c as f32 * 0.35 + out * 0.2).normalize(); let deep = (Vec2::new(p.x, p.z).length() / (reach * (1.05 - y).max(0.12))).min(1.0);
            s.vertex(p, n, on(square, 0.5 + 0.5 * c as f32, 1.0 - u), Vec2::new(0.30 + 0.70 * deep.powf(0.8), p.y * p.y * 0.6 + deep * 0.05), Vec4::ONE); } }
    for r in 0..2 { for c in 0..2 { let a = first + r * 3 + c; s.tri.extend([a, a + 1, a + 3, a + 1, a + 4, a + 3]) } }
}
fn broad(s: &mut Sheet, l: &mut Luck, half: Vec3, mid: f32, cards: usize, fine: bool) {
    let center = Vec3::Y * mid; trunk(s, Vec3::new(l.within(-0.02, 0.02), mid + 0.1, l.within(-0.02, 0.02)), if fine { 0.012 } else { 0.021 }, 0.006, Vec3::NEG_Y * 0.03);
    for _ in 0..5 { let a = l.within(0.0, 6.28); trunk(s, center + Vec3::new(a.cos() * half.x, l.within(-0.1, 0.6) * half.y, a.sin() * half.z) * 0.7, 0.009, 0.003, Vec3::Y * (mid - half.y * l.within(0.3, 0.8))) }
    // The crown is a handful of rounded heads.
    let heads: Vec<(Vec3, f32)> = (0..9).map(|k| { let a = k as f32 * 2.4 + l.within(-0.4, 0.4); let h = l.within(-0.55, 0.62); let r = (1.0 - h * h).sqrt() * l.within(0.35, 0.62); (center + Vec3::new(a.cos() * r, h, a.sin() * r) * half, l.within(0.36, 0.52)) }).chain([(center + Vec3::Y * half.y * 0.5, 0.52)]).collect();
    for k in 0..cards { let (c, r) = heads[k % heads.len()]; let h = l.within(-0.75, 1.0); let a = l.within(0.0, 6.28); let q = (1.0 - h * h).max(0.0).sqrt(); let d = Vec3::new(a.cos() * q, h, a.sin() * q); let p = c + d * half * r * l.within(0.55, 1.0);
        let n = ((p - center) / half * 0.7 + d * 0.7 + Vec3::Y * 0.25).normalize(); let face = (d + Vec3::new(l.within(-0.6, 0.6), l.within(-0.6, 0.6), l.within(-0.6, 0.6))).normalize(); let x = face.any_orthonormal_vector(); let y = face.cross(x); let size = half.max_element() * l.within(0.27, 0.40); let spin = Vec2::from_angle(l.within(0.0, 6.28)); let (x, y) = ((x * spin.x + y * spin.y) * size, (y * spin.x - x * spin.y) * size);
        let deep = ((p - center) / half).length().min(1.0); let shade = (0.28 + 0.72 * deep * deep) * (0.78 + 0.22 * (p.y / (mid + half.y)));
        let first = s.at.len() as u32; for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] { let at = p + x * i + y * j; let uv = if fine { on((1.0, 1.0), 0.75 + 0.248 * i, 0.25 + 0.248 * j) } else { on((1.0, 0.0), 0.5 + 0.5 * i, 0.5 + 0.5 * j) }; s.vertex(at, (n + (at - p) / size * 0.25).normalize(), uv, Vec2::new(shade, at.y * at.y * 0.6 + 0.05), Vec4::ONE); }
        s.tri.extend([first, first + 1, first + 2, first, first + 2, first + 3]) }
}

/// Photographs every kind from every height. Rows are kinds, columns are heights.
pub fn portraits(boughs: &Painting) -> Painting {
    const FINE: usize = 2; const S: usize = SHOT * FINE; let (wide, high) = (SHOT * VIEWS.len(), SHOT * KINDS); let mut all = Painting { wide, high, color: vec![[0; 4]; wide * high], normal: vec![[0; 4]; wide * high] };
    let texel: Vec<(Vec3, f32)> = boughs.color.iter().map(|c| (crate::shape::linear([c[0], c[1], c[2]]), c[3] as f32 / 255.0)).collect();
    for kind in 0..KINDS { let m = model(kind);
        for (v, up) in VIEWS.iter().enumerate() {
            // The camera looks along -toward; its picture's axes are right and above.
            let e = up.to_radians(); let toward = Vec3::new(0.0, e.sin(), e.cos()); let right = Vec3::X; let above = toward.cross(right);
            let mut depth = vec![f32::MIN; S * S]; let mut paint = vec![(Vec3::ZERO, Vec3::ZERO, 0.0f32); S * S];
            for t in m.tri.chunks_exact(3) { let i = [0, 1, 2].map(|k| t[k] as usize);
                let p = i.map(|i| { let q = (m.at[i] - Vec3::Y * 0.5) / FRAME; Vec3::new((q.dot(right) + 0.5) * S as f32, (0.5 - q.dot(above)) * S as f32, q.dot(toward)) });
                let edge = |a: Vec3, b: Vec3, x: f32, y: f32| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x); let whole = edge(p[0], p[1], p[2].x, p[2].y); if whole.abs() < 1e-6 { continue }
                let (lo, hi) = (p[0].min(p[1]).min(p[2]).max(Vec3::ZERO), p[0].max(p[1]).max(p[2]).min(Vec3::splat(S as f32 - 1.0)));
                for y in lo.y as usize..=hi.y.max(0.0) as usize { for x in lo.x as usize..=hi.x.max(0.0) as usize { let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w = [edge(p[1], p[2], fx, fy) / whole, edge(p[2], p[0], fx, fy) / whole, edge(p[0], p[1], fx, fy) / whole]; if w.iter().any(|&w| w < 0.0) { continue }
                    let z = p[0].z * w[0] + p[1].z * w[1] + p[2].z * w[2]; let k = y * S + x; if z <= depth[k] { continue }
                    let uv = m.uv[i[0]] * w[0] + m.uv[i[1]] * w[1] + m.uv[i[2]] * w[2]; let (tx, ty) = ((uv.x * LEAVES as f32) as usize % LEAVES, (uv.y * LEAVES as f32) as usize % LEAVES); let tex = ty * LEAVES + tx; let (c, a) = texel[tex]; if a < 0.5 { continue }
                    let n = m.normal[i[0]] * w[0] + m.normal[i[1]] * w[1] + m.normal[i[2]] * w[2]; let shade = (m.uv_b[i[0]].x * w[0] + m.uv_b[i[1]].x * w[1] + m.uv_b[i[2]].x * w[2]) * (0.5 + 0.5 * boughs.normal[tex][3] as f32 / 255.0);
                    depth[k] = z; paint[k] = (c, Vec3::new(n.dot(right), n.dot(above), n.dot(toward)), shade) } }
            }
            for y in 0..SHOT { for x in 0..SHOT { let (mut c, mut n, mut shade, mut hit) = (Vec3::ZERO, Vec3::ZERO, 0.0, 0.0);
                for b in 0..FINE { for a in 0..FINE { let k = (y * FINE + b) * S + x * FINE + a; if depth[k] > f32::MIN { c += paint[k].0; n += paint[k].1; shade += paint[k].2; hit += 1.0 } } }
                if hit == 0.0 { continue } let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8; let c = c / hit; let q = Srgba::from(LinearRgba::rgb(c.x, c.y, c.z)); let n = n.normalize_or(Vec3::Z); let k = (kind * SHOT + y) * wide + v * SHOT + x;
                all.color[k] = [byte(q.red), byte(q.green), byte(q.blue), byte(hit / (FINE * FINE) as f32)]; all.normal[k] = [byte(n.x * 0.5 + 0.5), byte(n.y * 0.5 + 0.5), byte(n.z * 0.5 + 0.5), byte(shade / hit)] } }
        }
    }
    all.bleed(); all
}
/// All the smaller versions of a picture made of squares `cell` pixels wide. Fine needles would vanish when averaged, so every version keeps the share of
/// pixels that count as covered.
pub fn shrink(first: &Painting, cell: usize) -> Vec<Painting> {
    let mut all = vec![first.clone()]; let mut cell = cell;
    let solid = |p: &Painting, x0: usize, y0: usize, c: usize, k: f32| (0..c * c).filter(|i| p.color[(y0 + i / c) * p.wide + x0 + i % c][3] as f32 * k >= 127.5).count() as f32 / (c * c) as f32;
    while cell > 4 { let p = all.last().unwrap(); let (w, h) = (p.wide / 2, p.high / 2); let mut q = Painting { wide: w, high: h, color: vec![[0; 4]; w * h], normal: vec![[0; 4]; w * h] };
        for y in 0..h { for x in 0..w { let four = [0, 1, p.wide, p.wide + 1].map(|d| y * 2 * p.wide + x * 2 + d); let weigh = four.map(|i| p.color[i][3] as f32 + 0.5); let sum: f32 = weigh.iter().sum();
            let mean = |v: fn(&Painting, usize) -> [u8; 4]| { let mut c = [0.0f32; 4]; for (i, w) in four.iter().zip(weigh) { for (c, v) in c.iter_mut().zip(v(p, *i)) { *c += v as f32 * w / sum } } c.map(|v| v.round() as u8) };
            let mut c = mean(|p, i| p.color[i]); c[3] = (four.iter().map(|&i| p.color[i][3] as u32).sum::<u32>() / 4) as u8; q.color[y * w + x] = c; q.normal[y * w + x] = mean(|p, i| p.normal[i]) } }
        cell /= 2; let scale = cell * first.wide / w / (first.wide / w); let ratio = first.wide / w;
        for cy in 0..h / cell { for cx in 0..w / cell { let want = solid(first, cx * scale * ratio, cy * scale * ratio, scale * ratio, 1.0); let (mut lo, mut hi) = (0.5, 6.0); for _ in 0..9 { let k = (lo + hi) / 2.0; if solid(&q, cx * cell, cy * cell, cell, k) < want { lo = k } else { hi = k } }
            for i in 0..cell * cell { let a = &mut q.color[(cy * cell + i / cell) * w + cx * cell + i % cell][3]; *a = (*a as f32 * hi).min(255.0) as u8 } } }
        all.push(q) }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    fn save(name: &str, p: &Painting, normal: bool) { let raw: Vec<u8> = if normal { &p.normal } else { &p.color }.iter().flat_map(|c| if normal { [c[3], c[3], c[3], 255] } else if c[3] > 127 { [c[0], c[1], c[2], 255] } else { [150, 170, 190, 255] }).collect();
        let dir = common::sim::root().join("shots/scenery"); let _ = std::fs::create_dir_all(&dir); image::save_buffer(dir.join(name), &raw, p.wide as u32, p.high as u32, image::ColorType::Rgba8).unwrap() }
    /// Leaves its pictures in shots/scenery for looking at.
    #[test] fn trees_have_their_portraits_taken() {
        let begun = std::time::Instant::now(); let b = boughs(); let painted = begun.elapsed(); let p = portraits(&b); let taken = begun.elapsed(); let small = shrink(&p, SHOT);
        println!("painted in {painted:.0?}, taken by {taken:.0?}, shrunk by {:.0?}; corners {:?}", begun.elapsed(), (0..KINDS).map(|k| model(k).at.len()).collect::<Vec<_>>()); save("boughs.png", &b, false); save("trees.png", &p, false); save("trees-shade.png", &p, true); save("trees-small.png", &small[3], false);
        let cover = |p: &Painting| p.color.iter().filter(|c| c[3] > 127).count() as f32 / p.color.len() as f32; println!("covered {:.3} and, shrunk, {:.3}", cover(&p), cover(&small[3])); assert!((cover(&p) - cover(&small[3])).abs() < 0.03);
        for k in 0..KINDS { let m = model(k); let (lo, hi) = m.at.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p))); println!("kind {k}: {lo:.2} to {hi:.2}"); assert!(lo.y > -0.1 && hi.y < 1.12 && hi.x < 0.75) }
    }
}
