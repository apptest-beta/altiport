//! Every action, what it is bound to, and `controls.json` beside the game, through which the menus show and change bindings.
//!
//! The file lists every action with its name, group and keys. To change a key, write another list into `keys` and save; the file is read
//! again within half a second. Keys carry the engine's names with modifiers in front, as in `Ctrl+Shift+F1`. Without knowing about
//! joysticks, a menu can write `"learn": {"action": "Gear"}` or `"learn": {"axis": "Throttle"}`: the next key, button or lever moved is
//! bound to it (Escape gives up), and `learn` turns back to null.
use crate::devices::{Device, DeviceKind};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::{Path, PathBuf}, time::SystemTime};
use KeyCode::*;

macro_rules! actions {
    ($($id:ident, $name:literal, $group:literal, [$($mods:literal $key:ident),*];)*) => {
        /// Something the pilot can do.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Action { $($id),* }
        impl Action {
            pub const ALL: &'static [Action] = &[$(Action::$id),*];
            /// The name it has in `controls.json`.
            pub fn id(self) -> String { format!("{self:?}") }
            /// What a menu calls it, and the heading it goes under.
            pub fn name(self) -> &'static str { match self { $(Action::$id => $name),* } }
            pub fn group(self) -> &'static str { match self { $(Action::$id => $group),* } }
            fn default_keys(self) -> Vec<Chord> { match self { $(Action::$id => vec![$(Chord::new($mods, $key)),*]),* } }
        }
    };
}
// Modifiers: 1 Ctrl, 2 Shift, 4 Alt.
actions! {
    PitchDown, "Nose down", "Flight controls", [0 ArrowUp, 0 Numpad8];
    PitchUp, "Nose up", "Flight controls", [0 ArrowDown, 0 Numpad2];
    RollLeft, "Turn left", "Flight controls", [0 KeyQ, 0 ArrowLeft, 0 Numpad4];
    RollRight, "Turn right", "Flight controls", [0 KeyE, 0 ArrowRight, 0 Numpad6];
    RudderLeft, "Rudder left", "Flight controls", [0 KeyZ, 0 Numpad0];
    RudderRight, "Rudder right", "Flight controls", [0 KeyX, 0 NumpadEnter];
    CentreControls, "Centre stick and rudder", "Flight controls", [0 Numpad5];
    TrimDown, "Elevator trim nose down", "Trim", [0 Numpad7, 0 Home];
    TrimUp, "Elevator trim nose up", "Trim", [0 Numpad1, 0 End];
    RudderTrimLeft, "Rudder trim left", "Trim", [1 Numpad0];
    RudderTrimRight, "Rudder trim right", "Trim", [1 NumpadEnter];
    TrimCentre, "Centre trim", "Trim", [1 Numpad5];
    ThrottleCut, "Throttle idle", "Engine", [0 Digit0, 0 F1];
    ThrottleDown, "Throttle back", "Engine", [0 KeyS, 0 F2, 0 PageDown, 0 Numpad3];
    ThrottleUp, "Throttle forward", "Engine", [0 KeyW, 0 F3, 0 PageUp, 0 Numpad9];
    ThrottleFull, "Throttle full", "Engine", [0 KeyT];
    NotchDown, "Thrust levers one notch back", "Engine", [2 KeyS];
    NotchUp, "Thrust levers one notch on", "Engine", [2 KeyW];
    PropellerMin, "Propeller coarse", "Engine", [1 F1];
    PropellerDown, "Propeller back", "Engine", [1 F2];
    PropellerUp, "Propeller forward", "Engine", [1 F3];
    PropellerMax, "Propeller fine", "Engine", [1 F4];
    MixtureCut, "Mixture cut-off", "Engine", [3 F1];
    MixtureDown, "Mixture leaner", "Engine", [3 F2];
    MixtureUp, "Mixture richer", "Engine", [3 F3];
    MixtureRich, "Mixture full rich", "Engine", [3 F4];
    Starter, "Starter (hold)", "Engine", [0 KeyI];
    MagnetoUp, "Magnetos clockwise", "Engine", [1 KeyM];
    MagnetoDown, "Magnetos anticlockwise", "Engine", [2 KeyM];
    CarbHeat, "Carburettor heat", "Engine", [0 KeyH];
    FuelPump, "Fuel pump", "Engine", [4 KeyP];
    Primer, "Primer", "Engine", [4 KeyR];
    Battery, "Master battery", "Systems", [4 KeyB];
    Alternator, "Alternator", "Systems", [4 KeyA];
    Avionics, "Avionics master", "Systems", [4 KeyV];
    PitotHeat, "Pitot heat", "Systems", [2 KeyH];
    ReadyToFly, "Start up for me", "Systems", [1 KeyE];
    ShutDown, "Shut everything down", "Systems", [3 KeyE];
    FlapsRetract, "Flaps fully up", "Flaps, gear and brakes", [0 F5];
    FlapsUp, "Flaps up a notch", "Flaps, gear and brakes", [0 KeyR, 0 F6];
    FlapsDown, "Flaps down a notch", "Flaps, gear and brakes", [0 KeyF, 0 F7];
    FlapsFull, "Flaps fully down", "Flaps, gear and brakes", [0 F8];
    Gear, "Landing gear", "Flaps, gear and brakes", [0 KeyG];
    Brakes, "Brakes (hold)", "Flaps, gear and brakes", [0 KeyB, 0 Space];
    BrakeLeft, "Left brake (hold)", "Flaps, gear and brakes", [0 NumpadMultiply];
    BrakeRight, "Right brake (hold)", "Flaps, gear and brakes", [0 NumpadSubtract];
    ParkingBrake, "Parking brake", "Flaps, gear and brakes", [0 KeyP, 1 NumpadDecimal];
    SpeedBrake, "Speed brakes", "Flaps, gear and brakes", [0 Slash];
    Beacon, "Beacon", "Lights", [4 KeyH];
    NavLights, "Navigation lights", "Lights", [4 KeyN];
    Strobes, "Strobes", "Lights", [0 KeyO];
    LandingLight, "Landing light", "Lights", [1 KeyL];
    TaxiLight, "Taxi light", "Lights", [4 KeyJ];
    PanelLights, "Panel lights", "Lights", [2 KeyL];
    DomeLight, "Cabin light", "Lights", [4 KeyD];
    Autopilot, "Autopilot on or off", "Autopilot", [0 KeyU];
    AutopilotOff, "Autopilot disconnect", "Autopilot", [2 KeyZ];
    ApHeading, "Heading hold", "Autopilot", [1 KeyH];
    ApNav, "Follow the radio", "Autopilot", [1 KeyN];
    ApApproach, "Approach", "Autopilot", [1 KeyA];
    ApAltitude, "Altitude hold", "Autopilot", [1 KeyZ];
    ApClimb, "Vertical speed up", "Autopilot", [1 PageUp];
    ApDescend, "Vertical speed down", "Autopilot", [1 PageDown];
    Pause, "Pause", "Simulator", [0 F9, 0 Pause];
    Reset, "Start the flight again", "Simulator", [3 KeyR];
    MouseYoke, "Mouse steers, or points at switches", "Flight controls", [0 KeyA, 0 Tab, 0 KeyY];
    Map, "Map", "On screen", [0 KeyM];
    Names, "Names of places", "On screen", [0 KeyN];
    KeyList, "List of keys", "On screen", [0 KeyK];
    Radio, "Radio and ground crew", "On screen", [0 KeyJ];
    RadioSide, "Radio: tower or ground crew", "On screen", [0 Comma];
    Computer, "Flight computer (airliner)", "On screen", [0 KeyD];
    PhotoMode, "Photo mode", "On screen", [0 F10];
    NextView, "Next view", "Views", [0 KeyV];
    PreviousView, "Previous view", "Views", [2 KeyV];
    ViewCockpit, "Cockpit", "Views", [0 Digit1];
    ViewChase, "Chase", "Views", [0 Digit2];
    ViewEngineLeft, "Left engine from the window", "Views", [0 Digit3];
    ViewEngineRight, "Right engine from the window", "Views", [0 Digit4];
    ViewWingLeft, "Left wing from the window", "Views", [0 Digit5];
    ViewWingRight, "Right wing from the window", "Views", [0 Digit6];
    ViewGear, "Landing gear", "Views", [0 Digit7];
    ViewOrbit, "Orbit", "Views", [0 Digit8];
    ViewFlyBy, "Fly-by", "Views", [0 Digit9];
    ViewTower, "Tower", "Views", [2 Digit8];
    ViewDrone, "Free camera", "Views", [2 Digit9];
    ResetView, "Look ahead again", "Views", [0 KeyC];
    LookLeft, "Look left (hold)", "Views", [2 ArrowLeft];
    LookRight, "Look right (hold)", "Views", [2 ArrowRight];
    LookBack, "Look back (hold)", "Views", [2 ArrowDown];
    LookUp, "Look up (hold)", "Views", [2 ArrowUp];
    CloseUpFlight, "Look at the flight instruments", "Views", [1 Digit1];
    CloseUpRadios, "Look at the radios", "Views", [1 Digit2];
    CloseUpEngine, "Look at the engine gauges", "Views", [1 Digit3];
    CloseUpSwitches, "Look at the switches", "Views", [1 Digit4];
    ZoomIn, "Zoom in", "Views", [0 Equal, 0 NumpadAdd];
    ZoomOut, "Zoom out", "Views", [0 Minus];
    LeanForward, "Lean forward", "Views", [4 ArrowUp];
    LeanBack, "Lean back", "Views", [4 ArrowDown];
    LeanLeft, "Head left", "Views", [4 ArrowLeft];
    LeanRight, "Head right", "Views", [4 ArrowRight];
    HeadUp, "Head up", "Views", [4 PageUp];
    HeadDown, "Head down", "Views", [4 PageDown];
    DroneForward, "Forward", "Free camera", [0 KeyW];
    DroneBack, "Back", "Free camera", [0 KeyS];
    DroneLeft, "Left", "Free camera", [0 KeyA];
    DroneRight, "Right", "Free camera", [0 KeyD];
    DroneRise, "Up", "Free camera", [0 KeyR];
    DroneSink, "Down", "Free camera", [0 KeyF];
    DroneFast, "Faster (hold)", "Free camera", [0 ShiftLeft];
}

