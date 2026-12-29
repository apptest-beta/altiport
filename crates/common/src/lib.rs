//! What the graphical parts of Altiport share: the order of a frame, the camera, the moving zero point, weather, settings and messages.
//! docs/PLAN.md says which part writes what.
pub mod shot;
pub mod liner;
pub mod radio;
pub mod replay;
pub use replay::{Replay, Track};
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::{Hdr, RenderTarget},
    core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass},
    image::{ImageAddressMode, ImageSamplerDescriptor},
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    math::{DQuat, DVec3},
    prelude::*,
    render::view::NoIndirectDrawing,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub use {geo, sim, sim::{Autopilot, Command, Light, Placement}, world};

#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage { #[default] Menu, Loading, Flying }

/// The order of one frame, in `Update`. Put every system in one of these.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Frame {
    /// Devices, menus and cockpit clicks write [`Pilot`] and send [`Do`].
    Input,
    /// The aircraft moves; [`Flight`] is new after this.
    Fly,
    /// The camera follows: [`Eye`] and any moving [`MapPos`] get their new values.
    Camera,
    /// `common` steps the zero point and turns [`Eye`] and [`MapPos`] into transforms.
    Place,
    /// Everything that depends on where the camera is now: ground detail, gauges, sky, sound.
    View,
    /// Panels and read-outs.
    Interface,
}

// The plain types of the `sim` crate, as engine resources.
#[derive(Resource, Deref, DerefMut, Default, Clone)] pub struct Flight(pub sim::Flight);
#[derive(Resource, Deref, DerefMut, Default, Clone)] pub struct Pilot(pub sim::Pilot);
#[derive(Resource, Deref, DerefMut, Default, Clone)] pub struct Air(pub sim::Air);
#[derive(Resource, Deref, DerefMut, Default, Clone)] pub struct Clock(pub sim::Clock);
/// Asks the aircraft to do something: `commands.write(Do(Command::Flaps(1)))`.
#[derive(Message, Clone, Copy, Debug)] pub struct Do(pub Command);
/// The tug at the player's nose wheel, if there is one. `scenery` writes it, the flight model feels it.
#[derive(Resource, Default, Clone, Copy, Debug)] pub struct Towed(pub Option<sim::Tow>);
/// The real ground and everything on it.
#[derive(Resource, Deref, Clone)] pub struct Land(pub world::World);

/// Another aircraft near the player: its middle, where it goes, and how hard its engines work, 0 to 1. `awake`: somebody is on board and the engines run.
#[derive(Clone, Copy, Debug)] pub struct Other { pub id: u32, pub pos: DVec3, pub vel: DVec3, pub rot: DQuat, pub power: f32, pub on_ground: bool, pub awake: bool }
/// A stretch of the two whirls that an airliner's wings leave behind; `whirl` is how strong they were, in m²/s.
#[derive(Clone, Copy, Debug)] pub struct Wake { pub at: DVec3, pub dir: DVec3, pub age: f64, pub whirl: f64 }
impl Wake { /// Seconds until nothing is left of it.
    pub const LIFE: f64 = 120.0; }
/// Written by `scenery`, for the ears, the map and the air.
#[derive(Resource, Default)] pub struct Traffic { pub planes: Vec<Other>, pub wakes: Vec<Wake> }
/// What wheels throw up, and what a burning engine leaves behind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Dust { Rubber, Dirt, Snow, Water, Soot, Flame }
#[derive(Message, Clone, Copy, Debug)] pub struct Puff { pub at: DVec3, pub vel: Vec3, pub kind: Dust, /// 1 for an airliner's wheels.
    pub size: f32 }

