//! What each animation does to the things under it, following SimGear. Everything here is already in body axes.
use crate::Material;
use fdm::{Node, Props};
use fgsys::expr::{Cond, Expr, lookup, table};
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3, Vec3A};
use std::path::{Path, PathBuf};

/// An animated number.
#[derive(Clone)]
pub(crate) enum Value {
    /// `<interpolation>`: the property looked up in a table, with nothing else applied.
    Table(Expr, Vec<(f64, f64)>),
    Expr(Expr),
    Linear { from: Expr, factor: Expr, offset: Expr, min: f64, max: f64 },
}
impl Value {
    pub fn get(&self) -> f64 {
        let v = match self {
            Value::Table(e, t) => lookup(t, e.get()),
            Value::Expr(e) => e.get(),
            Value::Linear { from, factor, offset, min, max } => (from.get() * factor.get() + offset.get()).min(*max).max(*min),
        };
        if v.is_finite() { v } else { 0.0 }
    }
}

/// Reads a number written either as a constant or, under `*-prop`, as a property.
fn number(props: &Props, cfg: &Node, name: &str, default: f64) -> Expr {
    match cfg.find(&format!("{name}-prop")) {
        Some(p) => Expr::Prop(props.node(p.str().trim())),
        None => Expr::Const(cfg.find(name).map_or(default, |n| n.get())),
    }
}
fn expression(props: &Props, cfg: &Node, problems: &mut Vec<String>) -> Option<Expr> {
    let e = cfg.find("expression")?;
    match Expr::first(props, &e) { Ok(e) => Some(e), Err(e) => { problems.push(format!("expression: {e}")); Some(Expr::Const(0.0)) } }
}
/// The input of an animation: its expression, its property, or the fixed starting position.
fn input(props: &Props, cfg: &Node, suffix: &str) -> Expr {
    match cfg.find("property") {
        Some(p) if !p.str().trim().is_empty() => Expr::Prop(props.node(p.str().trim())),
        _ => Expr::Const(cfg.find(&format!("starting-position{suffix}")).map_or(0.0, |n| n.get())),
    }
}
fn interpolation(cfg: &Node) -> Option<Vec<(f64, f64)>> { cfg.find("interpolation").map(|n| table(&n)).filter(|t| !t.is_empty()) }

/// The value of a rotate, translate, spin or similar animation; `suffix` is "-deg", "-m" or "".
pub(crate) fn value(props: &Props, cfg: &Node, suffix: &str, problems: &mut Vec<String>) -> Value {
    if let Some(e) = expression(props, cfg, problems) { return Value::Expr(e) }
    let from = input(props, cfg, suffix);
    if let Some(t) = interpolation(cfg) { return Value::Table(from, t) }
    let limit = |name: &str, default: f64| cfg.find(&format!("{name}{suffix}")).map_or(default, |n| n.get());
    let offset = cfg.find(&format!("offset{suffix}")).map_or_else(|| number(props, cfg, "offset", 0.0), |n| Expr::Const(n.get()));
    Value::Linear { from, factor: number(props, cfg, "factor", 1.0), offset, min: limit("min", f64::NEG_INFINITY), max: limit("max", f64::INFINITY) }
}
/// The three values of a scale animation, in model axes.
pub(crate) fn scale_values(props: &Props, cfg: &Node, problems: &mut Vec<String>) -> [Value; 3] {
    let shared = expression(props, cfg, problems);
    ["x", "y", "z"].map(|k| {
        if let Some(e) = &shared { return Value::Expr(e.clone()) }
        let from = input(props, cfg, "");
        if let Some(t) = interpolation(cfg) { return Value::Table(from, t) }
        let offset = number(props, cfg, &format!("{k}-offset"), cfg.find("offset").map_or(if cfg.find("property").is_some() { 0.0 } else { 1.0 }, |n| n.get()));
        let factor = number(props, cfg, &format!("{k}-factor"), cfg.find("factor").map_or(1.0, |n| n.get()));
        let min = cfg.find(&format!("{k}-min")).map_or(0.0, |n| n.get());
        let max = cfg.find(&format!("{k}-max")).map_or(f64::INFINITY, |n| n.get());
        Value::Linear { from, factor, offset, min, max }
    })
}

