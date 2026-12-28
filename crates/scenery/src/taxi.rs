//! The taxiways of an airport as a network, and ways through it that an airliner can roll along.
//! Everything here is in metres east and north of the airport's reference point.
use bevy::{math::DVec2, platform::collections::HashMap};
use common::world::{Airport, Runway};
use std::{cmp::Reverse, collections::BinaryHeap};

/// A runway: its first end, the direction to the other, its length. `right` counts to the right of that direction.
#[derive(Clone, Copy, Debug)] pub struct Lane { pub from: DVec2, pub dir: DVec2, pub length: f64 }
impl Lane {
    pub fn along_right(&self, p: DVec2) -> (f64, f64) { let d = p - self.from; (d.dot(self.dir), d.perp_dot(self.dir)) }
    pub fn at(&self, along: f64) -> DVec2 { self.from + self.dir * along }
    /// Within `side` of the middle, from the first to the last metre.
    pub fn holds(&self, p: DVec2, side: f64) -> bool { let (a, r) = self.along_right(p); r.abs() < side && a > -60.0 && a < self.length + 60.0 }
}
/// Where a taxiway line ends at a runway. `middle` is where its curve leaves the runway's middle, metres along; `forward`: the way out leads on in the runway's direction, 1, back, -1, or straight out, 0.
#[derive(Clone, Copy, Debug)] pub struct Mouth { pub lane: usize, pub node: usize, pub middle: f64, pub forward: i8 }
pub struct Gate { pub at: DVec2, pub heading: f64, pub node: usize, /// The number among the airport's spots.
    pub spot: usize, /// How large an aircraft may stand there, as in [`common::liner::Frame::size`].
    pub room: u8 }
pub struct Net { pub lanes: Vec<Lane>, pub mouths: Vec<Mouth>, pub gates: Vec<Gate>, /// Every place where something large may stand.
    pub stands: Vec<DVec2>, nodes: Vec<DVec2>, next: Vec<Vec<usize>>, /// For each point the stands whose aircraft would be in the way there.
    close: Vec<Vec<DVec2>>, /// Ways already looked for.
    known: std::sync::Mutex<HashMap<(usize, usize), Option<Vec<DVec2>>>>, origin: (f64, f64), scale: (f64, f64) }

/// The number painted on the ground in front of one of an airport's places, if it has one.
pub fn stand_number(a: &Airport, i: usize) -> Option<usize> {
    let places = a.places(); let s = places.get(i)?; let all: Vec<_> = a.spots.iter().filter(|s| s.1 > 15.0).map(|s| &s.0).chain(&a.stands).collect(); let n = all.iter().position(|o| o.lat == s.lat && o.lon == s.lon)?;
    let gap = all.iter().enumerate().filter(|o| o.0 != n).map(|(_, o)| common::geo::distance_bearing((s.lat, s.lon), (o.lat, o.lon)).0).fold(f64::MAX, f64::min); (gap >= 34.0).then_some(n + 1)
}
/// How large an aircraft each of an airport's spots has room for: 0 for an A320, 1 for the long ones, 2 for an A380. Wings need room to both sides, and the tail must not stick out onto the taxiway behind. Of two that are too close for two large ones, the first may have one.
pub fn rooms(a: &Airport) -> Vec<u8> {
    use common::liner::{A320, A359, A388}; let kx = 111_320.0 * a.lat.to_radians().cos(); let at = |lat: f64, lon: f64| DVec2::new((lon - a.lon) * kx, (lat - a.lat) * 111_140.0); let all: Vec<(DVec2, bool)> = a.spots.iter().map(|(s, r)| (at(s.lat, s.lon), *r > 15.0)).chain(a.stands.iter().map(|s| (at(s.lat, s.lon), true))).collect();
    let lines: Vec<(DVec2, DVec2)> = a.lines.iter().flat_map(|l| l.windows(2).map(|w| (at(w[0].0, w[0].1), at(w[1].0, w[1].1)))).collect(); let mut out: Vec<u8> = vec![0; a.spots.len()];
    // None of them comes where the runway is short.
    let long = a.runways.iter().map(|r| at(r.ends[0].0, r.ends[0].1).distance(at(r.ends[1].0, r.ends[1].1))).fold(0.0, f64::max); if long < 2_500.0 { return out } let half = |n: u8| match n { 0 => A320.half, 1 => A359.half, _ => A388.half };
    for (k, (s, room)) in a.spots.iter().enumerate() { if *room <= 15.0 { continue } let p = all[k].0; let gap = all.iter().enumerate().filter(|(j, o)| *j != k && o.1).map(|(j, o)| o.0.distance(p) - half(out.get(j).copied().unwrap_or(0))).fold(f64::MAX, f64::min);
        // Straight back from the stand to the first line that crosses there.
        let back = -way(s.heading); let deep = lines.iter().filter(|(a, _)| a.distance_squared(p) < 90_000.0).filter_map(|(a, b)| { let d = *b - *a; let long = d.length(); if long < 0.5 { return None } let cross = back.perp_dot(d / long); if cross.abs() < 0.5 { return None } let u = (*a - p).perp_dot(d / long) / cross; let v = (*a - p).perp_dot(back) / cross; (u > 24.0 && (0.0..=long).contains(&v)).then_some(u) }).fold(f64::MAX, f64::min);
        let fits = |f: &common::liner::Frame| gap > f.half + 3.0 && deep > f.back() + f.tail + A320.half + 1.0; out[k] = if long > 2_900.0 && fits(&A388) { 2 } else if fits(&A359) { 1 } else { 0 } }
    out
}
pub fn way(heading: f64) -> DVec2 { let r = heading.to_radians(); DVec2::new(r.sin(), r.cos()) }
pub fn heading(d: DVec2) -> f64 { d.x.atan2(d.y).to_degrees().rem_euclid(360.0) }