/// While this is there, nothing is written over the picture: for films.
#[derive(Resource)] pub struct Bare;
/// The simulation is frozen; the camera and menus still work.
#[derive(Resource, Default)] pub struct Paused(pub bool);
/// The airliner's flight computer: whether its page is open, whether this aircraft has one at all, and the live picture of its screen. `ui` opens it, `planeview` gives the picture.
#[derive(Resource, Default)] pub struct Computer { pub open: bool, pub have: bool, pub glass: Option<Handle<Image>>, /// The free camera is out, whose keys mean other things.
    pub away: bool }
/// One of its keys was pressed, by the names `fgsys::Aircraft::computer_key` knows.
#[derive(Message, Clone, Debug)] pub struct Tap(pub String);

/// Rendering's zero point in the map frame. It steps along with the camera so that numbers near the eye stay small.
#[derive(Resource, Default)] pub struct Origin(pub DVec3);
impl Origin {
    pub fn render(&self, map: DVec3) -> Vec3 { (map - self.0).as_vec3() }
    pub fn map(&self, render: Vec3) -> DVec3 { self.0 + render.as_dvec3() }
}
/// The map frame's zero has moved, because the camera went far from it. Everything with a [`MapPos`], and [`Eye`] and [`Flight`], has been turned already;
/// whoever keeps other places in the map frame turns them on hearing this, or forgets them.
#[derive(Event, Clone, Copy, Debug)] pub struct Moved { pub turn: geo::Turn, /// What the camera's place has lost.
    pub eye: DVec3 }
/// Beyond the first distance from the zero the frame moves as soon as nobody sees the ground from close by, beyond the second in any case. "Up" is off by a degree for every 111 km.
const NEAR_HOME: f64 = 90_000.0; const FAR_FROM_HOME: f64 = 170_000.0;
fn follow_home(world: &mut World) {
    let eye = world.resource::<Eye>().pos; let away = eye.x.hypot(eye.z); let flying = *world.resource::<State<Stage>>().get() == Stage::Flying;
    if away < NEAR_HOME || flying && away < FAR_FROM_HOME && world.resource::<Flight>().agl_ft < 7_000.0 || !eye.is_finite() { return }
    let (lat, lon, _) = geo::from_map(eye); move_home(world, lat, lon)
}
/// Moves the zero of the map frame and everything in it. Nothing should be seen of it.
pub fn move_home(world: &mut World, lat: f64, lon: f64) {
    let eye = world.resource::<Eye>().pos; let turn = geo::rehome(lat, lon);
    { let mut e = world.resource_mut::<Eye>(); e.pos = turn.point(eye); e.rot = turn.rot * e.rot; e.cut = true }
    { let mut f = world.resource_mut::<Flight>(); f.pos = turn.point(f.pos); f.rot = turn.rot * f.rot; f.vel = turn.rot * f.vel }
    let r = turn.rot.as_quat(); for (mut p, mut t) in world.query::<(&mut MapPos, &mut Transform)>().iter_mut(world) { p.0 = turn.point(p.0); t.rotation = r * t.rotation }
    let new = world.resource::<Eye>().pos; info!("the map now begins at {lat:.3} {lon:.3}"); world.trigger(Moved { turn, eye: eye - new });
}
/// Where an entity stands on the map. Change this, never `Transform::translation`; rotation and scale stay yours.
#[derive(Component, Clone, Copy, Default, Debug)] #[require(Transform, Visibility)] #[component(on_insert = stand)] pub struct MapPos(pub DVec3);
/// Things often appear after the frame's placing is over; this puts them where they belong before they are first drawn.
fn stand(mut world: DeferredWorld, new: HookContext) {
    let (Some(at), Some(origin)) = (world.get::<MapPos>(new.entity).copied(), world.get_resource::<Origin>()) else { return }; let here = origin.render(at.0);
    if let Some(mut t) = world.get_mut::<Transform>(new.entity) { t.translation = here }
}

