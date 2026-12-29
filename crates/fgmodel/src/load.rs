//! Reads a model file with its sub-models into a tree, lets every animation wrap the objects it names, as SimGear does, and then
//! flattens the tree into joints and parts.
use crate::{Align, Glow, Lamp, Material, Mesh, Model, Now, Part, Text, ac3d::{self, AcMaterial}, anim::{self, Kind, Op, Painter, TexStep}, controls::Handler, effects::{self, Effect, Effects}, rig::{self, GlowRig, Hung, Joint, LampRig, Shine, Words}};
use fdm::{Node, Props, plist::{self, Paths}};
use fgsys::expr::{Cond, Expr};
use glam::{Affine3A, Mat3, Quat, Vec3};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, rc::Rc};

/// FlightGear's model axes (x back, y right, z up) into body axes.
pub(crate) fn body(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(y as f32, z as f32, x as f32) }

struct Shape { name: String, texture: Option<String>, geoms: Vec<(usize, usize, bool)>, kids: Vec<Shape> }
struct Ac { materials: Vec<AcMaterial>, root: Shape }

#[derive(Default)]
struct Item { name: String, up: Option<usize>, kids: Vec<usize>, op: Option<Op>, /// The pick handler that takes clicks on everything below.
    handler: Option<usize>, thing: Option<Thing> }
enum Thing { /// A line that an animation turns about; never drawn.
    Axis(usize), Mesh { mesh: usize, material: Material, effect: Option<Rc<Effect>> }, Text { text: Text, words: Words, local: Affine3A }, Lamp { colour: Vec3, range: f32, cone: f32, local: Affine3A, dim: Expr } }

struct Loader<'a> {
    props: &'a Props, items: Vec<Item>, /// Every item with a certain name.
    named: HashMap<String, Vec<usize>>, model: Model, effects: Effects, acs: HashMap<PathBuf, Option<Rc<Ac>>>, missing: Vec<String>, strange: HashSet<String>,
    /// The joint under which each item ended up, for those that folding struts hold on to.
    carriers: HashMap<usize, usize>,
}

pub(crate) fn load(props: &Props, paths: &Paths, file: &str) -> Result<Model, String> {
    let path = paths.find(file, None).ok_or_else(|| format!("{file} is missing"))?;
    let mut l = Loader { props, items: vec![], named: HashMap::new(), model: Model::default(), effects: Effects::default(), acs: HashMap::new(), missing: vec![], strange: HashSet::new(), carriers: HashMap::new() };
    l.model.rig.paths = paths.clone();
    let root = l.read(&path, None, 0).ok_or_else(|| format!("{file} holds no model"))?;
    l.model.rig.joints.push(Joint { parent: 0, op: Op::new(Cond::Always, Kind::Fixed(Affine3A::IDENTITY)), world: Default::default(), moved: false });
    let mut drafts = vec![];
    for i in &l.items { if let Some(Op { kind: Kind::Strut(b), .. }) = &i.op { l.carriers.insert(b.on, 0); } }
    l.flatten(root, "", 0, &mut vec![], &mut drafts);
    for (i, j) in l.model.rig.joints.iter_mut().enumerate() { if let Kind::Strut(b) = &mut j.op.kind { b.on = l.carriers[&b.on]; l.model.rig.struts.push(i) } }
    l.finish(drafts);
    let mut model = l.model;
    model.problems.extend(l.missing.into_iter().map(|m| format!("missing: {m}")));
    model.problems.extend(l.strange.into_iter().map(|t| format!("animation type '{t}' is not understood")));
    model.problems.sort();
    model.problems.dedup();
    Ok(model)
}

/// A mesh or text on its joint, before parts are joined together.
struct Draft { name: String, joint: usize, control: Option<usize>, thing: Thing }

fn number(n: &Node, k: &str, d: f64) -> f64 { n.find(k).map_or(d, |n| n.get()) }
fn text(n: &Node, k: &str) -> String { n.find(k).map_or(String::new(), |n| n.str().trim().to_string()) }
fn names(n: &Node, k: &str) -> Vec<String> { n.children_named(k).iter().map(|n| n.str().trim().to_string()).filter(|s| !s.is_empty()).collect() }
/// `<offsets>`: pitch about y, then roll about x, then heading about z, then the shift.
fn offsets(n: &Node) -> Affine3A {
    let o = |k: &str| number(n, k, 0.0);
    let turn = Quat::from_rotation_y(o("heading-deg").to_radians() as f32) * Quat::from_rotation_z(o("roll-deg").to_radians() as f32) * Quat::from_rotation_x(o("pitch-deg").to_radians() as f32);
    Affine3A::from_rotation_translation(turn, body(o("x-m"), o("y-m"), o("z-m")))
}

