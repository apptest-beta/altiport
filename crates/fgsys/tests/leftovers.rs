//! Every flight begins in a whole aircraft, whatever the last one did.
use fgsys::Aircraft;
use sim::{Air, Clock, Pilot, Placement};
struct Wheels(world::World);
impl fdm::Ground for Wheels { fn sample(&self, lat: f64, lon: f64) -> (f64, [f64; 3]) { let s = self.0.ground(lat, lon); (s.height, s.normal) } }
/// Courchevel, whose runway climbs under the wheels: the Cessna's nose wheel used to break there from the second flight on.
fn again(id: &str) {
    let land = world::World::open(&sim::cache(), true); let a = world::airports().iter().find(|x| x.icao == "LFLJ").unwrap(); let (lat, lon, heading) = world::runway_start(a, "04").unwrap();
    land.prepare(lat, lon, 3000.0, &|_| ()).unwrap();
    let m = sim::aircraft(id); let mut p = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Wheels(land.clone()))).unwrap();
    let runway = Placement { lat, lon, alt_m: land.ground(lat, lon).height, heading, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.6 };
    let sky = Placement { lat: 45.83, lon: 6.21, alt_m: 1400.0, heading: 160.0, airspeed_kt: 100.0, on_ground: false, ..runway };
    let mut pitch = None;
    for (name, at) in [("first", runway), ("again", runway), ("air", sky), ("after the air", runway), ("cold", Placement { engines_running: false, ..runway })] {
        p.place(&at).unwrap();
        let air = Air { sea_level_c: if name == "again" { 2.0 } else { 15.0 }, ..Default::default() }; for _ in 0..90 { p.update(&Pilot::default(), &air, &Clock::default(), 1.0 / 60.0) }
        let f = p.flight(); println!("@@ {id} {name}: {:?}, running {}, pitch {:.1}, bank {:.1}", f.crashed, f.engines[0].running, f.pitch, f.roll);
        assert_eq!(f.crashed, None, "{id}, {name}"); assert_eq!(f.engines[0].running, at.engines_running, "{id}, {name}: engine");
        if at.on_ground { let first = *pitch.get_or_insert(f.pitch); assert!((f.pitch - first).abs() < 1.5 && f.roll.abs() < 2.0, "{id}, {name}: it stands at {:.1} and not {first:.1}", f.pitch) }
        assert!(p.props.find("/fdm/jsbsim/damage/repairing").is_none_or(|n| !n.bool()), "{id}, {name}: it can no longer break");
    }
}
#[test] fn cessna_again() { again("c172p") }
#[test] fn robin_again() { again("dr400") }
#[test] fn otter_again() { again("dhc6") }
#[test] fn porter_again() { again("pc6") }
