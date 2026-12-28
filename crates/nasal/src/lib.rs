//! A Nasal interpreter: runs the scripts that ship with FlightGear aircraft against the property tree.
//!
//! Property listeners are polled once per `tick` instead of firing inside `setprop`, which keeps scripts re-entrant.
mod builtins;
mod parse;
mod screens;
use fdm::{Kind, Node, Props, plist::Paths};
use parse::{Bin, Expr, FuncDef, Parser, SliceItem};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, path::Path, rc::Rc};

pub type Hash = Rc<RefCell<HashMap<Rc<str>, Val, std::hash::BuildHasherDefault<Quick>>>>;
/// A plain, fast hash for names in scripts.
#[derive(Default)] pub struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 { self.0 ^ (self.0 >> 32) }
    fn write(&mut self, b: &[u8]) { let mut w = b.chunks_exact(8); for c in &mut w { self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(c.try_into().unwrap())).wrapping_mul(0x517C_C1B7_2722_0A95) } let mut last = [0u8; 8]; let r = w.remainder(); last[..r.len()].copy_from_slice(r); self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(last)).wrapping_mul(0x517C_C1B7_2722_0A95) }
}
type NativeFn = Box<dyn Fn(&Nasal, &Val, &[Val]) -> Result<Val, String>>;
#[derive(Clone, Default)]
pub enum Val { #[default] Nil, Num(f64), Str(Rc<str>), Vec(Rc<RefCell<Vec<Val>>>), Hash(Hash), Func(Rc<Closure>), Native(Rc<NativeFn>), Node(Node), Obj(Rc<dyn Obj>) }
/// Something made in Rust that scripts call by name. They may also hang values of their own on it, kept in `vars`.
pub trait Obj: AsAny { fn call(&self, vm: &Nasal, me: &Val, name: &str, args: &[Val]) -> Result<Val, String>; fn vars(&self) -> &Hash; fn kind(&self) -> &'static str; fn id(&self) -> usize; /// Called after a script has hung a value on it.
    fn stored(&self, _: &Nasal, _: &Val, _: &str) -> Result<(), String> { Ok(()) } }
pub trait AsAny { fn whole(&self) -> &dyn std::any::Any; }
impl<T: 'static> AsAny for T { fn whole(&self) -> &dyn std::any::Any { self } }
pub struct Closure { def: Rc<FuncDef>, scope: Rc<Scope> }
pub struct Scope { vars: Hash, up: Option<Rc<Scope>> }
enum Flow { Break, Continue, Return(Val), Err(String) }
impl From<String> for Flow { fn from(s: String) -> Self { Flow::Err(s) } }
type Ev = Result<Val, Flow>;

pub(crate) fn num_str(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e15 { return format!("{}", n as i64) }
    // Six significant digits, as C's %g prints them.
    let digits = (5 - n.abs().log10().floor() as i32).clamp(0, 17) as usize; let s = format!("{n:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}
pub(crate) fn parse_num(s: &str) -> Option<f64> { let t = s.trim(); if t.is_empty() || t.starts_with(['i', 'n', 'I', 'N']) { None } else { t.parse().ok() } }
impl From<f64> for Val { fn from(v: f64) -> Self { Val::Num(v) } }
impl From<bool> for Val { fn from(v: bool) -> Self { Val::Num(v as u8 as f64) } }
impl From<&str> for Val { fn from(v: &str) -> Self { Val::Str(v.into()) } }
impl Val {
    pub fn num(&self) -> Option<f64> { match self { Val::Num(n) => Some(*n), Val::Str(s) => parse_num(s), _ => None } }
    pub fn truthy(&self) -> bool { match self { Val::Nil => false, Val::Num(n) => *n != 0.0, Val::Str(s) => parse_num(s).map_or(!s.is_empty(), |n| n != 0.0), _ => true } }
    pub fn text(&self) -> String { match self { Val::Nil => "nil".into(), Val::Num(n) => num_str(*n), Val::Str(s) => s.to_string(), Val::Vec(_) => "<vector>".into(), Val::Hash(_) => "<hash>".into(), Val::Func(_) | Val::Native(_) => "<func>".into(), Val::Node(n) => n.path(), Val::Obj(o) => format!("<{}>", o.kind()) } }
    pub fn vec(v: Vec<Val>) -> Val { Val::Vec(Rc::new(RefCell::new(v))) }
    pub fn hash() -> Hash { Rc::new(RefCell::new(HashMap::default())) }
    pub fn func(f: impl Fn(&Nasal, &Val, &[Val]) -> Result<Val, String> + 'static) -> Val { Val::Native(Rc::new(Box::new(f))) }
    fn same(&self, o: &Val) -> bool {
        match (self, o) {
            (Val::Nil, Val::Nil) => true, (Val::Nil, _) | (_, Val::Nil) => false,
            (Val::Vec(a), Val::Vec(b)) => Rc::ptr_eq(a, b), (Val::Hash(a), Val::Hash(b)) => Rc::ptr_eq(a, b), (Val::Func(a), Val::Func(b)) => Rc::ptr_eq(a, b), (Val::Native(a), Val::Native(b)) => Rc::ptr_eq(a, b), (Val::Node(a), Val::Node(b)) => a == b, (Val::Obj(a), Val::Obj(b)) => a.id() == b.id(),
            (Val::Num(_) | Val::Str(_), Val::Num(_) | Val::Str(_)) => match (self.num(), o.num()) { (Some(a), Some(b)) => a == b, _ => self.text() == o.text() },
            _ => false,
        }
    }
}
pub(crate) fn get(h: &Hash, k: &str) -> Option<Val> { h.borrow().get(k).cloned() }
pub(crate) fn put(h: &Hash, k: &str, v: Val) { let mut h = h.borrow_mut(); if let Some(old) = h.get_mut(k) { *old = v } else { h.insert(k.into(), v); } }
/// Looks a member up in a hash, then through its `parents`.
fn member(h: &Hash, k: &str, depth: u8) -> Option<Val> {
    if let Some(v) = get(h, k) { return Some(v) } if depth > 16 { return None }
    let Some(Val::Vec(ps)) = get(h, "parents") else { return None };
    let ps = ps.borrow().clone(); ps.iter().find_map(|p| if let Val::Hash(p) = p { member(p, k, depth + 1) } else { None })
}

pub(crate) struct Listener { id: f64, node: Node, func: Val, last: String, children: bool }
pub(crate) struct Slide { node: Node, from: f64, start: f64, steps: Vec<(f64, f64)> }
pub struct Nasal {
    pub props: Props, pub paths: Paths, root: Rc<Scope>, now: Cell<f64>, serial: Cell<u32>, seed: Cell<u64>, /// The variables of every function being run, innermost last.
    pub(crate) calls: RefCell<Vec<Hash>>, /// Seconds spent in every script function and how often it ran, kept only when asked for.
    /// Most seconds script timers may take in one step. Those left over run in the next one. No limit when zero.
    pub budget: Cell<f64>,
    pub costs: RefCell<Option<HashMap<(String, u32), (f64, u64)>>>, inner: Cell<f64>,
    pub(crate) timers: RefCell<Vec<(Hash, f64)>>, pub(crate) once: RefCell<Vec<(f64, Val)>>, pub(crate) listeners: RefCell<Vec<Listener>>, pub(crate) slides: RefCell<Vec<Slide>>,
    /// Folders of the files being loaded, the innermost last.
    folders: RefCell<Vec<std::path::PathBuf>>,
    /// Script errors, each kept once.
    pub errors: RefCell<Vec<String>>, seen: RefCell<HashSet<String>>, /// Messages the aircraft wants to show the pilot.
    pub popups: RefCell<Vec<String>>, /// FlightGear commands the scripts asked for: name and argument node.
    pub commands: RefCell<Vec<(String, Option<Node>)>>, /// Screens the scripts have made.
    pub screens: Rc<RefCell<Vec<canvas::Canvas>>>,
}
impl Nasal {
    pub fn new(props: Props, paths: Paths) -> Self {
        let root = Rc::new(Scope { vars: Val::hash(), up: None });
        let n = Self { props, paths, root, now: Cell::new(0.0), serial: Cell::new(1), seed: Cell::new(0x9E37_79B9_7F4A_7C15), calls: Default::default(), costs: Default::default(), budget: Cell::new(0.0), inner: Cell::new(0.0), timers: Default::default(), once: Default::default(), listeners: Default::default(), slides: Default::default(), errors: Default::default(), seen: Default::default(), popups: Default::default(), commands: Default::default(), screens: Default::default(), folders: Default::default() };
        builtins::install(&n); n
    }
    pub(crate) fn globals(&self) -> &Hash { &self.root.vars }
    pub fn error(&self, e: String) { if self.seen.borrow_mut().insert(e.clone()) { self.errors.borrow_mut().push(e) } }
    pub(crate) fn id(&self) -> f64 { let i = self.serial.get(); self.serial.set(i + 1); i as f64 }
    pub(crate) fn time(&self) -> f64 { self.now.get() }
    pub(crate) fn random(&self) -> f64 { let mut x = self.seed.get(); x ^= x << 13; x ^= x >> 7; x ^= x << 17; self.seed.set(x); (x >> 11) as f64 / (1u64 << 53) as f64 }
    /// Runs a file inside the namespace `module`. Files with the same module share it.
    pub fn load(&self, module: &str, file: &Path) -> bool {
        self.folders.borrow_mut().push(file.parent().unwrap_or(file).into()); let ok = self.load_here(module, file); self.folders.borrow_mut().pop(); ok
    }
    fn load_here(&self, module: &str, file: &Path) -> bool {
        match std::fs::read(file) { Ok(b) => self.run(module, &String::from_utf8_lossy(&b), &file.file_name().unwrap_or_default().to_string_lossy()), Err(e) => { self.error(format!("{}: {e}", file.display())); false } }
    }
    pub fn run(&self, module: &str, src: &str, name: &str) -> bool {
        let vars = match get(&self.root.vars, module) { Some(Val::Hash(h)) => h, _ => { let h = Val::hash(); put(&self.root.vars, module, Val::Hash(h.clone())); h } };
        let scope = Rc::new(Scope { vars, up: Some(self.root.clone()) });
        match Parser::parse(src, name) { Ok(body) => match self.body(&body, &scope) { Err(Flow::Err(e)) => { self.error(place(e, name)); false } _ => true }, Err(e) => { self.error(e); false } }
    }
    /// Evaluates a short script such as a click binding, and returns its last value.
    pub fn eval(&self, module: &str, src: &str) -> Result<Val, String> {
        let vars = match get(&self.root.vars, module) { Some(Val::Hash(h)) => h, _ => { let h = Val::hash(); put(&self.root.vars, module, Val::Hash(h.clone())); h } };
        let body = Parser::parse(src, module)?; let scope = Rc::new(Scope { vars, up: Some(self.root.clone()) });
        match self.body(&body, &scope) { Ok(v) | Err(Flow::Return(v)) => Ok(v), Err(Flow::Err(e)) => Err(e), _ => Ok(Val::Nil) }
    }
    /// Advances script time: timers, interpolations and property listeners.
    pub fn tick(&self, dt: f64) {
        let now = self.now.get() + dt; self.now.set(now);
        self.slides.borrow_mut().retain_mut(|s| {
            loop {
                let Some(&(to, len)) = s.steps.first() else { return false };
                let t = if len <= 0.0 { 1.0 } else { (now - s.start) / len };
                if t < 1.0 { s.node.set(s.from + (to - s.from) * t.max(0.0)); return true }
                s.node.set(to); s.from = to; s.start += len; s.steps.remove(0);
            }
        });
        let due: Vec<Val> = { let mut o = self.once.borrow_mut(); let (a, b) = std::mem::take(&mut *o).into_iter().partition::<Vec<_>, _>(|(t, _)| *t <= now); *o = b; a.into_iter().map(|(_, f)| f).collect() };
        for f in due { self.fire(&f, &Val::Nil, &[]) }
        let mut due: Vec<(Hash, f64)> = self.timers.borrow().iter().filter(|(_, t)| *t <= now).cloned().collect(); due.sort_by(|a, b| a.1.total_cmp(&b.1)); let from = std::time::Instant::now();
        for (h, _) in due {
            if self.budget.get() > 0.0 && from.elapsed().as_secs_f64() > self.budget.get() { break }
            // An earlier callback may have stopped or restarted this one.
            if !self.timers.borrow().iter().any(|(t, at)| Rc::ptr_eq(t, &h) && *at <= now) { continue }
            let every = get(&h, "interval").and_then(|v| v.num()).unwrap_or(0.0);
            if get(&h, "singleShot").is_some_and(|v| v.truthy()) { self.timers.borrow_mut().retain(|(t, _)| !Rc::ptr_eq(t, &h)); put(&h, "isRunning", false.into()) }
            else if let Some(t) = self.timers.borrow_mut().iter_mut().find(|(t, _)| Rc::ptr_eq(t, &h)) { t.1 = (t.1 + every).max(now) }
            let (me, f) = (get(&h, "_me").unwrap_or_default(), get(&h, "_func").unwrap_or_default()); self.fire(&f, &me, &[]);
        }
        // Listeners may set properties other listeners watch, so settle over a few rounds.
        for _ in 0..6 {
            let changed: Vec<(Val, Node)> = self.listeners.borrow_mut().iter_mut().filter_map(|l| { let v = watch(&l.node, l.children); (v != l.last).then(|| { l.last = v; (l.func.clone(), l.node.clone()) }) }).collect();
            if changed.is_empty() { break }
            for (f, n) in changed { self.fire(&f, &Val::Nil, &[Val::Node(n.clone()), Val::Node(n), 0.0.into(), 0.0.into()]) }
        }
    }
    /// Calls a function every script can see.
    pub fn call_global(&self, name: &str, args: &[Val]) -> Result<Val, String> { let f = get(&self.root.vars, name).ok_or_else(|| format!("no function '{name}'"))?; self.call(&f, &Val::Nil, args) }
    pub(crate) fn fire(&self, f: &Val, me: &Val, args: &[Val]) { if let Err(e) = self.call(f, me, args) { self.error(e) } }
    pub fn call(&self, f: &Val, me: &Val, args: &[Val]) -> Result<Val, String> { self.call_with(f, me, args, None) }
    /// Calls a function whose variables live in `vars`, when that is given.
    pub(crate) fn call_with(&self, f: &Val, me: &Val, args: &[Val], vars: Option<Hash>) -> Result<Val, String> {
        match f {
            Val::Native(n) => n(self, me, args),
            Val::Func(c) => {
                let vars = vars.unwrap_or_else(Val::hash);
                for (i, (name, default)) in c.def.params.iter().enumerate() {
                    let v = match (args.get(i), default) { (Some(v), _) => v.clone(), (None, Some(d)) => self.value(d, &c.scope)?, (None, None) => return Err(format!("{}:{}: missing argument '{name}'", c.def.file, c.def.line)) };
                    put(&vars, name, v);
                }
                let extra = args.get(c.def.params.len()..).unwrap_or(&[]).to_vec(); put(&vars, c.def.rest.as_deref().unwrap_or("arg"), Val::vec(extra)); self.enter(c, me, vars)
            }
            v => Err(format!("{} is not a function", v.text())),
        }
    }
    fn enter(&self, c: &Closure, me: &Val, vars: Hash) -> Result<Val, String> {
        if !matches!(me, Val::Nil) { put(&vars, "me", me.clone()) }
        if self.calls.borrow().len() > 200 { return Err(format!("{}:{}: too much recursion", c.def.file, c.def.line)) }
        self.calls.borrow_mut().push(vars.clone()); let from = self.costs.borrow().is_some().then(|| (std::time::Instant::now(), self.inner.replace(0.0))); let r = self.body(&c.def.body, &Rc::new(Scope { vars, up: Some(c.scope.clone()) })); self.calls.borrow_mut().pop();
        if let Some((t, before)) = from { let all = t.elapsed().as_secs_f64(); let own = all - self.inner.get(); self.inner.set(before + all); if let Some(m) = self.costs.borrow_mut().as_mut() { let e = m.entry((c.def.file.to_string(), c.def.line as u32)).or_default(); e.0 += own; e.1 += 1 } }
        match r { Ok(v) | Err(Flow::Return(v)) => Ok(v), Err(Flow::Err(e)) => Err(place(e, &c.def.file)), _ => Ok(Val::Nil) }
    }
    fn value(&self, e: &Expr, s: &Rc<Scope>) -> Result<Val, String> { match self.ev(e, s) { Ok(v) | Err(Flow::Return(v)) => Ok(v), Err(Flow::Err(e)) => Err(e), _ => Ok(Val::Nil) } }
    fn body(&self, b: &[Expr], s: &Rc<Scope>) -> Ev { let mut last = Val::Nil; for e in b { last = self.ev(e, s)? } Ok(last) }
    fn lookup(&self, name: &str, s: &Rc<Scope>) -> Option<Val> { let mut at = Some(s); while let Some(c) = at { if let Some(v) = get(&c.vars, name) { return Some(v) } at = c.up.as_ref() } None }
    fn ev(&self, e: &Expr, s: &Rc<Scope>) -> Ev {
        Ok(match e {
            Expr::Nil => Val::Nil, Expr::Num(n) => Val::Num(*n), Expr::Str(t) => Val::Str(t.clone()),
            Expr::Id(n, line) => self.lookup(n, s).ok_or_else(|| Flow::Err(format!("line {line}: undefined symbol '{n}'")))?,
            Expr::Vector(v) | Expr::Tuple(v) => Val::vec(v.iter().map(|e| self.ev(e, s)).collect::<Result<_, _>>()?),
            Expr::Hash(v) => { let h = Val::hash(); for (k, e) in v { let x = self.ev(e, s)?; put(&h, k, x) } Val::Hash(h) }
            Expr::Func(d) => Val::Func(Rc::new(Closure { def: d.clone(), scope: s.clone() })),
            Expr::Neg(e) => Val::Num(-self.number(e, s)?), Expr::Not(e) => (!self.ev(e, s)?.truthy()).into(), Expr::BitNot(e) => Val::Num(!(self.number(e, s)? as i64) as f64),
            Expr::Bin(Bin::And, a, b) => { let l = self.ev(a, s)?; if l.truthy() { self.ev(b, s)? } else { l } }
            Expr::Bin(Bin::Or, a, b) => { let l = self.ev(a, s)?; if l.truthy() { l } else { self.ev(b, s)? } }
            Expr::Bin(Bin::Coalesce, a, b) => match self.ev(a, s)? { Val::Nil => self.ev(b, s)?, v => v },
            Expr::Bin(op, a, b) => { let (l, r) = (self.ev(a, s)?, self.ev(b, s)?); self.bin(*op, &l, &r).map_err(|m| Flow::Err(format!("{m}{}", near(a, b))))? }
            Expr::Cond(c, a, b) => if self.ev(c, s)?.truthy() { self.ev(a, s)? } else { self.ev(b, s)? },
            Expr::Var(t) => { self.declare(t, Val::Nil, s)?; Val::Nil }
            Expr::Assign(op, target, value) => {
                if let (None, Expr::Tuple(ts)) = (op, &**target) { return self.spread(ts, value, s, false) }
                if let (None, Expr::Var(t)) = (op, &**target) { if let Expr::Tuple(ts) = &**t { return self.spread(ts, value, s, true) } let v = self.ev(value, s)?; self.declare(t, v.clone(), s)?; return Ok(v) }
                // `var x -= 1` changes the x there already is, as FlightGear's Nasal does.
                let target: &Expr = match &**target { Expr::Var(t) if op.is_some() => t, t => t };
                let mut v = self.ev(value, s)?; if let Some(op) = op { let old = self.ev(target, s)?; v = self.bin(*op, &old, &v).map_err(|m| Flow::Err(format!("{m}{}", near(target, value))))? }
                self.store(target, v.clone(), s)?; v
            }
            Expr::Member(o, k, line) => { let o = self.ev(o, s)?; self.member(&o, k).map_err(|m| Flow::Err(format!("line {line}: {m}")))? }
            Expr::Index(o, i, line) => {
                let (o, i) = (self.ev(o, s)?, self.ev(i, s)?);
                match &o {
                    Val::Vec(v) => { let v = v.borrow(); let k = i.num().ok_or_else(|| Flow::Err(format!("line {line}: vector index is not a number")))? as i64; let k = if k < 0 { k + v.len() as i64 } else { k }; v.get(k as usize).cloned().ok_or_else(|| Flow::Err(format!("line {line}: index {k} is past the end ({})", v.len())))? }
                    Val::Hash(h) => get(h, &i.text()).unwrap_or_default(), Val::Obj(o) => get(o.vars(), &i.text()).unwrap_or_default(),
                    Val::Str(t) => { let k = i.num().unwrap_or(0.0) as i64; let k = if k < 0 { k + t.len() as i64 } else { k }; t.as_bytes().get(k as usize).map_or(Val::Nil, |b| Val::Num(*b as f64)) }
                    v => return Err(Flow::Err(format!("line {line}: cannot index {}", v.text()))),
                }
            }
            Expr::Slice(o, items) => {
                let o = self.ev(o, s)?; let src: Vec<Val> = match &o { Val::Vec(v) => v.borrow().clone(), Val::Str(t) => t.chars().map(|c| Val::from(c.to_string().as_str())).collect(), v => return Err(Flow::Err(format!("cannot slice {}", v.text()))) };
                let n = src.len() as i64; let mut out = vec![];
                let at = |e: &Expr| -> Result<i64, Flow> { let k = self.number(e, s)? as i64; Ok(if k < 0 { k + n } else { k }) };
                for i in items { let (a, b) = match i { SliceItem::One(e) => { let k = at(e)?; (k, k) } SliceItem::Range(a, b) => (a.as_ref().map_or(Ok(0), &at)?, b.as_ref().map_or(Ok(n - 1), &at)?) }; for k in a..=b { if let Some(v) = src.get(k as usize) { out.push(v.clone()) } } }
                if let Val::Str(_) = o { Val::from(out.iter().map(Val::text).collect::<String>().as_str()) } else { Val::vec(out) }
            }
            // Runs another file as if its text stood here, so it shares this namespace.
            Expr::Call(f, args, _) if matches!(&**f, Expr::Member(o, k, _) if &**k == "include" && matches!(&**o, Expr::Id(n, _) if &**n == "io")) => {
                let path = args.first().map_or(Ok(Val::Nil), |a| self.ev(a, s))?.text(); let near = self.folders.borrow().last().cloned(); let file = self.paths.find(&path, near.as_deref()).ok_or_else(|| Flow::Err(format!("script not found: {path}")))?;
                let src = std::fs::read(&file).map_err(|e| Flow::Err(format!("{path}: {e}")))?; let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let body = Parser::parse(&String::from_utf8_lossy(&src), &name).map_err(Flow::Err)?; self.folders.borrow_mut().push(file.parent().unwrap_or(&file).into()); let done = self.body(&body, s); self.folders.borrow_mut().pop(); done.or_else(|e| if let Flow::Return(v) = e { Ok(v) } else { Err(e) }).map_err(|e| match e { Flow::Err(e) => Flow::Err(place(e, &name)), e => e })?
            }
            Expr::Call(f, args, line) => {
                // Rust objects and property nodes answer by name, without a function made for the call.
                if let Expr::Member(o, k, at) = &**f {
                    let o = self.ev(o, s)?; let own = match &o { Val::Obj(x) => member(x.vars(), k, 0), _ => None }; let args = args.iter().map(|a| self.ev(a, s)).collect::<Result<Vec<_>, _>>()?;
                    return match (&o, own) { (Val::Obj(x), None) => x.call(self, &o, k, &args), (Val::Node(n), _) => builtins::node_method(self, n, k, &args), (_, Some(func)) => self.call(&func, &o, &args), _ => { let func = self.member(&o, k).map_err(|m| Flow::Err(format!("line {at}: {m}")))?; self.call(&func, &o, &args) } }.map_err(|m| self.trace(m, f, *line));
                }
                let (me, func) = self.callee(f, s)?; let args = args.iter().map(|a| self.ev(a, s)).collect::<Result<Vec<_>, _>>()?;
                self.call(&func, &me, &args).map_err(|m| self.trace(m, f, *line))?
            }
            Expr::CallNamed(f, named, line) => {
                let (me, func) = self.callee(f, s)?; let Val::Func(c) = &func else { return Err(Flow::Err(format!("line {line}: named arguments need a script function"))) };
                let vars = Val::hash(); for (k, e) in named { let v = self.ev(e, s)?; put(&vars, k, v) }
                for (k, d) in &c.def.params { if get(&vars, k).is_none() { let v = match d { Some(d) => self.value(d, &c.scope)?, None => return Err(Flow::Err(format!("line {line}: missing argument '{k}'"))) }; put(&vars, k, v) } }
                self.enter(c, &me, vars).map_err(|m| self.trace(m, f, *line))?
            }
            Expr::If(arms, other) => { for (c, b) in arms { if self.ev(c, s)?.truthy() { return self.body(b, s) } } if let Some(b) = other { self.body(b, s)? } else { Val::Nil } }
            Expr::While(c, b) => { let mut guard = 0u32; while self.ev(c, s)?.truthy() { if self.round(b, s, &mut guard)? { break } } Val::Nil }
            Expr::For(p, b) => { self.ev(&p[0], s)?; let mut guard = 0u32; while self.ev(&p[1], s)?.truthy() { if self.round(b, s, &mut guard)? { break } self.ev(&p[2], s)?; } Val::Nil }
            Expr::Foreach { index, var, list, body } => {
                let Val::Vec(v) = self.ev(list, s)? else { return Err(Flow::Err("foreach needs a vector".into())) }; let v = v.borrow().clone(); let mut guard = 0;
                for (i, x) in v.into_iter().enumerate() { let x = if *index { Val::Num(i as f64) } else { x }; if let Expr::Var(t) = &**var { self.declare(t, x, s)? } else { self.store(var, x, s)? } if self.round(body, s, &mut guard)? { break } }
                Val::Nil
            }
            Expr::Return(v) => { let v = match v { Some(e) => self.ev(e, s)?, None => Val::Nil }; return Err(Flow::Return(v)) }
            Expr::Break => return Err(Flow::Break), Expr::Continue => return Err(Flow::Continue),
        })
    }
    /// One pass of a loop body; true means leave the loop.
    fn round(&self, b: &[Expr], s: &Rc<Scope>, guard: &mut u32) -> Result<bool, Flow> {
        *guard += 1; if *guard > 2_000_000 { return Err(Flow::Err("a script loop never ended".into())) }
        match self.body(b, s) { Err(Flow::Break) => Ok(true), Ok(_) | Err(Flow::Continue) => Ok(false), Err(e) => Err(e) }
    }
    fn trace(&self, m: String, f: &Expr, line: u32) -> Flow { let n = match f { Expr::Id(n, _) | Expr::Member(_, n, _) => n, _ => return Flow::Err(m) }; Flow::Err(if m.matches(" < ").count() > 5 { m } else { format!("{m} < {n}() line {line}") }) }
    fn callee(&self, f: &Expr, s: &Rc<Scope>) -> Result<(Val, Val), Flow> {
        if let Expr::Member(o, k, line) = f { let o = self.ev(o, s)?; let v = self.member(&o, k).map_err(|m| Flow::Err(format!("line {line}: {m}")))?; Ok((o, v)) } else { Ok((Val::Nil, self.ev(f, s)?)) }
    }
    fn member(&self, o: &Val, k: &str) -> Result<Val, String> {
        match o {
            Val::Hash(h) => member(h, k, 0).ok_or_else(|| format!("no member '{k}'")),
            Val::Node(n) => { let (n, k) = (n.clone(), k.to_string()); Ok(Val::func(move |vm, _, a| builtins::node_method(vm, &n, &k, a))) }
            Val::Obj(x) => { if let Some(v) = member(x.vars(), k, 0) { return Ok(v) } let (x, k) = (x.clone(), k.to_string()); Ok(Val::func(move |vm, me, a| x.call(vm, me, &k, a))) }
            Val::Str(t) => { let (t, k) = (t.clone(), k.to_string()); Ok(Val::func(move |_, _, a| builtins::text_method(&t, &k, a))) }
            v => Err(format!("{} has no member '{k}'", v.text())),
        }
    }
    fn number(&self, e: &Expr, s: &Rc<Scope>) -> Result<f64, Flow> { let v = self.ev(e, s)?; v.num().ok_or_else(|| Flow::Err(format!("{} is not a number{}", v.text(), near(e, e)))) }
    fn bin(&self, op: Bin, l: &Val, r: &Val) -> Result<Val, String> {
        match op { Bin::Cat => return Ok(match (l, r) { (Val::Vec(a), Val::Vec(b)) => Val::vec(a.borrow().iter().chain(b.borrow().iter()).cloned().collect()), (Val::Nil, _) | (_, Val::Nil) => return Err("cannot join nil to text".into()), _ => Val::from((l.text() + &r.text()).as_str()) }), Bin::Eq => return Ok(l.same(r).into()), Bin::Ne => return Ok((!l.same(r)).into()), _ => {} }
        let n = |v: &Val| v.num().ok_or_else(|| format!("{} is not a number", v.text())); let (a, b) = (n(l)?, n(r)?);
        Ok(match op { Bin::Add => (a + b).into(), Bin::Sub => (a - b).into(), Bin::Mul => (a * b).into(), Bin::Div => (a / b).into(), Bin::Lt => (a < b).into(), Bin::Le => (a <= b).into(), Bin::Gt => (a > b).into(), Bin::Ge => (a >= b).into(), Bin::BitAnd => ((a as i64 & b as i64) as f64).into(), Bin::BitOr => ((a as i64 | b as i64) as f64).into(), Bin::BitXor => ((a as i64 ^ b as i64) as f64).into(), _ => unreachable!() })
    }
    fn spread(&self, ts: &[Expr], value: &Expr, s: &Rc<Scope>, new: bool) -> Ev {
        let v = self.ev(value, s)?; let Val::Vec(items) = &v else { return Err(Flow::Err("cannot unpack a value that is not a vector".into())) }; let items = items.borrow().clone();
        for (i, t) in ts.iter().enumerate() { let x = items.get(i).cloned().unwrap_or_default(); match t { Expr::Var(t) => self.declare(t, x, s)?, t if new => self.declare(t, x, s)?, t => self.store(t, x, s)? } } Ok(v)
    }
    fn declare(&self, t: &Expr, v: Val, s: &Rc<Scope>) -> Result<(), Flow> { match t { Expr::Id(n, _) => { put(&s.vars, n, v); Ok(()) } Expr::Tuple(ts) => { for t in ts { self.declare(t, Val::Nil, s)? } Ok(()) } _ => Err(Flow::Err("bad 'var' target".into())) } }
    fn store(&self, t: &Expr, v: Val, s: &Rc<Scope>) -> Result<(), Flow> {
        match t {
            Expr::Id(n, _) => { let mut at = Some(s); while let Some(c) = at { if c.vars.borrow().contains_key(n) { put(&c.vars, n, v); return Ok(()) } at = c.up.as_ref() } put(&s.vars, n, v); Ok(()) }
            Expr::Var(t) => self.declare(t, v, s),
            Expr::Member(o, k, line) => match self.ev(o, s)? { Val::Hash(h) => { put(&h, k, v); Ok(()) } me @ Val::Obj(_) => { let Val::Obj(x) = &me else { unreachable!() }; put(x.vars(), k, v); x.stored(self, &me, k).map_err(Flow::Err) } o => Err(Flow::Err(format!("line {line}: cannot set '{k}' on {}", o.text()))) },
            Expr::Index(o, i, line) => { let i = self.ev(i, s)?; match self.ev(o, s)? {
                Val::Hash(h) => { put(&h, &i.text(), v); Ok(()) } me @ Val::Obj(_) => { let Val::Obj(x) = &me else { unreachable!() }; put(x.vars(), &i.text(), v); x.stored(self, &me, &i.text()).map_err(Flow::Err) }
                Val::Vec(l) => { let mut l = l.borrow_mut(); let n = l.len() as i64; let k = i.num().unwrap_or(-1.0) as i64; let k = if k < 0 { k + n } else { k }; match l.get_mut(k as usize) { Some(x) => { *x = v; Ok(()) } None => Err(Flow::Err(format!("line {line}: index {k} is past the end ({n})"))) } }
                o => Err(Flow::Err(format!("line {line}: cannot index {}", o.text()))) } }
            _ => Err(Flow::Err("this cannot be assigned to".into())),
        }
    }
}
/// Adds the file to a message that does not name one yet.
fn place(e: String, file: &str) -> String { if e.contains(".nas") { e } else { format!("{file}: {e}") } }
fn near(a: &Expr, b: &Expr) -> String { fn line(e: &Expr) -> Option<(u32, &str)> { match e { Expr::Id(n, l) | Expr::Member(_, n, l) => Some((*l, n)), Expr::Index(o, _, l) | Expr::Call(o, _, l) => line(o).or(Some((*l, "?"))), Expr::Bin(_, a, b) => line(a).or_else(|| line(b)), Expr::Neg(e) | Expr::Not(e) => line(e), _ => None } } line(a).or_else(|| line(b)).map_or(String::new(), |(l, n)| format!(" (near '{n}', line {l})")) }
pub(crate) fn watch(n: &Node, children: bool) -> String { let mut s = n.str(); if children { for c in n.children() { s.push('\u{1}'); s += &watch(&c, true) } } s }
pub(crate) fn node_value(n: &Node) -> Val { match n.kind() { Kind::None => Val::Nil, Kind::Bool => n.bool().into(), Kind::Int | Kind::Number => n.get().into(), Kind::Text => Val::from(n.str().as_str()) } }
