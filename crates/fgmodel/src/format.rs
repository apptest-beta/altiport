//! `printf` for the format strings model files use.
pub enum Arg { Num(f64), Str(String) }
impl Arg {
    fn num(&self) -> f64 { match self { Arg::Num(v) => *v, Arg::Str(s) => s.trim().parse().unwrap_or(0.0) } }
    fn text(&self) -> String { match self { Arg::Num(v) => format!("{v}"), Arg::Str(s) => s.clone() } }
}

pub fn printf(format: &str, args: &[Arg]) -> String {
    let (mut out, mut args) = (String::new(), args.iter());
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' { out.push(c); continue }
        if chars.next_if_eq(&'%').is_some() { out.push('%'); continue }
        let mut flags = String::new();
        while let Some(f) = chars.next_if(|c| "-+ 0#".contains(*c)) { flags.push(f) }
        let mut digits = || { let mut n = 0; while let Some(d) = chars.next_if(char::is_ascii_digit) { n = (n * 10 + d.to_digit(10).unwrap() as usize).min(64) } n };
        let width = digits();
        let precision = chars.next_if_eq(&'.').map(|_| { let mut n = 0; while let Some(d) = chars.next_if(char::is_ascii_digit) { n = (n * 10 + d.to_digit(10).unwrap() as usize).min(17) } n });
        while chars.next_if(|c| "lhqLz".contains(*c)).is_some() {}
        let Some(kind) = chars.next() else { break };
        let Some(arg) = args.next() else { continue };
        let mut body = match kind {
            'd' | 'i' | 'u' => { let v = arg.num().trunc() as i64; let d = format!("{:0>1$}", v.unsigned_abs(), precision.unwrap_or(1)); if v < 0 { format!("-{d}") } else { d } }
            'f' | 'F' => format!("{:.*}", precision.unwrap_or(6), arg.num()),
            'e' | 'E' => format!("{:.*e}", precision.unwrap_or(6), arg.num()),
            'g' | 'G' => { let s = format!("{:.*}", precision.unwrap_or(6), arg.num()); if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s } }
            _ => { let s = arg.text(); precision.map_or(s.clone(), |p| s.chars().take(p).collect()) }
        };
        if flags.contains('+') && "difFeEgG".contains(kind) && !body.starts_with('-') { body.insert(0, '+') }
        let pad = width.saturating_sub(body.chars().count());
        if flags.contains('-') { out += &body; out += &" ".repeat(pad) }
        else if flags.contains('0') && kind != 's' { let at = usize::from(body.starts_with(['-', '+'])); body.insert_str(at, &"0".repeat(pad)); out += &body }
        else { out += &" ".repeat(pad); out += &body }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn like_c() {
        assert_eq!(printf("%3d%%", &[Arg::Num(45.7)]), " 45%");
        assert_eq!(printf("%05.1f|%-4s|%s", &[Arg::Num(-2.25), Arg::Str("ab".into()), Arg::Str("on".into())]), "-02.2|ab  |on");
        assert_eq!(printf("Flaps %.0f°", &[Arg::Num(10.0)]), "Flaps 10°");
    }
}
