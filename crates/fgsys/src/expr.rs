//! Conditions and expressions as FlightGear XML writes them. Rules, animations and click actions all share these.
use fdm::{Kind, Node, Props};

#[derive(Clone, Debug)]
pub enum Expr {
    Const(f64), Prop(Node), Table(Box<Expr>, Vec<(f64, f64)>), One(fn(f64) -> f64, Box<Expr>), Many(Fold, Vec<Expr>), Clip(Box<Expr>, f64, f64),
}
#[derive(Clone, Copy, Debug)]
pub enum Fold { Sum, Diff, Prod, Div, Mod, Min, Max, Pow, Atan2 }
/// Linear interpolation, held flat past both ends.
pub fn lookup(t: &[(f64, f64)], x: f64) -> f64 {
    let Some(&(x0, y0)) = t.first() else { return 0.0 }; if x <= x0 { return y0 }
    for w in t.windows(2) { let ((a, ya), (b, yb)) = (w[0], w[1]); if x <= b { return if b > a { ya + (yb - ya) * (x - a) / (b - a) } else { yb } } }
    t[t.len() - 1].1
}
/// Reads `<entry><ind/><dep/></entry>` pairs, which some files list from high to low.
pub fn table(n: &Node) -> Vec<(f64, f64)> { let mut t: Vec<_> = n.children_named("entry").iter().map(|e| (e.child("ind").get(), e.child("dep").get())).collect(); t.sort_by(|a, b| a.0.total_cmp(&b.0)); t }
impl Expr {
    /// Reads the expression a node itself stands for, such as `<sum>…</sum>`.
    pub fn read(p: &Props, n: &Node) -> Result<Self, String> {
        let kids = || -> Result<Vec<Expr>, String> { n.children().iter().map(|c| Self::read(p, c)).collect() };
        let one = |f: fn(f64) -> f64| -> Result<Expr, String> { Ok(Expr::One(f, Box::new(kids()?.into_iter().next().ok_or_else(|| format!("<{}> is empty", n.name()))?))) };
        let many = |f| -> Result<Expr, String> { Ok(Expr::Many(f, kids()?)) };
        Ok(match n.name().as_str() {
            "value" => Expr::Const(n.get()), "property" | "prop" => Expr::Prop(p.node(n.str().trim())), "expression" => Self::first(p, n)?,
            "sum" => many(Fold::Sum)?, "dif" | "difference" => many(Fold::Diff)?, "prod" | "product" => many(Fold::Prod)?, "div" => many(Fold::Div)?, "mod" => many(Fold::Mod)?, "min" => many(Fold::Min)?, "max" => many(Fold::Max)?, "pow" => many(Fold::Pow)?, "atan2" => many(Fold::Atan2)?,
            "abs" | "fabs" => one(f64::abs)?, "sqr" => one(|x| x * x)?, "sqrt" => one(f64::sqrt)?, "floor" => one(f64::floor)?, "ceil" => one(f64::ceil)?, "exp" => one(f64::exp)?, "log" => one(f64::ln)?, "log10" => one(f64::log10)?,
            "sin" => one(f64::sin)?, "cos" => one(f64::cos)?, "tan" => one(f64::tan)?, "asin" => one(f64::asin)?, "acos" => one(f64::acos)?, "atan" => one(f64::atan)?, "deg2rad" => one(f64::to_radians)?, "rad2deg" => one(f64::to_degrees)?,
            "table" | "interpolate" | "interpolation" => { let input = n.children().into_iter().find(|c| c.name() != "entry").ok_or("table without an input")?; Expr::Table(Box::new(Self::read(p, &input)?), table(n)) }
            "clip" => { let input = n.children().into_iter().find(|c| !c.name().starts_with("clip")).ok_or("clip without an input")?; Expr::Clip(Box::new(Self::read(p, &input)?), n.find("clipMin").map_or(f64::NEG_INFINITY, |n| n.get()), n.find("clipMax").map_or(f64::INFINITY, |n| n.get())) }
            t => return Err(format!("unknown expression <{t}>")),
        })
    }
    /// Reads the first child, as `<expression>` wrappers want.
    pub fn first(p: &Props, n: &Node) -> Result<Self, String> { let c = n.children().into_iter().next().ok_or_else(|| format!("<{}> is empty", n.name()))?; Self::read(p, &c) }
    pub fn get(&self) -> f64 {
        match self {
            Expr::Const(v) => *v, Expr::Prop(n) => n.get(), Expr::One(f, e) => f(e.get()), Expr::Table(e, t) => lookup(t, e.get()), Expr::Clip(e, a, b) => e.get().max(*a).min(*b),
            Expr::Many(f, v) => { let mut i = v.iter().map(Expr::get); let Some(a) = i.next() else { return 0.0 }; match f { Fold::Sum => i.fold(a, |a, b| a + b), Fold::Diff => i.fold(a, |a, b| a - b), Fold::Prod => i.fold(a, |a, b| a * b), Fold::Div => i.fold(a, |a, b| if b == 0.0 { 0.0 } else { a / b }), Fold::Mod => i.fold(a, |a, b| if b == 0.0 { 0.0 } else { a % b }), Fold::Min => i.fold(a, f64::min), Fold::Max => i.fold(a, f64::max), Fold::Pow => i.fold(a, f64::powf), Fold::Atan2 => i.fold(a, f64::atan2) } }
        }
    }
}

