//! Voices on the radio and in the headset. Every one of them is a recording of a real person: whole phrases where there are any, single words where there are none, laid one after the other.
//! What nobody ever said stays unspoken and is only written on the page. The recordings lie in `assets/voices/<role>`, made by `scripts/voices.mjs`.
use crate::mixer::{Heard, Mixer, To, over};
use common::radio::Voice;
use kira::{Frame, backend::Backend, sound::{PlaybackState, static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings}}};
use std::{collections::{HashMap, VecDeque}, path::Path, sync::{Arc, mpsc::{Receiver, Sender, channel}}};

/// Samples a second of everything said.
pub const RATE: u32 = 16_000;
/// Nobody wants to hear what was meant for half a minute ago, seconds.
const STALE: f64 = 20.0;
const NUMBERS: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "decimal", "hundred", "thousand"];
const LETTERS: [&str; 26] = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet", "kilo", "lima", "mike", "november", "oscar", "papa", "quebec", "romeo", "sierra", "tango", "uniform", "victor", "whiskey", "xray", "yankee", "zulu"];
const AIRLINES: [&str; 11] = ["scandinavian", "speedbird", "swiss", "austrian", "american", "lufthansa", "klm", "emirates", "finnair", "qatari", "singapore"];
/// May be missing without changing what a sentence means: politeness, names, and what the pilot sees anyway or reads on the page. Never a number, and nothing that allows or forbids.
const SPARE: [&str; 22] = ["facing north", "facing east", "facing south", "facing west", "lined up", "good day", "good morning", "good afternoon", "good evening", "goodbye", "welcome", "please", "thank you", "captain", "roger", "i say again", "follow the greens", "end of", "sky", "heavy", "or more", "in use"];
/// Other words for the same thing, used where the usual ones were never recorded, the best first. Never a number or a side, and nothing that would allow more than was meant. `scripts/atc-voices.mjs` reads this list too.
const SAME: &[(&str, &[&str])] = &[
    ("request start up and push back", &["request start up", "request push back", "ready for start up", "ready for push back", "ready for push"]), ("start up and push back approved", &["start and push approved", "start up and push approved", "push back approved", "push approved", "start up approved", "start up is approved"]), ("start up approved", &["start up is approved"]),
    ("request taxi", &["ready for taxi", "ready to taxi"]), ("runway vacated", &["vacated", "vacating"]), ("holding short", &["holding short of", "hold short of", "hold short"]), ("lined up", &["lining up", "line up"]), ("line up and wait", &["lining up and wait"]), ("hold position", &["holding position"]),
    ("taxi to holding point", &["taxi holding point"]), ("taxi to stand", &["taxi stand", "stand"]), ("taxi to parking", &["taxi to the stand", "taxi to stand"]), ("cross runway", &["crossing runway"]), ("continue approach", &["continue"]), ("continue taxi", &["continue"]),
    ("vacate left when able", &["vacate to the left", "vacate left"]), ("vacate right when able", &["vacate to the right", "vacate right"]), ("vacate when able", &["vacate"]), ("fly heading", &["heading"]), ("cleared ils approach", &["cleared for ils approach"]), ("cleared visual approach", &["cleared for visual approach"]),
    ("contact departure", &["switch to departure"]), ("good day", &["hello"]), ("goodbye", &["bye bye", "bye"]), ("roger", &["copied"]),
];
/// A new thought begins with these: people breathe before them.
const THOUGHTS: [&str; 42] = ["runway", "wind", "visibility", "temperature", "dew", "qnh", "contact", "cleared", "information", "end", "climb", "descend", "turn", "fly", "report", "expect", "traffic", "follow", "hold", "good", "line", "taxi", "start", "facing", "sky", "few", "scattered", "broken", "overcast", "rain", "heavy", "snow", "thunderstorm", "fog", "goodbye", "continue", "go", "unable", "maintain", "cross", "join", "vacate"];
/// After these the thought goes on.
const LEADING: [&str; 13] = ["and", "to", "of", "the", "or", "on", "point", "approach", "expect", "short", "cross", "vacate", "final"];
fn number(w: &str) -> bool { NUMBERS.contains(&w) }