/// On things that stay when the map frame moves: the ground, the aircraft, the gates of a landing. Give it together with [`MapPos`].
#[derive(Component, Default)] pub struct Steady;
/// The camera that draws the game. `common` makes it; other parts add their own effects to it when it appears.
#[derive(Component)] pub struct MainCamera;
/// The layer of things that wet ground mirrors. They are on the ordinary one as well.
pub const MIRRORED: usize = 1;
pub fn mirrored() -> bevy::camera::visibility::RenderLayers { bevy::camera::visibility::RenderLayers::from_layers(&[0, MIRRORED]) }
/// An airfield seen from above, while a place to start is chosen on it: what is in the middle, from how many metres, looking which way and how steeply down.
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Above { pub lat: f64, pub lon: f64, pub away: f64, pub turn: f64, pub tilt: f64 }
impl Above {
    /// Moves the ground with the mouse, by so many units of a picture so many units high.
    pub fn drag(&mut self, by: Vec2, high: f32) {
        let k = 2.0 * (Self::VIEW.to_radians() * 0.5).tan() * self.away / high.max(1.0) as f64; let (right, on) = (-by.x as f64 * k, by.y as f64 * k / self.tilt.to_radians().sin());
        let (lat, lon) = geo::offset(self.lat, self.lon, self.turn + 90.0, right); (self.lat, self.lon) = geo::offset(lat, lon, self.turn, on);
    }
    /// Closer by so many clicks of the wheel, or further off.
    pub fn near(&mut self, clicks: f64) { self.away = (self.away * 0.86f64.powf(clicks)).clamp(150.0, 9_000.0) }
    pub fn swing(&mut self, by: Vec2) { self.turn = (self.turn - by.x as f64 * 0.25).rem_euclid(360.0); self.tilt = (self.tilt + by.y as f64 * 0.2).clamp(20.0, 88.0) }
    /// Degrees from the top of that picture to its bottom.
    pub const VIEW: f64 = 45.0;
}
/// Set while the menu shows an airfield like that. The interface writes it, the camera reads it.
#[derive(Resource, Default, Clone, Debug)] pub struct Overlook(pub Option<Above>);
/// Where the camera is and looks. `pilot` writes it in [`Frame::Camera`].
#[derive(Resource, Clone, Debug)]
pub struct Eye { pub pos: DVec3, /// Camera axes (x right, y up, z back) into the map frame.
    pub rot: DQuat, /// Height of the picture in degrees.
    pub fov: f32, /// Looking from inside the aircraft.
    pub inside: bool, /// Set for the one frame in which the view jumps, so that effects forget the last picture.
    pub cut: bool }
impl Default for Eye { fn default() -> Self { Self { pos: DVec3::ZERO, rot: DQuat::IDENTITY, fov: 50.0, inside: false, cut: true } } }

/// What to fly and where to start. The menu fills it in; entering [`Stage::Loading`] acts on it.
#[derive(Resource, Clone, Debug)]
pub struct Setup { /// An id from [`sim::AIRCRAFT`].
    pub aircraft: String, pub livery: Option<String>, pub start: Start, /// Share of full tanks.
    pub fuel: f64, /// Everything switched off, so the pilot starts the engine.
    pub cold: bool }
#[derive(Clone, Debug)]
pub enum Start { Runway { airport: String, runway: String }, Stand { airport: String, stand: usize }, Final { airport: String, runway: String, nm: f64 }, Air { lat: f64, lon: f64, alt_ft: f64, heading: f64, kt: f64 } }
impl Default for Setup { fn default() -> Self { let (airport, runway) = match geo::here() { geo::Country::France => ("LFLJ", "04"), geo::Country::Netherlands => ("EHAM", "24") }; Self { aircraft: "c172p".into(), livery: None, start: Start::Runway { airport: airport.into(), runway: runway.into() }, fuel: 0.6, cold: false } } }

