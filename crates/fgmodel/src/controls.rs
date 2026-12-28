//! Clicking, turning and describing switches, knobs and levers, as SimGear's pick, knob and slider animations do.
use crate::{Button, Model, Moves, format::{Arg, printf}};
use fdm::{Kind, Node, Props};
use fgsys::{command::Binding, expr::Cond};
use nasal::{Nasal, Val};

pub(crate) struct Action { pub buttons: Vec<i32>, pub down: Vec<Binding>, pub up: Vec<Binding>, /// Seconds between repeats while held.
    pub repeat: Option<f64> }
/// The bindings of a knob or slider. The `shift_` lists are used with shift held.
#[derive(Default)]
pub(crate) struct Knob { pub action: Vec<Binding>, pub increase: Vec<Binding>, pub decrease: Vec<Binding>, pub shift_action: Vec<Binding>, pub shift_increase: Vec<Binding>, pub shift_decrease: Vec<Binding>, pub release: Vec<Binding>, pub interval: f64 }
pub(crate) enum Does { Pick(Vec<Action>), Knob(Box<Knob>) }
/// One pick, knob or slider animation.
pub(crate) struct Handler { pub cond: Cond, pub does: Does, /// The `<set-tooltip>` bindings under `<hovered>`.
    pub hover: Vec<Node>, pub label: String, /// What the handler changes, for a read-out when there is no tooltip.
    pub property: Option<Node>, /// Pixels of mouse travel for each click, if it only goes up and down.
    pub lever: Option<f32> }
impl Handler {
    pub fn acts(&self) -> bool { match &self.does { Does::Pick(a) => !a.is_empty(), Does::Knob(_) => true } }
    /// Turned rather than clicked.
    pub fn turns(&self) -> bool { match &self.does { Does::Knob(_) => true, Does::Pick(a) => a.iter().any(|a| a.buttons.iter().any(|&b| b == 3 || b == 4)) } }

    pub fn read(props: &Props, cfg: &Node, problems: &mut Vec<String>) -> Self {
        let mut list = |n: &Node, tag: &str| Binding::all(props, n, tag).unwrap_or_else(|e| { problems.push(format!("binding: {e}")); vec![] });
        let kind = cfg.find("type").map_or(String::new(), |t| t.str());
        let does = if kind.trim() == "knob" || kind.trim() == "slider" {
            let mut group = |tag: &str| cfg.find(tag).map_or(vec![], |n| list(&n, "binding"));
            let (action, increase, decrease, release) = (group("action"), group("increase"), group("decrease"), group("release"));
            let explicit = ["shift-action", "shift-increase", "shift-decrease"].iter().any(|t| cfg.find(t).is_some());
            let [shift_action, shift_increase, shift_decrease] = if explicit {
                [group("shift-action"), group("shift-increase"), group("shift-decrease")]
            } else {
                let times = cfg.find("shift-repeat").map_or(10, |n| n.get() as usize).min(100);
                [&action, &increase, &decrease].map(|l| std::iter::repeat_n(l, times).flatten().cloned().collect())
            };
            let interval = cfg.find("interval-sec").map_or(0.1, |n| n.get());
            Does::Knob(Box::new(Knob { action, increase, decrease, shift_action, shift_increase, shift_decrease, release, interval }))
        } else {
            Does::Pick(cfg.children_named("action").iter().map(|a| {
                let mut buttons: Vec<i32> = a.children_named(if kind.trim() == "touch" { "touch" } else { "button" }).iter().map(|b| b.get() as i32).collect();
                if buttons.is_empty() { buttons.push(0) }
                let up = a.find("mod-up").map_or(vec![], |n| list(&n, "binding"));
                let repeat = a.find("repeatable").is_some_and(|r| r.bool()).then(|| a.find("interval-sec").map_or(0.1, |n| n.get()));
                Action { buttons, down: list(a, "binding"), up, repeat }
            }).collect())
        };
        let hover: Vec<Node> = cfg.find("hovered").map_or(vec![], |h| h.children_named("binding")).into_iter().filter(|b| b.find("command").is_some_and(|c| c.str().trim() == "set-tooltip")).collect();
        let first_property = |n: &Node| n.find("property").map(|p| props.node(p.str().trim()));
        let property = first_property(cfg).or_else(|| {
            let groups = ["action", "increase", "decrease"].iter().flat_map(|t| cfg.children_named(t));
            groups.flat_map(|g| g.children_named("binding")).find_map(|b| first_property(&b))
        });
        Self { cond: Cond::of(props, cfg).unwrap_or(Cond::Always), does, hover, label: String::new(), property, lever: cfg.find("drag-direction").filter(|d| d.str().trim() == "vertical").map(|_| cfg.find("drag-scale-px").map_or(10.0, |s| s.get().max(2.0)) as f32) }
    }
}

