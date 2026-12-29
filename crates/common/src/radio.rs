//! What air traffic control (`atc`), the ground crew (`scenery::crew`), the page they speak on (`ui::radio`) and their voices (`sound`) share.
use bevy::prelude::*;
use std::collections::VecDeque;

/// Who speaks. Each has a voice of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub enum Voice { /// The player. Written only.
    Pilot, /// The people round the aircraft on the ground, over the headset.
    Crew, /// The recorded weather broadcast.
    Information, Ground, Tower, Approach, /// Another pilot on the same frequency; the number picks the voice, 0 to 5.
    Other(u8) }
/// Somebody says something. `text` is what the page shows; `spoken` is the same in the words that are said, in small letters without signs, such as
/// "scandinavian four five one runway three five left cleared for takeoff", from which `sound` puts recordings together. Empty: nothing to be heard.
#[derive(Message, Clone, Debug)] pub struct Say { pub voice: Voice, pub station: String, pub text: String, pub spoken: String }
/// Something the pilot can ask for now. Its owner keeps the list up to date and hears [`Ask`] when it is chosen.
#[derive(Clone, Debug, PartialEq)] pub struct Choice { pub id: &'static str, pub words: String }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)] pub enum Side { #[default] Tower, Crew }
/// The pilot chose this.
#[derive(Message, Clone, Copy, Debug)] pub struct Ask(pub &'static str);
#[derive(Clone, Debug)] pub struct Line { pub voice: Voice, pub station: String, pub text: String }
/// The page in the corner. `ui` opens and closes it; `atc` writes `tower`, `scenery` writes `crew`; what was said is noted from [`Say`] by `common`.
#[derive(Resource, Default)] pub struct Radio { pub open: bool, pub side: Side, pub tower: Vec<Choice>, pub crew: Vec<Choice>, pub said: VecDeque<Line>, /// Who the radio is tuned to, "Lyon Ground 121.830", and empty where nobody controls.
    pub station: String }
impl Radio { pub fn choices(&self) -> &[Choice] { match self.side { Side::Tower => &self.tower, Side::Crew => &self.crew } } }
/// What the controllers have allowed. `atc` writes it.
#[derive(Resource, Default, Clone, Debug)] pub struct Cleared { /// The player has called mayday: everybody else keeps out of the way.
    pub mayday: bool, /// Whether somebody controls here at all. If not, nobody needs to be asked.
    pub controlled: bool, pub push: bool, /// Heading the nose should have after the push, if the controller wants a certain one.
    pub face: Option<f64>, /// The way along the taxiways, latitude and longitude, as far as it is allowed. `scenery` lights it up on the ground.
    pub way: Vec<(f64, f64)>, /// What a pilot would have written down: destination, height and code. Empty if nothing was agreed.
    pub note: String, /// How the player is called, and the runway in use for them; empty as long as nothing was said.
    pub call: String, pub runway: String }
/// Where the player means to fly. It is set up in the airliner's own computer or filed over the radio; each tells the other.
#[derive(Resource, Default, Clone, Debug, PartialEq)] pub struct FlightPlan { /// Letters of the two airports, such as "LFLL".
    pub from: String, pub to: String, /// Points on the way: name, latitude, longitude.
    pub via: Vec<(String, f64, f64)>, pub cruise_ft: f64, /// Counts how often a plan was filed over the radio, so that the computer takes it over once.
    pub filed: u32 }
/// What another pilot asks the controllers for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)] pub enum Wish { Land, Push, Taxi, /// Over a runway that lies in the way.
    Cross, /// At the holding point, ready to go.
    Depart, /// Lined up already.
    TakeOff, /// Circles and would like to come in, or has had enough of it and wants to go elsewhere.
    Approach, Divert }
/// What has gone wrong on board of one of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)] pub enum Trouble { Engine, Smoke, Fuel, Birds, Gear, Ill }
impl Trouble { pub const ALL: [Self; 6] = [Self::Engine, Self::Smoke, Self::Fuel, Self::Birds, Self::Gear, Self::Ill];
    /// Lives are at stake now; the others only need help and to go first.
    pub fn mayday(self) -> bool { matches!(self, Self::Engine | Self::Smoke | Self::Fuel) } }
/// What a controller tells one of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)] pub enum Permit { Land, Around, Push, Taxi, Cross, LineUp, TakeOff, Hold, GoOn, /// Leave the holding pattern and come in, or go into it, or fly to another airport.
    Approach, Circle, Divert, /// Turn to this heading, climb or descend to so many feet, fly so many knots, or find the way without help.
    Turn(u16), Level(u32), Speed(u16), Own }
