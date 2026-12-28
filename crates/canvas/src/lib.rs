//! Cockpit screens: a tree of shapes that instrument scripts change, drawn into pixels.
//!
//! The tree lives with the scripts. `Canvas::list` copies what is visible into a plain list that any thread can draw with `Painter`.
mod font;
mod paint;
mod svg;
pub use font::{Font, Fonts};
pub use paint::Painter;
use std::{cell::{Cell, RefCell}, rc::{Rc, Weak}, sync::Arc};
use tiny_skia::{Color, LineCap, LineJoin, Path, PathBuilder, Transform};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Group, Path, Text, Image }
/// Which coordinates a clip rectangle is given in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Frame { Global, Parent, Local }

struct State {
    id: Rc<str>, visible: bool, tf: Vec<[f64; 6]>, /// Places in `tf` of the turn and the move that scripts change.
    turn: Option<usize>, slide: Option<usize>, centre: Option<(f64, f64)>, offset: (f64, f64), z: f64, clip: Option<[f64; 4]>, frame: Frame,
    fill: Option<Color>, stroke: Option<Color>, fill_alpha: f32, stroke_alpha: f32, width: f32, cap: LineCap, join: LineJoin, dash: Vec<f32>,
    cmds: Vec<u8>, coords: Vec<f64>, built: Option<Option<Arc<Path>>>,
    text: Rc<str>, font: Option<Arc<Font>>, font_name: Rc<str>, size: f64, aspect: f64, align: Rc<str>, back: Option<Color>, mode: u8, pad: f64, line: f64,
    /// Anything else scripts keep on an element.
    other: Vec<(Rc<str>, Rc<str>)>,
}
struct Inner { kind: Kind, up: RefCell<Weak<Inner>>, kids: RefCell<Vec<El>>, s: RefCell<State>, dirty: Rc<Cell<bool>>, fonts: Fonts }
/// One shape or group of shapes. Copies point at the same element.
#[derive(Clone)]
pub struct El(Rc<Inner>);
impl PartialEq for El { fn eq(&self, o: &El) -> bool { Rc::ptr_eq(&self.0, &o.0) } }

pub(crate) const HOME: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
fn matrix(m: &[f64; 6]) -> Transform { Transform::from_row(m[0] as f32, m[1] as f32, m[2] as f32, m[3] as f32, m[4] as f32, m[5] as f32) }
/// Coordinates each command takes; relative ones have the next odd number.
const TAKES: [usize; 13] = [0, 2, 2, 1, 1, 4, 6, 2, 4, 5, 5, 5, 5];

/// `#rrggbb`, `rgb(…)`, `rgba(…)` or `none`.
pub fn colour(s: &str) -> Option<Color> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') { let v = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()); return Some(Color::from_rgba8(v(0)?, v(2)?, v(4)?, v(6).unwrap_or(255))) }
    let (a, b) = (s.find('(')?, s.rfind(')')?); let n: Vec<f32> = s[a + 1..b].split(',').filter_map(|x| x.trim().parse().ok()).collect(); if n.len() < 3 { return None }
    Color::from_rgba((n[0] / 255.0).clamp(0.0, 1.0), (n[1] / 255.0).clamp(0.0, 1.0), (n[2] / 255.0).clamp(0.0, 1.0), n.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0))
}

