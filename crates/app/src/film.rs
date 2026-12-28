//! Films the simulator: an autopilot flies each scene, cameras follow it, and every sixtieth of a second becomes one picture of a video, however
//! long it takes to draw. The sound is what the player would hear. Everything lands in shots/film; needs ffmpeg.
use bevy::{math::{DQuat, DVec3}, prelude::*, render::view::screenshot::{Screenshot, ScreenshotCaptured}};
use common::*;
use pilot::{Cameras, ViewKind};
use sim::{Command as To, Light};
use std::{collections::BTreeMap, io::Write, process::{Child, Command, Stdio}, sync::mpsc::{Receiver, Sender, channel}, time::{Duration, Instant}};

const SIZE: (u32, u32) = (1920, 1080); const FPS: f64 = 60.0;
type Cam = Box<dyn Fn(&Shoot) -> (DVec3, DVec3, f64) + Send + Sync>;
/// What a camera of ours goes by: the flight, seconds since this angle began, and the height of the ground.
struct Shoot<'a> { f: &'a sim::Flight, t: f64, land: &'a world::World }
impl Shoot<'_> {
    /// A place beside the aircraft that turns with its heading only: metres right, up and ahead.
    fn by(&self, right: f64, up: f64, ahead: f64) -> DVec3 { self.round(self.f.heading, right, up, ahead) }
    fn round(&self, heading: f64, right: f64, up: f64, ahead: f64) -> DVec3 { let p = self.f.pos + geo::level(self.f.lat, self.f.lon) * DQuat::from_rotation_y(-heading.to_radians()) * DVec3::new(right, up, -ahead); self.clear(p, 1.5) }
    fn clear(&self, p: DVec3, by: f64) -> DVec3 { let (lat, lon, h) = geo::from_map(p); let low = self.land.ground(lat, lon).height + by; if h < low { geo::to_map(lat, lon, low) } else { p } }
    fn spot(&self, lat: f64, lon: f64, up: f64) -> DVec3 { geo::to_map(lat, lon, self.land.ground(lat, lon).height + up) }
}
enum Angle { Game(ViewKind), /// Place, what it looks at, and the height of the picture in degrees.
    Own(Cam) }
fn own(f: impl Fn(&Shoot) -> (DVec3, DVec3, f64) + Send + Sync + 'static) -> Angle { Angle::Own(Box::new(f)) }
/// A slow turn round the aircraft, from one bearing off the nose to another.
fn around(from: f64, to: f64, seconds: f64, away: f64, up: f64, fov: f64) -> Angle { own(move |s| { let k = (s.t / seconds).clamp(0.0, 1.0); (s.round(s.f.heading + from + (to - from) * k, 0.0, up, away), s.by(0.0, 0.6, 0.0), fov) }) }

/// Standing beside a runway, so many metres along it and to the right, following the aircraft.
fn beside(airport: &str, name: &str, along: f64, right: f64, up: f64, fov: f64) -> Angle { let l = Line::new(airport, name); let (e, o, _) = l.r.ends[l.end]; let (lat, lon) = geo::offset(e, o, l.heading, along); let (lat, lon) = geo::offset(lat, lon, l.heading + 90.0, right); own(move |s| (s.spot(lat, lon, up), s.by(0.0, 1.0, 0.0), fov)) }
/// Over an apron: from so many metres away on a bearing, looking at a parked aircraft and drifting sideways.
fn apron(lat: f64, lon: f64, bearing: f64, away: f64, up: f64, fov: f64) -> Angle { own(move |s| { let (a, o) = geo::offset(lat, lon, bearing + s.t * 1.5, away); (s.spot(a, o, up), s.spot(lat, lon, 1.5), fov) }) }

struct Scene { name: &'static str, id: &'static str, livery: Option<&'static str>, sky: usize, hours: f64, start: Start, /// Seconds flown before the film starts.
    lead: f64, /// How long each angle lasts, and it.
    cut: Vec<(f64, Angle)>, hands: Box<dyn FnMut(&mut Hands, &sim::Flight, f64) + Send + Sync>, /// Read-outs and the gates to the runway.
    signs: bool }

/// The autopilot: wanted bank and pitch, held as a careful pilot would.
#[derive(Default)] struct Hands { /// The airliner's computers hold what was last asked: the stick asks for change, not for a place.
    wire: bool, p: sim::Pilot, asked: Vec<To>, trim: f64, pitch: Option<f64>, power: f64, dt: f64, told: u32 }