impl Permit { /// One bit for each kind, to remember what has been allowed.
    pub fn bit(self) -> u16 { 1 << match self { Self::Land => 0, Self::Around => 1, Self::Push => 2, Self::Taxi => 3, Self::Cross => 4, Self::LineUp => 5, Self::TakeOff => 6, Self::Hold => 7, Self::GoOn => 8, Self::Approach => 9, Self::Circle => 10, Self::Divert => 11, Self::Turn(_) | Self::Level(_) | Self::Speed(_) | Self::Own => 12 } } }
/// Another airliner at the airport nearby, for whoever talks to it or writes about it.
#[derive(Clone, Debug, PartialEq, Default)] pub struct Movement { pub id: u32, /// "Swiss 482", and as it is said.
    pub call: String, pub spoken: String, /// "final", "roll", "in", "gate", "push", "out", "takeoff", "climb", "hold" in a holding pattern, "join" on the way to the approach, "guided" on headings the controller gives, or "away" to another airport.
    pub stage: &'static str, pub wish: Option<Wish>, /// Seconds it has waited for an answer.
    pub waited: f64, pub held: bool, pub cleared: bool, pub runway: String, /// The one it is about to cross.
    pub cross: String, pub stand: String, /// Miles to the start of the runway, for those who come in.
    pub nm: f64, pub pos: bevy::math::DVec3, pub kt: f64, pub alt_ft: f64, /// What is wrong on board, once they have said so; whether the wind sent them round again; and where they would go instead.
    pub trouble: Option<Trouble>, pub blown: bool, pub to: String, /// Where it comes from and where it is going; true heading, feet a minute, minutes of fuel; how far and in which direction from the field; it is on its way out; another one is dangerously near.
    pub from: String, pub dest: String, pub heading: f64, pub vs_fpm: f64, pub fuel_min: f64, pub away: (f64, f64), pub out: bool, pub close: bool, /// It has not been given its clearance yet; the first height it will be cleared to.
    pub unclear: bool, pub first_ft: f64 }
/// The name of one of the airliners about, as it is written and as it is said. Its paint goes by the same number, see [`crate::liner`].
pub fn flight_name(id: u32) -> (String, String) {
    const DIGITS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"]; let n = 100 + (id.wrapping_mul(7919) ^ 0x155) % 900; let line = crate::liner::liner_of(id).call;
    (format!("{line} {n}"), format!("{} {}", line.to_lowercase(), n.to_string().bytes().map(|b| DIGITS[b as usize - 48]).collect::<Vec<_>>().join(" ")))
}
/// Everybody who moves at the large airport nearby. `scenery` writes it.
#[derive(Resource, Default)] pub struct Movements { /// Its place in the list of airports.
    pub field: Option<usize>, pub all: Vec<Movement> }
/// A controller has spoken to one of them. Only heeded while [`Duty`] is on.
#[derive(Message, Clone, Copy, Debug)] pub struct Order(pub u32, pub Permit);
/// The player is the controller, sits in the tower, and everybody waits for their word. `at` is the eye in the tower's cab, once it is known.
#[derive(Resource, Default, Clone, Debug)] pub struct Duty { pub on: bool, pub picked: Option<u32>, /// The controller's eye in the picture's frame, and the heading they look along when they come in.
    pub seat: Option<(bevy::math::DVec3, f64)>, /// What the wind gauge at the field shows, degrees and knots; landed, sent off, sent round again, and the longest anybody had to wait, seconds.
    pub wind: (f64, f64), pub landed: u32, pub departed: u32, pub around: u32, pub longest: f64, /// Those at the gates who already have their clearance.
    pub briefed: Vec<u32> }
/// Something typed on the radio, by a pilot or by the controller in the tower.
#[derive(Message, Clone, Debug)] pub struct Typed(pub String);
/// What the ground crew is doing with the player's aircraft. `scenery::crew` writes it.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)] pub struct Handling { /// Stands on a parking place or at a gate, never yet moved from it.
    pub parked: bool, /// The tug has hold of the nose wheel.
    pub tug: bool, /// The tug is moving the aircraft.
    pub pushing: bool, /// It has been pushed back and let go: ready to taxi.
    pub pushed: bool, pub bridge: bool, pub busy: bool }

pub(crate) fn note(mut radio: ResMut<Radio>, mut said: MessageReader<Say>) {
    for s in said.read() { radio.said.push_back(Line { voice: s.voice, station: s.station.clone(), text: s.text.clone() }); while radio.said.len() > 40 { radio.said.pop_front(); } }
}
/// A new flight begins with an empty page.
pub(crate) fn hush(mut radio: ResMut<Radio>, mut cleared: ResMut<Cleared>, mut handling: ResMut<Handling>, mut plan: ResMut<FlightPlan>) { *radio = default(); *cleared = default(); *handling = default(); *plan = default() }
