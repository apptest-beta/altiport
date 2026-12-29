//! Letters as outlines, one em high.
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc, sync::{Arc, RwLock}};
use tiny_skia::{Path, PathBuilder};

#[derive(Clone, Debug)]
pub(crate) struct Glyph { pub path: Option<Arc<Path>>, pub advance: f32 }
/// A typeface. Outlines are made when a letter is first used.
pub struct Font { data: Vec<u8>, known: RwLock<HashMap<char, Glyph>>, pub(crate) ascent: f32, pub(crate) descent: f32 }
impl std::fmt::Debug for Font { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "Font({} bytes)", self.data.len()) } }
struct Pen { b: PathBuilder, k: f32 }
impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.b.move_to(x * self.k, -y * self.k) } fn line_to(&mut self, x: f32, y: f32) { self.b.line_to(x * self.k, -y * self.k) }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { let k = self.k; self.b.quad_to(a * k, -b * k, x * k, -y * k) } fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) { let k = self.k; self.b.cubic_to(a * k, -b * k, c * k, -d * k, x * k, -y * k) }
    fn close(&mut self) { self.b.close() }
}
impl Font {
    pub fn new(data: Vec<u8>) -> Option<Self> { let (up, down) = { let f = ttf_parser::Face::parse(&data, 0).ok()?; let k = 1.0 / f.units_per_em() as f32; (f.ascender() as f32 * k, -f.descender() as f32 * k) }; Some(Font { data, known: Default::default(), ascent: up, descent: down }) }
    pub(crate) fn glyph(&self, c: char) -> Glyph {
        if let Some(g) = self.known.read().unwrap().get(&c) { return g.clone() }
        let g = (|| { let f = ttf_parser::Face::parse(&self.data, 0).ok()?; let id = f.glyph_index(c)?; let k = 1.0 / f.units_per_em() as f32; let mut pen = Pen { b: PathBuilder::new(), k }; f.outline_glyph(id, &mut pen); Some(Glyph { path: pen.b.finish().map(Arc::new), advance: f.glyph_hor_advance(id).unwrap_or(0) as f32 * k }) })().unwrap_or(Glyph { path: None, advance: 0.0 });
        self.known.write().unwrap().insert(c, g.clone()); g
    }
    pub fn width(&self, t: &str) -> f32 { t.chars().map(|c| self.glyph(c).advance).sum() }
}
/// Finds typefaces by file name in a few folders.
#[derive(Clone)]
pub struct Fonts(Rc<(Vec<PathBuf>, RefCell<HashMap<String, Option<Arc<Font>>>>)>);
impl Fonts {
    pub fn new(folders: Vec<PathBuf>) -> Self { Fonts(Rc::new((folders, Default::default()))) }
    pub fn get(&self, name: &str) -> Option<Arc<Font>> {
        if let Some(f) = self.0.1.borrow().get(name) { return f.clone() }
        let f = self.0.0.iter().map(|d| d.join(name)).find(|p| p.is_file()).and_then(|p| Font::new(std::fs::read(p).ok()?)).map(Arc::new); self.0.1.borrow_mut().insert(name.into(), f.clone()); f
    }
    /// For a typeface that is not there: the usual one, or the next best that is.
    pub fn plain(&self) -> Option<Arc<Font>> { ["LiberationFonts/LiberationSans-Regular.ttf", "ECAMFontRegular.ttf", "LiberationFonts/LiberationSans-Bold.ttf"].iter().find_map(|f| self.get(f)) }
}
