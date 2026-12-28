//! The part of FlightGear's effect files that says what a surface is: extra textures, lightmap brightness, alpha cut-off and
//! the glow of `procedural-light` carriers.
use fdm::{Node, Props, plist::{self, Paths}};
use fgsys::expr::Expr;
use glam::Vec3;
use std::{collections::HashMap, path::{Path, PathBuf}, rc::Rc};

pub struct Effect {
    /// The name the model inherits, without leading "../".
    pub name: String,
    pub maps: Vec<(String, PathBuf)>,
    pub cutout: Option<f32>,
    /// Lightmap colour and strength, per texture channel when `by_channel`.
    pub glow: Vec<(Vec3, Expr)>,
    pub by_channel: bool,
    pub light: Option<PointLight>,
}
/// A `procedural-light`: the mesh it sits on is only a carrier for a glow at its origin.
pub struct PointLight { pub colour: Vec3, pub candela: f32, /// How far it is turned up, 0 to 1.
    pub level: Expr, pub size_m: f32, /// Model axes; `None` shines all round.
    pub direction: Option<Vec3>, pub cone_deg: f32, pub strobe: Option<(f32, f32, u32)> }

#[derive(Default)]
pub struct Effects { cache: HashMap<PathBuf, Option<Rc<Effect>>>, count: u32 }

/// Copies a branch over another, as `<overlay>` and effect inheritance do.
pub fn overlay(from: &Node, to: &Node) {
    let kids = from.children();
    if kids.is_empty() {
        match from.kind() {
            fdm::Kind::Bool => to.set_bool(from.bool()),
            fdm::Kind::Int => to.set_int(from.get() as i32),
            fdm::Kind::Number => to.set(from.get()),
            fdm::Kind::Text => to.set_untyped(&from.str()),
            fdm::Kind::None => {}
        }
    }
    for c in kids { overlay(&c, &to.child(&format!("{}[{}]", c.name(), c.index()))) }
}

fn file_of(name: &str, from: &Path, paths: &Paths) -> Option<PathBuf> {
    // The A320 names its lamps in folders that were tidied away; they are all together now.
    paths.find(&format!("{name}.eff"), Some(from)).or_else(|| paths.find(&format!("Models/Lights/{}.eff", name.rsplit('/').next()?), None))
}

impl Effects {
    /// `node` is an `<effect>` element of a model in folder `dir`.
    pub fn get(&mut self, props: &Props, paths: &Paths, node: &Node, dir: &Path, missing: &mut Vec<String>) -> Option<Rc<Effect>> {
        let name = node.find("inherits-from")?.str().trim().to_string();
        let file = file_of(&name, dir, paths);
        let plain = node.find("parameters").is_none();
        if let (Some(f), true) = (&file, plain) && let Some(e) = self.cache.get(f) { return e.clone() }
        // Collect the chain, nearest first, then lay it down from the base up.
        let mut chain = vec![];
        let (mut next, mut from) = (name.clone(), dir.to_path_buf());
        let mut names = vec![];
        while chain.len() < 12 {
            names.push(next.clone());
            let Some(f) = file_of(&next, &from, paths) else { missing.push(format!("{next}.eff")); break };
            let doc = plist::load_private(props, &f, paths, missing);
            let parent = doc.find("inherits-from").map(|n| n.str().trim().to_string());
            chain.push(doc);
            from = f.parent().unwrap_or(dir).to_path_buf();
            match parent { Some(p) if !p.is_empty() => next = p, _ => break }
        }
        self.count += 1;
        let merged = props.node(&format!("/altiport/effect[{}]", self.count));
        for doc in chain.iter().rev() { if let Some(p) = doc.find("parameters") { overlay(&p, &merged) } }
        if let Some(p) = node.find("parameters") { overlay(&p, &merged) }
        let effect = Some(Rc::new(read(props, paths, &name, &names, &merged, &from, missing)));
        if let (Some(f), true) = (file, plain) { self.cache.insert(f, effect.clone()); }
        effect
    }
}

fn value(props: &Props, n: &Node) -> Expr {
    match n.find("use") {
        Some(u) => Expr::Prop(props.node(u.str().trim())),
        None => Expr::Const(n.get()),
    }
}

fn read(props: &Props, paths: &Paths, name: &str, chain: &[String], p: &Node, dir: &Path, missing: &mut Vec<String>) -> Effect {
    let get = |k: &str| p.find(k).map(|n| value(props, &n).get());
    let on = |k: &str| get(k).is_some_and(|v| v != 0.0);
    let is = |base: &str| chain.iter().any(|c| c.ends_with(base));
    let mut name = name;
    while let Some(rest) = name.strip_prefix("../") { name = rest }

    // Which texture slot means what depends on the family of effect.
    let glass = is("Effects/glass");
    let slots: &[(u32, &str, bool)] = &[
        (2, "mask", glass && on("use-mask")),
        (2, "normalmap", !glass && on("normalmap-enabled")),
        (3, "lightmap", !glass && on("lightmap-enabled")),
        (4, "reflection", !glass && on("reflect-map-enabled")),
        (4, "dirt", !glass && on("dirt-enabled") && !on("reflect-map-enabled")),
        (7, "grain", !glass && on("grain-texture-enabled")),
    ];
    let mut maps = vec![];
    for &(slot, label, wanted) in slots {
        if !wanted { continue }
        let Some(image) = p.find(&format!("texture[{slot}]/image")) else { continue };
        let image = image.find("use").map_or_else(|| image.str(), |u| props.node(u.str().trim()).str());
        match paths.find(image.trim(), Some(dir)) {
            Some(f) => maps.push((label.to_string(), f)),
            None => missing.push(image.trim().to_string()),
        }
    }

    let by_channel = on("lightmap-multi");
    let mut glow = vec![];
    if !glass && on("lightmap-enabled") {
        for i in 0..if by_channel { 4 } else { 1 } {
            let factor = p.find(&format!("lightmap-factor[{i}]")).map_or(Expr::Const(1.0), |n| value(props, &n));
            let text = p.find(&format!("lightmap-color[{i}]")).map_or(String::new(), |n| n.str());
            let mut c = text.split_whitespace().filter_map(|w| w.parse().ok());
            let colour = Vec3::new(c.next().unwrap_or(1.0), c.next().unwrap_or(1.0), c.next().unwrap_or(1.0));
            glow.push((colour, factor));
        }
    }

    let light = is("Effects/procedural-light").then(|| {
        let n = |k: &str, d: f64| get(k).unwrap_or(d) as f32;
        // The aircraft writes its angles as sines.
        let cone = n("zero_angle", 0.7).clamp(0.0, 1.0).asin().to_degrees();
        PointLight {
            colour: Vec3::new(n("light_color_base_r", 1.0), n("light_color_base_g", 1.0), n("light_color_base_b", 1.0)),
            candela: n("intensity-cd", 100.0),
            level: p.find("intensity_scale").map_or(Expr::Const(1.0), |n| value(props, &n)),
            size_m: n("size-m", 0.1),
            direction: on("is_directional").then(|| Vec3::new(n("pointing_x", -1.0), n("pointing_y", 0.0), n("pointing_z", 0.0)).normalize_or(Vec3::NEG_X)),
            cone_deg: cone,
            strobe: on("is_strobe").then(|| (n("strobe-period-s", 1.0), n("strobe-phase-s", 0.0), n("strobe-flash-count", 1.0) as u32)),
        }
    });

    Effect { name: name.to_string(), maps, cutout: get("alpha-cutoff").filter(|&v| v > 0.0).map(|v| v as f32), glow, by_channel, light }
}