/// The control the mouse is down on.
pub(crate) struct Held { control: usize, handler: usize, action: usize, button: i32, shift: bool, timer: f64, turned: bool }
#[derive(Default)]
pub(crate) struct Controls { pub handlers: Vec<Handler>, /// The handlers on each control, innermost first: the first whose condition holds and takes the button wins.
    pub chains: Vec<Vec<usize>>, held: Option<Held>, wheel: (usize, f64) }

impl Controls {
    /// By the name of the part as its author wrote it, or by the property a knob turns.
    pub fn moves(&self, chain: &[usize], part: &str) -> Moves {
        let turns = |what: &[&str]| chain.iter().any(|&h| matches!(self.handlers[h].does, Does::Knob(_)) && self.handlers[h].property.as_ref().is_some_and(|p| { let p = p.path(); what.iter().any(|w| p.ends_with(w)) }));
        if matches!(part, "thr_l_body" | "thr_r_body" | "rev_l" | "rev_r") || turns(&["/throttle"]) { Moves::Throttle }
        else if part.starts_with("FlapsLever") || part == "FlapSwitch" || turns(&["/controls/flight/flaps", "/controls/flight/flaplever"]) { Moves::Flaps } else { Moves::Other }
    }
}
fn fire(vm: &Nasal, list: &[Binding], amount: f64) { for b in list { b.run(vm, amount) } }
fn fire_knob(vm: &Nasal, k: &Knob, up: bool, shift: bool) {
    let (action, increase, decrease) = if shift { (&k.shift_action, &k.shift_increase, &k.shift_decrease) } else { (&k.action, &k.increase, &k.decrease) };
    fire(vm, action, if up { 1.0 } else { -1.0 });
    fire(vm, if up { increase } else { decrease }, 1.0);
}
/// Scripts ask for the shift key through the property FlightGear keeps it in.
fn set_shift(vm: &Nasal, shift: bool) { vm.props.node("/devices/status/keyboard/shift").set_bool(shift) }

impl Model {
    pub(crate) fn do_press(&mut self, vm: &Nasal, control: usize, button: Button, shift: bool) {
        let c = &mut self.rig.controls;
        let Some(chain) = c.chains.get(control) else { return };
        let button = match button { Button::Left => 0, Button::Middle => 1, Button::Right => 2 };
        for &h in chain {
            let handler = &c.handlers[h];
            if !handler.cond.test() { continue }
            match &handler.does {
                Does::Pick(actions) => {
                    let Some(a) = actions.iter().position(|a| a.buttons.contains(&button)) else { continue };
                    set_shift(vm, shift);
                    fire(vm, &actions[a].down, 1.0);
                    let timer = -actions[a].repeat.unwrap_or(0.0);
                    c.held = Some(Held { control, handler: h, action: a, button, shift, timer, turned: false });
                }
                Does::Knob(k) => {
                    set_shift(vm, shift);
                    c.held = Some(Held { control, handler: h, action: 0, button, shift, timer: -k.interval, turned: false });
                }
            }
            return;
        }
    }

    pub(crate) fn do_release(&mut self, vm: &Nasal, control: usize) {
        let c = &mut self.rig.controls;
        if c.held.as_ref().is_none_or(|h| h.control != control) { return }
        let held = c.held.take().unwrap();
        match &c.handlers[held.handler].does {
            Does::Pick(actions) => fire(vm, &actions[held.action].up, 1.0),
            // A knob acts when let go, unless the press turned into a drag. Anything but the left button turns it down.
            Does::Knob(k) => {
                if !held.turned { fire_knob(vm, k, held.button == 0, held.shift) }
                fire(vm, &k.release, 1.0);
            }
        }
        set_shift(vm, false);
    }