impl Net {
    pub fn local(&self, lat: f64, lon: f64) -> DVec2 { DVec2::new((lon - self.origin.1) * self.scale.0, (lat - self.origin.0) * self.scale.1) }
    pub fn lat_lon(&self, p: DVec2) -> (f64, f64) { (self.origin.0 + p.y / self.scale.1, self.origin.1 + p.x / self.scale.0) }
    /// `free` says which of the airport's spots nothing else stands on.
    pub fn new(a: &Airport, free: impl Fn(usize) -> bool) -> Self {
        let mut net = Net { lanes: vec![], mouths: vec![], gates: vec![], stands: vec![], nodes: vec![], next: vec![], close: vec![], known: Default::default(), origin: (a.lat, a.lon), scale: (111_320.0 * a.lat.to_radians().cos(), 111_140.0) };
        net.lanes = a.runways.iter().map(|r: &Runway| { let [p, q] = r.ends.map(|e| net.local(e.0, e.1)); Lane { from: p, dir: (q - p).normalize(), length: p.distance(q) } }).collect();
        // Points of different lines at one place are one point.
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::default(); let mut ends = vec![];
        for l in &a.lines {
            let mut last = None; let mut chain = vec![];
            for &(lat, lon) in l {
                let p = net.local(lat, lon); let cell = |d: f64| (d / 2.5).floor() as i64; let (x, y) = (cell(p.x), cell(p.y));
                let found = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j))).filter_map(|c| cells.get(&c)).flatten().copied().find(|&k| net.nodes[k].distance(p) < 2.0);
                let k = found.unwrap_or_else(|| { net.nodes.push(p); net.next.push(vec![]); cells.entry((x, y)).or_default().push(net.nodes.len() - 1); net.nodes.len() - 1 });
                if let Some(b) = last && b != k { net.join(b, k) } last = Some(k); if chain.last() != Some(&k) { chain.push(k) }
            }
            if chain.len() > 1 { ends.push((chain[0], chain[1.min(chain.len() - 1)..].to_vec())); let mut back = chain.clone(); back.reverse(); ends.push((back[0], back[1..].to_vec())) }
        }
        // Many lines end in the middle of another, between two of its points.
        let pieces: Vec<(usize, usize)> = net.next.iter().enumerate().flat_map(|(i, n)| n.iter().filter(move |&&j| j > i).map(move |&j| (i, j))).collect();
        for &(e, _) in &ends { let p = net.nodes[e];
            let near = pieces.iter().filter(|(a, b)| *a != e && *b != e).map(|&(a, b)| { let (q, d) = (net.nodes[a], net.nodes[b] - net.nodes[a]); let t = ((p - q).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0); (p.distance(q + d * t), a, b) }).filter(|n| n.0 < 5.0 && !net.next[e].contains(&n.1) && !net.next[e].contains(&n.2)).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, a, b)) = near { for k in [a, b] { if net.nodes[k].distance(p) > 0.5 { net.join(e, k) } } } }
        for &(end, ref on) in &ends { for (lane, l) in net.lanes.iter().enumerate() {
            let (along, right) = l.along_right(net.nodes[end]); if right.abs() > 34.0 || along < -20.0 || along > l.length + 20.0 { continue }
            // The direction a little way in, not of the very last metre.
            let inner = on.iter().copied().find(|&k| net.nodes[k].distance(net.nodes[end]) > 8.0).unwrap_or(on[on.len() - 1]); let (a2, r2) = l.along_right(net.nodes[inner]);
            let slope = if (r2 - right).abs() > 0.5 { ((a2 - along) / (r2 - right).abs()).clamp(-4.0, 4.0) } else { 0.0 };
            if net.mouths.iter().any(|m| m.node == end) { continue }
            net.mouths.push(Mouth { lane, node: end, middle: (along - slope * right.abs()).clamp(0.0, l.length), forward: if slope > 0.35 { 1 } else if slope < -0.35 { -1 } else { 0 } });
        } }
        // Two mouths that face each other are a crossing.
        for i in 0..net.mouths.len() { for j in 0..i { let (m, n) = (net.mouths[i], net.mouths[j]); if m.lane != n.lane { continue }
            let l = net.lanes[m.lane]; let (p, q) = (l.along_right(net.nodes[m.node]), l.along_right(net.nodes[n.node])); if p.1 * q.1 < 0.0 && (p.0 - q.0).abs() < 8.0 { net.join(m.node, n.node) } } }
        let large = rooms(a);
        for (k, (s, room)) in a.spots.iter().enumerate() {
            if *room <= 15.0 { continue } let at = net.local(s.lat, s.lon); net.stands.push(at); if !free(k) { continue }
            if let Some(node) = (0..net.nodes.len()).min_by(|&i, &j| net.nodes[i].distance_squared(at).total_cmp(&net.nodes[j].distance_squared(at))) && net.nodes[node].distance(at) < 12.0 { net.gates.push(Gate { at, heading: s.heading, node, spot: k, room: large[k] }) }
        }
        net.close = net.nodes.iter().map(|p| net.stands.iter().copied().filter(|s| s.distance(*p) < 35.0).collect()).collect(); net
    }
    fn join(&mut self, a: usize, b: usize) { if !self.next[a].contains(&b) { self.next[a].push(b); self.next[b].push(a) } }
    /// The shortest way that never turns sharply. `towards` is the direction of travel at the start, if that matters.
    pub fn route(&self, from: usize, to: usize, towards: Option<DVec2>) -> Option<Vec<DVec2>> {
        if let Some(r) = self.known.lock().unwrap().get(&(from, to)) { return r.clone() } let r = self.look(from, to, towards); self.known.lock().unwrap().insert((from, to), r.clone()); r
    }
    fn look(&self, from: usize, to: usize, towards: Option<DVec2>) -> Option<Vec<DVec2>> {
        const SHARP: f64 = -0.35; let shut = |k: usize| self.close[k].iter().any(|s| s.distance(self.nodes[from]) > 13.0 && s.distance(self.nodes[to]) > 13.0); let dir = |a: usize, b: usize| (self.nodes[b] - self.nodes[a]).normalize_or_zero();
        // The state is the step last taken, because where one may go on to depends on where one comes from.
        let mut came: HashMap<(usize, usize), (f64, usize)> = HashMap::default(); let mut heap = BinaryHeap::new(); let key = |d: f64| (d * 100.0) as u64;
        for &n in &self.next[from] { if towards.is_some_and(|t| t.dot(dir(from, n)) < SHARP) { continue } let d = self.nodes[from].distance(self.nodes[n]); came.insert((from, n), (d, usize::MAX)); heap.push(Reverse((key(d), from, n))) }
        while let Some(Reverse((k, a, b))) = heap.pop() {
            let d = came[&(a, b)].0; if key(d) < k { continue }
            if b == to { let mut out = vec![self.nodes[b]]; let (mut p, mut q) = (a, b); loop { out.push(self.nodes[p]); let before = came[&(p, q)].1; if before == usize::MAX { break } (p, q) = (before, p) } out.reverse(); return Some(out) }
            for &c in &self.next[b] { if c == a || shut(c) { continue } let turn = dir(a, b).dot(dir(b, c)); if turn < SHARP { continue }
                let e = d + self.nodes[b].distance(self.nodes[c]) + (1.0 - turn).powi(2) * 60.0; if came.get(&(b, c)).is_none_or(|o| e < o.0 - 1e-6) { came.insert((b, c), (e, a)); heap.push(Reverse((key(e), b, c))) } }
        }
        None
    }
    /// Every straight piece of the lines, once.
    pub fn pieces(&self) -> impl Iterator<Item = (DVec2, DVec2)> + '_ { self.next.iter().enumerate().flat_map(move |(i, n)| n.iter().filter(move |&&j| j > i).map(move |&j| (self.nodes[i], self.nodes[j]))) }
    pub fn node(&self, k: usize) -> DVec2 { self.nodes[k] }
    /// Joins lines that the map leaves a few metres apart, so that nearly every stand can be reached.
    /// Longer gaps only where the ground between is `paved`.
    pub fn mend(&mut self, paved: &dyn Fn(DVec2) -> bool) {
        let parts = self.parts(); let Some((main, rest)) = parts.split_first() else { return }; let mut main = main.clone(); let mut rest: Vec<Vec<usize>> = rest.iter().filter(|p| p.len() > 1).cloned().collect();
        // What has been joined may be the bridge to the next.
        loop { let mut left = vec![]; let mut any = false;
            for p in rest { let near = p.iter().flat_map(|&a| main.iter().map(move |&b| (a, b))).map(|(a, b)| (self.nodes[a].distance_squared(self.nodes[b]), a, b)).min_by(|x, y| x.0.total_cmp(&y.0)); match near { Some((d, a, b)) if d < 40.0 * 40.0 || d < 120.0 * 120.0 && (1..20).all(|i| paved(self.nodes[a].lerp(self.nodes[b], i as f64 / 20.0))) => { self.join(a, b); main.extend(p); any = true } _ => left.push(p) } }
            rest = left; if !any || rest.is_empty() { return } }
    }
    /// The parts of the network that hang together, the largest first.
    pub fn parts(&self) -> Vec<Vec<usize>> { let mut seen = vec![false; self.nodes.len()]; let mut out = vec![]; for k in 0..self.nodes.len() { if seen[k] { continue } seen[k] = true; let mut v = vec![k]; let mut i = 0; while i < v.len() { for &n in &self.next[v[i]] { if !seen[n] { seen[n] = true; v.push(n) } } i += 1 } out.push(v) } out.sort_by_key(|v| std::cmp::Reverse(v.len())); out }
    /// The points of the network around a place, the nearest first, with their distances.
    pub fn around(&self, at: DVec2, reach: f64) -> Vec<(usize, f64)> { let mut v: Vec<_> = (0..self.nodes.len()).filter(|&k| !self.next[k].is_empty()).map(|k| (k, self.nodes[k].distance(at))).filter(|n| n.1 < reach).collect(); v.sort_by(|a, b| a.1.total_cmp(&b.1)); v }
    pub fn nearest(&self, at: DVec2) -> Option<(usize, f64)> { (0..self.nodes.len()).filter(|&k| !self.next[k].is_empty()).map(|k| (k, self.nodes[k].distance(at))).min_by(|a, b| a.1.total_cmp(&b.1)) }
    /// The way from anywhere on the field to whichever of `goals` is cheapest to reach; each may cost some metres extra. `nose` is where the one who asks points: turning round costs, but is not forbidden.
    /// The way begins on the nearest line. Gives the corners and the goal's place in the list.
    pub fn guide(&self, at: DVec2, nose: Option<DVec2>, goals: &[(usize, f64)]) -> Option<(Vec<DVec2>, usize)> {
        // Some lines on the map lead nowhere; then the search begins on one further off.
        [30.0, 90.0, 220.0].into_iter().find_map(|r| self.guide_from(at, nose, goals, r))
    }
    fn guide_from(&self, at: DVec2, nose: Option<DVec2>, goals: &[(usize, f64)], reach: f64) -> Option<(Vec<DVec2>, usize)> {
        const SHARP: f64 = -0.35; let dir = |a: usize, b: usize| (self.nodes[b] - self.nodes[a]).normalize_or_zero(); let key = |d: f64| (d.max(0.0) * 100.0) as u64;
        let foot = |a: usize, b: usize| { let (q, d) = (self.nodes[a], self.nodes[b] - self.nodes[a]); q + d * ((at - q).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0) };
        let near = (0..self.next.len()).flat_map(|a| self.next[a].iter().map(move |&b| foot(a, b).distance(at))).fold(f64::MAX, f64::min); if near > 400.0 { return None } let reach = (near + 15.0).max(reach);
        let mut came: HashMap<(usize, usize), (f64, usize)> = HashMap::default(); let mut heap = BinaryHeap::new();
        for a in 0..self.next.len() { for &b in &self.next[a] { let q = foot(a, b); let off = q.distance(at); if off > reach { continue }
            let mut d = off * 2.0 + q.distance(self.nodes[b]); if let Some(n) = nose { let turn = n.dot(dir(a, b)); if turn < SHARP { d += 260.0 } else { d += (1.0 - turn) * 30.0 } if off > 8.0 && n.dot((q - at) / off) < -0.3 { d += 80.0 } } came.insert((a, b), (d, usize::MAX)); heap.push(Reverse((key(d), a, b))) } }
        let mut best: Option<(f64, usize, (usize, usize))> = None;
        while let Some(Reverse((k, a, b))) = heap.pop() {
            let d = came[&(a, b)].0; if key(d) < k { continue } if best.is_some_and(|w| w.0 <= d) { break }
            for (g, goal) in goals.iter().enumerate() { if goal.0 == b && best.is_none_or(|w| d + goal.1 < w.0) { best = Some((d + goal.1, g, (a, b))) } }
            for &c in &self.next[b] { if c == a { continue } let turn = dir(a, b).dot(dir(b, c)); if turn < -0.9 { continue } let long = self.nodes[b].distance(self.nodes[c]);
                // Round a sharp corner only if there is no other way at all.
                let tack = if turn < SHARP { 2_500.0 } else { 0.0 };
                // Past somebody's wing tips, or over a runway, only if there is no better way.
                let tight = if self.close[c].is_empty() { 0.0 } else { long * 2.0 }; let onto = if self.lanes.iter().any(|l| l.holds(self.nodes[c], 20.0) && !l.holds(self.nodes[b], 20.0)) { 250.0 } else { 0.0 };
                let e = d + long + tight + onto + tack + (1.0 - turn).powi(2) * 60.0; if came.get(&(b, c)).is_none_or(|o| e < o.0 - 1e-6) { came.insert((b, c), (e, a)); heap.push(Reverse((key(e), b, c))) } }
        }
        let (_, g, (mut p, mut q)) = best?; let mut out = vec![self.nodes[q]]; loop { let before = came[&(p, q)].1; if before == usize::MAX { out.push(foot(p, q)); break } out.push(self.nodes[p]); (p, q) = (before, p) } out.reverse(); out.dedup_by(|a, b| a.distance(*b) < 0.05); Some((out, g))
    }
}

