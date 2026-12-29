//! The flight computer of the big jets that came without one: it steadies them the way their real ones do, and holds the autopilot and the autothrust.
//! It knows nothing of properties; `aircraft` hands it what the instruments say and carries out what it asks for.
use geo::distance_bearing;

/// What one type can do.
#[derive(Clone, Copy, Debug)]
pub struct Type { /// Turning force of a full elevator and of full ailerons, as shares of the air's pressure on the wing.
    pub nose: f64, pub bank: f64, /// The steepest angle the wing meets the air at, and the nose angle at which the tail touches the runway, degrees.
    pub most: f64, pub tail: f64, /// Landing speed with full flaps, knots, at this weight in pounds, and the highest speed.
    pub land: (f64, f64), pub fast: f64, /// Throttle for a climb.
    pub climb: f64, /// Height of the flare, feet.
    pub flare: f64 }
pub fn kind(set: &str) -> Option<Type> {
    Some(match set { s if s.starts_with("787-") => Type { nose: 0.42, bank: 0.025, most: 12.0, tail: 9.5, land: (143.0, 425_000.0), fast: 350.0, climb: 0.9, flare: 45.0 },
        "A350XWB-900" => Type { nose: 0.45, bank: 0.042, most: 12.0, tail: 9.5, land: (140.0, 456_000.0), fast: 340.0, climb: 0.9, flare: 45.0 },
        s if s.starts_with("A380") => Type { nose: 0.44, bank: 0.048, most: 13.0, tail: 9.0, land: (138.0, 870_000.0), fast: 340.0, climb: 0.9, flare: 55.0 }, _ => return None })
}
/// What the instruments say. Degrees, knots, feet and seconds; `q`, `p` and their changes in radians.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now { pub dt: f64, pub qbar: f64, pub area: f64, pub chord: f64, pub span: f64, pub iyy: f64, pub ixx: f64, pub q: f64, pub p: f64, pub qdot: f64, pub pdot: f64,
    pub alpha: f64, pub beta: f64, pub pitch: f64, pub roll: f64, pub heading: f64, pub track: f64, pub gs: f64, pub tas: f64, pub ias: f64, pub alt: f64, pub vs: f64, pub agl: f64, pub ground: bool, pub lat: f64, pub lon: f64, pub weight: f64, pub flaps: f64,
    /// The stick and the pedals: nose up, bank right and turn right are above nothing. The levers.
    pub stick: [f64; 3], pub lever: f64,
    /// The landing beams: degrees off to the side and metres, positive when it lies to the right; its course; then the climb that leads back onto the glide path, feet a minute, and whether it is heard.
    pub beam: Option<(f64, f64, f64)>, pub slope: Option<f64> }
#[derive(Clone, Copy, Debug, Default)]
pub struct Out { pub nose: f64, pub bank: f64, pub turn: f64, pub power: Option<f64> }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Side { Heading, Route, Beam }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Up { Level(f64), Rate(f64), Change, Slope, Flare, Rollout }

pub struct Wire { pub of: Type, pub ap: bool, pub athr: bool, pub side: Side, pub up: Up, /// Waiting for the landing beams.
    pub armed: bool, /// The windows on the panel: true heading, height and speed.
    pub heading: f64, pub height: f64, pub speed: f64, pub route: Vec<(String, f64, f64)>, pub leg: usize, /// The plan the route is from: where from, where to and how high.
    pub filed: Option<(String, String, f64)>,
    u: [f64; 2], path: f64, lean: f64, held: [bool; 2], calm: f64, left_ground: bool, rate: f64, before: f64, gain: f64, power: f64 }
fn turn(a: f64) -> f64 { (a + 540.0).rem_euclid(360.0) - 180.0 }
const FPM: f64 = 101.268_6;

