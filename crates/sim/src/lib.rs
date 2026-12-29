//! Plain data that flows between the parts of Altiport: what the pilot does, what the aircraft reports, what the air is like.
//! No engine code, so the flight side can be built and tested without graphics.
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The aircraft at this moment. Only the flight model writes it; frames and body axes are described in the `geo` crate.
#[derive(Clone, Debug, Default)]
pub struct Flight {
    /// Where the aircraft model's own zero is, map frame.
    pub pos: DVec3,
    /// Body axes into the map frame.
    pub rot: DQuat,
    /// Over the ground, map frame, metres per second.
    pub vel: DVec3,
    /// Turn rates about the body axes, radians per second: x nose up, y nose left, z left wing down.
    pub spin: DVec3,
    /// What the pilot's body feels, in g, body axes. Standing still on level ground it is (0, 1, 0).
    pub g: DVec3,
    pub lat: f64, pub lon: f64,
    /// Above sea level, and of the wheels above the ground.
    pub alt_ft: f64, pub agl_ft: f64,
    /// True and magnetic heading 0 to 360, nose up and right wing down positive, track over the ground, all degrees.
    pub heading: f64, pub heading_mag: f64, pub pitch: f64, pub roll: f64, pub track: f64,
    pub ias_kt: f64, pub tas_kt: f64, pub gs_kt: f64, pub vs_fpm: f64,
    /// Angle of attack and sideslip, degrees.
    pub alpha: f64, pub beta: f64,
    pub on_ground: bool,
    /// 0 none, 1 horn sounding.
    pub stall: f64,
    pub engines: Vec<Engine>, pub wheels: Vec<Wheel>,
    /// Lever and surface positions, 0 to 1 (trim -1 to 1), wherever they were set from: hardware, keys or the cockpit itself.
    pub throttle: f64, pub mixture: f64, pub propeller: f64, pub flaps: f64, pub gear: f64, pub trim: f64,
    /// Which stop the flaps lever stands at, counted from 0, and the last one there is.
    pub flap_stop: u8, pub flap_last: u8,
    pub parking_brake: bool,
    /// The notch an airliner's thrust levers are in, empty for other aircraft, and what its computers are doing.
    pub notch: &'static str, pub autothrust: bool, pub autopilot: bool, /// Knots at which its computers want the nose lifted; 0 if they do not say.
    pub rotate_kt: f64,
    pub fuel_l: f64, pub fuel_max_l: f64, pub mass_kg: f64,
    /// Set once the aircraft is wrecked, with the reason.
    pub crashed: Option<String>,
    /// What does not work any more.
    pub faults: Vec<Fault>,
}
impl Flight {
    /// Where the thrust levers stand, as a pilot would say it: the notch, and how far they are pushed.
    pub fn thrust_word(&self) -> String {
        let part = format!("{:.0} %", self.throttle.abs() * 100.0);
        match self.notch { "" if self.throttle < 0.0 => format!("REV {part}"), "" | "MAN" => part, "IDLE" => "IDLE".into(), notch => format!("{notch}  {part}") }
    }
    pub fn flap_word(&self) -> String {
        if !self.notch.is_empty() { return ["0", "1", "2", "3", "FULL"][self.flap_stop.min(4) as usize].into() }
        match self.flap_stop { 0 => "up".into(), n if n == self.flap_last => "full".into(), n => format!("{n} of {}", self.flap_last) }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Engine { pub running: bool, pub cranking: bool, pub rpm: f64, pub prop_rpm: f64, pub power: f64, pub blade_deg: f64, pub fuel_lph: f64, pub oil_c: f64, pub oil_psi: f64, pub egt_c: f64, pub cht_c: f64, pub n1: f64 }
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel { pub on_ground: bool, pub compression_m: f64, pub speed_ms: f64, pub slip_ms: f64 }

/// Stick, pedals and levers, once per frame. Levers are `None` while no hardware axis moves them, so keys and the cockpit stay in charge.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pilot {
    /// -1 to 1: right wing down, nose up, nose right.
    pub roll: f64, pub pitch: f64, pub yaw: f64,
    /// 0 to 1.
    pub brake_left: f64, pub brake_right: f64,
    pub throttle: Option<f64>, pub mixture: Option<f64>, pub propeller: Option<f64>, pub flaps: Option<f64>,
    /// Which view the pilot is in, for parts that only show from inside.
    pub inside: bool,
}
/// What the simulator takes off the pilot's hands, or spares the aircraft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Help { /// Hard landings and collisions do harm.
    pub breaks: bool, /// The engine uses up fuel.
    pub burns: bool, /// The mixture follows the air by itself.
    pub lean: bool, /// Damp, cool air can put ice into the engine's carburettor.
    pub ice: bool }