impl Hands {
    /// Something to do once; `n` counts up from 0.
    fn once(&mut self, n: u32, c: To) { if self.told & 1 << n == 0 { self.told |= 1 << n; self.asked.push(c) } }
    fn hold(&mut self, f: &sim::Flight, pitch: f64, bank: f64) {
        if self.wire { self.p.pitch = ((pitch - f.pitch) * 0.07 - f.spin.x * 0.6).clamp(-0.5, 0.5); self.p.roll = ((bank - f.roll) * 0.035 + f.spin.z * 0.2).clamp(-0.6, 0.6); return }
        let off = pitch - f.pitch; self.trim = (self.trim + off * 0.03 * self.dt).clamp(-0.7, 0.7);
        self.p.pitch = (self.trim + off * 0.05 - f.spin.x * 0.35).clamp(-1.0, 1.0); self.p.roll = ((bank - f.roll) * 0.05 + f.spin.z * 0.3).clamp(-1.0, 1.0);
        self.p.yaw = (self.p.yaw + (f.beta * 0.01 + f.spin.y * 0.1) * self.dt * 2.0).clamp(-0.6, 0.6);
    }
    /// Flies towards a heading along a climb or descent, both degrees.
    fn go(&mut self, f: &sim::Flight, heading: f64, climb: f64, most: f64) {
        let now = (f.vs_fpm * 0.00508 / (f.tas_kt * 0.5144).max(12.0)).clamp(-0.5, 0.5).asin().to_degrees(); let off = (climb - now).clamp(-6.0, 6.0);
        // With no stick the airliner keeps its path, so the stick is only for changing it.
        if self.wire { self.hold(f, f.pitch, (turn(f, heading) * 1.1).clamp(-most, most)); self.p.pitch = (off * 0.09 - f.spin.x * 1.2).clamp(-0.45, 0.45); return }
        let had = self.pitch.unwrap_or(f.pitch);
        let want = (had + off * 0.35 * self.dt).clamp(f.pitch - 6.0, f.pitch + 6.0).clamp(-15.0, 16.0); self.pitch = Some(want); self.hold(f, want + off * 0.6, (turn(f, heading) * 1.1).clamp(-most, most));
    }
    fn speed(&mut self, f: &sim::Flight, kt: f64) { let off = kt - f.ias_kt; if self.wire { self.power = (self.power + off * 0.004 * self.dt).clamp(0.05, 0.9); self.p.throttle = Some((self.power + off * 0.012).clamp(0.05, 0.95)); return } self.power = (self.power + off * 0.012 * self.dt).clamp(0.0, 1.0); self.p.throttle = Some((self.power + off * 0.03).clamp(0.0, 1.0)) }
    /// Rolls along a runway: feet for the direction, wings level.
    fn roll(&mut self, f: &sim::Flight, heading: f64) { self.p.yaw = (turn(f, heading) * 0.06 + f.spin.y * 0.8).clamp(-1.0, 1.0); self.p.roll = (-f.roll * 0.05).clamp(-1.0, 1.0) }
    /// From standing still into the climb: speed to lift the nose at, and the climb after it, knots.
    fn take_off(&mut self, f: &sim::Flight, line: &Line, lift: f64, climb_kt: f64, nose: f64) {
        if f.parking_brake { self.once(0, To::ParkingBrake) } self.once(1, To::ThrottleTo(1.0)); let (_, right) = line.place(f); let heading = line.heading - (right * 1.2).clamp(-8.0, 8.0);
        if self.wire && !f.on_ground && f.agl_ft > 60.0 { self.once(2, To::Gear) }
        if self.wire && f.on_ground { self.roll(f, heading); self.p.pitch = if f.ias_kt < lift { -0.1 } else { ((11.0 - f.pitch) * 0.08).clamp(0.0, 0.5) }; self.pitch = None }
        else if f.on_ground { self.roll(f, heading); let want = if f.ias_kt < lift { nose } else { 9.0 }; self.p.pitch = ((want - f.pitch) * 0.12 - f.spin.x * 0.35).clamp(-0.6, 0.9); self.pitch = None }
        else { let off = f.ias_kt - climb_kt; self.pitch = Some((self.pitch.unwrap_or(f.pitch) + off * 0.06 * self.dt).clamp(-2.0, 13.0)); self.hold(f, (self.pitch.unwrap() + off * 0.35).clamp(-6.0, 14.0), (turn(f, heading) * 1.0).clamp(-12.0, 12.0)) }
    }
    /// Down the slope to the runway, the flare along its surface, and the brakes.
    fn land(&mut self, f: &sim::Flight, line: &Line, kt: f64) {
        let (along, right) = line.place(f); let to_go = line.aim - along; let slope = line.slope(along + 25.0);
        if self.wire && f.on_ground { self.p.throttle = None; self.once(20, To::ThrottleTo(0.0)); if f.ias_kt < 125.0 { self.once(21, To::ThrottleSet(-0.5)) } self.roll(f, line.heading - (right * 0.4).clamp(-4.0, 4.0)); self.p.pitch = (-0.02 * f.pitch).clamp(-0.15, 0.1); let b = if f.ias_kt < 115.0 { 0.35 } else { 0.0 }; (self.p.brake_left, self.p.brake_right) = (b, b); return }
        if f.on_ground { self.p.throttle = Some(0.0); self.roll(f, line.heading - (right * 1.2).clamp(-8.0, 8.0)); self.p.pitch = (0.25 - f.spin.x * 0.35).clamp(-0.3, 0.6); let b = if f.ias_kt < kt * 0.75 { 0.35 } else { 0.0 }; (self.p.brake_left, self.p.brake_right) = (b, b); return }
        let heading = line.heading - (right / (to_go.max(150.0) * 0.45)).atan().to_degrees().clamp(-20.0, 20.0); let v = (f.gs_kt * 0.5144).max(12.0); let high = f.agl_ft * 0.3048;
        let glide = -line.glide; let off = line.path(to_go) - f.alt_ft * 0.3048; let steep = glide + (off * 0.25).clamp(-3.0, 3.0);
        // Near the ground the sink is measured against the runway, which may itself climb.
        let soft = ((slope * v - (high * 0.30 + 0.45)) / v).atan().to_degrees(); let near = to_go < if self.wire { 420.0 } else { 260.0 }; let climb = if near { steep.max(soft) } else { steep };
        self.go(f, heading, climb, 18.0); if high < if self.wire { 6.0 } else { 3.0 } && near { self.power = (self.power - 0.35 * self.dt).max(if slope > 0.05 { 0.12 } else { 0.0 }); self.p.throttle = Some(self.power) } else { self.speed(f, kt) }
    }
}
fn turn(f: &sim::Flight, heading: f64) -> f64 { (heading - f.heading + 540.0).rem_euclid(360.0) - 180.0 }
/// A runway in the direction it is used.
struct Line { r: world::Runway, end: usize, heading: f64, aim: f64, glide: f64 }
impl Line {
    fn new(airport: &str, name: &str) -> Self { let a = world::airports().iter().find(|a| a.icao == airport).unwrap(); let (r, end) = a.runways.iter().find_map(|r| if r.names.0 == name { Some((r, 0)) } else if r.names.1 == name { Some((r, 1)) } else { None }).unwrap(); Self { heading: r.heading(end), aim: r.aim_m(end), glide: r.glide_deg(end), r: r.clone(), end } }
    /// Metres along it and to the right of its middle.
    fn place(&self, f: &sim::Flight) -> (f64, f64) { let (a, r) = self.r.along_right(f.lat, f.lon); if self.end == 0 { (a, r) } else { (self.r.length_m() - a, -r) } }
    fn height(&self, along: f64) -> f64 { let x = along.clamp(0.0, self.r.length_m()); self.r.height(if self.end == 0 { x } else { self.r.length_m() - x }) }
    fn slope(&self, along: f64) -> f64 { (self.height(along + 15.0) - self.height(along - 15.0)) / 30.0 }
    fn path(&self, to_go: f64) -> f64 { self.r.approach(self.end, to_go.max(0.0)).2 }
}