/// How far each part is with getting ready. The flight starts when every part has reported 1.
#[derive(Resource, Default)] pub struct Loading(pub BTreeMap<&'static str, (f32, String)>);
impl Loading {
    pub const PARTS: [&'static str; 4] = ["aircraft", "terrain", "scenery", "sky"];
    pub fn begin(&mut self) { self.0 = Self::PARTS.map(|p| (p, (0.0, String::new()))).into() }
    /// Call every frame of [`Stage::Loading`] until 1, with a few words on what is happening.
    pub fn report(&mut self, part: &'static str, done: f32, note: impl Into<String>) { self.0.insert(part, (done.clamp(0.0, 1.0), note.into())); }
    pub fn fraction(&self) -> f32 { if self.0.is_empty() { 0.0 } else { self.0.values().map(|v| v.0).sum::<f32>() / self.0.len() as f32 } }
    pub fn done(&self) -> bool { !self.0.is_empty() && self.0.values().all(|v| v.0 >= 1.0) }
}

/// The weather the player chose. `sky` turns it into clouds, light and [`Air`].
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub name: String,
    /// Direction the wind comes from, true degrees, at mountain-top height.
    pub wind_from: f32, pub wind_kt: f32, pub gust_kt: f32,
    /// 0 to 1.
    pub turbulence: f32, pub humidity: f32, pub rain: f32, pub snowfall: f32, pub lightning: f32,
    pub layers: Vec<Layer>,
    pub visibility_km: f32,
    /// At sea level.
    pub temperature_c: f32, pub qnh_hpa: f32,
    /// Snow lies above this height.
    pub snow_line_m: f32,
    /// Fog fills the valleys up to this height above sea level; 0 for none.
    pub fog_top_m: f32,
    /// Water left on the ground by a shower that has passed, 0 to 1.
    #[serde(default)] pub puddles: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] pub struct Layer { pub kind: Cloud, pub base_m: f32, pub top_m: f32, /// Share of the sky, 0 to 1.
    pub cover: f32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)] pub enum Cloud { Cumulus, Stratus, Storm, Cirrus }