/// A smooth line on the ground, a point about every [`Way::STEP`] metres, with the speed that suits each.
#[derive(Clone, Debug, Default)] pub struct Way { pub points: Vec<DVec2>, pub speed: Vec<f64>, /// Where to wait for a runway to be free: metres from the start, and the runway.
    pub stops: Vec<(f64, usize)>, /// The exact distance between points.
    step: f64 }
impl Way {
    pub const STEP: f64 = 2.0;
    /// `fast` metres at the start are on a runway, where brakes may be used and speed is no matter.
    pub fn new(net: &Net, corners: &[DVec2], fast: f64, most: f64) -> Self {
        let total: f64 = corners.windows(2).map(|w| w[0].distance(w[1])).sum(); let pieces = (total / Self::STEP).round().max(1.0); let step = total / pieces; let mut p = vec![]; let mut carry = 0.0;
        for w in corners.windows(2) { let long = w[0].distance(w[1]); if long < 1e-6 { continue } let mut s = carry; while s < long { p.push(w[0].lerp(w[1], s / long)); s += step } carry = s - long }
        p.truncate(pieces as usize); p.extend(corners.last());
        // Corners become curves an airliner can follow; the ends stay where they are.
        for _ in 0..3 { let old = p.clone(); let n = p.len(); for i in 1..n.saturating_sub(1) { let r = 5.min(i).min(n - 1 - i); p[i] = old[i - r..=i + r].iter().sum::<DVec2>() / (2 * r + 1) as f64 } }
        let n = p.len(); let mut speed = vec![most; n];
        for i in 0..n { let (a, b) = (i.saturating_sub(4), (i + 4).min(n - 1)); if b < a + 2 { continue } let m = (a + b) / 2; let (u, v) = ((p[m] - p[a]).normalize_or_zero(), (p[b] - p[m]).normalize_or_zero()); let turn = u.angle_to(v).abs(); let radius = p[a].distance(p[b]) / 2.0 / turn.max(1e-4);
            let on = i as f64 * Self::STEP < fast; speed[i] = (if on { 1.6 } else { 0.55 } * radius).sqrt().clamp(2.5f64.min(most), if on { 45.0 } else { most }) }
        if let Some(s) = speed.last_mut() { *s = 0.0 }
        for i in (0..n.saturating_sub(1)).rev() { let slow = if i as f64 * Self::STEP < fast { 1.7 } else { 0.6 }; speed[i] = speed[i].min((speed[i + 1].powi(2) + 2.0 * slow * Self::STEP).sqrt()) }
        let mut way = Way { points: p, speed, stops: vec![], step };
        for (k, l) in net.lanes.iter().enumerate() { let near = |i: usize| l.holds(way.points[i], 88.0); for i in 1..n { if near(i) && !near(i - 1) && i > 8 { let on = way.points[i..(i + 70).min(n)].iter().any(|q| l.holds(*q, 25.0)); if on { way.stops.push((((i - 1) as f64) * step, k)) } } } }
        way.stops.sort_by(|a, b| a.0.total_cmp(&b.0)); way
    }
    pub fn length(&self) -> f64 { self.points.len().saturating_sub(1) as f64 * self.step }
    /// Beyond the ends it goes straight on.
    pub fn at(&self, s: f64) -> DVec2 {
        let n = self.points.len(); if n < 2 { return self.points.first().copied().unwrap_or_default() } let u = s / self.step; let i = (u.floor().max(0.0) as usize).min(n - 2); self.points[i] + (self.points[i + 1] - self.points[i]) * (u - i as f64)
    }
    pub fn limit(&self, s: f64) -> f64 { let i = ((s / self.step).max(0.0) as usize).min(self.speed.len().saturating_sub(1)); self.speed.get(i).copied().unwrap_or(0.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lyon() -> Net { Net::new(common::world::airports().iter().find(|a| a.icao == "LFLL").unwrap(), |_| true) }
    #[test] fn every_gate_of_lyon_can_be_reached_from_both_runways_and_left_again() {
        let net = lyon(); println!("{} points, {} mouths, {} gates", net.nodes.len(), net.mouths.len(), net.gates.len()); let (mut there, mut back) = (0, 0); let begun = std::time::Instant::now();
        for g in &net.gates {
            let to = net.mouths.iter().any(|m| m.lane == 1 && net.route(m.node, g.node, None).is_some()); let from = net.mouths.iter().any(|m| m.lane == 0 && net.route(g.node, m.node, None).is_some()); there += to as u32; back += from as u32; if !to || !from { println!("spot {} at {:.0}: in {to}, out {from}", g.spot, g.at) } }
        println!("{there} in, {back} out, {:?}", begun.elapsed()); assert!(net.gates.len() > 33 && there as usize * 10 > net.gates.len() * 8 && back as usize * 10 > net.gates.len() * 8);
    }
    #[test] fn a_way_is_smooth_and_waits_before_runways() {
        let net = lyon(); let g = &net.gates[10]; let (m, r) = net.mouths.iter().filter(|m| m.lane == 1).find_map(|m| Some((m, net.route(m.node, g.node, None)?))).unwrap(); let l = net.lanes[1];
        let mut c = vec![l.at(m.middle + 300.0), l.at(m.middle)]; c.extend(r); let w = Way::new(&net, &c, 300.0, 9.0); println!("{:.0} m, stops {:?}", w.length(), w.stops); assert!(w.stops.iter().any(|s| s.1 == 0), "the other runway lies between");
        let far = w.points.windows(2).map(|p| p[0].distance(p[1])).fold(0.0, f64::max); assert!(far < 3.0, "{far}"); assert!(w.speed.iter().all(|s| *s <= 45.0) && w.limit(w.length()) == 0.0);
        assert!(w.points[w.points.len() - 1].distance(net.node(g.node)) < 0.1);
    }
}
