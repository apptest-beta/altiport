//! What the tests of all aircraft share: the real aircraft with its systems running, on level ground.
#![allow(dead_code)]
use fgmodel::{Button, Model, Now};
use fgsys::Aircraft;
use glam::Vec3;
use std::collections::BTreeSet;

struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (400.0, [0.0, 0.0, 1.0]) } }

pub struct Plane { pub a: Aircraft, pub m: Model, pub pilot: sim::Pilot }
impl Plane {
    pub fn load(id: &str, running: bool) -> Self {
        let kind = sim::aircraft(id);
        let mut a = Aircraft::load(&sim::root().join(kind.dir), kind.set, &sim::fgdata(), Box::new(Flat)).unwrap();
        a.place(&sim::Placement { lat: 45.7, lon: 6.5, alt_m: 400.0, heading: 40.0, airspeed_kt: 0.0, on_ground: true, engines_running: running, fuel: 0.6 }).unwrap();
        let start = std::time::Instant::now();
        let m = Model::load(&a.props, &a.paths, &a.model()).unwrap();
        println!("model loaded in {:?}", start.elapsed());
        Self { a, m, pilot: sim::Pilot { inside: true, ..Default::default() } }
    }
    pub fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0) as u32 { self.a.update(&self.pilot, &sim::Air::default(), &sim::Clock::default(), 1.0 / 60.0); self.m.update(1.0 / 60.0, Vec3::new(-0.2, 0.6, 0.3)) }
    }
    /// Counts for the reader, and the corners of everything that shows.
    pub fn survey(&self) -> (Vec3, Vec3) {
        let m = &self.m; let visible = m.now.iter().filter(|n| n.visible).count();
        println!("{} parts ({visible} shown), {} meshes, {} textures, {} controls, {} lamps, {} glows, {} texts", m.parts.len(), m.meshes.len(), m.textures.len(), m.controls.len(), m.lamps.len(), m.glows.len(), m.parts.iter().filter(|p| p.text.is_some()).count());
        for p in &m.problems { println!("  {p}") }
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for (p, n) in m.parts.iter().zip(&m.now).filter(|(p, n)| n.visible && p.text.is_none()) { for v in &m.meshes[p.mesh].positions { let v = n.place.transform_point3(Vec3::from(*v)); lo = lo.min(v); hi = hi.max(v) } }
        println!("from {lo:.2} to {hi:.2}");
        (lo, hi)
    }
    /// Names of the showing parts that `act` moves within some seconds.
    pub fn moved(&mut self, seconds: f64, act: impl FnOnce(&mut Self)) -> BTreeSet<String> {
        let before: Vec<Now> = self.m.now.clone(); act(self); self.run(seconds);
        self.m.parts.iter().zip(&self.m.now).zip(&before).filter(|((_, n), b)| n.visible && (!n.place.abs_diff_eq(b.place, 2e-3) || n.uv != b.uv)).map(|((p, _), _)| p.name.clone()).collect()
    }
    pub fn expect(&mut self, what: &str, wanted: &[&str], seconds: f64, act: impl FnOnce(&mut Self)) {
        let moved = self.moved(seconds, act); for w in wanted { assert!(moved.contains(*w), "{what} did not move {w}, only {moved:?}") }
    }
    /// The control whose tooltip starts with these words; many share a name such as "Knob".
    pub fn control(&self, label: &str) -> usize { (0..self.m.controls.len()).find(|&i| self.m.describe(&self.a.vm, i).is_some_and(|d| d.starts_with(label))).unwrap_or_else(|| panic!("no control '{label}'")) }
    /// Clicks a control, which must change the property.
    pub fn click(&mut self, label: &str, property: &str) {
        let (c, node) = (self.control(label), self.a.props.node(property)); let before = node.str();
        self.m.press(&self.a.vm, c, Button::Left, false); self.m.release(&self.a.vm, c, Button::Left); self.run(0.1);
        assert_ne!(before, node.str(), "'{label}' does not change {property}"); println!("{label}: {before} to {}", node.str());
    }
    /// Turns a knob with the wheel, forward and back again.
    pub fn wheel(&mut self, label: &str, property: &str) {
        let (c, node) = (self.control(label), self.a.props.node(property)); let start = node.get();
        self.m.turn(&self.a.vm, c, 5.0, false); let up = node.get(); self.m.turn(&self.a.vm, c, -5.0, false);
        assert!(up != start && (node.get() - start).abs() < 1e-6, "'{label}': {start} {up} {}", node.get());
    }
    /// Nothing missing, and the size of the real aircraft in metres: span, height and length.
    pub fn sound(&self, span: f32, height: f32, length: f32) {
        let (lo, hi) = self.survey(); let size = hi - lo;
        assert!(self.m.problems.is_empty(), "{:?}", self.m.problems);
        assert!((size - Vec3::new(span, height, length)).abs().max_element() < 0.3 && (lo.x + hi.x).abs() < 0.1, "{size}");
    }
}
