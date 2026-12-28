//! The long desk in a tower: thirteen straight pieces around the windows, each with a large screen that leans back, and what lies on it.
//! Everything is one mesh. How opaque a corner is says what it is made of, see `room.wesl`.
use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}, prelude::*};

/// Degrees that one piece spans, and how many there are to either side of the middle one.
pub const PIECE: f32 = 16.0; pub const EACH_WAY: i32 = 6;
/// How far the screens lean back, degrees; how large they are; where the middle of one is, metres from the middle of the room and above the floor.
pub const LEAN: f32 = 40.0; pub const SCREEN: Vec2 = Vec2::new(0.80, 0.50); const FOOT: Vec2 = Vec2::new(3.02, 0.835);
/// The touch panels that lie in the desk.
pub const PANEL: Vec2 = Vec2::new(0.40, 0.25); const PANEL_AT: f32 = 2.80; const NOSE: f32 = 2.35; const HIGH: f32 = 0.765; const RISE: f32 = 0.055;
/// The desk's surface at this distance from the middle of the room.
pub fn top(r: f32) -> f32 { HIGH + (r - NOSE) * RISE }
pub const COAT: f32 = 1.0; pub const TOP: f32 = 0.8; pub const METAL: f32 = 0.6; pub const SOFT: f32 = 0.4; pub const PAPER: f32 = 0.25; pub const CARPET: f32 = 0.1; pub const GLOW: f32 = 0.0;
const DARK: Vec3 = Vec3::new(0.022, 0.024, 0.028); const PALE: Vec3 = Vec3::new(0.46, 0.46, 0.44);

#[derive(Default)] pub struct Shape { at: Vec<[f32; 3]>, normal: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, colour: Vec<[f32; 4]>, tri: Vec<u32> }
impl Shape {
    /// Corners against the clock, as one sees it from in front.
    fn face(&mut self, p: [Vec3; 4], c: Vec3, of: f32) { let n = (p[1] - p[0]).cross(p[3] - p[0]).try_normalize().or((p[2] - p[1]).cross(p[3] - p[1]).try_normalize()).unwrap_or(Vec3::Y); let i = self.at.len() as u32; for q in p { self.at.push(q.to_array()); self.normal.push(n.to_array()); self.uv.push([(q - p[0]).dot((p[1] - p[0]).normalize_or_zero()), (q - p[0]).dot((p[3] - p[0]).normalize_or_zero())]); self.colour.push([c.x, c.y, c.z, of]) } self.tri.extend([0, 1, 2, 0, 2, 3].map(|k| i + k)) }
    /// A box of this size with bevelled edges on top.
    pub fn brick(&mut self, to: Transform, size: Vec3, bevel: f32, c: Vec3, of: f32) {
        let h = size * 0.5; let b = bevel; let ring = |x: f32, y: f32, z: f32| [Vec3::new(-x, y, z), Vec3::new(x, y, z), Vec3::new(x, y, -z), Vec3::new(-x, y, -z)].map(|p| to.transform_point(p)); let (low, mid, up) = (ring(h.x, -h.y, h.z), ring(h.x, h.y - b, h.z), ring(h.x - b, h.y, h.z - b));
        for k in 0..4 { let n = (k + 1) % 4; self.face([low[k], low[n], mid[n], mid[k]], c, of); if b > 0.0 { self.face([mid[k], mid[n], up[n], up[k]], c, of) } } self.face(up, c, of); self.face([low[3], low[2], low[1], low[0]], c, of)
    }
    /// A round rod along these points.
    pub fn rod(&mut self, to: Transform, line: &[Vec3], r: impl Fn(usize) -> f32, c: Vec3, of: f32) {
        const N: usize = 12; let mut last: Option<[Vec3; N]> = None; let first = self.at.len(); let _ = first;
        for (i, p) in line.iter().enumerate() { let way = (line[(i + 1).min(line.len() - 1)] - line[i.saturating_sub(1)]).normalize(); let side = way.any_orthonormal_vector(); let up = way.cross(side); let ring: [Vec3; N] = std::array::from_fn(|k| { let (s, d) = (k as f32 / N as f32 * std::f32::consts::TAU).sin_cos(); to.transform_point(*p + (side * d + up * s) * r(i)) });
            if let Some(l) = last { for k in 0..N { let n = (k + 1) % N; let mid = |a: &[Vec3; N]| a.iter().sum::<Vec3>() / N as f32; let (a, b) = (mid(&l), mid(&ring)); let j = self.at.len() as u32; for (q, m, u) in [(l[k], a, 0.0), (l[n], a, 0.0), (ring[n], b, 0.01), (ring[k], b, 0.01)] { self.at.push(q.to_array()); self.normal.push((q - m).normalize_or_zero().to_array()); self.uv.push([k as f32 * 0.01, u]); self.colour.push([c.x, c.y, c.z, of]) } self.tri.extend([0, 1, 2, 0, 2, 3].map(|t| j + t)) } }
            last = Some(ring) }
    }
    pub fn mesh(self) -> Mesh { Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.at).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colour).with_inserted_indices(Indices::U32(self.tri)) }
}
fn turn(piece: i32) -> Quat { Quat::from_rotation_y(-(piece as f32 * PIECE).to_radians()) }
/// Something on the desk before a piece: metres to the right, from the middle of the room, above the surface, and turned by so many degrees clockwise.
fn on(piece: i32, right: f32, r: f32, up: f32, by: f32) -> Transform { let q = turn(piece); Transform::from_translation(q * Vec3::new(right, top(r) + up, -r)).with_rotation(q * Quat::from_rotation_x(RISE.atan()) * Quat::from_rotation_y(-by.to_radians())) }
/// Where a large screen's face is, seen from the middle of the room: x to its right, y up along it, z towards whoever looks at it.
pub fn screen(piece: i32) -> Transform { let a = LEAN.to_radians(); let m = SCREEN.y * 0.5 + 0.025; let q = turn(piece); Transform::from_translation(q * Vec3::new(0.0, FOOT.y + m * a.cos() + 0.004 * a.sin(), -FOOT.x - m * a.sin() + 0.004 * a.cos())).with_rotation(q * Quat::from_rotation_x(-a)) }
pub fn panel(piece: i32) -> Transform { let t = on(piece, 0.0, PANEL_AT, 0.0150, 0.0); Transform { rotation: t.rotation * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), ..t } }
/// Which pieces have a touch panel; the others have a keyboard.
pub fn touch(piece: i32) -> bool { piece.rem_euclid(2) == 1 }