#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) struct Paint {
    pub diffuse: [Option<f32>; 3], pub ambient: [Option<f32>; 3], pub emission: [Option<f32>; 3], pub specular: [Option<f32>; 3],
    pub shininess: Option<f32>, pub alpha: Option<f32>, pub texture: Option<usize>, pub cutout: Option<f32>,
}
impl Paint {
    /// Fills what an outer animation has not already decided.
    pub fn under(&mut self, inner: &Paint) {
        let channels = [(&mut self.diffuse, inner.diffuse), (&mut self.ambient, inner.ambient), (&mut self.emission, inner.emission), (&mut self.specular, inner.specular)];
        for (outer, inner) in channels { for i in 0..3 { outer[i] = outer[i].or(inner[i]) } }
        self.shininess = self.shininess.or(inner.shininess);
        self.alpha = self.alpha.or(inner.alpha);
        self.texture = self.texture.or(inner.texture);
        self.cutout = self.cutout.or(inner.cutout);
    }
    pub fn apply(&self, m: &mut Material) {
        for (to, from) in [(&mut m.diffuse, self.diffuse), (&mut m.ambient, self.ambient), (&mut m.emission, self.emission), (&mut m.specular, self.specular)] {
            for i in 0..3 { if let Some(v) = from[i] { to[i] = v } }
        }
        if let Some(v) = self.shininess { m.shininess = v }
        if let Some(v) = self.alpha { m.alpha = v }
        if let Some(v) = self.texture { m.texture = Some(v) }
        if let Some(v) = self.cutout { m.cutout = Some(v) }
    }
}

/// A colour group of a material animation: channels below zero are left alone.
#[derive(Clone)]
pub(crate) struct Colour { pub rgb: [Expr; 3], pub factor: Expr, pub offset: Expr }
impl Colour {
    fn get(&self) -> [Option<f32>; 3] {
        let (f, o) = (self.factor.get(), self.offset.get());
        std::array::from_fn(|i| { let c = self.rgb[i].get(); (c >= 0.0).then(|| (c * f + o).clamp(0.0, 1.0) as f32) })
    }
}
/// A texture named by a property, looked up in `dir` as it changes.
#[derive(Clone)]
pub(crate) struct Swap { pub from: Node, pub dir: PathBuf, pub seen: Option<(String, Option<usize>)> }

#[derive(Clone)]
pub(crate) struct Painter {
    pub cond: Cond,
    /// Diffuse, ambient, emission, specular.
    pub colours: [Option<Colour>; 4],
    pub shininess: Option<(Expr, Expr, Expr)>,
    /// Alpha, factor, offset, minimum, maximum.
    pub alpha: Option<(Expr, Expr, Expr, f64, f64)>,
    pub texture: Option<usize>,
    pub swap: Option<Swap>,
    pub threshold: Option<Expr>,
}
impl Painter {
    /// `dir` is where the model keeps its textures.
    pub fn read(props: &Props, cfg: &Node, dir: &Path) -> Self {
        let base = cfg.find("property-base").map_or(String::new(), |n| n.str().trim().to_string());
        let property = |n: &Node| {
            let path = n.str();
            let path = path.trim();
            props.node(&if base.is_empty() { path.to_string() } else { format!("{}/{path}", base.trim_end_matches('/')) })
        };
        // `name` as written, or followed from `name-prop`.
        let value = |at: Option<&Node>, name: &str, default: f64| match at.and_then(|a| a.find(&format!("{name}-prop"))) {
            Some(p) => Expr::Prop(property(&p)),
            None => Expr::Const(at.and_then(|a| a.find(name)).map_or(default, |n| n.get())),
        };
        let colours = ["diffuse", "ambient", "emission", "specular"].map(|group| {
            let g = cfg.find(group)?;
            let rgb = ["red", "green", "blue"].map(|c| value(Some(&g), c, -1.0));
            let used = rgb.iter().any(|e| !matches!(e, Expr::Const(v) if *v < 0.0));
            used.then(|| Colour { rgb, factor: value(Some(&g), "factor", 1.0), offset: value(Some(&g), "offset", 0.0) })
        });
        let shininess = (cfg.find("shininess").is_some() || cfg.find("shininess-prop").is_some())
            .then(|| (value(Some(cfg), "shininess", -1.0), value(Some(cfg), "factor", 1.0), value(Some(cfg), "offset", 0.0)));
        let alpha = cfg.find("transparency").map(|t| {
            let limit = |k: &str, d: f64| t.find(k).map_or(d, |n| n.get());
            (value(Some(&t), "alpha", 1.0), value(Some(&t), "factor", 1.0), value(Some(&t), "offset", 0.0), limit("min", 0.0), limit("max", 1.0))
        });
        let threshold = (cfg.find("threshold").is_some() || cfg.find("threshold-prop").is_some()).then(|| value(Some(cfg), "threshold", 0.0));
        let swap = cfg.find("texture-prop").map(|p| Swap { from: property(&p), dir: dir.into(), seen: None });
        Self { cond: Cond::of(props, cfg).unwrap_or(Cond::Always), colours, shininess, alpha, texture: None, swap, threshold }
    }
    pub fn is_live(&self) -> bool {
        let fixed = |e: &Expr| matches!(e, Expr::Const(_));
        !(matches!(self.cond, Cond::Always) && self.swap.is_none() && self.threshold.as_ref().is_none_or(fixed)
            && self.colours.iter().flatten().all(|c| c.rgb.iter().all(fixed) && fixed(&c.factor) && fixed(&c.offset))
            && self.shininess.as_ref().is_none_or(|s| fixed(&s.0) && fixed(&s.1) && fixed(&s.2))
            && self.alpha.as_ref().is_none_or(|a| fixed(&a.0) && fixed(&a.1) && fixed(&a.2)))
    }
    fn get(&self, swapped: Option<usize>) -> Paint {
        if !self.cond.test() { return Paint::default() }
        let c = |i: usize| self.colours[i].as_ref().map_or([None; 3], Colour::get);
        Paint {
            diffuse: c(0), ambient: c(1), emission: c(2), specular: c(3),
            shininess: self.shininess.as_ref().and_then(|(v, f, o)| { let v = v.get(); (v >= 0.0).then(|| (v * f.get() + o.get()).clamp(0.0, 128.0) as f32) }),
            alpha: self.alpha.as_ref().map(|(a, f, o, min, max)| (a.get() * f.get() + o.get()).min(*max).max(*min) as f32),
            texture: swapped.or(self.texture),
            cutout: self.threshold.as_ref().map(|t| t.get() as f32),
        }
    }
}

