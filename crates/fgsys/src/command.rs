//! What happens when a switch is clicked: FlightGear `<binding>` commands acting on properties, or a line of Nasal.
use crate::expr::Cond;
use fdm::{Kind, Node, Props};
use nasal::Nasal;

#[derive(Clone, Debug)]
pub struct Binding { cond: Cond, command: String, arg: Node }
impl Binding {
    pub fn read(p: &Props, n: &Node) -> Result<Self, String> { Ok(Self { cond: Cond::of(p, n)?, command: n.find("command").map_or(String::new(), |c| c.str().trim().to_string()), arg: n.clone() }) }
    /// Reads every `<binding>` child.
    pub fn all(p: &Props, n: &Node, tag: &str) -> Result<Vec<Self>, String> { n.children_named(tag).iter().map(|b| Self::read(p, b)).collect() }
    /// `amount` is how far a knob turned or a slider moved; plain clicks pass 1.
    pub fn run(&self, vm: &Nasal, amount: f64) { if self.cond.test() { run(vm, &self.command, &self.arg, amount) } }
}
fn num(n: &Node, k: &str) -> Option<f64> { n.find(k).filter(|n| n.kind() != Kind::None).map(|n| n.get()) }
fn copy(to: &Node, from: &Node) { match from.kind() { Kind::Bool => to.set_bool(from.bool()), Kind::Int | Kind::Number => to.set(from.get()), Kind::Text if to.kind() == Kind::None => to.set_untyped(&from.str()), Kind::Text => match to.kind() { Kind::Bool => to.set_bool(matches!(from.str().trim(), "true" | "1")), Kind::Int | Kind::Number => to.set(from.str().trim().parse().unwrap_or(0.0)), _ => to.set_str(&from.str()) }, Kind::None => {} } }
/// Keeps a value between `<min>` and `<max>`, or wraps it round when `<wrap>` is set.
fn limit(v: f64, a: &Node) -> f64 {
    let (lo, hi) = (num(a, "min"), num(a, "max"));
    if let (Some(lo), Some(hi), true) = (lo, hi, a.find("wrap").is_some_and(|w| w.bool())) {
        let step = num(a, "resolution").unwrap_or(0.0); if hi <= lo { return lo }
        return if step > 0.0 { let n = ((v - lo) / step + 0.5).floor(); let count = ((hi - lo) / step + 0.5).floor(); lo + step * n.rem_euclid(count) } else { (v - lo).rem_euclid(hi - lo) + lo };
    }
    let v = lo.map_or(v, |lo| v.max(lo)); hi.map_or(v, |hi| v.min(hi))
}
/// Some knobs only touch the whole or the decimal part of a number, as radio tuners do.
fn split(v: f64, mask: &str) -> (f64, f64) { match mask { "integer" => { let w = v.trunc(); (v - w, w) } "decimal" => { let w = v.trunc(); (w, v - w) } _ => (0.0, v) } }
pub fn run(vm: &Nasal, command: &str, a: &Node, amount: f64) {
    let p = &vm.props; let target = |i: usize| a.children_named("property").get(i).map(|n| p.node(n.str().trim()));
    match command {
        "nasal" => { let src = a.find("script").map_or(String::new(), |s| s.str()); let module = a.find("module").map_or("__click".to_string(), |m| m.str()); a.child("setting").set(amount); if let Err(e) = vm.eval(&module, &src) { vm.error(format!("click: {e}: {}", src.split_whitespace().collect::<Vec<_>>().join(" "))) } }
        "property-assign" => if let Some(t) = target(0) { if let Some(v) = a.find("value") { copy(&t, &v) } else if let Some(s) = target(1) { copy(&t, &s) } }
        "property-toggle" => if let Some(t) = target(0) { let v = a.children_named("value"); if v.len() > 1 { let same = t.str() == v[0].str() || (t.kind() != Kind::Text && t.get() == v[0].get()); copy(&t, &v[same as usize]) } else { t.set_bool(!t.bool()) } }
        "property-adjust" | "property-multiply" => if let Some(t) = target(0) {
            let (keep, part) = split(t.get(), &a.find("mask").map_or("all".into(), |m| m.str()));
            let new = if command == "property-multiply" { part * num(a, "factor").unwrap_or(1.0) } else { part + match num(a, "step") { Some(s) => s * if amount == 0.0 { 1.0 } else { amount.signum() }, None => num(a, "offset").or(num(a, "setting")).unwrap_or(1.0) * num(a, "factor").unwrap_or(1.0) * amount } };
            t.set(keep + limit(new, a));
        }
        "property-scale" => if let Some(t) = target(0) { t.set((amount + num(a, "offset").unwrap_or(0.0)) * num(a, "factor").unwrap_or(1.0)) }
        "property-cycle" => if let Some(t) = target(0) {
            let v = a.children_named("value"); if v.is_empty() { return } let wrap = a.find("wrap").is_none_or(|w| w.bool());
            match v.iter().position(|x| x.str() == t.str() || (t.kind() != Kind::Text && x.get() == t.get())) { Some(i) if i + 1 < v.len() => copy(&t, &v[i + 1]), Some(_) if !wrap => {} _ => copy(&t, &v[0]) }
        }
        "property-swap" => if let (Some(x), Some(y)) = (target(0), target(1)) { let (a, b) = (x.get(), y.get()); if x.kind() == Kind::Text { let (a, b) = (x.str(), y.str()); x.set_str(&b); y.set_str(&a) } else { x.set(b); y.set(a) } }
        "" | "null" => {}
        other => vm.commands.borrow_mut().push((other.to_string(), Some(a.clone()))),
    }
}
