//! What a controller types, understood the way a pilot would: who is meant, and which orders are in it. "swiss 482 turn left heading 330 descend and maintain 4000 cleared ils 35L" is three of them.
use common::radio::Movement;

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Told { Turn(u16, i8), Level(u32), Speed(u16), Land, TakeOff, LineUp, Approach, Around, Cross, Push, Taxi, GoOn, Hold, Short, Circle, Divert, Own, Continue, Clear, Ask(&'static str), Bye, Roger }

/// Small letters and bare numbers: "4,000" is 4000, "FL120" is fl 120, "take-off" is takeoff.
pub fn words(text: &str) -> Vec<String> {
    let c: Vec<char> = text.to_lowercase().replace("take-off", "takeoff").replace("take off", "takeoff").replace("line-up", "lineup").replace("line up", "lineup").replace("push-back", "push").replace("own nav ", "own navigation ").chars().collect(); let mut out: Vec<String> = vec![]; let mut now = String::new();
    for (i, &k) in c.iter().enumerate() {
        let digit = |j: Option<usize>| j.and_then(|j| c.get(j)).is_some_and(char::is_ascii_digit);
        if (k == ',' || k == '.') && digit(i.checked_sub(1)) && digit(Some(i + 1)) { if k == '.' { now.push(k) } continue }
        if !k.is_alphanumeric() { if !now.is_empty() { out.push(std::mem::take(&mut now)) } continue }
        // Letters and figures part, except in the name of a runway.
        if now.chars().last().is_some_and(|l| l.is_ascii_digit() != k.is_ascii_digit()) && !(now.len() == 2 && matches!(k, 'l' | 'r' | 'c')) { out.push(std::mem::take(&mut now)) } now.push(k)
    }
    if !now.is_empty() { out.push(now) }
    // "4 k" and "4 thousand", "two thousand five hundred" being left to those who speak.
    let mut v: Vec<String> = vec![]; for w in out { if matches!(w.as_str(), "k" | "thousand") && let Some(n) = v.last().and_then(|l| l.parse::<f64>().ok()).filter(|n| *n < 100.0) { *v.last_mut().unwrap() = format!("{:.0}", n * 1000.0) } else { v.push(w) } } v
}
/// The flight that is called: its number, or name and number, among the first words.
pub fn called<'a>(w: &[String], all: &'a [Movement]) -> Option<&'a Movement> {
    let fits = |m: &&Movement| { let own = words(&m.call); let Some(n) = own.last() else { return false }; let Some(i) = w.iter().take(4).position(|x| x == n) else { return false }; i == 0 || own.iter().any(|o| o != n && w[..i].contains(o)) }; let v: Vec<&Movement> = all.iter().filter(fits).collect();
    if v.len() < 2 { v.first().copied() } else { v.into_iter().find(|m| words(&m.call).first().is_some_and(|f| w.contains(f))) }
}
pub fn understand(all: &[String]) -> Vec<Told> {
    let mut out: Vec<Told> = vec![]; let w: Vec<&str> = all.iter().map(|s| s.as_str()).collect(); let at = |i: usize| w.get(i).copied().unwrap_or(""); let near = |i: usize, n: usize, list: &[&str]| (i..i + n).any(|j| list.contains(&at(j))); let mut add = |t: Told| if !out.contains(&t) { out.push(t) };
    const NUMBER: [&str; 11] = ["and", "to", "at", "flight", "level", "fl", "altitude", "feet", "maintain", "heading", "hdg"];
    // The next number, unless another order comes first, and whether it counts hundreds of feet.
    let number = |mut i: usize| { let mut hundreds = false; loop { let t = at(i); if let Ok(n) = t.parse::<f64>() { return Some((n, hundreds, at(i + 1))) } if matches!(t, "fl" | "level") { hundreds = true } if !NUMBER.contains(&t) { return None } i += 1 } };
    for i in 0..w.len() {
        match w[i] {
            "say" if near(i + 1, 3, &["altitude", "level", "height"]) => add(Told::Ask("ask-height")), "say" if near(i + 1, 3, &["speed", "airspeed"]) => add(Told::Ask("ask-speed")), "say" if near(i + 1, 3, &["heading"]) => add(Told::Ask("ask-heading")), "say" if near(i + 1, 3, &["position"]) => add(Told::Ask("ask-place")), "say" if near(i + 1, 3, &["destination"]) => add(Told::Ask("ask-dest")), "say" if near(i + 1, 3, &["fuel"]) => add(Told::Ask("ask-fuel")),
            "heading" | "hdg" if !near(i.saturating_sub(2), 2, &["say"]) && at(i + 1) != "runway" => if let Some((n, ..)) = number(i + 1) && (1.0..=360.0).contains(&n) { let side = if near(i.saturating_sub(2), 2, &["left"]) { -1 } else if near(i.saturating_sub(2), 2, &["right"]) { 1 } else { 0 }; add(Told::Turn(n as u16, side)) },
            "left" | "right" if at(i + 1).parse::<u32>().is_ok_and(|n| (1..=360).contains(&n)) && at(i + 1).len() == 3 => add(Told::Turn(at(i + 1).parse().unwrap_or(360), if w[i] == "left" { -1 } else { 1 })),
            "climb" | "descend" | "maintain" | "altitude" | "descent" if !near(i.saturating_sub(2), 2, &["say"]) => if let Some((n, hundreds, unit)) = number(i + 1) { if matches!(unit, "knots" | "kts" | "kt") { add(Told::Speed(n as u16)) } else { let ft = if hundreds || (10.0..=450.0).contains(&n) { n * 100.0 } else { n }; if (500.0..=45_000.0).contains(&ft) { add(Told::Level(ft as u32)) } } },
            "speed" | "reduce" | "increase" | "slow" if !near(i.saturating_sub(2), 2, &["say"]) => { let j = (i + 1..i + 5).find(|&j| at(j).parse::<u16>().is_ok_and(|n| (100..=400).contains(&n))); if let Some(j) = j { add(Told::Speed(at(j).parse().unwrap_or(210))) } }
            "cleared" | "clear" => { if at(i + 1) == "to" && at(i + 2) == "land" || at(i + 1) == "land" { add(Told::Land) } else if near(i + 1, 4, &["takeoff"]) { add(Told::TakeOff) } else if near(i + 1, 4, &["approach", "ils", "visual"]) { add(Told::Approach) } else if at(i + 1) == "to" && !near(i + 2, 1, &["cross", "push", "taxi"]) { add(Told::Clear) } }
            "land" if at(i + 1) == "runway" && i + 3 >= w.len() => add(Told::Land), "takeoff" if near(i.saturating_sub(3), 3, &["immediate", "for"]) => add(Told::TakeOff), "squawk" => add(Told::Clear), "ils" => add(Told::Approach),
            "go" if at(i + 1) == "around" => add(Told::Around), "goaround" => add(Told::Around), "cross" => add(Told::Cross), "lineup" => add(Told::LineUp), "push" | "pushback" => add(Told::Push), "divert" => add(Told::Divert), "direct" => add(Told::Own), "own" if at(i + 1) == "navigation" => add(Told::Own), "resume" if at(i + 1) == "taxi" => add(Told::GoOn),
            "taxi" => if !near(i.saturating_sub(1), 1, &["continue", "resume"]) { add(Told::Taxi) }, "continue" => add(if near(i + 1, 1, &["taxi", "taxiing"]) { Told::GoOn } else if near(i + 1, 2, &["approach"]) { Told::Continue } else { Told::Roger }),
            "hold" if at(i + 1) == "short" => add(Told::Short), "hold" if matches!(at(i + 1), "position" | "") => add(Told::Hold), "stop" => add(Told::Hold), "hold" | "orbit" | "orbits" => add(Told::Circle),
            "contact" | "goodbye" | "bye" => add(Told::Bye), "roger" | "correct" | "standby" | "affirm" | "wait" => add(Told::Roger), "stand" if at(i + 1) == "by" => add(Told::Roger), _ => {} }
    }
    // Where to wait is part of the way there; a runway may only be entered once.
    if out.contains(&Told::Taxi) { out.retain(|t| *t != Told::Short) } if out.contains(&Told::TakeOff) { out.retain(|t| *t != Told::LineUp) } if out.contains(&Told::Clear) { out.retain(|t| matches!(t, Told::Clear)) } if out.len() > 1 { out.retain(|t| *t != Told::Roger) } out
}

