//! Carries things between the airliner's flight computer and everybody else: key strokes to it, its plan to the controllers, and a plan filed over the radio into it.
use bevy::prelude::*;
use common::{Computer, Paused, Tap, radio::{Cleared, FlightPlan}};
use fgsys::Aircraft;

pub fn link(mut aircraft: Option<NonSendMut<Aircraft>>, mut c: ResMut<Computer>, mut taps: MessageReader<Tap>, mut plan: ResMut<FlightPlan>, (time, paused, cleared): (Res<Time>, Res<Paused>, Res<Cleared>), mut done: Local<(u32, f32)>, window: Res<atc::Window>, mut dialled: Local<f64>) {
    let Some(a) = aircraft.as_mut() else { taps.clear(); return }; let have = a.computer(); if c.have != have { c.have = have } if !have && !a.wired() { taps.clear(); return }
    for Tap(k) in taps.read() { if have { a.computer_key(k) } } if paused.0 { return }
    // A new clearance: its height goes into the autopilot's window. What the pilot dials afterwards stays.
    if *dialled != window.0 { *dialled = window.0; if window.0 > 0.0 { a.dial_height(window.0) } }
    if plan.filed == 0 { done.0 = 0 }
    if plan.filed != done.0 { done.0 = plan.filed; done.1 = 0.0; let number = number(&cleared.call); a.enter(&plan.from, &cleared.runway, &plan.to, plan.cruise_ft, &number, &plan.via); return }
    done.1 += time.delta_secs(); if done.1 < 1.0 { return } done.1 = 0.0;
    let new = a.plan().map_or_else(|| FlightPlan { filed: plan.filed, ..default() }, |(from, to, cruise_ft, via)| FlightPlan { from, to, via, cruise_ft, filed: plan.filed }); if *plan != new { *plan = new }
}
/// "Scandinavian 830" as it is written in a flight plan: SAS830.
fn number(call: &str) -> String {
    let figures: String = call.chars().filter(char::is_ascii_digit).collect(); let airline = call.split(' ').next().unwrap_or("");
    let code = match airline { "Scandinavian" => "SAS", "Speedbird" => "BAW", "Swiss" => "SWR", "Austrian" => "AUA", "American" => "AAL", "Lufthansa" => "DLH", "Turkish" => "THY", "Tomjet" => "TOM", "Singapore" => "SIA", "All" => "ANA", "Airfrans" => "AFR", "Finnair" => "FIN", "Qatari" => "QTR", "Cathay" => "CPA", "Ethiopian" => "ETH", "Vietnam" => "HVN", "Emirates" => "UAE", "Qantas" => "QFA", "KLM" => "KLM", _ => "" }; if !code.is_empty() { return format!("{code}{figures}") } call.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>().to_uppercase()
}
#[cfg(test)] mod tests { #[test] fn a_flight_number_is_written_short() { assert_eq!(super::number("Scandinavian 830"), "SAS830"); assert_eq!(super::number("O-TL"), "OTL") } }
