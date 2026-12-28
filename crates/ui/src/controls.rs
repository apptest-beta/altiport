//! The list of keys and levers. It lives in `controls.json` beside the game, which the pilot's side writes and reads again when it
//! changes; asking it to learn a key is done by writing `learn` into that file.
use bevy::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf, time::SystemTime};

#[derive(Resource)]
pub struct Bindings { path: PathBuf, stamp: Option<SystemTime>, wait: f32, whole: Value, pub list: List }
/// What a page needs of the file.
#[derive(Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct List { pub learn: Option<Value>, pub actions: Vec<Line>, pub axes: BTreeMap<String, String>, pub devices: BTreeMap<String, Device> }
#[derive(Deserialize, Default, Clone, PartialEq, Debug)] #[serde(default)] pub struct Line { pub id: String, pub name: String, pub group: String, pub keys: Vec<String>, pub shown: Vec<String>, pub usual: Vec<String> }
#[derive(Deserialize, Default, Clone, PartialEq, Debug)] #[serde(default)] pub struct Device { pub name: String, pub axes: Vec<Axis>, pub buttons: BTreeMap<String, String> }
#[derive(Deserialize, Default, Clone, PartialEq, Debug)] #[serde(default)] pub struct Axis { pub control: String, pub target: String, pub invert: bool }

