//! What the pilot's hands and feet do: keys, buttons, levers and the mouse become [`Pilot`] and [`Do`].
use crate::{Action, AxisBinding, Cameras, Chord, Controls, Learn, Target, ViewKind, devices::{Device, DeviceKind, Devices, Pressed}, response::*};
use bevy::{input::mouse::AccumulatedMouseMotion, input_focus::InputFocus, math::DVec2, prelude::*, text::EditableText};
use common::{radio::{Ask, Radio}, Autopilot as Hold, Command, Do, Flight, Light, Mouse, MouseFlies, Notice, Paused, Pilot, Settings, Setup, Stage, sim};
use fgsys::{Aircraft, switches};
use std::collections::{BTreeMap, BTreeSet};

/// Which actions are going on, whatever they are bound to.
#[derive(Resource, Default, Debug)]
pub struct Input {
    /// Keys held, each with the action it began: letting go of Ctrl first does not turn one action into another.
    keys: Vec<(KeyCode, Action)>,
    /// Seconds each action has been held; 0 in the first frame.
    held: BTreeMap<Action, f64>,
    ended: BTreeSet<Action>,
    /// A joystick's hat, and a gamepad's look stick: right and up positive.
    pub(crate) hat: Vec2, pub(crate) look: Vec2,
}
impl Input {
    pub fn held(&self, a: Action) -> bool { self.held.contains_key(&a) }
    pub fn pressed_now(&self, a: Action) -> bool { self.held.get(&a) == Some(&0.0) }
    pub fn let_go(&self, a: Action) -> bool { self.ended.contains(&a) }
    /// -1, 0 or 1 from a pair of actions.
    pub(crate) fn way(&self, plus: Action, minus: Action) -> f64 { (self.held(plus) as i8 - self.held(minus) as i8) as f64 }
    fn seconds(&self, a: Action) -> Option<f64> { self.held.get(&a).copied() }
    /// Takes over what is held in this frame.
    fn turn(&mut self, now: BTreeSet<Action>, dt: f64) {
        self.ended = self.held.keys().filter(|a| !now.contains(a)).copied().collect();
        self.held = now.into_iter().map(|a| (a, self.held.get(&a).map_or(0.0, |t| t + dt.max(1e-6)))).collect();
    }
}

/// The modifiers held down, as [`Chord::mods`] counts them. A key is not its own modifier.
fn mods(keys: &ButtonInput<KeyCode>, but: KeyCode) -> u8 {
    let any = |a, b| (a != but && keys.pressed(a)) || (b != but && keys.pressed(b));
    any(KeyCode::ControlLeft, KeyCode::ControlRight) as u8 | (any(KeyCode::ShiftLeft, KeyCode::ShiftRight) as u8) << 1 | (any(KeyCode::AltLeft, KeyCode::AltRight) as u8) << 2
}
/// The free camera has keys of its own, which otherwise mean something else.
fn of_drone(a: Action) -> bool { a.group() == "Free camera" }
/// The actions a key begins. While the free camera is out its keys win, and its fast key may be held with them.
fn meant(c: &Controls, key: KeyCode, mods: u8, drone: bool) -> Vec<Action> {
    let hits = |own: bool, mods: u8| -> Vec<Action> { Action::ALL.iter().copied().filter(|&a| of_drone(a) == own && c.keys(a).iter().any(|k| k.key == key && k.mods() == mods)).collect() };
    if drone { let v = hits(true, mods & !2); if !v.is_empty() { return v } }
    hits(false, mods)
}

/// Tells the interface when the letters steer the free camera.
pub(crate) fn away(cameras: Res<Cameras>, computer: Option<ResMut<common::Computer>>) { let on = cameras.view == ViewKind::Drone; if let Some(mut c) = computer && c.away != on { c.away = on } }
/// Which of the radio's choices a key of the number row stands for, from 0.
fn choice(key: KeyCode) -> Option<usize> { use KeyCode::*; [Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9].iter().position(|k| *k == key) }
/// Finds out which actions are held. Text boxes and menus over a paused flight keep their keys to themselves. While the radio's page is open the number row picks from it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sense(mut input: ResMut<Input>, controls: Res<Controls>, keys: Res<ButtonInput<KeyCode>>, devices: Res<Devices>, pressed: Res<Pressed>, cameras: Res<Cameras>, stage: Res<State<Stage>>, paused: Res<Paused>, mouse: Res<Mouse>,
    focus: Option<Res<InputFocus>>, texts: Query<(), With<EditableText>>, time: Res<Time<Real>>, radio: Option<Res<Radio>>, mut asks: MessageWriter<Ask>) {
    let typing = focus.and_then(|f| f.get()).is_some_and(|e| texts.contains(e));
    let live = *stage.get() == Stage::Flying && controls.learn.is_none() && !typing && !(paused.0 && mouse.on_ui);
    let drone = cameras.view == ViewKind::Drone;
    let mut now = BTreeSet::new();
    let (mut hat, mut look) = (Vec2::ZERO, Vec2::ZERO);
    if !live { input.keys.clear() } else {
        input.keys.retain(|(k, _)| keys.pressed(*k));
        for &k in keys.get_just_pressed() {
            if let (Some(r), Some(i), 0) = (radio.as_ref().filter(|r| r.open), choice(k), mods(&keys, k)) { if let Some(c) = r.choices().get(i) { asks.write(Ask(c.id)); } continue }
            for a in meant(&controls, k, mods(&keys, k), drone) { input.keys.push((k, a)) } }
        now.extend(input.keys.iter().map(|k| k.1));
        for (id, d) in &devices.0 {
            let Some(p) = controls.devices.get(&d.profile) else { continue };
            for (&a, control) in &p.buttons {
                let down = d.buttons.get(control).copied().unwrap_or(false) || pressed.0.iter().any(|(i, c)| i == id && c == control);
                if down && (drone || !of_drone(a)) { now.insert(a); }
            }
            let free = |name: &str| d.buttons.get(name).copied().unwrap_or(false) && !p.buttons.values().any(|b| b == name);
            hat += Vec2::new(free("hat0_right") as i8 as f32 - free("hat0_left") as i8 as f32, free("hat0_up") as i8 as f32 - free("hat0_down") as i8 as f32);
            for b in &p.axes {
                let Some(&raw) = d.axes.get(&b.control) else { continue };
                match b.target { Target::LookX => look.x += reading(b, raw) as f32, Target::LookY => look.y += reading(b, raw) as f32, _ => {} }
            }
        }
    }
    input.turn(now, time.delta_secs_f64());
    (input.hat, input.look) = (hat.clamp(Vec2::NEG_ONE, Vec2::ONE), look.clamp(Vec2::NEG_ONE, Vec2::ONE));
}

