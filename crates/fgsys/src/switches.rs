//! Which property each cockpit control has in each aircraft. Authors name their switches differently, so a key press looks here.

pub enum Act { Throttle, Mixture, Propeller, Starter, Magnetos, Battery, Alternator, Avionics, FuelPump, CarbHeat, PitotHeat, Primer, Beacon, Strobe, Navigation, Landing, Taxi, Panel, Dome }

/// The properties behind a control, for the aircraft whose settings file is `set`. `[*]` stands for every engine.
pub fn paths(set: &str, act: &Act) -> &'static [&'static str] {
    use Act::*;
    match (set, act) {
        ("c172p", Mixture) => &["/controls/engines/current-engine/mixture"],
        ("c172p", CarbHeat) => &["/controls/engines/current-engine/carb-heat"],
        ("c172p", Starter) => &["/controls/switches/starter"],
        ("c172p", Magnetos) => &["/controls/switches/magnetos"],
        ("c172p", Battery) => &["/controls/switches/master-bat"],
        ("c172p", Alternator) => &["/controls/switches/master-alt"],
        ("c172p", Avionics) => &["/controls/switches/master-avionics"],
        ("c172p", Primer) => &["/controls/engines/engine[0]/primer-lever"],
        ("c172p", Dome) => &["/controls/switches/dome-white"],
        // The condition lever stands where other aircraft have the mixture.
        ("dhc6jsb", Mixture) => &["/controls/engines/engine[*]/condition", "/controls/engines/engine[*]/mixture"],
        ("dhc6jsb", Starter) => &["/controls/engines/internal-engine-starter"],
        ("dhc6jsb", Battery) => &["/controls/electric/power-source", "/controls/electric/dc-master", "/controls/electric/engine[*]/generator"],
        ("dhc6jsb", Alternator) => &["/controls/electric/engine[*]/generator-active"],
        ("dhc6jsb", Avionics) => &["/controls/electric/master-avionics"],
        ("dhc6jsb", FuelPump) => &["/controls/electric/aft-boost-pump", "/controls/electric/fwd-boost-pump"],
        ("dhc6jsb", Beacon) => &["/controls/lighting/beacon-light"],
        ("dhc6jsb", Strobe) => &["/controls/lighting/strobe-light"],
        ("dhc6jsb", Landing) => &["/controls/lighting/landing-light[0]", "/controls/lighting/landing-light[1]"],
        ("dhc6jsb", Panel) => &["/controls/lighting/instrument-lights", "/controls/lighting/plt-eng-inst-emer-pnl-lts", "/controls/lighting/flap-cons-trim-pnl-lts", "/controls/lighting/coplt-radio-va-pnl-lts"],
        ("dhc6jsb", Dome) => &["/controls/lighting/flight-comp"],
        ("dr400-dauphin", Starter) => &["/controls/engines/engine[0]/starter_cmd"],
        ("dr400-dauphin", Alternator) => &["/controls/engines/engine[0]/master-alt"],
        ("dr400-dauphin", Avionics) => &["/controls/switches/master-avionics"],
        ("dr400-dauphin", FuelPump) => &["/controls/fuel/tank/boost-pump"],
        ("dr400-dauphin", Strobe) => &["/controls/lighting/strobe-lights"],
        ("dr400-dauphin", Taxi) => &["/controls/lighting/taxi-lights"],
        ("dr400-dauphin", Panel) => &["/controls/lighting/instruments-norm[0]", "/controls/lighting/instruments-norm[1]", "/controls/lighting/instruments-norm[2]"],
        // The cockpit's own switches; its electrical script passes them on to the lamps and the engine.
        ("pc6jsb", Mixture) => &["/engines/pt6a/condition"],
        ("pc6jsb", Propeller) => &["/engines/pt6a/propeller-pitch-lever"],
        ("pc6jsb", Starter) => &["/controls/switches/starter-click", "/controls/switches/ignition-click"],
        ("pc6jsb", Battery) => &["/controls/switches/battery-click"],
        ("pc6jsb", Alternator) => &["/controls/switches/generator-click"],
        ("pc6jsb", Avionics) => &["/controls/switches/bat_bus-click", "/controls/switches/gen_bus-click"],
        ("pc6jsb", FuelPump) => &["/controls/switches/aux_fuel_pump-click"],
        ("pc6jsb", PitotHeat) => &["/controls/switches/deice-click"],
        ("pc6jsb", Beacon) => &["/controls/switches/light_beacon-click"],
        ("pc6jsb", Strobe) => &["/controls/switches/light_strobe-click"],
        ("pc6jsb", Navigation) => &["/controls/switches/light_position-click"],
        ("pc6jsb", Landing) => &["/controls/switches/light_landing_L-click"],
        ("pc6jsb", Taxi) => &["/controls/switches/light_landing_R-click"],
        ("pc6jsb", Panel) => &["/controls/switches/light_instr-click", "/controls/switches/instrument-lights-norm"],
        ("pc6jsb", Dome) => &["/controls/switches/light_cabin-click"],
        (_, Throttle) => &["/controls/engines/engine[*]/throttle"],
        (_, Mixture) => &["/controls/engines/engine[*]/mixture"],
        (_, Propeller) => &["/controls/engines/engine[*]/propeller-pitch"],
        (_, Starter) => &["/controls/engines/engine[*]/starter"],
        (_, Magnetos) => &["/controls/engines/engine[*]/magnetos"],
        (_, Battery) => &["/controls/electric/battery-switch"],
        (_, Alternator) => &["/controls/electric/engine[*]/generator"],
        (_, Avionics) => &["/controls/electric/avionics-switch"],
        (_, FuelPump) => &["/controls/engines/engine[*]/fuel-pump"],
        (_, CarbHeat) => &["/controls/anti-ice/engine[*]/carb-heat"],
        (_, PitotHeat) => &["/controls/anti-ice/pitot-heat"],
        (_, Primer) => &["/controls/engines/engine[*]/primer"],
        (_, Beacon) => &["/controls/lighting/beacon"],
        (_, Strobe) => &["/controls/lighting/strobe"],
        (_, Navigation) => &["/controls/lighting/nav-lights"],
        (_, Landing) => &["/controls/lighting/landing-lights"],
        (_, Taxi) => &["/controls/lighting/taxi-light"],
        (_, Panel) => &["/controls/lighting/instruments-norm"],
        (_, Dome) => &["/controls/lighting/dome-norm"],
    }
}
/// Values of the simulator itself, or of instruments not built here, that airliners expect to find.
pub const AIRLINER: &[(&str, f64)] = &[("/sim/rendering/shaders/landmass", 4.0), ("/sim/rendering/shaders/model", 3.0), ("/sim/replay/replay-state", 0.0), ("/instrumentation/mk-viii/outputs/discretes/gpws-warning", 0.0), ("/instrumentation/mk-viii/outputs/discretes/gpws-alert", 0.0), ("/environment/visibility-m", 40000.0), ("/environment/effective-visibility-m", 40000.0), ("/environment/aircraft-effects/frost-level", 0.0), ("/sim/multiplay/online", 0.0), ("/sim/rendering/headshake/enabled", 0.0), ("/sim/time/delta-realtime-sec", 0.017), ("/autopilot/route-manager/distance-remaining-nm", 0.0), ("/instrumentation/mk-viii/inputs/discretes/steep-approach", 0.0), ("/orientation/yaw-deg", 0.0), ("/autopilot/route-manager/active", 0.0), ("/instrumentation/adf[0]/in-range", 0.0), ("/instrumentation/adf[1]/in-range", 0.0), ("/instrumentation/adf[0]/indicated-bearing-deg", 0.0), ("/instrumentation/adf[1]/indicated-bearing-deg", 0.0), ("/instrumentation/gps/wp/wp[1]/course-error-nm", 0.0), ("/autopilot/route-manager/wp[0]/dist", 0.0), ("/autopilot/route-manager/wp[0]/bearing-deg", 0.0), ("/autopilot/route-manager/wp[0]/true-bearing-deg", 0.0), ("/autopilot/route-manager/wp[0]/eta-seconds", 0.0),
    ("/instrumentation/nav[0]/in-range", 0.0), ("/instrumentation/nav[1]/in-range", 0.0), ("/instrumentation/nav[2]/in-range", 0.0), ("/instrumentation/nav[3]/in-range", 0.0), ("/instrumentation/nav[2]/heading-deg", 0.0), ("/instrumentation/nav[3]/heading-deg", 0.0), ("/instrumentation/dme[0]/in-range", 0.0), ("/instrumentation/dme[1]/in-range", 0.0), ("/instrumentation/dme[0]/indicated-distance-nm", 0.0), ("/instrumentation/dme[1]/indicated-distance-nm", 0.0), ("/environment/dewpoint-degc", 0.0)];