impl Wire {
    pub fn new(of: Type) -> Self { Self { of, ap: false, athr: false, side: Side::Heading, up: Up::Rate(0.0), armed: false, heading: 0.0, height: 10_000.0, speed: 250.0, route: vec![], leg: 0, filed: None, u: [0.0; 2], path: 0.0, lean: 0.0, held: [false; 2], calm: 0.0, left_ground: false, rate: 0.0, before: 0.0, gain: 0.0, power: 0.0 } }
    /// Speed of an approach with full flaps at this weight.
    pub fn landing(&self, weight: f64) -> f64 { self.of.land.0 * (weight / self.of.land.1).max(0.3).sqrt() }
    /// The speed it holds: the one in the window, unless flaps or weight forbid it.
    pub fn aim(&self, n: &Now) -> f64 {
        let slow = self.landing(n.weight); let (low, high) = match n.flaps { f if f > 0.95 => (slow, slow + 5.0), f if f > 0.6 => (slow + 8.0, slow + 25.0), f if f > 0.15 => (slow + 20.0, slow + 50.0), f if f > 0.01 => (slow + 35.0, slow + 75.0), _ => (slow + 60.0, self.of.fast - 10.0) };
        self.speed.clamp(low, high)
    }
    /// Takes over as things are. Not on the ground, nor just above it.
    pub fn engage(&mut self, n: &Now) -> bool {
        if n.ground || n.agl < 100.0 { return false } self.ap = true; self.athr = true; self.armed = false; self.side = Side::Heading; self.heading = n.heading; self.speed = n.ias.clamp(self.landing(n.weight), self.of.fast - 10.0); self.lean = n.roll; self.path = n.vs / (n.tas.max(60.0) * FPM);
        self.up = if n.vs.abs() < 400.0 && (self.height - n.alt).abs() > 300.0 { Up::Level((n.alt / 10.0).round() * 10.0) } else { Up::Rate(n.vs.clamp(-2_500.0, 3_000.0)) }; self.power = n.lever; true
    }
    pub fn release(&mut self) { self.ap = false; self.athr = false; self.armed = false; self.held = [false; 2] }
    /// Hands off from here: it stays on this climb and on this side.
    pub fn hold(&mut self, climb: f64, tas: f64) { self.release(); self.path = (climb / (tas.max(60.0) * FPM)).clamp(-0.5, 0.5).asin().to_degrees(); self.held = [true, true]; self.lean = 0.0 }
    /// Climbs or sinks to the height in the window, at the speed in the other.
    pub fn go(&mut self, n: &Now) { if (self.height - n.alt).abs() < 150.0 { self.up = Up::Level(self.height) } else { self.up = Up::Change; self.rate = n.vs } }

