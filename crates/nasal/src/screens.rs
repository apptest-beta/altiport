//! What airliner scripts need beyond the basics: cockpit screens they draw themselves, and a quick way to notice changed values.
use crate::{Hash, Nasal, Obj, Val, get, put};
use canvas::{Canvas, El, Fonts, Kind};
use std::rc::Rc;
type R = Result<Val, String>;

fn arg(a: &[Val], i: usize) -> Val { a.get(i).cloned().unwrap_or_default() }
fn numbers(v: &Val, out: &mut Vec<f64>) { match v { Val::Vec(l) => for v in l.borrow().iter() { numbers(v, out) }, v => out.push(v.num().unwrap_or(0.0)) } }
fn flat(a: &[Val]) -> Vec<f64> { let mut o = vec![]; for v in a { numbers(v, &mut o) } o }
/// Colours come as three or four numbers up to one, or as text.
fn colour(a: &[Val]) -> String { if let [Val::Str(s)] = a { return s.to_string() } let c = flat(a); if c.len() < 3 { return "none".into() } let k = |i: usize| (c[i] * 255.0) as i32; format!("rgba({},{},{},{})", k(0), k(1), k(2), c.get(3).copied().unwrap_or(1.0)) }

/// An element as scripts see it. They may also keep values of their own on it.
pub(crate) struct Shape { pub el: El, vars: Hash }
pub(crate) fn shape(el: El) -> Val { Val::Obj(Rc::new(Shape { el, vars: Val::hash() })) }
/// A transform a script asked for by itself.
struct Shift { el: El, at: usize, vars: Hash }
struct Screen { canvas: Canvas, vars: Hash }
/// Stands in for windows, menus and web requests: takes any call and answers with itself.
pub(crate) struct Nothing(Hash);
pub(crate) fn nothing() -> Val { Val::Obj(Rc::new(Nothing(Val::hash()))) }

