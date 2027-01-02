//! The moving side of a loaded model: a chain of joints, each doing one animation, and what hangs on them.
use crate::{Material, Model, Now, anim::{self, Kind, Op, State, View}, controls::Controls, effects::Effect, format::{Arg, printf}};
use fdm::{Node, plist::Paths};
use fgsys::expr::Expr;
use glam::{Affine3A, Vec3};
use std::{collections::HashMap, path::{Path, PathBuf}, rc::Rc};

pub(crate) struct Joint { /// Always earlier in the list; joint 0 is its own parent.
    pub parent: usize, pub op: Op, pub world: State, pub moved: bool }
/// Where the words of a text part come from.
pub(crate) enum Words { Fixed(String), Number { from: Node, scale: f64, offset: f64, format: String }, Text { from: Node, format: String } }
impl Words {
    fn get(&self) -> String {
        match self {
            Words::Fixed(s) => s.clone(),
            Words::Number { from, scale, offset, format } => printf(format, &[Arg::Num(from.get() * scale + offset)]),
            Words::Text { from, format } => printf(format, &[Arg::Str(from.str())]),
        }
    }
}
/// What the rig knows about a part beyond what the renderer sees.
pub(crate) struct Hung { pub joint: usize, /// Fixed turn and shift below the joint, for texts.
    pub local: Affine3A, pub words: Option<Words>, /// Index into [`Rig::shine`].
    pub shine: Option<usize> }
/// The lightmap strength of one effect, shared by all its parts.
pub(crate) struct Shine { pub effect: Rc<Effect>, pub now: [Vec3; 4], pub changed: bool }
impl Shine {
    pub fn read(effect: &Effect) -> [Vec3; 4] {
        std::array::from_fn(|i| effect.glow.get(i).map_or(Vec3::ZERO, |(colour, strength)| *colour * strength.get().max(0.0) as f32))
    }
}
pub(crate) struct LampRig { pub joint: usize, pub local: Affine3A, pub dim: Expr }
/// Without an effect the bulb is on whenever it shows.
pub(crate) struct GlowRig { pub joint: usize, pub local: Affine3A, pub effect: Option<Rc<Effect>>, pub dim: Expr }

#[derive(Default)]
pub(crate) struct Rig {
    pub joints: Vec<Joint>, pub hung: Vec<Hung>, pub shine: Vec<Shine>, pub lamps: Vec<LampRig>, pub glows: Vec<GlowRig>, pub controls: Controls,
    /// Joints that are bars of folding struts.
    pub struts: Vec<usize>,
    pub paths: Paths, pub known: HashMap<PathBuf, usize>, pub clock: f64,
}

impl Rig {
    pub fn spin(&self, mut at: usize) -> Option<(Vec3, Vec3)> {
        let mut sum: Option<(Vec3, Vec3)> = None;
        loop {
            let j = &self.joints[at]; let up = (j.parent < at).then_some(j.parent);
            if let Kind::Spin { rpm, axis, centre, .. } = &j.op.kind && j.op.cond.test() { let over = up.map_or(Affine3A::IDENTITY, |p| self.joints[p].world.place); sum.get_or_insert((Vec3::ZERO, over.transform_point3(*centre))).0 += over.transform_vector3(*axis).normalize_or_zero() * (rpm.get() * std::f64::consts::TAU / 60.0) as f32 }
            match up { Some(p) => at = p, None => return sum }
        }
    }
}
/// Finds a texture as the model names it and gives it a number.
pub(crate) fn texture(name: &str, dir: &Path, paths: &Paths, known: &mut HashMap<PathBuf, usize>, textures: &mut Vec<PathBuf>) -> Option<usize> {
    let name = name.trim().replace('\\', "/");
    // Some meshes still name a folder on their author's disk.
    // Liveries come in several sizes, each in a folder of its own.
    let sized = || ["4k", "2k"].into_iter().map(|k| dir.join(k).join(&name)).find(|f| f.is_file());
    let file = paths.find(&name, Some(dir)).or_else(sized).or_else(|| paths.find(name.rsplit('/').next()?, Some(dir)))?;
    Some(*known.entry(file.clone()).or_insert_with(|| { textures.push(file); textures.len() - 1 }))
}