/// What an axis asks for: -1 to 1, or 0 to 1 for levers and brakes.
fn reading(b: &AxisBinding, raw: f64) -> f64 {
    // A gamepad's triggers rest at 0; everything else runs from -1 to 1.
    let trigger = b.control.ends_with("Trigger2");
    if b.target.from_zero() {
        let v = if trigger { raw } else { (raw + 1.0) / 2.0 };
        curve(if b.invert { 1.0 - v } else { v }, b.deadzone, b.curve)
    } else { let v = curve(raw, b.deadzone, b.curve); if b.invert { -v } else { v } }
}

/// An axis as last seen. Windows reports nonsense ends until a device is first touched, and a lever nobody has moved should not set anything.
#[derive(Clone, Copy, Debug)]
struct Seen { first: f64, touched: bool, last: f64 }

/// The stick, pedals and levers between frames.
#[derive(Resource, Default)]
pub(crate) struct Hands {
    roll: KeyAxis, pitch: KeyAxis, yaw: KeyAxis,
    brakes: DVec2, mouse: MouseStick, side: Sidestick, help: AutoRudder,
    axes: BTreeMap<(usize, String), Seen>,
    levers: BTreeMap<u8, f64>,
}
impl Hands {
    /// Adds up what the devices say, and notes which levers moved.
    fn devices(&mut self, devices: &Devices, controls: &Controls, invert_pad: bool) -> [f64; 5] {
        self.axes.retain(|(id, _), _| devices.0.contains_key(id));
        let mut sum = [0.0f64; 5];
        for (&id, d) in &devices.0 {
            let Some(p) = controls.devices.get(&d.profile) else { continue };
            for b in &p.axes {
                let Some(&raw) = d.axes.get(&b.control) else { continue };
                let s = self.axes.entry((id, b.control.clone())).or_insert(Seen { first: raw, touched: d.kind == DeviceKind::Gamepad || raw.abs() < 0.98, last: f64::NAN });
                s.touched |= (raw - s.first).abs() > 0.03;
                if !s.touched { continue }
                let v = reading(b, raw);
                if b.target.lever() {
                    // Worn levers tremble; only a real movement takes over from the keys.
                    if s.last.is_nan() { s.last = v; if (raw - s.first).abs() < 0.03 { continue } }
                    let end = (v == 0.0 || v == 1.0) && s.last != v;
                    if (v - s.last).abs() > 0.01 || end || (raw - s.first).abs() > 0.03 && !self.levers.contains_key(&(b.target as u8)) { s.last = v; self.levers.insert(b.target as u8, v); }
                    continue;
                }
                let i = match b.target { Target::Roll => 0, Target::Pitch => 1, Target::Yaw => 2, Target::BrakeLeft => 3, Target::BrakeRight => 4, _ => continue };
                sum[i] += if i == 1 && invert_pad && d.kind == DeviceKind::Gamepad { -v } else { v };
            }
        }
        sum
    }
}

/// A new flight begins with the stick in the middle.
pub(crate) fn sit_down(mut hands: ResMut<Hands>, mut pilot: ResMut<Pilot>, mut mouse: ResMut<Mouse>) {
    (mouse.free, mouse.asked, mouse.at) = (false, false, Vec2::ZERO);
    *hands = Hands { axes: std::mem::take(&mut hands.axes), levers: std::mem::take(&mut hands.levers), ..default() };
    pilot.0 = default();
}