impl Default for Help { fn default() -> Self { Self { breaks: true, burns: true, lean: false, ice: false } } }
/// One thing the pilot does, from a key, a button or a menu. Each aircraft decides what it means for its own switches.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Something breaks, or everything is repaired.
    Fail(Fault), Repair,
    /// Change by this much of full travel, or go to a position.
    Throttle(f64), ThrottleTo(f64), /// To the notch airliners climb with, or most of the way.
    ThrottleClimb, /// So many notches on or back. The first number names the levers: 1 left, 2 right, 3 both.
    ThrottleNotch(i32), /// Puts levers somewhere; close to a notch they click into it. Below nothing is reverse, on the ground.
    ThrottleSet(f64), Mixture(f64), MixtureTo(f64), Propeller(f64), PropellerTo(f64),
    /// Notches; positive is down.
    Flaps(i32), Gear, ParkingBrake,
    /// Plates on the wing that spoil its lift: half, all, in again.
    SpeedBrake,
    /// Share of full travel; positive is nose up.
    TrimPitch(f64), TrimYaw(f64), TrimCentre,
    /// Held down, or let go.
    Starter(bool), Magnetos(i32),
    Battery, Alternator, Avionics, FuelPump, CarbHeat, PitotHeat, Primer,
    Light(Light),
    Autopilot(Autopilot),
    /// Do the whole checklist for the pilot: engine running and ready to go, or everything off.
    ReadyToFly, ShutDown,
    /// Fills the tanks to this share of all they hold, or empties them to it.
    Fuel(f64),
    /// Current from a cart on the ground, for aircraft that can take it.
    GroundPower(bool),
    /// Wedges at the wheels.
    Chocks(bool),
    /// Undo damage and put the aircraft back where the flight began.
    Reset,
}
/// What can go wrong on board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)] pub enum Fault { /// The engine quits; the second one of two.
    Engine, /// The same with flames, as far as the aircraft has a warning for it.
    Fire, /// The engine that is hit runs on roughly, with half its power.
    Birds, /// One leg stays where it is.
    Gear, /// No current from the engines, and an old battery.
    Electrics, /// The tanks are empty in about twelve minutes.
    Leak, Brakes }
impl Fault {
    pub const ALL: [Self; 7] = [Self::Engine, Self::Fire, Self::Birds, Self::Gear, Self::Electrics, Self::Leak, Self::Brakes];
    /// Whether this aircraft has the part at all.
    pub fn fits(self, aircraft: &str) -> bool { match self { Self::Fire | Self::Gear => aircraft == "a320", _ => true } }
    pub fn name(self) -> &'static str { match self { Self::Engine => "Engine failure", Self::Fire => "Engine fire", Self::Birds => "Bird strike", Self::Gear => "Landing gear stuck", Self::Electrics => "Electrical failure", Self::Leak => "Fuel leak", Self::Brakes => "Brake failure" } }
}
/// A tug has hold of the nose wheel: how fast it wants to go, metres a second, backwards below nothing, and how far it turns the wheel, degrees to the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)] pub struct Tow { pub speed: f64, pub steer: f64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)] pub enum Light { Beacon, Strobe, Navigation, Landing, Taxi, Panel, Dome }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] pub enum Autopilot { Toggle, Heading, Navigation, Approach, Altitude, VerticalSpeed(f64), Disconnect }

