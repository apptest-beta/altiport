//! The sea. No list of lakes and rivers has it, so its shore is read from the height surveys: France's ends at the water, and elsewhere the coarse heights fall to nothing.
use super::*;
use std::collections::HashMap;

/// Points of the shore survey along a tile's side.
const SIDE: usize = 512;
/// How far it reaches over the tile's edges, so that neighbours overlap.
const OVER: usize = 2;
const ALL: usize = SIDE + 2 * OVER;

impl Inner {
    /// The sea in a tile of zoom 12.
    pub(crate) fn sea(&self, t: Tile) -> Result<Vec<Water>, String> {
        // Most of the country lies high above it.
        let mut up = t; while up.z > SURVEY_ZOOM - 2 { up = up.parent() } if self.heights(up)?.min > 3.0 { return Ok(vec![]) }
        self.kept(if lands(t).contains(&Land::French) { "shore" } else { "sea" }, t, || {
            let far = self.far(t)?; let coast = offshore(&far, t); let cell = |i: usize| (i as f64 + 0.5 - OVER as f64) / SIDE as f64 * CELLS as f64;
            let mut wet = vec![0f32; ALL * ALL]; let mut low = false;
            for j in 0..ALL { for i in 0..ALL { let sea = coast(cell(i), cell(j)); low |= sea; if sea { wet[j * ALL + i] = 1.0 } } }
            if !low { return Ok(vec![]) }
            let all = lands(t);
            if all.contains(&Land::Spanish) { for (w, h) in wet.iter_mut().zip(self.es_shore(t, SIDE, OVER)?) { if h.is_finite() { *w = 0.0 } } }
            if all.contains(&Land::French) && (0..=CELLS).any(|j| (0..=CELLS).any(|i| far(i as f64, j as f64) > 0.0)) {
                let w = 2.0 * HALF / (1u64 << t.z) as f64; let (x, y, o) = (t.x as f64 * w - HALF, HALF - t.y as f64 * w, w * OVER as f64 / SIDE as f64);
                let b = self.download(&format!("https://data.geopf.fr/wms-r/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&STYLES=&CRS=EPSG:3857&LAYERS=ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES&FORMAT=image/x-bil;bits=32&WIDTH={ALL}&HEIGHT={ALL}&BBOX={},{},{},{}", x - o, y - w - o, x + w + o, y + o))?;
                if b.len() != ALL * ALL * 4 { return Err(format!("shore {t:?}: {}", String::from_utf8_lossy(&b[..b.len().min(160)]))) }
                // Beyond the border the survey ends too, but there the land goes on. Off some towns it goes on over the water and under it: that is sea all the same.
                for (w, h) in wet.iter_mut().zip(bytemuck::pod_collect_to_vec::<u8, f32>(&b)) { if h > 0.45 { *w = 0.0 } }
            }
            let point = |p: [f32; 2]| t.lat_lon((p[0] as f64 + 0.5 - OVER as f64) / SIDE as f64, (p[1] as f64 + 0.5 - OVER as f64) / SIDE as f64);
            Ok(shores(&wet, ALL).into_iter().map(|rings| Water { name: String::new(), levels: rings.iter().map(|r| vec![0.0; r.len()]).collect(), rings: rings.into_iter().map(|r| r.into_iter().map(point).collect()).collect(), level_m: 0.0, flowing: false }).collect())
        })
    }
}
/// Whether a place without a survey is sea: the coarse heights reach nothing within about sixty metres of it. Takes places in cells of the tile.
pub(crate) fn offshore<'a>(far: &'a (impl Fn(f64, f64) -> f32 + 'a), t: Tile) -> impl Fn(f64, f64) -> bool + 'a {
    let d = 60.0 / t.width() * CELLS as f64;
    move |x, y| [(0.0, 0.0), (d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)].iter().any(|&(a, b)| far(x + a, y + b) <= 0.3)
}
/// The outlines of the wet parts of a picture `n` wide, each followed by its islands, in pixels. Specks are left out.
fn shores(wet: &[f32], n: usize) -> Vec<Vec<Vec<[f32; 2]>>> {
    let mut f = wet.to_vec();
    for _ in 0..2 { let old = f.clone(); for j in 0..n { for i in 0..n { let mut s = 0.0; for (a, b) in [(0i64, 0i64), (1, 0), (-1, 0), (0, 1), (0, -1)] { s += old[(j as i64 + b).clamp(0, n as i64 - 1) as usize * n + (i as i64 + a).clamp(0, n as i64 - 1) as usize] } f[j * n + i] = s / 5.0 } } }
    for k in 0..n { for at in [k, (n - 1) * n + k, k * n, k * n + n - 1] { f[at] = 0.0 } }
    // Lines between the wet and the dry corners of each square of four pixels. A line leaves where the way round the square goes from wet to dry and ends where it next gets wet.
    let mut next: HashMap<usize, usize> = HashMap::new(); let mut places: HashMap<usize, [f32; 2]> = HashMap::new();
    for j in 0..n - 1 { for i in 0..n - 1 {
        let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]; let v = c.map(|(x, y)| f[y * n + x]); let w = v.map(|v| v > 0.5); if w == [true; 4] || w == [false; 4] { continue }
        let edge = [2 * (j * n + i), 2 * (j * n + i + 1) + 1, 2 * ((j + 1) * n + i), 2 * (j * n + i) + 1];
        for k in 0..4 { let m = (k + 1) % 4; if w[k] == w[m] { continue }
            let u = (0.5 - v[k]) / (v[m] - v[k]); places.insert(edge[k], [c[k].0 as f32 + (c[m].0 as f32 - c[k].0 as f32) * u, c[k].1 as f32 + (c[m].1 as f32 - c[k].1 as f32) * u]);
            if w[k] { let end = (1..4).map(|s| (k + s) % 4).find(|&e| !w[e] && w[(e + 1) % 4]).unwrap(); next.insert(edge[k], edge[end]); } }
    } }
    let mut starts: Vec<usize> = next.keys().copied().collect(); starts.sort_unstable(); let (mut outer, mut holes) = (vec![], vec![]);
    for s in starts {
        let mut ring = vec![]; let mut at = s; while let Some(to) = next.remove(&at) { ring.push(places[&at]); at = to } if ring.len() < 4 { continue }
        // Points that hardly bend the line go, never two neighbours at once.
        for _ in 0..4 { let m = ring.len(); if m < 12 { break } let mut last = false; let kept: Vec<_> = (0..m).filter(|&k| { let (a, b, c) = (ring[(k + m - 1) % m], ring[k], ring[(k + 1) % m]); let out = !last && k > 0 && ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() < 0.12 * (c[0] - a[0]).hypot(c[1] - a[1]).max(0.5); last = out; !out }).map(|k| ring[k]).collect(); ring = kept }
        let area = size(&ring); if area > 60.0 { outer.push((area, vec![ring])) } else if area < -4.0 { holes.push(ring) }
    }
    outer.sort_by(|a, b| a.0.total_cmp(&b.0));
    for h in holes { let p = h[0]; if let Some(o) = outer.iter_mut().find(|o| within(&o.1[0], p)) { o.1.push(h) } }
    outer.into_iter().map(|o| o.1).collect()
}
/// Area, positive for what goes clockwise on the picture, as the edge of the wet does; its islands go the other way.
fn size(r: &[[f32; 2]]) -> f32 { (0..r.len()).map(|k| { let (a, b) = (r[k], r[(k + 1) % r.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f32>() / 2.0 }
fn within(r: &[[f32; 2]], p: [f32; 2]) -> bool { let mut c = false; for k in 0..r.len() { let (a, b) = (r[k], r[(k + 1) % r.len()]); if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] { c = !c } } c }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_bay_with_an_island() {
        const N: usize = 64; let wet: Vec<f32> = (0..N * N).map(|k| { let (x, y) = ((k % N) as f32, (k / N) as f32); if x > 20.0 && (x - 45.0).hypot(y - 30.0) > 6.0 { 1.0 } else { 0.0 } }).collect();
        let all = shores(&wet, N); assert_eq!(all.len(), 1); assert_eq!(all[0].len(), 2); let (sea, island) = (size(&all[0][0]), size(&all[0][1]));
        assert!((sea - 42.0 * 62.0).abs() < 120.0, "{sea}"); assert!((island + 113.0).abs() < 15.0, "{island}"); assert!(all[0][0].len() < 60);
        assert!(shores(&vec![0.0; N * N], N).is_empty()); assert!((size(&shores(&vec![1.0; N * N], N)[0][0]) - 62.0 * 62.0).abs() < 130.0);
    }
}