impl Loader<'_> {
    fn add(&mut self, item: Item) -> usize {
        let at = self.items.len();
        if !item.name.is_empty() { self.named.entry(item.name.clone()).or_default().push(at) }
        for &k in &item.kids { self.items[k].up = Some(at) }
        self.items.push(item);
        at
    }
    fn hang(&mut self, under: usize, kid: usize) { self.items[kid].up = Some(under); self.items[under].kids.push(kid) }
    fn below(&self, root: usize, mut at: usize) -> bool { while at != root { match self.items[at].up { Some(u) => at = u, None => return false } } true }

    fn read(&mut self, file: &Path, overlay: Option<&Node>, depth: u32) -> Option<usize> {
        if depth > 12 { self.missing.push(format!("{} includes itself", file.display())); return None }
        let paths = self.model.rig.paths.clone();
        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("ac")) { return self.mesh(file, &dir, &HashMap::new()) }
        let doc = plist::load_private(self.props, file, &paths, &mut self.missing);
        if let Some(o) = overlay { effects::overlay(o, &doc) }

        // The names of the objects each effect covers.
        let mut painted: HashMap<String, Rc<Effect>> = HashMap::new();
        for n in doc.children_named("effect") {
            let Some(e) = self.effects.get(self.props, &paths, &n, &dir, &mut self.missing) else { continue };
            for name in names(&n, "object-name") { painted.entry(name).or_insert_with(|| e.clone()); }
        }

        let root = self.add(Item::default());
        if let Some(o) = doc.find("offsets") { self.items[root].op = Some(Op::new(Cond::Always, Kind::Fixed(offsets(&o)))) }
        let mut textures = dir.clone();
        let own = text(&doc, "path");
        if !own.is_empty() {
            let folder = text(&doc, "texture-path");
            if !folder.is_empty() { textures = [dir.join(&folder), paths.shared.join(&folder), paths.aircraft.join(&folder)].into_iter().find(|p| p.is_dir()).unwrap_or(textures) }
            match paths.find(&own, Some(&dir)) {
                Some(f) if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("ac")) => { if let Some(k) = self.mesh(&f, &textures, &painted) { self.hang(root, k) } }
                Some(f) => { if let Some(k) = self.read(&f, None, depth + 1) { self.hang(root, k) } }
                None => self.missing.push(own),
            }
        }
        for m in doc.children_named("model") {
            let path = text(&m, "path");
            let Some(f) = paths.find(&path, Some(&dir)) else { self.missing.push(path); continue };
            let Some(kid) = self.read(&f, m.find("overlay").as_ref(), depth + 1) else { continue };
            let op = m.find("offsets").map(|o| Op::new(Cond::Always, Kind::Fixed(offsets(&o))));
            let mut item = self.add(Item { name: text(&m, "name"), kids: vec![kid], op, ..Default::default() });
            if m.find("condition").is_some() {
                let cond = self.cond(&m);
                item = self.add(Item { kids: vec![item], op: Some(Op::new(cond, Kind::Select)), ..Default::default() });
            }
            self.hang(root, item);
        }
        for t in doc.children_named("text") { if let Some(item) = self.text(&t) { let k = self.add(item); self.hang(root, k) } }
        for n in doc.children_named("light") { let item = light(self.props, &n); let k = self.add(item); self.hang(root, k) }
        // Newer models describe a lamp twice: in this way and in the older one below, which is then left out.
        let lit = doc.find("light").is_some(); let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        for a in doc.children_named("animation") {
            if text(&a, "type") == "light" { self.old_light(root, &a, &stem, !lit) } else { self.animate(root, &a, &textures) }
        }
        if let Some(script) = doc.find("nasal/load") { self.livery(root, &script.str()) }
        Some(root)
    }

    /// Newer models ask for their paint in a script: a folder, and lists of parts each with the property that names their picture.
    fn livery(&mut self, root: usize, script: &str) {
        let quoted = |s: &str| s.split('"').skip(1).step_by(2).map(String::from).collect::<Vec<_>>();
        let Some(folder) = script.split("canvas_livery_update.init(").nth(1).and_then(|s| quoted(s).into_iter().next()) else { return };
        let dir = self.model.rig.paths.aircraft.join(folder); let mut parts = vec![];
        for line in script.lines() {
            if let Some((_, list)) = line.split_once("elements = [") { parts = quoted(list) }
            let Some((_, call)) = line.split_once("createTarget(") else { continue }; let Some(from) = quoted(call).into_iter().nth(1) else { continue };
            let cfg = self.props.node(&format!("/altiport/livery[{}]", self.items.len())); cfg.child("type").set_str("material"); cfg.child("texture-prop").set_str(&from);
            for (i, p) in parts.iter().enumerate() { cfg.child(&format!("object-name[{i}]")).set_str(p) }
            self.animate(root, &cfg, &dir);
        }
    }

    fn cond(&mut self, n: &Node) -> Cond { Cond::of(self.props, n).unwrap_or_else(|e| { self.missing.push(format!("condition: {e}")); Cond::Always }) }

    fn mesh(&mut self, file: &Path, textures: &Path, painted: &HashMap<String, Rc<Effect>>) -> Option<usize> {
        let ac = match self.acs.get(file) {
            Some(a) => a.clone(),
            None => {
                let parsed = std::fs::read(file).map_err(|e| e.to_string()).and_then(|b| ac3d::parse(&String::from_utf8_lossy(&b)));
                let ac = match parsed {
                    Ok(ac) => Some(Rc::new(Ac { materials: ac.materials, root: shape(ac.root, &mut self.model.meshes) })),
                    Err(e) => { self.missing.push(format!("{}: {e}", file.display())); None }
                };
                self.acs.insert(file.into(), ac.clone());
                ac
            }
        }?;
        // Pictures lie in the folder the model asks for, or else next to the shapes.
        let beside = file.parent().unwrap_or(textures);
        Some(self.objects(&ac, &ac.root, None, None, [textures, beside], painted))
    }
    fn objects(&mut self, ac: &Ac, o: &Shape, texture: Option<usize>, effect: Option<Rc<Effect>>, dirs: [&Path; 2], painted: &HashMap<String, Rc<Effect>>) -> usize {
        let texture = match &o.texture {
            Some(name) => {
                let found = dirs.iter().find_map(|dir| rig::texture(name, dir, &self.model.rig.paths, &mut self.model.rig.known, &mut self.model.textures));
                if found.is_none() && !name.is_empty() { self.missing.push(name.clone()) }
                found
            }
            None => texture,
        };
        let effect = painted.get(&o.name).cloned().or(effect);
        let item = self.add(Item { name: o.name.clone(), ..Default::default() });
        for &(mesh, material, two_sided) in &o.geoms {
            let Some(m) = ac.materials.get(material).or(ac.materials.first()) else { continue };
            let mut maps = vec![];
            if let Some(e) = &effect {
                for (name, file) in &e.maps { if let Some(t) = rig::texture(&file.to_string_lossy(), dirs[0], &self.model.rig.paths, &mut self.model.rig.known, &mut self.model.textures) { maps.push((name.clone(), t)) } }
            }
            // The A350's author left the covers of the overhead panel white; they get the grey of the panels between them.
            let bare = texture.is_none() && dirs[1].ends_with("A350XWB/Models/flightdeck/overhead") && m.diffuse.min_element() > 0.99;
            // One of them is a row of brackets that belongs behind the panel but hangs into the cockpit.
            if bare && o.name == "Cube.020" { continue }
            let material = Material {
                diffuse: if bare { Vec3::new(0.40, 0.43, 0.45) } else { m.diffuse }, ambient: m.ambient, emission: m.emission, specular: m.specular, shininess: m.shininess, alpha: m.alpha, texture, two_sided,
                effect: effect.as_ref().map(|e| e.name.clone()), maps, cutout: effect.as_ref().and_then(|e| e.cutout), no_shadow: false,
                glow: effect.as_ref().map_or([Vec3::ZERO; 4], |e| Shine::read(e)), glow_by_channel: effect.as_ref().is_some_and(|e| e.by_channel),
            };
            let k = self.add(Item { thing: Some(Thing::Mesh { mesh, material, effect: effect.clone() }), ..Default::default() });
            self.hang(item, k);
        }
        for kid in &o.kids { let k = self.objects(ac, kid, texture, effect.clone(), dirs, painted); self.hang(item, k) }
        item
    }

    fn text(&mut self, n: &Node) -> Option<Item> {
        if n.find("draw-text").is_some_and(|d| !d.bool()) { return None }
        let words = match text(n, "type").as_str() {
            "" | "literal" => Words::Fixed(n.find("text").map_or(String::new(), |t| t.str())),
            kind => {
                let from = self.props.node(&text(n, "property"));
                let format = n.find("format").map_or(String::new(), |f| f.str());
                if kind == "number-value" { Words::Number { from, scale: number(n, "scale", 1.0), offset: number(n, "offset", 0.0), format: if format.is_empty() { "%f".into() } else { format } } }
                else { Words::Text { from, format: if format.is_empty() { "%s".into() } else { format } } }
            }
        };
        // Which way the words face, turned so that they read along x with y up.
        let face = match text(n, "axis-alignment").as_str() {
            "yz-plane" => Mat3::IDENTITY,
            "reversed-yz-plane" => Mat3::from_cols(-Vec3::X, Vec3::Y, -Vec3::Z),
            "xz-plane" => Mat3::from_cols(Vec3::Z, Vec3::Y, -Vec3::X),
            "reversed-xz-plane" => Mat3::from_cols(-Vec3::Z, Vec3::Y, Vec3::X),
            "reversed-xy-plane" => Mat3::from_cols(-Vec3::Z, Vec3::X, -Vec3::Y),
            _ => Mat3::from_cols(Vec3::Z, Vec3::X, Vec3::Y),
        };
        let place = n.find("offsets").map_or(Affine3A::IDENTITY, |o| offsets(&o)) * Affine3A::from_mat3(face);
        let how = text(n, "alignment");
        let align = if how.starts_with("right") { Align::Right } else if how.starts_with("center") { Align::Centre } else { Align::Left };
        // From the baseline to the line the text is hung by, as a share of the letter height.
        let rise = if how.ends_with("top") { 0.75 } else if how.ends_with("center") { 0.36 } else if how.ends_with("-bottom") { -0.2 } else { 0.0 };
        let font = Some(text(n, "font")).filter(|f| !f.is_empty()).unwrap_or("Helvetica.txf".into());
        let text = Text { font, size: number(n, "character-size", 1.0) as f32, aspect: number(n, "character-aspect-ratio", 1.0) as f32, align, rise, colour: Vec3::ONE };
        Some(Item { name: Some(self::text(n, "name")).filter(|s| !s.is_empty()).unwrap_or("text".into()), thing: Some(Thing::Text { text, words, local: place }), ..Default::default() })
    }

    /// Every item with one of these names somewhere below `root`.
    fn called(&self, root: usize, objects: &[String]) -> Vec<usize> { objects.iter().flat_map(|n| self.named.get(n).cloned().unwrap_or_default()).filter(|&i| i != root && self.items[i].up.is_some() && self.below(root, i)).collect() }
    /// A light given as an animation: the object it names is only the space it fills and is never seen.
    fn old_light(&mut self, root: usize, cfg: &Node, file: &str, wanted: bool) {
        for at in self.called(root, &names(cfg, "object-name")) {
            self.items[at].kids.clear(); self.items[at].thing = None;
            if wanted { let lamp = old_light(self.props, cfg, file); let k = self.add(lamp); self.hang(at, k) }
        }
    }
    /// Lets one `<animation>` wrap the objects it names, anywhere below `root`.
    fn animate(&mut self, root: usize, cfg: &Node, textures: &Path) {
        let kind = text(cfg, "type");
        let label = text(cfg, "name");
        let mut objects = names(cfg, "object-name");
        // In FlightGear this throws the objects away for good, and models count on it.
        if kind == "select" && cfg.find("condition").is_none() {
            for k in self.called(root, &objects) { let up = self.items[k].up.take().unwrap(); self.items[up].kids.retain(|&x| x != k) }
            return
        }
        let (mut op, mut handler, mut hide) = (None, None, false);
        let cond = self.cond(cfg);
        let turn = |l: &mut Self, objects: &[String]| {
            let (centre, axis) = l.hinge(root, cfg, objects)?;
            Some((anim::value(l.props, cfg, "-deg", &mut l.missing), centre, axis))
        };
        match kind.as_str() {
            "" | "none" | "null" => {}
            "rotate" | "knob" => if let Some((value, centre, axis)) = turn(self, &objects) { op = Some(Kind::Rotate { value, centre, axis }) },
            "spin" => if let Some((rpm, centre, axis)) = turn(self, &objects) { op = Some(Kind::Spin { rpm, centre, axis, angle: number(cfg, "starting-position-deg", 0.0) }) },
            "translate" | "slider" => if let Some((_, axis)) = self.hinge(root, cfg, &objects) { op = Some(Kind::Translate { value: anim::value(self.props, cfg, "-m", &mut self.missing), axis }) },
            "scale" => op = Some(Kind::Scale { values: Box::new(anim::scale_values(self.props, cfg, &mut self.missing)), centre: centre(cfg) }),
            "dist-scale" => op = Some(Kind::DistScale { value: anim::value(self.props, cfg, "", &mut self.missing), centre: centre(cfg), min: number(cfg, "min", 0.0) as f32, max: number(cfg, "max", f32::MAX as f64) as f32 }),
            "flash" => {
                let axis = body(number(cfg, "axis/x", 0.0), number(cfg, "axis/y", 0.0), number(cfg, "axis/z", 1.0)).normalize_or(Vec3::Y);
                let n = |k: &str, d: f64| number(cfg, k, d) as f32;
                op = Some(Kind::Flash { centre: centre(cfg), axis, power: n("power", 1.0), factor: n("factor", 1.0), offset: n("offset", 0.0), min: n("min", 0.0), max: n("max", 1.0), both: cfg.find("two-sides").is_some_and(|b| b.bool()) });
            }
            "billboard" => op = Some(Kind::Billboard { centre: Vec3::ZERO, spherical: cfg.find("spherical").is_none_or(|s| s.bool()) }),
            "range" => {
                let limit = |k: &str, d: f64| match cfg.find(&format!("{k}-property")) { Some(p) => Expr::Many(fgsys::expr::Fold::Prod, vec![Expr::Prop(self.props.node(p.str().trim())), Expr::Const(number(cfg, &format!("{k}-factor"), 1.0))]), None => Expr::Const(number(cfg, &format!("{k}-m"), d)) };
                op = Some(Kind::Range { centre: Vec3::ZERO, min: limit("min", 0.0), max: limit("max", f64::INFINITY) });
            }
            "select" => op = Some(Kind::Select),
            "noshadow" => op = Some(Kind::NoShadow),
            "textranslate" => op = Some(Kind::Tex(vec![TexStep::read(self.props, cfg, false)])),
            "texrotate" => op = Some(Kind::Tex(vec![TexStep::read(self.props, cfg, true)])),
            "texmultiple" => op = Some(Kind::Tex(cfg.children_named("transform").iter().map(|t| TexStep::read(self.props, t, text(t, "subtype") == "texrotate")).collect())),
            "material" => {
                let mut p = Painter::read(self.props, cfg, textures);
                if let Some(t) = cfg.find("texture") {
                    p.texture = rig::texture(&t.str(), textures, &self.model.rig.paths, &mut self.model.rig.known, &mut self.model.textures);
                    // Where a livery names the picture, this is only an example that some models do not have.
                    if p.texture.is_none() && p.swap.is_none() { self.missing.push(t.str()) }
                }
                op = Some(Kind::Paint(Box::new(p)));
            }
            "locked-track" => {
                let place = |k: &str| cfg.find(k).map(|_| body(number(cfg, &format!("{k}/x-m"), 0.0), number(cfg, &format!("{k}/y-m"), 0.0), number(cfg, &format!("{k}/z-m"), 0.0)));
                let axis = body(number(cfg, "lock-axis/x", 0.0), number(cfg, "lock-axis/y", 0.0), number(cfg, "lock-axis/z", 0.0)).try_normalize();
                let on = self.called(root, &names(cfg, "target-name")).first().copied(); let (Some(tip), Some(axis), Some(on)) = (place("target-center"), axis, on) else { self.strange.insert("locked-track without an axis or target".into()); return }; let elbow = place("slave-center").unwrap_or(tip);
                let bar = |second| Kind::Strut(Box::new(anim::Strut { root: centre(cfg), elbow, tip, axis, second, on, now: tip }));
                let slave = Item { name: label.clone(), op: Some(Op::new(Cond::Always, bar(true))), ..Default::default() }; self.wrap(root, &names(cfg, "slave-name"), &slave, &mut HashSet::new());
                op = Some(bar(false));
            }
            "alpha-test" => op = Some(Kind::Cutout(number(cfg, "alpha-factor", 0.0) as f32)),
            "blend" => op = Some(Kind::Blend(anim::value(self.props, cfg, "", &mut self.missing))),
            "pick" | "touch" => {}
            // Shows its objects in turn. Only the arrow of the tutorials uses it, and it is always hidden.
            "timed" => return,
            // The old way to make window glass. The other old shader, chrome, is only used where an effect has replaced it.
            "shader" => {
                if !text(cfg, "texture").contains("glass") { return }
                let mut todo = self.called(root, &objects);
                while let Some(at) = todo.pop() { todo.extend(&self.items[at].kids); if let Some(Thing::Mesh { material, .. }) = &mut self.items[at].thing { material.effect.get_or_insert("shader/glass".into()); } }
                return
            }
            other => { self.strange.insert(other.into()); return }
        }
        if matches!(kind.as_str(), "pick" | "touch" | "knob" | "slider") {
            hide = cfg.find("visible").is_some_and(|v| !v.bool());
            let mut h = Handler::read(self.props, cfg, &mut self.missing);
            h.label = readable(objects.first().map_or(&label, |o| o));
            self.model.rig.controls.handlers.push(h);
            handler = Some(self.model.rig.controls.handlers.len() - 1);
        }
        let cond = if handler.is_some() { Cond::Always } else { cond };
        let make = |op: Option<Kind>| Item { name: label.clone(), op: op.map(|k| Op::new(cond.clone(), k)), handler, ..Default::default() };
        // A knob that is hidden turns nothing anyone can see, so one joint is always enough.
        let wrap = make(if hide { Some(Kind::Hidden) } else { op });
        objects.dedup();
        let mut done = HashSet::new();
        if objects.is_empty() { let at = self.add(wrap); for k in std::mem::take(&mut self.items[root].kids) { self.hang(at, k) } self.hang(root, at) } else { self.wrap(root, &objects, &wrap, &mut done) }
        // Stand-ins take clicks for a knob but are never seen and do not turn.
        let proxies = names(cfg, "proxy-name");
        if handler.is_some() && !proxies.is_empty() { self.wrap(root, &proxies, &make(Some(Kind::Hidden)), &mut done) }
    }
    /// Moves every item with one of these names under a new item, which later animations then find in between. Items side by side share one.
    fn wrap(&mut self, root: usize, objects: &[String], wrap: &Item, done: &mut HashSet<usize>) {
        let mut made: HashMap<usize, usize> = HashMap::new();
        for name in objects {
            for kid in self.named.get(name).cloned().unwrap_or_default() {
                let Some(group) = self.items[kid].up else { continue };
                if kid == root || !self.below(root, kid) || !done.insert(kid) { continue }
                let at = *made.entry(group).or_insert_with(|| self.add(Item { name: wrap.name.clone(), op: wrap.op.clone(), handler: wrap.handler, ..Default::default() }));
                self.items[group].kids.retain(|&k| k != kid);
                self.hang(at, kid);
                if self.items[at].up.is_none() { self.hang(group, at) }
            }
        }
    }

    /// Centre and direction of a turn or shift, given as numbers, as two points or as a line drawn in the model.
    fn hinge(&mut self, root: usize, cfg: &Node, objects: &[String]) -> Option<(Vec3, Vec3)> {
        let n = |k: &str| number(cfg, k, 0.0);
        if cfg.find("axis/x1-m").is_some() || cfg.find("axis/x2-m").is_some() {
            let (a, b) = (body(n("axis/x1-m"), n("axis/y1-m"), n("axis/z1-m")), body(n("axis/x2-m"), n("axis/y2-m"), n("axis/z2-m")));
            return Some((if cfg.find("center").is_some() { centre(cfg) } else { (a + b) / 2.0 }, (b - a).try_normalize()?));
        }
        let mut line = text(cfg, "axis/object-name");
        if line.is_empty() {
            if cfg.find("axis").is_some() { return Some((centre(cfg), body(n("axis/x"), n("axis/y"), n("axis/z")).try_normalize()?)) }
            line = format!("{}-axis", objects.first()?);
        }
        let found = self.named.get(&line).and_then(|v| v.iter().copied().find(|&i| self.items[i].op.is_none() && self.below(root, i)));
        // Controls that only take drags name no axis, and then nothing moves.
        let Some(item) = found else { if cfg.find("axis/object-name").is_some() { self.missing.push(format!("axis '{line}'")) } return None };
        let mesh = self.first_mesh(item)?;
        let m: &Mesh = &self.model.meshes[mesh];
        let end = |k: usize| m.indices.get(k).and_then(|&i| m.positions.get(i as usize)).or_else(|| m.positions.get(k)).map(|&p| Vec3::from(p));
        let (v1, v2) = (end(0)?, end(1)?);
        // SimGear (LineCollector::addLine) does not go by the order in the file: the hinge runs from its rear end to its front one, and from the second point to the first if neither lies further back.
        let (a, b) = if v1.z > v2.z { (v1, v2) } else { (v2, v1) };
        self.items[item].kids.clear();
        self.items[item].thing = Some(Thing::Axis(mesh));
        Some((if cfg.find("center").is_some() { centre(cfg) } else { (a + b) / 2.0 }, (b - a).try_normalize()?))
    }
    fn first_mesh(&self, at: usize) -> Option<usize> { if let Some(Thing::Mesh { mesh, .. } | Thing::Axis(mesh)) = &self.items[at].thing { return Some(*mesh) } self.items[at].kids.iter().find_map(|&k| self.first_mesh(k)) }

    fn flatten(&mut self, at: usize, name: &str, joint: usize, chain: &mut Vec<usize>, out: &mut Vec<Draft>) {
        let item = std::mem::take(&mut self.items[at]);
        let mut joint = joint;
        let name = if item.name.is_empty() { name } else { &item.name };
        if let Some(c) = self.carriers.get_mut(&at) { *c = joint }
        if let Some(op) = item.op { self.model.rig.joints.push(Joint { parent: joint, op, world: Default::default(), moved: false }); joint = self.model.rig.joints.len() - 1 }
        let own = item.handler.filter(|&h| self.model.rig.controls.handlers[h].acts());
        if let Some(h) = own { chain.insert(0, h) }
        if let Some(thing) = item.thing {
            let control = (!chain.is_empty()).then(|| {
                let c = &mut self.model.rig.controls; let moves = c.moves(chain, name);
                c.chains.iter().position(|k| k == chain).unwrap_or_else(|| {
                    c.chains.push(chain.clone());
                    self.model.controls.push(crate::Control { name: c.handlers[chain[0]].label.clone(), turns: chain.iter().any(|&h| c.handlers[h].turns()), lever: chain.iter().find_map(|&h| c.handlers[h].lever), moves });
                    c.chains.len() - 1
                })
            });
            out.push(Draft { name: name.into(), joint, control, thing });
        }
        for k in item.kids { self.flatten(k, name, joint, chain, out) }
        if own.is_some() { chain.remove(0); }
    }

    /// Turns drafts into parts. Meshes on the same joint with the same surface become one, which saves most of the drawing calls.
    fn finish(&mut self, drafts: Vec<Draft>) {
        self.model.move_joints(0.0, Vec3::ZERO, true);
        // Whether a surface below this joint can change.
        let mut live: Vec<bool> = vec![];
        for j in &self.model.rig.joints {
            let own = match &j.op.kind { Kind::Paint(p) => p.is_live(), Kind::Blend(_) => true, _ => false };
            live.push(own || live.get(j.parent).copied().unwrap_or(false));
        }
        let mut surfaces: Vec<Material> = vec![];
        let mut groups: HashMap<(usize, Option<usize>, usize, bool), usize> = HashMap::new();
        let mut shines: HashMap<*const Effect, usize> = HashMap::new();
        // The meshes that make up each part.
        let mut made: Vec<Vec<usize>> = vec![];
        for d in drafts {
            let world = self.model.rig.joints[d.joint].world;
            match d.thing {
                Thing::Axis(_) => {}
                Thing::Mesh { effect: Some(effect), .. } if effect.light.is_some() => {
                    let light = effect.light.as_ref().unwrap();
                    self.model.glows.push(Glow { name: d.name, place: Affine3A::IDENTITY, colour: light.colour, candela: light.candela, size_m: light.size_m, direction: light.direction.map(|v| body(v.x as f64, v.y as f64, v.z as f64)), cone_deg: light.cone_deg, level: 0.0 });
                    self.model.rig.glows.push(GlowRig { joint: d.joint, local: Affine3A::IDENTITY, effect: Some(effect), dim: Expr::Const(1.0) });
                }
                // A picture of a glow on a card, from before there were real ones.
                Thing::Mesh { mesh, .. } if d.name.ends_with("-light-plate") => {
                    let (colour, candela, direction) = match d.name.split('-').next().unwrap() { "red" => (Vec3::new(1.0, 0.1, 0.05), 60.0, None), "green" => (Vec3::new(0.05, 1.0, 0.3), 60.0, None), "blue" => (Vec3::new(0.2, 0.4, 1.0), 60.0, None), "lnd" => (Vec3::new(1.0, 0.95, 0.85), 20_000.0, Some(Vec3::NEG_Z)), _ => (Vec3::ONE, 150.0, None) };
                    let at = &self.model.meshes[mesh].positions; let middle = at.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / at.len().max(1) as f32;
                    self.model.glows.push(Glow { name: d.name, place: Affine3A::IDENTITY, colour, candela, size_m: 0.06, direction, cone_deg: 50.0, level: 0.0 });
                    self.model.rig.glows.push(GlowRig { joint: d.joint, local: Affine3A::from_translation(middle), effect: None, dim: Expr::Const(1.0) });
                }
                // The renderer throws real shadows.
                Thing::Mesh { effect: Some(effect), .. } if effect.name.ends_with("Effects/shadow") => {}
                Thing::Mesh { mesh, material, effect } => {
                    let shine = effect.filter(|e| e.glow.iter().any(|g| !matches!(g.1, Expr::Const(_)))).map(|e| *shines.entry(Rc::as_ptr(&e)).or_insert_with(|| {
                        self.model.rig.shine.push(Shine { now: Shine::read(&e), effect: e, changed: false });
                        self.model.rig.shine.len() - 1
                    }));
                    let changes = live[d.joint] || shine.is_some();
                    let material = if live[d.joint] { Material { no_shadow: world.no_shadow, ..material } } else { rig::settled(&material, &world) };
                    let clear = material.alpha < 0.999 || material.effect.as_ref().is_some_and(|e| e.contains("glass") || e.contains("transparent"));
                    let surface = surfaces.iter().position(|s| *s == material).unwrap_or_else(|| { surfaces.push(material.clone()); surfaces.len() - 1 });
                    let lines = self.model.meshes[mesh].lines;
                    // See-through parts stay apart, because they are sorted by distance.
                    if !clear && let Some(&g) = groups.get(&(d.joint, d.control, surface, lines)) { made[g].push(mesh); continue }
                    groups.insert((d.joint, d.control, surface, lines), self.model.parts.len());
                    made.push(vec![mesh]);
                    self.part(Part { name: d.name, mesh: 0, material, live_material: changes, text: None, control: d.control }, Hung { joint: d.joint, local: Affine3A::IDENTITY, words: None, shine });
                }
                Thing::Text { text, words, local } => {
                    let material = if live[d.joint] { blank_material() } else { rig::settled(&blank_material(), &world) };
                    made.push(vec![]);
                    self.part(Part { name: d.name, mesh: 0, material, live_material: live[d.joint], text: Some(text), control: d.control }, Hung { joint: d.joint, local, words: Some(words), shine: None });
                }
                Thing::Lamp { colour, range, cone, local, dim } => {
                    self.model.lamps.push(Lamp { name: d.name, place: Affine3A::IDENTITY, colour, range_m: range, cone: Some(cone), level: 0.0 });
                    self.model.rig.lamps.push(LampRig { joint: d.joint, local, dim });
                }
            }
        }
        let mut old: Vec<Mesh> = std::mem::take(&mut self.model.meshes);
        let mut uses = vec![0; old.len()];
        for m in made.iter().flatten() { uses[*m] += 1 }
        let mut kept: HashMap<usize, usize> = HashMap::new();
        for (part, meshes) in self.model.parts.iter_mut().zip(made) {
            let &[first, ref more @ ..] = meshes.as_slice() else { continue };
            if more.is_empty() && let Some(&k) = kept.get(&first) { part.mesh = k; continue }
            let mut mesh = if uses[first] == 1 { std::mem::take(&mut old[first]) } else { old[first].clone() };
            for &m in more {
                let (base, m) = (mesh.positions.len() as u32, &old[m]);
                mesh.positions.extend(&m.positions); mesh.normals.extend(&m.normals); mesh.uvs.extend(&m.uvs);
                mesh.indices.extend(m.indices.iter().map(|i| i + base));
            }
            part.mesh = self.model.meshes.len();
            self.model.meshes.push(mesh);
            if more.is_empty() { kept.insert(first, part.mesh); }
        }
        self.model.refresh(0.0, Vec3::ZERO, true);
    }
    fn part(&mut self, part: Part, hung: Hung) { self.model.parts.push(part); self.model.now.push(Now { ..rig::blank() }); self.model.rig.hung.push(hung) }
}

