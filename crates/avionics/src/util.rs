//! Small things every instrument needs.
use fdm::{Node, Props};

/// SimGear's first-order low-pass filter; `ratio` is the time step over the time constant.
pub fn low_pass(current: f64, target: f64, ratio: f64) -> f64 {
    if ratio < 0.0 {
        if ratio < -1.0 { target } else { current }
    } else if ratio < 0.2 {
        current * (1.0 - ratio) + target * ratio
    } else if ratio > 5.0 {
        target
    } else {
        target + (current - target) * (-ratio).exp()
    }
}

/// -180 to 180.
pub fn signed(deg: f64) -> f64 {
    (deg + 180.0).rem_euclid(360.0) - 180.0
}
/// 0 to 360.
pub fn compass(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}

/// The node, given `value` if nothing has set it yet (the aircraft's own files take precedence).
pub fn preset(node: Node, value: f64) -> Node {
    if !node.has_value() {
        node.set(value);
    }
    node
}
pub fn preset_int(node: Node, value: i32) -> Node {
    if !node.has_value() {
        node.set_int(value);
    }
    node
}
pub fn preset_bool(node: Node, value: bool) -> Node {
    if !node.has_value() {
        node.set_bool(value);
    }
    node
}

/// Writes only on change, so that text properties are not rebuilt every frame.
pub fn put_str(node: &Node, text: &str) {
    if !node.has_value() || node.str() != text {
        node.set_str(text);
    }
}

/// The instance number: the `<number>` tag, or the `n` attribute of the entry.
pub fn index(entry: &Node) -> i32 {
    entry.find("number").map_or(entry.index(), |n| n.get() as i32)
}

/// One entry of `instrumentation.xml` or `systems.xml`.
pub struct Spec {
    pub props: Props,
    entry: Node,
}
impl Spec {
    pub fn new(props: &Props, entry: Node) -> Self {
        Self { props: props.clone(), entry }
    }
    pub fn text(&self, path: &str, default: &str) -> String {
        self.entry.find(path).filter(|n| n.has_value()).map_or_else(|| default.to_string(), |n| n.str().trim().to_string())
    }
    pub fn number(&self, path: &str, default: f64) -> f64 {
        self.entry.find(path).filter(|n| n.has_value()).map_or(default, |n| n.get())
    }
    pub fn flag(&self, path: &str) -> bool {
        self.entry.find(path).is_some_and(|n| n.bool())
    }
    pub fn all(&self, name: &str) -> Vec<String> {
        self.entry.children_named(name).iter().map(|n| n.str().trim().to_string()).collect()
    }
    /// The property an entry names, or the default one.
    pub fn source(&self, path: &str, default: &str) -> Node {
        self.props.node(&self.text(path, default))
    }
    pub fn name(&self, default: &str) -> String {
        self.text("name", default)
    }
    /// `/<branch>/<name>[number]`, where the instrument keeps its properties.
    pub fn root(&self, branch: &str, default: &str) -> Node {
        self.props.node(&format!("/{branch}/{}[{}]", self.name(default), index(&self.entry)))
    }
    pub fn index(&self) -> i32 {
        index(&self.entry)
    }
}

/// Serviceability, power button and supply voltage, as FlightGear's instruments check them.
pub struct Power {
    serviceable: Node,
    button: Node,
    supply: Node,
    min_volts: f64,
    operable: Node,
}
impl Power {
    pub fn new(spec: &Spec, root: &Node, default_supply: &str) -> Self {
        let supply = spec.text("power-supply", default_supply);
        Self {
            serviceable: preset_bool(root.child("serviceable"), true),
            button: preset_bool(root.child("power-btn"), true),
            supply: spec.props.node(&supply),
            min_volts: spec.number("minimum-supply-volts", spec.number("bus-volts", 1.0)),
            operable: root.child("operable"),
        }
    }
    /// Is it working this frame? Also writes `operable`.
    pub fn on(&self) -> bool {
        let on = self.serviceable.bool() && self.button.bool() && self.supply.get() >= self.min_volts;
        self.operable.set_bool(on);
        on
    }
}
