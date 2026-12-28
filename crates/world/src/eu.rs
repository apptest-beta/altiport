//! Europe beyond France, Spain, Switzerland and the Netherlands: heights from Mapterhorn, which joins the national laser surveys, photos from the open servers of
//! each country, and houses, roads, water and woods from OpenStreetMap as OpenFreeMap's tiles. `docs/europe-sources.json` says who was asked and what they answered.
use crate::{BROKEN, Building, CELLS, Canopy, Carries, HALF, Inner, Roof, Streets, Use, Water, Way, airports::{airports, inside}};
use geo::Tile;
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering::Relaxed}}, time::{Duration, SystemTime}};

/// Where this module answers at all: from the Canaries to the North Cape and from the Azores' side of Iceland to the Black Sea.
pub(crate) fn covers(lat: f64, lon: f64) -> bool { (27.0..71.6).contains(&lat) && (-25.0..41.0).contains(&lon) }

/// One server of aerial photos: where it has any (south, west, north, east), how to ask, and between which zooms.
pub(crate) struct Eye { name: &'static str, area: [f64; 4], ask: &'static str, zooms: (u8, u8) }
macro_rules! wms { ($base:literal, $layers:literal) => { concat!($base, "SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&LAYERS=", $layers, "&STYLES=&CRS=EPSG:3857&WIDTH=256&HEIGHT=256&FORMAT=image/jpeg&BBOX={bbox}") } }
const fn eye(name: &'static str, area: [f64; 4], ask: &'static str, from: u8, to: u8) -> Eye { Eye { name, area, ask, zooms: (from, to) } }
/// The smaller an area the earlier it comes, because its server knows it best. Beyond their borders they answer in white or black, and the next one is asked.
const EYES: [Eye; 39] = [
    eye("de-koeln", [50.82, 6.76, 51.09, 7.17], wms!("https://geoportal.stadt-koeln.de/wss/service/luftbilder_2024_wms/guest?", "luftbilder_24"), 13, 19),
    eye("de-ruhr", [51.25, 6.35, 51.85, 8.00], wms!("https://geodaten.metropoleruhr.de/dop/dop?", "DOP"), 13, 19),
    eye("de-sl", [49.10, 6.35, 49.65, 7.42], wms!("https://geoportal.saarland.de/freewms/truedop?", "sl_dop20_rgb"), 13, 19),
    eye("de-he", [49.38, 7.76, 51.67, 10.25], wms!("https://www.gds-srv.hessen.de/cgi-bin/lika-services/ogc-free-images.ows?", "he_dop20_rgb"), 14, 19),
    eye("de-rp", [48.95, 6.10, 50.95, 8.52], wms!("https://geo4.service24.rlp.de/wms/rp_dop20.fcgi?", "rp_dop20"), 13, 19),
    eye("de-th", [50.20, 9.86, 51.66, 12.66], wms!("https://www.geoproxy.geoportal-th.de/geoproxy/services/DOP?", "th_dop"), 13, 19),
    eye("de-bw", [47.52, 7.50, 49.80, 10.50], wms!("https://owsproxy.lgl-bw.de/owsproxy/ows/WMS_LGL-BW_ATKIS_DOP_20_C?", "IMAGES_DOP_20_RGB"), 13, 19),
    eye("de-by", [47.26, 8.97, 50.57, 13.85], "https://wmtsod1.bayernwolke.de/wmts/by_dop/smerc/{z}/{x}/{y}", 11, 19),
    eye("de-sn", [50.16, 11.86, 51.69, 15.05], wms!("https://geodienste.sachsen.de/wms_geosn_dop-rgb/guest?", "sn_dop_020"), 13, 19),
    eye("de-bb", [51.35, 11.26, 53.56, 14.78], wms!("https://isk.geobasis-bb.de/mapproxy/dop20c/service/wms?", "bebb_dop20c"), 13, 19),
    eye("de-mv", [53.10, 10.58, 54.70, 14.43], wms!("https://www.geodaten-mv.de/dienste/adv_dop?", "mv_dop"), 13, 19),
    eye("de-ni", [51.28, 6.62, 53.95, 11.60], wms!("https://opendata.lgln.niedersachsen.de/doorman/noauth/dop_wms?", "ni_dop20"), 13, 19),
    eye("be-v", [50.66, 2.52, 51.52, 5.93], "https://geo.api.vlaanderen.be/OMWRGBMRVL/wmts?SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=omwrgbmrvl&STYLE=&FORMAT=image/png&TILEMATRIXSET=GoogleMapsVL&TILEMATRIX={z}&TILEROW={y}&TILECOL={x}", 11, 19),
    eye("be-w", [49.48, 2.82, 50.83, 6.42], wms!("https://geoservices.wallonie.be/arcgis/services/IMAGERIE/ORTHO_LAST/MapServer/WmsServer?", "0"), 13, 19),
    eye("si", [45.40, 13.35, 46.90, 16.62], wms!("https://ipi.eprostor.gov.si/wms-si-gurs-dts/wms?", "SI.GURS.ZPDZ:DOF025_3857"), 13, 19),
    eye("at", [46.36, 9.52, 49.03, 17.18], "https://mapsneu.wien.gv.at/basemap/bmaporthofoto30cm/normal/google3857/{z}/{y}/{x}.jpeg", 10, 19),
    eye("sk", [47.72, 16.82, 49.62, 22.58], "https://ofmozaika.tiles.freemap.sk/{z}/{x}/{y}.jpg", 11, 19),
    eye("cz", [48.54, 12.08, 51.07, 18.87], "https://ags.cuzk.gov.cz/arcgis1/rest/services/ORTOFOTO_WM/MapServer/tile/{z}/{y}/{x}", 11, 19),
    eye("hu", [45.73, 16.10, 48.60, 22.92], "https://orto1.tile.openstreetmap.hu/fomi_2015/{z}/{x}/{y}.webp", 11, 18),
    eye("hr", [42.37, 13.45, 46.57, 19.46], wms!("https://geoportal.dgu.hr/services/inspire/orthophoto_2019_2020/ows?", "OI.OrthoimageCoverage"), 13, 18),
    eye("ba", [42.55, 15.70, 45.28, 19.65], wms!("https://geoportal.rgurs.org/geoserver/ows?", "ortofoto:Ortofoto2012"), 13, 18),
    eye("bg", [41.23, 22.34, 44.22, 28.65], "https://bg-imagery.openstreetmap.org/layer/maf-orthophoto-latest/{z}/{x}/{y}.png", 11, 19),
    eye("it", [35.45, 6.60, 47.12, 18.58], "http://wms.pcn.minambiente.it/ogc?MAP=/ms_ogc/WMS_v1.3/raster/ortofoto_colore_12.map&SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&LAYERS=OI.ORTOIMMAGINI.2012.32,OI.ORTOIMMAGINI.2012.33&STYLES=,&CRS=EPSG:3857&WIDTH=256&HEIGHT=256&FORMAT=image/jpeg&BBOX={bbox}", 14, 18),
    eye("pl-poznan", [52.29, 16.72, 52.52, 17.08], "http://wms2.geopoz.poznan.pl/geoserver/ortogpkg/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&LAYERS=ortofotomapa_biezaca&STYLES=raster&CRS=EPSG:3857&WIDTH=256&HEIGHT=256&FORMAT=image/jpeg&BBOX={bbox}", 13, 19),
    eye("pl-wroclaw", [51.03, 16.80, 51.22, 17.18], wms!("https://gis1.um.wroc.pl/arcgis/services/ogc/OGC_ortofoto_2018/MapServer/WmsServer?", "0"), 13, 19),
    eye("pl-lodz", [51.68, 19.32, 51.86, 19.64], wms!("https://mapa.lodz.pl/3/services/OGC/Ortofotomapa/MapServer/WmsServer?", "0"), 13, 19),
    eye("ee", [57.50, 21.70, 59.75, 28.22], "https://tiles.maaamet.ee/tm/tms/1.0.0/foto@GMC/{z}/{x}/{-y}.png", 11, 18),
    eye("lt", [53.89, 20.92, 56.46, 26.84], "https://www.geoportal.lt/arcgis/rest/services/NZT/ORT10LT_Web_Mercator_102100/MapServer/export?f=image&format=jpg&bboxSR=3857&imageSR=3857&size=256,256&bbox={bbox}", 13, 18),
    eye("fi", [59.60, 19.30, 70.10, 31.60], "https://tiles.kartat.kapsi.fi/ortokuva?SERVICE=WMS&VERSION=1.1.1&REQUEST=GetMap&LAYERS=ortokuva&STYLES=&SRS=EPSG:3857&WIDTH=256&HEIGHT=256&FORMAT=image/jpeg&BBOX={bbox}", 13, 18),
    eye("se", [55.25, 10.90, 69.10, 24.20], wms!("https://minkarta.lantmateriet.se/map/ortofoto?", "Ortofoto_0.5,Ortofoto_0.4,Ortofoto_0.25,Ortofoto_0.16"), 13, 19),
    eye("gb-surrey", [51.07, -0.86, 51.48, 0.06], "https://a.surrey.aerial.openstreetmap.org.uk/layer/gb_surrey_aerial/{z}/{x}/{y}.png", 12, 19),
    eye("gb-hampshire", [50.70, -1.96, 51.39, -0.72], "https://a.hampshire.aerial.openstreetmap.org.uk/layer/gb_hampshire_aerial_rgb/{z}/{x}/{y}.png", 12, 19),
    eye("is", [62.0, -25.0, 67.0, -13.0], "https://gis.natt.is/mapcache/web-mercator/wms?SERVICE=WMS&VERSION=1.1.1&REQUEST=GetMap&LAYERS=reykjanes_ortho&STYLES=&SRS=EPSG:3857&WIDTH=256&HEIGHT=256&FORMAT=image/png&BBOX={bbox}", 13, 18),
    eye("fo", [61.35, -7.75, 62.42, -6.20], "https://gis.us.fo/arcgis/rest/services/myndakort/myndakort_fotm/MapServer/export?f=image&format=jpg&bboxSR=3857&imageSR=3857&size=256,256&bbox={bbox}", 13, 18),
    eye("cy", [34.50, 32.20, 35.75, 34.65], "https://eservices.dls.moi.gov.cy/arcgis/rest/services/BASEMAPS/Orthoimagery_2019_WebMercator/MapServer/tile/{z}/{y}/{x}", 11, 19),
    eye("md", [45.45, 26.60, 48.50, 30.20], wms!("https://maps2.ingeocad.md/geoserver/orthophoto/wms?", "orthophoto:sat_ortho_2026"), 13, 18),
    eye("es", [35.10, -9.40, 43.90, 4.40], "https://tms-pnoa-ma.idee.es/1.0.0/pnoa-ma/{z}/{x}/{-y}.jpeg", 10, 19),
    eye("es-canarias", [27.50, -18.30, 29.50, -13.30], "https://tms-pnoa-ma.idee.es/1.0.0/pnoa-ma/{z}/{x}/{-y}.jpeg", 10, 19),
    eye("dk-bornholm", [54.98, 14.60, 55.32, 15.22], "https://osmtools.septima.dk/mapproxy/tiles/1.0.0/kortforsyningen_ortoforaar/EPSG3857/{z}/{x}/{y}.jpeg", 11, 19),
];
/// A server that did not answer is left alone until then (seconds since 1970), so that a dead one does not hold up the others.
static REST: [AtomicU64; EYES.len()] = [const { AtomicU64::new(0) }; EYES.len()];
/// How often in a row it failed, and how many are asking it now.
static FAILS: [AtomicU64; EYES.len()] = [const { AtomicU64::new(0) }; EYES.len()]; static ASKING: [AtomicU64; EYES.len()] = [const { AtomicU64::new(0) }; EYES.len()];
struct Asking(usize); impl Drop for Asking { fn drop(&mut self) { ASKING[self.0].fetch_sub(1, Relaxed); } }
/// After a failure a server rests, longer each time. The first two times the tile is asked for again later; from then on a coarser picture has to do.
fn failed(k: usize, why: &str) -> String { let n = FAILS[k].fetch_add(1, Relaxed); REST[k].store(now() + (30 << n.min(6)), Relaxed); if n < 2 { format!("{}: {BROKEN}: {why}", EYES[k].name) } else { format!("{}: {why}", EYES[k].name) } }
fn now() -> u64 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// Who may have a photo of a tile.
pub(crate) fn eyes(t: Tile) -> impl Iterator<Item = usize> {
    let ((n, w), (s, e)) = (t.lat_lon(0.0, 0.0), t.lat_lon(1.0, 1.0));
    EYES.iter().enumerate().filter(move |(_, y)| t.z >= y.zooms.0 && t.z <= y.zooms.1 && n > y.area[0] && s < y.area[2] && e > y.area[1] && w < y.area[3]).map(|(k, _)| k)
}
fn address(ask: &str, t: Tile) -> String {
    let w = 2.0 * HALF / (1u64 << t.z) as f64; let (x, y) = (-HALF + t.x as f64 * w, HALF - t.y as f64 * w);
    ask.replace("{z}", &t.z.to_string()).replace("{x}", &t.x.to_string()).replace("{-y}", &((1u32 << t.z) - 1 - t.y).to_string()).replace("{y}", &t.y.to_string()).replace("{bbox}", &format!("{x:.3},{:.3},{:.3},{y:.3}", y - w, x + w))
}

