//! Runs a FlightGear aircraft: its settings, systems, rules and scripts, wired to the JSBSim flight model.
pub mod command;
pub mod expr;
pub mod rules;
pub mod switches;
pub mod wire;
mod aircraft;
pub use aircraft::Aircraft;