/// Moves the controls. Runs only while flying.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fly(mut hands: ResMut<Hands>, mut pilot: ResMut<Pilot>, input: Res<Input>, controls: Res<Controls>, devices: Res<Devices>, settings: Res<Settings>, flight: Res<Flight>, paused: Res<Paused>, mut mouse: ResMut<Mouse>, cameras: Res<Cameras>, setup: Res<Setup>,
    time: Res<Time<Real>>, motion: Res<AccumulatedMouseMotion>) {
    let h = &mut *hands;
    pilot.inside = cameras.view.inside();
    if paused.0 || controls.learn.is_some() { return }
    let dt = time.delta_secs_f64().min(0.1);
    let quick = 0.8 + 1.2 * settings.sensitivity as f64;
    // An airliner's computers know how much is enough at any speed, and keep the ball centred by themselves.
    let jet = switches::airliner(sim::aircraft(&setup.aircraft).set); let limit = if jet { 1.0 } else { reach(flight.ias_kt) }; let force = if jet { 1.0 } else { pull(flight.ias_kt) };
    use Action::*;
    let centre = input.pressed_now(CentreControls);
    if centre { (h.roll, h.pitch, h.yaw, h.mouse, h.side) = default() }
    let roll = h.roll.step(input.way(RollRight, RollLeft), dt, quick, limit);
    // The computers go on rolling until the stick is back in the middle, so an airliner's springs back smartly.
    if jet && input.way(RollRight, RollLeft) == 0.0 { h.roll.value = approach(h.roll.value, 0.0, 5.0 * dt) }
    let roll = if jet { h.roll.value } else { roll };
    let pitch = h.pitch.step(input.way(PitchUp, PitchDown), dt, quick * 0.8 * (0.4 + 0.6 * force), force);
    // On the ground the pedals also steer, which needs all of their travel. With help, the turning keys steer there too, less the faster it rolls.
    let (pedal, turn) = (input.way(RudderRight, RudderLeft), input.way(RollRight, RollLeft));
    let (way, most) = if !flight.on_ground { (pedal, limit) } else if pedal == 0.0 && settings.auto_rudder { (turn, if jet { taxi(flight.gs_kt) } else { (34.0 / flight.gs_kt.max(1.0)).clamp(0.35, 1.0) }) } else { (pedal, 1.0) };
    // Pulling the mouse back lifts the nose, or drops it when that is switched the other way. Turning the head leaves the wheel where it is.
    let mut moved = if mouse.flies { motion.delta.as_dvec2() } else { DVec2::ZERO }; if jet && !flight.on_ground { moved.y *= 1.8 }
    // Its stick springs back: in the air fore and aft, because the nose stays where it was put; in a take-off run sideways, so that no bank is left over for the moment it lifts off.
    let spring = if !jet { DVec2::ZERO } else if flight.on_ground { DVec2::new(if flight.gs_kt > 50.0 { 0.8 } else { 0.0 }, 0.0) } else { DVec2::new(0.0, if flight.agl_ft > 50.0 { 1.2 } else { 0.0 }) };
    let hand = h.mouse.step(moved, mouse.flies || mouse.looking, dt, settings.sensitivity as f64, spring); let hand = if jet { DVec2::new(hand.x, curve(h.mouse.at.y, 0.03, 0.15)) } else { hand };
    if settings.mouse != MouseFlies::Both { h.mouse.at.x = 0.0 } let at = h.mouse.at.as_vec2(); if mouse.at != at { mouse.at = at }
    let hand = DVec2::new(if settings.mouse == MouseFlies::Both { hand.x } else { 0.0 }, if settings.invert_mouse { hand.y } else { -hand.y });
    let steer = if flight.on_ground && pedal == 0.0 && settings.auto_rudder { hand.x * most } else { 0.0 }; let hand = hand * DVec2::new(limit, force);
    let yaw = h.yaw.step(way, dt, quick, most) + steer;

    let d = h.devices(&devices, &controls, settings.invert_pitch);
    let squeeze = |now: f64, want: bool| approach(now, want as u8 as f64, dt * if want { 2.2 } else { 6.0 });
    h.brakes = DVec2::new(squeeze(h.brakes.x, input.held(Brakes) || input.held(BrakeLeft)), squeeze(h.brakes.y, input.held(Brakes) || input.held(BrakeRight)));
    let feet = yaw + d[2];
    let help = if settings.auto_rudder && (!jet || flight.on_ground) { h.help.step(&flight, feet.abs() > 0.03, dt) } else { h.help = default(); 0.0 };
    let lever = |t: Target| h.levers.get(&(t as u8)).copied();
    pilot.0 = sim::Pilot {
        roll: if jet { h.side.roll(hand.x, moved.x != 0.0 && settings.mouse == MouseFlies::Both, roll + d[0], &flight, dt) } else { (roll + d[0] + hand.x).clamp(-1.0, 1.0) }, pitch: (pitch + d[1] + hand.y).clamp(-1.0, 1.0), yaw: (feet + help).clamp(-1.0, 1.0),
        brake_left: (h.brakes.x + d[3]).min(1.0), brake_right: (h.brakes.y + d[4]).min(1.0),
        throttle: lever(Target::Throttle), mixture: lever(Target::Mixture), propeller: lever(Target::Propeller), flaps: lever(Target::Flaps), inside: pilot.inside,
    };
}

/// How far a lever or wheel goes in this frame while its key is held: one notch at once, then faster and faster.
fn notch(held: Option<f64>, dt: f64, tap: f64, slow: f64, fast: f64) -> f64 {
    match held { None => 0.0, Some(0.0) => tap, Some(t) if t < 0.25 => 0.0, Some(t) => (slow + (fast - slow) * ((t - 0.25) / 1.0).min(1.0)) * dt }
}