/// The same words in one spelling.
fn tidy(spoken: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in spoken.split_whitespace() {
        let w: String = w.to_lowercase().chars().filter(char::is_ascii_alphabetic).collect(); if w.is_empty() { continue }
        let w = match w.as_str() { "niner" => "nine", "alfa" => "alpha", "juliett" => "juliet", "whisky" => "whiskey", "centre" => "center", "off" if out.last().is_some_and(|l| l == "take") => { out.pop(); "takeoff" } "bye" if out.last().is_some_and(|l| l == "good") => { out.pop(); "goodbye" } w => w }.to_string();
        out.push(w);
    }
    out
}
/// How many words at the beginning say who is meant: an airline and its digits, or a registration.
fn callsign(w: &[String]) -> usize {
    let digits = |from: usize| w[from..].iter().take_while(|x| number(x)).count();
    if w.first().is_some_and(|a| AIRLINES.contains(&a.as_str())) { return 1 + digits(1) }
    let n = w.iter().take_while(|x| number(x) || LETTERS.contains(&x.as_str())).count(); if n >= 3 && LETTERS.contains(&w[0].as_str()) { n } else { 0 }
}

/// Everything one person can say.
#[derive(Default)] pub struct Bank { phrases: HashMap<String, Vec<Arc<[f32]>>>, longest: usize }
#[derive(Debug, PartialEq)] struct Piece { phrase: String, /// Seconds of quiet before it.
    gap: f32 }