impl Obj for Shape {
    fn vars(&self) -> &Hash { &self.vars } fn id(&self) -> usize { self.el.address() }
    fn kind(&self) -> &'static str { match self.el.kind() { Kind::Group => "Group", Kind::Path => "Path", Kind::Text => "Text", Kind::Image => "Image" } }
    fn call(&self, vm: &Nasal, me: &Val, name: &str, a: &[Val]) -> R {
        let e = &self.el; let n = |i: usize| arg(a, i).num().unwrap_or(0.0); let kind = |v: &Val| match v.text().as_str() { "path" => Kind::Path, "text" | "richtext" => Kind::Text, "image" => Kind::Image, _ => Kind::Group };
        let pair = |v: Option<[f64; 4]>| { let b = v.unwrap_or([0.0; 4]); Val::vec(b.map(Val::Num).to_vec()) };
        let seg = |c: u8| { let v = flat(a); if e.segment(c, &v) { Ok(me.clone()) } else { Err(format!("{name}() with {} numbers", v.len())) } };
        match name {
            "show" => e.show(true), "hide" => e.show(false), "setVisible" => e.show(a.first().is_none_or(Val::truthy)), "getVisible" => return Ok(e.visible().into()), "toggleVisibility" => e.show(!e.visible()),
            "setText" | "updateText" | "setTextFast" => match arg(a, 0) { Val::Nil => e.set_text(""), v => e.set_text(&v.text()) }, "appendText" => e.set_text(&format!("{}{}", e.text(), arg(a, 0).text())), "getText" => return Ok(Val::Str(e.text())), "enableUpdate" | "enableFast" => {}
            "setColor" if e.kind() == Kind::Group => { let c = colour(a); tint(e, &c) } "setColor" => e.set(if e.kind() == Kind::Text { "fill" } else { "stroke" }, &colour(a)), "setColorFill" => e.set(if e.kind() == Kind::Text { "background" } else { "fill" }, &colour(a)),
            "setFill" => e.set("fill", &arg(a, 0).text()), "setStroke" => e.set("stroke", &arg(a, 0).text()), "getColor" => return Ok(e.get(if e.kind() == Kind::Text { "fill" } else { "stroke" }).map_or(Val::Nil, Val::Str)), "getColorFill" => return Ok(e.get("fill").map_or(Val::Nil, Val::Str)),
            "setTranslation" => { let v = flat(a); e.translate(v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)) } "getTranslation" => { let t = e.translation(); return Ok(Val::vec(vec![t.0.into(), t.1.into()])) }
            "setRotation" => e.rotate(n(0)), "setScale" => { let v = flat(a); let x = v.first().copied().unwrap_or(1.0); e.scale(x, v.get(1).copied().unwrap_or(x)) } "getScale" => { let t = e.scaling(); return Ok(Val::vec(vec![t.0.into(), t.1.into()])) }
            "setCenter" => { let v = flat(a); if v.len() == 2 { e.set_centre(v[0], v[1]) } } "getCenter" => { let c = e.centre(); return Ok(Val::vec(vec![c.0.into(), c.1.into()])) } "updateCenter" => e.update_centre(),
            "getTransformedBounds" | "getTightBoundingBox" | "getBoundingBox" => return Ok(pair(e.bounds())), "getSize" => { let b = e.bounds().unwrap_or([0.0; 4]); return Ok(Val::vec(vec![(b[2] - b[0]).into(), (b[3] - b[1]).into()])) } "getWidth" => return Ok(e.bounds().map_or(0.0, |b| b[2] - b[0]).into()), "getHeight" => return Ok(e.bounds().map_or(0.0, |b| b[3] - b[1]).into()),
            "setFontSize" => e.set_size(n(0), arg(a, 1).num().unwrap_or(1.0)), "setFont" => e.set_font(&arg(a, 0).text()), "setAlignment" => e.set("alignment", &arg(a, 0).text()), "setDrawMode" => e.set("draw-mode", &arg(a, 0).text()), "setPadding" => e.set("padding", &arg(a, 0).text()), "setMaxWidth" | "setFile" | "setSourceRect" | "setSize" | "setSaturation" => {}
            "setStrokeLineWidth" => e.set("stroke-width", &arg(a, 0).text()), "setStrokeLineCap" => e.set("stroke-linecap", &arg(a, 0).text()), "setStrokeLineJoin" => e.set("stroke-linejoin", &arg(a, 0).text()), "setStrokeDashArray" => e.set("stroke-dasharray", &flat(a).iter().map(f64::to_string).collect::<Vec<_>>().join(",")),
            "set" | "setInt" | "setDouble" | "setBool" => e.set(&arg(a, 0).text(), &arg(a, 1).text()), "get" | "getInt" | "getDouble" | "getBool" => return Ok(e.get(&arg(a, 0).text()).map_or(arg(a, 1), Val::Str)),
            "setClipByBoundingBox" => { let b = flat(&a[..1.min(a.len())]); if b.len() == 4 { e.set("clip", &format!("rect({},{},{},{})", b[1], b[2], b[3], b[0])); e.set("clip-frame", &arg(a, 1).num().unwrap_or(1.0).to_string()) } }
            "setClipByElement" => if let Some(b) = element(&arg(a, 0)).and_then(|c| c.bounds()) { e.set("clip", &format!("rect({},{},{},{})", b[1], b[2], b[3], b[0])); e.set("clip-frame", "1") },
            "createChild" | "createGroup" => { let (k, id) = if name == "createGroup" { (Kind::Group, arg(a, 0)) } else { (kind(&arg(a, 0)), arg(a, 1)) }; let new = shape(e.add(k, &if let Val::Nil = id { String::new() } else { id.text() }));
                if arg(a, 0).text() == "map" && let Val::Obj(o) = &new && let Some(Val::Hash(c)) = get(vm.globals(), "canvas") && let Some(Val::Hash(m)) = get(&c, "_map") { for (k, v) in m.borrow().iter() { put(o.vars(), k, v.clone()) } } return Ok(new) }
            "createChildren" => { let k = kind(&arg(a, 0)); return Ok(Val::vec((0..n(1) as usize).map(|_| shape(e.add(k, ""))).collect())) }
            "getElementById" => return Ok(e.find(&arg(a, 0).text()).map_or(Val::Nil, shape)), "getChildren" => return Ok(Val::vec(e.children().into_iter().map(shape).collect())), "getParent" => return Ok(e.parent().map_or(Val::Nil, shape)), "removeAllChildren" => e.clear(), "del" | "remove" => e.remove(), "equals" => return Ok(element(&arg(a, 0)).is_some_and(|o| o == *e).into()),
            "createTransform" => { let v = flat(a); let at = e.transform(<[f64; 6]>::try_from(v).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])); return Ok(Val::Obj(Rc::new(Shift { el: e.clone(), at, vars: Val::hash() }))) }
            "reset" => e.set_path(vec![], vec![]), "setData" => { let c = flat(&a[..1.min(a.len())]).into_iter().map(|c| c as u8).collect(); e.set_path(c, flat(&a[1.min(a.len())..])) } "addSegment" => { if !e.segment(n(0) as u8, &flat(&a[1.min(a.len())..])) { return Err("addSegment() with the wrong count of numbers".into()) } }
            "moveTo" => return seg(2), "move" => return seg(3), "lineTo" => return seg(4), "line" => return seg(5), "horizTo" => return seg(6), "horiz" => return seg(7), "vertTo" => return seg(8), "vert" => return seg(9), "quadTo" => return seg(10), "quad" => return seg(11), "cubicTo" => return seg(12), "cubic" => return seg(13), "squadTo" => return seg(14), "scubicTo" => return seg(16),
            "arcSmallCWTo" => return seg(18), "arcSmallCW" => return seg(19), "arcSmallCCWTo" => return seg(20), "arcSmallCCW" => return seg(21), "arcLargeCWTo" => return seg(22), "arcLargeCW" => return seg(23), "arcLargeCCWTo" => return seg(24), "arcLargeCCW" => return seg(25), "close" => return seg(0),
            "rect" | "square" => { let to = if e.kind() == Kind::Group { e.add(Kind::Path, "") } else { e.clone() }; let r = if let Val::Hash(h) = arg(a, a.len().saturating_sub(1)) { get(&h, "border-radius").map(|v| flat(&[v])).map(|v| (v[0], v.get(1).copied().unwrap_or(v[0]))) } else { None }; to.rect(n(0), n(1), n(2), if name == "square" { n(2) } else { n(3) }, r); return Ok(if to == *e { me.clone() } else { shape(to) }) }
            "circle" => { let v = flat(&a[1.min(a.len())..]); e.ellipse(n(0), n(0), v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)) } "ellipse" => e.ellipse(n(0), n(1), n(2), n(3)),
            "update" | "setGeoPosition" | "addEventListener" | "setFocus" => {}
            _ => { return Err(format!("pictures have no method '{name}'")) }
        }
        Ok(me.clone())
    }
}
fn tint(e: &El, c: &str) { for k in e.children() { match k.kind() { Kind::Group => tint(&k, c), Kind::Text => k.set("fill", c), _ => k.set("stroke", c) } } }
pub(crate) fn element(v: &Val) -> Option<El> { if let Val::Obj(o) = v { o.whole().downcast_ref::<Shape>().map(|s| s.el.clone()) } else { None } }
impl Obj for Shift {
    fn vars(&self) -> &Hash { &self.vars } fn id(&self) -> usize { self as *const _ as usize } fn kind(&self) -> &'static str { "Transform" }
    fn call(&self, _: &Nasal, me: &Val, name: &str, a: &[Val]) -> R {
        let mut m = self.el.matrix(self.at); let v = flat(a); let k = |i: usize| v.get(i).copied().unwrap_or(0.0);
        match name { "setTranslation" => { m[4] = k(0); m[5] = k(1) } "setScale" => { m[0] = k(0); m[3] = v.get(1).copied().unwrap_or(m[0]) } "getTranslation" => return Ok(Val::vec(vec![m[4].into(), m[5].into()])), "getScale" => return Ok(Val::vec(vec![m[0].into(), m[3].into()])),
            "setRotation" => { let (s, c) = k(0).sin_cos(); m[0] = c; m[1] = s; m[2] = -s; m[3] = c; if v.len() == 3 { m[4] = -v[1] * c + v[2] * s + v[1]; m[5] = -v[1] * s - v[2] * c + v[2] } } "setGeoPosition" => {} _ => return Err(format!("transforms have no method '{name}'")) }
        self.el.set_matrix(self.at, m); Ok(me.clone())
    }
}
impl Obj for Screen {
    fn vars(&self) -> &Hash { &self.vars } fn id(&self) -> usize { self.canvas.root.address() } fn kind(&self) -> &'static str { "Canvas" }
    fn call(&self, _: &Nasal, me: &Val, name: &str, a: &[Val]) -> R {
        match name {
            "createGroup" => return Ok(shape(self.canvas.root.add(Kind::Group, &if let Val::Nil = arg(a, 0) { String::new() } else { arg(a, 0).text() }))), "getGroup" => return Ok(self.canvas.root.find(&arg(a, 0).text()).map_or(Val::Nil, shape)),
            "addPlacement" => if let Val::Hash(h) = arg(a, 0) && let Some(n) = get(&h, "node") { self.canvas.places.borrow_mut().push(n.text()) }, "setColorBackground" => self.canvas.set_back(&colour(a)), "getPath" => return Ok("".into()), _ => {}
        }
        Ok(me.clone())
    }
}
impl Obj for Nothing { fn vars(&self) -> &Hash { &self.0 } fn id(&self) -> usize { self as *const _ as usize } fn kind(&self) -> &'static str { "Nothing" } fn call(&self, _: &Nasal, me: &Val, _: &str, _: &[Val]) -> R { Ok(me.clone()) } }

/// A script object that tells when a value on it is replaced.
struct Watched { vars: Hash, then: Val }
impl Obj for Watched {
    fn vars(&self) -> &Hash { &self.vars } fn id(&self) -> usize { Rc::as_ptr(&self.vars) as usize } fn kind(&self) -> &'static str { "Watched" }
    fn call(&self, _: &Nasal, _: &Val, name: &str, _: &[Val]) -> R { Err(format!("no member '{name}'")) }
    fn stored(&self, vm: &Nasal, me: &Val, k: &str) -> Result<(), String> { vm.call(&self.then, &Val::Nil, &[me.clone(), k.into()]).map(|_| ()) }
}
/// Calls a script function when one of a few values has moved by more than `step`; without a step, when it is not the same any more.
struct Watch { keys: Vec<Rc<str>>, step: Option<f64>, last: std::cell::RefCell<Vec<Val>>, each: bool, nodes: Vec<fdm::Node>, then: Val, vars: Hash }
impl Obj for Watch {
    fn vars(&self) -> &Hash { &self.vars } fn id(&self) -> usize { self as *const _ as usize } fn kind(&self) -> &'static str { "UpdateManager" }
    fn call(&self, vm: &Nasal, me: &Val, name: &str, a: &[Val]) -> R {
        if name != "update" { return Err(format!("watchers have no method '{name}'")) }
        let from = arg(a, 0); let now: Vec<Val> = if self.nodes.is_empty() { let Val::Hash(h) = &from else { return Ok(Val::Nil) }; self.keys.iter().map(|k| get(h, k).unwrap_or_default()).collect() } else { self.nodes.iter().map(crate::node_value).collect() };
        // FlightGear waits for the first value when it watches one, and starts at once with several.
        if self.each && matches!(now[0], Val::Nil) { return Ok(Val::Nil) }
        let moved = { let last = self.last.borrow(); last.is_empty() || last.iter().zip(&now).any(|(l, n)| match (self.step, l.num(), n.num()) { (Some(s), Some(l), Some(n)) => (l - n).abs() >= s, _ => matches!(l, Val::Nil) || !l.same(n) }) };
        if !moved { return Ok(Val::Nil) }
        let give = if self.each { match self.step { Some(_) => now[0].num().map_or(now[0].clone(), Val::Num), None => now[0].clone() } } else { from }; *self.last.borrow_mut() = now; vm.call(&self.then, me, &[give])
    }
}
fn watch(keys: Val, step: Val, then: Val, nodes: bool, vm: &Nasal) -> Val {
    let each = !matches!(keys, Val::Vec(_)); let keys: Vec<Rc<str>> = if let Val::Vec(l) = &keys { l.borrow().iter().map(|k| k.text().as_str().into()).collect() } else { vec![keys.text().as_str().into()] };
    Val::Obj(Rc::new(Watch { nodes: if nodes { keys.iter().map(|k| vm.props.node(k)).collect() } else { vec![] }, keys, step: step.num(), last: Default::default(), each, then, vars: Val::hash() }))
}

impl Nasal {
    /// Gives scripts real screens and the shared modules airliners are written with. `shared` is FlightGear's data folder.
    pub fn airliner(&self, shared: &std::path::Path) {
        let g = self.globals().clone(); let fonts = Fonts::new(vec![self.paths.aircraft.join("Fonts"), shared.join("Fonts")]);
        let class = |pairs: &[(&str, f64)], kind: &str| { let h = Val::hash(); put(&h, "_kind", kind.into()); for (k, v) in pairs { put(&h, k, (*v).into()) } Val::Hash(h) };
        let c = Val::hash(); put(&g, "canvas", Val::Hash(c.clone()));
        let screens = self.screens.clone(); put(&c, "new", Val::func(move |_, _, a| {
            let two = |k: &str| if let Val::Hash(h) = arg(a, 0) { get(&h, k).map(|v| flat(&[v])) } else { None }.filter(|v| v.len() == 2).unwrap_or(vec![1024.0, 1024.0]); let (s, v) = (two("size"), two("view"));
            let canvas = Canvas::new((s[0] as u32, s[1] as u32), (v[0], v[1]), fonts.clone()); screens.borrow_mut().push(canvas.clone()); Ok(Val::Obj(Rc::new(Screen { canvas, vars: Val::hash() })))
        }));
        put(&c, "parsesvg", Val::func(|vm, _, a| {
            let Some(e) = element(&arg(a, 0)) else { return Err("parsesvg() needs a group".into()) }; let name = arg(a, 1).text(); let file = vm.paths.find(&name, None).ok_or_else(|| format!("{name} is missing"))?; let text = std::fs::read(&file).map_err(|e| format!("{name}: {e}"))?;
            let mapper = if let Val::Hash(h) = arg(a, 2) { get(&h, "font-mapper") } else { None };
            e.svg(&String::from_utf8_lossy(&text), &|f, w, _| mapper.as_ref().and_then(|m| vm.call(m, &Val::Nil, &[f.into(), w.into()]).ok()).filter(|v| !matches!(v, Val::Nil)).map_or_else(|| format!("LiberationFonts/LiberationSans-{}.ttf", if w == "bold" { "Bold" } else { "Regular" }), |v| v.text())).map_err(|e| format!("{name}: {e}"))?; Ok(Val::Num(1.0))
        }));
        put(&c, "_getColor", Val::func(|_, _, a| Ok(colour(a).as_str().into()))); put(&c, "Window", nothing()); put(&c, "gui", nothing()); put(&c, "style", nothing()); put(&c, "VBoxLayout", nothing()); put(&c, "HBoxLayout", nothing());
        put(&c, "Element", class(&[("GLOBAL", 0.0), ("PARENT", 1.0), ("LOCAL", 2.0)], "Element")); put(&c, "Group", class(&[], "Group")); put(&c, "Image", class(&[], "Image")); put(&c, "Map", class(&[], "Group")); put(&c, "Canvas", class(&[], "Canvas"));
        put(&c, "Text", class(&[("TEXT", 1.0), ("BOUNDINGBOX", 2.0), ("FILLEDBOUNDINGBOX", 4.0), ("ALIGNMENT", 8.0)], "Text"));
        put(&c, "Path", class(&[("VG_CLOSE_PATH", 0.0), ("VG_MOVE_TO", 2.0), ("VG_LINE_TO", 4.0), ("VG_HLINE_TO", 6.0), ("VG_VLINE_TO", 8.0), ("VG_QUAD_TO", 10.0), ("VG_CUBIC_TO", 12.0)], "Path"));
        if let Some(Val::Hash(p)) = get(&g, "props") {
            let u = Val::hash(); for (k, nodes) in [("FromHashValue", false), ("FromHashList", false), ("FromProperty", true), ("FromPropertyHashList", true)] { put(&u, k, Val::func(move |vm, _, a| { let w = watch(arg(a, 0), arg(a, 1), arg(a, 2), nodes, vm); if k == "FromProperty" && let Val::Obj(o) = &w { o.call(vm, &w, "update", &[])?; } Ok(w) })) } put(&p, "UpdateManager", Val::Hash(u));
            put(&p, "wrapNode", Val::func(|_, _, a| Ok(arg(a, 0))));
        }
        if let Some(Val::Hash(io)) = get(&g, "io") { put(&io, "readfile", Val::func(|vm, _, a| { let p = arg(a, 0).text(); let file = vm.paths.find(&p, None).ok_or_else(|| format!("{p} is missing"))?; Ok(std::fs::read_to_string(file).unwrap_or_default().trim().into()) })) }
        // Copies every watched value into the message that carries them, as the script it stands in for does.
        put(&g, "_fetch", Val::func(|_, me, _| { if let Val::Hash(h) = me && let Some(Val::Hash(m)) = get(h, "monitored") { for (k, n) in m.borrow().iter() { if let Val::Node(n) = n { put(h, k, crate::node_value(n)) } } } Ok(Val::Nil) }));
        put(&g, "http", nothing()); put(&g, "_watched", Val::func(|_, _, a| if let Val::Hash(h) = arg(a, 0) { Ok(Val::Obj(Rc::new(Watched { vars: h, then: arg(a, 1) }))) } else { Err("_watched() needs a hash".into()) })); if let Some(Val::Hash(d)) = get(&g, "debug") { put(&d, "printerror", Val::func(|vm, _, a| { if let Val::Vec(l) = arg(a, 0) && let Some(e) = l.borrow().first() { vm.error(e.text()) } Ok(Val::Nil) })) }
        for (module, file) in [("std", "std/Vector"), ("std", "std/hash"), ("std", "std/string"), ("string", "string"), ("emesary", "emesary"), ("frame_utils", "frame_utils"), ("notifications", "notifications")] { if module == "emesary" { g.borrow_mut().remove("emesary"); } self.load(module, &shared.join(format!("Nasal/{file}.nas"))); }
        self.run("_airliner", include_str!("airliner.nas"), "airliner.nas"); self.run("_map", include_str!("map.nas"), "map.nas");
        let base = shared.join("Nasal/canvas/map/navdisplay.mfd.nas"); match std::fs::read_to_string(&base) { Ok(s) => { self.run("canvas", &s.lines().map(|l| if l.starts_with("io.include") { "" } else { l }).collect::<Vec<_>>().join("\n"), "navdisplay.mfd.nas"); } Err(e) => self.error(format!("{}: {e}", base.display())) }
    }
}
