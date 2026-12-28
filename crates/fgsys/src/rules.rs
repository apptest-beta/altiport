//! Property rules: the filters, logic gates and controllers aircraft use to drive gauges, lights and the autopilot.
use crate::{command::Binding, expr::{Cond, Input, Inputs, period, wrap}};
use fdm::{Node, Props, plist::{self, Paths}};
use nasal::Nasal;
use std::path::Path;

enum Enable { Always, When(Cond), Is(Node, Option<String>) }
impl Enable {
    fn read(p: &Props, n: &Node) -> Result<Self, String> {
        let Some(e) = n.find("enable") else { return Ok(Enable::Always) }; if let Some(c) = e.find("condition") { return Ok(Enable::When(Cond::read(p, &c)?)) }
        Ok(e.find("property").or_else(|| e.find("prop")).map_or(Enable::Always, |q| Enable::Is(p.node(q.str().trim()), e.find("value").map(|v| v.str()))))
    }
    fn test(&self) -> bool { match self { Enable::Always => true, Enable::When(c) => c.test(), Enable::Is(n, None) => n.bool(), Enable::Is(n, Some(v)) => n.str() == *v } }
}
#[derive(Clone, Copy, PartialEq)]
enum Filter { Gain, Reciprocal, Exp, Exp2, Spike, Derivative, Integrator, Average }
struct State { name: String, enter: Vec<Binding>, exit: Vec<Binding>, update: Vec<Binding> }
struct Transition { from: Vec<String>, to: String, when: Cond }
enum Body {
    Filter { kind: Filter, from_output: bool, gain: Inputs, time: Inputs, rate: Inputs, y1: f64, y2: f64, x1: f64 },
    Logic { input: Cond, invert: bool },
    Hold { set: Cond, reset: Cond, time: Inputs, invert: bool, on: bool, t: f64, timed: bool },
    Pid { kp: Inputs, ti: Inputs, td: Inputs, alpha: f64, beta: f64, gamma: f64, ep1: f64, edf1: f64, edf2: f64, u1: f64 },
    Pi { kp: Inputs, ki: Inputs, sum: f64 },
    Predict { seconds: Inputs, gain: Inputs, last: f64, average: f64 },
    Machine { branch: Node, states: Vec<State>, moves: Vec<Transition>, at: Option<usize> },
}
struct Rule { enable: Enable, was_on: bool, every: f64, due: f64, out: Vec<(Node, bool)>, input: Inputs, reference: Inputs, min: Inputs, max: Inputs, period: Option<(f64, f64)>, feedback: bool, body: Body }
#[derive(Default)]
pub struct Rules { list: Vec<Rule>, pub errors: Vec<String> }