/// How a texture animation moves texture coordinates: along a direction, or round a point.
#[derive(Clone)]
pub(crate) enum TexMove { Shift(Vec2), Turn(Vec2) }
/// One move. The input is stepped before it is scaled, so that a digit drum stops on whole digits.
#[derive(Clone)]
pub(crate) struct TexStep { from: Expr, table: Option<Vec<(f64, f64)>>, bias: f64, step: f64, scroll: f64, offset: f64, factor: f64, min: f64, max: f64, how: TexMove }
/// Holds on each step, rolling over in the last `scroll` of it, like an odometer drum.
fn stepped(v: f64, step: f64, scroll: f64) -> f64 {
    if step <= 0.0 { return v }
    let a = v.abs();
    let mut n = (a / step).floor();
    let rest = a - n * step;
    if scroll > 0.0 && rest > step - scroll { n += (rest - (step - scroll)) / scroll }
    v.signum() * n * step
}
impl TexStep {
    pub fn read(props: &Props, cfg: &Node, turn: bool) -> Self {
        let n = |k: &str, d: f64| cfg.find(k).map_or(d, |n| n.get());
        let at = |k: &str| Vec2::new(n(&format!("{k}/x"), 0.0) as f32, n(&format!("{k}/y"), 0.0) as f32);
        // Turning about an axis that points away from the viewer goes the other way.
        let (how, sign, offset) = if turn { (TexMove::Turn(at("center")), if n("axis/z", 1.0) < 0.0 { -1.0 } else { 1.0 }, n("offset-deg", n("offset", 0.0))) } else { (TexMove::Shift(at("axis").normalize_or_zero()), 1.0, n("offset", 0.0)) };
        Self { from: input(props, cfg, ""), table: interpolation(cfg), bias: n("bias", 0.0), step: n("step", 0.0), scroll: n("scroll", 0.0), offset, factor: n("factor", 1.0) * sign, min: n("min", f64::NEG_INFINITY), max: n("max", f64::INFINITY), how }
    }
    /// The move in FlightGear's texture space, which starts at the bottom left.
    fn matrix(&self) -> Mat3 {
        let v = self.from.get();
        let v = stepped(self.table.as_ref().map_or(v, |t| lookup(t, v)) + self.bias, self.step, self.scroll);
        let v = ((v + self.offset) * self.factor).max(self.min).min(self.max) as f32;
        match self.how {
            TexMove::Shift(axis) => Mat3::from_translation(axis * v),
            TexMove::Turn(centre) => Mat3::from_translation(centre) * Mat3::from_angle(v.to_radians()) * Mat3::from_translation(-centre),
        }
    }
}
/// The same move for coordinates that start at the top left.
pub(crate) fn top_left(m: Mat3) -> Mat3 {
    let flip = Mat3::from_cols(Vec3::X, -Vec3::Y, Vec3::new(0.0, 1.0, 1.0));
    flip * m * flip
}

