//! The part of FlightGear's Nasal library that aircraft scripts call.
use crate::{Hash, Listener, Nasal, Slide, Val, get, node_value, num_str, parse_num, put, watch};
use fdm::{Kind, Node};
use std::rc::Rc;
type R = Result<Val, String>;

fn arg(a: &[Val], i: usize) -> Val { a.get(i).cloned().unwrap_or_default() }
fn numb(a: &[Val], i: usize) -> Result<f64, String> { arg(a, i).num().ok_or_else(|| format!("argument {} is not a number", i + 1)) }
fn list(v: &Val) -> Vec<Val> { if let Val::Vec(v) = v { v.borrow().clone() } else { vec![] } }
/// `getprop("/a", 1, "b")` style paths: numbers become indexes.
fn path(a: &[Val]) -> Result<String, String> {
    let mut p = String::new();
    for v in a { match v { Val::Num(n) => p += &format!("[{}]", *n as i64), Val::Str(s) => { if !p.is_empty() && !p.ends_with('/') && !s.starts_with('/') { p.push('/') } p += s } Val::Node(n) => p += &n.path(), v => return Err(format!("{} is not a property path", v.text())) } }
    Ok(p)
}
pub(crate) fn assign(n: &Node, v: &Val) -> bool {
    match v { Val::Num(x) => n.set(*x), Val::Str(s) => n.set_str(s), Val::Node(o) => assign(n, &node_value(o)).then_some(()).unwrap_or(()), _ => return false } true
}
fn fill(n: &Node, v: &Val) { match v { Val::Hash(h) => for (k, v) in h.borrow().iter() { match v { Val::Vec(l) => for (i, v) in l.borrow().iter().enumerate() { fill(&n.child(&format!("{k}[{i}]")), v) }, v => fill(&n.child(k), v) } }, v => { assign(n, v); } } }
fn dump(n: &Node) -> Val { let c = n.children(); if c.is_empty() { return node_value(n) } let h = Val::hash(); for k in c { put(&h, &if k.index() > 0 { format!("{}[{}]", k.name(), k.index()) } else { k.name() }, dump(&k)); } Val::Hash(h) }