impl El {
    fn new(kind: Kind, id: &str, up: Weak<Inner>, dirty: Rc<Cell<bool>>, fonts: Fonts) -> Self {
        El(Rc::new(Inner { kind, up: RefCell::new(up), kids: Default::default(), dirty, fonts, s: RefCell::new(State {
            id: id.into(), visible: true, tf: vec![], turn: None, slide: None, centre: None, offset: (0.0, 0.0), z: 0.0, clip: None, frame: Frame::Global, fill: None, stroke: None, fill_alpha: 1.0, stroke_alpha: 1.0, width: 1.0, cap: LineCap::Butt, join: LineJoin::Miter, dash: vec![],
            cmds: vec![], coords: vec![], built: None, text: "".into(), font: None, font_name: "".into(), size: 32.0, aspect: 1.0, align: "left-baseline".into(), back: None, mode: 1, pad: 0.0, line: 1.0, other: vec![],
        }) }))
    }
    /// Tells elements apart.
    pub fn address(&self) -> usize { Rc::as_ptr(&self.0) as usize }
    pub fn kind(&self) -> Kind { self.0.kind }
    pub fn id(&self) -> Rc<str> { self.0.s.borrow().id.clone() }
    pub fn parent(&self) -> Option<El> { self.0.up.borrow().upgrade().map(El) }
    pub fn children(&self) -> Vec<El> { self.0.kids.borrow().clone() }
    fn touch(&self) { self.0.dirty.set(true) }
    pub fn add(&self, kind: Kind, id: &str) -> El { let e = El::new(kind, id, Rc::downgrade(&self.0), self.0.dirty.clone(), self.0.fonts.clone()); self.0.kids.borrow_mut().push(e.clone()); self.touch(); e }
    pub fn clear(&self) { self.0.kids.borrow_mut().clear(); self.touch() }
    pub fn remove(&self) { if let Some(p) = self.parent() { p.0.kids.borrow_mut().retain(|k| k != self); self.touch() } }
    /// The first element with this name anywhere below.
    pub fn find(&self, id: &str) -> Option<El> { let kids = self.0.kids.borrow(); kids.iter().find(|k| &*k.0.s.borrow().id == id).cloned().or_else(|| kids.iter().find_map(|k| k.find(id))) }
    /// Reads an SVG file into this group.
    pub fn svg(&self, text: &str, font: &dyn Fn(&str, &str, &str) -> String) -> Result<(), String> { svg::read(self, text, font) }

