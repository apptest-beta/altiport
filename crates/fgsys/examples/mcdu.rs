//! Presses the keys of the A320's flight computer and draws its screen after each step.      node scripts/q.mjs run fgsys mcdu "<step>" ...
//! A step is `init`, `f-pln`, ... (page keys), `L1` or `R1` (beside the screen), `up`, `down`, `left`, `right`, `wait:<s>`, `run:<ns>:<script>`, or anything else, which is typed.
use fdm::Ground;
use fgsys::Aircraft;
use sim::{Air, Clock, Pilot, Placement};
struct Flat;
impl Ground for Flat { fn sample(&self, _: f64, _: f64) -> (f64, [f64; 3]) { (250.0, [0.0, 0.0, 1.0]) } }
fn main() {
    let m = sim::aircraft("a320"); let mut a = Aircraft::load(&sim::root().join(m.dir), m.set, &sim::fgdata(), Box::new(Flat)).unwrap();
    a.runways(world::airports().iter().flat_map(|f| f.runways.iter().flat_map(move |r| [(0, &r.names.0), (1, &r.names.1)].map(move |(e, n)| (f.icao.as_str(), n.as_str(), r.ends[e].0, r.ends[e].1, r.heading(e), r.length_m(), r.width_m)))));
    a.place(&Placement { lat: 45.7256, lon: 5.0811, alt_m: 250.0, heading: 350.0, airspeed_kt: 0.0, on_ground: true, engines_running: true, fuel: 0.4 }).unwrap();
    let p = Pilot { inside: true, ..Default::default() }; let mut go = |a: &mut Aircraft, s: f64| for _ in 0..(s * 30.0) as usize { a.update(&p, &Air::default(), &Clock::default(), 1.0 / 30.0) };
    go(&mut a, 5.0); let before = a.problems(); println!("{} problems before {:?}", before.len(), before); let out = sim::root().join("target/canvas/mcdu"); let _ = std::fs::remove_dir_all(&out); std::fs::create_dir_all(&out).unwrap();
    for (k, step) in std::env::args().skip(1).enumerate() {
        let calls: Vec<(String, String)> = if let Some(s) = step.strip_prefix("wait:") { go(&mut a, s.parse().unwrap()); vec![] } else if let Some(s) = step.strip_prefix("run:") { let (n, s) = s.split_once(':').unwrap(); vec![(n.into(), s.into())] }
            else if ["init", "f-pln", "perf", "prog", "dirto", "data", "mcdu", "radnav", "fuel-pred", "sec", "atc"].contains(&step.as_str()) { vec![("mcdu".into(), format!("mcdu.pagebutton(\"{step}\", 0);"))] }
            else if let Some(n) = step.strip_prefix('L').filter(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()) { vec![("mcdu".into(), format!("mcdu.lskbutton(\"{n}\", 0);"))] } else if let Some(n) = step.strip_prefix('R').filter(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()) { vec![("mcdu".into(), format!("mcdu.rskbutton(\"{n}\", 0);"))] }
            else if ["up", "down", "left", "right"].contains(&step.as_str()) { vec![("mcdu".into(), format!("mcdu.arrowbutton(\"{step}\", 0);"))] } else if step == "CLR" { vec![("mcdu".into(), "mcdu.button(\"CLR\", 0);".into())] } else { step.chars().map(|c| { let k = match c { '/' => "SLASH".to_string(), '.' => "DOT".into(), ' ' => "SP".into(), '-' => "PLUSMINUS".into(), c => c.to_string() }; ("mcdu".into(), format!("mcdu.button(\"{k}\", 0);")) }).collect() };
        for (n, s) in calls { match a.vm.eval(&n, &s) { Ok(v) => if step.starts_with("run:") { println!("  {step} = {}", v.text()) }, Err(e) => println!("  ! {step}: {e}") } go(&mut a, 0.1) } go(&mut a, 1.0);
        for c in a.vm.screens.borrow().iter() { let name = c.places.borrow().first().cloned().unwrap_or_default(); let low = name.to_lowercase(); if !low.contains("mcdu") && !(low.contains("nd") && std::env::var("ND").is_ok()) { continue } let l = c.list(1.0); let (w, h) = c.size(); let px = canvas::Painter::default().paint(&l).to_vec(); let flat: Vec<u8> = px.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect(); let safe: String = step.chars().filter(|c| c.is_ascii_alphanumeric()).take(18).collect(); image::save_buffer(out.join(format!("{k:02}-{safe}-{name}.png")), &flat, w, h, image::ColorType::Rgba8).unwrap(); }
        println!("{k:02} {step}: page {}, scratchpad {}", a.props.node("/MCDU[0]/page").str(), a.vm.eval("mcdu", "mcdu_scratchpad.scratchpads[0].scratchpad").map_or_else(|e| e, |v| v.text()));
    }
    for p in a.problems() { if !before.contains(&p) { println!("  ! {p}") } } for n in a.notices() { println!("  ? {n}") }
}