pub(crate) fn node_method(vm: &Nasal, n: &Node, m: &str, a: &[Val]) -> R {
    // Getters and setters take an optional relative path first.
    let below = |p: &str| n.try_child(p).ok_or_else(|| format!("'{p}' is no property path below {}", n.path()));
    let at = |skip: usize| if a.len() > skip { below(&arg(a, 0).text()) } else { Ok(n.clone()) };
    let last = || a.last().cloned().unwrap_or_default();
    Ok(match m {
        "getValue" => { if a.is_empty() { node_value(n) } else { n.find(&arg(a, 0).text()).map_or(Val::Nil, |n| node_value(&n)) } }
        "getBoolValue" => { if a.is_empty() { n.bool().into() } else { n.find(&arg(a, 0).text()).is_some_and(|n| n.bool()).into() } }
        "setValue" => assign(&at(1)?, &last()).into(), "setBoolValue" => { at(1)?.set_bool(last().truthy()); Val::Num(1.0) }
        "setIntValue" => { at(1)?.set_int(last().num().unwrap_or(0.0) as i32); Val::Num(1.0) } "setDoubleValue" => { at(1)?.set(last().num().unwrap_or(0.0)); Val::Num(1.0) }
        "setValues" => { fill(n, &arg(a, 0)); Val::Nil } "getValues" => dump(n),
        "getNode" => { let p = arg(a, 0).text(); if arg(a, 1).truthy() { Val::Node(if p.starts_with('/') { vm.props.node(&p) } else { below(&p)? }) } else { let found = n.find(&p); if found.is_none() && std::env::var_os("SHOW_MISSING").is_some() { println!("missing: {} {p}", n.path()) } found.map_or(Val::Nil, Val::Node) } }
        "getChild" => { let p = format!("{}[{}]", arg(a, 0).text(), arg(a, 1).num().unwrap_or(0.0) as i64); if arg(a, 2).truthy() { Val::Node(below(&p)?) } else { n.find(&p).map_or(Val::Nil, Val::Node) } }
        "getChildren" => Val::vec(if a.is_empty() { n.children() } else { n.children_named(&arg(a, 0).text()) }.into_iter().map(Val::Node).collect()),
        "addChild" => { let k = arg(a, 0).text(); let i = n.children_named(&k).iter().map(|c| c.index() + 1).max().unwrap_or(0); Val::Node(below(&format!("{k}[{i}]"))?) }
        "getParent" => n.parent().map_or(Val::Nil, Val::Node), "getName" => n.name().as_str().into(), "getIndex" => (n.index() as f64).into(), "getPath" => n.path().as_str().into(),
        "getType" => match n.kind() { Kind::None => "NONE", Kind::Bool => "BOOL", Kind::Int => "INT", Kind::Number => "DOUBLE", Kind::Text => "STRING" }.into(),
        "getAttribute" => if arg(a, 0).text() == "children" { (n.children().len() as f64).into() } else { Val::Num(0.0) }, "setAttribute" => Val::Nil,
        "initNode" => {
            let (k, value, kind, force) = if a.is_empty() || matches!(a[0], Val::Nil) { (n.clone(), arg(a, 1), arg(a, 2), arg(a, 3)) } else { (below(&arg(a, 0).text())?, arg(a, 1), arg(a, 2), arg(a, 3)) };
            if k.kind() == Kind::None || force.truthy() { init(&k, &value, &kind) } Val::Node(k)
        }
        "toggleBoolValue" => { let k = at(0)?; k.set_bool(!k.bool()); k.bool().into() } "adjustValue" => { n.set(n.get() + numb(a, 0)?); n.get().into() } "increment" => { n.set(n.get() + 1.0); Val::Nil } "decrement" => { n.set(n.get() - 1.0); Val::Nil }
        "remove" => { n.remove(); Val::Nil } "removeChild" => { if let Some(c) = n.find(&format!("{}[{}]", arg(a, 0).text(), arg(a, 1).num().unwrap_or(0.0) as i64)) { c.remove() } Val::Nil } "removeChildren" | "removeAllChildren" => { for c in if a.is_empty() { n.children() } else { n.children_named(&arg(a, 0).text()) } { c.remove() } Val::Nil }
        "alias" => { let t = match arg(a, 0) { Val::Node(t) => t, v => vm.props.node(&v.text()) }; n.alias(&t).into() } "unalias" | "clearValue" => Val::Nil, "equals" => matches!(&arg(a, 0), Val::Node(o) if o == n).into(),
        _ => return Err(format!("property nodes have no method '{m}'")),
    })
}
fn init(n: &Node, v: &Val, kind: &Val) { match kind.text().as_str() { "BOOL" => n.set_bool(v.truthy()), "INT" => n.set_int(v.num().unwrap_or(0.0) as i32), "DOUBLE" => n.set(v.num().unwrap_or(0.0)), "STRING" => n.set_str(&v.text()), _ => { assign(n, v); } } }

/// True when `v` was made from `class`, or from something made from it.
fn isa(vm: &Nasal, v: &Val, class: &Val, depth: u8) -> bool {
    match (v, class) {
        (Val::Hash(h), Val::Hash(c)) => Rc::ptr_eq(h, c) || depth < 16 && matches!(get(h, "parents"), Some(Val::Vec(ps)) if ps.borrow().iter().any(|p| isa(vm, p, class, depth + 1))),
        (Val::Node(_), Val::Hash(c)) => matches!(get(vm.globals(), "props"), Some(Val::Hash(p)) if matches!(get(&p, "Node"), Some(Val::Hash(n)) if Rc::ptr_eq(&n, c))),
        (Val::Obj(o), Val::Hash(c)) => get(c, "_kind").is_some_and(|k| { let k = k.text(); k == o.kind() || (k == "Element" && matches!(o.kind(), "Group" | "Path" | "Text" | "Image")) }), _ => false,
    }
}
/// Methods every text has.
pub(crate) fn text_method(t: &str, m: &str, a: &[Val]) -> R {
    let s = arg(a, 0).text(); let from = arg(a, 1).num().unwrap_or(0.0).max(0.0) as usize; let at = |i: Option<usize>| Ok(i.map_or(-1.0, |i| (i + from) as f64).into()); let rest = t.get(from.min(t.len())..).unwrap_or("");
    match m { "starts_with" => Ok(t.starts_with(&*s).into()), "ends_with" => Ok(t.ends_with(&*s).into()), "find" => at(rest.find(&*s)), "find_first_of" => at(rest.find(|c| s.contains(c))), "find_first_not_of" => at(rest.find(|c| !s.contains(c))), "size" => Ok((t.len() as f64).into()), _ => Err(format!("text has no method '{m}'")) }
}