#[derive(Clone, Debug)]
enum Side { Prop(Node), Expr(Expr) }
impl Side {
    fn read(p: &Props, n: &Node) -> Result<Self, String> { Ok(match n.name().as_str() { "property" => Side::Prop(p.node(n.str().trim())), "value" => Side::Prop(n.clone()), _ => Side::Expr(Expr::read(p, n)?) }) }
    fn kind(&self) -> Kind { match self { Side::Prop(n) => n.kind(), Side::Expr(_) => Kind::Number } }
    fn num(&self) -> f64 { match self { Side::Prop(n) => n.get(), Side::Expr(e) => e.get() } }
    fn bool(&self) -> bool { match self { Side::Prop(n) => n.bool(), Side::Expr(e) => e.get() != 0.0 } }
    fn text(&self) -> String { match self { Side::Prop(n) => n.str(), Side::Expr(e) => e.get().to_string() } }
}
#[derive(Clone, Copy, Debug)]
enum Cmp { Lt, Gt, Eq }
#[derive(Clone, Debug)]
pub enum Cond { Always, Never, Prop(Node), Not(Box<Cond>), All(Vec<Cond>), Any(Vec<Cond>), Cmp { how: Cmp2, a: Side2, b: Side2 } }
// Kept private to this module: the outside world only builds and tests conditions.
#[derive(Clone, Debug)] pub struct Cmp2(Cmp, bool);
#[derive(Clone, Debug)] pub struct Side2(Side);
impl Cond {
    /// Reads a wrapper such as `<condition>`: every child must hold.
    pub fn read(p: &Props, n: &Node) -> Result<Self, String> { let mut v = n.children().iter().map(|c| Self::item(p, c)).collect::<Result<Vec<_>, _>>()?; Ok(match v.len() { 0 => Cond::Always, 1 => v.pop().unwrap(), _ => Cond::All(v) }) }
    /// The `<condition>` child of `n`, or always true when there is none.
    pub fn of(p: &Props, n: &Node) -> Result<Self, String> { n.find("condition").map_or(Ok(Cond::Always), |c| Self::read(p, &c)) }
    fn item(p: &Props, n: &Node) -> Result<Self, String> {
        let kids = || -> Result<Vec<Cond>, String> { n.children().iter().map(|c| Self::item(p, c)).collect() };
        let cmp = |c, neg| -> Result<Cond, String> { let k = n.children(); if k.len() < 2 { return Err(format!("<{}> needs two sides", n.name())) } Ok(Cond::Cmp { how: Cmp2(c, neg), a: Side2(Side::read(p, &k[0])?), b: Side2(Side::read(p, &k[1])?) }) };
        Ok(match n.name().as_str() {
            "property" => Cond::Prop(p.node(n.str().trim())), "value" => Cond::Prop(n.clone()), "not" => Cond::Not(Box::new(Self::read(p, n)?)), "and" => Cond::All(kids()?), "or" => Cond::Any(kids()?), "true" => Cond::Always, "false" => Cond::Never,
            "less-than" => cmp(Cmp::Lt, false)?, "greater-than" => cmp(Cmp::Gt, false)?, "equals" => cmp(Cmp::Eq, false)?, "not-equals" | "not-equal" => cmp(Cmp::Eq, true)?, "less-than-equals" => cmp(Cmp::Gt, true)?, "greater-than-equals" => cmp(Cmp::Lt, true)?,
            t => return Err(format!("unknown condition <{t}>")),
        })
    }
    pub fn test(&self) -> bool {
        match self {
            Cond::Always => true, Cond::Never => false, Cond::Prop(n) => n.bool(), Cond::Not(c) => !c.test(), Cond::All(v) => v.iter().all(Cond::test), Cond::Any(v) => v.iter().any(Cond::test),
            // The left side's type decides how the two are compared.
            Cond::Cmp { how: Cmp2(c, neg), a: Side2(a), b: Side2(b) } => { let o = match a.kind() { Kind::Bool => a.bool().partial_cmp(&b.bool()), Kind::Int => (a.num() as i64).partial_cmp(&(b.num() as i64)), Kind::Number => a.num().partial_cmp(&b.num()), _ => a.text().partial_cmp(&b.text()) }; use std::cmp::Ordering::*; neg ^ match c { Cmp::Lt => o == Some(Less), Cmp::Gt => o == Some(Greater), Cmp::Eq => o == Some(Equal) } }
        }
    }
}