fn shape(o: ac3d::Object, meshes: &mut Vec<Mesh>) -> Shape {
    // The digits on the Dreamliner's maps are cut out a little too high, which takes their feet off.
    let high = |g: &ac3d::Geom| o.texture.as_ref().is_some_and(|t| t.ends_with("digits.png")) && !g.mesh.uvs.is_empty() && g.mesh.uvs.iter().all(|u| (u[1] - 0.8915).abs() < 0.0005 || (u[1] - 0.9773).abs() < 0.0005);
    let geoms: Vec<_> = o.geoms.into_iter().map(|mut g| { if high(&g) { for u in &mut g.mesh.uvs { u[1] += 0.0196 } } meshes.push(g.mesh); (meshes.len() - 1, g.material, g.two_sided) }).collect();
    Shape { name: o.name, texture: o.texture, geoms, kids: o.kids.into_iter().map(|k| shape(k, meshes)).collect() }
}
fn centre(cfg: &Node) -> Vec3 { body(number(cfg, "center/x-m", 0.0), number(cfg, "center/y-m", 0.0), number(cfg, "center/z-m", 0.0)) }
fn blank_material() -> Material { Material { diffuse: Vec3::ONE, ambient: Vec3::ONE, emission: Vec3::ZERO, specular: Vec3::ZERO, shininess: 0.0, alpha: 1.0, texture: None, two_sided: true, effect: None, maps: vec![], cutout: None, no_shadow: true, glow: [Vec3::ZERO; 4], glow_by_channel: false } }