#[derive(Clone)]
pub(crate) enum Kind {
    /// A fixed placement, such as `<offsets>`.
    Fixed(Affine3A),
    Rotate { value: Value, centre: Vec3, axis: Vec3 },
    Translate { value: Value, axis: Vec3 },
    Scale { values: Box<[Value; 3]>, centre: Vec3 },
    Spin { rpm: Value, centre: Vec3, axis: Vec3, angle: f64 },
    DistScale { value: Value, centre: Vec3, min: f32, max: f32 },
    Flash { centre: Vec3, axis: Vec3, power: f32, factor: f32, offset: f32, min: f32, max: f32, both: bool },
    Billboard { centre: Vec3, spherical: bool },
    /// Shown only while the camera's distance is within limits.
    Range { centre: Vec3, min: Expr, max: Expr },
    Select,
    /// Never drawn, but it can still be clicked.
    Hidden,
    NoShadow,
    Tex(Vec<TexStep>),
    Paint(Box<Painter>),
    Cutout(f32),
    Blend(Value),
    /// One of the two bars of a folding strut.
    Strut(Box<Strut>),
}
/// Two bars with an elbow between a fixed `root` and a `tip` that sits on something else that moves. All as drawn in the model.
#[derive(Clone)]
pub(crate) struct Strut { pub root: Vec3, pub elbow: Vec3, pub tip: Vec3, pub axis: Vec3, /// The bar from the elbow to the tip.
    pub second: bool, /// While loading an item, then the joint that carries the tip.
    pub on: usize, /// Where the tip is now, as the bar's own surroundings see it.
    pub now: Vec3 }
impl Strut {
    fn place(&self) -> Affine3A {
        let flat = |v: Vec3| v - self.axis * v.dot(self.axis); let turn = |a: Vec3, b: Vec3| self.axis.dot(a.cross(b)).atan2(a.dot(b));
        // A single bar only points at its target.
        if self.elbow == self.tip { return about(self.root, Affine3A::from_quat(Quat::from_axis_angle(self.axis, turn(flat(self.tip - self.root), flat(self.now - self.root))))) }
        let (one, two, to) = (flat(self.elbow - self.root), flat(self.tip - self.elbow), flat(self.now - self.root)); let (a, b) = (one.length(), two.length());
        let d = to.length().clamp((a - b).abs() + 1e-4, a + b - 1e-4); let corner = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0).acos();
        // It keeps bending to the side it was drawn bent to.
        let first = turn(one, to) - corner * turn(one, two).signum(); let first_turn = Quat::from_axis_angle(self.axis, first); let elbow = self.root + first_turn * (self.elbow - self.root);
        if !self.second { return about(self.root, Affine3A::from_quat(first_turn)) }
        Affine3A::from_translation(elbow) * Affine3A::from_axis_angle(self.axis, turn(two, flat(self.now - elbow))) * Affine3A::from_translation(-self.elbow)
    }
}

/// What a joint adds to everything below it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct State {
    pub place: Affine3A, pub visible: bool, pub hidden: bool, /// In top-left texture coordinates.
    pub uv: Mat3, pub paint: Paint, pub no_shadow: bool,
}
impl Default for State {
    fn default() -> Self { Self { place: Affine3A::IDENTITY, visible: true, hidden: false, uv: Mat3::IDENTITY, paint: Paint::default(), no_shadow: false } }
}

#[derive(Clone)]
pub(crate) struct Op { pub cond: Cond, pub kind: Kind, /// What it last did, kept while its condition is false.
    pub now: State }
pub(crate) struct View { pub dt: f64, /// Camera in the joint's parent axes.
    pub eye: Vec3 }

fn about(centre: Vec3, m: Affine3A) -> Affine3A { Affine3A::from_translation(centre) * m * Affine3A::from_translation(-centre) }
fn turn_about(centre: Vec3, axis: Vec3, degrees: f64) -> Affine3A {
    about(centre, Affine3A::from_quat(Quat::from_axis_angle(axis, (degrees % 360.0).to_radians() as f32)))
}

impl Op {
    pub fn new(cond: Cond, kind: Kind) -> Self { Self { cond, kind, now: State::default() } }