    pub fn show(&self, on: bool) { let mut s = self.0.s.borrow_mut(); if s.visible != on { s.visible = on; self.touch() } }
    pub fn visible(&self) -> bool { self.0.s.borrow().visible }
    /// Adds a transform behind the others and returns its place.
    pub fn transform(&self, m: [f64; 6]) -> usize { let mut s = self.0.s.borrow_mut(); s.tf.push(m); self.touch(); s.tf.len() - 1 }
    pub fn matrix(&self, i: usize) -> [f64; 6] { self.0.s.borrow().tf.get(i).copied().unwrap_or(HOME) }
    pub fn set_matrix(&self, i: usize, m: [f64; 6]) { if let Some(t) = self.0.s.borrow_mut().tf.get_mut(i) { if *t != m { *t = m; self.touch() } } }
    pub(crate) fn reserve_turn(&self) { let i = self.transform(HOME); self.0.s.borrow_mut().turn = Some(i) }
    fn slot(&self, turn: bool) -> usize { let at = { let s = self.0.s.borrow(); if turn { s.turn } else { s.slide } }; at.unwrap_or_else(|| { let i = self.transform(HOME); let mut s = self.0.s.borrow_mut(); if turn { s.turn = Some(i) } else { s.slide = Some(i) } i }) }
    pub fn rotate(&self, angle: f64) { let i = self.slot(true); let (x, y) = self.centre(); let (s, c) = angle.sin_cos(); self.set_matrix(i, [c, s, -s, c, -x * c + y * s + x, -x * s - y * c + y]) }
    pub fn translate(&self, x: f64, y: f64) { let i = self.slot(false); let mut m = self.matrix(i); m[4] = x; m[5] = y; self.set_matrix(i, m) }
    pub fn translation(&self) -> (f64, f64) { let s = self.0.s.borrow(); s.slide.map_or((0.0, 0.0), |i| (s.tf[i][4], s.tf[i][5])) }
    pub fn scale(&self, x: f64, y: f64) { let i = self.slot(false); let mut m = self.matrix(i); m[0] = x; m[3] = y; self.set_matrix(i, m) }
    pub fn scaling(&self) -> (f64, f64) { let s = self.0.s.borrow(); s.slide.map_or((1.0, 1.0), |i| (s.tf[i][0], s.tf[i][3])) }
    pub fn centre(&self) -> (f64, f64) { self.0.s.borrow().centre.unwrap_or((0.0, 0.0)) }
    pub fn set_centre(&self, x: f64, y: f64) { self.0.s.borrow_mut().centre = Some((x, y)) }
    /// Puts the turning point in the middle of what is drawn.
    pub fn update_centre(&self) { if let Some(b) = self.bounds() { let (x, y) = self.0.s.borrow().offset; self.set_centre((b[0] + b[2]) / 2.0 + x, (b[1] + b[3]) / 2.0 + y) } }
    pub(crate) fn set_offset(&self, x: Option<f64>, y: Option<f64>) { let mut s = self.0.s.borrow_mut(); if let Some(x) = x { s.offset.0 = x } if let Some(y) = y { s.offset.1 = y } }
    fn own(&self) -> Transform { self.0.s.borrow().tf.iter().fold(Transform::identity(), |a, m| a.post_concat(matrix(m))) }
    /// Left, top, right and bottom in the parent's coordinates.
    pub fn bounds(&self) -> Option<[f64; 4]> { self.extent(self.own()) }
    fn extent(&self, m: Transform) -> Option<[f64; 4]> {
        let rect = match self.0.kind {
            Kind::Group => return self.0.kids.borrow().iter().filter_map(|k| k.extent(k.own().post_concat(m))).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
            Kind::Path => { let p = self.path()?; if m == Transform::identity() { p.bounds() } else { return p.as_ref().clone().transform(m).map(|p| { let r = p.bounds(); [r.left() as f64, r.top() as f64, r.right() as f64, r.bottom() as f64] }) } }
            Kind::Text => { let b = self.words().bounds()?; tiny_skia::Rect::from_ltrb(b[0], b[1], b[2], b[3])? }
            Kind::Image => return None,
        };
        let r = rect.transform(m)?; Some([r.left() as f64, r.top() as f64, r.right() as f64, r.bottom() as f64])
    }

    pub fn set_path(&self, cmds: Vec<u8>, coords: Vec<f64>) { let mut s = self.0.s.borrow_mut(); s.cmds = cmds; s.coords = coords; s.built = None; self.touch() }
    /// Adds one path command. False when the number of coordinates is wrong.
    pub fn segment(&self, cmd: u8, coords: &[f64]) -> bool { if TAKES.get(cmd as usize / 2) != Some(&coords.len()) { return false } let mut s = self.0.s.borrow_mut(); s.cmds.push(cmd); s.coords.extend_from_slice(coords); s.built = None; self.touch(); true }
    pub fn rect(&self, x: f64, y: f64, w: f64, h: f64, r: Option<(f64, f64)>) {
        let Some((a, b)) = r.filter(|r| r.0 > 0.0 && r.1 > 0.0) else { self.segment(2, &[x, y]); self.segment(6, &[x + w]); self.segment(8, &[y + h]); self.segment(6, &[x]); self.segment(0, &[]); return };
        let (a, b) = (a.min(w / 2.0), b.min(h / 2.0)); let arc = |x: f64, y: f64| { self.segment(18, &[a, b, 0.0, x, y]); };
        self.segment(2, &[x, y + b]); arc(x + a, y); self.segment(6, &[x + w - a]); arc(x + w, y + b); self.segment(8, &[y + h - b]); arc(x + w - a, y + h); self.segment(6, &[x + a]); arc(x, y + h - b); self.segment(0, &[]);
    }
    pub fn ellipse(&self, rx: f64, ry: f64, x: f64, y: f64) { self.segment(2, &[x - rx, y]); self.segment(18, &[rx, ry, 0.0, x + rx, y]); self.segment(18, &[rx, ry, 0.0, x - rx, y]); }
    fn path(&self) -> Option<Arc<Path>> { if let Some(p) = &self.0.s.borrow().built { return p.clone() } let p = { let s = self.0.s.borrow(); trace(&s.cmds, &s.coords) }; self.0.s.borrow_mut().built = Some(p.clone()); p }