impl Bank {
    /// `index.json` names the recordings of each phrase. A phrase with " ." behind it is said the way a sentence ends.
    pub fn read(dir: &Path) -> Self {
        let mut bank = Self::default(); let Ok(index) = std::fs::read(dir.join("index.json")) else { return bank };
        let index: HashMap<String, Vec<String>> = match serde_json::from_slice(&index) { Ok(i) => i, Err(e) => { bevy::log::warn!("{}: {e}", dir.display()); return bank } };
        let mut files: HashMap<String, Arc<[f32]>> = HashMap::new();
        for (phrase, names) in index { for name in names {
            let sound = match files.get(&name) { Some(s) => s.clone(), None => match StaticSoundData::from_file(dir.join(&name)) { Ok(d) => { let s: Arc<[f32]> = at_rate(&d).into(); files.insert(name, s.clone()); s } Err(e) => { bevy::log::warn!("{}: {e}", dir.join(&name).display()); continue } } };
            bank.add(&phrase, sound);
        } }
        bank
    }
    fn add(&mut self, phrase: &str, sound: Arc<[f32]>) { self.longest = self.longest.max(phrase.split(' ').filter(|w| *w != ".").count()); self.phrases.entry(phrase.into()).or_default().push(sound) }
    pub fn is_empty(&self) -> bool { self.phrases.is_empty() }
    /// The fewest and longest recordings that say a sentence, or `None` if something that matters was never recorded.
    fn cover(&self, spoken: &str) -> Option<Vec<Piece>> {
        let w = tidy(spoken); let n = w.len(); let named = callsign(&w);
        // From the front: the cheapest way to each word. Leaving something out costs more than any number of pieces.
        let mut best: Vec<Option<(usize, usize, Option<String>)>> = vec![None; n + 1]; best[0] = Some((0, 0, None));
        for i in 0..n {
            let Some(cost) = best[i].as_ref().map(|b| b.0) else { continue };
            let mut offer = |to: usize, price: usize, phrase: Option<String>| if best[to].as_ref().is_none_or(|b| cost + price < b.0) { best[to] = Some((cost + price, i, phrase)) };
            for len in 1..=self.longest.max(6).min(n - i) {
                let phrase = w[i..i + len].join(" "); let last = i + len == n || number(&w[i + len - 1]) && !number(&w[i + len]);
                let ending = format!("{phrase} ."); if last && self.phrases.contains_key(&ending) { offer(i + len, 1, Some(ending)) } else if self.phrases.contains_key(&phrase) { offer(i + len, 1, Some(phrase)) }
                else if let Some(other) = SAME.iter().find(|s| s.0 == phrase).and_then(|s| s.1.iter().find_map(|o| [format!("{o} ."), o.to_string()].into_iter().skip(!last as usize).find(|o| self.phrases.contains_key(o)))) { offer(i + len, 4, Some(other)) }
            }
            for s in SPARE.iter().chain(&AIRLINES) { let len = s.split(' ').count(); if i + len <= n && w[i..i + len].join(" ") == *s { offer(i + len, 100 * len, None) } }
            if i == 0 && named > 0 { offer(named, 100 * named, None) }
        }
        let mut at = n; let mut found = vec![]; while at > 0 { let (_, from, phrase) = best[at].clone()?; if let Some(p) = phrase { found.push((from, p)) } at = from }
        if found.is_empty() { return None }
        found.reverse();
        Some(found.into_iter().enumerate().map(|(k, (from, phrase))| Piece { gap: if k == 0 { 0.0 } else { pause(&w, from, named) }, phrase }).collect())
    }
    /// The whole sentence as sound, or nothing. `turn` chooses among several recordings of the same words.
    fn say(&self, spoken: &str, turn: usize) -> Option<Vec<f32>> {
        let mut out = vec![]; for (k, p) in self.cover(spoken)?.iter().enumerate() { let takes = &self.phrases[&p.phrase]; out.resize(out.len() + (p.gap * RATE as f32) as usize, 0.0); out.extend_from_slice(&takes[(turn + k) % takes.len()]) }
        Some(out)
    }
}
/// How long somebody waits before word `at`, seconds. Fewer words fit into a breath of the weather broadcast than of a busy controller.
fn pause(w: &[String], at: usize, named: usize) -> f32 {
    let weather = w[0] == "information"; let (before, word) = (w[at - 1].as_str(), w[at].as_str());
    if named > 0 && at == named { 0.16 } else if number(before) && number(word) { 0.03 } else if THOUGHTS.contains(&word) && !LEADING.contains(&before) { if weather { 0.34 } else { 0.13 } } else { 0.045 }
}
fn at_rate(d: &StaticSoundData) -> Vec<f32> {
    let step = d.sample_rate as f64 / RATE as f64; let f = &d.frames;
    if step == 1.0 { return f.iter().map(|x| x.left).collect() }
    (0..(f.len() as f64 / step) as usize).map(|i| { let p = i as f64 * step; let k = p as usize; let t = (p - k as f64) as f32; f[k].left * (1.0 - t) + f[(k + 1).min(f.len() - 1)].left * t }).collect()
}

