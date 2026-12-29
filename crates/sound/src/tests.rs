//! Plays the real recordings into memory instead of a loudspeaker.
use super::*;
use kira::backend::Renderer;
use std::sync::Mutex;

const RATE: u32 = 44100;
#[derive(Default)] struct Memory(Mutex<Option<Renderer>>);
impl Backend for Memory {
    type Settings = (); type Error = ();
    fn setup(_: (), _: usize) -> Result<(Self, u32), ()> { Ok((Self::default(), RATE)) }
    fn start(&mut self, renderer: Renderer) -> Result<(), ()> { *self.0.lock().unwrap() = Some(renderer); Ok(()) }
}
struct Nothing;
impl Backend for Nothing {
    type Settings = (); type Error = ();
    fn setup(_: (), _: usize) -> Result<(Self, u32), ()> { Err(()) }
    fn start(&mut self, _: Renderer) -> Result<(), ()> { Err(()) }
}
struct Rig { others: Vec<Other>, player: Player<Memory>, props: Props, flight: sim::Flight, eye: Eye, settings: Settings, flying: bool, loading: bool, paused: bool }
impl Rig {
    /// A Cessna with its engine running, seen from its seat.
    fn new() -> Self {
        let dir = sim::root().join("assets-src/aircraft/c172p"); let props = Props::new();
        let paths = Paths { aircraft: dir.clone(), name: "c172p".into(), shared: sim::root().join("assets-src/fgdata") };
        for (k, v) in [("/engines/active-engine/rpm", 2300.0), ("/engines/engine[0]/rpm", 2300.0), ("/velocities/airspeed-kt", 100.0), ("/sim/model/c172p/sound/volume-ramp-engine-start", 1.0), ("/position/altitude-ft", 5000.0), ("/sim/model/c172p/sound/volume-boost-doors", 1.0), ("/sim/model/c172p/sound/volume-boost-left-door", 1.0), ("/sim/model/c172p/sound/volume-boost-right-door", 1.0)] { props.set(k, v) }
        for k in ["/engines/active-engine/running", "/engines/engine[0]/running", "/sim/current-view/internal"] { props.node(k).set_bool(true) }
        let mut player = Player::new().unwrap(); player.board(&props, &dir.join("c172-sound.xml"), &paths); player.shelf.wait();
        Self { others: vec![], player, props, flight: sim::Flight::default(), eye: Eye { pos: DVec3::new(-0.3, 0.7, 0.4), inside: true, cut: false, ..default() }, settings: Settings { volume: 1.0, engine_volume: 1.0, outside_volume: 1.0, interface_volume: 1.0, ..default() }, flying: true, loading: false, paused: false }
    }
    /// Left and right loudness, and the share of high tones, over the last half of `seconds`.
    fn listen(&mut self, seconds: f64) -> (f64, f64, f64) {
        let (dt, n) = (0.02, (seconds / 0.02) as usize); let mut out = vec![];
        for i in 0..n {
            self.player.hear(&Scene { others: &self.others, flying: self.flying, loading: self.loading, paused: self.paused, flight: &self.flight, eye: &self.eye, settings: &self.settings, strikes: &[], replay: &Replay::default() }, dt);
            let mut block = vec![0.0f32; (RATE as f64 * dt) as usize * 2];
            { let mut r = self.player.mixer.manager.backend_mut().0.lock().unwrap(); let r = r.as_mut().unwrap(); r.on_start_processing(); r.process(&mut block, 2) }
            if i >= n / 2 { out.extend(block) }
        }
        let rms = |v: &mut dyn Iterator<Item = f32>| { let (mut s, mut n) = (0.0f64, 0.0f64); for x in v { s += (x as f64).powi(2); n += 1.0 } (s / n).sqrt() };
        assert!(out.iter().all(|x| x.is_finite()));
        let (l, r) = (rms(&mut out.iter().step_by(2).copied()), rms(&mut out.iter().skip(1).step_by(2).copied()));
        let steps = rms(&mut out.windows(3).step_by(2).map(|w| w[2] - w[0]));
        (l, r, steps / l.max(1e-9))
    }
}