/// A `<light>`: position and the point it looks at, or angles.
fn light(props: &Props, n: &Node) -> Item {
    let v = |k: &str| { let c = |a: &str| number(n, &format!("{k}/{a}"), 0.0); body(c("x-m"), c("y-m"), c("z-m")) };
    let at = v("position");
    let aim = match n.find("direction/lookat-x-m") {
        Some(_) => body(number(n, "direction/lookat-x-m", 0.0), number(n, "direction/lookat-y-m", 0.0), number(n, "direction/lookat-z-m", 0.0)) - at,
        None => { let o = |k: &str| number(n, &format!("direction/{k}"), 0.0).to_radians() as f32; Quat::from_rotation_y(o("heading-deg")) * Quat::from_rotation_z(o("roll-deg")) * Quat::from_rotation_x(o("pitch-deg")) * Vec3::NEG_Y }
    }.normalize_or(Vec3::NEG_Z);
    let channel = |k: &str| number(n, &format!("diffuse/{k}"), 1.0) as f32;
    let dim = match n.find("dim-factor") {
        Some(d) => Expr::Many(fgsys::expr::Fold::Prod, vec![d.find("property").map_or(Expr::Const(1.0), |p| Expr::Prop(props.node(p.str().trim()))), Expr::Const(number(&d, "factor", 1.0))]),
        None => Expr::Const(1.0),
    };
    let local = Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::NEG_Z, aim), at);
    let cone = if text(n, "type") == "point" { 180.0 } else { number(n, "spot-cutoff", 45.0) as f32 };
    Item { name: text(n, "name"), thing: Some(Thing::Lamp { colour: Vec3::new(channel("r"), channel("g"), channel("b")), range: number(n, "range-m", 10.0) as f32, cone, local, dim }), ..Default::default() }
}