/// A filter of second order (after Robert Bristow-Johnson's formulas).
struct Tone { b: [f32; 3], a: [f32; 2], z: [f32; 2] }
impl Tone {
    fn new(hz: f32, high: bool) -> Self {
        let (s, c) = (std::f32::consts::TAU * hz / RATE as f32).sin_cos(); let alpha = s / 2.0_f32.sqrt(); let a0 = 1.0 + alpha; let b = if high { [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0] } else { [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0] };
        Self { b: b.map(|x| x / a0), a: [-2.0 * c / a0, (1.0 - alpha) / a0], z: [0.0; 2] }
    }
    fn step(&mut self, x: f32) -> f32 { let y = self.b[0] * x + self.z[0]; self.z = [self.b[1] * x - self.a[0] * y + self.z[1], self.b[2] * x - self.a[1] * y]; y }
}
/// What the set makes of a voice: a narrow band, everything about equally loud, a click as the key goes down, hiss while it is held and a breath of noise as it is let go. The headset of the ground crew is clearer.
/// Controllers and other pilots were recorded over a real radio already: their band is left as it is, their loudness hardly touched, and an even hiss lies under the whole so that the joints are not heard.
pub fn through(voice: Voice, said: &[f32]) -> Vec<f32> {
    let headset = voice == Voice::Crew; let real = matches!(voice, Voice::Ground | Voice::Tower | Voice::Approach | Voice::Other(_)); let secs = |s: f32| (s * RATE as f32) as usize; let (low, high) = if headset { (160.0, 5200.0) } else if real { (220.0, 3800.0) } else { (300.0, if voice == Voice::Information { 3400.0 } else { 3000.0 }) };
    let (hiss, breath, lead, tail) = if headset { (0.0012, 0.006, 0.05, 0.05) } else if real { (0.0055, 0.035, 0.12, 0.13) } else { (0.0045, 0.05, 0.12, 0.13) };
    let mut band = [Tone::new(low, true), Tone::new(low, true), Tone::new(high, false), Tone::new(high, false)]; let mut dice = 0x9E37_79B9_u32; let mut loud = 0.0_f32;
    let total = secs(lead) + said.len() + secs(tail);
    (0..total).map(|i| {
        dice ^= dice << 13; dice ^= dice >> 17; dice ^= dice << 5; let noise = dice as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let voice = i.checked_sub(secs(lead)).and_then(|k| said.get(k)).copied().unwrap_or(0.0); let end = i as f32 - (secs(lead) + said.len()) as f32; let t = i as f32 / RATE as f32;
        // The key: a short knock, and at the far end the squelch closing.
        let key = if t < 0.012 { (1.0 - t / 0.012) * (t * 9000.0).sin() * if headset { 0.03 } else { 0.1 } } else { 0.0 };
        let mut x = voice + key + noise * if end > 0.0 { breath * (1.0 - end / secs(tail) as f32) } else { hiss * (t / 0.02).min(1.0) };
        for b in &mut band { x = b.step(x) }
        // Loud words are held back and quiet ones lifted.
        let rate = if x.abs() > loud { 0.02 } else { 0.0008 }; loud += (x.abs() - loud) * rate; let gain = (0.07 / loud.max(0.07)).powf(if real { 0.3 } else { 0.6 }) * if real { 2.6 } else { 3.8 };
        (x * gain).tanh() * 0.9 * ((total - i) as f32 / 32.0).min(1.0)
    }).collect()
}

/// The voices of all roles, and those of the other pilots, as many as there are.
#[derive(Default)] pub struct Voices { roles: [Bank; 5], /// Colleagues of the controllers, who are only heard where those never said something.
    more: Vec<Bank>, pilots: Vec<Bank> }
impl Voices {
    pub fn read() -> Self { let dir = sim::root().join("assets/voices"); Self { more: (1..=6).map(|n| Bank::read(&dir.join(format!("controller-{n}")))).filter(|b| !b.is_empty()).collect(), roles: ["crew", "information", "ground", "tower", "approach"].map(|n| Bank::read(&dir.join(n))), pilots: (1..=12).map(|n| Bank::read(&dir.join(format!("pilot-{n}")))).filter(|b| !b.is_empty()).collect() } }
    fn of(&self, v: Voice) -> Option<&Bank> { Some(&self.roles[match v { Voice::Pilot => return None, Voice::Other(n) => return self.pilots.get(n as usize % self.pilots.len().max(1)), Voice::Crew => 0, Voice::Information => 1, Voice::Ground => 2, Voice::Tower => 3, Voice::Approach => 4 }]) }
    /// A whole transmission as it is heard, [`RATE`] samples a second, or `None` if it can only be written.
    /// Several people work at one desk: a sentence that one controller (or pilot) never said comes whole from another one, never half from each.
    pub fn transmission(&self, v: Voice, spoken: &str, turn: usize) -> Option<Vec<f32>> {
        let others: Vec<&Bank> = match v { Voice::Ground | Voice::Tower | Voice::Approach => [3, 2, 4].map(|k| &self.roles[k]).into_iter().chain(&self.more).collect(), Voice::Other(n) => (1..self.pilots.len()).map(|k| &self.pilots[(n as usize + k) % self.pilots.len()]).collect(), _ => vec![] };
        self.of(v).into_iter().chain(others).find_map(|b| b.say(spoken, turn)).map(|x| through(v, &x))
    }
}