    pub fn set_text(&self, t: &str) { let mut s = self.0.s.borrow_mut(); if &*s.text != t { s.text = t.into(); self.touch() } }
    pub fn text(&self) -> Rc<str> { self.0.s.borrow().text.clone() }
    pub fn set_font(&self, name: &str) { let mut s = self.0.s.borrow_mut(); if &*s.font_name != name { s.font_name = name.into(); s.font = self.0.fonts.get(name); self.touch() } }
    /// Position of the first letter's baseline and size, for tests.
    fn words(&self) -> Words { let s = self.0.s.borrow(); Words { text: (&*s.text).into(), font: s.font.clone().or_else(|| self.0.fonts.plain()), size: s.size as f32, aspect: s.aspect as f32, align: (&*s.align).into(), line: s.line as f32 } }
    pub fn set_size(&self, size: f64, aspect: f64) { let mut s = self.0.s.borrow_mut(); if (s.size, s.aspect) != (size, aspect) { s.size = size; s.aspect = aspect; self.touch() } }
    /// Sets a property by its FlightGear name.
    pub fn set(&self, k: &str, v: &str) {
        if &*self.get(k).unwrap_or_default() == v { return }
        let n = || v.trim().parse::<f64>().unwrap_or(0.0); if k == "font" { return self.set_font(v) }
        let mut s = self.0.s.borrow_mut();
        match k {
            "visible" => s.visible = !matches!(v, "" | "0" | "false"), "id" => s.id = v.into(), "text" => s.text = v.into(), "z-index" => s.z = n(), "fill" => s.fill = colour(v), "stroke" => s.stroke = colour(v), "background" => s.back = colour(v),
            "fill-opacity" => s.fill_alpha = n() as f32, "stroke-opacity" => s.stroke_alpha = n() as f32, "stroke-width" => s.width = n() as f32,
            "stroke-linecap" => s.cap = match v { "round" => LineCap::Round, "square" => LineCap::Square, _ => LineCap::Butt }, "stroke-linejoin" => s.join = match v { "round" => LineJoin::Round, "bevel" => LineJoin::Bevel, _ => LineJoin::Miter },
            "stroke-dasharray" => s.dash = v.split([',', ' ']).filter_map(|x| x.trim().parse().ok()).collect(),
            "alignment" => s.align = v.into(), "character-size" => s.size = n(), "character-aspect-ratio" => s.aspect = n(), "line-height" => s.line = n(), "draw-mode" => s.mode = n() as u8, "padding" => s.pad = n(),
            // Written as rect(top, right, bottom, left).
            "clip" => { let r: Vec<f64> = v.trim_start_matches("rect(").trim_end_matches(')').split([',', ' ']).filter_map(|x| x.trim().trim_end_matches("px").parse().ok()).collect(); s.clip = (r.len() == 4).then(|| [r[3], r[0], r[1], r[2]]) }
            "clip-frame" => s.frame = match n() as i32 { 1 => Frame::Parent, 2 => Frame::Local, _ => Frame::Global },
            _ => {}
        }
        match s.other.iter_mut().find(|(o, _)| &**o == k) { Some(o) => o.1 = v.into(), None => s.other.push((k.into(), v.into())) }
        self.touch()
    }
    /// What was last given to `set`, as text.
    pub fn get(&self, k: &str) -> Option<Rc<str>> { let s = self.0.s.borrow(); match k { "text" => Some(s.text.clone()), "id" => Some(s.id.clone()), "font" => Some(s.font_name.clone()), "visible" => Some(if s.visible { "1" } else { "0" }.into()), "character-size" => Some(s.size.to_string().as_str().into()), "alignment" => Some(s.align.clone()), _ => s.other.iter().find(|(o, _)| &**o == k).map(|o| o.1.clone()) } }

