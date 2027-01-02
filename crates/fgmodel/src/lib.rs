//! FlightGear aircraft models without a renderer. Reads the AC3D meshes and the model XML with all its sub-models into one flat list of
//! parts, then works out every frame where each part is, whether it shows, and what its surface does.
//!
//! Everything is given in body axes: x right, y up, z back, metres, and texture coordinates start at the top left.
use fdm::{Props, plist::Paths};
use glam::{Affine3A, Mat3, Vec3};
use nasal::Nasal;
use std::path::PathBuf;

pub mod ac3d;
mod anim;
mod controls;
mod effects;
mod format;
mod load;
mod rig;

#[derive(Clone, Debug, Default)] pub struct Mesh { pub positions: Vec<[f32; 3]>, pub normals: Vec<[f32; 3]>, pub uvs: Vec<[f32; 2]>, pub indices: Vec<u32>, /// Pairs of points instead of triangles.
    pub lines: bool }
/// A surface as the files describe it. Colours are as written there (sRGB, 0 to 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub diffuse: Vec3, pub ambient: Vec3, pub emission: Vec3, pub specular: Vec3, /// 0 to 128.
    pub shininess: f32, pub alpha: f32,
    /// Index into [`Model::textures`].
    pub texture: Option<usize>, /// Drawn from behind too.
    pub two_sided: bool,
    /// The FlightGear effect this part inherits, such as "Effects/glass" or "Effects/interior/c172p-interior", which tells glass, paint and cabin apart.
    pub effect: Option<String>,
    /// Extra textures from the effect by the name it uses: "normalmap", "reflection", "lightmap", "dirt"…
    pub maps: Vec<(String, usize)>,
    /// Texture alpha cuts holes instead of blending; the threshold.
    pub cutout: Option<f32>,
    /// The part throws no shadow.
    pub no_shadow: bool,
    /// Colour and strength of the "lightmap" texture right now: one for each of its channels (red, green, blue, alpha) when
    /// `glow_by_channel`, otherwise the first for the whole picture. It multiplies the surface colour.
    pub glow: [Vec3; 4], pub glow_by_channel: bool,
}
/// Something to draw. Two parts may share a mesh.
#[derive(Clone, Debug)] pub struct Part { pub name: String, pub mesh: usize, pub material: Material, /// Set for parts whose surface can change while flying, so the renderer gives them a material of their own.
    pub live_material: bool, /// Letters instead of a mesh; the text itself is in [`Now`].
    pub text: Option<Text>, /// Index into [`Model::controls`] if the pilot can click it.
    pub control: Option<usize> }
/// Letters on an instrument: font file, letter height in metres, and how they are lined up.
#[derive(Clone, Debug)] pub struct Text { pub font: String, pub size: f32, /// Width against height, 1 for the font as drawn.
    pub aspect: f32, pub align: Align, /// How far above the baseline the origin lies, as a share of `size`.
    pub rise: f32, pub colour: Vec3 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Align { Left, Centre, Right }
/// A part at this moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Now { pub visible: bool, /// Takes clicks, which some parts do without being drawn.
    pub clickable: bool, /// Part axes into body axes. Letters read along x, with y up, facing z.
    pub place: Affine3A, /// Applied to texture coordinates.
    pub uv: Mat3, /// Differs from [`Part::material`] only for parts with `live_material`.
    pub material: Option<Material>, pub text: String }
/// A light the model carries, where it is now.
#[derive(Clone, Debug)] pub struct Lamp { pub name: String, pub place: Affine3A, pub colour: Vec3, pub range_m: f32, /// Degrees from the middle of the beam to its edge, for a spotlight shining along -z.
    pub cone: Option<f32>, /// 0 off to 1 full.
    pub level: f32 }
