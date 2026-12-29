//! What is said on the radio, once as it is written on the page and once in the words that are heard. The patterns are listed in docs/radio-phrases.md.

/// One sentence, or a part of one, both ways.
#[derive(Clone, Debug, Default, PartialEq)] pub struct Words { pub text: String, pub spoken: String }
impl Words {
    pub fn new(text: impl Into<String>, spoken: impl Into<String>) -> Self { Self { text: text.into(), spoken: spoken.into() } }
    /// About how long it takes to say, seconds.
    pub fn seconds(&self) -> f64 { let long = if self.spoken.is_empty() { &self.text } else { &self.spoken }; 0.9 + long.split_whitespace().count() as f64 * 0.34 }
}
/// Fills a sentence in. `{a}` stands for a part, `[…]` is only written, `<…>` only heard, and the rest is heard without its signs.
pub fn fill(pattern: &str, parts: &[(&str, &Words)]) -> Words {
    let (mut text, mut spoken) = (String::new(), String::new()); let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        let close = match c { '{' => '}', '[' => ']', '<' => '>', _ => { let end = rest.find(['{', '[', '<']).unwrap_or(rest.len()); let piece = &rest[..end]; text.push_str(piece); spoken.push_str(&heard(piece)); rest = &rest[end..]; continue } };
        let end = rest.find(close).expect("a pattern is closed"); let inner = &rest[1..end]; rest = &rest[end + 1..];
        match c { '[' => text.push_str(inner), '<' => { spoken.push(' '); spoken.push_str(inner); spoken.push(' ') }
            _ => { let w = parts.iter().find(|p| p.0 == inner).unwrap_or_else(|| panic!("{inner} is missing in {pattern}")).1; text.push_str(&w.text); spoken.push(' '); spoken.push_str(&w.spoken); spoken.push(' ') } }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ","); Words { text: text.trim_end_matches([',', ' ']).into(), spoken: spoken.split_whitespace().collect::<Vec<_>>().join(" ") }
}
fn heard(s: &str) -> String { s.to_lowercase().replace("take-off", "takeoff").replace("straight-in", "straight in").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect() }
/// With a capital at the beginning.
pub fn big(s: &str) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }

