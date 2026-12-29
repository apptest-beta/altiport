//! The airliners that come and go: which body belongs to which flight, and its measures.

/// One kind of body. Metres; its middle is where it stands on its main wheels, except for the A320, whose middle is halfway along.
#[derive(Debug, PartialEq)] pub struct Frame { /// 0 for the A320, 1 for the long ones, 2 for the A380.
    pub size: u8, /// Half the span, and from the middle to the nose, to the tail and to the nose wheel.
    pub half: f64, pub nose: f64, pub tail: f64, pub base: f64, /// Half the distance between its main legs.
    pub track: f64, /// How much further back, out and up its front door is than an A320's whose nose is at the same place.
    pub door: [f64; 3], /// Where its lights are, metres right, up and back: the wing tips, the tail, above and below the body, the roots of the wings and the nose leg. Those on the left are mirrored.
    pub tip: [f32; 3], pub end: [f32; 3], pub top: f32, pub belly: f32, pub root: [f32; 3], pub leg: [f32; 3] }
pub const A320: Frame = Frame { size: 0, half: 17.1, nose: 18.8, tail: 18.8, base: 11.0, track: 3.8, door: [0.0; 3], tip: [17.0, 4.3, 2.6], end: [0.0, 5.3, 17.9], top: 6.15, belly: 1.55, root: [3.1, 2.1, -6.6], leg: [0.0, 1.75, -14.6] };
pub const B789: Frame = Frame { size: 1, half: 29.8, nose: 31.1, tail: 31.6, base: 25.9, track: 4.9, door: [0.9, 0.7, 1.25], tip: [29.4, 7.6, 11.2], end: [0.0, 6.4, 31.4], top: 8.3, belly: 2.1, root: [3.6, 3.3, -7.6], leg: [0.0, 2.3, -26.2] };
pub const B78X: Frame = Frame { nose: 34.1, tail: 34.2, base: 28.9, end: [0.0, 6.4, 34.0], leg: [0.0, 2.3, -29.2], ..B789 };
pub const A359: Frame = Frame { size: 1, half: 32.4, nose: 33.4, tail: 33.7, base: 28.8, track: 5.4, door: [0.95, 0.8, 1.5], tip: [31.6, 8.3, 9.6], end: [0.0, 6.9, 33.4], top: 9.45, belly: 2.45, root: [3.7, 3.4, -9.6], leg: [0.0, 2.6, -29.1] };
pub const A388: Frame = Frame { size: 2, half: 39.9, nose: 34.7, tail: 38.0, base: 29.6, track: 5.5, door: [2.2, 1.2, 1.7], tip: [39.5, 8.0, 14.0], end: [0.0, 7.6, 37.6], top: 9.1, belly: 1.9, root: [4.4, 4.0, -10.0], leg: [0.0, 2.6, -29.9] };
impl Frame { /// How far behind an A320's middle its own has to stand for its nose to be where the A320's would be.
    pub fn back(&self) -> f64 { self.nose - A320.nose } }

/// The airliners the player can fly: their measures, and how far behind the middle of the player's own model those have theirs.
pub fn flown(id: &str) -> Option<(&'static Frame, f64)> { Some(match id { "a320" => (&A320, 0.0), "b789" => (&B789, 2.13), "b78x" => (&B78X, 2.13), "a359" => (&A359, 0.66), "a388" => (&A388, 12.0), _ => return None }) }
/// How far ahead of the middle of the player's model an A320 would have its own if their noses were at the same place. Stands, stairs and bridges reckon from there.
pub fn mark(id: &str) -> f64 { flown(id).map_or(0.0, |(f, zero)| f.nose - zero - A320.nose) }
/// Longer than an A320.
pub fn big(id: &str) -> bool { flown(id).is_some_and(|f| f.0.size > 0) }

/// A body in the paint of one airline, and the name that airline goes by on the radio.
#[derive(Debug)] pub struct Liner { pub file: &'static str, pub call: &'static str, pub frame: &'static Frame }
const fn liner(file: &'static str, call: &'static str, frame: &'static Frame) -> Liner { Liner { file, call, frame } }
pub static NARROW: [Liner; 4] = [liner("a320-1", "Speedbird", &A320), liner("a320-0", "Scandinavian", &A320), liner("a320-2", "Swiss", &A320), liner("a320-3", "Austrian", &A320)];
pub static WIDE: [Liner; 10] = [liner("b789-baw", "Speedbird", &B789), liner("a359-qtr", "Qatari", &A359), liner("b789-dlh", "Lufthansa", &B789), liner("a359-fin", "Finnair", &A359), liner("b78x-sia", "Singapore", &B78X), liner("a359-afr", "Airfrans", &A359), liner("b789-klm", "KLM", &B789), liner("a359-cpa", "Cathay", &A359), liner("b78x-etd", "Etihad", &B78X), liner("b789-vir", "Virgin", &B789)];
pub static GIANT: [Liner; 2] = [liner("a388-uae", "Emirates", &A388), liner("a388-dlh", "Lufthansa", &A388)];
/// Everybody's body goes by their number alone, so that all who draw, name and hear them agree. Whoever hands out numbers picks one that fits.
pub fn liner_of(id: u32) -> &'static Liner { match id % 16 { 2 | 7 | 9 | 12 => &WIDE[(id / 16 * 4 + [2, 7, 9, 12].iter().position(|k| *k == id % 16).unwrap() as u32) as usize % WIDE.len()], 15 => &GIANT[id as usize / 16 % GIANT.len()], _ => &NARROW[id as usize % 4] } }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn every_kind_gets_its_turn() { let all: std::collections::HashSet<_> = (0..400).map(|i| liner_of(i).file).collect(); assert_eq!(all.len(), 16); assert!((0..64).filter(|i| liner_of(*i).frame.size == 2).count() == 4) }
}
