//! JSBSim flight dynamics and the shared simulation property tree.
extern crate jsbsim as _;
use std::{cell::RefCell, collections::HashMap, ffi::{CStr, CString, c_char, c_int, c_void}, ptr::NonNull, rc::Rc};
#[repr(C)] pub struct RawSim { _p: [u8; 0] }
#[repr(C)] pub struct RawNode { _p: [u8; 0] }
type GroundFn = unsafe extern "C" fn(*mut c_void, *const f64, *mut f64, *mut f64) -> f64;
unsafe extern "C" {
    fn jsb_prop_tune(s: *mut RawSim, i: c_int, thrust: f64, power: f64);
    fn jsb_new() -> *mut RawSim; fn jsb_free(s: *mut RawSim); fn jsb_error(s: *mut RawSim) -> *const c_char;
    fn jsb_load(s: *mut RawSim, dir: *const c_char, systems: *const c_char, model: *const c_char, dt: f64, f: GroundFn, user: *mut c_void) -> c_int;
    fn jsb_run_ic(s: *mut RawSim) -> c_int; fn jsb_run(s: *mut RawSim) -> c_int; fn jsb_trim(s: *mut RawSim, m: c_int) -> c_int;
    fn prop_node(s: *mut RawSim, p: *const c_char, create: c_int) -> *mut RawNode; fn prop_child(n: *mut RawNode, p: *const c_char, create: c_int) -> *mut RawNode;
    fn prop_get(n: *mut RawNode) -> f64; fn prop_set(n: *mut RawNode, v: f64); fn prop_get_bool(n: *mut RawNode) -> c_int; fn prop_set_bool(n: *mut RawNode, v: c_int);
    fn prop_set_str(n: *mut RawNode, v: *const c_char); fn prop_get_str(s: *mut RawSim, n: *mut RawNode) -> *const c_char; fn prop_has_value(n: *mut RawNode) -> c_int;
    fn prop_alias(n: *mut RawNode, t: *mut RawNode) -> c_int; fn prop_nchildren(n: *mut RawNode) -> c_int; fn prop_nth(n: *mut RawNode, i: c_int) -> *mut RawNode;
    fn jsb_count(s: *mut RawSim, what: c_int) -> c_int; fn jsb_engine_get(s: *mut RawSim, i: c_int, o: *mut f64); fn jsb_engine_set(s: *mut RawSim, i: c_int, v: *const f64); fn jsb_tank_get(s: *mut RawSim, i: c_int, o: *mut f64);
    fn jsb_tank_set(s: *mut RawSim, i: c_int, gal: f64); fn jsb_gear_get(s: *mut RawSim, i: c_int, o: *mut f64); fn jsb_surfaces(s: *mut RawSim, o: *mut f64);
    fn prop_index(n: *mut RawNode) -> c_int; fn prop_type(n: *mut RawNode) -> c_int; fn prop_parent(n: *mut RawNode) -> *mut RawNode; fn prop_remove(n: *mut RawNode);
    fn prop_set_int(n: *mut RawNode, v: c_int); fn prop_set_unspecified(n: *mut RawNode, v: *const c_char); fn prop_path(s: *mut RawSim, n: *mut RawNode) -> *const c_char; fn prop_name(s: *mut RawSim, n: *mut RawNode) -> *const c_char;
}
/// The simulation, and where paths asked for before have led: scripts ask for the same ones hundreds of times a frame.
struct Owner(NonNull<RawSim>, RefCell<HashMap<Box<str>, NonNull<RawNode>>>);
impl Drop for Owner { fn drop(&mut self) { unsafe { jsb_free(self.0.as_ptr()) } } }
fn c(s: &str) -> CString { CString::new(s.replace('\0', "")).unwrap() }