fn scenes() -> Vec<Scene> {
    let runway = |a: &str, r: &str| Start::Runway { airport: a.into(), runway: r.into() }; let fin = |a: &str, r: &str, nm: f64| Start::Final { airport: a.into(), runway: r.into(), nm }; let air = |lat, lon, alt_ft, heading, kt| Start::Air { lat, lon, alt_ft, heading, kt };
    // Straight ahead with a turn on the way: heading, degrees a second, climb.
    let cruise = |heading: f64, rate: f64, climb: f64, kt: f64| Box::new(move |h: &mut Hands, f: &sim::Flight, t: f64| { if h.told == 0 { h.told = 1; h.power = 0.65 } h.go(f, heading + rate * t, climb, 30.0); h.speed(f, kt) }) as Box<dyn FnMut(&mut Hands, &sim::Flight, f64) + Send + Sync>;
    let up = |a: &str, r: &str, lift: f64, climb: f64, nose: f64| { let line = Line::new(a, r); Box::new(move |h: &mut Hands, f: &sim::Flight, _: f64| h.take_off(f, &line, lift, climb, nose)) as Box<dyn FnMut(&mut Hands, &sim::Flight, f64) + Send + Sync> };
    let down = |a: &str, r: &str, kt: f64, power: f64, flaps: i32| { let line = Line::new(a, r); Box::new(move |h: &mut Hands, f: &sim::Flight, _: f64| { if h.told == 0 { h.power = power } h.once(0, To::Flaps(flaps)); h.land(f, &line, kt) }) as Box<dyn FnMut(&mut Hands, &sim::Flight, f64) + Send + Sync> };
    use Angle::Game; use ViewKind::*;
    vec![
        Scene { name: "01-lake", id: "c172p", livery: None, sky: 1, hours: 5.6, start: air(45.80, 6.225, 4_300.0, 340.0, 105.0), lead: 4.0, signs: false, hands: cruise(335.0, 1.2, 0.0, 105.0), cut: vec![(10.0, around(150.0, 80.0, 10.0, 17.0, 2.2, 42.0))] },
        Scene { name: "02-otter", id: "dhc6", livery: Some("Wideroe R"), sky: 1, hours: 8.0, start: runway("LFLJ", "04"), lead: 3.0, signs: false, hands: up("LFLJ", "04", 62.0, 82.0, 0.0), cut: vec![(6.0, Game(Cockpit)), (17.0, Game(Chase))] },
        Scene { name: "03-montblanc", id: "c172p", livery: Some("PT-IAO (HD livery)"), sky: 3, hours: 7.5, start: air(45.90, 6.77, 11_800.0, 140.0, 100.0), lead: 4.0, signs: false, hands: cruise(140.0, -0.5, 0.0, 98.0), cut: vec![(6.0, Game(Cockpit)), (8.0, around(-150.0, -215.0, 8.0, 19.0, 3.0, 45.0))] },
        Scene { name: "04-robin", id: "dr400", livery: None, sky: 1, hours: 9.0, start: air(45.43, 6.60, 8_300.0, 165.0, 110.0), lead: 4.0, signs: false, hands: cruise(165.0, 3.5, 0.0, 110.0), cut: vec![(6.0, Game(WingLeft)), (7.0, Game(FlyBy))] },
        Scene { name: "05-storm", id: "c172p", livery: None, sky: 6, hours: 11.0, start: air(45.83, 6.21, 4_500.0, 160.0, 100.0), lead: 6.0, signs: false, hands: cruise(160.0, 0.0, 0.0, 95.0), cut: vec![(8.0, Game(Cockpit))] },
        Scene { name: "06-snow", id: "dhc6", livery: Some("Swisstopo R"), sky: 5, hours: 10.0, start: fin("LFLJ", "22", 0.6), lead: 6.0, signs: false, hands: down("LFLJ", "22", 78.0, 0.2, 2), cut: vec![(24.0, Game(Chase))] },
        Scene { name: "07-night", id: "c172p", livery: None, sky: 0, hours: 20.55, start: fin("LFLP", "04", 0.6), lead: 4.0, signs: false, hands: { let mut fly = down("LFLP", "04", 66.0, 0.35, 2); Box::new(move |h: &mut Hands, f: &sim::Flight, t: f64| { fly(h, f, t); h.once(1, To::Light(Light::Landing)); h.once(2, To::Light(Light::Navigation)); h.once(3, To::Light(Light::Strobe)) }) }, cut: vec![(26.0, Game(Cockpit))] },
        Scene { name: "08-porter", id: "pc6", livery: None, sky: 1, hours: 8.0, start: fin("LFHU", "06", 0.75), lead: 3.0, signs: true, hands: down("LFHU", "06", 66.0, 0.3, 2), cut: vec![(14.0, Game(Cockpit)), (28.0, beside("LFHU", "06", 150.0, 24.0, 1.8, 26.0))] },
        Scene { name: "09-sunset", id: "pc6", livery: Some("Bouloc Charlie (F-GOCC)"), sky: 1, hours: 19.1, start: air(45.78, 6.24, 6_000.0, 250.0, 105.0), lead: 4.0, signs: false, hands: cruise(265.0, 0.6, 0.5, 105.0), cut: vec![(12.0, around(205.0, 150.0, 12.0, 24.0, 3.0, 40.0))] },
        Scene { name: "10-annecy-apron", id: "c172p", livery: None, sky: 1, hours: 8.0, start: Start::Runway { airport: "LFLP".into(), runway: "04".into() }, lead: 1.0, signs: false, hands: Box::new(|_, _, _| {}), cut: vec![(3.0, apron(45.93060, 6.10540, 150.0, 130.0, 28.0, 40.0)), (3.0, apron(45.93081, 6.10536, 120.0, 30.0, 2.2, 40.0)), (3.0, apron(45.93150, 6.10640, 200.0, 45.0, 6.0, 40.0)), (3.0, apron(45.92985, 6.10455, 300.0, 330.0, 90.0, 40.0))] },
        Scene { name: "11-annecy-lamps", id: "c172p", livery: None, sky: 0, hours: 20.4, start: Start::Runway { airport: "LFLP".into(), runway: "04".into() }, lead: 1.0, signs: false, hands: Box::new(|_, _, _| {}), cut: vec![(3.0, apron(45.93060, 6.10540, 150.0, 130.0, 28.0, 40.0)), (3.0, apron(45.92985, 6.10455, 300.0, 330.0, 90.0, 40.0))] },
        Scene { name: "12-courchevel-apron", id: "dhc6", livery: None, sky: 1, hours: 8.0, start: Start::Runway { airport: "LFLJ".into(), runway: "04".into() }, lead: 1.0, signs: false, hands: Box::new(|_, _, _| {}), cut: vec![(3.0, apron(45.39594, 6.63400, 230.0, 70.0, 12.0, 40.0)), (3.0, apron(45.39578, 6.63378, 280.0, 22.0, 2.0, 45.0))] },
        // The second film: flying and nothing else.
        Scene { name: "21-dawn", id: "a320", livery: None, sky: 2, hours: 4.75, start: air(45.92, 6.50, 13_500.0, 125.0, 260.0), lead: 5.0, signs: false, hands: cruise(125.0, 0.0, 0.0, 260.0), cut: vec![(12.0, around(152.0, 100.0, 12.0, 52.0, 9.0, 40.0)), (6.0, Game(WingLeft))] },
        Scene { name: "22-takeoff", id: "a320", livery: None, sky: 1, hours: 7.0, start: runway("LFLL", "35L"), lead: 2.0, signs: false, hands: up("LFLL", "35L", 138.0, 165.0, 0.0), cut: vec![(12.0, Game(Cockpit)), (7.0, Game(EngineLeft)), (7.0, Game(Chase)), (16.0, Game(Gear)), (10.0, Game(WingRight)), (8.0, Game(Chase))] },
        Scene { name: "23-clouds", id: "a320", livery: None, sky: 3, hours: 7.5, start: air(45.75, 5.60, 10_300.0, 80.0, 270.0), lead: 4.0, signs: false, hands: cruise(80.0, 0.4, 6.0, 270.0), cut: vec![(16.0, Game(Cockpit)), (8.0, Game(WingRight)), (10.0, Game(Chase))] },
        Scene { name: "24-riviera", id: "a320", livery: None, sky: 1, hours: 15.5, start: air(43.685, 7.40, 2_600.0, 250.0, 210.0), lead: 4.0, signs: false, hands: cruise(248.0, 1.6, 0.0, 210.0), cut: vec![(8.0, Game(WingRight)), (9.0, around(-140.0, -80.0, 9.0, 50.0, 10.0, 40.0)), (8.0, Game(FlyBy))] },
        Scene { name: "25-nice", id: "a320", livery: None, sky: 1, hours: 16.2, start: fin("LFMN", "04L", 1.8), lead: 4.0, signs: false, hands: down("LFMN", "04L", 142.0, 0.38, 1), cut: vec![(9.0, Game(Chase)), (9.0, Game(WingLeft)), (12.0, Game(Cockpit)), (16.0, beside("LFMN", "04L", 700.0, 60.0, 2.4, 26.0))] },
        Scene { name: "26-matterhorn", id: "pc6", livery: None, sky: 1, hours: 6.2, start: air(46.012, 7.735, 13_300.0, 222.0, 108.0), lead: 4.0, signs: false, hands: cruise(222.0, 0.3, 0.0, 108.0), cut: vec![(7.0, Game(Cockpit)), (10.0, around(-150.0, -205.0, 10.0, 21.0, 3.0, 44.0))] },
        Scene { name: "27-corsica", id: "dr400", livery: None, sky: 1, hours: 15.0, start: air(42.585, 8.735, 1_500.0, 125.0, 112.0), lead: 4.0, signs: false, hands: cruise(125.0, -2.5, 0.0, 112.0), cut: vec![(8.0, around(140.0, 190.0, 8.0, 18.0, 3.5, 44.0)), (7.0, Game(FlyBy))] },
        Scene { name: "28-mallorca", id: "dhc6", livery: Some("Wideroe R"), sky: 1, hours: 8.0, start: air(39.875, 2.795, 1_900.0, 236.0, 125.0), lead: 4.0, signs: false, hands: cruise(236.0, 1.0, 0.0, 125.0), cut: vec![(9.0, around(-60.0, -130.0, 9.0, 30.0, 4.0, 44.0)), (8.0, Game(FlyBy))] },
        Scene { name: "29-courchevel", id: "dhc6", livery: Some("Swisstopo R"), sky: 1, hours: 8.0, start: runway("LFLJ", "04"), lead: 3.0, signs: false, hands: up("LFLJ", "04", 62.0, 82.0, 0.0), cut: vec![(6.0, Game(Cockpit)), (17.0, Game(Chase))] },
        Scene { name: "30-storm", id: "a320", livery: None, sky: 6, hours: 11.0, start: air(45.66, 5.05, 5_200.0, 60.0, 240.0), lead: 6.0, signs: false, hands: cruise(60.0, 0.5, 0.0, 240.0), cut: vec![(10.0, Game(Cockpit)), (8.0, Game(EngineRight))] },
        Scene { name: "31-night", id: "a320", livery: None, sky: 1, hours: 20.3, start: fin("LFLL", "35L", 1.6), lead: 4.0, signs: false, hands: { let mut fly = down("LFLL", "35L", 142.0, 0.38, 1); Box::new(move |h: &mut Hands, f: &sim::Flight, t: f64| { fly(h, f, t); h.once(11, To::Light(Light::Landing)); h.once(12, To::Light(Light::Strobe)) }) }, cut: vec![(24.0, Game(Cockpit)), (18.0, beside("LFLL", "35L", 640.0, 60.0, 2.4, 26.0))] },
        Scene { name: "32-sunset", id: "a320", livery: None, sky: 1, hours: 19.0, start: air(45.80, 5.90, 9_500.0, 285.0, 250.0), lead: 4.0, signs: false, hands: cruise(285.0, 1.2, 0.0, 250.0), cut: vec![(16.0, around(205.0, 150.0, 16.0, 58.0, 7.0, 38.0))] },
    ]
}

