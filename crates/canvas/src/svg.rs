//! The part of SVG that cockpit drawings use, read the way FlightGear's own reader does.
use crate::{El, HOME, Kind};
use roxmltree::{Document, Node};
use std::collections::HashMap;

const INK: &str = "http://www.inkscape.org/namespaces/inkscape";
const POD: &str = "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd";
struct Reader<'a> { clips: HashMap<String, [f64; 4]>, font: &'a dyn Fn(&str, &str, &str) -> String }

pub fn read(into: &El, text: &str, font: &dyn Fn(&str, &str, &str) -> String) -> Result<(), String> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }; let doc = Document::parse_with_options(text, options).map_err(|e| e.to_string())?; let root = doc.root_element(); if root.tag_name().name() != "svg" { return Err("not an SVG drawing".into()) }
    let mut r = Reader { clips: HashMap::new(), font };
    for d in root.descendants().filter(|n| matches!(n.tag_name().name(), "clipPath" | "mask")) { if let (Some(id), Some(b)) = (d.attribute("id"), d.children().find(|n| n.tag_name().name() == "rect")) { let n = |k| measure(b.attribute(k)).unwrap_or(0.0); r.clips.insert(id.into(), [n("x"), n("y"), n("x") + n("width"), n("y") + n("height")]); } }
    for n in root.children().filter(Node::is_element) { r.element(into, n, &doc) } Ok(())
}
fn measure(s: Option<&str>) -> Option<f64> { let s = s?.split_whitespace().next()?; if let Some(p) = s.strip_suffix('%') { return p.parse::<f64>().ok().map(|v| v / 100.0) } s.strip_suffix("px").unwrap_or(s).parse().ok() }
fn styles(n: Node) -> HashMap<String, String> {
    let mut m = HashMap::new(); for k in ["fill", "stroke", "stroke-width", "fill-opacity", "stroke-opacity", "font-size", "font-family", "font-weight", "text-anchor", "display"] { if let Some(v) = n.attribute(k) { m.insert(k.to_string(), v.to_string()); } }
    for p in n.attribute("style").unwrap_or("").split(';') { if let Some((k, v)) = p.split_once(':') { m.insert(k.trim().into(), v.trim().into()); } } m
}
/// Every number in a list, also where only a sign or a second point parts them.
fn numbers(s: &str) -> Vec<f64> {
    let b = s.as_bytes(); let mut out = vec![]; let mut i = 0;
    while i < b.len() {
        let from = i; if matches!(b[i], b'-' | b'+') { i += 1 } let mut dot = false; let digits = i; while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b'.' && !dot)) { dot |= b[i] == b'.'; i += 1 }
        if i == digits { i = from + 1; continue }
        if i < b.len() && matches!(b[i], b'e' | b'E') { let mut j = i + 1; if j < b.len() && matches!(b[j], b'-' | b'+') { j += 1 } if j < b.len() && b[j].is_ascii_digit() { while j < b.len() && b[j].is_ascii_digit() { j += 1 } i = j } }
        if let Ok(v) = s[from..i].parse() { out.push(v) }
    }
    out
}
fn outline(d: &str) -> (Vec<u8>, Vec<f64>) {
    let (mut cmds, mut coords) = (vec![], vec![]); let mut rest = d;
    while let Some(i) = rest.find(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E') {
        let c = rest.as_bytes()[i]; rest = &rest[i + 1..]; let end = rest.find(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E').unwrap_or(rest.len()); let rel = c.is_ascii_lowercase() as u8;
        let (mut cmd, takes) = match c | 32 { b'z' => { cmds.push(0); continue } b'm' => (2, 2), b'l' => (4, 2), b'h' => (6, 1), b'v' => (8, 1), b'q' => (10, 4), b'c' => (12, 6), b't' => (14, 2), b's' => (16, 4), b'a' => (0, 7), _ => continue };
        // Flags of an arc may be written without spaces, which these drawings never do.
        for a in numbers(&rest[..end]).chunks_exact(takes) {
            if takes == 7 { cmds.push(match (a[3] != 0.0, a[4] != 0.0) { (true, true) => 22, (true, false) => 24, (false, true) => 18, _ => 20 } + rel); coords.extend([a[0], a[1], a[2], a[5], a[6]]) } else { cmds.push(cmd + rel); coords.extend(a); if cmd == 2 { cmd = 4 } }
        }
        rest = &rest[end..];
    }
    (cmds, coords)
}
impl Reader<'_> {
    fn element(&self, up: &El, n: Node, doc: &Document) {
        let style = styles(n); if style.get("display").is_some_and(|d| d == "none") { return }
        let id = n.attribute("id").unwrap_or("");
        let e = match n.tag_name().name() {
            "g" => { let e = up.add(Kind::Group, id); self.clip(&e, n); for k in n.children().filter(Node::is_element) { self.element(&e, k, doc) } e }
            "path" | "rect" | "circle" | "ellipse" => {
                let e = up.add(Kind::Path, id); self.clip(&e, n); let v = |k| measure(n.attribute(k)).unwrap_or(0.0);
                match n.tag_name().name() {
                    "path" => { let (c, p) = outline(n.attribute("d").unwrap_or("")); e.set_path(c, p) }
                    "rect" => { let (a, b) = (measure(n.attribute("rx")), measure(n.attribute("ry"))); e.rect(v("x"), v("y"), v("width"), v("height"), a.or(b).map(|_| (a.or(b).unwrap(), b.or(a).unwrap()))) }
                    "circle" => e.ellipse(v("r"), v("r"), v("cx"), v("cy")), _ => e.ellipse(v("rx"), v("ry"), v("cx"), v("cy")),
                }
                e.set("stroke-width", &measure(style.get("stroke-width").map(|s| s.as_str())).unwrap_or(1.0).to_string());
                for k in ["fill", "fill-opacity", "stroke", "stroke-opacity", "stroke-linecap", "stroke-linejoin", "stroke-dasharray"] { if let Some(v) = style.get(k) { if v != "none" || matches!(k, "fill" | "stroke") { e.set(k, v) } } } e
            }
            "text" => return self.text(up, n, &style),
            "use" => { let link = n.attributes().find(|a| a.name() == "href").map(|a| a.value().trim_start_matches('#').to_string()); let Some(of) = link.and_then(|l| doc.descendants().find(|d| d.attribute("id") == Some(&l))) else { return }; let e = up.add(Kind::Group, id); self.element(&e, of, doc); e }
            _ => return,
        };
        self.finish(&e, n);
    }
    fn clip(&self, e: &El, n: Node) { if let Some(c) = n.attribute("clip-path").or(n.attribute("mask")).and_then(|c| self.clips.get(c.trim_start_matches("url(#").trim_end_matches(')'))) { e.set("clip", &format!("rect({},{},{},{})", c[1], c[2], c[3], c[0])) } }
    fn finish(&self, e: &El, n: Node) { self.moves(e, n); e.set_offset(measure(n.attribute((INK, "transform-center-x"))), measure(n.attribute((INK, "transform-center-y"))).map(|v| -v)); e.update_centre(); e.reserve_turn() }
    fn moves(&self, e: &El, n: Node) {
        // Written outermost first, while the element applies its first transform first.
        let mut all = vec![]; let mut rest = n.attribute("transform").unwrap_or("");
        while let (Some(a), Some(b)) = (rest.find('('), rest.find(')')) {
            let v = numbers(&rest[a..b]); let get = |i: usize| v.get(i).copied().unwrap_or(0.0); let mut m = HOME;
            match rest[..a].trim_matches([' ', ',', '\n', '\t']) {
                "translate" => { m[4] = get(0); m[5] = get(1) } "scale" => { m[0] = get(0); m[3] = v.get(1).copied().unwrap_or(m[0]) } "matrix" if v.len() == 6 => m.copy_from_slice(&v),
                "rotate" => { let (s, c) = get(0).to_radians().sin_cos(); let (x, y) = (get(1), get(2)); m = [c, s, -s, c, -x * c + y * s + x, -x * s - y * c + y] } _ => {}
            }
            all.push(m); rest = &rest[b + 1..];
        }
        for m in all.into_iter().rev() { e.transform(m); }
    }
    fn text(&self, up: &El, n: Node, style: &HashMap<String, String>) {
        let spans: Vec<Node> = n.children().filter(|c| c.tag_name().name() == "tspan").collect(); let id = n.attribute("id").unwrap_or("");
        let words = |n: Node| n.descendants().filter(Node::is_text).filter_map(|t| t.text()).collect::<String>();
        let one = |up: &El, id: &str, span: Node, line: usize, alone: bool| {
            let e = up.add(Kind::Text, id); e.set_text(&words(span)); if alone { self.clip(&e, n) }
            let mut look = style.clone(); look.extend(styles(span)); let size = measure(look.get("font-size").map(|s| s.as_str())).unwrap_or(24.0);
            let x = measure(span.attribute("x").or(n.attribute("x"))).unwrap_or(0.0); let mut y = measure(span.attribute("y").or(n.attribute("y"))).unwrap_or(0.0); if span.attribute("y").is_none() && span.attribute((POD, "role")) == Some("line") { y += line as f64 * 1.25 * size }
            if x != 0.0 || y != 0.0 { e.transform([1.0, 0.0, 0.0, 1.0, x, y]); } if alone { self.moves(&e, n) }
            let get = |k: &str| look.get(k).map(|s| s.trim_matches(['\'', '"'])).unwrap_or("");
            e.set("alignment", match get("text-anchor") { "end" => "right-baseline", "middle" => "center-baseline", _ => "left-baseline" }); e.set("fill", if get("fill").is_empty() { "#000000" } else { get("fill") }); e.set_font(&(self.font)(get("font-family"), get("font-weight"), get("font-style"))); e.set_size(size, 1.0); e.update_centre(); e.reserve_turn();
        };
        match spans.len() { 0 => one(up, id, n, 0, true), 1 => one(up, if id.is_empty() { spans[0].attribute("id").unwrap_or("") } else { id }, spans[0], 0, true), _ => { let g = up.add(Kind::Group, id); self.clip(&g, n); for (i, s) in spans.iter().enumerate() { one(&g, s.attribute("id").unwrap_or(""), *s, i, false) } self.finish(&g, n) } }
    }
}