/// The keys a binding may use. Their names in the file are the engine's own.
const KEYS: &[KeyCode] = &[
    KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, NumpadAdd, NumpadSubtract, NumpadMultiply, NumpadDivide, NumpadDecimal, NumpadEnter,
    ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Home, End, PageUp, PageDown, Insert, Delete, Backspace, Enter, Space, Tab, Pause,
    Minus, Equal, BracketLeft, BracketRight, Semicolon, Quote, Backquote, Backslash, Comma, Period, Slash, ShiftLeft, ShiftRight,
];

/// A key with the modifiers held down with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord { pub ctrl: bool, pub shift: bool, pub alt: bool, pub key: KeyCode }
impl Chord {
    /// `mods` as [`Self::mods`] counts them.
    pub fn new(mods: u8, key: KeyCode) -> Self { Self { ctrl: mods & 1 != 0, shift: mods & 2 != 0, alt: mods & 4 != 0, key } }
    pub fn mods(self) -> u8 { self.ctrl as u8 | (self.shift as u8) << 1 | (self.alt as u8) << 2 }
    /// Reads what [`Chord`] prints, such as `Ctrl+Shift+F1`.
    pub fn parse(s: &str) -> Option<Self> {
        let mut parts: Vec<&str> = s.split('+').collect();
        let name = parts.pop()?; let key = *KEYS.iter().find(|k| format!("{k:?}") == name)?;
        Some(Self { ctrl: parts.contains(&"Ctrl"), shift: parts.contains(&"Shift"), alt: parts.contains(&"Alt"), key })
    }
    /// A key that can be bound, for menus.
    pub fn bindable(key: KeyCode) -> bool { KEYS.contains(&key) }
}
impl Chord {
    /// How a menu writes it: `Shift+G`, `Num 8`.
    pub fn label(self) -> String {
        let s = self.to_string(); let (mods, key) = s.rsplit_once('+').map_or(("", s.as_str()), |(m, k)| (m, k));
        let key = if let Some(k) = key.strip_prefix("Key").or(key.strip_prefix("Digit")).or(key.strip_prefix("Arrow")) { k.to_string() }
            else if let Some(k) = key.strip_prefix("Numpad") { format!("Num {k}") } else { key.to_string() };
        if mods.is_empty() { key } else { format!("{mods}+{key}") }
    }
}
impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.shift, "Shift+"), (self.alt, "Alt+")] { if on { f.write_str(name)? } }
        write!(f, "{:?}", self.key)
    }
}