    fn collect(&self, m: Transform, clip: Option<[f32; 4]>, out: &mut Vec<Item>) {
        let s = self.0.s.borrow(); if !s.visible { return }
        let up = m; let m = self.own().post_concat(m); let mut clip = clip;
        if let Some(c) = s.clip {
            let frame = match s.frame { Frame::Global => Transform::identity(), Frame::Parent => up, Frame::Local => m };
            let Some(r) = tiny_skia::Rect::from_ltrb(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32).and_then(|r| r.transform(frame)) else { return };
            let r = [r.left(), r.top(), r.right(), r.bottom()]; let c = clip.map_or(r, |c| [r[0].max(c[0]), r[1].max(c[1]), r[2].min(c[2]), r[3].min(c[3])]); if c[0] >= c[2] || c[1] >= c[3] { return } clip = Some(c);
        }
        let faded = |c: Option<Color>, a: f32| c.map(|mut c| { c.apply_opacity(a.clamp(0.0, 1.0)); c }).filter(|c| c.alpha() > 0.0);
        match self.0.kind {
            Kind::Group => { drop(s); let kids = self.0.kids.borrow(); let mut order: Vec<&El> = kids.iter().collect(); if order.iter().any(|k| k.0.s.borrow().z != 0.0) { order.sort_by(|a, b| a.0.s.borrow().z.total_cmp(&b.0.s.borrow().z)) } for k in order { k.collect(m, clip, out) } }
            Kind::Path => {
                let (fill, stroke, width, cap, join, dash) = (faded(s.fill, s.fill_alpha), faded(s.stroke, s.stroke_alpha).filter(|_| s.width > 0.0), s.width, s.cap, s.join, s.dash.clone()); drop(s);
                if fill.is_none() && stroke.is_none() { return } let Some(path) = self.path() else { return };
                if let Some(c) = fill { out.push(Item { m, clip, what: Shape::Fill(path.clone(), c) }) } if let Some(c) = stroke { out.push(Item { m, clip, what: Shape::Line { path, colour: c, width, cap, join, dash } }) }
            }
            Kind::Text => {
                let (ink, back, mode, pad) = (s.fill.unwrap_or(Color::WHITE), s.back, s.mode, s.pad as f32); drop(s); let w = self.words();
                if mode & 6 != 0 && let Some(b) = w.bounds() && let Some(r) = tiny_skia::Rect::from_ltrb(b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad) {
                    let path = Arc::new(PathBuilder::from_rect(r));
                    if mode & 4 != 0 && let Some(c) = back { out.push(Item { m, clip, what: Shape::Fill(path.clone(), c) }) }
                    if mode & 2 != 0 { out.push(Item { m, clip, what: Shape::Line { path, colour: ink, width: 1.0, cap: LineCap::Butt, join: LineJoin::Miter, dash: vec![] } }) }
                }
                if mode & 1 != 0 && !w.text.is_empty() { out.push(Item { m, clip, what: Shape::Words(w, ink) }) }
            }
            Kind::Image => {}
        }
    }
}