/// The same from a `light` animation, whose direction is given as a vector.
fn old_light(props: &Props, n: &Node, file: &str) -> Item {
    let v = |k: &str| body(number(n, &format!("{k}/x"), 0.0), number(n, &format!("{k}/y"), 0.0), number(n, &format!("{k}/z"), 0.0));
    let colour = |c: &str| number(n, &format!("diffuse/{c}"), 1.0).max(number(n, &format!("ambient/{c}"), 0.0)) as f32;
    let colour = Vec3::new(colour("r"), colour("g"), colour("b")); let colour = colour / colour.max_element().max(0.01);
    let dim = n.find("dim-factor").map_or(Expr::Const(1.0), |d| { let f = |k: &str, or: f64| number(&d, k, or);
        let input = d.find("property").map_or(Expr::Const(1.0), |p| Expr::Prop(props.node(p.str().trim())));
        Expr::Clip(Box::new(Expr::Many(fgsys::expr::Fold::Sum, vec![Expr::Many(fgsys::expr::Fold::Prod, vec![input, Expr::Const(f("factor", 1.0))]), Expr::Const(f("offset", 0.0))])), f("min", 0.0), f("max", 1.0)) });
    let cone = if text(n, "light-type") == "point" { 180.0 } else { number(n, "cutoff", 45.0) as f32 };
    let local = Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::NEG_Z, v("direction").normalize_or(Vec3::NEG_Z)), v("position"));
    Item { name: file.into(), thing: Some(Thing::Lamp { colour, range: number(n, "far-m", 5.0) as f32, cone, local, dim }), ..Default::default() }
}