/// What a lever or stick moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target { Roll, Pitch, Yaw, Throttle, Mixture, Propeller, Flaps, BrakeLeft, BrakeRight, LookX, LookY }
impl Target {
    pub const ALL: [Target; 11] = [Target::Roll, Target::Pitch, Target::Yaw, Target::Throttle, Target::Mixture, Target::Propeller, Target::Flaps, Target::BrakeLeft, Target::BrakeRight, Target::LookX, Target::LookY];
    /// Levers stay where they are put; the rest spring back.
    pub fn lever(self) -> bool { matches!(self, Target::Throttle | Target::Mixture | Target::Propeller | Target::Flaps) }
    /// Runs from 0 to 1 instead of -1 to 1.
    pub fn from_zero(self) -> bool { self.lever() || matches!(self, Target::BrakeLeft | Target::BrakeRight) }
    pub fn name(self) -> &'static str {
        match self { Target::Roll => "Bank", Target::Pitch => "Pitch", Target::Yaw => "Rudder", Target::Throttle => "Throttle", Target::Mixture => "Mixture", Target::Propeller => "Propeller", Target::Flaps => "Flaps", Target::BrakeLeft => "Left brake", Target::BrakeRight => "Right brake", Target::LookX => "Look sideways", Target::LookY => "Look up and down" }
    }
}
/// One axis of a device. `control` is the name [`crate::devices::Device::axes`] uses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxisBinding { pub control: String, pub target: Target, #[serde(default)] pub invert: bool, #[serde(default)] pub deadzone: f64, /// 0 straight to 1 very soft around the middle.
    #[serde(default)] pub curve: f64 }
