//! Reads FlightGear `<PropertyList>` XML files into the property tree, with `include`, `alias`, `n` and typed values.
use crate::{Node, Props};
use std::{collections::HashMap, path::{Path, PathBuf}};

/// Maps FlightGear paths such as `Aircraft/c172p/Models/x.xml` to real files.
#[derive(Clone, Debug, Default)]
pub struct Paths { /// The aircraft's own folder, and the name it goes by in `Aircraft/<name>/`.
    pub aircraft: PathBuf, pub name: String, /// FlightGear's shared data folder.
    pub shared: PathBuf }
impl Paths {
    /// Looks beside `from` first, then in the aircraft folder, then in the shared data.
    pub fn find(&self, path: &str, from: Option<&Path>) -> Option<PathBuf> {
        let path = path.trim().replace('\\', "/"); let path = if path.starts_with("/Aircraft/") { path[1..].to_string() } else { path }; let own = path.strip_prefix("Aircraft/").and_then(|p| p.strip_prefix(self.name.as_str())).map(|p| p.trim_start_matches('/'));
        from.map(|d| d.join(&path)).into_iter().chain(own.map(|p| self.aircraft.join(p))).chain([self.aircraft.join(&path), self.shared.join(&path)]).find(|p| p.is_file())
    }
}

/// Reads `file` into a branch of its own, for models and rules. Absolute aliases then mean "from the top of this file".
pub fn load_private(props: &Props, file: &Path, paths: &Paths, missing: &mut Vec<String>) -> Node {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = props.node(&format!("/altiport/xml/doc[{}]", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))); load_at(&n, &n, file, paths, missing); n
}
/// Reads `file` into `into`. Files that cannot be found or read are listed in `missing`; loading carries on.
pub fn load(props: &Props, into: &Node, file: &Path, paths: &Paths, missing: &mut Vec<String>) { load_at(&props.node("/"), into, file, paths, missing) }
fn load_at(top: &Node, into: &Node, file: &Path, paths: &Paths, missing: &mut Vec<String>) { open(file, missing, |x, dir, missing| read(top, into, x, dir, paths, missing)) }
fn open(file: &Path, missing: &mut Vec<String>, then: impl FnOnce(roxmltree::Node, &Path, &mut Vec<String>)) {
    let text = match std::fs::read(file) { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(e) => { missing.push(format!("{}: {e}", file.display())); return } };
    // A few files have a tab in their first line, where the parser wants a space.
    let text = if text.starts_with("<?xml\t") { text.replacen('\t', " ", 1) } else { text };
    let opt = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    match roxmltree::Document::parse_with_options(&text, opt) {
        Ok(doc) => then(doc.root_element(), file.parent().unwrap_or(Path::new(".")), missing),
        Err(e) => missing.push(format!("{}: {e}", file.display())),
    }
}
fn read(top: &Node, node: &Node, x: roxmltree::Node, dir: &Path, paths: &Paths, missing: &mut Vec<String>) {
    if let Some(inc) = x.attribute("include") {
        match paths.find(inc, Some(dir)) { Some(f) => load_at(top, node, &f, paths, missing), None => missing.push(inc.to_string()) }
    }
    if let Some(a) = x.attribute("alias") {
        let target = if a.starts_with('/') { top.child(a.trim_start_matches('/')) } else { node.child(a) };
        if target != *node { node.alias(&target); }
    }
    let mut seen = HashMap::new();
    if children(top, node, x, dir, paths, missing, &mut seen) || x.attribute("alias").is_some() { return }
    let text: String = x.children().filter_map(|c| c.text()).collect(); let t = text.trim();
    match x.attribute("type") {
        Some("bool") => node.set_bool(t == "true" || t.parse::<f64>().is_ok_and(|v| v != 0.0)),
        Some("int" | "long") => node.set_int(t.parse::<f64>().unwrap_or(0.0) as i32),
        Some("float" | "double") => node.set(t.parse().unwrap_or(0.0)),
        Some("string") => node.set_str(&text),
        _ if !t.is_empty() => node.set_untyped(t),
        _ => {}
    }
}
/// Reads what stands inside an element; says whether there was anything. `seen` counts the children of each name.
fn children(top: &Node, node: &Node, x: roxmltree::Node, dir: &Path, paths: &Paths, missing: &mut Vec<String>, seen: &mut HashMap<String, i32>) -> bool {
    let mut any = false;
    for c in x.children().filter(|c| c.is_element()) {
        any = true; let name = c.tag_name().name();
        // Such an element only brings in another file, whose contents count as if they stood here.
        if let (Some(inc), Some("y")) = (c.attribute("include"), c.attribute("omit-node")) {
            match paths.find(inc, Some(dir)) { Some(f) => open(&f, missing, |x, dir, missing| { children(top, node, x, dir, paths, missing, seen); }), None => missing.push(inc.to_string()) } continue
        }
        let next = seen.entry(name.to_string()).or_insert(0);
        let i = c.attribute("n").and_then(|n| n.trim().parse().ok()).unwrap_or(*next); *next = (*next).max(i + 1);
        read(top, &node.child(&format!("{name}[{i}]")), c, dir, paths, missing);
    }
    any
}