impl Weather {
    /// The choices for where the map frame begins.
    pub fn presets() -> Vec<Self> { let (lat, lon) = geo::home(); Self::presets_at(lat, lon) }
    pub fn presets_at(lat: f64, lon: f64) -> Vec<Self> {
        let base = Self { name: "Clear".into(), wind_from: 290.0, wind_kt: 4.0, gust_kt: 0.0, turbulence: 0.05, humidity: 0.35, rain: 0.0, snowfall: 0.0, lightning: 0.0, layers: vec![], visibility_km: 150.0, temperature_c: 22.0, qnh_hpa: 1021.0, snow_line_m: 3000.0, fog_top_m: 0.0, puddles: 0.0 };
        let layer = |kind, base_m, top_m, cover| Layer { kind, base_m, top_m, cover };
        let mut all = vec![
            base.clone(),
            Self { name: "Fair-weather cumulus".into(), wind_kt: 8.0, gust_kt: 4.0, turbulence: 0.2, humidity: 0.5, layers: vec![layer(Cloud::Cumulus, 2900.0, 3900.0, 0.35), layer(Cloud::Cirrus, 9000.0, 9600.0, 0.3)], visibility_km: 110.0, ..base.clone() },
            Self { name: "Sea of fog".into(), wind_kt: 2.0, humidity: 0.95, temperature_c: 6.0, qnh_hpa: 1031.0, snow_line_m: 1900.0, fog_top_m: 1050.0, visibility_km: 110.0, ..base.clone() },
            Self { name: "Broken cloud".into(), wind_from: 240.0, wind_kt: 16.0, gust_kt: 8.0, turbulence: 0.35, humidity: 0.7, layers: vec![layer(Cloud::Cumulus, 2300.0, 3800.0, 0.65), layer(Cloud::Stratus, 5200.0, 5700.0, 0.4)], visibility_km: 35.0, temperature_c: 16.0, qnh_hpa: 1009.0, snow_line_m: 2600.0, ..base.clone() },
            Self { name: "Föhn wind".into(), wind_from: 165.0, wind_kt: 34.0, gust_kt: 18.0, turbulence: 0.7, humidity: 0.3, layers: vec![layer(Cloud::Stratus, 4600.0, 5400.0, 0.35), layer(Cloud::Cirrus, 8800.0, 9500.0, 0.5)], visibility_km: 130.0, temperature_c: 24.0, qnh_hpa: 1002.0, ..base.clone() },
            Self { name: "Winter snow".into(), wind_from: 320.0, wind_kt: 12.0, gust_kt: 6.0, turbulence: 0.3, humidity: 0.95, snowfall: 0.6, layers: vec![layer(Cloud::Stratus, 1900.0, 4200.0, 0.95)], visibility_km: 5.0, temperature_c: 2.0, qnh_hpa: 1004.0, snow_line_m: 500.0, ..base.clone() },
            Self { name: "Thunderstorms".into(), wind_from: 230.0, wind_kt: 18.0, gust_kt: 20.0, turbulence: 0.8, humidity: 0.9, rain: 0.8, lightning: 0.8, layers: vec![layer(Cloud::Storm, 1900.0, 9500.0, 0.55), layer(Cloud::Stratus, 3500.0, 4300.0, 0.6)], visibility_km: 18.0, temperature_c: 23.0, qnh_hpa: 1006.0, ..base.clone() },
            Self { name: "After the rain".into(), wind_from: 280.0, wind_kt: 9.0, gust_kt: 4.0, turbulence: 0.2, humidity: 0.85, puddles: 0.8, layers: vec![layer(Cloud::Cumulus, 2500.0, 3900.0, 0.5), layer(Cloud::Cirrus, 8800.0, 9500.0, 0.4)], visibility_km: 60.0, temperature_c: 14.0, qnh_hpa: 1012.0, snow_line_m: 2700.0, ..base },
        ];
        // By the sea clouds hang lower, fog is shallow, and the strong wind is a gale, not a Föhn.
        if geo::corsica(lat, lon) { all[4].name = "Libeccio".into(); all[4].wind_from = 240.0; all[4].temperature_c = 21.0; }
        if geo::low(lat, lon) { for w in &mut all {
            for l in &mut w.layers { if l.base_m < 5000.0 { let down = (l.base_m * 0.55).min(1600.0); l.base_m -= down; if l.kind != Cloud::Storm { l.top_m -= down } } }
            match w.name.as_str() { "Sea of fog" => { w.name = "Morning mist".into(); w.fog_top_m = 60.0; w.visibility_km = 14.0 } "Föhn wind" => { w.name = "Gale from the sea".into(); w.wind_from = 255.0; w.temperature_c = 11.0; w.humidity = 0.75; w.visibility_km = 28.0; w.layers[0].cover = 0.7 } "Winter snow" => w.snow_line_m = -100.0, "Fair-weather cumulus" => w.visibility_km = 75.0, "Clear" => w.visibility_km = 90.0, _ => () }
        } }
        all
    }
    /// How wet the ground is, 0 to 1: it rains, or it has just stopped.
    pub fn standing(&self) -> f32 { (self.rain * 3.0).max(self.puddles).clamp(0.0, 1.0) }
}
impl Default for Weather { fn default() -> Self { Self::presets().remove(1) } }

/// The light right now. `sky` writes it in [`Frame::View`]. All light in the game is in real units: lux, and nits for things that glow.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Sun { /// Towards the sun, map frame.
    pub dir: Vec3, /// Degrees above the horizon.
    pub height: f32, /// Direct sunlight at the camera after air and clouds.
    pub lux: f32, /// 0 by day to 1 in full darkness; street and cabin lights go by this.
    pub night: f32, /// The camera's exposure value.
    pub ev100: f32 }
impl Default for Sun { fn default() -> Self { Self { dir: Vec3::new(0.4, 0.7, 0.5).normalize(), height: 45.0, lux: 100_000.0, night: 0.0, ev100: 14.0 } } }