/// A bulb that is seen rather than lighting things: navigation lights, strobes, indicator lamps.
#[derive(Clone, Debug)] pub struct Glow { pub name: String, /// The bulb is at the origin.
    pub place: Affine3A, pub colour: Vec3, /// Brightness when fully on.
    pub candela: f32, pub size_m: f32, /// Where it shines, in part axes; `None` for all round.
    pub direction: Option<Vec3>, /// Degrees from `direction` at which it is no longer seen.
    pub cone_deg: f32, /// 0 off to 1 full; strobes flash with it.
    pub level: f32 }
/// A switch, knob or lever.
#[derive(Clone, Debug)] pub struct Control { pub name: String, pub turns: bool, /// For a lever that goes up and down with the mouse and takes no notice of sideways: pixels for each click.
    pub lever: Option<f32>, pub moves: Moves }
/// What a control is there for, where the simulator moves it itself instead of leaving it to the aircraft's own scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Moves { Throttle, Flaps, Other }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Button { Left, Middle, Right }

#[derive(Default)]
pub struct Model { pub meshes: Vec<Mesh>, pub textures: Vec<PathBuf>, pub parts: Vec<Part>, pub controls: Vec<Control>, /// As long as `parts`; refreshed by [`Self::update`].
    pub now: Vec<Now>, pub lamps: Vec<Lamp>, pub glows: Vec<Glow>, /// Parts whose entry in `now` changed in the last update.
    pub changed: Vec<usize>, /// Files that are missing and features that are not understood.
    pub problems: Vec<String>, rig: rig::Rig }
impl Model {
    /// `file` is a path as the aircraft writes it, such as "Aircraft/c172p/Models/c172p.xml".
    pub fn load(props: &Props, paths: &Paths, file: &str) -> Result<Self, String> { load::load(props, paths, file) }
    /// Takes away all lamps and bulbs the model came with, for aircraft that are given better ones.
    pub fn darken(&mut self) { self.lamps.clear(); self.glows.clear(); self.rig.lamps.clear(); self.rig.glows.clear() }
    /// Hangs up a lamp or a bulb, in body axes: `place` turns -z to where it shines. It is as bright as `on` says.
    pub fn add_lamp(&mut self, lamp: Lamp, on: fgsys::expr::Expr) { self.rig.lamps.push(rig::LampRig { joint: 0, local: lamp.place, dim: on }); self.lamps.push(lamp) }
    pub fn add_glow(&mut self, glow: Glow, on: fgsys::expr::Expr) { self.rig.glows.push(rig::GlowRig { joint: 0, local: glow.place, effect: None, dim: on }); self.glows.push(glow) }
    /// How fast this part is spun round by its joints, as an axis in body axes as long as the radians turned in a second, and a point on the axle.
    pub fn spin(&self, part: usize) -> Option<(Vec3, Vec3)> { self.rig.spin(self.rig.hung.get(part)?.joint) }
    /// Works out every part for this moment. `eye` is the camera in body axes, for parts that turn towards it or depend on distance.
    pub fn update(&mut self, dt: f64, eye: Vec3) { self.refresh(dt, eye, false) }
    /// The mouse went down or up on a control. While it stays down, call `hold` every frame so repeating buttons repeat.
    pub fn press(&mut self, vm: &Nasal, control: usize, button: Button, shift: bool) { self.do_press(vm, control, button, shift) }
    pub fn release(&mut self, vm: &Nasal, control: usize, _button: Button) { self.do_release(vm, control) }
    pub fn hold(&mut self, vm: &Nasal, dt: f64) { self.do_hold(vm, dt) }
    /// Wheel clicks, or a drag turned into clicks; positive is up or clockwise.
    pub fn turn(&mut self, vm: &Nasal, control: usize, clicks: f64, shift: bool) { self.do_turn(vm, control, clicks, shift) }
    /// "Flaps · 10°": the control's name and present value, for the read-out beside the mouse.
    pub fn describe(&self, vm: &Nasal, control: usize) -> Option<String> { self.do_describe(vm, control) }
}