/// Aircraft that draw their own cockpit screens.
/// The notches of an airliner's thrust levers. Between them a hand can leave the levers too.
pub const NOTCHES: [(f64, &str); 4] = [(0.0, "IDLE"), (0.625, "CL"), (0.805, "FLX MCT"), (1.0, "TOGA")];
/// As far to either side as the engine computers still take it for the notch.
pub fn notch(at: f64) -> Option<&'static str> { match at { ..=0.01 => Some(NOTCHES[0].1), 0.6..=0.65 => Some(NOTCHES[1].1), 0.78..=0.83 => Some(NOTCHES[2].1), 0.95.. => Some(NOTCHES[3].1), _ => None } }
pub fn airliner(set: &str) -> bool { set.starts_with("A320") }
/// The author's own script that does the whole starting checklist.
pub fn start_script(set: &str) -> Option<(&'static str, &'static str)> {
    match set {
        // An engine still turning from the last flight makes the script give up, and the reset before it has just pulled the mixture.
        "c172p" => Some(("c172p", "setprop('/engines/active-engine/running', 0); autostart(0);")), "dr400-dauphin" => Some(("dr400", "Autostart();")),
        "pc6jsb" => Some(("pc6", "engine.autostart();")), "A320neo-CFM" => Some(("acconfig", "taxi();")),
        // The script swaps the inverters at every start and leaves the flaps at ten degrees, as for take-off.
        "dhc6jsb" => Some(("dhc6", "setprop('/controls/electric/inverter', 2); Startup_jsb(); setprop('/controls/lighting/beacon-light', 1); setprop('/controls/lighting/strobe-light', 1); setprop('/controls/flight/elevator-trim', 0); setprop('/controls/flight/aileron-trim', 0); setprop('/controls/flight/rudder-trim', 0);")),
        _ => None,
    }
}
/// Switches everything off.
pub fn stop_script(set: &str) -> Option<(&'static str, &'static str)> {
    match set {
        "c172p" => Some(("c172p", "switches_save_state(); set_fuel();")), "dr400-dauphin" => Some(("dr400", "Autostop();")),
        "pc6jsb" => Some(("pc6", "engine.shutdown();")),
        // Covers, chocks and ropes come off again: nobody here can walk around the aircraft.
        "dhc6jsb" => Some(("dhc6", "Shutdown(); controls.removeTiedowns(); setprop('/controls/lighting/beacon-light', 0); setprop('/controls/lighting/strobe-light', 0); setprop('/controls/flight/elevator-trim', 0); setprop('/controls/flight/aileron-trim', 0); setprop('/controls/flight/rudder-trim', 0);")),
        _ => None,
    }
}
/// Seconds the electrics and pumps need before an aircraft can be put in the air with its engines turning.
pub fn wake(set: &str) -> f64 { match set { "dhc6jsb" => 5.0, "pc6jsb" => 1.0, _ => 0.3 } }
/// JSBSim's own trim gets no power from a turbine and leaves the Cessna slow, so these aircraft find their level flight by flying.
pub fn settles(set: &str) -> bool { matches!(set, "dhc6jsb" | "c172p" | "pc6jsb") }
/// Where an aircraft works out the mixture for the most power.
pub fn best_mixture(set: &str) -> Option<&'static str> { (set == "c172p").then_some("/fdm/jsbsim/engine/auto-mixture") }
/// The levers a hand moves, where rules or scripts set the real flap and brake properties from them.
pub fn flap_lever(set: &str) -> &'static str { if set == "dhc6jsb" { "/controls/flight/flaplever" } else { "/controls/flight/flaps" } }
pub fn parking_lever(set: &str) -> &'static str { if set == "dhc6jsb" { "/controls/gear/parkingbrake-lever" } else { "/controls/gear/brake-parking" } }
/// Whether the power levers go on behind idle into reverse.
pub fn reverses(set: &str) -> bool { matches!(set, "dhc6jsb" | "pc6jsb") || airliner(set) }

/// Thrust and power factor of each propeller, to bring a published flight model to its handbook figures.
pub fn tune(set: &str) -> &'static [(f64, f64)] {
    match set {
        // The model holds two engines, 160 and 180 hp. The one not in use would still windmill and drag.
        "c172p" => &[(1.0, 1.0), (0.0, 0.0)],
        _ => &[],
    }
}