/// How bright lightning makes the clouds just now, 0 to 1. `sky` writes it.
#[derive(Resource, Default)] pub struct Flash(pub f32);
/// Lightning struck so many metres away; its thunder comes later.
#[derive(Message, Clone, Copy, Debug)] pub struct Strike(pub f32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)] pub enum Quality { Low, Medium, #[default] High, Ultra }
/// The player's choices, kept in `settings.json`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub terrain: Quality, pub trees: Quality, pub clouds: Quality, pub shadows: Quality,
    /// The soft shade in corners and under things; how much wet ground mirrors.
    pub shade: Quality, pub mirrors: Quality, /// Edges that go soft with the distance from what throws the shadow.
    pub soft_shadows: bool, /// 0 to 1.
    pub sharpness: f32, /// Strong colours instead of true ones.
    pub vivid: bool, /// Lamps and the sun spread a little light in the lens.
    pub glow: bool,
    /// Share of the window's resolution that the scene is drawn at.
    pub render_scale: f32, pub fullscreen: bool, pub vsync: bool,
    /// Degrees, for the cockpit.
    pub fov: f32,
    /// 0 to 1.
    pub volume: f32, pub engine_volume: f32, pub outside_volume: f32, pub interface_volume: f32, /// Controllers, the weather broadcast and the ground crew.
    pub radio_volume: f32, /// While a flight is loading.
    pub music_volume: f32, pub head_motion: f32, pub sensitivity: f32,
    /// What moving the mouse does in flight, and whether pulling it back lifts the nose instead of pushing it away (the usual way, as with a real stick).
    pub mouse: MouseFlies, pub invert_mouse: bool,
    /// The same reversal for a gamepad's stick.
    pub invert_pitch: bool,
    /// Keeps the ball centred for pilots without pedals.
    pub auto_rudder: bool,
    /// Hard landings and collisions end the flight.
    pub damage: bool,
    /// The mixture lever follows the air by itself.
    pub auto_mixture: bool,
    pub endless_fuel: bool,
    /// Ice can form in the engine's carburettor.
    pub engine_ice: bool,
    /// Kilometres and metres in menus. Cockpit gauges are always as built.
    pub metric: bool,
    pub readouts: bool,
    /// The keys of the moment, at the edge of the picture.
    pub guide: bool,
    /// Names of places in the picture, and gates that lead down to a runway.
    pub signs: bool,
    /// Airliners that come and go at large airports.
    pub traffic: bool,
    /// How often others get into trouble: 0 never, 1 now and then, 2 often. And the same for the player's own aircraft.
    pub alarms: u8, pub faults: u8,
    /// Where the last flight began; empty for the first.
    pub airfield: String,
}
impl Default for Settings { fn default() -> Self { Self { airfield: String::new(), terrain: Quality::High, trees: Quality::High, clouds: Quality::High, shadows: Quality::High, shade: Quality::High, mirrors: Quality::High, soft_shadows: true, sharpness: 0.35, vivid: false, glow: true, render_scale: 1.0, fullscreen: false, vsync: true, fov: 58.0, volume: 0.8, engine_volume: 0.9, outside_volume: 0.8, interface_volume: 0.6, radio_volume: 0.8, music_volume: 0.7, head_motion: 0.6, sensitivity: 0.5, mouse: MouseFlies::Both, invert_mouse: true, invert_pitch: false, auto_rudder: true, damage: true, auto_mixture: true, endless_fuel: false, engine_ice: false, metric: false, readouts: false, guide: false, signs: true, traffic: true, alarms: 1, faults: 0 } } }
impl Settings {
    /// The whole picture at once, from quick to beautiful.
    pub fn picture(&mut self, q: Quality) {
        (self.terrain, self.trees, self.clouds, self.shadows, self.shade, self.mirrors) = (q, q, q, q, q, q); self.soft_shadows = q >= Quality::High; self.glow = q > Quality::Low; self.render_scale = match q { Quality::Low => 0.75, Quality::Medium => 0.9, _ => 1.0 };
    }
    pub fn help(&self) -> sim::Help { sim::Help { breaks: self.damage, burns: !self.endless_fuel, lean: self.auto_mixture, ice: self.engine_ice } }
    fn file() -> std::path::PathBuf { sim::root().join("settings.json") }
    pub fn load() -> Self { std::fs::read(Self::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    pub fn save(&self) { if let Ok(s) = serde_json::to_string_pretty(self) { let _ = std::fs::write(Self::file(), s); } }
}

/// A short notice for the pilot, shown for a few seconds.
#[derive(Message, Clone, Debug)] pub struct Notice(pub String);
/// Name and value of the cockpit control under the mouse, such as "Flaps · 10°". `planeview` writes it, `ui` draws it.
#[derive(Resource, Default)] pub struct Hover(pub Option<String>);
/// What the mouse flies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)] pub enum MouseFlies { Off, Pitch, #[default] Both }
/// Who has the mouse this frame. `ui` writes `on_ui` and `menu` (a page is open), `pilot` the rest; the cockpit takes clicks only when `on_ui` and `looking` are false.
/// `looking`: the pointer is hidden and held. `flies`: its movement goes to the stick. `free`: the pilot wants the pointer back for the switches; `asked`: wants it to steer even while parked.
/// `at`: how far the steering wheel is turned and pushed by it, right and down positive, -1 to 1.
#[derive(Resource, Default)] pub struct Mouse { pub on_ui: bool, pub menu: bool, pub looking: bool, pub flies: bool, pub free: bool, pub asked: bool, pub at: Vec2 }
/// Sounds of the interface.
#[derive(Message, Clone, Copy, Debug)] pub enum Cue { Hover, Click, Open, Close, Shutter, /// A thrust lever falls into a notch, or runs on over its fine teeth.
    Notch, Tooth }

/// Set up by [`shot`]: draw into this picture instead of a window.
#[derive(Resource, Clone)] pub struct Canvas(pub Handle<Image>);

/// The engine's own plugins, set up the same way for the game and for pictures without a window.
/// The engine's own stopwatch mixes up its open entries when several drawing steps run at once (`swap_remove` in its `close_span`), and then leaves a count of corners and
/// pixels open, which the graphics card's checks answer by ending the program. Nobody reads those counts, so they are not offered.
pub fn renderer() -> bevy::render::RenderPlugin {
    use bevy::render::settings::{WgpuFeatures, WgpuSettings}; bevy::render::RenderPlugin { render_creation: WgpuSettings { disabled_features: Some(WgpuFeatures::PIPELINE_STATISTICS_QUERY), ..default() }.into(), ..default() }
}
pub fn engine() -> bevy::app::PluginGroupBuilder {
    // Ground and cockpit are mostly seen at a slant, where only anisotropic filtering keeps textures sharp.
    let sampler = ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, anisotropy_clamp: 16, ..ImageSamplerDescriptor::linear() };
    DefaultPlugins.set(AssetPlugin { file_path: sim::root().join("assets").to_string_lossy().into_owned(), ..default() }).set(ImagePlugin { default_sampler: sampler }).set(renderer())
        // `pilot` reads devices itself, joysticks and pedals included.
        .disable::<bevy::gilrs::GilrsPlugin>()
}