/// The air and the ground's condition where the aircraft is.
#[derive(Clone, Copy, Debug)]
pub struct Air {
    /// Where the wind is blowing **to**, metres per second, local level axes: x east, y up, z south. Gusts, lift and sink are included.
    pub wind: DVec3,
    /// How fast the air itself turns about the aircraft's long axis, in another one's wake: radians per second, right wing down positive.
    pub roll: f64,
    /// Small fast bumps the flight model should add by itself, 0 none to 1 severe.
    pub turbulence: f64,
    /// Temperature at sea level, and sea level pressure.
    pub sea_level_c: f64, pub qnh_hpa: f64,
    /// 0 to 1.
    pub humidity: f64, pub rain: f64, pub snowfall: f64, pub in_cloud: f64,
    pub visibility_m: f64, pub snow_cover_m: f64,
    /// Sun height above the horizon in degrees; negative at night.
    pub sun_height: f64,
}
impl Default for Air { fn default() -> Self { Self { wind: DVec3::ZERO, roll: 0.0, turbulence: 0.0, sea_level_c: 15.0, qnh_hpa: 1013.25, humidity: 0.4, rain: 0.0, snowfall: 0.0, in_cloud: 0.0, visibility_m: 60e3, snow_cover_m: 0.0, sun_height: 40.0 } } }
/// Simulated date and time, UTC. French local time is one hour ahead in winter and two in summer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clock { pub year: i32, pub month: u32, pub day: u32, /// Hours since midnight, 0 to 24.
    pub hours: f64 }
impl Clock {
    pub fn advance(&mut self, hours: f64) {
        self.hours += hours;
        while self.hours >= 24.0 {
            self.hours -= 24.0; self.day += 1;
            let leap = self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0);
            let days = match self.month { 2 => 28 + leap as u32, 4 | 6 | 9 | 11 => 30, _ => 31 };
            if self.day > days { self.day = 1; self.month += 1; if self.month > 12 { self.month = 1; self.year += 1 } }
        }
    }
}
impl Default for Clock { fn default() -> Self { Self { year: 2026, month: 7, day: 14, hours: 7.5 } } }

/// Where and how a flight begins.
#[derive(Clone, Copy, Debug)]
pub struct Placement { pub lat: f64, pub lon: f64, /// Above sea level. Ignored on the ground, where the aircraft is set on its wheels.
    pub alt_m: f64, pub heading: f64, pub airspeed_kt: f64, pub on_ground: bool, pub engines_running: bool, /// Share of full tanks.
    pub fuel: f64 }
/// An eye position the aircraft's own files define, in body axes from the model's zero.
#[derive(Clone, Debug)]
pub struct View { pub name: String, pub inside: bool, pub eye: DVec3, pub heading: f64, pub pitch: f64, pub fov: f64 }

