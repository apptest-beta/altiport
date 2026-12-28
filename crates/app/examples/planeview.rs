//! Pictures of an aircraft on the ground at an open spot: `node scripts/q.mjs run app planeview <aircraft> [names] [UTC hour]`.
//! `planeview c172p panel,side 19.5` draws the views whose names contain "panel" or "side", in the evening; `all` draws every view.
use bevy::prelude::*;
use common::{shot::Snap, *};
use fgsys::Aircraft;
use planeview::Hangar;

/// A level field in the Isere valley.
const PLACE: (f64, f64, f64) = (45.60, 6.33, 330.0);
struct Flat;
impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (PLACE.2, [0.0, 0.0, 1.0]) } }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); let kind = sim::aircraft(args.first().map_or("c172p", |a| a)); let only = args.get(1).filter(|o| *o != "all").cloned().unwrap_or_default();
    let hour: Option<f64> = args.get(2).and_then(|h| h.parse().ok()); let tag = hour.map_or(String::new(), |h| format!("-{h}"));
    let mut app = shot::app(1920, 1200);
    app.add_plugins((sky::SkyPlugin, planeview::PlaneViewPlugin)).insert_resource(Clock(sim::Clock { year: 2026, month: 7, day: 14, hours: hour.unwrap_or(8.0) }));
    let mut a = Aircraft::load(&sim::root().join(kind.dir), kind.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.place(&sim::Placement { lat: PLACE.0, lon: PLACE.1, alt_m: PLACE.2, heading: 60.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.6 }).unwrap();
    if hour.is_some_and(|h| !(5.0..19.0).contains(&h)) { for (p, v) in [("landing-lights", 1.0), ("nav-lights", 1.0), ("instruments-norm", 0.8), ("radio-norm", 0.8), ("gps-norm", 0.8)] { a.props.node(&format!("/controls/lighting/{p}")).set(v) } }
    app.insert_non_send(a).add_systems(Startup, ground).add_systems(Update, fly.in_set(Frame::Fly)).add_systems(Update, stand.in_set(Frame::Camera)).init_resource::<Spot>();
    app.world_mut().resource_mut::<NextState<Stage>>().set(Stage::Flying);
    let pilot = { let a = app.world().non_send::<Aircraft>(); a.views().first().map(|v| v.eye).unwrap_or_default() };
    let p = |x: f64, y: f64, z: f64| pilot + bevy::math::DVec3::new(x, y, z);
    // Where the eye is in body axes, where it looks (right and up in degrees), and how tall the picture is.
    let views = [
        ("side", bevy::math::DVec3::new(-9.0, 0.6, -5.0), 121.0, -4.0, 42.0, false), ("front", bevy::math::DVec3::new(4.5, 0.3, -7.0), 213.0, 0.0, 45.0, false),
        ("tail", bevy::math::DVec3::new(6.0, 2.2, 11.0), -33.0, -12.0, 42.0, false), ("nose", bevy::math::DVec3::new(-2.6, 0.3, -3.6), 130.0, -5.0, 45.0, false),
        ("pilot", p(0.0, 0.0, 0.0), 6.0, -14.0, 62.0, true), ("panel", p(0.05, -0.05, -0.12), 8.0, -26.0, 38.0, true), ("radios", p(0.12, -0.05, -0.15), 32.0, -30.0, 30.0, true),
        ("cabin", p(0.1, 0.05, 0.1), 150.0, -20.0, 70.0, true), ("gauges", p(0.0, -0.08, -0.25), 2.0, -24.0, 22.0, true),
    ];
    let snaps = views.into_iter().filter(|v| only.is_empty() || only.split(',').any(|o| v.0.contains(o))).map(|(name, at, right, up, fov, inside)| {
        Snap::new(format!("planeview/{}-{name}{tag}", kind.id), move |w| *w.resource_mut::<Spot>() = Spot { at, right, up, fov, inside, cut: true }).when(|w| w.non_send::<Hangar>().settled()).within(90).settle(45)
    }).collect();
    shot::run(app, snaps);
}
#[derive(Resource, Default)] struct Spot { at: bevy::math::DVec3, right: f64, up: f64, fov: f32, inside: bool, cut: bool }
fn fly(spot: Res<Spot>, time: Res<Time>, air: Res<Air>, clock: Res<Clock>, mut flight: ResMut<Flight>, mut a: NonSendMut<Aircraft>) {
    a.update(&sim::Pilot { inside: spot.inside, ..default() }, &air, &clock, time.delta_secs_f64()); flight.0.clone_from(a.flight());
}
fn stand(mut spot: ResMut<Spot>, flight: Res<Flight>, mut eye: ResMut<Eye>) {
    use bevy::math::DQuat;
    let turn = DQuat::from_rotation_y(-spot.right.to_radians()) * DQuat::from_rotation_x(spot.up.to_radians());
    let cut = std::mem::take(&mut spot.cut);
    *eye = Eye { pos: flight.pos + flight.rot * spot.at, rot: flight.rot * turn, fov: spot.fov, inside: spot.inside, cut: cut || eye.cut };
}
fn ground(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    // Concrete.
    commands.spawn((MapPos(geo::to_map(PLACE.0, PLACE.1, PLACE.2)), Mesh3d(meshes.add(Cylinder::new(3000.0, 0.02))), MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::srgb(0.52, 0.51, 0.49), perceptual_roughness: 0.95, ..default() })), Transform::from_rotation(geo::attitude(PLACE.0, PLACE.1, 0.0, 0.0, 0.0).as_quat())));
}