/// C-style formatting: flags, width and precision for the d i u f e g x X o c s % conversions.
pub fn sprintf(f: &str, a: &[Val]) -> String {
    let c: Vec<char> = f.chars().collect(); let (mut out, mut i, mut k) = (String::new(), 0, 0);
    while i < c.len() {
        if c[i] != '%' { out.push(c[i]); i += 1; continue } i += 1; if c.get(i) == Some(&'%') { out.push('%'); i += 1; continue }
        let mut fl = String::new(); while i < c.len() && "-+ 0#".contains(c[i]) { fl.push(c[i]); i += 1 }
        let mut w = 0usize; if c.get(i) == Some(&'*') { w = arg(a, k).num().unwrap_or(0.0) as usize; k += 1; i += 1 } while i < c.len() && c[i].is_ascii_digit() { w = w * 10 + c[i] as usize - 48; i += 1 }
        let mut pr = None; if c.get(i) == Some(&'.') { i += 1; let mut p = 0usize; while i < c.len() && c[i].is_ascii_digit() { p = p * 10 + c[i] as usize - 48; i += 1 } pr = Some(p) } while i < c.len() && matches!(c[i], 'l' | 'h') { i += 1 }
        let Some(&t) = c.get(i) else { break }; i += 1; let v = arg(a, k); k += 1; let n = v.num().unwrap_or(0.0);
        let mut s = match t {
            'd' | 'i' | 'u' => { let s = format!("{}", (n.trunc() as i64).abs()); let s = pr.map_or(s.clone(), |p| format!("{s:0>p$}")); if n.trunc() < 0.0 { format!("-{s}") } else { s } } 'f' | 'F' => format!("{n:.*}", pr.unwrap_or(6)), 'e' => format!("{n:.*e}", pr.unwrap_or(6)), 'g' | 'G' => num_str(n),
            'x' => format!("{:x}", n as i64), 'X' => format!("{:X}", n as i64), 'o' => format!("{:o}", n as i64), 'c' => char::from_u32(n as u32).unwrap_or('?').to_string(), _ => { let s = v.text(); pr.map_or(s.clone(), |p| s.chars().take(p).collect()) } };
        if "difFeg".contains(t) && n >= 0.0 { if fl.contains('+') { s.insert(0, '+') } else if fl.contains(' ') { s.insert(0, ' ') } }
        let pad = w.saturating_sub(s.chars().count());
        if fl.contains('-') { s += &" ".repeat(pad) } else if fl.contains('0') && t != 's' { let at = s.starts_with(['-', '+', ' ']) as usize; s.insert_str(at, &"0".repeat(pad)) } else { s.insert_str(0, &" ".repeat(pad)) }
        out += &s;
    }
    out
}

fn target(vm: &Nasal, v: &Val) -> Result<Node, String> { match v { Val::Node(n) => Ok(n.clone()), Val::Str(s) => Ok(vm.props.node(s)), v => Err(format!("{} is not a property", v.text())) } }
fn timer(vm: &Nasal, h: &Hash, on: bool) { vm.timers.borrow_mut().retain(|(t, _)| !Rc::ptr_eq(t, h)); if on { let i = get(h, "interval").and_then(|v| v.num()).unwrap_or(0.0); vm.timers.borrow_mut().push((h.clone(), vm.time() + i)) } put(h, "isRunning", on.into()) }