    pub fn update(&mut self, n: &Now) -> Out {
        let dt = n.dt.clamp(1e-4, 0.1); self.gain = (n.ias - self.before) / dt; self.before = n.ias; let accel = self.gain.clamp(-8.0, 8.0); let fly = n.tas.max(60.0);
        if self.ap && n.stick[..2].iter().any(|s| s.abs() > 0.4) && self.up != Up::Rollout { self.release() }
        if !n.ground && n.agl > 150.0 { self.left_ground = false } else if n.ground && n.lever > 0.5 { self.left_ground = true }
        let path = (n.vs / (fly * FPM)).clamp(-0.5, 0.5).asin().to_degrees(); let [pull, roll, pedal] = n.stick;
        let mut turn_by = pedal;

        // Which way, as an angle of bank.
        let bank = if self.ap { self.sideways(n) } else { 0.0 };
        let mut p_want = if self.ap { ((bank - self.lean).clamp(-4.0 * dt, 4.0 * dt) + self.lean - n.roll).clamp(-8.0, 8.0) } else if roll.abs() > 0.03 { self.held[1] = false; let w = roll * 15.0; if n.roll * w > 0.0 { w * ((67.0 - n.roll.abs()) / 15.0).clamp(-1.0, 1.0) } else { w } }
            else { if !self.held[1] { self.held[1] = true; self.lean = if n.roll.abs() < 3.0 { 0.0 } else { n.roll.clamp(-33.0, 33.0) } } ((self.lean - n.roll) * 0.8).clamp(-10.0, 10.0) };
        if self.ap { self.lean += (bank - self.lean).clamp(-4.0 * dt, 4.0 * dt) }

        // How far up or down, as the angle of the flight path.
        if self.ap { let vs = self.upwards(n, accel, dt); let want = (vs / (fly * FPM)).clamp(-0.3, 0.3).asin().to_degrees(); let swift = if matches!(self.up, Up::Flare) { 20.0 } else { 1.5 }; self.path += (want - self.path).clamp(-swift * dt, swift * dt); }
        // In a turn the nose has to come up all the time for the path to stay level.
        let around = (32.2 / (fly * 1.688) * n.roll.to_radians().clamp(-1.1, 1.1).tan() * n.roll.to_radians().sin()).to_degrees();
        let mut q_want = if self.ap { let k = if matches!(self.up, Up::Flare) { 1.0 } else { 0.42 }; ((self.path - path) * k).clamp(-2.5, 2.5) + around }
            else if pull.abs() > 0.03 { self.held[0] = false; self.calm = 1.8; pull * 3.5 + around }
            // Let go, the nose stays where it is until the path has caught up with it.
            else if self.calm > 0.0 { self.calm -= dt; around }
            else if self.left_ground { self.held[0] = false; self.calm = 0.0; 0.0 }
            else { if !self.held[0] { self.held[0] = true; self.path = path } ((self.path - path) * 0.45).clamp(-2.0, 2.0) + around };
        // It does not let the wing lose the air, nor the nose go too high or low, nor the speed run away.
        q_want = q_want.min((self.of.most - n.alpha) * 0.8).min((25.0 - n.pitch) * 0.5).max((-15.0 - n.pitch) * 0.5); if n.ias > self.of.fast { q_want = q_want.max((n.ias - self.of.fast) * 0.08) }

        // On the wheels the stick moves the rudders on the tail themselves, until the nose is on its way up.
        if n.ground && !matches!(self.up, Up::Rollout) || n.ground && n.ias < 60.0 {
            let rotating = n.ias > 90.0 && (pull > 0.05 || n.pitch > 1.5); p_want = 0.0; self.lean = 0.0; self.u[1] = roll;
            if !rotating { self.u[0] = pull; return Out { nose: self.u[0], bank: self.u[1], turn: turn_by, power: self.thrust(n, accel, dt) } }
            q_want = if pull > 0.05 { (pull * 3.2).min((self.of.tail - n.pitch) * 0.9) } else if n.lever > 0.5 { 0.0 } else { -1.5 };
        } else if n.ground { self.u[1] = 0.0; p_want = 0.0; q_want = if n.pitch > 0.6 { -1.3 } else { 0.0 }; if let Some((_, aside, course)) = n.beam { turn_by = (turn(course - n.heading) * 0.06 + aside * 0.012).clamp(-0.6, 0.6) } }

        // From the turn it wants to the rudders: more or less of them until the change of the turn is as wished.
        let press = n.qbar.max(15.0) * n.area; let settle = 1.0 - (-dt * 10.0).exp();
        let (rise, tilt) = (((q_want.to_radians() - n.q) * 1.8).clamp(-0.12, 0.12), ((p_want.to_radians() - n.p) * 2.2).clamp(-0.35, 0.35));
        self.u[0] = (self.u[0] + ((rise - n.qdot) * n.iyy / (press * n.chord * self.of.nose)).clamp(-0.6, 0.6) * settle).clamp(-1.0, 1.0);
        if !n.ground { self.u[1] = (self.u[1] + ((tilt - n.pdot) * n.ixx / (press * n.span * self.of.bank)).clamp(-1.0, 1.0) * settle).clamp(-1.0, 1.0); turn_by += (n.beta * 0.05).clamp(-0.5, 0.5) }
        Out { nose: self.u[0], bank: self.u[1], turn: turn_by.clamp(-1.0, 1.0), power: self.thrust(n, accel, dt) }
    }
    fn sideways(&mut self, n: &Now) -> f64 {
        let most = if n.agl < 400.0 { 10.0 } else { 25.0 };
        if self.armed && self.side != Side::Beam && let Some((off, _, course)) = n.beam && off.abs() < 2.2 && turn(course - n.heading).abs() < 100.0 { self.side = Side::Beam }
        if self.side == Side::Route { self.pass(n) }
        match self.side {
            Side::Heading => turn(self.heading - n.heading).clamp(-most, most),
            Side::Route => { let (_, a, b) = &self.route[self.leg]; let (far, to) = distance_bearing((n.lat, n.lon), (*a, *b));
                // Along the line from the point before, not just towards the next one.
                let want = if self.leg > 0 { let p = &self.route[self.leg - 1]; let (long, first) = distance_bearing((p.1, p.2), (*a, *b)); if long < 500.0 { to } else { let line = along(long, far, first, p, (*a, *b)); let aside = far * turn(to - line).to_radians().sin(); line + (aside / 2_500.0).atan().to_degrees().clamp(-45.0, 45.0) } } else { to };
                (turn(want - n.track) * 1.2).clamp(-most, most) }
            Side::Beam => match n.beam { Some((_, aside, course)) => { let ahead = (n.gs * 0.5144 * 14.0).max(700.0); (turn(course + (aside / ahead).atan().to_degrees().clamp(-30.0, 30.0) - n.track) * 1.3).clamp(-most, most) } None => 0.0 },
        }
    }
    /// Goes on to the next point of the route, early enough to round the corner.
    fn pass(&mut self, n: &Now) {
        while self.leg < self.route.len() { let p = &self.route[self.leg]; let (far, to) = distance_bearing((n.lat, n.lon), (p.1, p.2)); let bend = self.route.get(self.leg + 1).map_or(0.0, |q| turn(distance_bearing((p.1, p.2), (q.1, q.2)).1 - to).abs().min(120.0));
            let v = n.tas * 0.5144; let radius = v * v / (9.81 * 0.42); if far < radius * (bend.to_radians() / 2.0).tan() + v * 4.0 || far < 6_000.0 && turn(to - n.track).abs() > 95.0 { self.leg += 1 } else { return } }
        self.leg = self.route.len(); self.side = Side::Heading; self.heading = n.track;
    }
    /// The climb it wants, feet a minute.
    fn upwards(&mut self, n: &Now, accel: f64, dt: f64) -> f64 {
        let glide = -n.gs * FPM * 3f64.to_radians().tan();
        if self.armed && self.side == Side::Beam && !matches!(self.up, Up::Slope | Up::Flare | Up::Rollout) && let Some(back) = n.slope && back > glide * 1.25 && back < -100.0 { self.up = Up::Slope }
        if self.up == Up::Slope && n.agl < self.of.flare { self.up = Up::Flare } if matches!(self.up, Up::Flare | Up::Slope) && n.ground { self.up = Up::Rollout; self.athr = false; self.power = 0.0 }
        if self.up == Up::Rollout && n.gs < 45.0 { self.release() }
        let reached = |up: f64| (self.height - n.alt).abs() < (n.vs.abs() * 0.16).max(60.0) && (self.height - n.alt) * up >= -60.0;
        match self.up { Up::Change if reached((self.height - n.alt).signum()) => self.up = Up::Level(self.height), Up::Rate(v) if v.abs() > 50.0 && reached(v.signum()) => self.up = Up::Level(self.height), _ => {} }
        match self.up {
            Up::Level(h) => ((h - n.alt) * 5.0).clamp(-1_800.0, 1_800.0), Up::Rate(v) => v,
            // Full power or none, and the nose keeps the speed.
            Up::Change => { let up = self.height > n.alt; self.rate += ((n.ias - self.aim(n)) * 26.0 + accel * 150.0).clamp(-350.0, 350.0) * dt; self.rate = if up { self.rate.clamp(300.0, 4_500.0) } else { self.rate.clamp(-3_500.0, -300.0) }; self.rate }
            Up::Slope => if n.agl > 220.0 { n.slope.unwrap_or(glide).clamp(glide - 700.0, 0.0) } else { glide }, Up::Flare => -(n.agl.max(0.0) * 10.0 + 110.0).min(-glide), Up::Rollout => 0.0,
        }
    }
    fn thrust(&mut self, n: &Now, accel: f64, dt: f64) -> Option<f64> {
        if matches!(self.up, Up::Rollout) && self.ap { return Some(0.0) } if !self.athr { self.power = n.lever; return None }
        let want = match self.up { Up::Change if self.ap && self.height > n.alt => self.of.climb, Up::Change if self.ap => 0.0, Up::Flare => if n.agl < self.of.flare * 0.7 { 0.0 } else { self.power },
            _ => { self.power = (self.power + ((self.aim(n) - n.ias) * 0.012 - accel * 0.09).clamp(-0.15, 0.15) * dt).clamp(0.0, self.of.climb + 0.05); return Some(self.power) } };
        self.power += (want - self.power).clamp(-0.25 * dt, 0.12 * dt); if n.alpha > self.of.most - 1.0 && !matches!(self.up, Up::Flare) { self.power = 1.0 } Some(self.power)
    }
    /// Lets the plane be moved in time without a jolt: what it did before no longer counts.
    pub fn fresh(&mut self) { let (route, filed, height) = (std::mem::take(&mut self.route), self.filed.take(), self.height); *self = Self { route, filed, height, ..Self::new(self.of) } }
    /// What it is doing, in the words of the panel.
    pub fn words(&self) -> [&'static str; 3] { [match self.side { Side::Heading => "HDG", Side::Route => "LNAV", Side::Beam => "LOC" }, match self.up { Up::Level(_) => "ALT HLD", Up::Rate(_) => "V/S", Up::Change => if self.power > 0.5 { "SPD CLB" } else { "SPD DES" }, Up::Slope => "G/S", Up::Flare => "FLARE", Up::Rollout => "ROLLOUT" }, match self.up { Up::Change => "PITCH", Up::Flare => "RETARD", _ => "THRUST" }] }
}
/// The course of a leg where the aircraft is, which differs a little from the one at its beginning.
fn along(long: f64, far: f64, first: f64, from: &(String, f64, f64), to: (f64, f64)) -> f64 { let last = distance_bearing(to, (from.1, from.2)).1 + 180.0; first + turn(last - first) * (1.0 - far / long.max(1.0)).clamp(0.0, 1.0) }
