//! Turns a list of shapes into pixels.
use crate::{List, Shape};
use std::collections::HashMap;
use tiny_skia::{Color, FillRule, Mask, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform};

/// Draws lists, keeping its paper and clip masks from one picture to the next.
#[derive(Default)]
pub struct Painter { paper: Option<Pixmap>, masks: HashMap<[i32; 4], Mask> }
fn ink(c: Color) -> Paint<'static> { let mut p = Paint::default(); p.set_color(c); p.anti_alias = true; p }
impl Painter {
    /// Red, green, blue and alpha for every pixel, row by row from the top, colours multiplied by alpha.
    pub fn paint(&mut self, l: &List) -> &[u8] {
        let (w, h) = (l.size.0.max(1), l.size.1.max(1));
        if self.paper.as_ref().is_none_or(|p| (p.width(), p.height()) != (w, h)) { self.paper = Pixmap::new(w, h); self.masks.clear() }
        if self.masks.len() > 40 { self.masks.clear() }
        let paper = self.paper.as_mut().unwrap(); paper.fill(l.back);
        for i in &l.items {
            let mut mask = None;
            if let Some(c) = i.clip {
                let c = [c[0].round().max(0.0) as i32, c[1].round().max(0.0) as i32, c[2].round().min(w as f32) as i32, c[3].round().min(h as f32) as i32]; if c[0] >= c[2] || c[1] >= c[3] { continue }
                if c != [0, 0, w as i32, h as i32] { mask = Some(&*self.masks.entry(c).or_insert_with(|| { let mut m = Mask::new(w, h).unwrap(); let r = Rect::from_ltrb(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32).unwrap(); m.fill_path(&PathBuilder::from_rect(r), FillRule::Winding, false, Transform::identity()); m })) }
            }
            let mut fill = |p: &Path, c: Color, m: Transform| paper.fill_path(p, &ink(c), FillRule::Winding, m, mask);
            match &i.what {
                Shape::Fill(p, c) => fill(p, *c, i.m),
                Shape::Words(t, c) => { let Some(f) = &t.font else { continue }; for (line, x, y) in t.lines() { let mut at = 0.0; for ch in line.chars() { let g = f.glyph(ch); if let Some(p) = &g.path { fill(p, *c, i.m.pre_translate(x + at * t.size * t.aspect, y).pre_scale(t.size * t.aspect, t.size)) } at += g.advance } } }
                Shape::Line { path, colour, width, cap, join, dash } => {
                    let dash = if dash.len() > 1 { let mut d = dash.clone(); if d.len() % 2 == 1 { d.extend_from_within(..) } StrokeDash::new(d, 0.0) } else { None };
                    paper.stroke_path(path, &ink(*colour), &Stroke { width: *width, miter_limit: 4.0, line_cap: *cap, line_join: *join, dash }, i.m, mask)
                }
            }
        }
        paper.data()
    }
}