/// A line or more of text, ready to be set.
#[derive(Clone, Debug)]
pub struct Words { text: Arc<str>, font: Option<Arc<Font>>, size: f32, aspect: f32, align: Arc<str>, line: f32 }
impl Words {
    /// Left end and baseline of every line, from the point the text hangs on.
    fn lines(&self) -> Vec<(&str, f32, f32)> {
        let Some(f) = &self.font else { return vec![] }; let lines: Vec<&str> = self.text.split('\n').collect(); let k = self.size; let step = k * self.line.max(0.5); let (up, down) = (f.ascent * k, f.descent * k);
        let (across, along) = self.align.split_once('-').unwrap_or((&self.align, "baseline")); let last = step * (lines.len() - 1) as f32;
        let first = match along { "top" => up, "center" => (up - down) / 2.0 - last / 2.0, "bottom" => -down - last, "bottom-baseline" | "bottom-base-line" => -last, _ => 0.0 };
        lines.into_iter().enumerate().map(|(i, t)| { let w = f.width(t) * k * self.aspect; let x = match across { "right" => -w, "center" => -w / 2.0, _ => 0.0 }; (t, x, first + step * i as f32) }).collect()
    }
    /// The box around the ink.
    fn bounds(&self) -> Option<[f32; 4]> {
        let f = self.font.as_ref()?; let mut b: Option<[f32; 4]> = None;
        for (t, x, y) in self.lines() { let mut at = 0.0; for c in t.chars() { let g = f.glyph(c); if let Some(p) = &g.path { let r = p.bounds(); let q = [x + (at + r.left()) * self.size * self.aspect, y + r.top() * self.size, x + (at + r.right()) * self.size * self.aspect, y + r.bottom() * self.size]; b = Some(b.map_or(q, |b| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[2]), b[3].max(q[3])])) } at += g.advance } }
        b
    }
}
#[derive(Clone, Debug)]
pub enum Shape { Fill(Arc<Path>, Color), Line { path: Arc<Path>, colour: Color, width: f32, cap: LineCap, join: LineJoin, dash: Vec<f32> }, Words(Words, Color) }
#[derive(Clone, Debug)]
pub struct Item { pub m: Transform, pub clip: Option<[f32; 4]>, pub what: Shape }
/// Everything to draw, back to front.
#[derive(Clone, Debug)]
pub struct List { pub size: (u32, u32), pub back: Color, pub items: Vec<Item> }

/// A screen.
#[derive(Clone)]
pub struct Canvas { pub root: El, size: Rc<Cell<(u32, u32)>>, view: Rc<Cell<(f64, f64)>>, back: Rc<Cell<Color>>, /// Names of the model's parts that show this screen.
    pub places: Rc<RefCell<Vec<String>>> }
impl Canvas {
    pub fn new(size: (u32, u32), view: (f64, f64), fonts: Fonts) -> Self { let dirty = Rc::new(Cell::new(true)); Canvas { root: El::new(Kind::Group, "", Weak::new(), dirty, fonts), size: Rc::new(Cell::new(size)), view: Rc::new(Cell::new(view)), back: Rc::new(Cell::new(Color::TRANSPARENT)), places: Default::default() } }
    pub fn size(&self) -> (u32, u32) { self.size.get() }
    pub fn view(&self) -> (f64, f64) { self.view.get() }
    pub fn set_back(&self, c: &str) { if let Some(c) = colour(c) { self.back.set(c); self.root.touch() } }
    /// True when something changed since the last list.
    pub fn changed(&self) -> bool { self.root.0.dirty.get() }
    /// What to draw now, at `sharp` times the size the script asked for.
    pub fn list(&self, sharp: f32) -> List {
        self.root.0.dirty.set(false); let (s, v) = (self.size.get(), self.view.get()); let size = ((s.0 as f32 * sharp) as u32, (s.1 as f32 * sharp) as u32); let mut items = vec![];
        self.root.collect(Transform::from_scale(size.0 as f32 / v.0 as f32, size.1 as f32 / v.1 as f32), None, &mut items); List { size, back: self.back.get(), items }
    }
}