struct Wanted { voice: Voice, spoken: String, since: f64 }
/// Who speaks now and who waits. Only one at a time, as on a real frequency.
pub struct Talk {
    waiting: VecDeque<Wanted>, clock: f64, /// Seconds of quiet still to pass.
    rest: f64, /// Counts what was asked of the other thread, so that an answer to something given up is known.
    turn: usize, asked: Option<(usize, Voice)>, speaking: Option<(Voice, StaticSoundHandle)>, /// 0 to 1: how far everything else is turned down.
    pub dip: f64, ask: Option<Sender<(usize, Voice, String)>>, answers: Option<Receiver<(usize, Option<StaticSoundData>)>>,
}
impl Default for Talk { fn default() -> Self { Self::with(Voices::read) } }
impl Talk {
    /// The recordings are read and joined on a thread of their own.
    fn with(voices: impl FnOnce() -> Voices + Send + 'static) -> Self {
        let (ask, asked) = channel::<(usize, Voice, String)>(); let (answer, answers) = channel();
        let work = move || { let v = voices(); for (turn, voice, spoken) in asked {
            let sound = v.transmission(voice, &spoken, turn).map(|x| StaticSoundData { sample_rate: RATE, frames: x.into_iter().map(|x| Frame { left: x, right: x }).collect(), settings: StaticSoundSettings::new(), slice: None });
            if sound.is_none() { bevy::log::debug!("Only written, nobody recorded it: {spoken}") } if answer.send((turn, sound)).is_err() { return }
        } };
        let there = std::thread::Builder::new().name("voices".into()).spawn(work).map_err(|e| bevy::log::warn!("Voices cannot be loaded: {e}")).is_ok();
        Self { waiting: default(), clock: 0.0, rest: 0.0, turn: 0, asked: None, speaking: None, dip: 0.0, ask: there.then_some(ask), answers: there.then_some(answers) }
    }
    pub fn want(&mut self, voice: Voice, spoken: &str) {
        if voice == Voice::Pilot || spoken.trim().is_empty() { return }
        // The weather broadcast begins anew; it does not queue up behind itself.
        if voice == Voice::Information { self.waiting.retain(|w| w.voice != voice); self.cut(voice) }
        self.waiting.push_back(Wanted { voice, spoken: spoken.into(), since: self.clock });
    }
    /// Breaks somebody off.
    fn cut(&mut self, voice: Voice) { if self.asked.is_some_and(|a| a.1 == voice) { self.asked = None } if self.speaking.as_ref().is_some_and(|s| s.0 == voice) { let (_, mut h) = self.speaking.take().unwrap(); h.stop(over(120)); self.rest = 0.25 } }
    /// The next one to speak; whoever has waited too long is dropped.
    fn next(&mut self) -> Option<Wanted> { while let Some(w) = self.waiting.pop_front() { if self.clock - w.since <= STALE { return Some(w) } } None }
    pub fn step<B: Backend>(&mut self, dt: f64, mixer: &mut Mixer<B>) {
        self.clock += dt; self.rest -= dt;
        if self.speaking.as_ref().is_some_and(|s| s.1.state() == PlaybackState::Stopped) { self.speaking = None; self.rest = 0.35 }
        while let Some(Ok((turn, sound))) = self.answers.as_ref().map(|a| a.try_recv()) { let Some((_, voice)) = self.asked.filter(|a| a.0 == turn) else { continue }; self.asked = None;
            // A person goes before the recorded broadcast, but only one who can be heard: a line that is written only does not silence it.
            if self.speaking.is_some() { if sound.is_none() { continue } self.cut(Voice::Information) } self.speaking = sound.and_then(|d| mixer.play(To::Radio, &d, false, Heard { gain: 1.0, rate: 1.0, pan: 0.0 })).map(|h| (voice, h)) }
        let broadcast = self.speaking.as_ref().is_some_and(|s| s.0 == Voice::Information) && self.waiting.iter().any(|w| w.voice != Voice::Information);
        if self.asked.is_none() && (broadcast || self.speaking.is_none() && self.rest <= 0.0) && let Some(w) = self.next() { self.turn += 1; if self.ask.as_ref().is_some_and(|a| a.send((self.turn, w.voice, w.spoken)).is_ok()) { self.asked = Some((self.turn, w.voice)) } }
        self.dip += (self.speaking.is_some() as u8 as f64 - self.dip) * (1.0 - (-dt / 0.12).exp());
    }
    /// The flight is over.
    pub fn hush(&mut self) { self.waiting.clear(); self.asked = None; self.dip = 0.0; if let Some((_, mut h)) = self.speaking.take() { h.stop(over(120)) } }
    pub fn quiet(&self) -> bool { self.speaking.is_none() && self.asked.is_none() && self.waiting.is_empty() }
}
fn default<T: Default>() -> T { T::default() }