#[cfg(test)]
mod tests {
    use super::*; use Told::*;
    fn told(s: &str) -> Vec<Told> { understand(&words(s)) }
    #[test] fn orders_are_found_in_what_is_typed() {
        for (s, want) in [
            ("turn left heading 330, descend and maintain 4,000", vec![Turn(330, -1), Level(4_000)]), ("climb and maintain FL120", vec![Level(12_000)]), ("Climb flight level 240, speed 250", vec![Level(24_000), Speed(250)]), ("climb and maintain 4k feet", vec![Level(4_000)]), ("descend to 3000 feet reduce speed to 180 knots", vec![Level(3_000), Speed(180)]), ("fly heading 040 maintain 2100 until established cleared ILS runway 35L", vec![Turn(40, 0), Level(2_100), Approach]),
            ("wind 340 at 9, runway 35L, cleared to land", vec![Land]), ("runway 35L cleared for take-off", vec![TakeOff]), ("fly runway heading, climb and maintain 5,000 feet, runway 35L, cleared for take off", vec![Level(5_000), TakeOff]), ("runway 35L, line up and wait", vec![LineUp]), ("go around, I say again, go around", vec![Around]), ("start-up and push back approved, facing north", vec![Push]),
            ("taxi to holding point runway 35L via A, B, hold short", vec![Taxi]), ("hold short of runway 35R", vec![Short]), ("hold position", vec![Hold]), ("continue taxi", vec![GoOn]), ("continue approach", vec![Continue]), ("cross runway 35R", vec![Cross]), ("cleared to Geneva via LSE, runway 35L, climb 5000 feet, squawk 3614", vec![Clear]), ("say altitude", vec![Ask("ask-height")]), ("say heading", vec![Ask("ask-heading")]), ("resume own navigation, direct Geneva", vec![Own]), ("contact departure, goodbye", vec![Bye]), ("maintain 210 knots", vec![Speed(210)]), ("nice weather today", vec![]), ("left 270", vec![Turn(270, -1)]),
        ] { assert_eq!(told(s), want, "{s}") }
    }
    #[test] fn the_flight_that_is_called_answers() {
        let m = |id, c: &str| Movement { id, call: c.into(), ..Default::default() }; let all = [m(1, "Swiss 482"), m(2, "Speedbird 330"), m(3, "Austrian 482")]; let who = |s: &str| called(&words(s), &all).map(|m| m.id);
        assert_eq!(who("Swiss 482, turn left heading 330"), Some(1)); assert_eq!(who("austrian 482 descend 4000"), Some(3)); assert_eq!(who("330 climb 5000"), Some(2)); assert_eq!(who("turn left heading 330"), None); assert_eq!(who("speedbird330, go around"), Some(2));
    }
}
