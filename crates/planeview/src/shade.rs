//! How much of the sky each spot of the aircraft sees. Without this the light of the open sky would reach under the panel and the seats as
//! if there were no cabin around them. The parts are filled into a grid of small cells, and rays from every corner of every mesh find their way out.
use bevy::{math::Affine3A, prelude::*};
use fgmodel::Mesh;

/// Edge of a cell in metres.
const CELL: f32 = 0.04;
/// Share of the light that cabin walls and seats pass on when it strikes them.
const PASSED_ON: f32 = 0.45;
/// What still finds its way into a glove box or behind the pedals, where none of the few rays gets out.
const LEAST: f32 = 0.012;

pub struct Grid { low: Vec3, size: UVec3, full: Vec<bool>, rays: Vec<Vec3> }
impl Grid {
    pub fn new(low: Vec3, high: Vec3) -> Self {
        let size = ((high - low) / CELL).ceil().as_uvec3() + 2;
        // Evenly spread directions along a spiral.
        let rays = (0..48).map(|i| { let y = 1.0 - (i as f32 + 0.5) / 24.0; let r = (1.0 - y * y).sqrt(); let a = i as f32 * 2.399_963; Vec3::new(r * a.cos(), y, r * a.sin()) }).collect();
        Self { low: low - CELL, size, full: vec![false; (size.x * size.y * size.z) as usize], rays }
    }
    fn cell(&self, p: Vec3) -> Option<usize> {
        let c = ((p - self.low) / CELL).floor(); if c.min_element() < 0.0 { return None }
        let c = c.as_uvec3(); (c.x < self.size.x && c.y < self.size.y && c.z < self.size.z).then(|| ((c.z * self.size.y + c.y) * self.size.x + c.x) as usize)
    }
    pub fn fill(&mut self, mesh: &Mesh, place: Affine3A) {
        if mesh.lines { return }
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| place.transform_point3(Vec3::from(mesh.positions[i as usize])));
            let n = ((b - a).length().max((c - a).length()) / (CELL * 0.5)).ceil().clamp(1.0, 600.0) as i32;
            for i in 0..=n { for j in 0..=n - i { if let Some(k) = self.cell(a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32)) { self.full[k] = true } } }
        }
    }
    /// For every corner of the mesh, the light it gets as a share of what it would get out in the open.
    pub fn light(&self, mesh: &Mesh, place: Affine3A) -> Vec<f32> {
        let turn = Mat3::from(place.matrix3).inverse().transpose();
        mesh.positions.iter().zip(&mesh.normals).map(|(p, n)| {
            let n = (turn * Vec3::from(*n)).normalize_or(Vec3::Y); let from = place.transform_point3(Vec3::from(*p)) + n * CELL * 1.7;
            let (mut open, mut all) = (0.0, 0.0);
            for r in &self.rays { let w = r.dot(n); if w > 0.05 { all += w; if self.escapes(from, *r) { open += w } } }
            let open = (open / all).max(LEAST); open / (1.0 - PASSED_ON * (1.0 - open))
        }).collect()
    }
    fn escapes(&self, from: Vec3, ray: Vec3) -> bool {
        let (mut p, step) = (from, ray * CELL * 0.6);
        loop { match self.cell(p) { None => return true, Some(k) if self.full[k] => return false, _ => p += step } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plate(y: f32, half: f32, up: f32) -> Mesh { Mesh { positions: vec![[-half, y, -half], [half, y, -half], [half, y, half], [-half, y, half]], normals: vec![[0.0, up, 0.0]; 4], uvs: vec![[0.0; 2]; 4], indices: vec![0, 1, 2, 0, 2, 3], lines: false } }
    #[test] fn a_closed_box_is_dim_but_not_black() {
        let mut g = Grid::new(Vec3::splat(-1.0), Vec3::splat(1.0)); let (floor, lid) = (plate(-0.1, 0.05, 1.0), plate(0.0, 1.0, 1.0));
        g.fill(&lid, Affine3A::IDENTITY); g.fill(&plate(-0.2, 1.0, 1.0), Affine3A::IDENTITY); let l = g.light(&floor, Affine3A::IDENTITY)[0]; assert!((0.008..0.1).contains(&l), "{l}");
    }
    #[test] fn a_roof_darkens_the_floor() {
        let mut g = Grid::new(Vec3::splat(-1.0), Vec3::splat(1.0)); let (floor, roof) = (plate(-0.5, 0.1, 1.0), plate(0.0, 1.0, 1.0));
        g.fill(&floor, Affine3A::IDENTITY); assert!(g.light(&floor, Affine3A::IDENTITY)[0] > 0.99);
        g.fill(&roof, Affine3A::IDENTITY); let l = g.light(&floor, Affine3A::IDENTITY)[0]; assert!((0.02..0.6).contains(&l), "{l}");
        assert!(g.light(&roof, Affine3A::IDENTITY)[0] > 0.99);
    }
}
