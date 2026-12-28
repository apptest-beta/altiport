//! Tries the replay and its videos in the real game with its window hidden: flies, watches it again, saves ten seconds, flies on. `USERPROFILE` decides where the video goes.
use bevy::prelude::*;
use common::*;

#[derive(Resource)] struct Trial { step: u8, since: f32, was: (f64, f64), first: bool }
pub fn add(app: &mut App) { app.insert_resource(Trial { step: 0, since: 0.0, was: (0.0, 0.0), first: true }).add_systems(Last, go); }
fn go(world: &mut World) {
    let mut t = world.remove_resource::<Trial>().unwrap(); let now = world.resource::<Time<Real>>().elapsed_secs(); let stage = *world.resource::<State<Stage>>().get(); let r = world.resource::<Replay>().clone();
    let notices: Vec<String> = world.resource_mut::<Messages<Notice>>().drain().map(|n| n.0).collect(); for n in &notices { println!("TRIAL says: {n}") }
    let next = |t: &mut Trial, what: &str| { println!("TRIAL {:.1} s: {what}, replay at {:.2} of {:.2} to {:.2}", now, r.at, r.from, r.end); t.step += 1; t.since = now }; let place = |w: &World| { let f = w.resource::<Flight>(); (f.lat, f.lon) }; let act = |w: &mut World, a: ui::Act| w.resource_mut::<ui::Acts>().0.push(a);
    match t.step {
        0 if now > 3.0 => { world.resource_mut::<Setup>().start = Start::Air { lat: 45.86, lon: 6.35, alt_ft: 9_500.0, heading: 100.0, kt: 100.0 }; world.resource_mut::<NextState<Stage>>().set(Stage::Loading); next(&mut t, "loading") }
        1 if stage == Stage::Flying && r.end > 20.0 => { t.was = place(world); act(world, ui::Act::Replay); next(&mut t, "watching") }
        2 if now - t.since > 3.0 => { act(world, ui::Act::Film(10.0)); next(&mut t, "saving") }
        3 if !r.saving && now - t.since > 2.0 && !world.contains_resource::<Bare>() && notices.iter().any(|n| n.contains("ideo")) => { act(world, ui::Act::EndReplay); next(&mut t, "back to the flight") }
        4 if now - t.since > 3.0 => { let p = place(world); println!("TRIAL {:.0} m from where it was left, paused {}", geo::distance_bearing(t.was, p).0, world.resource::<Paused>().0); next(&mut t, "done"); world.write_message(AppExit::Success); }
        _ => if now > 420.0 && t.first { t.first = false; println!("TRIAL late in step {}, saving {}", t.step, r.saving); world.write_message(AppExit::error()); }
    }
    world.insert_resource(t);
}