pub struct CommonPlugin;
impl Plugin for CommonPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<Stage>().init_resource::<Flight>().init_resource::<Pilot>().init_resource::<Air>().init_resource::<Clock>().init_resource::<Paused>().init_resource::<Origin>().init_resource::<Eye>().init_resource::<Overlook>().init_resource::<Setup>().init_resource::<Loading>()
            .init_resource::<Weather>().init_resource::<Sun>().init_resource::<Hover>().init_resource::<Mouse>().init_resource::<Flash>().insert_resource(Settings::load())
            .add_message::<Do>().add_message::<Notice>().add_message::<Cue>().add_message::<Strike>().add_message::<Puff>().init_resource::<Traffic>()
            .add_message::<radio::Say>().add_message::<radio::Ask>().add_message::<radio::Typed>().add_message::<Tap>().init_resource::<Computer>().init_resource::<Towed>().init_resource::<Replay>().add_systems(OnEnter(Stage::Loading), |mut r: ResMut<Replay>| r.renew()).init_resource::<radio::Radio>().init_resource::<radio::FlightPlan>().init_resource::<radio::Movements>().init_resource::<radio::Duty>().add_message::<radio::Order>().init_resource::<radio::Cleared>().init_resource::<radio::Handling>().add_systems(OnEnter(Stage::Loading), radio::hush).add_systems(Update, radio::note.in_set(Frame::Interface))
            .configure_sets(Update, (Frame::Input, Frame::Fly, Frame::Camera, Frame::Place, Frame::View, Frame::Interface).chain())
            .add_systems(First, follow_home).add_systems(Startup, make_camera).add_systems(Update, place.in_set(Frame::Place)).add_systems(Last, settle_eye);
    }
}
fn make_camera(mut commands: Commands, canvas: Option<Res<Canvas>>) {
    // Left to itself the engine has the graphics card sort the drawing lists, one small job for every material in every view. Each piece of ground has a photo and so a
    // material of its own: that took 60 ms a frame. (PbrPlugin::use_gpu_instance_buffer_builder = false is no way out: nothing solid is drawn then.)
    let mut c = commands.spawn((MainCamera, Camera3d::default(), NoIndirectDrawing, Hdr, Msaa::Off, TemporalAntiAliasing::default(), DepthPrepass, NormalPrepass, MotionVectorPrepass, Projection::Perspective(PerspectiveProjection { near: 0.05, far: 400_000.0, ..default() })));
    if let Some(canvas) = canvas { c.insert(RenderTarget::Image(canvas.0.clone().into())); }
}
fn place(eye: Res<Eye>, mut origin: ResMut<Origin>, mut camera: Query<(&mut Transform, &mut Projection, Option<&mut TemporalAntiAliasing>), With<MainCamera>>, mut things: ParamSet<(Query<(&MapPos, &mut Transform), Without<MainCamera>>, Query<(&MapPos, &mut Transform), (Without<MainCamera>, Changed<MapPos>)>)>) {
    if eye.pos.distance_squared(origin.0) > 512.0 * 512.0 {
        origin.0 = eye.pos.round();
        for (at, mut t) in &mut things.p0() { t.translation = origin.render(at.0) }
    } else { for (at, mut t) in &mut things.p1() { t.translation = origin.render(at.0) } }
    for (mut t, mut p, taa) in &mut camera {
        t.translation = origin.render(eye.pos); t.rotation = eye.rot.as_quat();
        if let Projection::Perspective(p) = p.bypass_change_detection() { p.fov = eye.fov.to_radians() }
        p.set_changed();
        if let (true, Some(mut taa)) = (eye.cut, taa) { taa.reset = true }
    }
}
/// The jump lasts one frame. It is cleared at the very end, after everything that draws has seen it.
pub(crate) fn settle_eye(mut eye: ResMut<Eye>) { if eye.cut { eye.cut = false } }

#[cfg(test)]
mod tests {
    use super::*;
    /// Scenery appears after the frame's placing is over; without this it is drawn once at the zero point, in the air beside the aircraft.
    #[test] fn a_new_thing_stands_in_its_place_at_once() {
        let mut world = World::new(); world.insert_resource(Origin(DVec3::new(1000.0, 2000.0, -500.0)));
        let e = world.spawn(MapPos(DVec3::new(1010.0, 500.0, -480.0))).id();
        assert_eq!(world.get::<Transform>(e).unwrap().translation, Vec3::new(10.0, -1500.0, 20.0));
    }
}