fn outputs(p: &Props, n: &Node) -> Vec<(Node, bool)> {
    n.children_named("output").iter().flat_map(|o| {
        let flip = o.find("inverted").is_some_and(|i| i.bool()); let mut t: Vec<Node> = o.children().into_iter().filter(|c| matches!(c.name().as_str(), "property" | "prop")).map(|c| p.node(c.str().trim())).collect();
        if t.is_empty() && !o.str().trim().is_empty() { t.push(p.node(o.str().trim())) } t.into_iter().map(move |n| (n, flip)).collect::<Vec<_>>()
    }).collect()
}
impl Rules {
    pub fn load(&mut self, p: &Props, file: &Path, paths: &Paths) {
        let mut missing = vec![]; let doc = plist::load_private(p, file, paths, &mut missing); self.errors.append(&mut missing);
        for n in doc.children() { match self.rule(p, &n) { Ok(Some(r)) => self.list.push(r), Ok(None) => {} Err(e) => self.errors.push(format!("{}: {} '{}': {e}", file.file_name().unwrap_or_default().to_string_lossy(), n.name(), n.find("name").map_or(String::new(), |n| n.str()))) } }
    }
    pub fn len(&self) -> usize { self.list.len() }
    pub fn is_empty(&self) -> bool { self.list.is_empty() }
    fn rule(&self, p: &Props, n: &Node) -> Result<Option<Rule>, String> {
        let list = |k: &str| Inputs::read(p, n, k); let conf = n.find("config"); let config = |k: &str| conf.as_ref().map_or(Ok(Inputs::default()), |c| Inputs::read(p, c, k)); let konst = |k: &str, d: f64| conf.as_ref().and_then(|c| c.find(k)).map_or(d, |n| n.get());
        let gate = |k: &str| n.find(k).map_or(Ok(Cond::Never), |c| Cond::read(p, &c)); let invert = n.find("inverted").is_some_and(|i| i.bool());
        let body = match n.name().as_str() {
            "filter" => {
                let kind = match n.find("type").map_or(String::new(), |t| t.str()).trim() { "gain" | "" => Filter::Gain, "reciprocal" => Filter::Reciprocal, "exponential" => Filter::Exp, "double-exponential" => Filter::Exp2, "noise-spike" => Filter::Spike, "derivative" => Filter::Derivative, "integrator" => Filter::Integrator, "moving-average" => Filter::Average, t => return Err(format!("unknown filter type '{t}'")) };
                Body::Filter { kind, from_output: n.find("initialize-to").is_some_and(|i| i.str().trim() == "output"), gain: list("gain")?, time: list("filter-time")?, rate: list("max-rate-of-change")?, y1: 0.0, y2: 0.0, x1: 0.0 }
            }
            "logic" => Body::Logic { input: gate("input")?, invert },
            "flipflop" => Body::Hold { set: gate("S")?, reset: gate("R")?, time: list("time")?, invert, on: false, t: 0.0, timed: n.find("type").is_some_and(|t| t.str().trim() == "monostable") },
            "pid-controller" => Body::Pid { kp: config("Kp")?, ti: config("Ti")?, td: config("Td")?, alpha: konst("alpha", 0.1), beta: konst("beta", 1.0), gamma: konst("gamma", 0.0), ep1: 0.0, edf1: 0.0, edf2: 0.0, u1: 0.0 },
            "pi-simple-controller" => Body::Pi { kp: config("Kp")?, ki: config("Ki")?, sum: 0.0 },
            "predict-simple" => Body::Predict { seconds: list("seconds")?, gain: list("filter-gain")?, last: 0.0, average: 0.0 },
            "state-machine" => {
                let states = n.children_named("state").iter().map(|s| Ok(State { name: s.child("name").str(), enter: Binding::all(p, s, "enter")?, exit: Binding::all(p, s, "exit")?, update: Binding::all(p, s, "update")? })).collect::<Result<_, String>>()?;
                let moves = n.children_named("transition").iter().map(|t| Ok(Transition { from: t.children_named("source").iter().map(|s| s.str()).collect(), to: t.child("target").str(), when: Cond::of(p, t)? })).collect::<Result<_, String>>()?;
                Body::Machine { branch: p.node(n.find("branch").map_or("/altiport/fsm".into(), |b| b.str()).trim()), states, moves, at: None }
            }
            "switch" | "params" | "name" => return Ok(None), t => return Err(format!("unknown rule <{t}>")),
        };
        let bounds = |a: &str, b: &str| -> Result<Inputs, String> { let mut v = Inputs::read(p, n, a)?; if v.0.is_empty() { v = Inputs::read(p, n, b)? } if v.0.is_empty() { v = config(a)? } if v.0.is_empty() { v = config(b)? } Ok(v) };
        Ok(Some(Rule { enable: Enable::read(p, n)?, was_on: false, every: n.find("update-interval-secs").map_or(0.0, |u| u.get()), due: 0.0, out: outputs(p, n), input: if matches!(body, Body::Logic { .. }) { Inputs::default() } else { list("input")? }, reference: list("reference")?, min: bounds("u_min", "min")?, max: bounds("u_max", "max")?, period: period(n), feedback: n.find("feedback-if-disabled").is_some_and(|f| f.bool()), body }))
    }
    pub fn update(&mut self, vm: &Nasal, dt: f64) { if dt > 0.0 { for r in &mut self.list { r.update(vm, dt) } } }
}
fn first_input(i: &Inputs) -> Option<&Input> { i.0.first() }
impl Rule {
    fn clamp(&self, v: f64) -> f64 { let v = self.period.map_or(v, |(a, b)| wrap(v, a, b)); let v = if self.max.0.is_empty() { v } else { v.min(self.max.get(0.0)) }; if self.min.0.is_empty() { v } else { v.max(self.min.get(0.0)) } }
    fn put(&self, v: f64) { let v = self.clamp(v); if v.is_finite() { for (n, _) in &self.out { n.set(v) } } }
    fn put_bool(&self, v: bool) { for (n, flip) in &self.out { n.set_bool(v ^ flip) } }
    fn update(&mut self, vm: &Nasal, dt: f64) {
        self.due += dt; if self.due < self.every { return } let dt = std::mem::take(&mut self.due);
        let on = self.enable.test(); let first = on && !self.was_on; self.was_on = on;
        if !on { if let (true, Some((o, _)), Some(_)) = (self.feedback, self.out.first(), first_input(&self.input)) { let _ = o; } return }
        let now = self.out.first().map_or(0.0, |(n, _)| n.get());
        // The body is taken out so its state can change while the rule's inputs are read.
        let mut body = std::mem::replace(&mut self.body, Body::Logic { input: Cond::Never, invert: false });
        match &mut body {
            Body::Filter { kind, from_output, gain, time, rate, y1, y2, x1 } => {
                let raw = self.input.get(0.0);
                if first { let v = if *from_output { now } else { raw * if *kind == Filter::Exp || *kind == Filter::Exp2 { gain.get(1.0) } else { 1.0 } }; *y1 = v; *y2 = v; *x1 = raw; if *kind == Filter::Integrator { *y1 = if *from_output { now } else { 0.0 } } }
                let x = raw - self.reference.get(0.0); let g = gain.get(1.0);
                let v = match kind {
                    Filter::Gain => x * g, Filter::Reciprocal => if x != 0.0 { g / x } else { now }, Filter::Derivative => { let v = (x - *x1) * time.get(1.0) / dt; *x1 = x; v }
                    Filter::Exp | Filter::Exp2 => { let tf = time.get(0.0); let a = if tf > 0.0 { 1.0 / (tf / dt + 1.0) } else { 1.0 }; let x = x * g; let v = if *kind == Filter::Exp2 { a * a * x + 2.0 * (1.0 - a) * *y1 - (1.0 - a) * (1.0 - a) * *y2 } else { a * x + (1.0 - a) * *y1 }; *y2 = *y1; *y1 = v; v }
                    Filter::Spike => { let mut d = x - *y1; if let Some((a, b)) = self.period { let w = b - a; if w > 0.0 { d = (d + w / 2.0).rem_euclid(w) - w / 2.0 } } let m = rate.get(0.0) * dt; *y1 = if d.abs() <= m { x } else { *y1 + m.copysign(d) }; *y1 }
                    Filter::Integrator => { *y1 = self.clamp(*y1 + x * g * dt); *y1 } Filter::Average => { let tf = time.get(1.0).max(dt); *y1 += (x - *y1) * dt / tf; *y1 }
                };
                self.put(v)
            }
            Body::Logic { input, invert } => self.put_bool(input.test() ^ *invert),
            Body::Hold { set, reset, time, invert, on, t, timed } => { if set.test() && !reset.test() { *on = true; *t = 0.0 } else if reset.test() { *on = false } else if *timed && *on { *t += dt; if *t > time.get(0.0) { *on = false; *t = 0.0 } } self.put_bool(*on ^ *invert) }
            Body::Pid { kp, ti, td, alpha, beta, gamma, ep1, edf1, edf2, u1 } => {
                if first { (*ep1, *edf1, *edf2, *u1) = (0.0, 0.0, 0.0, now) }
                let (y, r) = (self.input.get(0.0), self.reference.get(0.0)); let (ep, e) = (*beta * r - y, r - y); let (ti, td) = (ti.get(0.0), td.get(0.0));
                let edf = if td > 0.0 { let q = dt / (*alpha * td); *edf1 / (q + 1.0) + (*gamma * r - y) * q / (q + 1.0) } else { *edf1 = 0.0; *edf2 = 0.0; 0.0 };
                let du = if ti > 0.0 { kp.get(0.0) * ((ep - *ep1) + dt / ti * e + td / dt * (edf - 2.0 * *edf1 + *edf2)) } else { 0.0 };
                let u = (*u1 + du).min(self.max.get(f64::INFINITY)).max(self.min.get(f64::NEG_INFINITY)); *u1 = u; *ep1 = ep; *edf2 = *edf1; *edf1 = edf; self.put(u)
            }
            Body::Pi { kp, ki, sum } => { if first { *sum = 0.0 } let e = self.reference.get(0.0) - self.input.get(0.0); let p = self.clamp(e * kp.get(0.0)); *sum += e * ki.get(0.0) * dt; let v = self.clamp(p + *sum); if v != p + *sum { *sum = v - p } self.put(v) }
            Body::Predict { seconds, gain, last, average } => { let x = self.input.get(0.0); if first { *last = x } let c = (x - *last) / dt; *average = if dt < 1.0 { (1.0 - dt) * *average + c * dt } else { c }; let (g, s) = (gain.get(0.0), seconds.get(0.0)); *last = x; self.put(x + (1.0 - g) * *average * s + g * c * s) }
            Body::Machine { branch, states, moves, at } => {
                let go = |at: &mut Option<usize>, to: usize| { if let Some(a) = *at { for b in &states[a].exit { b.run(vm, 1.0) } } *at = Some(to); branch.child("current-index").set_int(to as i32); branch.child("current-name").set_str(&states[to].name); for b in &states[to].enter { b.run(vm, 1.0) } };
                if at.is_none() && !states.is_empty() { go(at, 0) }
                if let Some(a) = *at { if let Some(to) = moves.iter().find(|m| (m.from.is_empty() || m.from.contains(&states[a].name)) && m.when.test()).and_then(|m| states.iter().position(|s| s.name == m.to)) { go(at, to) } else { for b in &states[a].update { b.run(vm, 1.0) } } }
            }
        }
        self.body = body;
    }
}