/// The bindings of one device: all gamepads share one profile, every other device has its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile { pub name: String, pub axes: Vec<AxisBinding>, pub buttons: BTreeMap<Action, String> }

/// What the next key, button or moved axis will be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Learn { Action(Action), Axis(Target) }

/// One line of the bindings menu.
pub struct Row { pub action: Action, pub name: &'static str, pub group: &'static str, pub keys: Vec<String>, /// Device name and button.
    pub buttons: Vec<(String, String)> }

/// The bindings, kept in `controls.json`.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Controls {
    keys: BTreeMap<Action, Vec<Chord>>,
    pub devices: BTreeMap<String, Profile>,
    /// Set this to bind whatever is touched next. Nothing flies meanwhile.
    pub learn: Option<Learn>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File { learn: Option<Learn>, actions: Vec<Line>, axes: BTreeMap<String, String>, devices: BTreeMap<String, Profile> }
/// Only `id` and `keys` are read back; the rest is there for menus.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Line { id: String, name: String, group: String, keys: Vec<String>, shown: Vec<String>, usual: Vec<String> }

impl Default for Controls { fn default() -> Self { Self { keys: Action::ALL.iter().map(|&a| (a, a.default_keys())).collect(), devices: BTreeMap::new(), learn: None } } }
impl Controls {
    fn path() -> PathBuf { common::sim::root().join("controls.json") }
    /// Reads the file, or starts from the usual keys. A file that makes no sense is put aside, not lost.
    pub fn load() -> Self {
        let path = Self::path();
        let Ok(s) = std::fs::read_to_string(&path) else { return Self::default() };
        Self::from_json(&s).unwrap_or_else(|e| { warn!("controls.json is not readable, using the usual keys: {e}"); let _ = std::fs::rename(&path, path.with_extension("unreadable.json")); Self::default() })
    }
    /// Unknown actions and keys in the file are passed over; anything it does not mention, or that still has the keys that were usual
    /// when it was written, gets the usual keys of today. A key the pilot chose for one action is taken from the others.
    pub fn from_json(s: &str) -> Result<Self, String> {
        let f: File = serde_json::from_str(s).map_err(|e| e.to_string())?;
        let mut c = Self { learn: f.learn, devices: f.devices, ..Self::default() };
        let own: Vec<(Action, Vec<Chord>)> = f.actions.iter().filter(|l| l.usual.is_empty() || l.keys != l.usual)
            .filter_map(|l| Some((*Action::ALL.iter().find(|a| a.id() == l.id)?, l.keys.iter().filter_map(|s| Chord::parse(s)).collect()))).collect();
        for (a, keys) in own { c.set_keys(a, keys) }
        Ok(c)
    }
    pub fn to_json(&self) -> String {
        let text = |v: &[Chord]| v.iter().map(Chord::to_string).collect();
        let actions = Action::ALL.iter().map(|&a| Line { id: a.id(), name: a.name().into(), group: a.group().into(), keys: text(self.keys(a)), shown: self.keys(a).iter().map(|c| c.label()).collect(), usual: text(&a.default_keys()) }).collect();
        let axes = Target::ALL.iter().map(|t| (format!("{t:?}"), t.name().to_string())).collect();
        serde_json::to_string_pretty(&File { learn: self.learn, actions, axes, devices: self.devices.clone() }).unwrap_or_default()
    }
    pub fn rows(&self) -> Vec<Row> {
        Action::ALL.iter().map(|&a| Row { action: a, name: a.name(), group: a.group(), keys: self.keys(a).iter().map(Chord::to_string).collect(),
            buttons: self.devices.values().filter_map(|p| Some((p.name.clone(), p.buttons.get(&a)?.clone()))).collect() }).collect()
    }
    pub fn keys(&self, a: Action) -> &[Chord] { self.keys.get(&a).map_or(&[], Vec::as_slice) }
    /// Replaces the keys of an action. A key taken from another action of the same kind is removed there.
    pub fn set_keys(&mut self, a: Action, keys: Vec<Chord>) {
        for (&other, v) in &mut self.keys { if other != a && (other.group() == "Free camera") == (a.group() == "Free camera") { v.retain(|k| !keys.contains(k)) } }
        self.keys.insert(a, keys);
    }
    /// Binds a device's button (or none) to an action.
    pub fn set_button(&mut self, device: &str, a: Action, control: Option<String>) {
        let p = self.devices.entry(device.into()).or_default();
        match control { Some(c) => { p.buttons.retain(|_, v| *v != c); p.buttons.insert(a, c); } None => { p.buttons.remove(&a); } }
    }
    /// Binds a device's axis, replacing whatever that axis or (but for the rudder's pair of triggers) that target had.
    pub fn set_axis(&mut self, device: &str, b: AxisBinding) {
        let p = self.devices.entry(device.into()).or_default();
        p.axes.retain(|x| x.control != b.control && (b.target == Target::Yaw || x.target != b.target)); p.axes.push(b);
    }
    pub fn remove_axis(&mut self, device: &str, control: &str) { if let Some(p) = self.devices.get_mut(device) { p.axes.retain(|x| x.control != control) } }
    pub fn reset_defaults(&mut self) { *self = Self::default() }
    /// Gives a newly seen device a sensible profile.
    pub(crate) fn adopt(&mut self, d: &Device) { self.devices.entry(d.profile.clone()).or_insert_with(|| default_profile(d)); }
}