    /// Whether it depends on where the camera is, so its parent's place matters too.
    pub fn needs_eye(&self) -> bool { matches!(self.kind, Kind::DistScale { .. } | Kind::Flash { .. } | Kind::Billboard { .. } | Kind::Range { .. }) }

    /// Works out the state for this moment; true if it differs from the last one.
    pub fn update(&mut self, view: &View, swapped: Option<usize>) -> bool {
        let before = self.now;
        let holds = self.cond.test();
        let s = &mut self.now;
        match &mut self.kind {
            Kind::Fixed(m) => s.place = *m,
            Kind::Rotate { value, centre, axis } => if holds { s.place = turn_about(*centre, *axis, value.get()) },
            Kind::Translate { value, axis } => if holds { s.place = Affine3A::from_translation(*axis * value.get() as f32) },
            Kind::Scale { values, centre } => if holds {
                let v = [values[0].get() as f32, values[1].get() as f32, values[2].get() as f32];
                // A zero scale would leave nothing to turn normals by.
                let scale = Vec3::new(v[1], v[2], v[0]).map(|c| if c.abs() < 1e-6 { 1e-6 } else { c });
                s.place = about(*centre, Affine3A::from_scale(scale));
            },
            Kind::Spin { rpm, centre, axis, angle } => if holds {
                *angle = (*angle + rpm.get() * 6.0 * view.dt) % 360.0;
                s.place = turn_about(*centre, *axis, *angle);
            },
            Kind::DistScale { value, centre, min, max } => if holds {
                let d = centre.distance(view.eye);
                let size = match value {
                    Value::Table(_, t) => lookup(t, d as f64) as f32,
                    Value::Linear { factor, offset, .. } => d * factor.get() as f32 + offset.get() as f32,
                    Value::Expr(e) => e.get() as f32,
                };
                s.place = about(*centre, Affine3A::from_scale(Vec3::splat(size.clamp(*min, *max))));
            },
            Kind::Flash { centre, axis, power, factor, offset, min, max, both } => if holds {
                let cos = (view.eye - *centre).normalize_or_zero().dot(*axis);
                let cos = if *both { cos.abs() } else { cos.max(0.0) };
                let size = if cos > 0.0 { *factor * cos.powf(*power) + *offset } else { 0.0 };
                s.place = about(*centre, Affine3A::from_scale(Vec3::splat(size.clamp(*min, *max).max(1e-6))));
            },
            Kind::Billboard { centre, spherical } => if holds {
                let mut to = view.eye - *centre;
                if !*spherical { to.y = 0.0 }
                let back = to.normalize_or(Vec3::Z);
                let right = Vec3::Y.cross(back).normalize_or(Vec3::X);
                // FlightGear's billboards face the camera with their model-x side, which is body z.
                s.place = about(*centre, Affine3A::from_mat3(Mat3::from_cols(right, back.cross(right), back)));
            },
            Kind::Range { centre, min, max } => {
                let d = centre.distance(view.eye) as f64;
                s.visible = !holds || (d >= min.get() && d < max.get());
            }
            Kind::Select => s.visible = holds,
            Kind::Hidden => s.hidden = true,
            Kind::NoShadow => s.no_shadow = holds,
            Kind::Tex(steps) => if holds { s.uv = top_left(steps.iter().fold(Mat3::IDENTITY, |m, t| m * t.matrix())) },
            Kind::Paint(p) => s.paint = p.get(swapped),
            Kind::Cutout(t) => s.paint.cutout = holds.then_some(*t),
            Kind::Strut(b) => s.place = b.place(),
            Kind::Blend(v) => if holds { s.paint.alpha = Some((1.0 - v.get()).clamp(0.0, 1.0) as f32) },
        }
        before != self.now
    }
}

/// Puts a joint's own state on top of its parent's.
pub(crate) fn join(parent: &State, own: &State, is_tex: bool) -> State {
    let mut paint = parent.paint;
    paint.under(&own.paint);
    State {
        place: parent.place * own.place,
        visible: parent.visible && own.visible,
        hidden: parent.hidden || own.hidden,
        uv: if is_tex { own.uv } else { parent.uv },
        paint,
        no_shadow: parent.no_shadow || own.no_shadow,
    }
}

/// The camera as a joint's parent sees it.
pub(crate) fn eye_in(parent: &Affine3A, eye: Vec3) -> Vec3 {
    if parent.matrix3.determinant().abs() < 1e-9 { return eye }
    Vec3::from(parent.inverse().transform_point3a(Vec3A::from(eye)))
}