/// The simulation property tree (FlightGear layout). Cheap to clone; single-threaded on purpose.
#[derive(Clone)] pub struct Props(Rc<Owner>);
/// One property. Lookups are slow, reads through a kept `Node` are fast.
#[derive(Clone)] pub struct Node { n: NonNull<RawNode>, own: Rc<Owner> }
impl PartialEq for Node { fn eq(&self, o: &Self) -> bool { self.n == o.n } }
impl std::fmt::Debug for Node { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{} = {:?}", self.path(), self.str()) } }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Kind { None, Bool, Int, Number, Text }
impl Default for Props { fn default() -> Self { Self::new() } }
impl Props {
    pub fn new() -> Self { Self(Rc::new(Owner(NonNull::new(unsafe { jsb_new() }).unwrap(), Default::default()))) }
    /// Find or create. Paths may start with '/', and may use `[n]` indexes.
    pub fn node(&self, path: &str) -> Node { if let Some(n) = self.find(path) { return n } let p = unsafe { prop_node(self.0.0.as_ptr(), c(path).as_ptr(), 1) }; Node { n: NonNull::new(p).unwrap_or_else(|| panic!("bad property path {path}")), own: self.0.clone() } }
    pub fn find(&self, path: &str) -> Option<Node> {
        if let Some(n) = self.0.1.borrow().get(path) { return Some(Node { n: *n, own: self.0.clone() }) }
        let n = NonNull::new(unsafe { prop_node(self.0.0.as_ptr(), c(path).as_ptr(), 0) })?; self.0.1.borrow_mut().insert(path.into(), n); Some(Node { n, own: self.0.clone() })
    }
    pub fn get(&self, path: &str) -> f64 { self.find(path).map_or(0.0, |n| n.get()) }
    pub fn set(&self, path: &str, v: f64) { self.node(path).set(v) }
}
impl Node {
    pub fn get(&self) -> f64 { unsafe { prop_get(self.n.as_ptr()) } }
    pub fn set(&self, v: f64) { unsafe { prop_set(self.n.as_ptr(), v) } }
    pub fn bool(&self) -> bool { unsafe { prop_get_bool(self.n.as_ptr()) != 0 } }
    pub fn set_bool(&self, v: bool) { unsafe { prop_set_bool(self.n.as_ptr(), v as c_int) } }
    pub fn str(&self) -> String { unsafe { CStr::from_ptr(prop_get_str(self.own.0.as_ptr(), self.n.as_ptr())).to_string_lossy().into_owned() } }
    pub fn set_str(&self, v: &str) { unsafe { prop_set_str(self.n.as_ptr(), c(v).as_ptr()) } }
    pub fn has_value(&self) -> bool { unsafe { prop_has_value(self.n.as_ptr()) != 0 } }
    pub fn child(&self, path: &str) -> Node { Node { n: NonNull::new(unsafe { prop_child(self.n.as_ptr(), c(path).as_ptr(), 1) }).unwrap(), own: self.own.clone() } }
    /// Like `child`, for paths that come from scripts and may be nonsense.
    pub fn try_child(&self, path: &str) -> Option<Node> { NonNull::new(unsafe { prop_child(self.n.as_ptr(), c(path).as_ptr(), 1) }).map(|n| Node { n, own: self.own.clone() }) }
    pub fn alias(&self, target: &Node) -> bool { unsafe { prop_alias(self.n.as_ptr(), target.n.as_ptr()) != 0 } }
    pub fn children(&self) -> Vec<Node> { unsafe { (0..prop_nchildren(self.n.as_ptr())).filter_map(|i| NonNull::new(prop_nth(self.n.as_ptr(), i))).map(|n| Node { n, own: self.own.clone() }).collect() } }
    pub fn index(&self) -> i32 { unsafe { prop_index(self.n.as_ptr()) } }
    pub fn set_int(&self, v: i32) { unsafe { prop_set_int(self.n.as_ptr(), v) } }
    /// A value whose type is not known yet, as in untyped XML; it converts on read.
    pub fn set_untyped(&self, v: &str) { unsafe { prop_set_unspecified(self.n.as_ptr(), c(v).as_ptr()) } }
    pub fn kind(&self) -> Kind { match unsafe { prop_type(self.n.as_ptr()) } { 0 => Kind::None, 2 => Kind::Bool, 3 | 4 => Kind::Int, 7 | 8 => Kind::Text, _ => Kind::Number } }
    pub fn parent(&self) -> Option<Node> { NonNull::new(unsafe { prop_parent(self.n.as_ptr()) }).map(|n| Node { n, own: self.own.clone() }) }
    pub fn remove(&self) { self.own.1.borrow_mut().clear(); unsafe { prop_remove(self.n.as_ptr()) } }
    pub fn path(&self) -> String { unsafe { CStr::from_ptr(prop_path(self.own.0.as_ptr(), self.n.as_ptr())).to_string_lossy().into_owned() } }
    /// Like `child`, but does not create anything.
    pub fn find(&self, path: &str) -> Option<Node> { NonNull::new(unsafe { prop_child(self.n.as_ptr(), c(path).as_ptr(), 0) }).map(|n| Node { n, own: self.own.clone() }) }
    pub fn children_named(&self, name: &str) -> Vec<Node> { self.children().into_iter().filter(|n| n.name() == name).collect() }
    pub fn name(&self) -> String { unsafe { CStr::from_ptr(prop_name(self.own.0.as_ptr(), self.n.as_ptr())).to_string_lossy().into_owned() } }
}

/// Answers "how high is the ground here, and which way does it face". Input latitude and longitude in degrees.
pub trait Ground { /// (height above sea level in metres, unit normal as east, north, up)
    fn sample(&self, lat: f64, lon: f64) -> (f64, [f64; 3]);
    /// What the wheels stand on there.
    fn footing(&self, _lat: f64, _lon: f64) -> Footing { Footing::Hard } }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub enum Footing { #[default] Hard, Gravel, Grass, Rough, Snow }
pub mod geodesy;
pub mod plist;
unsafe extern "C" fn ground_cb(user: *mut c_void, p: *const f64, contact: *mut f64, normal: *mut f64) -> f64 {
    let g = unsafe { &*(user as *const Box<dyn Ground>) }; let p = unsafe { std::slice::from_raw_parts(p, 3) }; const FT: f64 = 0.3048;
    let (lat, lon, h) = geodesy::from_ecef([p[0] * FT, p[1] * FT, p[2] * FT]); let (gh, n) = g.sample(lat, lon); let ct = geodesy::to_ecef(lat, lon, gh); let [e, nn, u] = geodesy::enu(lat, lon);
    for i in 0..3 { unsafe { *contact.add(i) = ct[i] / FT; *normal.add(i) = e[i] * n[0] + nn[i] * n[1] + u[i] * n[2]; } }
    (h - gh) / FT
}
/// A loaded JSBSim aircraft. Its own properties live under `/fdm/jsbsim/`.
pub struct Fdm { pub props: Props, _ground: Box<Box<dyn Ground>>, pub dt: f64 }
impl Fdm {
    /// `dir` holds `<model>.xml`, `Engines/` and `Systems/`; `systems` holds the shared FlightGear system files.
    pub fn load(props: Props, dir: &std::path::Path, systems: &std::path::Path, model: &str, dt: f64, ground: Box<dyn Ground>) -> Result<Self, String> {
        let ground = Box::new(ground); let path = |p: &std::path::Path| c(&p.to_string_lossy().replace(char::from(92), "/")); let user = &*ground as *const Box<dyn Ground> as *mut c_void; let s = props.0.0.as_ptr();
        if unsafe { jsb_load(s, path(dir).as_ptr(), path(systems).as_ptr(), c(model).as_ptr(), dt, ground_cb, user) } == 0 { return Err(err(s)); }
        Ok(Self { props, _ground: ground, dt })
    }
    pub fn run_ic(&self) -> Result<(), String> { let s = self.props.0.0.as_ptr(); if unsafe { jsb_run_ic(s) } == 0 { Err(err(s)) } else { Ok(()) } }
    pub fn step(&self) -> Result<(), String> { let s = self.props.0.0.as_ptr(); if unsafe { jsb_run(s) } == 0 { Err(err(s)) } else { Ok(()) } }
    /// 0 longitudinal, 1 full, 2 ground
    pub fn trim(&self, mode: i32) -> Result<(), String> { let s = self.props.0.0.as_ptr(); if unsafe { jsb_trim(s, mode) } == 0 { Err(err(s)) } else { Ok(()) } }
}
/// What an engine reports after each step.
#[derive(Clone, Copy, Debug, Default)] pub struct Engine { pub turboprop: bool, /// A jet, whose two shaft speeds are n1 and n2 in percent.
    pub jet: bool, pub n2: f64, pub rpm: f64, pub running: bool, pub cranking: bool, pub egt_f: f64, pub oil_f: f64, pub oil_psi: f64, pub manifold_inhg: f64, pub cht_f: f64, pub fuel_gph: f64, pub fuel_pph: f64, pub thrust_lb: f64, pub power_hp: f64, pub n1: f64, pub itt_c: f64, pub prop_rpm: f64, pub blade_deg: f64, pub torque_ftlb: f64 }
#[derive(Clone, Copy, Debug, Default)] pub struct EngineInput { pub magnetos: i32, pub starter: bool, pub running: bool, pub cutoff: bool, pub reverse: bool, pub condition: bool, pub generator: bool }
#[derive(Clone, Copy, Debug, Default)] pub struct Tank { pub gallons: f64, pub density_ppg: f64, pub capacity_gal: f64, pub pounds: f64 }
#[derive(Clone, Copy, Debug, Default)] pub struct Wheel { pub on_ground: bool, pub roll_fps: f64, pub compression_ft: f64, pub extended: f64, pub steer: f64, pub is_wheel: bool, pub side_fps: f64 }
#[derive(Clone, Copy, Debug, Default)] pub struct Surfaces { pub stall_warning: f64, pub elevator: f64, pub left_aileron: f64, pub right_aileron: f64, pub rudder: f64, pub flaps: f64 }
impl Fdm {
    fn raw(&self) -> *mut RawSim { self.props.0.0.as_ptr() }
    pub fn engines(&self) -> usize { unsafe { jsb_count(self.raw(), 0) as usize } }
    pub fn tanks(&self) -> usize { unsafe { jsb_count(self.raw(), 1) as usize } }
    pub fn wheels(&self) -> usize { unsafe { jsb_count(self.raw(), 2) as usize } }
    pub fn engine(&self, i: usize) -> Engine { let mut o = [0.0; 20]; unsafe { jsb_engine_get(self.raw(), i as c_int, o.as_mut_ptr()) }; Engine { turboprop: o[0] == 2.0, jet: o[0] == 3.0, n2: o[19], rpm: o[1], running: o[2] != 0.0, cranking: o[3] != 0.0, egt_f: o[4], oil_f: o[5], oil_psi: o[6], manifold_inhg: o[7], cht_f: o[8], fuel_gph: o[9], fuel_pph: o[10], thrust_lb: o[11], power_hp: o[12], n1: o[13], itt_c: o[14], prop_rpm: o[15], blade_deg: o[16], torque_ftlb: o[17] } }
    pub fn set_engine(&self, i: usize, e: EngineInput) { let b = |b: bool| b as u8 as f64; let v = [e.magnetos as f64, b(e.starter), b(e.running), b(e.cutoff), b(e.reverse), b(e.condition), b(e.generator)]; unsafe { jsb_engine_set(self.raw(), i as c_int, v.as_ptr()) } }
    /// Scales the thrust a propeller gives and the power it takes. Zero for both removes the propeller from the airflow.
    pub fn tune_propeller(&self, i: usize, thrust: f64, power: f64) { unsafe { jsb_prop_tune(self.raw(), i as c_int, thrust, power) } }
    pub fn tank(&self, i: usize) -> Tank { let mut o = [0.0; 5]; unsafe { jsb_tank_get(self.raw(), i as c_int, o.as_mut_ptr()) }; Tank { gallons: o[0], density_ppg: o[1], capacity_gal: o[2], pounds: o[3] } }
    pub fn set_tank(&self, i: usize, gallons: f64) { unsafe { jsb_tank_set(self.raw(), i as c_int, gallons) } }
    /// The ground as the wheels feel it: height in metres and unit normal as east, north, up.
    pub fn ground(&self, lat: f64, lon: f64) -> (f64, [f64; 3]) { self._ground.sample(lat, lon) }
    pub fn footing(&self, lat: f64, lon: f64) -> Footing { self._ground.footing(lat, lon) }
    pub fn wheel(&self, i: usize) -> Wheel { let mut o = [0.0; 7]; unsafe { jsb_gear_get(self.raw(), i as c_int, o.as_mut_ptr()) }; Wheel { on_ground: o[0] != 0.0, roll_fps: o[1], compression_ft: o[2], extended: o[3], steer: o[4], is_wheel: o[5] != 0.0, side_fps: o[6] } }
    pub fn surfaces(&self) -> Surfaces { let mut o = [0.0; 6]; unsafe { jsb_surfaces(self.raw(), o.as_mut_ptr()) }; Surfaces { stall_warning: o[0], elevator: o[1], left_aileron: o[2], right_aileron: o[3], rudder: o[4], flaps: o[5] } }
}
fn err(s: *mut RawSim) -> String { unsafe { CStr::from_ptr(jsb_error(s)).to_string_lossy().into_owned() } }