/// Turns drawing commands into an outline.
fn trace(cmds: &[u8], coords: &[f64]) -> Option<Arc<Path>> {
    let mut b = PathBuilder::new(); let mut at = 0; let (mut x, mut y, mut x0, mut y0) = (0.0f64, 0.0f64, 0.0f64, 0.0f64); let (mut cx, mut cy) = (0.0, 0.0); let mut last = 0; let mut open = false;
    for &c in cmds {
        let kind = c & !1; let rel = c & 1 == 1; let n = *TAKES.get(kind as usize / 2)?; let a = coords.get(at..at + n)?; at += n;
        let p = |i: usize| if rel { (x + a[i], y + a[i + 1]) } else { (a[i], a[i + 1]) };
        if kind != 0 && kind != 2 && !open { b.move_to(x as f32, y as f32); open = true }
        let (nx, ny) = match kind {
            0 => { b.close(); open = false; (x0, y0) }
            2 => { let p = p(0); b.move_to(p.0 as f32, p.1 as f32); (x0, y0) = p; open = true; p }
            4 => { let p = p(0); b.line_to(p.0 as f32, p.1 as f32); p }
            6 => { let q = if rel { x + a[0] } else { a[0] }; b.line_to(q as f32, y as f32); (q, y) }
            8 => { let q = if rel { y + a[0] } else { a[0] }; b.line_to(x as f32, q as f32); (x, q) }
            10 => { let (c, p) = (p(0), p(2)); b.quad_to(c.0 as f32, c.1 as f32, p.0 as f32, p.1 as f32); (cx, cy) = c; p }
            12 => { let (c, d, p) = (p(0), p(2), p(4)); b.cubic_to(c.0 as f32, c.1 as f32, d.0 as f32, d.1 as f32, p.0 as f32, p.1 as f32); (cx, cy) = d; p }
            14 => { let c = if matches!(last, 10 | 14) { (2.0 * x - cx, 2.0 * y - cy) } else { (x, y) }; let p = p(0); b.quad_to(c.0 as f32, c.1 as f32, p.0 as f32, p.1 as f32); (cx, cy) = c; p }
            16 => { let c = if matches!(last, 12 | 16) { (2.0 * x - cx, 2.0 * y - cy) } else { (x, y) }; let (d, p) = (p(0), p(2)); b.cubic_to(c.0 as f32, c.1 as f32, d.0 as f32, d.1 as f32, p.0 as f32, p.1 as f32); (cx, cy) = d; p }
            _ => { let p = p(3); arc(&mut b, (x, y), (a[0], a[1]), a[2], matches!(kind, 22 | 24), matches!(kind, 18 | 22), p); p }
        };
        (x, y) = (nx, ny); last = kind;
    }
    b.finish().map(Arc::new)
}
/// An elliptic arc as curves, after the SVG standard's implementation notes.
fn arc(b: &mut PathBuilder, (x0, y0): (f64, f64), (rx, ry): (f64, f64), turn: f64, large: bool, sweep: bool, (x, y): (f64, f64)) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs()); if rx < 1e-9 || ry < 1e-9 || (x0, y0) == (x, y) { b.line_to(x as f32, y as f32); return }
    let (s, c) = turn.to_radians().sin_cos(); let (dx, dy) = ((x0 - x) / 2.0, (y0 - y) / 2.0); let (px, py) = (c * dx + s * dy, -s * dx + c * dy);
    let over = (px / rx).powi(2) + (py / ry).powi(2); if over > 1.0 { rx *= over.sqrt(); ry *= over.sqrt() }
    let k = (((rx * ry).powi(2) - (rx * py).powi(2) - (ry * px).powi(2)) / ((rx * py).powi(2) + (ry * px).powi(2))).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (ux, uy) = (k * rx * py / ry, -k * ry * px / rx); let (mx, my) = (c * ux - s * uy + (x0 + x) / 2.0, s * ux + c * uy + (y0 + y) / 2.0);
    let from = ((py - uy) / ry).atan2((px - ux) / rx); let to = ((-py - uy) / ry).atan2((-px - ux) / rx); let mut sweep_by = to - from;
    if sweep && sweep_by < 0.0 { sweep_by += std::f64::consts::TAU } if !sweep && sweep_by > 0.0 { sweep_by -= std::f64::consts::TAU }
    let n = (sweep_by.abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0); let d = sweep_by / n; let h = 4.0 / 3.0 * (d / 4.0).tan();
    let put = |u: f64, v: f64| ((c * u * rx - s * v * ry + mx) as f32, (s * u * rx + c * v * ry + my) as f32);
    for i in 0..n as usize { let (a, e) = (from + d * i as f64, from + d * (i + 1) as f64); let (p, q, r) = (put(a.cos() - h * a.sin(), a.sin() + h * a.cos()), put(e.cos() + h * e.sin(), e.sin() - h * e.cos()), put(e.cos(), e.sin())); b.cubic_to(p.0, p.1, q.0, q.1, r.0, r.1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn screen() -> Canvas { Canvas::new((100, 100), (100.0, 100.0), Fonts::new(vec![])) }
    #[test]
    fn turns_about_its_own_middle() {
        let c = screen(); let p = c.root.add(Kind::Path, "needle"); p.rect(40.0, 10.0, 20.0, 40.0, None); p.update_centre(); p.reserve_turn(); assert_eq!(p.centre(), (50.0, 30.0));
        p.rotate(std::f64::consts::FRAC_PI_2); let b = p.bounds().unwrap(); for (a, b) in b.iter().zip([30.0, 20.0, 70.0, 40.0]) { assert!((a - b).abs() < 1e-3, "{b}") }
    }
    #[test]
    fn moves_after_it_turns() { let c = screen(); let p = c.root.add(Kind::Path, ""); p.rect(0.0, 0.0, 10.0, 10.0, None); p.rotate(std::f64::consts::PI); p.translate(50.0, 0.0); let b = p.bounds().unwrap(); assert!((b[0] - 40.0).abs() < 1e-3 && (b[2] - 50.0).abs() < 1e-3) }
    #[test]
    fn an_arc_is_round() { let c = screen(); let p = c.root.add(Kind::Path, ""); p.ellipse(20.0, 20.0, 50.0, 50.0); let b = p.bounds().unwrap(); for (a, b) in b.iter().zip([30.0, 30.0, 70.0, 70.0]) { assert!((a - b).abs() < 0.3, "{a} {b}") } }
    #[test]
    fn hidden_and_clipped_things_are_not_drawn() {
        let c = screen(); let g = c.root.add(Kind::Group, "g"); let p = g.add(Kind::Path, "p"); p.rect(0.0, 0.0, 100.0, 100.0, None); p.set("fill", "rgb(255,0,0)"); p.set("clip", "rect(10,60,50,20)");
        let mut painter = Painter::default(); let pixels = painter.paint(&c.list(1.0)); let at = |x: usize, y: usize| pixels[(y * 100 + x) * 4]; assert_eq!((at(30, 30), at(10, 30), at(30, 60), at(70, 30)), (255, 0, 0, 0));
        assert!(!c.changed()); g.show(false); assert!(c.changed()); assert!(c.list(1.0).items.is_empty());
    }
    #[test]
    fn reads_an_svg() {
        let c = screen(); c.root.svg(r##"<svg xmlns="http://www.w3.org/2000/svg"><defs><clipPath id="k"><rect x="0" y="0" width="5" height="5"/></clipPath></defs><g id="all" transform="translate(10,20)"><path id="a" style="fill:#00ff00;stroke:none" d="m 0,0 10,0 0,10 -10,0 z"/><path id="b" style="stroke:#ffffff;fill:none" d="M1-2L3.5.5 4e1-3"/></g><rect id="off" style="display:none" width="1" height="1"/></svg>"##, &|_, _, _| String::new()).unwrap();
        assert_eq!(c.root.find("a").unwrap().bounds().unwrap(), [0.0, 0.0, 10.0, 10.0]); assert_eq!(c.root.find("all").unwrap().bounds().unwrap(), [10.0, 17.0, 50.0, 30.0]); assert!(c.root.find("off").is_none());
    }
}