/// Digits one by one, letters by their ICAO names.
pub fn spell(s: &str) -> String {
    const LETTERS: [&str; 26] = ["alfa", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliett", "kilo", "lima", "mike", "november", "oscar", "papa", "quebec", "romeo", "sierra", "tango", "uniform", "victor", "whiskey", "xray", "yankee", "zulu"];
    const DIGITS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    s.chars().filter_map(|c| match c { '0'..='9' => Some(DIGITS[c as usize - 48]), 'A'..='Z' => Some(LETTERS[c as usize - 65]), '.' => Some("decimal"), '-' | '−' if s.starts_with(c) => Some("minus"), _ => None }).collect::<Vec<_>>().join(" ")
}
pub fn number(n: impl ToString) -> Words { let t = n.to_string(); let s = spell(&t); Words::new(t, s) }
pub fn letter(hour: f64) -> Words { let c = (b'A' + (hour.max(0.0) as u8) % 26) as char; Words::new(c, spell(&c.to_string())) }
pub fn runway(name: &str) -> Words {
    let digits: String = name.chars().filter(char::is_ascii_digit).collect(); let side = match name.chars().last() { Some('L') => " left", Some('R') => " right", Some('C') => " center", _ => "" }; Words::new(name, spell(&digits) + side)
}
/// Thousands and hundreds of feet, or a flight level above the height where levels begin.
pub fn height(ft: f64) -> Words {
    let ft = (ft / 100.0).round() as u32 * 100; if ft >= 10_000 { let l = ft / 100; return Words::new(format!("flight level {l:03}"), format!("flight level {}", spell(&format!("{l:03}")))) }
    let (k, h) = (ft / 1000, ft % 1000 / 100); let mut s = vec![]; if k > 0 { s.push(format!("{} thousand", spell(&k.to_string()))) } if h > 0 { s.push(format!("{} hundred", spell(&h.to_string()))) } if s.is_empty() { s.push("zero".into()) }
    Words::new(format!("{} feet", if k > 0 { format!("{k},{:03}", h * 100) } else { ft.to_string() }), format!("{} feet", s.join(" ")))
}
/// A magnetic heading; north is 360.
pub fn heading(deg: f64) -> Words { let h = (deg.rem_euclid(360.0) / 10.0).round() as u32 * 10; let t = format!("{:03}", if h == 0 { 360 } else { h }); let s = spell(&t); Words::new(t, s) }
pub fn qnh(hpa: f64) -> Words { let n = hpa.floor() as u32; Words::new(format!("QNH {n}"), format!("qnh {}", spell(&n.to_string()))) }
/// Megahertz; nothing where the real one is not known.
pub fn frequency(mhz: Option<f64>) -> Words { mhz.map_or(Words::default(), |f| { let t = format!("{f:.3}"); let s = spell(&t); Words::new(t, s) }) }
pub fn wind(from: f64, kt: f64, gust_kt: f64) -> Words {
    if kt < 1.5 { return Words::new("wind calm", "wind calm") } let d = (from.rem_euclid(360.0) / 10.0).round() as u32 * 10; let d = format!("{:03}", if d == 0 { 360 } else { d }); let k = format!("{:.0}", kt);
    let gusts = gust_kt.round() >= kt.round() + 8.0; let g = format!("{gust_kt:.0}");
    Words::new(format!("wind {d} degrees, {k} knots{}", if gusts { format!(", gusting {g}") } else { String::new() }), format!("wind {} degrees {}{} knots", spell(&d), spell(&k), if gusts { format!(" gusting {}", spell(&g)) } else { String::new() }))
}
/// North, east, south or west.
pub fn quarter(deg: f64) -> Words { let q = ["north", "east", "south", "west"][((deg.rem_euclid(360.0) + 45.0) / 90.0) as usize % 4]; Words::new(q, q) }

/// The type as crews say it on the radio.
pub fn kind(aircraft: &str) -> &'static str { match aircraft { "b789" => "Boeing 787-9", "b78x" => "Boeing 787-10", "a359" => "A350", "a388" => "A380", _ => "A320" } }
/// How the aircraft is called: in full, and as it is shortened once a station has answered.
#[derive(Clone, Debug, Default, PartialEq)] pub struct Call { pub long: Words, pub short: Words }
/// An airliner has its airline's name and a flight number, others the letters painted on them.
pub fn callsign(aircraft: &str, livery: Option<&str>, dice: u64) -> Call {
    let paint = livery.unwrap_or_else(|| common::sim::aircraft(aircraft).paints.first().map_or("", |p| p.0));
    if common::liner::flown(aircraft).is_some() {
        let name = [("Scandinavian", "Scandinavian"), ("British", "Speedbird"), ("Swiss", "Swiss"), ("Austrian", "Austrian"), ("Delta", "Delta"), ("American", "American"), ("KLM", "KLM"), ("DLH", "Lufthansa"), ("Lufthansa", "Lufthansa"), ("THY", "Turkish"), ("TOM", "Tomjet"), ("BAW", "Speedbird"), ("SIA", "Singapore"), ("Singapore", "Singapore"), ("ANA", "All Nippon"), ("AFR", "Airfrans"), ("Air France", "Airfrans"), ("FIN", "Finnair"), ("QTR", "Qatari"), ("CPA", "Cathay"), ("ETH", "Ethiopian"), ("HVN", "Vietnam"), ("Emirates", "Emirates"), ("Qantas", "Qantas"), ("Etihad", "Etihad"), ("Malaysia", "Malaysian"), ("AirChina", "Air China")].iter().find(|n| paint.starts_with(n.0)).map_or("Scandinavian", |n| n.1); let n = 200 + dice % 700;
        let w = Words::new(format!("{name} {n}"), format!("{} {}", name.to_lowercase(), spell(&n.to_string()))); return Call { long: w.clone(), short: w }
    }
    // "OH-CTL (HD livery)", "Bouloc Charlie (F-GOCC)", "N35799 (HD livery)".
    let letters = |s: &str| { let s = s.trim_matches(['(', ')']); let fine = s.len() >= 5 && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-') && (s.contains('-') || s.starts_with('N')); fine.then(|| s.to_string()) };
    let reg = paint.split_whitespace().find_map(letters).unwrap_or_else(|| match aircraft { "dr400" => "F-GNNE", "pc6" => "F-JEEP", "dhc6" => "F-ALTI", _ => "F-ALTI" }.into());
    let plain: String = reg.chars().filter(|c| *c != '-').collect(); let short: String = plain.chars().take(1).chain(plain.chars().skip(plain.len() - 2)).collect();
    Call { long: Words::new(reg, spell(&plain)), short: Words::new(format!("{}-{}", &short[..1], &short[1..]), spell(&short)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn numbers_are_said_one_by_one() {
        assert_eq!(runway("35L").spoken, "three five left"); assert_eq!(height(4500.0), Words::new("4,500 feet", "four thousand five hundred feet")); assert_eq!(height(12_000.0).spoken, "flight level one two zero"); assert_eq!(heading(2.0).text, "360");
        assert_eq!(wind(238.0, 12.0, 25.0).spoken, "wind two four zero degrees one two gusting two five knots"); assert_eq!(wind(238.0, 1.0, 2.0).text, "wind calm"); assert_eq!(frequency(Some(120.45)).spoken, "one two zero decimal four five zero"); assert_eq!(number(-3).spoken, "minus three");
    }
    #[test] fn a_sentence_is_written_one_way_and_heard_another() {
        let w = fill("{cs}, wind {w}, runway {r}, cleared for take-off[, Lyon Tower]", &[("cs", &Words::new("SAS 1", "scandinavian one")), ("w", &number(3)), ("r", &runway("04"))]);
        assert_eq!(w, Words::new("SAS 1, wind 3, runway 04, cleared for take-off, Lyon Tower", "scandinavian one wind three runway zero four cleared for takeoff"));
    }
    #[test] fn everybody_has_a_name() {
        assert_eq!(callsign("b789", Some("KLM KLM Royal Dutch Airlines (PH-BHP)"), 0).long.text, "KLM 200"); assert!(callsign("a388", None, 5).long.text.starts_with("Emirates ")); assert!(callsign("a359", Some("CPA Cathay Pacific Airways"), 9).long.text.starts_with("Cathay "));
        for m in common::sim::AIRCRAFT.iter().filter(|m| m.seats > 100) { for p in m.paints { let c = callsign(m.id, Some(p.0), 7).long; assert!(c.text.chars().any(|k| k.is_ascii_digit()) && !c.text.contains('-'), "{}: {}", p.0, c.text) } }
        assert!(callsign("a320", None, 251).long.text == "Scandinavian 451"); assert_eq!(callsign("a320", Some("British Airways (G-TTNR)"), 0).long.spoken, "speedbird two zero zero");
        let c = callsign("c172p", None, 0); assert_eq!((c.long.text.as_str(), c.short.text.as_str(), c.short.spoken.as_str()), ("OH-CTL", "O-TL", "oscar tango lima")); assert_eq!(callsign("dr400", None, 0).long.text, "F-GNNE"); assert_eq!(callsign("pc6", Some("Bouloc Charlie (F-GOCC)"), 0).long.text, "F-GOCC"); assert_eq!(callsign("dhc6", None, 0).long.text, "F-ALTI"); assert_eq!(callsign("c172p", Some("N35799 (HD livery)"), 0).long.text, "N35799");
    }
}