/// The file as we last wrote or read it.
#[derive(Default)]
pub(crate) struct Kept { text: String, stamp: Option<SystemTime>, wait: f32 }
/// Saves changes made in the game and takes over changes made to the file.
pub(crate) fn keep(mut controls: ResMut<Controls>, time: Res<Time<Real>>, mut kept: Local<Kept>) {
    let path = Controls::path();
    let stamp = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if controls.is_changed() {
        let text = controls.to_json();
        if text != kept.text {
            // Written aside first, so that nobody ever reads half a file.
            let half = path.with_extension("json.new");
            if let Err(e) = std::fs::write(&half, &text).and_then(|_| std::fs::rename(&half, &path)) { warn!("could not save controls.json: {e}") }
            *kept = Kept { text, stamp: stamp(&path), wait: 0.5 };
            return;
        }
    }
    kept.wait -= time.delta_secs();
    if kept.wait > 0.0 { return }
    kept.wait = 0.5;
    let now = stamp(&path);
    if now == kept.stamp || now.is_none() { return }
    kept.stamp = now;
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    if text == kept.text { return }
    match Controls::from_json(&text) {
        Ok(c) => { kept.text = c.to_json(); controls.set_if_neq(c); }
        Err(e) => warn!("controls.json has a mistake, keeping the keys as they were: {e}"),
    }
}

