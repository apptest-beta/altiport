//! Its own program: the frame is shared by everything that runs at the same time.
use geo::*;
/// A place, a direction and an attitude stay what they are when the frame's zero moves from the Alps to Amsterdam.
#[test] fn the_frame_can_move() {
    let place = (48.9, 5.3, 9_000.0); let (p, q) = (to_map(place.0, place.1, place.2), attitude(place.0, place.1, 350.0, 2.0, -15.0)); assert_eq!(here(), Country::France);
    let t = rehome(52.3, 4.9); assert_eq!((home(), here()), ((52.3, 4.9), Country::Netherlands));
    assert!(t.point(p).distance(to_map(place.0, place.1, place.2)) < 1e-6); assert!((t.rot * q).angle_between(attitude(place.0, place.1, 350.0, 2.0, -15.0)) < 1e-6);
    let (a, b, h) = from_map(t.point(p)); assert!((a - place.0).abs() < 1e-9 && (b - place.1).abs() < 1e-9 && (h - place.2).abs() < 1e-4); assert!(to_map(52.3, 4.9, 0.0).length() < 1e-6 && (up_at(to_map(52.3, 4.9, 0.0)).y - 1.0).abs() < 1e-12);
}