/// An aircraft the simulator can fly.
pub struct Model {
    pub id: &'static str, pub name: &'static str, pub maker: &'static str,
    /// Folder under the project root, and the start of its `-set.xml` file.
    pub dir: &'static str, pub set: &'static str,
    /// Two sentences for the hangar page, then figures from the real handbook.
    pub about: &'static str, pub engine: &'static str, pub seats: u32, pub cruise_kt: u32, pub stall_kt: u32, pub ceiling_ft: u32, pub range_nm: u32, pub takeoff_m: u32,
    /// Paint schemes to choose from: the name the model gives them and a plain one. The first is the usual one.
    pub paints: &'static [(&'static str, &'static str)],
    /// Who built the model and under which licence.
    pub credit: &'static str,
}
pub const AIRCRAFT: &[Model] = &[
    Model { id: "c172p", name: "172P Skyhawk", maker: "Cessna", dir: "assets-src/aircraft/c172p", set: "c172p", about: "The aircraft most pilots learned on: forgiving, slow to surprise you, and just strong enough for the high strips on a cool morning.", engine: "Lycoming O-320, 160 hp", seats: 4, cruise_kt: 120, stall_kt: 44, ceiling_ft: 13_000, range_nm: 440, takeoff_m: 271, paints: &[("OH-CTL (HD livery)", "Red"), ("ZS-MDF (HD livery)", "Sky blue"), ("PT-IAO (HD livery)", "Orange"), ("N35799 (HD livery)", "Dark green"), ("EI-MCF", "Ribbon"), ("4X-CHV (HD livery)", "White")], credit: "c172p team for FlightGear, GPL-2.0" },
    Model { id: "dr400", name: "DR400 Dauphin", maker: "Robin", dir: "assets-src/aircraft/x-DR400-dauphin/DR400-dauphin", set: "dr400-dauphin", about: "Wood, fabric and a cranked wing, built in Dijon and found at almost every French flying club. The bubble canopy makes it the one for sightseeing.", engine: "Lycoming O-320, 160 hp", seats: 4, cruise_kt: 116, stall_kt: 45, ceiling_ft: 14_000, range_nm: 460, takeoff_m: 245, paints: &[], credit: "PAF team for FlightGear, GPL-2.0" },
    Model { id: "dhc6", name: "DHC-6 Twin Otter", maker: "de Havilland Canada", dir: "assets-src/aircraft/x-dhc6/dhc6", set: "dhc6jsb", about: "Nineteen seats, two turbines and flaps like barn doors. It served Courchevel for years because little else that size could.", engine: "2 × PT6A-27, 620 shp", seats: 20, cruise_kt: 170, stall_kt: 58, ceiling_ft: 25_000, range_nm: 700, takeoff_m: 366, paints: &[("Swisstopo R", "Swiss survey"), ("Wideroe R", "Widerøe"), ("Loganair R", "Loganair"), ("Viking Air R", "Viking Air"), ("Air Iceland R", "Air Iceland"), ("Trans Maldivian Airways R", "Maldives")], credit: "FlightGear authors, GPL-2.0" },
    Model { id: "pc6", name: "PC-6 Turbo Porter", maker: "Pilatus", dir: "assets-src/aircraft/x-PC-6/PC-6", set: "pc6jsb", about: "Swiss, square and built for strips like these: it stops where others are still landing. Mind the tail wheel, and pull the lever past idle once you are down.", engine: "PT6A-27, 550 shp", seats: 11, cruise_kt: 125, stall_kt: 52, ceiling_ft: 25_000, range_nm: 500, takeoff_m: 197, paints: &[("Original PC-6 livery", "Pilatus"), ("Bouloc Charlie (F-GOCC)", "F-GOCC"), ("The shark !!!", "Shark")], credit: "Detlef Faber and Jean-Pierre Cheney for FlightGear, GPL-2.0" },
    Model { id: "a320", name: "A320neo", maker: "Airbus", dir: "assets-src/aircraft/x-a320/A320-family", set: "A320neo-CFM", about: "The airliner you have most likely sat in. Computers stand between the stick and the wings: point the nose, let go, and it stays there.", engine: "2 × CFM LEAP-1A26, 27,000 lbf", seats: 180, cruise_kt: 447, stall_kt: 109, ceiling_ft: 39_800, range_nm: 3_400, takeoff_m: 1_950, paints: &[("Scandinavian (SE-ROJ)", "Scandinavian"), ("British Airways (G-TTNR)", "British Airways"), ("Swiss", "Swiss"), ("Austrian", "Austrian"), ("Delta", "Delta"), ("American", "American")], credit: "Josh Davidson, Jonathan Redpath, Matthew Maring, Thorsten Herrmann, Semir Gebran and others for FlightGear, GPL-2.0" },
    Model { id: "b789", name: "787-9 Dreamliner", maker: "Boeing", dir: "assets-src/aircraft/x-787-family/787-family", set: "787-9-GEnx", about: "Long, quiet and made of carbon, with wings that bend upwards as they lift. The computer keeps the nose where you leave it.", engine: "2 × GEnx-1B, 74,000 lbf", seats: 296, cruise_kt: 488, stall_kt: 116, ceiling_ft: 43_100, range_nm: 7_565, takeoff_m: 2_500, paints: &[("KLM KLM Royal Dutch Airlines (PH-BHP)", "KLM"), ("DLH Lufthansa (D-ABPD)", "Lufthansa"), ("THY Turkish Airlines (TC-LLG)", "Turkish"), ("TOM TUI Airways (G-TUIL)", "TUI")], credit: "IskenderWang, Marsdolphin, Pilot2938, Nicolás Castellán, Naviat, Omega95, Jonathan Redpath and others for FlightGear, GPL-2.0" },
    Model { id: "b78x", name: "787-10 Dreamliner", maker: "Boeing", dir: "assets-src/aircraft/x-787-family/787-family", set: "787-10-Trent", about: "The longest Dreamliner, five and a half metres more than the 787-9. Mind the tail when you raise the nose.", engine: "2 × Trent 1000, 76,000 lbf", seats: 336, cruise_kt: 488, stall_kt: 119, ceiling_ft: 41_100, range_nm: 6_330, takeoff_m: 2_600, paints: &[("BAW British Airways (G-ZBLA)", "British Airways"), ("SIA Singapore Airlines (9V-SCE)", "Singapore"), ("ANA All Nippon Airways (JA900A)", "ANA")], credit: "IskenderWang, Marsdolphin, Pilot2938, Nicolás Castellán, Naviat, Omega95, Jonathan Redpath and others for FlightGear, GPL-2.0" },
    Model { id: "a359", name: "A350-900", maker: "Airbus", dir: "assets-src/aircraft/x-A350XWB/A350XWB", set: "A350XWB-900", about: "The Airbus with the dark mask round its windows and the curled wing tips. Big, and as easy to hold as the small ones.", engine: "2 × Trent XWB, 84,000 lbf", seats: 315, cruise_kt: 488, stall_kt: 114, ceiling_ft: 43_100, range_nm: 8_100, takeoff_m: 2_500, paints: &[("AFR - Airfrance", "Air France"), ("FIN - Finnair", "Finnair"), ("QTR-Qatar Airways", "Qatar"), ("CPA Cathay Pacific Airways", "Cathay Pacific"), ("ETH Ethiopian Airlines", "Ethiopian"), ("HVN-Vietnam Airlines", "Vietnam Airlines")], credit: "FlightGear authors, see the credits folder, GPL-2.0" },
    Model { id: "a388", name: "A380-800", maker: "Airbus", dir: "assets-src/aircraft/x-A380-omega/A380-omega", set: "A380-omega", about: "Two decks, four engines and eighty metres of wing: the largest airliner there is. It answers slowly and lands softly.", engine: "4 × Trent 900, 70,000 lbf", seats: 525, cruise_kt: 488, stall_kt: 112, ceiling_ft: 43_000, range_nm: 8_000, takeoff_m: 2_800, paints: &[("Emirates", "Emirates"), ("Lufthansa", "Lufthansa"), ("British Airways", "British Airways"), ("Air France", "Air France"), ("Singapore Airlines", "Singapore"), ("Qantas | Spirit of Australia", "Qantas")], credit: "FlightGear authors, see the credits folder, GPL-2.0" },
];
pub fn aircraft(id: &str) -> &'static Model { AIRCRAFT.iter().find(|a| a.id == id).unwrap_or(&AIRCRAFT[0]) }

/// The folder that holds `assets/`: `ALTIPORT_ROOT`, or the nearest one above the program or the working folder.
pub fn root() -> PathBuf {
    let up = |p: PathBuf| p.ancestors().find(|d| d.join("assets/sky").is_dir()).map(|d| d.to_path_buf());
    std::env::var_os("ALTIPORT_ROOT").map(PathBuf::from).or_else(|| std::env::current_exe().ok().and_then(up)).or_else(|| std::env::current_dir().ok().and_then(up)).unwrap_or_else(|| PathBuf::from("."))
}
/// FlightGear's shared data (instrument models, fonts, base scripts).
pub fn fgdata() -> PathBuf { root().join("assets-src/fgdata") }
/// Downloaded map data. Safe to delete; it is fetched again when needed.
/// Each country keeps its own downloads.
pub fn cache() -> PathBuf { root().join("data/cache") }