    pub(crate) fn do_hold(&mut self, vm: &Nasal, dt: f64) {
        let c = &mut self.rig.controls;
        let Some(held) = &mut c.held else { return };
        let handler = &c.handlers[held.handler];
        if !handler.cond.test() { return }
        let interval = match &handler.does {
            Does::Pick(a) => match a[held.action].repeat { Some(i) => i, None => return },
            Does::Knob(k) if !held.turned => k.interval,
            Does::Knob(_) => return,
        };
        held.timer += dt;
        // No interval means once a frame; a long stall must not fire a burst.
        let mut times = 0;
        if interval <= 0.0 { times = 1 } else { while interval < held.timer && times < 20 { held.timer -= interval; times += 1 } }
        for _ in 0..times {
            match &handler.does { Does::Pick(a) => fire(vm, &a[held.action].down, 1.0), Does::Knob(k) => fire_knob(vm, k, held.button == 0, held.shift) }
        }
    }

    pub(crate) fn do_turn(&mut self, vm: &Nasal, control: usize, clicks: f64, shift: bool) {
        let c = &mut self.rig.controls;
        let Some(chain) = c.chains.get(control) else { return };
        if let Some(h) = &mut c.held && h.control == control { h.turned = true }
        // Fine wheels and touchpads send parts of a click.
        if c.wheel.0 != control || c.wheel.1 * clicks < 0.0 { c.wheel = (control, 0.0) }
        c.wheel.1 += clicks;
        let whole = c.wheel.1.trunc().clamp(-50.0, 50.0);
        c.wheel.1 -= c.wheel.1.trunc();
        let (up, button) = (whole > 0.0, if whole > 0.0 { 3 } else { 4 });
        for _ in 0..whole.abs() as u32 {
            for &h in chain {
                let handler = &c.handlers[h];
                if !handler.cond.test() { continue }
                match &handler.does {
                    Does::Knob(k) => { set_shift(vm, shift); fire_knob(vm, k, up, shift); fire(vm, &k.release, 1.0) }
                    Does::Pick(actions) => {
                        let Some(a) = actions.iter().find(|a| a.buttons.contains(&button)) else { continue };
                        set_shift(vm, shift);
                        fire(vm, &a.down, 1.0);
                        fire(vm, &a.up, 1.0);
                    }
                }
                break;
            }
        }
        if whole != 0.0 { set_shift(vm, false) }
    }

    pub(crate) fn do_describe(&self, vm: &Nasal, control: usize) -> Option<String> {
        let c = &self.rig.controls;
        let chain = c.chains.get(control)?;
        let live = || chain.iter().map(|&h| &c.handlers[h]).filter(|h| h.cond.test());
        let first = live().next()?;
        for handler in live() {
            for tip in &handler.hover {
                if !Cond::of(&vm.props, tip).is_ok_and(|c| c.test()) { continue }
                return Some(tooltip(vm, tip));
            }
        }
        Some(match &first.property {
            Some(p) if p.kind() != Kind::None => format!("{} · {}", first.label, plain(p)),
            _ => first.label.clone(),
        })
    }
}

fn plain(p: &Node) -> String {
    match p.kind() {
        Kind::Bool => if p.bool() { "on" } else { "off" }.into(),
        Kind::Text => p.str(),
        _ => { let v = p.get(); if v == v.round() { format!("{v:.0}") } else { format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').into() } }
    }
}

fn tooltip(vm: &Nasal, tip: &Node) -> String {
    let label = tip.find("label").or_else(|| tip.find("tooltip-id")).map_or(String::new(), |l| l.str());
    let mapping = tip.find("mapping").map_or(String::new(), |m| m.str().trim().to_string());
    let args: Vec<Arg> = tip.children_named("property").iter().map(|p| {
        let target = vm.props.node(p.str().trim());
        let v = target.get();
        match mapping.as_str() {
            "percent" => Arg::Num(v * 100.0),
            "heading" => Arg::Num(v.rem_euclid(360.0)),
            "on-off" => Arg::Str(if target.bool() { "on" } else { "off" }.into()),
            "up-down" => Arg::Str(if target.bool() { "up" } else { "down" }.into()),
            "down-up" => Arg::Str(if target.bool() { "down" } else { "up" }.into()),
            "nasal" => {
                let script = tip.find("script").map_or(String::new(), |s| s.str());
                let result = vm.eval("__tooltip", &format!("func {{\n{script}\n}}")).and_then(|f| vm.call(&f, &Val::Nil, &[Val::Num(v)]));
                match result { Ok(r) => Arg::Str(r.text()), Err(e) => { vm.error(format!("tooltip: {e}")); Arg::Num(v) } }
            }
            _ if target.kind() == Kind::Text => Arg::Str(target.str()),
            _ => Arg::Num(v),
        }
    }).collect();
    let text = if args.is_empty() { label } else { printf(&label, &args).replacen(": ", " · ", 1) };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