pub(crate) fn install(vm: &Nasal) {
    let g = vm.globals().clone(); let ns = |name: &str| { let h = Val::hash(); put(&g, name, Val::Hash(h.clone())); h };
    let f = |h: &Hash, k: &str, f: fn(&Nasal, &Val, &[Val]) -> R| put(h, k, Val::func(f));
    put(&g, "globals", Val::Hash(g.clone()));
    f(&g, "getprop", |vm, _, a| Ok(vm.props.find(&path(a)?).map_or(Val::Nil, |n| node_value(&n))));
    f(&g, "setprop", |vm, _, a| { let (v, p) = a.split_last().ok_or("setprop needs a value")?; Ok(assign(&vm.props.node(&path(p)?), v).into()) });
    f(&g, "setlistener", |vm, _, a| {
        let node = target(vm, &arg(a, 0))?; let func = arg(a, 1); let children = arg(a, 3).num() == Some(2.0); let id = vm.id();
        let last = watch(&node, children); vm.listeners.borrow_mut().push(Listener { id, node: node.clone(), func: func.clone(), last, children });
        if arg(a, 2).truthy() { vm.fire(&func, &Val::Nil, &[Val::Node(node.clone()), Val::Node(node), 1.0.into(), 0.0.into()]) } Ok(id.into())
    });
    f(&g, "removelistener", |vm, _, a| { let id = numb(a, 0)?; vm.listeners.borrow_mut().retain(|l| l.id != id); Ok(Val::Nil) });
    f(&g, "settimer", |vm, _, a| { let t = vm.time() + numb(a, 1)?; vm.once.borrow_mut().push((t, arg(a, 0))); Ok(Val::Nil) });
    f(&g, "maketimer", |_, _, a| {
        let h = Val::hash(); let (me, func) = if a.len() > 2 { (arg(a, 1), arg(a, 2)) } else { (Val::Nil, arg(a, 1)) };
        for (k, v) in [("interval", Val::Num(numb(a, 0)?)), ("_me", me), ("_func", func), ("isRunning", 0.0.into()), ("singleShot", 0.0.into()), ("simulatedTime", 1.0.into())] { put(&h, k, v) }
        // The timer methods need the hash they live in, which arrives as `me`.
        let on = |f: fn(&Nasal, &Hash, &[Val])| Val::func(move |vm, me, a| { if let Val::Hash(h) = me { f(vm, h, a) } Ok(Val::Nil) });
        put(&h, "start", on(|vm, h, _| if !get(h, "isRunning").is_some_and(|v| v.truthy()) { timer(vm, h, true) })); put(&h, "stop", on(|vm, h, _| timer(vm, h, false)));
        put(&h, "restart", on(|vm, h, a| { if let Some(v) = a.first() { put(h, "interval", v.clone()) } timer(vm, h, true) })); Ok(Val::Hash(h))
    });
    f(&g, "interpolate", |vm, _, a| {
        let node = target(vm, &arg(a, 0))?; let steps: Vec<(f64, f64)> = a[1.min(a.len())..].chunks_exact(2).filter_map(|c| Some((c[0].num()?, c[1].num()?))).collect();
        let mut s = vm.slides.borrow_mut(); s.retain(|s| s.node != node); if !steps.is_empty() { s.push(Slide { from: node.get(), start: vm.time(), node, steps }) } Ok(Val::Nil)
    });
    f(&g, "size", |_, _, a| Ok(match arg(a, 0) { Val::Vec(v) => v.borrow().len() as f64, Val::Hash(h) => h.borrow().len() as f64, Val::Str(s) => s.len() as f64, Val::Num(n) => num_str(n).len() as f64, v => return Err(format!("size() of {}", v.text())) }.into()));
    f(&g, "append", |_, _, a| { let v = arg(a, 0); if let Val::Vec(l) = &v { l.borrow_mut().extend_from_slice(&a[1..]) } else { return Err("append() needs a vector".into()) } Ok(v) });
    f(&g, "pop", |_, _, a| Ok(if let Val::Vec(l) = arg(a, 0) { l.borrow_mut().pop().unwrap_or_default() } else { Val::Nil }));
    f(&g, "setsize", |_, _, a| { let v = arg(a, 0); if let Val::Vec(l) = &v { l.borrow_mut().resize(numb(a, 1)? as usize, Val::Nil) } Ok(v) });
    f(&g, "subvec", |_, _, a| { let l = list(&arg(a, 0)); let s = (numb(a, 1)? as usize).min(l.len()); let n = arg(a, 2).num().map_or(l.len() - s, |n| (n as usize).min(l.len() - s)); Ok(Val::vec(l[s..s + n].to_vec())) });
    f(&g, "keys", |_, _, a| Ok(if let Val::Hash(h) = arg(a, 0) { let mut k: Vec<_> = h.borrow().keys().cloned().collect(); k.sort(); Val::vec(k.into_iter().map(Val::Str).collect()) } else { return Err("keys() needs a hash".into()) }));
    f(&g, "contains", |_, _, a| Ok(match arg(a, 0) { Val::Hash(h) => get(&h, &arg(a, 1).text()).is_some(), Val::Vec(v) => v.borrow().iter().any(|x| x.same(&arg(a, 1))), _ => false }.into()));
    f(&g, "delete", |_, _, a| { if let Val::Hash(h) = arg(a, 0) { h.borrow_mut().remove(arg(a, 1).text().as_str()); } Ok(Val::Nil) });
    f(&g, "typeof", |_, _, a| Ok(match arg(a, 0) { Val::Nil => "nil", Val::Num(_) | Val::Str(_) => "scalar", Val::Vec(_) => "vector", Val::Hash(_) => "hash", Val::Func(_) | Val::Native(_) => "func", Val::Node(_) | Val::Obj(_) => "hash" }.into()));
    f(&g, "isa", |vm, _, a| Ok(isa(vm, &arg(a, 0), &arg(a, 1), 0).into()));
    for (k, test) in [("isscalar", (|v| matches!(v, Val::Num(_) | Val::Str(_))) as fn(&Val) -> bool), ("isstr", |v| matches!(v, Val::Str(_))), ("isnum", |v| matches!(v, Val::Num(_))), ("isint", |v| v.num().is_some_and(|n| n == n.trunc())), ("isvec", |v| matches!(v, Val::Vec(_))), ("ishash", |v| matches!(v, Val::Hash(_) | Val::Node(_) | Val::Obj(_))), ("isfunc", |v| matches!(v, Val::Func(_) | Val::Native(_))), ("isghost", |v| matches!(v, Val::Obj(_)))] { put(&g, k, Val::func(move |_, _, a| Ok(test(&arg(a, 0)).into()))) }
    f(&g, "left", |_, _, a| Ok(arg(a, 0).text().chars().take(numb(a, 1)?.max(0.0) as usize).collect::<String>().as_str().into())); f(&g, "right", |_, _, a| { let s = arg(a, 0).text(); let n = s.chars().count(); Ok(s.chars().skip(n.saturating_sub(numb(a, 1)?.max(0.0) as usize)).collect::<String>().as_str().into()) });
    f(&g, "vecindex", |_, _, a| Ok(list(&arg(a, 0)).iter().position(|v| v.same(&arg(a, 1))).map_or(Val::Nil, |i| (i as f64).into()))); f(&g, "removeat", |_, _, a| Ok(if let Val::Vec(l) = arg(a, 0) { let mut l = l.borrow_mut(); let n = l.len() as f64; let i = numb(a, 1)?; let i = if i < 0.0 { i + n } else { i }; if i >= 0.0 && i < n { l.remove(i as usize) } else { Val::Nil } } else { Val::Nil }));
    f(&g, "systime", |vm, _, _| Ok((1.8e9 + vm.time()).into())); f(&g, "caller", |vm, _, a| { let calls = vm.calls.borrow(); let back = arg(a, 0).num().unwrap_or(1.0) as usize; Ok(calls.len().checked_sub(back + 1).map_or(Val::Nil, |i| Val::vec(vec![Val::Hash(calls[i].clone()), Val::Nil, "".into(), 0.0.into()]))) }); f(&g, "magvar", |vm, _, _| Ok(vm.props.get("/environment/magnetic-variation-deg").into()));
    f(&g, "maketimestamp", |_, _, _| { let h = Val::hash(); for k in ["stamp", "elapsedUSec", "elapsedMSec"] { put(&h, k, Val::func(|_, _, _| Ok(Val::Num(0.0)))) } Ok(Val::Hash(h)) });
    for (k, v) in [("LOG_BULK", 1.0), ("LOG_DEBUG", 2.0), ("LOG_INFO", 3.0), ("LOG_WARN", 4.0), ("LOG_ALERT", 5.0), ("DEV_WARN", 7.0), ("DEV_ALERT", 8.0)] { put(&g, k, v.into()) } f(&g, "sprintf", |_, _, a| Ok(sprintf(&arg(a, 0).text(), &a[1.min(a.len())..]).as_str().into()));
    f(&g, "substr", |_, _, a| { let s = arg(a, 0).text(); let n = s.len() as i64; let st = numb(a, 1)? as i64; let st = if st < 0 { (st + n).max(0) } else { st.min(n) }; let e = arg(a, 2).num().map_or(n, |l| (st + l as i64).clamp(st, n)); Ok(s.get(st as usize..e as usize).unwrap_or("").into()) });
    f(&g, "split", |_, _, a| { let (d, s) = (arg(a, 0).text(), arg(a, 1).text()); Ok(Val::vec(if d.is_empty() { s.chars().map(|c| Val::from(c.to_string().as_str())).collect() } else { s.split(d.as_str()).map(Val::from).collect() })) });
    f(&g, "find", |_, _, a| Ok(arg(a, 1).text().find(arg(a, 0).text().as_str()).map_or(-1.0, |i| i as f64).into())); f(&g, "cmp", |_, _, a| Ok((arg(a, 0).text().cmp(&arg(a, 1).text()) as i32 as f64).into())); f(&g, "streq", |_, _, a| Ok((arg(a, 0).text() == arg(a, 1).text()).into()));
    f(&g, "num", |_, _, a| Ok(match arg(a, 0) { Val::Str(s) => parse_num(&s).map_or(Val::Nil, Val::Num), v @ Val::Num(_) => v, _ => Val::Nil })); f(&g, "int", |_, _, a| Ok(arg(a, 0).num().map_or(Val::Nil, |n| n.trunc().into()))); f(&g, "chr", |_, _, a| Ok(char::from_u32(numb(a, 0)? as u32).unwrap_or('?').to_string().as_str().into()));
    f(&g, "rand", |vm, _, _| Ok(vm.random().into())); f(&g, "srand", |_, _, _| Ok(Val::Nil)); f(&g, "id", |_, _, a| Ok(arg(a, 0).text().as_str().into()));
    for k in ["print", "printlog", "logprint", "_fgcommand", "addcommand", "removecommand"] { f(&g, k, |_, _, _| Ok(Val::Nil)) }
    f(&g, "die", |_, _, a| Err(arg(a, 0).text())); f(&g, "resolvepath", |vm, _, a| Ok(vm.paths.find(&arg(a, 0).text(), None).map_or("".into(), |p| p.to_string_lossy().as_ref().into())));
    f(&g, "fgcommand", |vm, _, a| { let n = if let Val::Node(n) = arg(a, 1) { Some(n) } else { None }; vm.commands.borrow_mut().push((arg(a, 0).text(), n)); Ok(Val::Num(1.0)) });
    f(&g, "call", |vm, _, a| match vm.call_with(&arg(a, 0), &arg(a, 2), &list(&arg(a, 1)), if let Val::Hash(h) = arg(a, 3) { Some(h) } else { None }) { Ok(v) => Ok(v), Err(e) => match a.last() { Some(Val::Vec(l)) if a.len() > 3 => { vm.error(format!("caught: {e}")); l.borrow_mut().push(e.as_str().into()); Ok(Val::Nil) } _ => Err(e) } });
    f(&g, "compile", |_, _, _| Ok(Val::func(|_, _, _| Ok(Val::Nil)))); f(&g, "bind", |_, _, a| Ok(arg(a, 0)));
    f(&g, "sort", |vm, _, a| { let mut l = list(&arg(a, 0)); let c = arg(a, 1); let mut bad = None; l.sort_by(|x, y| match vm.call(&c, &Val::Nil, &[x.clone(), y.clone()]) { Ok(v) => v.num().unwrap_or(0.0).total_cmp(&0.0), Err(e) => { bad = Some(e); std::cmp::Ordering::Equal } }); bad.map_or(Ok(Val::vec(l)), Err) });
    f(&g, "geodinfo", |_, _, _| Ok(Val::Nil));

    let p = ns("props"); put(&p, "globals", Val::Node(vm.props.node("/"))); put(&p, "global", Val::Node(vm.props.node("/"))); f(&p, "getNode", |vm, _, a| node_method(vm, &vm.props.node("/"), "getNode", a));
    // Free-standing nodes live under a private branch.
    let n = Val::hash(); f(&n, "new", |vm, _, a| { let n = vm.props.node(&format!("/nasal/node[{}]", vm.id())); fill(&n, &arg(a, 0)); Ok(Val::Node(n)) }); put(&p, "Node", Val::Hash(n));
    f(&p, "copy", |_, _, a| { if let (Val::Node(s), Val::Node(d)) = (arg(a, 0), arg(a, 1)) { fill(&d, &dump(&s)) } Ok(Val::Nil) });

    let m = ns("math"); put(&m, "pi", std::f64::consts::PI.into()); put(&m, "e", std::f64::consts::E.into());
    macro_rules! one { ($($k:literal $e:expr),*) => { $( f(&m, $k, |_, _, a| { let e: fn(f64) -> f64 = $e; Ok(e(numb(a, 0)?).into()) }); )* } }
    one!("sin" f64::sin, "cos" f64::cos, "tan" f64::tan, "asin" f64::asin, "acos" f64::acos, "atan" f64::atan, "exp" f64::exp, "ln" f64::ln, "log10" f64::log10, "sqrt" f64::sqrt, "abs" f64::abs, "ceil" f64::ceil, "floor" f64::floor, "sgn" |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 });
    f(&m, "atan2", |_, _, a| Ok(numb(a, 0)?.atan2(numb(a, 1)?).into())); f(&m, "pow", |_, _, a| Ok(numb(a, 0)?.powf(numb(a, 1)?).into())); f(&m, "fmod", |_, _, a| Ok((numb(a, 0)? % numb(a, 1)?).into())); f(&m, "mod", |_, _, a| { let (x, y) = (numb(a, 0)?, numb(a, 1)?); Ok((x - y * (x / y).floor()).into()) });
    f(&m, "avg", |_, _, a| { let v: Vec<f64> = a.iter().flat_map(|v| if let Val::Vec(l) = v { l.borrow().clone() } else { vec![v.clone()] }).filter_map(|v| v.num()).collect(); Ok((v.iter().sum::<f64>() / v.len().max(1) as f64).into()) }); f(&m, "round", |_, _, a| { let s = arg(a, 1).num().unwrap_or(1.0); Ok(((numb(a, 0)? / s + 0.5).floor() * s).into()) }); f(&m, "clamp", |_, _, a| Ok(numb(a, 0)?.max(numb(a, 1)?).min(numb(a, 2)?).into()));
    let s = ns("std");
    for h in [&m, &s] { f(h, "min", |_, _, a| Ok(a.iter().filter_map(Val::num).fold(f64::INFINITY, f64::min).into())); f(h, "max", |_, _, a| Ok(a.iter().filter_map(Val::num).fold(f64::NEG_INFINITY, f64::max).into())) }
    let s = ns("string"); f(&s, "uc", |_, _, a| Ok(arg(a, 0).text().to_uppercase().as_str().into())); f(&s, "lc", |_, _, a| Ok(arg(a, 0).text().to_lowercase().as_str().into())); f(&s, "color", |_, _, a| Ok(arg(a, 1)));
    f(&s, "isdigit", |_, _, a| Ok((48.0..=57.0).contains(&numb(a, 0)?).into())); f(&s, "isupper", |_, _, a| Ok((65.0..=90.0).contains(&numb(a, 0)?).into())); f(&s, "trim", |_, _, a| Ok(arg(a, 0).text().trim().into()));
    let i = ns("io"); f(&i, "load_nasal", |vm, _, a| { let p = arg(a, 0).text(); let ns = arg(a, 1).text(); match vm.paths.find(&p, None) { Some(f) => Ok(vm.load(&ns, &f).into()), None => Err(format!("script not found: {p}")) } }); f(&i, "include", |_, _, _| Ok(Val::Nil));
    f(&i, "read_properties", |vm, _, a| { let into = target(vm, &arg(a, 1)).unwrap_or_else(|_| vm.props.node(&format!("/nasal/node[{}]", vm.id()))); let Some(f) = vm.paths.find(&arg(a, 0).text(), None) else { return Ok(Val::Nil) }; let mut miss = vec![]; fdm::plist::load(&vm.props, &into, &f, &vm.paths, &mut miss); Ok(Val::Node(into)) });
    let u = ns("gui"); f(&u, "popupTip", |vm, _, a| { vm.popups.borrow_mut().push(arg(a, 0).text()); Ok(Val::Nil) });
    vm.run("_prelude", include_str!("prelude.nas"), "prelude.nas");
}
