//! The instruments and radios FlightGear builds into its program, here in Rust: pressure instruments, gyros, compass, VOR, ILS, ADF, DME,
//! markers, transponder, clock, vacuum and pitot-static systems. Each reads and writes the same properties as the original.
//!
//! The behaviour follows FlightGear's `src/Instrumentation` and `src/Systems` (GPL-2.0-or-later).
mod env;
mod gps;
mod gyro;
mod misc;
pub mod navdata;
mod pressure;
mod radio;
mod util;

use env::{Env, Now};
use fdm::{Node, Props};
pub use navdata::{Kind, Navaid, navaids};
use util::{Spec, index};

/// One instrument or system, updated once a frame.
trait Instrument {
    fn update(&mut self, now: &Now);
    /// Puts internal state where a long flight would have left it. An `update` with `now.snap` follows.
    fn settle(&mut self) {}
}

pub struct Avionics {
    env: Env,
    /// Systems first, so that instruments read this frame's pressures and suction.
    parts: Vec<Box<dyn Instrument>>,
    gps: gps::Gps,
}

/// Parts of FlightGear this simulator has no use for: they are recognised and left out.
const NOT_SHOWN: [&str; 4] = ["radar", "tacan", "mk-viii", "tcas"];

impl Avionics {
    /// `instrumentation` and `systems` are the loaded trees of the aircraft's `instrumentation.xml` and `systems.xml`. Unknown entries go to `problems`.
    pub fn load(p: &Props, instrumentation: &Node, systems: &Node, problems: &mut Vec<String>) -> Self {
        let mut parts: Vec<Box<dyn Instrument>> = vec![];
        for entry in unique(systems) {
            let spec = Spec::new(p, entry.clone());
            match entry.name().as_str() {
                "pitot" => parts.push(Box::new(pressure::Pitot::new(&spec))),
                "static" => parts.push(Box::new(pressure::Static::new(&spec))),
                "vacuum" => parts.push(Box::new(pressure::Vacuum::new(&spec))),
                // The electrical system is the aircraft's own script or rules.
                "electrical" => {}
                other => problems.push(format!("systems.xml: unknown system <{other}>")),
            }
        }
        // The marker lamps and the transponder read other instruments, so those come first.
        let mut entries = unique(instrumentation);
        entries.sort_by_key(|e| matches!(e.name().as_str(), "transponder" | "KT-70"));
        for entry in entries {
            let spec = Spec::new(p, entry.clone());
            let part: Box<dyn Instrument> = match entry.name().as_str() {
                "airspeed-indicator" => Box::new(pressure::Airspeed::new(&spec)),
                "altimeter" => Box::new(pressure::Altimeter::new(&spec, "altimeter", 0.0)),
                "encoder" => Box::new(pressure::Altimeter::new(&spec, "encoder", 10.0)),
                "vertical-speed-indicator" => Box::new(pressure::VerticalSpeed::new(&spec)),
                "attitude-indicator" => Box::new(gyro::Attitude::new(&spec)),
                "heading-indicator-dg" => Box::new(gyro::DirectionalGyro::new(&spec)),
                "heading-indicator" => Box::new(gyro::HeadingIndicator::new(&spec)),
                "turn-indicator" => Box::new(gyro::TurnIndicator::new(&spec)),
                "slip-skid-ball" => Box::new(misc::SlipBall::new(&spec)),
                "magnetic-compass" => Box::new(misc::Compass::new(&spec)),
                "clock" => Box::new(misc::Clock::new(&spec)),
                "radar-altimeter" => Box::new(misc::RadarAltimeter::new(&spec)),
                "comm-radio" => Box::new(radio::Comm::new(&spec)),
                "nav-radio" => Box::new(radio::Nav::new(&spec)),
                "adf" => Box::new(radio::Adf::new(&spec)),
                "dme" => Box::new(radio::Dme::new(&spec)),
                "marker-beacon" => Box::new(radio::Markers::new(&spec)),
                "transponder" | "KT-70" => Box::new(radio::Transponder::new(&spec)),
                // There is always one GPS, as in FlightGear, whether listed or not.
                "gps" => continue,
                other if NOT_SHOWN.contains(&other) => continue,
                other => {
                    problems.push(format!("instrumentation.xml: unknown instrument <{other}>"));
                    continue;
                }
            };
            parts.push(part);
        }
        Self { env: Env::new(p), parts, gps: gps::Gps::new(p) }
    }

    pub fn update(&mut self, dt: f64) {
        if dt <= 0.0 {
            return; // paused
        }
        let now = self.env.read(dt, false);
        for part in &mut self.parts {
            part.update(&now);
        }
        self.gps.update(&now);
    }

    /// Gyros up to speed and needles settled, for a flight that starts with the engine running.
    pub fn settle(&mut self) {
        let now = self.env.read(0.0, true);
        for part in &mut self.parts {
            part.settle();
            part.update(&now);
        }
        self.gps.update(&now);
    }

    /// Carries out what is in `/instrumentation/gps/command` at once. `update` does this too; a script host can
    /// call it right after a script writes the command, so that the script reads the answer straight away.
    pub fn gps_command(&mut self) {
        let now = self.env.read(0.0, false);
        self.gps.command(&now);
    }
}

/// The entries of a configuration tree. A later entry for the same instrument replaces an earlier one, as in FlightGear.
fn unique(tree: &Node) -> Vec<Node> {
    let mut out: Vec<Node> = vec![];
    let key = |n: &Node| (n.name(), n.find("name").map(|c| c.str()), index(n));
    for entry in tree.children() {
        // Plain values are attributes of the file, not instruments.
        if entry.children().is_empty() {
            continue;
        }
        match out.iter().position(|o| key(o) == key(&entry)) {
            Some(i) => out[i] = entry,
            None => out.push(entry),
        }
    }
    out
}