enum Step { Begin, /// Until everything around has been fetched; the flight waits.
    Wait(Instant, u32), Fly(f64), Close(Instant) }
struct Video { ffmpeg: Child, sound: std::io::BufWriter<std::fs::File>, asked: u64, written: u64, early: BTreeMap<u64, Vec<u8>> }
#[derive(Resource)] struct Reel { scenes: Vec<Scene>, step: Step, hands: Hands, video: Option<Video>, angle: usize, since: f64, send: Sender<(u64, Vec<u8>)>, begun: Instant }
#[derive(Resource)] struct Developed(std::sync::Mutex<Receiver<(u64, Vec<u8>)>>);

pub fn run(only: Option<String>) {
    let mut app = shot::app(SIZE.0, SIZE.1); crate::parts(&mut app); app.insert_resource(sound::Tape::default());
    let mut scenes: Vec<_> = scenes().into_iter().filter(|s| only.as_ref().is_none_or(|o| o.split(',').any(|o| s.name.contains(o)))).collect(); scenes.reverse();
    // For looking into a fault: the same scene at another hour, with another aircraft or somewhere else.
    if let Some(h) = std::env::var("HOURS").ok().and_then(|h| h.parse().ok()) { for s in &mut scenes { s.hours = h } }
    if std::env::var("AIRCRAFT").is_ok_and(|a| a == "pc6") { for s in &mut scenes { (s.id, s.livery) = ("pc6", None) } }
    if std::env::var("LAKE").is_ok() { for s in &mut scenes { s.start = Start::Air { lat: 45.80, lon: 6.225, alt_ft: 4_300.0, heading: 340.0, kt: 105.0 } } }
    let (send, receive) = channel(); std::fs::create_dir_all(sim::root().join("shots/film")).unwrap();
    app.insert_resource(Developed(std::sync::Mutex::new(receive))).insert_resource(Reel { scenes, step: Step::Begin, hands: Hands::default(), video: None, angle: 0, since: 0.0, send, begun: Instant::now() })
        .add_systems(Update, (steer.after(Frame::Input).before(Frame::Fly), aim.after(Frame::Camera).before(Frame::Place))).add_systems(Last, turn_over).run();
}
fn folder(name: &str, end: &str) -> std::path::PathBuf { sim::root().join("shots/film").join(format!("{name}{end}")) }