/// A number that may be a constant, a property or an expression, with optional scale, offset, limits and condition.
#[derive(Clone, Debug)]
pub struct Input { cond: Cond, from: Expr, scale: Option<Box<Input>>, offset: Option<Box<Input>>, min: Option<Box<Input>>, max: Option<Box<Input>>, abs: bool, period: Option<(f64, f64)> }
impl Input {
    pub fn read(p: &Props, n: &Node) -> Result<Self, String> {
        let sub = |k: &str| -> Result<Option<Box<Input>>, String> { n.find(k).map(|c| Self::read(p, &c).map(Box::new)).transpose() };
        let (scale, offset, value) = (sub("scale")?, sub("offset")?, n.find("value").map(|v| v.get()));
        let from = if let Some(e) = n.find("expression") { Expr::first(p, &e)? }
            else if let Some(q) = n.find("property").or_else(|| n.find("prop")) {
                let node = p.node(q.str().trim());
                // A property given together with a value starts out at that value.
                if let Some(v) = value { let s = scale.as_ref().map_or(1.0, |s| s.get()); node.set(if s != 0.0 { (v - offset.as_ref().map_or(0.0, |o| o.get())) / s } else { 0.0 }) } Expr::Prop(node)
            } else if let Some(v) = value { Expr::Const(v) } else { let t = n.str(); let t = t.trim(); match t.parse() { Ok(v) => Expr::Const(v), Err(_) if t.is_empty() => Expr::Const(0.0), Err(_) => Expr::Prop(p.node(t)) } };
        Ok(Self { cond: Cond::of(p, n)?, from, scale, offset, min: sub("min")?, max: sub("max")?, abs: n.find("abs").is_some_and(|a| a.bool()), period: period(n) })
    }
    pub fn get(&self) -> f64 {
        let mut v = self.from.get(); if let Some(s) = &self.scale { v *= s.get() } if let Some(o) = &self.offset { v += o.get() } if let Some(m) = &self.min { v = v.max(m.get()) } if let Some(m) = &self.max { v = v.min(m.get()) }
        if let Some((a, b)) = self.period { v = wrap(v, a, b) } if self.abs { v.abs() } else { v }
    }
}
pub fn period(n: &Node) -> Option<(f64, f64)> { n.find("period").map(|q| (q.find("min").map_or(0.0, |n| n.get()), q.find("max").map_or(0.0, |n| n.get()))) }
pub fn wrap(v: f64, a: f64, b: f64) -> f64 { let w = b - a; if w <= 0.0 { v } else { (v - a).rem_euclid(w) + a } }
/// Inputs in order; the first whose condition holds is the one in use.
#[derive(Clone, Debug, Default)]
pub struct Inputs(pub Vec<Input>);
impl Inputs {
    pub fn read(p: &Props, n: &Node, name: &str) -> Result<Self, String> { Ok(Self(n.children_named(name).iter().map(|c| Input::read(p, c)).collect::<Result<_, _>>()?)) }
    pub fn get(&self, default: f64) -> f64 { self.0.iter().find(|i| i.cond.test()).map_or(default, Input::get) }
}