/// Reads a picture. WebP has a reader of its own here: as a feature of `image` it would be one of the engine's too.
fn open(b: &[u8]) -> Result<image::DynamicImage, String> {
    if !b.starts_with(b"RIFF") { return image::load_from_memory(b).map_err(|e| e.to_string()) }
    let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(b)).map_err(|e| e.to_string())?; let (w, h) = d.dimensions(); let mut px = vec![0; d.output_buffer_size().ok_or("too large")?]; d.read_image(&mut px).map_err(|e| e.to_string())?;
    if d.has_alpha() { image::RgbaImage::from_raw(w, h, px).map(Into::into) } else { image::RgbImage::from_raw(w, h, px).map(Into::into) }.ok_or_else(|| "wrong size".into())
}
/// Which pixels of a photo lie beyond the edge of the survey. Servers fill those with black or white, and the packing of the picture makes it nearly black here and there.
/// Whole squares of eight that are empty say so for certain; from there it spreads to all that is as dark or as white beside them.
fn nothing(p: &image::RgbaImage) -> Vec<bool> {
    const N: usize = 256; let px: Vec<[u8; 4]> = p.pixels().map(|p| p.0).collect(); let mut out: Vec<bool> = px.iter().map(|p| p[3] < 128).collect(); let mut next: Vec<usize> = vec![];
    for white in [false, true] {
        let like = |p: &[u8; 4], loose: bool| if white { p[..3].iter().all(|&c| c >= if loose { 246 } else { 252 }) } else { p[..3].iter().all(|&c| c < if loose { 34 } else { 12 }) };
        let blocks: Vec<usize> = (0..N * N / 64).map(|b| b / 32 * 8 * N + b % 32 * 8).filter(|&o| (0..64).filter(|k| like(&px[o + k / 8 * N + k % 8], false)).count() >= 60).collect(); if blocks.len() < if white { 20 } else { 4 } { continue }
        for o in blocks { for k in 0..64 { let i = o + k / 8 * N + k % 8; if like(&px[i], true) && !out[i] { out[i] = true; next.push(i) } } }
        while let Some(i) = next.pop() { let (x, y) = ((i % N) as i32, (i / N) as i32); for dy in -1..=1 { for dx in -1..=1 { let (u, v) = (x + dx, y + dy); if u < 0 || v < 0 || u >= N as i32 || v >= N as i32 { continue } let k = v as usize * N + u as usize; if !out[k] && like(&px[k], true) { out[k] = true; next.push(k) } } } }
    }
    out
}
/// Heights of one tile of Mapterhorn, 512 a side.
type Sheet = Arc<Vec<f32>>;
const SIDE: i64 = 512;
/// The sheets that were opened last; a megabyte each.
pub(crate) type Sheets = Mutex<Vec<(Tile, Option<Sheet>)>>;
struct Relief<'a> { w: &'a Inner, got: HashMap<Tile, Option<Sheet>> }
impl Relief<'_> {
    fn sheet(&mut self, t: Tile) -> Result<Option<Sheet>, String> { if let Some(s) = self.got.get(&t) { return Ok(s.clone()) } let s = self.w.sheet(t)?; self.got.insert(t, s.clone()); Ok(s) }
    /// The middle of a pixel, counted over the whole world at a zoom; from the next wider sheet where there is none so fine.
    fn px(&mut self, z: u8, x: i64, y: i64) -> Result<f32, String> {
        let all = SIDE << z; let (x, y) = (x.rem_euclid(all), y.clamp(0, all - 1)); let t = Tile { z, x: (x / SIDE) as u32, y: (y / SIDE) as u32 };
        match self.sheet(t)? { Some(s) => Ok(s[((y % SIDE) * SIDE + x % SIDE) as usize]), None if z > 6 => self.at(z - 1, (x as f64 + 0.5) / 2.0, (y as f64 + 0.5) / 2.0), None => Err(format!("no heights at {t:?}")) }
    }
    /// Between the four nearest, at a place in pixels from the corner of the world.
    fn at(&mut self, z: u8, x: f64, y: f64) -> Result<f32, String> {
        let (x, y) = (x - 0.5, y - 0.5); let (i, j) = (x.floor() as i64, y.floor() as i64); let (a, b) = ((x - x.floor()) as f32, (y - y.floor()) as f32);
        Ok((self.px(z, i, j)? * (1.0 - a) + self.px(z, i + 1, j)? * a) * (1.0 - b) + (self.px(z, i, j + 1)? * (1.0 - a) + self.px(z, i + 1, j + 1)? * a) * b)
    }
    fn height(&mut self, z: u8, lat: f64, lon: f64) -> Result<f32, String> { let (x, y) = Tile::units(lat, lon, z); self.at(z, x * SIDE as f64, y * SIDE as f64) }
}