impl Default for Bindings { fn default() -> Self { Self::at(common::sim::root().join("controls.json")) } }
impl Bindings {
    pub fn at(path: PathBuf) -> Self { Self { path, stamp: None, wait: 0.0, whole: Value::Null, list: List::default() } }
    /// Reads the file again. A missing or broken one gives an empty list.
    pub fn read(&mut self) {
        self.stamp = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        self.whole = std::fs::read(&self.path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        self.list = List::deserialize(&self.whole).unwrap_or_default();
    }
    /// Looks for a change a few times a second.
    pub fn changed(&mut self, dt: f32) -> bool {
        self.wait -= dt; if self.wait > 0.0 { return false }
        self.wait = 0.2;
        if std::fs::metadata(&self.path).and_then(|m| m.modified()).ok() == self.stamp { return false }
        let before = self.list.clone(); self.read(); self.list != before
    }
    fn line(&self, id: &str) -> Option<&Line> { self.list.actions.iter().find(|a| a.id == id) }
    /// Whether the keys of an action went down in this frame. `usual` counts when the list could not be read.
    pub fn hit(&self, id: &str, usual: KeyCode, keys: &ButtonInput<KeyCode>) -> bool {
        use KeyCode::*;
        let held = [("Ctrl", [ControlLeft, ControlRight]), ("Shift", [ShiftLeft, ShiftRight]), ("Alt", [AltLeft, AltRight])]; let bare = !held.iter().any(|h| keys.any_pressed(h.1));
        let Some(line) = self.line(id) else { return bare && keys.just_pressed(usual) };
        line.keys.iter().any(|chord| { let (mods, key) = chord.rsplit_once('+').unwrap_or(("", chord)); held.iter().all(|(name, both)| mods.split('+').any(|m| m == *name) == keys.any_pressed(*both)) && keys.get_just_pressed().any(|k| format!("{k:?}") == key) })
    }
    /// The key of an action as a page writes it. Laptops have no number pad, so any other key goes first.
    pub fn cap(&self, id: &str) -> Option<&str> { let a = self.line(id)?; a.shown.iter().find(|k| !k.contains("Num")).or(a.shown.first()).map(String::as_str) }
    pub fn learning(&self) -> bool { self.list.learn.is_some() }
    /// Whether exactly this line is waiting for a key or lever.
    pub fn waits(&self, axis: bool, id: &str) -> bool { self.list.learn.as_ref().and_then(|l| l.get(if axis { "axis" } else { "action" })).and_then(Value::as_str) == Some(id) }
    fn write(&mut self) {
        if self.whole.is_null() { return }
        // Written aside first, so that nobody ever reads half a file.
        let half = self.path.with_extension("json.menu");
        let text = serde_json::to_string_pretty(&self.whole).unwrap_or_default();
        if let Err(e) = std::fs::write(&half, text).and_then(|_| std::fs::rename(&half, &self.path)) { warn!("could not save the controls: {e}") }
        self.read();
    }
    pub fn learn(&mut self, axis: bool, id: &str) { self.read(); if self.whole.is_object() { self.whole["learn"] = if axis { json!({ "axis": id }) } else { json!({ "action": id }) }; self.write() } }
    pub fn give_up(&mut self) { self.read(); if self.whole.is_object() { self.whole["learn"] = Value::Null; self.write() } }
    /// Gives one action, or with an empty name all of them, its usual keys back.
    pub fn usual(&mut self, id: &str) {
        self.read();
        let Some(mine) = self.list.actions.iter().find(|a| a.id == id || id.is_empty()).cloned() else { return };
        // The free camera and the aircraft are never used together and may share keys.
        let camera = |g: &str| g == "Free camera";
        for a in self.whole["actions"].as_array_mut().into_iter().flatten() {
            if id.is_empty() || a["id"] == mine.id.as_str() { a["keys"] = a["usual"].clone() }
            else if camera(a["group"].as_str().unwrap_or("")) == camera(&mine.group) && let Some(k) = a["keys"].as_array_mut() { k.retain(|k| !mine.usual.iter().any(|u| k == u.as_str())) }
        }
        self.write();
    }
    pub fn invert(&mut self, device: &str, control: &str) {
        self.read();
        for a in self.whole["devices"][device]["axes"].as_array_mut().into_iter().flatten() { if a["control"] == control { a["invert"] = json!(!a["invert"].as_bool().unwrap_or(false)) } }
        self.write();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(name: &str, v: Value) -> Bindings { let p = std::env::temp_dir().join(format!("altiport-{name}-{}.json", std::process::id())); std::fs::write(&p, v.to_string()).unwrap(); let mut b = Bindings::at(p); b.read(); b }
    #[test] fn a_missing_file_is_no_trouble() { let mut b = Bindings::at("no/such/file.json".into()); b.read(); b.learn(false, "Gear"); b.usual(""); b.invert("a", "b"); assert_eq!(b.list, List::default()); }
    #[test] fn asks_to_learn_and_keeps_what_it_does_not_know() {
        let mut b = file("learn", json!({ "learn": null, "extra": 7, "actions": [{ "id": "Gear", "name": "Gear", "group": "Aircraft", "keys": ["KeyG"], "shown": ["G"], "usual": ["KeyG"] }] }));
        b.learn(false, "Gear"); assert!(b.waits(false, "Gear") && !b.waits(true, "Gear")); assert_eq!(b.whole["extra"], 7);
        b.give_up(); assert!(!b.learning()); let _ = std::fs::remove_file(&b.path);
    }
    #[test] fn a_page_hears_the_key_the_pilot_chose() {
        let mut b = file("hit", json!({ "actions": [{ "id": "Map", "keys": ["Shift+KeyJ"], "shown": ["Shift+J"] }] })); let mut k = ButtonInput::<KeyCode>::default();
        k.press(KeyCode::KeyJ); assert!(!b.hit("Map", KeyCode::KeyM, &k)); k.press(KeyCode::ShiftLeft); assert!(b.hit("Map", KeyCode::KeyM, &k)); assert_eq!(b.cap("Map"), Some("Shift+J"));
        k.reset_all(); k.press(KeyCode::KeyM); assert!(!b.hit("Map", KeyCode::KeyM, &k)); b.list = List::default(); assert!(b.hit("Map", KeyCode::KeyM, &k)); let _ = std::fs::remove_file(&b.path);
    }
    #[test] fn usual_keys_are_taken_back_from_others() {
        let line = |id: &str, group: &str, keys: &[&str], usual: &[&str]| json!({ "id": id, "group": group, "keys": keys, "usual": usual });
        let mut b = file("usual", json!({ "actions": [line("Gear", "Aircraft", &["KeyJ"], &["KeyG"]), line("Horn", "Aircraft", &["KeyG", "KeyH"], &["KeyH"]), line("Sink", "Free camera", &["KeyG"], &["KeyG"])], "devices": { "x": { "axes": [{ "control": "a", "target": "Roll" }] } } }));
        b.usual("Gear"); let keys: Vec<_> = b.list.actions.iter().map(|a| a.keys.join(" ")).collect(); assert_eq!(keys, ["KeyG", "KeyH", "KeyG"]);
        b.invert("x", "a"); assert!(b.list.devices["x"].axes[0].invert); let _ = std::fs::remove_file(&b.path);
    }
}