impl Model {
    pub(crate) fn move_joints(&mut self, dt: f64, eye: Vec3, all: bool) {
        let rig = &mut self.rig;
        rig.clock += dt;
        for &i in &rig.struts {
            let Kind::Strut(b) = &rig.joints[i].op.kind else { continue }; let up = if rig.joints[i].parent < i { rig.joints[rig.joints[i].parent].world.place } else { Affine3A::IDENTITY };
            let now = if all { b.tip } else { (up.inverse() * rig.joints[b.on].world.place).transform_point3(b.tip) }; let Kind::Strut(b) = &mut rig.joints[i].op.kind else { continue }; b.now = now;
        }
        for i in 0..rig.joints.len() {
            let (before, rest) = rig.joints.split_at_mut(i);
            let joint = &mut rest[0];
            let start = State::default();
            let (parent, moved) = match before.get(joint.parent) { Some(p) => (&p.world, p.moved), None => (&start, false) };
            // Nothing under a hidden joint is worked out; it catches up when it is shown again.
            if !parent.visible && !all {
                joint.moved = joint.world.visible;
                joint.world.visible = false;
                continue;
            }
            let mut swapped = None;
            if let Kind::Paint(p) = &mut joint.op.kind && let Some(s) = &mut p.swap {
                let name = s.from.str();
                if s.seen.as_ref().is_none_or(|(n, _)| *n != name) {
                    let found = if name.is_empty() { None } else { texture(&name, &s.dir, &rig.paths, &mut rig.known, &mut self.textures) };
                    if found.is_none() && !name.is_empty() { self.problems.push(format!("texture {name} is missing")) }
                    s.seen = Some((name, found));
                }
                swapped = s.seen.as_ref().and_then(|s| s.1);
            }
            let eye = if joint.op.needs_eye() { anim::eye_in(&parent.place, eye) } else { eye };
            let own = joint.op.update(&View { dt, eye }, swapped);
            joint.moved = false;
            if own || moved || all {
                let world = anim::join(parent, &joint.op.now, matches!(joint.op.kind, Kind::Tex(_)));
                joint.moved = world != joint.world || all;
                joint.world = world;
            }
        }
        for s in &mut rig.shine { let new = Shine::read(&s.effect); s.changed = new != s.now || all; s.now = new }
    }

    pub(crate) fn refresh(&mut self, dt: f64, eye: Vec3, all: bool) {
        self.move_joints(dt, eye, all);
        self.changed.clear();
        let rig = &self.rig;
        for (i, (part, hung)) in self.parts.iter().zip(&rig.hung).enumerate() {
            let joint = &rig.joints[hung.joint];
            let now = &mut self.now[i];
            let glows = hung.shine.is_some_and(|s| rig.shine[s].changed);
            let wrote = joint.world.visible && match &hung.words { Some(w) => { let t = w.get(); let new = t != now.text; if new { now.text = t } new } None => false };
            if !joint.moved && !glows && !wrote { continue }
            let w = &joint.world;
            now.visible = w.visible && !w.hidden;
            now.clickable = w.visible && part.control.is_some();
            if w.visible {
                now.place = w.place * hung.local;
                now.uv = w.uv;
                if part.live_material {
                    let mut m = part.material.clone();
                    w.paint.apply(&mut m);
                    if let Some(s) = hung.shine { m.glow = rig.shine[s].now }
                    now.material = Some(m);
                }
            }
            self.changed.push(i);
        }
        for (lamp, r) in self.lamps.iter_mut().zip(&rig.lamps) {
            let w = &rig.joints[r.joint].world;
            lamp.level = if w.visible { r.dim.get().clamp(0.0, 1.0) as f32 } else { 0.0 };
            lamp.place = w.place * r.local;
        }
        for (glow, r) in self.glows.iter_mut().zip(&rig.glows) {
            let w = &rig.joints[r.joint].world;
            glow.place = w.place * r.local;
            let Some(light) = r.effect.as_ref().and_then(|e| e.light.as_ref()) else { glow.level = if w.visible { r.dim.get().clamp(0.0, 1.0) as f32 } else { 0.0 }; continue };
            // A flash lasts about a twentieth of a second; double flashes follow a fifth of a second apart.
            let lit = light.strobe.is_none_or(|(period, phase, count)| {
                let t = (rig.clock as f32 + phase).rem_euclid(period.max(0.1));
                (0..count.max(1)).any(|k| (0.0..0.05).contains(&(t - k as f32 * 0.2)))
            });
            glow.level = if w.visible && lit { light.level.get().max(0.0) as f32 } else { 0.0 };
        }
    }
}

/// A part's surface with everything on it that never changes.
pub(crate) fn settled(base: &Material, world: &State) -> Material { let mut m = base.clone(); world.paint.apply(&mut m); m.no_shadow |= world.no_shadow; m }
/// A place and state to start from.
pub(crate) fn blank() -> Now { Now { visible: false, clickable: false, place: Affine3A::IDENTITY, uv: glam::Mat3::IDENTITY, material: None, text: String::new() } }