/// Turns the other actions into requests. Runs only while flying.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ask(input: Res<Input>, mut hands: ResMut<Hands>, mut paused: ResMut<Paused>, mut settings: ResMut<Settings>, mut mouse: ResMut<Mouse>, setup: Res<Setup>, aircraft: Option<NonSend<Aircraft>>, time: Res<Time<Real>>, mut out: MessageWriter<Do>) {
    use Action::*;
    let dt = time.delta_secs_f64().min(0.1);
    let mut send = |c| { out.write(Do(c)); };
    for (up, down, make) in [(ThrottleUp, ThrottleDown, Command::Throttle as fn(f64) -> Command), (MixtureUp, MixtureDown, Command::Mixture), (PropellerUp, PropellerDown, Command::Propeller)] {
        let by = notch(input.seconds(up), dt, 0.02, 0.15, 0.6) - notch(input.seconds(down), dt, 0.02, 0.15, 0.6);
        if by != 0.0 { send(make(by)) }
    }
    for (up, down, make) in [(TrimUp, TrimDown, Command::TrimPitch as fn(f64) -> Command), (RudderTrimRight, RudderTrimLeft, Command::TrimYaw)] {
        let by = notch(input.seconds(up), dt, 0.003, 0.02, 0.1) - notch(input.seconds(down), dt, 0.003, 0.02, 0.1);
        if by != 0.0 { send(make(by)) }
    }
    // The autopilot's buttons step while they are held.
    for (a, step) in [(ApClimb, 100.0), (ApDescend, -100.0)] {
        if let Some(t) = input.seconds(a) && (t == 0.0 || (t / 0.4).floor() > ((t - dt).max(0.0) / 0.4).floor()) { send(Command::Autopilot(Hold::VerticalSpeed(step))) }
    }
    let simple = [
        (ThrottleCut, Command::ThrottleTo(0.0)), (ThrottleFull, Command::ThrottleTo(1.0)), (NotchUp, Command::ThrottleNotch(1)), (NotchDown, Command::ThrottleNotch(-1)), (PropellerMin, Command::PropellerTo(0.0)), (PropellerMax, Command::PropellerTo(1.0)), (MixtureCut, Command::MixtureTo(0.0)), (MixtureRich, Command::MixtureTo(1.0)),
        (TrimCentre, Command::TrimCentre), (Starter, Command::Starter(true)), (CarbHeat, Command::CarbHeat), (FuelPump, Command::FuelPump), (Primer, Command::Primer),
        (Battery, Command::Battery), (Alternator, Command::Alternator), (Avionics, Command::Avionics), (PitotHeat, Command::PitotHeat), (ReadyToFly, Command::ReadyToFly), (ShutDown, Command::ShutDown),
        (FlapsUp, Command::Flaps(-1)), (FlapsDown, Command::Flaps(1)), (FlapsRetract, Command::Flaps(-9)), (FlapsFull, Command::Flaps(9)), (Gear, Command::Gear), (ParkingBrake, Command::ParkingBrake), (SpeedBrake, Command::SpeedBrake),
        (Beacon, Command::Light(Light::Beacon)), (NavLights, Command::Light(Light::Navigation)), (Strobes, Command::Light(Light::Strobe)), (LandingLight, Command::Light(Light::Landing)), (TaxiLight, Command::Light(Light::Taxi)), (PanelLights, Command::Light(Light::Panel)), (DomeLight, Command::Light(Light::Dome)),
        (Autopilot, Command::Autopilot(Hold::Toggle)), (AutopilotOff, Command::Autopilot(Hold::Disconnect)), (ApHeading, Command::Autopilot(Hold::Heading)), (ApNav, Command::Autopilot(Hold::Navigation)),
        (ApApproach, Command::Autopilot(Hold::Approach)), (ApAltitude, Command::Autopilot(Hold::Altitude)), (Reset, Command::Reset),
    ];
    for (a, c) in simple { if input.pressed_now(a) { send(c) } }
    if input.let_go(Starter) { send(Command::Starter(false)) }
    if let Some(a) = &aircraft {
        let by = input.pressed_now(MagnetoUp) as i32 - input.pressed_now(MagnetoDown) as i32;
        let key = switches::paths(sim::aircraft(&setup.aircraft).set, &switches::Act::Magnetos).first().and_then(|p| a.props.find(&p.replace("[*]", "[0]")));
        if by != 0 && let Some(key) = key { send(Command::Magnetos((key.get() as i32 + by).clamp(0, 3))) }
    }
    if input.pressed_now(Reset) { paused.0 = false; (hands.roll, hands.pitch, hands.yaw, hands.help, hands.mouse, hands.side) = default() }
    if input.pressed_now(Pause) { paused.0 = !paused.0 }
    if input.pressed_now(MouseYoke) {
        // On and off by what the player sees: parked, the mouse points until it is asked to steer.
        let on = !(mouse.flies || mouse.looking && !mouse.free && mouse.asked); if settings.mouse == MouseFlies::Off { settings.mouse = MouseFlies::Both }
        (mouse.free, mouse.asked) = (!on, on); hands.mouse = default();
    }
}

