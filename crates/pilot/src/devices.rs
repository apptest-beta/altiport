//! Gamepads, sticks, yokes, throttle quadrants and pedals, read through gilrs.
use bevy::prelude::*;
use gilrs::{Axis, Button, EventType, Gilrs, GilrsBuilder};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind { Gamepad, Stick, Yoke, Throttle, Pedals }
impl DeviceKind {
    /// Flight gear is told from its name; anything with a standard gamepad layout is a gamepad.
    pub fn guess(name: &str, gamepad_layout: bool) -> Self {
        let n = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if has(&["pedal", "rudder", "tfrp", "crosswind"]) { Self::Pedals }
        else if has(&["yoke"]) { Self::Yoke }
        else if has(&["throttle", "quadrant", "twcs", "bravo"]) && !has(&["stick", "hotas"]) { Self::Throttle }
        else if has(&["stick", "hotas", "extreme 3d", "t.16000", "t16000", "warthog", "sidewinder", "gladiator"]) { Self::Stick }
        else if gamepad_layout { Self::Gamepad } else { Self::Stick }
    }
}

/// A connected device and what it reads right now.
#[derive(Clone, Debug)]
pub struct Device {
    pub name: String, pub kind: DeviceKind,
    /// The key of its bindings in [`crate::Controls::devices`].
    pub profile: String,
    /// Raw values, -1 to 1 (triggers 0 to 1). A device that is not a gamepad names them `a00`, `a01`…, and its hats `hat0x`…
    pub axes: BTreeMap<String, f64>,
    /// Held buttons are true. Hats also appear as `hat0_up` and so on.
    pub buttons: BTreeMap<String, bool>,
}
/// Everything plugged in, for bindings menus that show live values.
#[derive(Resource, Default, Debug)]
pub struct Devices(pub BTreeMap<usize, Device>);

pub(crate) struct Reader(Option<Gilrs>);
/// The buttons pressed in this frame, by device.
#[derive(Resource, Default)]
pub(crate) struct Pressed(pub Vec<(usize, String)>);

impl Default for Reader {
    fn default() -> Self {
        // Our own dead zones and curves; gilrs's filters would eat small lever movements.
        Self(GilrsBuilder::new().with_default_filters(false).with_force_feedback(false).build().map_err(|e| warn!("no game controllers: {e}")).ok())
    }
}

fn pad_button(b: Button) -> Option<String> { (b != Button::Unknown).then(|| format!("{b:?}")) }
/// Raw devices: the engine's code holds the kind in the upper half and the index below.
fn raw_name(code: u32) -> String { match code >> 16 { 0 => format!("b{}", code & 0xffff), 1 => format!("a{:02}", code & 0xffff), _ => format!("hat{}{}", (code & 0xffff) / 2, if code & 1 == 0 { "x" } else { "y" }) } }

fn describe(g: &gilrs::Gamepad) -> Device {
    let name = g.name().to_string();
    // Only Windows' own gamepads come without a hardware id.
    let windows_pad = g.uuid() == [0; 16];
    let kind = if windows_pad { DeviceKind::Gamepad } else { DeviceKind::guess(&name, g.map_name().is_some()) };
    let id: String = g.uuid().iter().map(|b| format!("{b:02x}")).collect();
    let profile = if kind == DeviceKind::Gamepad { "gamepad".into() } else { format!("{id} {name}") };
    Device { name, kind, profile, axes: default(), buttons: default() }
}

impl Device {
    fn gamepad(&self) -> bool { self.kind == DeviceKind::Gamepad }
    fn axis(&mut self, a: Axis, v: f32, code: u32, out: &mut Vec<(usize, String)>, id: usize) {
        let mut v = v as f64;
        if self.gamepad() && a != Axis::Unknown { self.axes.insert(format!("{a:?}"), v); return }
        // gilrs turns what it takes for stick Y axes upside down; a raw device keeps its own sense.
        if matches!(a, Axis::LeftStickY | Axis::RightStickY | Axis::DPadY) { v = -v }
        let name = raw_name(code);
        if name.starts_with("hat") {
            let (stem, x) = (&name[..name.len() - 1], name.ends_with('x'));
            let (less, more) = if x { ("left", "right") } else { ("up", "down") };
            for (dir, on) in [(less, v < -0.5), (more, v > 0.5)] {
                let b = format!("{stem}_{dir}");
                if self.buttons.insert(b.clone(), on) != Some(true) && on { out.push((id, b)) }
            }
        }
        self.axes.insert(name, v);
    }
    fn button(&mut self, b: Button, v: f64, down: bool, code: u32, out: &mut Vec<(usize, String)>, id: usize) {
        let name = if self.gamepad() { pad_button(b) } else { None }.unwrap_or_else(|| raw_name(code));
        // Known layouts make buttons of some levers (0 to 1); to us they stay axes.
        if name.starts_with('a') { self.axes.insert(name, v * 2.0 - 1.0); return }
        // Triggers are axes to a pilot.
        if matches!(name.as_str(), "LeftTrigger2" | "RightTrigger2") { self.axes.insert(name, v); return }
        if self.buttons.insert(name.clone(), down) != Some(true) && down { out.push((id, name)) }
    }
}

/// Reads everything waiting and keeps [`Devices`] up to date, including devices plugged in or pulled out.
pub(crate) fn read(mut reader: NonSendMut<Reader>, mut devices: ResMut<Devices>, mut pressed: ResMut<Pressed>) {
    pressed.0.clear();
    let Some(gilrs) = &mut reader.0 else { return };
    let mut fresh: Vec<usize> = gilrs.gamepads().map(|(id, _)| id.into()).filter(|id| !devices.0.contains_key(id)).collect();
    while let Some(e) = gilrs.next_event() {
        let id: usize = e.id.into();
        match e.event {
            EventType::Disconnected => { devices.0.remove(&id); fresh.retain(|&f| f != id); continue }
            EventType::Connected => { devices.0.remove(&id); if !fresh.contains(&id) { fresh.push(id) } continue }
            _ => {}
        }
        let d = devices.0.entry(id).or_insert_with(|| describe(&gilrs.gamepad(e.id)));
        match e.event {
            EventType::AxisChanged(a, v, c) => d.axis(a, v, c.into_u32(), &mut pressed.0, id),
            EventType::ButtonChanged(b, v, c) => { let down = if v > 0.6 { true } else if v < 0.4 { false } else { still_held(d, b, c.into_u32()) }; d.button(b, v as f64, down, c.into_u32(), &mut pressed.0, id) }
            _ => {}
        }
    }
    for id in fresh {
        let Some((_, g)) = gilrs.gamepads().find(|(i, _)| usize::from(*i) == id) else { continue };
        let d = devices.0.entry(id).or_insert_with(|| describe(&g));
        info!("controller: {} ({:?})", d.name, d.kind);
    }
}
/// Between the two thresholds a trigger keeps the state it had.
fn still_held(d: &Device, b: Button, code: u32) -> bool {
    let name = if d.gamepad() { pad_button(b) } else { None }.unwrap_or_else(|| raw_name(code));
    d.buttons.get(&name).copied().unwrap_or(false)
}