#[cfg(test)]
mod tests {
    use super::*;
    fn bank(phrases: &[&str]) -> Bank { let mut b = Bank::default(); for p in phrases { b.add(p, vec![0.1; 160].into()) } b }
    #[test] fn a_colleague_says_what_one_never_said() {
        let mut v = Voices::default(); let s = |n: usize| -> Arc<[f32]> { vec![0.2; n].into() }; v.roles[2].add("hold position", s(3000)); v.roles[3].add("line up and wait", s(3000)); v.roles[0].add("chocks are in", s(3000)); v.more = vec![Bank::default()]; v.more[0].add("go around", s(3000)); v.pilots = vec![Bank::default(), Bank::default()]; v.pilots[1].add("going around", s(3000));
        assert!(v.transmission(Voice::Tower, "hold position", 0).is_some()); assert!(v.transmission(Voice::Other(0), "going around", 0).is_some()); assert!(v.transmission(Voice::Approach, "go around", 0).is_some());
        // Nobody finishes another's sentence, and the ground crew never speaks for a controller.
        assert!(v.transmission(Voice::Tower, "hold position line up and wait", 0).is_none()); assert!(v.transmission(Voice::Tower, "chocks are in", 0).is_none()); assert!(v.transmission(Voice::Crew, "hold position", 0).is_none());
    }
    fn pieces(b: &Bank, s: &str) -> Option<String> { b.cover(s).map(|p| p.iter().map(|p| p.phrase.as_str()).collect::<Vec<_>>().join("|")) }
    const DIGITS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    #[test] fn the_longest_recordings_are_taken() {
        let mut b = bank(&DIGITS); for p in ["runway", "runway three five", "left", "cleared", "cleared for takeoff", "for", "takeoff", "wind", "degrees", "knots"] { b.add(p, vec![0.1; 160].into()) }
        assert_eq!(pieces(&b, "runway three five left cleared for take off").unwrap(), "runway three five|left|cleared for takeoff");
        assert_eq!(pieces(&b, "wind two niner zero degrees one two knots runway three four cleared for takeoff").unwrap(), "wind|two|nine|zero|degrees|one|two|knots|runway|three|four|cleared for takeoff");
        // Greedy matching from the front would take "a b" and then be stuck at "c d".
        assert_eq!(pieces(&bank(&["hold short", "hold", "short of runway"]), "hold short of runway").unwrap(), "hold|short of runway");
    }
    #[test] fn a_missing_word_that_matters_keeps_the_line_silent() {
        let mut b = bank(&DIGITS); for p in ["cleared to land", "runway", "wind", "degrees", "knots"] { b.add(p, vec![0.1; 160].into()) }
        assert!(pieces(&b, "runway three five left cleared to land").is_none(), "left or right decides which runway"); assert!(pieces(&b, "runway three five unable cleared to land").is_none());
        b.phrases.remove("five"); assert!(pieces(&b, "runway three five cleared to land").is_none(), "a number is never shortened"); assert!(pieces(&b, "wind three five zero degrees two knots").is_none());
        assert!(pieces(&b, "good day").is_none(), "nothing left to say"); assert!(pieces(&b, "").is_none());
    }
    #[test] fn politeness_and_the_callsign_may_be_missing() {
        let mut b = bank(&DIGITS); for p in ["runway", "cleared to land"] { b.add(p, vec![0.1; 160].into()) }
        assert_eq!(pieces(&b, "scandinavian four five one good day runway zero four cleared to land goodbye").unwrap(), "four|five|one|runway|zero|four|cleared to land");
        assert_eq!(pieces(&b, "oscar hotel charlie runway zero four cleared to land").unwrap(), "runway|zero|four|cleared to land");
        b.phrases.remove("one"); assert_eq!(pieces(&b, "scandinavian four five one runway zero four cleared to land").unwrap(), "runway|zero|four|cleared to land", "all of it or nothing");
        assert!(pieces(&b, "runway four one cleared to land").is_none());
    }
    #[test] fn numbers_are_said_as_they_are_written() {
        let mut b = bank(&DIGITS); for p in ["one .", "qnh", "one zero", "decimal", "contact tower"] { b.add(p, vec![0.1; 160].into()) }
        for n in [1013, 998, 1001, 940, 1050] {
            let words: Vec<_> = n.to_string().bytes().map(|d| DIGITS[(d - b'0') as usize]).collect(); let said = pieces(&b, &format!("qnh {}", words.join(" "))).unwrap().replace(" .", "").replace('|', " "); assert_eq!(said, format!("qnh {}", words.join(" ")));
        }
        assert_eq!(pieces(&b, "contact tower one one eight decimal one").unwrap(), "contact tower|one|one|eight|decimal|one .", "the last digit falls");
    }
    #[test] fn the_set_leaves_a_narrow_band() {
        let tone = |hz: f32, v| { let x: Vec<f32> = (0..RATE).map(|i| (i as f32 / RATE as f32 * hz * std::f32::consts::TAU).sin() * 0.1).collect(); let y = through(v, &x); let mid = &y[y.len() / 4..y.len() * 3 / 4]; (mid.iter().map(|x| x * x).sum::<f32>() / mid.len() as f32).sqrt() };
        let (low, mid, high) = (tone(90.0, Voice::Tower), tone(1000.0, Voice::Tower), tone(6000.0, Voice::Tower)); println!("{low:.4} {mid:.4} {high:.4}"); assert!(mid > low * 6.0 && mid > high * 6.0 && mid < 0.5);
        assert!(tone(4200.0, Voice::Crew) > tone(4200.0, Voice::Tower) * 2.0, "the headset is clearer");
    }
    #[test] fn who_waits_too_long_is_dropped() {
        let mut t = Talk::with(|| Voices::default()); t.want(Voice::Pilot, "hello"); t.want(Voice::Ground, "one"); t.clock = 15.0; t.want(Voice::Tower, "two"); t.want(Voice::Information, "three"); t.want(Voice::Information, "four"); t.clock = 25.0;
        assert_eq!(t.next().unwrap().spoken, "two"); assert_eq!(t.next().unwrap().spoken, "four"); assert!(t.next().is_none());
    }
}