/// Where the axes stood when learning began.
#[derive(Default)]
pub(crate) struct Lesson { about: Option<Learn>, axes: BTreeMap<(usize, String), f64> }
/// Binds the next thing touched to what [`Controls::learn`] names.
pub(crate) fn learn(mut controls: ResMut<Controls>, mut keys: ResMut<ButtonInput<KeyCode>>, devices: Res<Devices>, mut pressed: ResMut<Pressed>, mut notices: MessageWriter<Notice>, mut lesson: Local<Lesson>) {
    let Some(what) = controls.learn else { if lesson.about.is_some() { *lesson = default() } return };
    let all = || devices.0.iter().flat_map(|(&id, d)| d.axes.iter().map(move |(k, &v)| ((id, k.clone()), v)));
    if lesson.about != Some(what) { *lesson = Lesson { about: Some(what), axes: all().collect() }; return }
    if keys.just_pressed(KeyCode::Escape) { controls.learn = None; return }
    match what {
        Learn::Action(a) => {
            let shift = |k: &KeyCode| matches!(k, KeyCode::ShiftLeft | KeyCode::ShiftRight);
            // Shift may be the start of a longer chord, so it counts only once it is let go alone.
            let key = keys.get_just_pressed().find(|k| Chord::bindable(**k) && !shift(k)).or_else(|| keys.get_just_released().find(|k| shift(k)));
            if let Some(k) = key.copied() { 
                let c = Chord::new(mods(&keys, k), k);
                if let Some(o) = Action::ALL.iter().find(|&&o| o != a && of_drone(o) == of_drone(a) && controls.keys(o).contains(&c)) { notices.write(Notice(format!("{} was \u{201c}{}\u{201d} before", c.label(), o.name()))); }
                controls.set_keys(a, vec![c]); controls.learn = None;
                // Naming a key is not using it: nothing later in this frame may act on it.
                keys.clear_just_pressed(k); keys.clear_just_released(k);
            }
            else if let Some((id, b)) = pressed.0.first() && let Some(d) = devices.0.get(id) { controls.set_button(&d.profile, a, Some(b.clone())); controls.learn = None; pressed.0.clear() }
        }
        Learn::Axis(target) => {
            for ((id, control), v) in all() {
                // An axis first heard of now is measured from here on.
                let from = *lesson.axes.entry((id, control.clone())).or_insert(v);
                if (v - from).abs() < 0.5 { continue }
                // The direction it was moved in becomes the one that means more.
                let (dead, soft) = if target.lever() { (0.0, 0.0) } else { (0.05, 0.15) };
                let profile = devices.0.get(&id).map(|d: &Device| d.profile.clone()).unwrap_or_default();
                controls.set_axis(&profile, AxisBinding { control, target, invert: v < from, deadzone: dead, curve: soft }); controls.learn = None;
                return;
            }
        }
    }
}
/// Gives devices that were just plugged in their usual bindings.
pub(crate) fn adopt(mut controls: ResMut<Controls>, devices: Res<Devices>, mut notices: MessageWriter<Notice>, mut known: Local<BTreeSet<usize>>) {
    known.retain(|id| devices.0.contains_key(id));
    for (&id, d) in &devices.0 {
        if !known.insert(id) { continue }
        if !controls.devices.contains_key(&d.profile) { controls.adopt(d) }
        notices.write(Notice(format!("{} connected", d.name)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::default_profile;

    /// The systems of this file without an engine around them. Each step is 1/50 s.
    fn seat() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin).init_state::<Stage>().init_resource::<ButtonInput<KeyCode>>().init_resource::<Time<Real>>().init_resource::<Input>().init_resource::<Hands>().init_resource::<Controls>().init_resource::<Devices>().init_resource::<Pressed>()
            .init_resource::<Cameras>().init_resource::<Pilot>().init_resource::<Flight>().init_resource::<Paused>().init_resource::<Mouse>().init_resource::<AccumulatedMouseMotion>().init_resource::<Setup>().insert_resource(Settings { auto_rudder: false, ..default() })
            .add_message::<Do>().add_message::<Ask>().add_message::<Notice>().init_resource::<Asked>().add_systems(Update, (learn, adopt, sense, fly, ask, collect).chain());
        app.world_mut().resource_mut::<NextState<Stage>>().set(Stage::Flying);
        step(&mut app, 1); app
    }
    #[derive(Resource, Default)] struct Asked(Vec<Command>);
    fn collect(mut m: MessageReader<Do>, mut a: ResMut<Asked>) { a.0.extend(m.read().map(|d| d.0)) }
    fn step(app: &mut App, n: usize) { for _ in 0..n { app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_millis(20)); app.update(); app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear(); app.world_mut().resource_mut::<Pressed>().0.clear(); } }
    fn press(app: &mut App, k: KeyCode) { app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(k) }
    fn release(app: &mut App, k: KeyCode) { app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(k) }
    fn asked(app: &mut App) -> Vec<Command> { std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0) }
    fn pilot(app: &App) -> sim::Pilot { app.world().resource::<Pilot>().0 }
    fn device(kind: DeviceKind) -> Device { Device { name: "Test".into(), kind, profile: "test".into(), axes: default(), buttons: default() } }
    fn set_axis(app: &mut App, name: &str, v: f64) { app.world_mut().resource_mut::<Devices>().0.get_mut(&0).unwrap().axes.insert(name.into(), v); }

    #[test] fn keys_move_the_stick_gradually() {
        let mut app = seat(); press(&mut app, KeyCode::ArrowDown); step(&mut app, 1);
        let first = pilot(&app).pitch; assert!(first > 0.0 && first < 0.03, "{first}");
        step(&mut app, 100); assert_eq!(pilot(&app).pitch, 1.0);
        release(&mut app, KeyCode::ArrowDown); step(&mut app, 200); assert_eq!(pilot(&app).pitch, 0.0);
    }
    #[test] fn left_hand_flies_and_works_the_throttle() {
        let mut app = seat();
        for (k, a) in [(KeyCode::KeyW, Action::ThrottleUp), (KeyCode::KeyS, Action::ThrottleDown), (KeyCode::KeyQ, Action::RollLeft), (KeyCode::KeyE, Action::RollRight), (KeyCode::KeyZ, Action::RudderLeft), (KeyCode::KeyX, Action::RudderRight), (KeyCode::KeyA, Action::MouseYoke), (KeyCode::KeyR, Action::FlapsUp), (KeyCode::KeyF, Action::FlapsDown), (KeyCode::Tab, Action::MouseYoke), (KeyCode::KeyT, Action::ThrottleFull), (KeyCode::KeyB, Action::Brakes), (KeyCode::KeyP, Action::ParkingBrake), (KeyCode::Digit0, Action::ThrottleCut),
            (KeyCode::Digit1, Action::ViewCockpit), (KeyCode::Digit2, Action::ViewChase), (KeyCode::Digit3, Action::ViewEngineLeft), (KeyCode::Digit4, Action::ViewEngineRight), (KeyCode::Digit5, Action::ViewWingLeft), (KeyCode::Digit6, Action::ViewWingRight), (KeyCode::Digit7, Action::ViewGear), (KeyCode::Digit8, Action::ViewOrbit), (KeyCode::Digit9, Action::ViewFlyBy)] {
            press(&mut app, k); step(&mut app, 1); let i = app.world().resource::<Input>(); assert!(i.held(a) && i.held.len() == 1, "{k:?} gives {:?}", i.held); release(&mut app, k); step(&mut app, 1);
        }
        // D opens the flight computer and does nothing to the aircraft.
        asked(&mut app); press(&mut app, KeyCode::KeyD); step(&mut app, 30); let i = app.world().resource::<Input>(); assert!(i.held(Action::Computer) && i.held.len() == 1 && asked(&mut app).is_empty()); release(&mut app, KeyCode::KeyD); step(&mut app, 1);
        asked(&mut app); press(&mut app, KeyCode::KeyQ); press(&mut app, KeyCode::KeyW); step(&mut app, 30);
        assert!(pilot(&app).roll < 0.0); assert!(asked(&mut app).iter().all(|c| matches!(c, Command::Throttle(v) if *v > 0.0)), "turning does not touch anything else");
    }
    #[test] fn with_the_radio_open_numbers_choose_and_leave_the_view_alone() {
        use common::radio::Choice; #[derive(Resource, Default)] struct Heard(Vec<&'static str>);
        let mut app = seat(); app.init_resource::<Heard>().add_systems(Last, |mut m: MessageReader<Ask>, mut h: ResMut<Heard>| for a in m.read() { h.0.push(a.0) }); app.insert_resource(Radio { open: true, tower: ["push", "taxi"].map(|id| Choice { id, words: id.into() }).into(), ..default() });
        for k in [KeyCode::Digit2, KeyCode::Digit7] { press(&mut app, k); step(&mut app, 1); assert!(app.world().resource::<Input>().held.is_empty()); release(&mut app, k); step(&mut app, 1); } assert_eq!(app.world().resource::<Heard>().0, ["taxi"]);
        press(&mut app, KeyCode::ShiftLeft); press(&mut app, KeyCode::Digit8); step(&mut app, 1); assert!(app.world().resource::<Input>().held(Action::ViewTower), "with Shift it is still a view"); release(&mut app, KeyCode::ShiftLeft); release(&mut app, KeyCode::Digit8); step(&mut app, 1);
        app.world_mut().resource_mut::<Radio>().open = false; press(&mut app, KeyCode::Digit2); step(&mut app, 1); assert!(app.world().resource::<Input>().held(Action::ViewChase)); assert_eq!(app.world().resource::<Heard>().0.len(), 1);
    }
    #[test] fn a_chord_stays_what_it_was() {
        let mut app = seat(); press(&mut app, KeyCode::ControlLeft); press(&mut app, KeyCode::F2); step(&mut app, 1);
        assert_eq!(asked(&mut app), [Command::Propeller(-0.02)]);
        release(&mut app, KeyCode::ControlLeft); step(&mut app, 30);
        let more = asked(&mut app); assert!(!more.is_empty() && more.iter().all(|c| matches!(c, Command::Propeller(v) if *v < 0.0)), "{more:?}");
    }
    #[test] fn every_command_has_a_key() {
        let mut app = seat(); let mut all = vec![];
        for &a in Action::ALL.iter().filter(|a| !of_drone(**a)) {
            let c = app.world().resource::<Controls>().keys(a)[0];
            let with = [(c.ctrl, KeyCode::ControlLeft), (c.shift, KeyCode::ShiftLeft), (c.alt, KeyCode::AltLeft)];
            for (on, k) in with { if on { press(&mut app, k) } } press(&mut app, c.key); step(&mut app, 1);
            assert!(app.world().resource::<Input>().pressed_now(a), "{a:?} did not start");
            release(&mut app, c.key); for (on, k) in with { if on { release(&mut app, k) } } step(&mut app, 1); all.extend(asked(&mut app));
        }
        let kinds: BTreeSet<String> = all.iter().map(|c| format!("{c:?}").split(['(', '-', '.']).next().unwrap().to_string()).collect();
        for k in ["Throttle", "ThrottleTo", "Mixture", "MixtureTo", "Propeller", "PropellerTo", "Flaps", "Gear", "ParkingBrake", "SpeedBrake", "TrimPitch", "TrimYaw", "TrimCentre", "Starter", "Battery", "Alternator", "Avionics", "FuelPump", "CarbHeat", "PitotHeat", "Primer", "Light", "Autopilot", "ReadyToFly", "ShutDown", "Reset"] { assert!(kinds.contains(k), "{k} has no key") }
        assert!(all.contains(&Command::Starter(false)), "the starter is let go");
        for l in [Light::Beacon, Light::Strobe, Light::Navigation, Light::Landing, Light::Taxi, Light::Panel, Light::Dome] { assert!(all.contains(&Command::Light(l))) }
    }
    #[test] fn free_camera_keys_do_not_touch_the_starter() {
        let mut app = seat(); app.world_mut().resource_mut::<Cameras>().view = ViewKind::Drone;
        press(&mut app, KeyCode::ShiftLeft); press(&mut app, KeyCode::KeyS); step(&mut app, 1);
        let i = app.world().resource::<Input>(); assert!(i.held(Action::DroneBack) && i.held(Action::DroneFast) && !i.held(Action::Starter));
        assert!(asked(&mut app).is_empty());
    }
    #[test] fn a_lever_takes_over_only_when_moved() {
        let mut app = seat(); app.world_mut().resource_mut::<Devices>().0.insert(0, device(DeviceKind::Throttle));
        set_axis(&mut app, "a00", -1.0); step(&mut app, 3); assert_eq!(pilot(&app).throttle, None, "untouched");
        set_axis(&mut app, "a00", -0.5); step(&mut app, 1); assert_eq!(pilot(&app).throttle, Some(0.75));
        set_axis(&mut app, "a00", -0.49); step(&mut app, 1); assert_eq!(pilot(&app).throttle, Some(0.75), "trembling");
        set_axis(&mut app, "a00", -1.0); step(&mut app, 1); assert_eq!(pilot(&app).throttle, Some(1.0));
    }
    #[test] fn gamepad_stick_and_triggers() {
        let mut app = seat(); app.world_mut().resource_mut::<Devices>().0.insert(0, device(DeviceKind::Gamepad));
        set_axis(&mut app, "LeftStickY", -1.0); set_axis(&mut app, "RightTrigger2", 1.0); set_axis(&mut app, "LeftStickX", 0.05); step(&mut app, 2);
        let p = pilot(&app); assert_eq!((p.pitch, p.yaw, p.roll), (1.0, 1.0, 0.0), "stick back is nose up");
        app.world_mut().resource_mut::<Settings>().invert_pitch = true; step(&mut app, 1); assert_eq!(pilot(&app).pitch, -1.0);
    }
    #[test] fn pedals_brake_from_the_far_end() {
        let p = default_profile(&device(DeviceKind::Pedals)); let b = p.axes.iter().find(|b| b.target == Target::BrakeLeft).unwrap();
        assert_eq!((reading(b, -1.0), reading(b, 1.0)), (0.0, 1.0));
    }
    #[test] fn pause_holds_the_stick_and_menus_keep_their_keys() {
        let mut app = seat(); press(&mut app, KeyCode::F9); step(&mut app, 1); release(&mut app, KeyCode::F9); step(&mut app, 1);
        assert!(app.world().resource::<Paused>().0);
        press(&mut app, KeyCode::ArrowLeft); step(&mut app, 20); assert_eq!(pilot(&app).roll, 0.0);
        app.world_mut().resource_mut::<Mouse>().on_ui = true; press(&mut app, KeyCode::KeyG); step(&mut app, 1); assert!(asked(&mut app).is_empty());
    }
    #[test] fn learning_a_key_a_button_and_a_lever() {
        let mut app = seat(); let teach = |app: &mut App, l| { app.world_mut().resource_mut::<Controls>().learn = Some(l); step(app, 1) };
        teach(&mut app, Learn::Action(Action::Gear)); press(&mut app, KeyCode::ShiftLeft); step(&mut app, 1); press(&mut app, KeyCode::KeyJ); step(&mut app, 1);
        let c = app.world().resource::<Controls>(); assert_eq!((c.learn, c.keys(Action::Gear)[0].to_string()), (None, "Shift+KeyJ".into())); assert!(asked(&mut app).is_empty());
        app.world_mut().resource_mut::<Devices>().0.insert(0, device(DeviceKind::Stick)); set_axis(&mut app, "a05", 0.9);
        teach(&mut app, Learn::Action(Action::Gear)); app.world_mut().resource_mut::<Pressed>().0.push((0, "b9".into())); step(&mut app, 1);
        assert_eq!(app.world().resource::<Controls>().devices["test"].buttons[&Action::Gear], "b9");
        teach(&mut app, Learn::Axis(Target::Mixture)); set_axis(&mut app, "a05", -0.2); step(&mut app, 1);
        let b = app.world().resource::<Controls>().devices["test"].axes.iter().find(|b| b.target == Target::Mixture).unwrap().clone(); assert!(b.control == "a05" && b.invert, "{b:?}");
    }
    fn drag(app: &mut App, x: f32, y: f32) { app.world_mut().resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(x, y); step(app, 1); app.world_mut().resource_mut::<AccumulatedMouseMotion>().delta = Vec2::ZERO; }
    #[test] fn the_mouse_lifts_the_nose() {
        let mut app = seat(); assert!(app.world().resource::<Settings>().invert_mouse, "pulling back lifts the nose unless the player wants it the other way"); { let mut s = app.world_mut().resource_mut::<Settings>(); s.invert_mouse = false; s.mouse = MouseFlies::Pitch }
        drag(&mut app, 0.0, -300.0); assert_eq!(pilot(&app).pitch, 0.0, "a free mouse flies nothing");
        app.world_mut().resource_mut::<Mouse>().flies = true;
        drag(&mut app, 300.0, -300.0); let p = pilot(&app); assert!(p.pitch > 0.15 && p.pitch < 0.5, "pushed away lifts the nose: {}", p.pitch); assert_eq!(p.roll, 0.0, "turning is for the keys");
        step(&mut app, 300); assert_eq!(pilot(&app).pitch, p.pitch, "it stays where it was put");
        app.world_mut().resource_mut::<Mouse>().flies = false; step(&mut app, 300); assert_eq!(pilot(&app).pitch, 0.0, "let go, it comes back to the middle"); app.world_mut().resource_mut::<Mouse>().flies = true;
        app.world_mut().resource_mut::<Settings>().invert_mouse = true; drag(&mut app, 0.0, -300.0); assert!(pilot(&app).pitch < -0.15);
        app.world_mut().resource_mut::<Settings>().mouse = MouseFlies::Both; drag(&mut app, 900.0, 0.0); assert!(pilot(&app).roll > 0.3); assert_eq!(app.world().resource::<Mouse>().at.x, 1.0);
    }
    /// Flies the real Cessna, once with a push of the mouse and once without: a small push must lift the nose clearly but not throw it about.
    #[test] fn a_small_push_lifts_the_nose_a_little() {
        struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (0.0, [0.0, 0.0, 1.0]) } }
        let fly = |counts: f64| {
            let m = sim::aircraft("c172p"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
            a.place(&sim::Placement { lat: 45.5, lon: 6.5, alt_m: 1500.0, heading: 0.0, airspeed_kt: 95.0, on_ground: false, engines_running: true, fuel: 0.5 }).unwrap(); a.command(Command::ThrottleTo(0.75));
            let (mut stick, mut log) = (MouseStick::default(), vec![]);
            for i in 0..60 * 14 {
                let t = i as f64 / 60.0; let ias = a.flight().ias_kt; let moved = if (4.0..4.3).contains(&t) { counts / 18.0 } else if (5.0..5.3).contains(&t) { -counts / 18.0 } else { 0.0 };
                let pitch = -stick.step(DVec2::new(0.0, -moved), true, 1.0 / 60.0, 0.5, DVec2::ZERO).y * pull(ias);
                a.update(&sim::Pilot { pitch, ..default() }, &sim::Air::default(), &sim::Clock::default(), 1.0 / 60.0); log.push((a.flight().pitch, a.flight().ias_kt));
            }
            log
        };
        let calm = fly(0.0);
        for (counts, low, high) in [(150.0, 0.5, 6.0), (400.0, 3.0, 20.0)] {
            let log = fly(counts); let up: Vec<f64> = log.iter().zip(&calm).map(|(a, b)| a.0 - b.0).collect(); let top = up.iter().copied().fold(0.0, f64::max); let when = up.iter().position(|&v| v == top).unwrap() as f64 / 60.0 - 4.0;
            println!("{counts} counts: nose up {top:.1} degrees after {when:.1} s, slowest {:.0} kt, calm pitch {:.1} at {:.0} kt", log.iter().map(|l| l.1).fold(999.0, f64::min), calm[239].0, calm[239].1); assert!(top > low && top < high, "{counts}: {top}");
        }
    }
    /// Flies the real A320 with the mouse alone: sideways is how steeply it banks, the middle is level, and the nose stays where a pull has put it.
    #[test] fn the_mouse_banks_the_airliner() {
        struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (0.0, [0.0, 0.0, 1.0]) } }
        let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
        a.place(&sim::Placement { lat: 45.5, lon: 6.5, alt_m: 1500.0, heading: 0.0, airspeed_kt: 250.0, on_ground: false, engines_running: true, fuel: 0.4 }).unwrap(); a.command(Command::ThrottleTo(0.5));
        let mut app = seat(); { let w = app.world_mut(); w.resource_mut::<Setup>().aircraft = "a320".into(); let mut s = w.resource_mut::<Settings>(); s.mouse = MouseFlies::Both; s.auto_rudder = true; w.resource_mut::<Mouse>().flies = true; }
        let mut go = |app: &mut App, x: f32, y: f32, seconds: f64| { let n = (seconds * 50.0) as usize; for i in 0..n { app.world_mut().resource_mut::<Flight>().0 = a.flight().clone(); if i < 10 { drag(app, x / 10.0, y / 10.0) } else { step(app, 1) } a.update(&pilot(app), &sim::Air::default(), &sim::Clock::default(), 0.02); }
            let f = a.flight(); println!("mouse {x} {y}, {seconds} s: bank {:.1}, nose {:.1}, slip {:.2}, {:+.0} fpm, stick {:.2} {:.2}, cross {:.2} {:.2}", f.roll, f.pitch, f.beta, f.vs_fpm, pilot(app).roll, pilot(app).pitch, app.world().resource::<Mouse>().at.x, app.world().resource::<Mouse>().at.y); f.clone() };
        go(&mut app, 0.0, 0.0, 1.0); let f = go(&mut app, 340.0, 0.0, 6.0); let bank = f.roll; assert!(bank > 14.0 && bank < 30.0, "half way is an ordinary turn: {bank}"); let f = go(&mut app, 0.0, 0.0, 5.0); assert!((f.roll - bank).abs() < 2.0, "and stays one: {}", f.roll);
        let f = go(&mut app, 400.0, 0.0, 7.0); assert!(f.roll > 60.0 && f.roll < 70.0, "the edge is the steepest there is: {}", f.roll);
        let f = go(&mut app, -650.0, 0.0, 9.0); assert!(f.roll.abs() < 2.5, "the middle is level: {}", f.roll); let nose = f.pitch;
        let f = go(&mut app, 0.0, 300.0, 7.0); let up = f.pitch; assert!(up > nose + 2.0 && up < nose + 9.0, "a pull lifts the nose a little: {nose} to {up}"); assert_eq!(app.world().resource::<Mouse>().at.y, 0.0, "the stick springs back");
        let f = go(&mut app, 0.0, 0.0, 5.0); assert!((f.pitch - up).abs() < 1.0, "and the nose stays there: {}", f.pitch);
        press(&mut app, KeyCode::KeyQ); go(&mut app, 0.0, 0.0, 2.0); release(&mut app, KeyCode::KeyQ); let f = go(&mut app, 0.0, 0.0, 3.0); let left = f.roll; let f = go(&mut app, 0.0, 0.0, 4.0); assert!(left < -5.0 && (f.roll - left).abs() < 1.5, "a key's bank stays too: {left} {}", f.roll);
    }
    #[test] fn an_airliner_taxis_gently() { let mut last = 2.0; for kt in [2.0, 8.0, 12.0, 16.0, 20.0] { let v = taxi(kt); assert!(v <= last, "{kt}: {v}"); last = v; } assert!(taxi(4.0) > 0.9 && taxi(20.0) < 0.15 && taxi(100.0) == 0.5); }
    #[test] fn the_mouse_can_be_freed_for_the_switches() {
        let mut app = seat(); let free = |a: &App| a.world().resource::<Mouse>().free; assert!(!free(&app));
        for want in [false, true] { app.world_mut().resource_mut::<Mouse>().flies = want; press(&mut app, KeyCode::KeyA); step(&mut app, 1); release(&mut app, KeyCode::KeyA); step(&mut app, 1); assert_eq!(free(&app), want); }
        app.world_mut().resource_mut::<Mouse>().flies = false; app.world_mut().resource_mut::<Settings>().mouse = MouseFlies::Off; press(&mut app, KeyCode::KeyY); step(&mut app, 1); assert_eq!((free(&app), app.world().resource::<Settings>().mouse), (false, MouseFlies::Both));
    }
    #[test] fn turning_keys_steer_on_the_ground() {
        let mut app = seat(); { let w = app.world_mut(); w.resource_mut::<Settings>().auto_rudder = true; let mut f = w.resource_mut::<Flight>(); f.on_ground = true; f.gs_kt = 5.0; }
        press(&mut app, KeyCode::KeyE); step(&mut app, 100); assert_eq!(pilot(&app).yaw, 1.0, "full lock at walking pace");
        app.world_mut().resource_mut::<Flight>().gs_kt = 60.0; step(&mut app, 100); let y = pilot(&app).yaw; assert!(y > 0.35 && y < 0.7, "gentle at speed: {y}");
        app.world_mut().resource_mut::<Settings>().auto_rudder = false; step(&mut app, 200); assert_eq!(pilot(&app).yaw, 0.0, "without help the pedals are the pilot's");
    }
}