#[test] fn silent_without_a_device() { assert!(Player::<Nothing>::new().is_none()) }
#[test] fn every_cessna_sound_is_understood() {
    let r = Rig::new(); assert!(r.player.voices.len() >= 95, "{}", r.player.voices.len());
    for v in &r.player.voices { assert!(r.player.shelf.get(&v.effect.file).is_some(), "{} cannot be played", v.effect.file.display()) }
}
#[test] fn the_engine_is_heard_and_follows_volume_pause_and_stage() {
    let mut r = Rig::new(); let (inside, _, dull) = r.listen(2.0); assert!(inside > 0.02 && inside < 0.5, "{inside}");
    // The same engine from outside is brighter (the Cessna has recordings of its own from inside, so by how much is up to them), and fades with distance.
    r.eye.inside = false; r.eye.pos = DVec3::new(0.0, 2.0, 15.0); let (near, _, bright) = r.listen(1.0); assert!(near > 0.02 && bright > dull * 1.1, "{near}: {bright} against {dull}");
    r.eye.pos = DVec3::new(0.0, 2.0, 1500.0); r.eye.cut = true; r.listen(0.1); r.eye.cut = false; let far = r.listen(1.0).0; assert!(far < near * 0.35 && far > 1e-4, "{far} against {near}");
    r.eye.pos = DVec3::new(-20.0, 0.0, 0.0); let (l, rt, _) = r.listen(1.0); assert!(rt > l * 1.3, "it is on the right: {l} {rt}");
    r.paused = true; r.listen(0.4); assert!(r.listen(0.4).0 < 1e-6, "paused");
    r.paused = false; assert!(r.listen(0.8).0 > 0.01, "and back");
    r.settings.volume = 0.0; r.listen(0.4); assert!(r.listen(0.4).0 < 1e-6, "volume at zero"); r.settings.volume = 1.0;
    r.flying = false; r.listen(0.6); assert!(r.listen(0.4).0 < 1e-6, "in the menu");
    r.player.cue(Cue::Click); assert!(r.listen(0.05).0 > 1e-4, "the menu still clicks");
}
#[test] fn music_plays_while_loading_and_dies_away() {
    for song in SONGS { assert!(own(song).is_file(), "{song}") }
    let mut r = Rig::new(); r.player.leave(); r.flying = false; r.listen(0.4); assert!(r.listen(0.4).0 < 1e-6, "silent in the menu");
    r.loading = true; r.listen(0.1); r.player.shelf.wait(); let loud = r.listen(8.0).0; println!("loading: {loud:.4}"); assert!(loud > 0.003 && loud < 0.3, "{loud}");
    r.settings.music_volume = 0.0; r.listen(0.4); assert!(r.listen(0.4).0 < 1e-6, "turned down"); r.settings.music_volume = 0.7; r.listen(0.4);
    r.loading = false; r.listen(0.4); assert!(r.listen(0.2).0 > 1e-4, "it fades"); r.listen(3.0); assert!(r.listen(0.4).0 < 1e-6, "gone"); assert!(r.player.shelf.get(&own(SONGS[0])).or(r.player.shelf.get(&own(SONGS[1]))).is_none());
}
#[test] fn a_switch_clicks_once() {
    let mut r = Rig::new(); r.settings.engine_volume = 0.0; r.settings.outside_volume = 0.0;
    let playing = |r: &Rig| r.player.voices.iter().find(|v| v.effect.name == "click-magneto-back").unwrap().playing.is_some();
    r.listen(1.0); assert!(!playing(&r));
    r.props.node("/sim/model/c172p/sound/click-magneto-back").set_bool(true); r.listen(0.1); assert!(playing(&r));
    r.listen(1.0); assert!(!playing(&r), "the switch stays on, the click does not");
}
#[test] fn an_airliner_is_heard_on_its_side_until_it_has_gone() {
    let mut r = Rig::new(); r.eye.inside = false; r.player.hush(); r.player.voices.clear(); r.player.shelf.fetch((0..3).map(jet)); r.player.shelf.wait();
    let plane = |x: f64, power: f32| Other { id: 7, pos: DVec3::new(x, 0.0, 0.0), vel: DVec3::ZERO, rot: default(), power, on_ground: false, awake: true };
    let (l, q, _) = r.listen(1.0); assert!(l + q < 1e-4, "silent before: {l} {q}");
    r.others = vec![plane(150.0, 1.0)]; let (l, right, _) = r.listen(2.0); r.others = vec![plane(150.0, 0.2)]; let idle = r.listen(2.0).1; r.others = vec![plane(3000.0, 1.0)]; let far = r.listen(2.0).1; println!("near {l:.4} {right:.4}, at idle {idle:.4}, 3 km away {far:.4}");
    assert!(right > l * 1.3 && right > 0.02 && idle < right * 0.6 && far < right * 0.3 && far > 0.0005);
    r.others.clear(); r.listen(1.0); let (l, q, _) = r.listen(1.0); assert!(l + q < 1e-4, "silent after: {l} {q}");
}
/// Every pattern of the weather broadcast in docs/radio-phrases.md, and everything docs/crew-voices.md promises.
#[test] fn the_recordings_say_what_they_should() {
    let v = voice::Voices::read(); let ok = |who, s: &str| { let x = v.transmission(who, s, 0); assert!(x.is_some(), "nobody can say: {s}"); let x = x.unwrap(); assert!(x.iter().all(|x| x.is_finite() && x.abs() <= 1.0)); x.len() as f64 / voice::RATE as f64 };
    let digits = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"]; use radio::Voice::*;
    for l in "alfa bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november oscar papa quebec romeo sierra tango uniform victor whiskey xray yankee zulu".split(' ') { ok(Information, &format!("information {l}")); ok(Information, &format!("information {l} runway in use zero four wind calm qnh nine nine eight end of information {l}")); ok(Crew, l); }
    for d in digits { ok(Information, &format!("wind {d} one zero degrees {d} gusting two {d} knots temperature minus {d} dew point one {d} qnh one zero {d} {d}")); ok(Crew, &format!("{d} minutes")); }
    for w in ["visibility one zero kilometers or more", "visibility eight hundred meters", "visibility one thousand two hundred meters", "one two thousand feet", "rain", "heavy rain", "snow", "thunderstorm", "fog", "sky clear", "few three thousand five hundred feet", "scattered nine hundred feet", "broken two thousand feet overcast four thousand feet"] { ok(Information, w); }
    let whole = ok(Information, "information bravo runway in use three five wind two four zero degrees one two gusting two five knots visibility one zero kilometers or more few three thousand five hundred feet temperature one six dew point minus two qnh one zero one three end of information bravo"); println!("a broadcast takes {whole:.1} s"); assert!(whole > 15.0 && whole < 45.0);
    let list = std::fs::read_to_string(sim::root().join("docs/crew-voices.md")).unwrap(); let part = list.split("## Not there").next().unwrap(); let mut n = 0;
    for s in part.lines().filter(|l| l.starts_with("| ") || l.starts_with("- ")).flat_map(|l| l.split('`').skip(1).step_by(2)) { if s != "spoken" && s != "sound" { ok(Crew, s); n += 1 } } assert!(n > 80, "{n}");
}
#[test] fn a_voice_is_heard_above_the_engine_and_stops_with_the_flight() {
    let mut r = Rig::new(); r.listen(1.0); let engine = r.listen(1.0).0;
    let until = |r: &mut Rig, quiet: bool| for _ in 0..4_000 { r.listen(0.04); if r.player.talk.quiet() == quiet && (quiet || r.player.talk.dip > 0.9) { return } std::thread::sleep(std::time::Duration::from_millis(5)) };
    r.player.talk.want(radio::Voice::Crew, "thank you for your patience"); until(&mut r, false); assert!(r.player.talk.dip > 0.9, "somebody speaks"); let parts: Vec<f64> = (0..6).map(|_| r.listen(0.2).0).collect(); let both = (parts.iter().map(|x| x * x).sum::<f64>() / parts.len() as f64).sqrt(); println!("engine {engine:.4}, with a voice {both:.4}, a fifth of a second each: {parts:.4?}"); assert!(both > engine * 0.52 * 1.15 && both < engine * 1.6, "clearly above an engine that gives way");
    until(&mut r, true); assert!(r.player.talk.quiet()); r.listen(1.0); assert!((r.listen(1.0).0 / engine - 1.0).abs() < 0.3, "the engine comes back");
    // Without the engine only the voice is left; pause holds it, the end of the flight ends it.
    r.settings.engine_volume = 0.0; r.settings.outside_volume = 0.0; r.player.voices.clear(); r.listen(0.5); r.player.talk.want(radio::Voice::Information, "information bravo wind one two zero degrees eight knots temperature one six"); until(&mut r, false); let alone = r.listen(1.0).0; println!("a voice alone {alone:.4}"); assert!(alone > 0.01 && alone < 0.4, "{alone}");
    r.paused = true; r.listen(0.4); assert!(r.listen(0.4).0 < 1e-6, "paused"); r.paused = false; assert!(r.listen(1.0).0 > 0.005, "and goes on");
    r.settings.radio_volume = 0.0; r.listen(0.4); assert!(r.listen(0.2).0 < 1e-6, "turned down"); r.settings.radio_volume = 0.8;
    // Somebody real goes before the broadcast.
    r.player.talk.want(radio::Voice::Information, "information bravo information bravo information bravo information bravo"); until(&mut r, false); r.player.talk.want(radio::Voice::Crew, "goodbye"); r.listen(4.0); assert!(r.player.talk.quiet());
    // A controller nobody recorded is only written, and does not cut the broadcast short.
    r.player.talk.want(radio::Voice::Information, "information bravo information bravo information bravo information bravo information bravo"); until(&mut r, false); r.player.talk.want(radio::Voice::Tower, "nobody ever said this"); for _ in 0..20 { r.listen(0.05); std::thread::sleep(std::time::Duration::from_millis(5)) } assert!(!r.player.talk.quiet() && r.listen(0.5).0 > 0.005, "the broadcast goes on"); until(&mut r, true); assert!(r.player.talk.quiet());
    r.player.talk.want(radio::Voice::Crew, "something is terribly wrong"); until(&mut r, false); r.flying = false; r.listen(0.5); assert!(r.listen(0.3).0 < 1e-6 && r.player.talk.quiet(), "over");
    r.flying = true; r.player.talk.want(radio::Voice::Tower, "runway three five cleared to walk"); for _ in 0..20 { r.listen(0.1); std::thread::sleep(std::time::Duration::from_millis(5)) } assert!(r.player.talk.quiet(), "what nobody said is only written");
}
/// Writes whole transmissions as they are heard to `shots/voices`, for listening. Started by `scripts/voices-demo.mjs`, which lists them in `target/voices-demo.txt`: role, file and words.
#[test] #[ignore] fn write_a_few_for_listening() {
    let (voices, root) = (voice::Voices::read(), sim::root()); let list = std::fs::read_to_string(root.join("target/voices-demo.txt")).unwrap(); std::fs::create_dir_all(root.join("shots/voices")).unwrap(); use radio::Voice::*;
    for l in list.lines() {
        let [role, name, spoken] = l.splitn(3, '\t').collect::<Vec<_>>()[..] else { panic!("{l}") }; let who = match role { "crew" => Crew, "information" => Information, "ground" => Ground, "tower" => Tower, "approach" => Approach, p => Other(p.trim_start_matches("pilot-").parse::<u8>().unwrap() - 1) };
        let Some(x) = voices.transmission(who, spoken, 0) else { println!("SILENT {name}"); continue }; let n = 2 * x.len() as u32; let mut b = vec![];
        b.extend(b"RIFF"); b.extend((36 + n).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); for v in [1u16, 1] { b.extend(v.to_le_bytes()) } for v in [voice::RATE, 2 * voice::RATE] { b.extend(v.to_le_bytes()) } for v in [2u16, 16] { b.extend(v.to_le_bytes()) } b.extend(b"data"); b.extend(n.to_le_bytes());
        for s in &x { b.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()) } std::fs::write(root.join(format!("shots/voices/{name}.wav")), b).unwrap(); println!("WRITTEN {name} {:.1} s", x.len() as f32 / voice::RATE as f32);
    }
}
#[test] fn the_big_jets_are_heard_inside_and_out() {
    struct Flat; impl fdm::Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (430.0, [0.0, 0.0, 1.0]) } }
    for id in ["b789", "b78x", "a359", "a388"] {
        let m = sim::aircraft(id); assert_eq!(m.id, id); let mut a = fgsys::Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap(); a.place(&sim::Placement { lat: 46.238, lon: 6.109, alt_m: 430.0, heading: 44.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.4 }).unwrap();
        let (mut hum, mut tones) = (vec![], vec![]); let mut player: Player<Memory> = Player::new().unwrap(); player.board(&a.props, &a.sounds().unwrap(), &a.paths); player.shelf.wait();
        let missing: Vec<_> = player.voices.iter().filter(|v| player.shelf.get(&v.effect.file).is_none()).map(|v| v.effect.file.file_name().unwrap().to_owned()).collect(); println!("{id}: {} sounds, missing {missing:?}", player.voices.len()); assert!(player.voices.len() > 20 && missing.len() < 4);
        let mut r = Rig { others: vec![], player, props: a.props.clone(), flight: sim::Flight::default(), eye: Eye { inside: true, cut: false, ..default() }, settings: Settings { volume: 1.0, engine_volume: 1.0, outside_volume: 1.0, interface_volume: 1.0, ..default() }, flying: true, loading: false, paused: false };
        for (power, inside) in [(0.0, true), (0.0, false), (0.9, true), (0.9, false)] {
            a.command(sim::Command::ThrottleSet(power)); a.props.node("/sim/current-view/internal").set_bool(inside); for _ in 0..(if inside { 480 } else { 10 }) { a.update(&sim::Pilot { inside, ..default() }, &sim::Air::default(), &sim::Clock::default(), 1.0 / 60.0) }
            r.eye.inside = inside; r.eye.pos = if inside { DVec3::new(-0.5, 2.0, -25.0) } else { DVec3::new(-40.0, 0.0, 0.0) }; r.eye.cut = true; r.listen(0.1); r.eye.cut = false; let (l, _, tone) = r.listen(1.5); hum.push(l); tones.push(tone);
        }
        println!("{id}: idle {:.3} inside, {:.3} outside; power {:.3} inside, {:.3} outside", hum[0], hum[1], hum[2], hum[3]); assert!(hum.iter().all(|h| *h > 0.004 && *h < 0.6), "{hum:?}"); assert!((0..2).all(|i| hum[i + 2] > hum[i] * 1.1 || tones[i + 2] > tones[i] * 1.15), "{hum:?} {tones:?}");
    }
}