/// "FlapLever_01" as a person would write it: "Flap lever". Abbreviations keep their capitals.
fn readable(name: &str) -> String {
    // The pedestal and the gear panel of the Airbus, whose parts have names only their author knows.
    for (part, words) in [("SpdBrk", "Speed brakes"), ("ParkBrk", "Parking brake"), ("Lcutoff", "Engine 1 master switch"), ("Rcutoff", "Engine 2 master switch"), ("eng_mode", "Engine start selector"), ("trim_wheel", "Pitch trim wheel"), ("RudderTrim", "Rudder trim"), ("thr_l_button", "Autothrust off"), ("thr_r_button", "Autothrust off"), ("gravity_gear", "Gear by hand")] { if name == part { return words.into() } }
    let mut words: Vec<String> = vec![];
    for piece in name.split(|c: char| !c.is_alphanumeric()) {
        let c: Vec<char> = piece.trim_end_matches(|c: char| c.is_ascii_digit()).chars().collect();
        let mut start = 0;
        for i in 1..=c.len() {
            let next_word = i < c.len() && c[i].is_uppercase() && (c[i - 1].is_lowercase() || c.get(i + 1).is_some_and(|n| n.is_lowercase()));
            if i == c.len() || next_word { words.push(c[start..i].iter().collect()); start = i }
        }
    }
    for w in &mut words { if w.chars().any(char::is_lowercase) { *w = w.to_lowercase() } }
    let text = words.join(" ");
    let mut c = text.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

#[cfg(test)]
mod tests {
    #[test] fn names_read_well() { assert_eq!((super::readable("FlapLever_01"), super::readable("KnobsADF"), super::readable("AIHorizon")), ("Flap lever".into(), "Knobs ADF".into(), "AI horizon".into())); }
}