fn steer(mut reel: ResMut<Reel>, flight: Res<Flight>, mut pilot: ResMut<Pilot>, mut asked: MessageWriter<Do>) {
    let Reel { scenes, step, hands, .. } = &mut *reel; let (Step::Fly(t), Some(scene)) = (&*step, scenes.last_mut()) else { return };
    hands.dt = 1.0 / FPS; (scene.hands)(hands, &flight, *t); let inside = pilot.inside; pilot.0 = sim::Pilot { inside, ..hands.p }; for c in hands.asked.drain(..) { asked.write(Do(c)); }
}
/// Chooses the angle of the moment, and puts our own cameras where they belong.
fn aim(mut reel: ResMut<Reel>, flight: Res<Flight>, land: Res<Land>, mut cameras: ResMut<Cameras>, mut eye: ResMut<Eye>) {
    let Step::Fly(t) = reel.step else { return }; let Some(scene) = reel.scenes.last() else { return }; let mut from = scene.lead; let mut now = 0;
    for (k, (long, _)) in scene.cut.iter().enumerate() { now = k; if t < from + long || k + 1 == scene.cut.len() { break } from += long }
    let new = now != reel.angle; let since = if now == 0 { t } else { t - from };
    match &reel.scenes.last().unwrap().cut[now].1 {
        Angle::Game(v) => if cameras.view != *v { cameras.view = *v },
        Angle::Own(cam) => {
            if cameras.view != ViewKind::Orbit { cameras.view = ViewKind::Orbit }
            let (pos, to, fov) = cam(&Shoot { f: &flight, t: if now == 0 { (t - from).max(0.0) } else { since }, land: &land }); let level = geo::level(flight.lat, flight.lon); let d = level.inverse() * (to - pos);
            let rot = level * DQuat::from_rotation_y(-d.x.atan2(-d.z)) * DQuat::from_rotation_x(d.y.atan2(d.x.hypot(d.z))); let cut = eye.cut || new; *eye = Eye { pos, rot: rot.normalize(), fov: fov as f32, inside: false, cut };
        }
    }
    reel.angle = now;
}
fn turn_over(world: &mut World) {
    let Some(mut r) = world.remove_resource::<Reel>() else { return };
    let heard = std::mem::take(&mut world.resource_mut::<sound::Tape>().0);
    collect(world, &mut r);
    match r.step {
        Step::Begin => match r.scenes.last() {
            None => { world.write_message(AppExit::Success); }
            Some(s) => {
                println!("{}", s.name); { let mut set = world.resource_mut::<Settings>(); (set.readouts, set.guide, set.signs, set.damage, set.engine_ice, set.auto_rudder) = (s.signs, false, s.signs, false, false, false); }
                { let mut set = world.resource_mut::<Setup>(); set.aircraft = s.id.into(); set.livery = s.livery.map(Into::into); set.start = s.start.clone(); set.fuel = 0.5; set.cold = false }
                if s.signs { world.remove_resource::<Bare>(); } else { world.insert_resource(Bare) } world.insert_resource(Weather::presets().remove(s.sky)); world.resource_mut::<Clock>().0 = sim::Clock { year: 2026, month: if s.sky == 5 { 1 } else { 7 }, day: 14, hours: s.hours };
                world.resource_mut::<Cameras>().view = ViewKind::Cockpit; world.resource_mut::<NextState<Stage>>().set(Stage::Loading); r.hands = Hands { wire: s.id == "a320", ..default() }; r.angle = 0; r.step = Step::Wait(Instant::now(), 0);
            }
        },
        Step::Wait(since, quiet) => {
            let flying = *world.resource::<State<Stage>>().get() == Stage::Flying; if flying { world.resource_mut::<Paused>().0 = true }
            let ready = flying && world.resource::<terrain::Ground>().settled() && world.resource::<terrain::Ground>().washed() && world.resource::<scenery::Scenery>().settled(); let quiet = if ready { quiet + 1 } else { 0 }; let late = since.elapsed() > Duration::from_secs(150);
            if quiet > 90 || late && flying { if late { println!("  the ground did not settle") } world.resource_mut::<Paused>().0 = false; r.since = 0.0; r.begun = Instant::now(); r.step = Step::Fly(0.0) } else { std::thread::sleep(Duration::from_millis(4)); r.step = Step::Wait(since, quiet) }
        }
        Step::Fly(t) => {
            let (name, lead, long) = { let s = r.scenes.last().unwrap(); (s.name, s.lead, s.cut.iter().map(|c| c.0).sum::<f64>()) }; let f = world.resource::<Flight>().0.clone();
            if (t * FPS).round() as u64 % 60 == 0 { println!("  {t:4.0} s: {:.0} kt, {:.0} ft, {:.0} ft above ground, {:+.0} fpm, pitch {:.1}, roll {:.1}, heading {:.0}, power {:.2}{}{}", f.ias_kt, f.alt_ft, f.agl_ft, f.vs_fpm, f.pitch, f.roll, f.heading, f.throttle, if f.on_ground { ", on the ground" } else { "" }, f.crashed.as_ref().map(|c| format!(", {c}")).unwrap_or_default()) }
            if t >= lead {
                let v = r.video.get_or_insert_with(|| open(name)); let n = v.asked; v.asked += 1; for s in &heard { let _ = v.sound.write_all(&s.to_le_bytes()); }
                let canvas = world.resource::<Canvas>().0.clone(); let send = r.send.clone();
                world.spawn(Screenshot::image(canvas)).observe(move |shot: On<ScreenshotCaptured>| { let _ = send.send((n, shot.image.data.clone().unwrap_or_default())); });
            }
            let t = t + 1.0 / FPS; r.step = if t >= lead + long { println!("  filmed in {:.0?}", r.begun.elapsed()); Step::Close(Instant::now()) } else { Step::Fly(t) };
        }
        Step::Close(since) => {
            let v = r.video.as_ref().unwrap(); let done = v.written == v.asked; world.resource_mut::<Paused>().0 = true;
            if done || since.elapsed() > Duration::from_secs(20) {
                let mut v = r.video.take().unwrap(); if !done { println!("  only {} of {} pictures arrived", v.written, v.asked) } let _ = v.sound.flush(); drop(v.ffmpeg.stdin.take()); let _ = v.ffmpeg.wait(); let name = r.scenes.pop().unwrap().name;
                let ok = Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(folder(name, "-mute.mp4")).args(["-f", "f32le", "-ar", &sound::Tape::RATE.to_string(), "-ac", "2", "-i"]).arg(folder(name, ".f32")).args(["-c:v", "copy", "-c:a", "aac", "-b:a", "256k", "-shortest"]).arg(folder(name, ".mp4")).status().is_ok_and(|s| s.success());
                if ok { for end in ["-mute.mp4", ".f32"] { let _ = std::fs::remove_file(folder(name, end)); } } else { println!("  picture and sound could not be joined") } r.step = Step::Begin;
            }
        }
    }
    world.insert_resource(r);
}
fn open(name: &str) -> Video {
    let ffmpeg = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", SIZE.0, SIZE.1), "-r", "60", "-i", "-", "-c:v", "h264_nvenc", "-preset", "p5", "-rc", "vbr", "-cq", "16", "-b:v", "0", "-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-vf", "scale=out_color_matrix=bt709"]).arg(folder(name, "-mute.mp4")).stdin(Stdio::piped()).spawn().expect("ffmpeg is needed for films");
    Video { ffmpeg, sound: std::io::BufWriter::new(std::fs::File::create(folder(name, ".f32")).unwrap()), asked: 0, written: 0, early: BTreeMap::new() }
}
/// Pictures come back a few frames late, and not always in order.
fn collect(world: &mut World, r: &mut Reel) {
    let came: Vec<_> = world.resource::<Developed>().0.lock().unwrap().try_iter().collect(); let Some(v) = &mut r.video else { return }; v.early.extend(came);
    while let Some(p) = v.early.remove(&v.written) { if let Some(i) = v.ffmpeg.stdin.as_mut() { let _ = i.write_all(&p); } v.written += 1 }
}