impl Inner {
    fn sheet(&self, t: Tile) -> Result<Option<Sheet>, String> {
        const KEPT: usize = 48; if let Some(s) = { let mut all = self.sheets.lock().unwrap(); all.iter().position(|s| s.0 == t).map(|k| { let s = all.remove(k); let found = s.1.clone(); all.push(s); found }) } { return Ok(s) }
        let name = format!("relief/{}/{}/{}.webp", t.z, t.x, t.y); let bad = |e: String| { let _ = std::fs::remove_file(self.home(t).join(&name)); e };
        let made = match self.fetch(t, &name, &format!("https://tiles.mapterhorn.com/{}/{}/{}.webp", t.z, t.x, t.y)) {
            Ok(b) => { let p = open(&b).map_err(|e| bad(format!("relief {t:?}: {e}")))?.to_rgb8(); if p.dimensions() != (SIDE as u32, SIDE as u32) { return Err(bad(format!("relief {t:?} has the wrong size"))) } Some(Arc::new(p.pixels().map(|p| p.0[0] as f32 * 256.0 + p.0[1] as f32 + p.0[2] as f32 / 256.0 - 32768.0).collect())) }
            Err(e) if e.ends_with("there is none") || e.ends_with("the server says 404") => None, Err(e) => return Err(e) };
        let mut all = self.sheets.lock().unwrap(); if all.len() >= KEPT { all.remove(0); } all.push((t, made.clone())); Ok(made)
    }
    /// The ground of a height tile: two pixels of a sheet to a cell.
    pub(crate) fn eu_heights(&self, t: Tile) -> Result<Vec<f32>, String> {
        const N: usize = CELLS + 1; let z = t.z.saturating_sub(2).max(6); let mut r = Relief { w: self, got: HashMap::new() }; let k = SIDE as f64 / (1u64 << (t.z - z)) as f64;
        (0..N * N).map(|n| r.at(z, (t.x as f64 + (n % N) as f64 / CELLS as f64) * k, (t.y as f64 + (n / N) as f64 / CELLS as f64) * k)).collect()
    }
    /// A photo from one of the servers; what lies beyond its border is made white, which counts as blank everywhere.
    pub(crate) fn eu_photo(&self, k: usize, t: Tile) -> Result<image::RgbaImage, String> {
        let eye = &EYES[k]; let file = self.europe.join(format!("photo/{}/{}/{}/{}.jpg", eye.name, t.z, t.x, t.y)); let (none, void) = (file.with_extension("none"), file.with_extension("void"));
        let read = |b: &[u8]| open(b).map(|i| i.to_rgba8()).map_err(|e| format!("{} {t:?}: {e}", eye.name)).and_then(|i| if i.dimensions() == (256, 256) { Ok(i) } else if eye.name == "de-he" && t.z < 16 && i.width() == 256 << (16 - t.z) && i.height() == i.width() { Ok(image::imageops::resize(&i, 256, 256, image::imageops::FilterType::Triangle)) } else { Err(format!("{} {t:?} has the wrong size", eye.name)) });
        let kept = std::fs::read(&file).ok().and_then(|b| read(&b).ok()); if none.exists() { return Err(format!("no photo of {t:?}")) }
        // Where a wider picture is empty all over there is no finer one either. Wider still some servers show nothing at all.
        if kept.is_none() && (15..t.z).any(|z| { let d = t.z - z; self.europe.join(format!("photo/{}/{z}/{}/{}.void", eye.name, t.x >> d, t.y >> d)).exists() }) { return Err(format!("no photo of {t:?}")) }
        let mut p = match kept { Some(p) => p, None => {
            if self.offline { return Err("working without a network".into()) } if REST[k].load(Relaxed) > now() { return Err(format!("{} rests", eye.name)) } let mut url = address(eye.ask, t);
            // Hesse draws nothing wider than this, unless it is asked for more pixels.
            if eye.name == "de-he" && t.z < 16 { let side = 256u32 << (16 - t.z); url = url.replace("WIDTH=256&HEIGHT=256", &format!("WIDTH={side}&HEIGHT={side}")) } let mut last = String::new(); let mut got = None; let slow = eye.name == "it"; let tiles = !eye.ask.contains("{bbox}");
            // Not everybody at once: a slow server only becomes slower.
            let _asking = loop { if ASKING[k].fetch_add(1, Relaxed) < if slow { 3 } else { 8 } { break Asking(k) } ASKING[k].fetch_sub(1, Relaxed); std::thread::sleep(Duration::from_millis(25)); if REST[k].load(Relaxed) > now() { return Err(format!("{} rests", eye.name)) } };
            for wait in [0, 400, 1500] { if REST[k].load(Relaxed) > now() { break } std::thread::sleep(Duration::from_millis(wait)); match self.web.get(&url).config().timeout_global(Some(Duration::from_secs(if slow { 30 } else { 12 }))).build().call().and_then(|mut r| r.body_mut().with_config().limit(8 << 20).read_to_vec()) {
                Ok(b) if b.is_empty() && tiles => { self.keep(&none, b"none"); return Err(format!("no photo of {t:?}")) } Ok(b) => { got = Some(b); break }
                // Tiles may be missing. A server that draws pictures to order and will not has moved or stumbled.
                Err(ureq::Error::StatusCode(404)) if tiles => { self.keep(&none, b"none"); return Err(format!("no photo of {t:?}")) } Err(ureq::Error::StatusCode(c)) if (400..500).contains(&c) && c != 429 => { FAILS[k].fetch_add(2, Relaxed); return Err(failed(k, &format!("the server says {c}"))) } Err(e) => last = e.to_string() } }
            let Some(b) = got else { return Err(failed(k, &last)) };
            // Some answer a mistake in words, with the number that means all is well.
            let p = read(&b).map_err(|e| failed(k, &e))?; FAILS[k].store(0, Relaxed); self.keep(&file, &b); p } };
        let none_here = nothing(&p); let n = none_here.iter().filter(|&&b| b).count();
        if n > 65_000 { self.keep(&none, b"blank"); if n == 65_536 { self.keep(&void, b"blank") } let _ = std::fs::remove_file(&file); return Err(format!("no photo of {t:?}")) } for (q, &b) in p.pixels_mut().zip(&none_here) { if b { *q = image::Rgba([255; 4]) } } Ok(p)
    }
    /// A tile of the map of streets and houses.
    fn map(&self, t: Tile) -> Result<Vec<u8>, String> {
        let file = self.europe.join(format!("map/{}/{}/{}.pbf", t.z, t.x, t.y)); if let Ok(b) = std::fs::read(&file) && !b.is_empty() { return Ok(b) }
        // The address changes with every edition of the map.
        static WHERE: Mutex<(Option<String>, u64)> = Mutex::new((None, 0)); #[derive(serde::Deserialize)] struct About { tiles: Vec<String> }
        let look = || -> Result<String, String> { let b = self.download("https://tiles.openfreemap.org/planet").inspect_err(|_| WHERE.lock().unwrap().1 = now() + 60)?; let p = serde_json::from_slice::<About>(&b).map_err(|e| format!("map: {e}"))?.tiles.into_iter().next().ok_or("the map has no address")?; WHERE.lock().unwrap().0 = Some(p.clone()); Ok(p) };
        let (known, rest) = WHERE.lock().unwrap().clone(); let place = match known { Some(p) => p, None if rest > now() => return Err(format!("map: {BROKEN}")), None => look()? };
        let no = |e: &str| e.ends_with("the server says 404"); let mut got = self.download(&address(&place, t)); if got.as_ref().is_err_and(|e| no(e)) { let new = look()?; if new != place { got = self.download(&address(&new, t)) } }
        let b = match got { Ok(b) if b.is_empty() => vec![0x1a, 0], Ok(b) if b[0] != 0x1a => return Err(format!("map {t:?}: this is no map")), Ok(b) => b, Err(e) if no(&e) => vec![0x1a, 0], Err(e) => return Err(e) }; self.keep(&file, &b); Ok(b)
    }
    pub(crate) fn eu_buildings(&self, t: Tile) -> Result<Vec<Building>, String> {
        if t.z < 14 { return Err(format!("houses are not kept for {t:?}")) } let (up, part) = within(t); let b = self.map(up)?; let ground = self.heights(t)?; let mut out = vec![];
        for s in layer(&b, "building") { if s.kind != 3 || matches!(s.get("hide_3d"), Some(Value::Yes(true))) { continue } let told = s.number("render_height").unwrap_or(5.0) as f32; if s.number("render_min_height").unwrap_or(0.0) > 2.5 { continue }
            for r in &s.parts { if twice(r) <= 0.0 { continue } let whole = r.iter().all(|p| p.0 >= part[0] && p.0 <= part[2] && p.1 >= part[1] && p.1 <= part[3]); let cut = clip(r, part); let scale = (up.width() / 4096.0).powi(2); if cut.len() < 3 || twice(&cut) / 2.0 * scale < 9.0 { continue } let size = twice(r) / 2.0 * scale;
                let mut ring: Vec<_> = cut.iter().map(|p| up.lat_lon(p.0 / 4096.0, p.1 / 4096.0)).collect(); ring.dedup(); if ring.len() < 3 { continue } if turning(&ring) < 0.0 { ring.reverse() }
                let mid = ring.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / ring.len() as f64, a.1 + p.1 / ring.len() as f64)); let field = airports().iter().find(|a| a.near(mid.0, mid.1)); let hangar = field.is_some_and(|a| a.hangars.iter().any(|h| inside(&ring, h.0, h.1)));
                // Five metres is what the map says of a house whose height nobody has entered. Those get what is usual for their size.
                let luck = chance(r[0].0 as i64 + up.x as i64 * 4096, r[0].1 as i64 + up.y as i64 * 4096); let known = (told - 5.0).abs() > 0.01; let height = if known { told } else if hangar { 14.0 } else if field.is_some() && size > 3_000.0 { 15.0 } else if size < 60.0 { 2.8 } else if size < 420.0 { 5.2 + 1.8 * luck } else if size < 1_500.0 { 8.5 + 3.0 * luck } else { 8.0 + 2.0 * luck };
                let pitched = whole && !hangar && size < 700.0 && height < 24.0 && r.len() < 14; let ridge_m = Some(if pitched && size > 40.0 { (size.sqrt() as f32 * 0.24).clamp(1.2, 4.5) } else { 0.0 }); let gutter = if known && pitched { (height - ridge_m.unwrap_or(0.0)).max(2.4) } else { height };
                let ground_m = ring.iter().map(|q| ground.at(q.0, q.1).0 as f32).fold(f32::MAX, f32::min); let use_ = if hangar { Use::Hangar } else if size > 1_500.0 && height < 16.0 { Use::Industry } else if size > 700.0 { Use::Other } else { Use::House };
                out.push(Building { ring, ground_m, height_m: gutter.clamp(2.0, 300.0), use_, ridge_m, roof: if pitched { Roof::Tiles } else if hangar || use_ == Use::Industry { Roof::Metal } else { Roof::Concrete }, light: false, year: 0 });
            } }
        Ok(out)
    }
    pub(crate) fn eu_streets(&self, t: Tile) -> Result<Streets, String> {
        if t.z != 14 { return Err(format!("streets are not kept for {t:?}")) } let b = self.map(t)?; const ALL: [f64; 4] = [0.0, 0.0, 4096.0, 4096.0]; let mut out = Streets::default(); let mut runs = vec![];
        let towns: Vec<_> = layer(&b, "landuse").into_iter().filter(|s| s.kind == 3 && matches!(s.text("class"), "residential" | "suburb" | "commercial" | "retail" | "neighbourhood" | "quarter")).collect(); let town = |p: (f64, f64)| towns.iter().any(|s| s.parts.iter().fold(false, |c, r| c != inside(r, p.0, p.1)));
        for s in layer(&b, "transportation") { if s.kind != 2 || matches!(s.get("indoor"), Some(Value::Yes(true))) { continue } if s.text("surface") == "unpaved" { continue } let ramp = s.number("ramp").is_some_and(|r| r > 0.0);
            let (carries, kmh, lanes, wide) = match s.text("class") { "motorway" if ramp => (Carries::Motorway, 70.0, 1, 5.5), "motorway" => (Carries::Motorway, 120.0, 2, 10.5), "trunk" => (Carries::Main, 95.0, 2, 8.5), "primary" => (Carries::Main, 75.0, 2, 8.0), "secondary" => (Carries::Main, 70.0, 2, 7.0), "tertiary" => (Carries::Local, 55.0, 2, 6.2), "minor" => (Carries::Local, 40.0, 2, 5.2), "rail" if matches!(s.text("subclass"), "rail") && s.text("service").is_empty() => (Carries::Train, 100.0, 1, 4.2), _ => continue };
            let one_way = if ramp || s.text("class") == "motorway" { 1 } else { s.number("oneway").unwrap_or(0.0) as i8 }; let level = match s.text("brunnel") { "bridge" => 1, "tunnel" => -1, _ => 0 };
            for l in &s.parts { for run in stretches(l, ALL) { runs.push((Way { line: vec![], carries, kmh, width_m: wide, lanes, one_way, level, town: false }, run)) } } }
        // The map draws on through junctions; cars turn off only where a way ends.
        let key = |p: &(f64, f64)| ((p.0 * 4.0).round() as i32, (p.1 * 4.0).round() as i32); let ends: HashSet<_> = runs.iter().flat_map(|r| [key(&r.1[0]), key(&r.1[r.1.len() - 1])]).collect(); let mut r = Relief { w: self, got: HashMap::new() };
        for (way, line) in runs { let mut from = 0; for k in 1..line.len() { if k + 1 < line.len() && !ends.contains(&key(&line[k])) { continue } let part = &line[from..=k]; from = k;
            let mut w = Way { line: part.iter().map(|p| { let q = t.lat_lon(p.0 / 4096.0, p.1 / 4096.0); (q.0, q.1, 0.0) }).collect(), town: way.carries != Carries::Train && town(part[part.len() / 2]), ..way.clone() }; let n = w.line.len();
            // Decks run straight from one end of a bridge to the other.
            if w.level > 0 { let (a, b) = (r.height(14, w.line[0].0, w.line[0].1)?, r.height(14, w.line[n - 1].0, w.line[n - 1].1)?); let mut run = vec![0f64]; for q in part.windows(2) { run.push(run[run.len() - 1] + (q[1].0 - q[0].0).hypot(q[1].1 - q[0].1)) } let all = run[n - 1].max(1e-9); for (q, d) in w.line.iter_mut().zip(run) { q.2 = (a + (b - a) * (d / all) as f32).max(0.1) } }
            out.ways.push(w) } }
        Ok(out)
    }
    /// Lakes and wide rivers, cut at the edges of the tile, where the next one goes on.
    pub(crate) fn eu_water(&self, t: Tile) -> Result<Vec<Water>, String> {
        let b = self.map(t)?; let z = (t.z + 1).min(13); let mut r = Relief { w: self, got: HashMap::new() }; let mut out = vec![];
        for s in layer(&b, "water") { if s.kind != 3 || s.text("class") == "swimming_pool" || s.number("intermittent").is_some_and(|v| v > 0.0) || s.text("brunnel") == "tunnel" { continue } let (flowing, sea) = (s.text("class") == "river", s.text("class") == "ocean"); let mut open: Option<Vec<Vec<(f64, f64)>>> = None; let mut all = vec![];
            for p in &s.parts { let cut = clip(p, [0.0, 0.0, 4096.0, 4096.0]); if twice(p) > 0.0 { all.extend(open.take()); open = (cut.len() > 2 && twice(&cut) / 2.0 * (t.width() / 4096.0).powi(2) > 2_500.0).then(|| vec![cut]) } else if let Some(o) = &mut open && cut.len() > 2 { o.push(cut) } } all.extend(open);
            for rings in all { let rings: Vec<Vec<_>> = rings.iter().map(|r| r.iter().map(|p| t.lat_lon(p.0 / 4096.0, p.1 / 4096.0)).collect()).collect();
                // The outline runs along the banks. The water is as high as the lowest ground close by.
                if sea { let levels = rings.iter().map(|r| vec![0.0; r.len()]).collect(); out.push(Water { name: String::new(), rings, level_m: 0.0, levels, flowing: false }); continue }
                let mut levels = vec![]; for ring in &rings { let mut l = vec![]; for q in ring { let mut low = f32::MAX; for (a, o) in [(0.0, 0.0), (2.4e-4, 0.0), (-2.4e-4, 0.0), (0.0, 3.6e-4), (0.0, -3.6e-4)] { low = low.min(r.height(z, q.0 + a, q.1 + o)?) } l.push(low) } levels.push(l) }
                let mut sorted = levels[0].clone(); sorted.sort_by(f32::total_cmp); let level_m = sorted[sorted.len() / if flowing { 2 } else { 4 }]; if !flowing { for l in &mut levels { l.fill(level_m) } }
                out.push(Water { name: String::new(), rings, level_m, levels, flowing }) } }
        Ok(out)
    }
    /// Nobody hands out how high every tree is. The map knows where the woods are; there a crown stands every six metres, some higher than others.
    pub(crate) fn eu_canopy(&self, t: Tile) -> Result<Canopy, String> {
        const N: usize = 256; let mut quarter_m = vec![0u8; N * N]; if t.z < 14 { return Ok(Canopy { tile: t, size: N as u32, quarter_m }) } let (up, part) = within(t); let b = self.map(up)?; let k = N as f64 / (part[2] - part[0]); let mut wood = vec![false; N * N];
        for s in layer(&b, "landcover") { if s.kind != 3 || s.text("class") != "wood" { continue } let rings: Vec<Vec<(f64, f64)>> = s.parts.iter().map(|r| r.iter().map(|p| ((p.0 - part[0]) * k, (p.1 - part[1]) * k)).collect()).collect();
            for y in 0..N { let v = y as f64 + 0.5; let mut cuts = vec![]; for r in &rings { for i in 0..r.len() { let (a, b) = (r[i], r[(i + 1) % r.len()]); if (a.1 > v) != (b.1 > v) { cuts.push(a.0 + (b.0 - a.0) * (v - a.1) / (b.1 - a.1)) } } } cuts.sort_by(f64::total_cmp); for c in cuts.chunks_exact(2) { for x in (c[0] - 0.5).ceil().max(0.0) as usize..(c[1] - 0.5).ceil().clamp(0.0, N as f64) as usize { wood[y * N + x] = true } } } }
        if !wood.iter().any(|&w| w) { return Ok(Canopy { tile: t, size: N as u32, quarter_m }) } let metre = N as f64 / t.width(); let pitch = 6.2 * metre; let (ox, oy) = (t.x as f64 * N as f64, t.y as f64 * N as f64);
        for j in (oy / pitch) as i64 - 1..=((oy + N as f64) / pitch) as i64 + 1 { for i in (ox / pitch) as i64 - 1..=((ox + N as f64) / pitch) as i64 + 1 {
            let (x, y) = ((i as f64 + 0.15 + 0.7 * chance(i, j) as f64) * pitch - ox, (j as f64 + 0.15 + 0.7 * chance(j, i + 7) as f64) * pitch - oy); let (cx, cy) = (x.floor(), y.floor()); let stands = cx >= 0.0 && cy >= 0.0 && cx < N as f64 && cy < N as f64 && wood[cy as usize * N + cx as usize];
            // Stands of one age, about sixty metres wide, and in them every tree a little different.
            if !stands || chance(i + 31, j) > 0.93 { continue } let tall = 13.0 + 9.0 * chance(i.div_euclid(10), j.div_euclid(10)) + 5.0 * chance(i, j + 3); let r = 3.6 * metre;
            for b in (y - r).max(0.0) as usize..=((y + r) as usize).min(N - 1) { for a in (x - r).max(0.0) as usize..=((x + r) as usize).min(N - 1) { let d = ((a as f64 + 0.5 - x).powi(2) + (b as f64 + 0.5 - y).powi(2)) / (r * r); if d < 1.0 { let h = (tall * (1.0 - 0.45 * d as f32) * 4.0) as u8; let q = &mut quarter_m[b * N + a]; *q = (*q).max(h) } } }
        } }
        Ok(Canopy { tile: t, size: N as u32, quarter_m })
    }
}
/// The tile of zoom 14 that holds a finer one, and where that lies in it, in the map's 4096 steps.
fn within(t: Tile) -> (Tile, [f64; 4]) { let k = t.z - 14; let w = 4096.0 / (1u32 << k) as f64; let up = Tile { z: 14, x: t.x >> k, y: t.y >> k }; let (x, y) = ((t.x - (up.x << k)) as f64 * w, (t.y - (up.y << k)) as f64 * w); (up, [x, y, x + w, y + w]) }
/// From 0 to 1, always the same for the same place.
fn chance(x: i64, y: i64) -> f32 { let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F); h = (h ^ (h >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9); ((h ^ (h >> 32)) & 0xffff) as f32 / 65535.0 }
/// Twice the area; positive for the outlines of the map's tiles, whose rows run down, and negative for holes.
fn twice(r: &[(f64, f64)]) -> f64 { (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.0 * b.1 - b.0 * a.1 }).sum() }
/// The same in latitude and longitude, positive counter-clockwise seen from above.
fn turning(r: &[(f64, f64)]) -> f64 { (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.1 * b.0 - b.1 * a.0 }).sum() }
/// The part of an outline inside a box.
fn clip(r: &[(f64, f64)], b: [f64; 4]) -> Vec<(f64, f64)> {
    let mut p = r.to_vec();
    for side in 0..4 { let far = |q: (f64, f64)| match side { 0 => q.0 - b[0], 1 => q.1 - b[1], 2 => b[2] - q.0, _ => b[3] - q.1 }; if p.iter().all(|&q| far(q) >= 0.0) { continue } let mut out = Vec::with_capacity(p.len() + 4);
        for i in 0..p.len() { let (a, c) = (p[i], p[(i + 1) % p.len()]); let (u, v) = (far(a), far(c)); if u >= 0.0 { out.push(a) } if (u >= 0.0) != (v >= 0.0) { let k = u / (u - v); out.push((a.0 + (c.0 - a.0) * k, a.1 + (c.1 - a.1) * k)) } } p = out }
    p
}
/// The parts of a line inside a box.
fn stretches(l: &[(f64, f64)], b: [f64; 4]) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = vec![]; let mut run: Vec<(f64, f64)> = vec![];
    for w in l.windows(2) { let (a, d) = (w[0], (w[1].0 - w[0].0, w[1].1 - w[0].1)); let (mut from, mut to) = (0.0f64, 1.0f64);
        for (p, q) in [(-d.0, a.0 - b[0]), (d.0, b[2] - a.0), (-d.1, a.1 - b[1]), (d.1, b[3] - a.1)] { if p == 0.0 { if q < 0.0 { to = -1.0 } } else if p < 0.0 { from = from.max(q / p) } else { to = to.min(q / p) } }
        if from >= to { if run.len() > 1 { out.push(std::mem::take(&mut run)) } run.clear(); continue } let at = |k: f64| (a.0 + d.0 * k, a.1 + d.1 * k); if from > 0.0 || run.is_empty() { if run.len() > 1 { out.push(std::mem::take(&mut run)) } run = vec![at(from)] } run.push(at(to)); if to < 1.0 { out.push(std::mem::take(&mut run)) } }
    if run.len() > 1 { out.push(run) } out
}