pub fn desk() -> Mesh {
    let mut s = Shape::default(); let half = (PIECE * 0.5).to_radians().tan(); let a = LEAN.to_radians(); let long = SCREEN.y + 0.05; let crown = FOOT + Vec2::new(long * a.sin(), long * a.cos());
    // From under the front edge over the desk and the screens down to the floor behind: metres from the middle of the room, and above the floor.
    let side: [(Vec2, Vec3, f32); 13] = [(Vec2::new(2.80, 0.10), DARK, COAT), (Vec2::new(2.74, 0.70), DARK, COAT), (Vec2::new(2.375, 0.715), Vec3::splat(0.012), SOFT), (Vec2::new(2.350, 0.722), Vec3::splat(0.012), SOFT), (Vec2::new(2.338, 0.737), Vec3::splat(0.012), SOFT), (Vec2::new(2.341, 0.755), Vec3::splat(0.012), SOFT), (Vec2::new(2.356, 0.7665), Vec3::splat(0.012), SOFT), (Vec2::new(2.385, top(2.385)), PALE, TOP), (Vec2::new(2.985, top(2.985)), DARK, COAT), (FOOT, DARK, COAT), (crown, DARK, COAT), (crown + Vec2::new(0.05, -0.005), DARK, COAT), (Vec2::new(crown.x + 0.07, 0.0), DARK, COAT)];
    for k in -EACH_WAY..=EACH_WAY { let q = turn(k); let p = |v: Vec2, e: f32| q * Vec3::new(e * (v.x * half - 0.0012), v.y, -v.x);
        for w in side.windows(2) { s.face([p(w[0].0, -1.0), p(w[0].0, 1.0), p(w[1].0, 1.0), p(w[1].0, -1.0)], w[0].1, w[0].2) }
        // The frame around the screen stands a little proud of it.
        let f = screen(k); let b = 0.016; let rim = |s: &mut Shape, x: f32, y: f32, w: f32, h: f32| s.brick(f * Transform::from_xyz(x, y, 0.001).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), Vec3::new(w, 0.014, h), 0.003, Vec3::splat(0.010), COAT);
        for e in [-1.0, 1.0] { rim(&mut s, 0.0, e * (SCREEN.y + b) * 0.5, SCREEN.x + 2.0 * b, b); rim(&mut s, e * (SCREEN.x + b) * 0.5, 0.0, b, SCREEN.y) }
        // A small green lamp says that it is on.
        s.brick(f * Transform::from_xyz(SCREEN.x * 0.5 - 0.03, -(SCREEN.y + b) * 0.5, 0.0085).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), Vec3::new(0.008, 0.001, 0.003), 0.0, Vec3::new(0.05, 0.9, 0.25), GLOW);
        if touch(k) {
            s.brick(on(k, 0.0, PANEL_AT, 0.006, 0.0), Vec3::new(PANEL.x + 0.03, 0.014, PANEL.y + 0.03), 0.003, Vec3::splat(0.012), COAT);
            // Keys with lamps in them beside it, and a microphone on a bent neck.
            let e = if k < 0 { 1.0 } else { -1.0 }; let x = e * 0.275; s.brick(on(k, x, PANEL_AT, 0.005, 0.0), Vec3::new(0.105, 0.012, 0.25), 0.003, DARK, COAT);
            for i in 0..4 { for j in 0..8 { let luck = (i * 7 + j * 13 + (k + 6) * 5) % 11; let (c, of) = match luck { 0 | 4 => (Vec3::new(0.95, 0.55, 0.05), GLOW), 1 | 7 => (Vec3::new(0.05, 0.75, 0.20), GLOW), 9 => (Vec3::new(0.85, 0.06, 0.03), GLOW), _ => (Vec3::splat(0.20), COAT) }; s.brick(on(k, x + (i as f32 - 1.5) * 0.024, PANEL_AT + (j as f32 - 3.5) * 0.029, 0.014, 0.0), Vec3::new(0.018, 0.008, 0.020), 0.002, c, of) } }
            let m = on(k, -e * 0.25, 2.90, 0.0, 0.0); s.brick(m * Transform::from_xyz(0.0, 0.012, 0.0), Vec3::new(0.085, 0.024, 0.11), 0.006, DARK, COAT);
            let neck: Vec<Vec3> = (0..15).map(|i| { let t = i as f32 / 14.0; Vec3::new(0.0, 0.02 + 0.26 * (t * 1.9).sin(), 0.03 * t + 0.17 * t * t) }).collect(); s.rod(m, &neck, |_| 0.0036, Vec3::splat(0.16), METAL); let end = neck[14]; let way = (neck[14] - neck[13]).normalize(); s.rod(m, &(0..7).map(|i| end + way * (i as f32 * 0.008)).collect::<Vec<_>>(), |i| [0.002, 0.009, 0.0115, 0.012, 0.0115, 0.008, 0.0005][i], Vec3::splat(0.010), SOFT);
        } else {
            let b = on(k, -0.07, 2.62, 0.009, 0.0); s.brick(b, Vec3::new(0.40, 0.016, 0.135), 0.004, Vec3::splat(0.016), COAT);
            for (j, row) in [15.0, 14.6, 14.2, 13.6, 13.0].iter().enumerate() { let n = if j == 4 { 9 } else { 15 - j as i32 / 2 }; let mut x = -0.186; for i in 0..n { let wide = if j == 4 { if i == 4 { 0.142 } else { 0.0287 } } else if i == n - 1 { 0.372 - (n - 1) as f32 * 0.0248 } else { 0.0248 }; let _ = row; s.brick(b * Transform::from_xyz(x + wide * 0.5, 0.0115, -0.048 + j as f32 * 0.0242), Vec3::new(wide - 0.0035, 0.007, 0.0205), 0.0022, Vec3::splat(if i == 0 || i == n - 1 { 0.028 } else { 0.045 }), COAT); x += wide } }
            // A mouse on its mat.
            s.brick(on(k, 0.235, 2.62, 0.0015, 4.0), Vec3::new(0.17, 0.003, 0.19), 0.001, Vec3::splat(0.014), SOFT); s.brick(on(k, 0.235, 2.61, 0.017, 8.0), Vec3::new(0.060, 0.030, 0.105), 0.012, Vec3::splat(0.020), COAT);
            // Papers in a tray, held down by a pen.
            if k % 4 == 0 { for i in 0..3 { s.brick(on(k, -0.02 + i as f32 * 0.006, 2.87, 0.001 + i as f32 * 0.0008, [-3.0, 5.0, 1.0][i]), Vec3::new(0.297, 0.0008, 0.15), 0.0, Vec3::splat(0.62), PAPER) } let p = on(k, 0.03, 2.86, 0.007, 62.0); s.rod(p, &[Vec3::new(0.0, 0.0, -0.07), Vec3::new(0.0, 0.0, -0.06), Vec3::new(0.0, 0.0, 0.07)], |i| [0.0006, 0.004, 0.004][i], Vec3::new(0.02, 0.05, 0.22), COAT) }
        }
    }
    // The two ends are closed.
    for e in [-1.0f32, 1.0] { let q = turn(EACH_WAY * e as i32); let p = |v: Vec2| q * Vec3::new(e * v.x * half, v.y, -v.x); let foot = Vec2::new(crown.x + 0.07, 0.0); let mut put = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| { let f = [p(a), p(b), p(c), p(d)]; s.face(if e > 0.0 { f } else { [f[1], f[0], f[3], f[2]] }, DARK, COAT) }; put(Vec2::new(2.80, 0.0), foot, Vec2::new(crown.x + 0.05, 0.74), Vec2::new(2.35, 0.74)); put(Vec2::new(2.35, 0.74), Vec2::new(crown.x + 0.05, 0.74), crown, FOOT); }
    // Behind it a shelf reaches to the glass, and the floor is carpet.
    for k in -EACH_WAY..=EACH_WAY { let q = turn(k); let p = |r: f32, h: f32, e: f32| q * Vec3::new(e * r * half, h, -r); s.face([p(crown.x + 0.05, crown.y - 0.03, -1.0), p(crown.x + 0.05, crown.y - 0.03, 1.0), p(4.28, 1.17, 1.0), p(4.28, 1.17, -1.0)], DARK * 0.8, COAT) }
    let n = 32; for i in 0..n { let p = |k: i32| { let (s, c) = (k as f32 / n as f32 * std::f32::consts::TAU).sin_cos(); Vec3::new(s * 4.25, 0.022, -c * 4.25) }; s.face([Vec3::new(0.0, 0.022, 0.0), p(i + 1), p(i), p(i)], Vec3::new(0.030, 0.036, 0.052), CARPET) }
    s.mesh()
}
/// The windows of Lyon's tower in the frame of its model: sixteen panes that lean outwards, each in two parts.
pub fn panes() -> Mesh {
    let mut s = Shape::default(); let (cx, cz) = (-28.9, -1.45); for i in 0..16 { let p = |k: i32, r: f32, h: f32| { let (s, c) = ((k as f32 * 22.5 + 11.25).to_radians()).sin_cos(); Vec3::new(cx + s * r, h, cz - c * r) }; for (r, h, r1, h1) in [(4.42, 30.05, 5.02, 32.62), (5.06, 32.72, 5.28, 33.42)] { s.face([p(i, r, h), p(i + 1, r, h), p(i + 1, r1, h1), p(i, r1, h1)], Vec3::splat(0.5), COAT) } }
    s.mesh()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn screens_face_the_middle_and_stay_below_the_eye() {
        for k in -EACH_WAY..=EACH_WAY { let t = screen(k); let n = t.rotation * Vec3::Z; let back = Vec3::new(-t.translation.x, 0.0, -t.translation.z).normalize(); assert!(n.dot(back) > 0.7 && n.y > 0.6, "{k}: {n}"); let up = t.transform_point(Vec3::new(0.0, SCREEN.y * 0.5, 0.0)); assert!(up.y < 1.30 && up.xz().length() < 3.5, "{up}"); let p = panel(k); assert!((p.rotation * Vec3::Z).y > 0.99, "{:?}", p.rotation * Vec3::Z); assert!((p.rotation * Vec3::Y).dot(back) < -0.9) }
    }
    /// No surface is turned away from whoever stands in the room, and nothing stands in the glass.
    #[test] fn the_desk_is_whole() { let m = desk(); let at = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap(); assert!(at.iter().all(|p| p[0].hypot(p[2]) < 4.4 && p.iter().all(|v| v.is_finite()))); println!("{} corners", at.len()); let n = m.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().as_float3().unwrap(); let c = at.iter().zip(n).filter(|(p, _)| p[1] > 0.0219 && p[1] < 0.0221).all(|(_, n)| n[1] > 0.99); assert!(c, "the carpet faces down") }
}