/// The automatic assignment for a device by what it is.
pub fn default_profile(d: &Device) -> Profile {
    use Target::*;
    let axis = |control: &str, target, invert, deadzone, curve| AxisBinding { control: control.into(), target, invert, deadzone, curve };
    let mut p = Profile { name: if d.kind == DeviceKind::Gamepad { "Gamepad".into() } else { d.name.clone() }, ..default() };
    // Raw devices report their axes by number; Windows lists them in the device's own order (X, Y, then the rest).
    let mut put = |i: u32, target: Target, invert: bool, dead: f64, curve: f64| p.axes.push(axis(&format!("a{i:02}"), target, invert, dead, curve));
    match d.kind {
        DeviceKind::Gamepad => {
            p.axes = vec![axis("LeftStickX", Roll, false, 0.12, 0.6), axis("LeftStickY", Pitch, true, 0.12, 0.6),
                axis("RightTrigger2", Yaw, false, 0.05, 0.4), axis("LeftTrigger2", Yaw, true, 0.05, 0.4),
                axis("RightStickX", LookX, false, 0.15, 0.4), axis("RightStickY", LookY, false, 0.15, 0.4)];
            use Action::*;
            p.buttons = [(Brakes, "South"), (ParkingBrake, "East"), (AutopilotOff, "West"), (NextView, "North"), (ThrottleDown, "LeftTrigger"), (ThrottleUp, "RightTrigger"),
                (TrimDown, "DPadUp"), (TrimUp, "DPadDown"), (FlapsUp, "DPadLeft"), (FlapsDown, "DPadRight"), (Pause, "Start"), (Gear, "Select"), (ResetView, "RightThumb"), (CentreControls, "LeftThumb")]
                .into_iter().map(|(a, c)| (a, c.to_string())).collect();
            return p;
        }
        DeviceKind::Stick => { put(0, Roll, false, 0.04, 0.15); put(1, Pitch, false, 0.04, 0.15); put(2, Yaw, false, 0.08, 0.25); put(3, Throttle, true, 0.0, 0.0) }
        DeviceKind::Yoke => { put(0, Roll, false, 0.02, 0.0); put(1, Pitch, false, 0.02, 0.0); put(2, Throttle, true, 0.0, 0.0); put(3, Propeller, true, 0.0, 0.0); put(4, Mixture, true, 0.0, 0.0) }
        DeviceKind::Throttle => { put(0, Throttle, true, 0.0, 0.0); put(1, Propeller, true, 0.0, 0.0); put(2, Mixture, true, 0.0, 0.0) }
        // Toe brakes first, the rudder bar third, as the common sets report them.
        DeviceKind::Pedals => { put(0, Target::BrakeLeft, false, 0.06, 0.0); put(1, Target::BrakeRight, false, 0.06, 0.0); put(2, Yaw, false, 0.05, 0.1) }
    }
    use Action::*;
    let buttons: &[(Action, &str)] = match d.kind {
        DeviceKind::Stick => &[(Brakes, "b0"), (AutopilotOff, "b1"), (TrimDown, "b2"), (TrimUp, "b3"), (FlapsUp, "b4"), (FlapsDown, "b5"), (NextView, "b6"), (ResetView, "b7")],
        DeviceKind::Yoke => &[(AutopilotOff, "b0"), (TrimDown, "b1"), (TrimUp, "b2"), (Brakes, "b3")],
        _ => &[],
    };
    p.buttons = buttons.iter().map(|&(a, c)| (a, c.to_string())).collect();
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn no_key_does_two_things() {
        let c = Controls::default();
        let all: Vec<(Action, Chord)> = Action::ALL.iter().flat_map(|&a| c.keys(a).iter().map(move |&k| (a, k))).collect();
        for (i, (a, k)) in all.iter().enumerate() {
            assert!(Chord::bindable(k.key), "{a:?} uses a key that cannot be saved");
            for (b, l) in &all[i + 1..] { assert!(k != l || (a.group() == "Free camera") != (b.group() == "Free camera"), "{a:?} and {b:?} share {k}") }
        }
    }
    #[test] fn file_round_trip() {
        let mut c = Controls::default();
        c.set_keys(Action::Gear, vec![Chord::parse("Ctrl+Shift+KeyG").unwrap(), Chord::parse("Digit9").unwrap()]);
        c.set_button("gamepad", Action::Gear, Some("South".into()));
        c.set_axis("abc", AxisBinding { control: "a02".into(), target: Target::Throttle, invert: true, deadzone: 0.0, curve: 0.0 });
        c.learn = Some(Learn::Axis(Target::BrakeLeft));
        assert_eq!(Controls::from_json(&c.to_json()).unwrap(), c);
        assert!(Controls::from_json("not json").is_err());
        assert!(Controls::from_json(r#"{"actions":[{"id":"Gone","keys":["KeyA"]},{"id":"Gear","keys":["Nothing"]}]}"#).unwrap().keys(Action::Gear).is_empty());
        // What a menu writes to have the next key bound.
        assert_eq!(Controls::from_json(r#"{"learn":{"action":"Gear"}}"#).unwrap(), Controls { learn: Some(Learn::Action(Action::Gear)), ..Controls::default() });
    }
    /// The file repeats every key, so without this a new layout would never reach anybody who has played before.
    #[test] fn untouched_keys_follow_a_new_layout() {
        let line = |id: &str, keys: &str, usual: &str| format!(r#"{{"id":"{id}","keys":["{keys}"],"usual":["{usual}"]}}"#);
        let old = [line("PitchUp", "ArrowDown", "ArrowDown"), line("Starter", "KeyS", "KeyS"), line("Gear", "KeyW", "KeyG")].join(",");
        let c = Controls::from_json(&format!(r#"{{"actions":[{old}]}}"#)).unwrap(); let usual = Controls::default(); let r = Chord::new(0, KeyW);
        for a in [Action::PitchUp, Action::Starter] { assert_eq!(c.keys(a), usual.keys(a), "{a:?}") }
        assert_eq!(c.keys(Action::Gear), [r], "a key the pilot chose stays");
        assert!(usual.keys(Action::ThrottleUp).contains(&r) && !c.keys(Action::ThrottleUp).contains(&r), "and does nothing else");
    }
    #[test] fn labels() {
        for (key, label) in [("KeyG", "G"), ("Ctrl+Digit1", "Ctrl+1"), ("Numpad8", "Num 8"), ("Shift+ArrowUp", "Shift+Up"), ("Ctrl+Shift+F1", "Ctrl+Shift+F1")] { assert_eq!(Chord::parse(key).unwrap().label(), label) }
    }
    #[test] fn taking_a_key_moves_it() {
        let mut c = Controls::default(); let g = c.keys(Action::Gear)[0];
        c.set_keys(Action::Beacon, vec![g]); assert!(c.keys(Action::Gear).is_empty());
    }
}