#[derive(Clone, Debug)] enum Value { Text(String), Number(f64), Yes(bool) }
/// Something on the map: points (1), lines (2) or areas (3), in steps of 4096 to a tile.
struct Thing { kind: u8, about: Vec<(Arc<str>, Value)>, parts: Vec<Vec<(f64, f64)>> }
impl Thing {
    fn get(&self, key: &str) -> Option<&Value> { self.about.iter().find(|a| &*a.0 == key).map(|a| &a.1) }
    fn text(&self, key: &str) -> &str { match self.get(key) { Some(Value::Text(t)) => t, _ => "" } }
    fn number(&self, key: &str) -> Option<f64> { match self.get(key)? { Value::Number(n) => Some(*n), Value::Yes(b) => Some(*b as u8 as f64), Value::Text(t) => t.parse().ok() } }
}
/// Reads the wire format of protocol buffers, as far as Mapbox's vector tiles need it. Whatever is broken ends the reading.
struct Wire<'a>(&'a [u8]);
enum Field<'a> { Whole(u64), Bytes(&'a [u8]), Four([u8; 4]), Eight([u8; 8]) }
impl<'a> Wire<'a> {
    fn whole(&mut self) -> Option<u64> { let mut v = 0u64; for k in 0..10 { let (&b, rest) = self.0.split_first()?; self.0 = rest; v |= ((b & 127) as u64) << (7 * k); if b < 128 { return Some(v) } } None }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { if n > self.0.len() { return None } let (a, b) = self.0.split_at(n); self.0 = b; Some(a) }
    fn field(&mut self) -> Option<(u64, Field<'a>)> { if self.0.is_empty() { return None } let k = self.whole()?; Some((k >> 3, match k & 7 { 0 => Field::Whole(self.whole()?), 1 => Field::Eight(self.take(8)?.try_into().ok()?), 2 => { let n = self.whole()? as usize; Field::Bytes(self.take(n)?) } 5 => Field::Four(self.take(4)?.try_into().ok()?), _ => return None })) }
}
fn layer(tile: &[u8], want: &str) -> Vec<Thing> {
    let mut w = Wire(tile); while let Some((k, f)) = w.field() { let (3, Field::Bytes(b)) = (k, f) else { continue };
        let (mut name, mut keys, mut values, mut raw, mut extent) = ("", vec![], vec![], vec![], 4096.0); let mut l = Wire(b);
        while let Some((k, f)) = l.field() { match (k, f) {
            (1, Field::Bytes(b)) => name = std::str::from_utf8(b).unwrap_or(""), (2, Field::Bytes(b)) => raw.push(b), (3, Field::Bytes(b)) => keys.push(Arc::<str>::from(String::from_utf8_lossy(b))), (5, Field::Whole(n)) => extent = n.max(1) as f64,
            (4, Field::Bytes(b)) => { let mut v = Value::Text(String::new()); let mut w = Wire(b); while let Some((k, f)) = w.field() { v = match (k, f) { (1, Field::Bytes(b)) => Value::Text(String::from_utf8_lossy(b).into()), (2, Field::Four(b)) => Value::Number(f32::from_le_bytes(b) as f64), (3, Field::Eight(b)) => Value::Number(f64::from_le_bytes(b)), (4 | 5, Field::Whole(n)) => Value::Number(n as i64 as f64), (6, Field::Whole(n)) => Value::Number(((n >> 1) as i64 ^ -((n & 1) as i64)) as f64), (7, Field::Whole(n)) => Value::Yes(n != 0), _ => continue } } values.push(v) }
            _ => {} } }
        if name != want { continue } let k = 4096.0 / extent;
        return raw.into_iter().map(|b| {
            let mut t = Thing { kind: 0, about: vec![], parts: vec![] }; let mut w = Wire(b);
            while let Some((n, f)) = w.field() { match (n, f) {
                (2, Field::Bytes(b)) => { let mut w = Wire(b); while let (Some(a), Some(v)) = (w.whole(), w.whole()) { if let (Some(a), Some(v)) = (keys.get(a as usize), values.get(v as usize)) { t.about.push((a.clone(), v.clone())) } } }
                (3, Field::Whole(n)) => t.kind = n as u8,
                (4, Field::Bytes(b)) => { let mut w = Wire(b); let (mut x, mut y) = (0i64, 0i64); while let Some(c) = w.whole() { let (what, n) = (c & 7, c >> 3); if what == 7 { continue } for _ in 0..n { let (Some(a), Some(b)) = (w.whole(), w.whole()) else { return t }; x = x.wrapping_add((a >> 1) as i64 ^ -((a & 1) as i64)); y = y.wrapping_add((b >> 1) as i64 ^ -((b & 1) as i64)); if what == 1 { t.parts.push(vec![]) } if let Some(p) = t.parts.last_mut() { p.push((x as f64 * k, y as f64 * k)) } } } }
                _ => {} } } t }).collect() }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*; use crate::World; use std::path::Path;
    fn world() -> World { World::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false) }
    #[test] fn shapes_are_cut_at_the_edge() {
        let square = [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)]; let b = [0.0, 0.0, 4096.0, 4096.0]; assert_eq!(twice(&clip(&square, b)), 200.0); assert!(clip(&square, [20.0, 20.0, 30.0, 30.0]).len() < 3);
        let parts = stretches(&[(-5.0, 5.0), (5.0, 5.0), (5.0, -5.0), (15.0, -5.0), (15.0, 5.0)], b); assert_eq!(parts, vec![vec![(0.0, 5.0), (5.0, 5.0), (5.0, 0.0)], vec![(15.0, 0.0), (15.0, 5.0)]]);
    }
    #[test] fn the_edge_of_a_survey_leaves_no_specks() {
        // Half a meadow, with a dark pond in it, and half nearly black as the packing leaves it.
        let p = image::RgbaImage::from_fn(256, 256, |x, y| { let k = ((x * 7 + y * 13) % 9) as u8; image::Rgba(if x > 120 + y / 8 { [k, k / 2, k + 3, 255] } else if (40..60).contains(&x) && (40..47).contains(&y) { [20, 24, 26, 255] } else { [90 + k, 110, 60, 255] }) }); let n = nothing(&p);
        for (k, q) in p.pixels().enumerate() { assert_eq!(n[k], q.0[1] < 10, "{} {}: {:?}", k % 256, k / 256, q.0) } assert!(nothing(&image::RgbaImage::from_pixel(256, 256, image::Rgba([5, 5, 5, 255]))).iter().all(|&b| b));
    }
    #[test] fn broken_tiles_are_only_empty() { for n in 0..60u8 { let junk: Vec<u8> = (0..200u32).map(|k| (k.wrapping_mul(n as u32 * 37 + 11) >> 3) as u8).collect(); layer(&junk, "building"); } }
    /// Needs the network the first time.
    #[test] fn heights_are_true() {
        let w = world(); for (name, lat, lon, h, slack) in [("Munich airport", 48.3538, 11.7861, 448.0, 6.0), ("Zugspitze", 47.4211, 10.9853, 2950.0, 25.0), ("Vienna airport", 48.1103, 16.5697, 183.0, 6.0), ("Innsbruck airport", 47.2602, 11.3439, 579.0, 5.0), ("Frankfurt airport", 50.0333, 8.5706, 105.0, 8.0), ("Rome Fiumicino", 41.8045, 12.2509, 3.0, 5.0), ("Heathrow", 51.4706, -0.4619, 24.0, 5.0)] {
            w.prepare(lat, lon, 150.0, &|_| {}).unwrap_or_else(|e| panic!("{name}: {e}")); let s = w.ground(lat, lon); println!("{name}: {:.1} m, expected {h}", s.height); assert!(s.exact && (s.height - h).abs() < slack, "{name}: {}", s.height) }
        // No step from one tile to the next, nor where France's survey ends and this begins: at Kehl on the Rhine and in the woods of the Saar.
        for (lat, lon) in [(48.35, 11.79), (47.42, 10.985), (48.573, 7.80), (49.16, 7.0)] { let t = Tile::at(lat, lon, 15); let (a, b) = (w.0.heights(t).unwrap(), w.0.heights(Tile { x: t.x + 1, ..t }).unwrap()); let worst = (0..=CELLS).map(|j| (a.h[j * 65 + 64] - b.h[j * 65]).abs()).fold(0.0, f32::max); println!("{t:?}: {worst:.2} m"); assert!(worst < 0.6) }
    }
    #[test] fn munich_has_streets_houses_water_and_woods() {
        let w = world(); let t = Tile::at(48.137, 11.575, 15); let b = w.0.eu_buildings(t).unwrap(); let up = Tile::at(48.137, 11.575, 14); let s = w.0.eu_streets(up).unwrap(); let v = w.0.eu_water(Tile::at(47.90, 11.31, 12)).unwrap(); 
        let tall = b.iter().map(|b| b.height_m).fold(0.0, f32::max); let high = |lat, lon| w.0.eu_canopy(Tile::at(lat, lon, 16)).unwrap().quarter_m.iter().filter(|&&q| q > 40).count();
        // The great forests about the city, and the middle of the airport.
        let woods = [("Ebersberger Forst", 48.125, 11.90), ("Forstenrieder Park", 48.035, 11.49), ("Perlacher Forst", 48.075, 11.585)].map(|(n, a, o)| { let h = high(a, o); println!("{n}: {:.0} % crowns", h as f32 / 655.36); h }); let bare = high(48.3538, 11.7861); println!("airport: {bare}"); println!("{} houses, the tallest {tall:.0} m; {} ways, {} in town; {} waters, {:?}", b.len(), s.ways.len(), s.ways.iter().filter(|w| w.town).count(), v.len(), v.iter().map(|v| v.level_m as i32).collect::<Vec<_>>());
        assert!(b.len() > 150 && s.ways.len() > 200 && !v.is_empty() && woods.iter().all(|&h| h > 20_000) && bare < 6_000 && b.iter().all(|b| b.ring.iter().all(|p| (48.0..48.3).contains(&p.0) && (11.4..11.7).contains(&p.1)) && turning(&b.ring) > 0.0));
    }
}
