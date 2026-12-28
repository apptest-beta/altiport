//! Tree heights from IGN's laser survey, and buildings and water from IGN's map database, BD TOPO.
use crate::{Building, Canopy, Carries, Streets, Way, HALF, Inner, Roof, Use, Water, airports::{airports, inside}};
use geo::Tile;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Pixels along one side of a canopy tile.
const FINE: usize = 256;

impl Inner {
    pub(crate) fn canopy(&self, t: Tile) -> Result<Canopy, String> {
        let file = self.home(t).join(format!("canopy/{}/{}/{}.u8", t.z, t.x, t.y));
        if let Ok(quarter_m) = std::fs::read(&file) && quarter_m.len() == FINE * FINE { return Ok(Canopy { tile: t, size: FINE as u32, quarter_m }) }
        let w = 2.0 * HALF / (1u64 << t.z) as f64; let (x, y) = (-HALF + t.x as f64 * w, HALF - t.y as f64 * w);
        let b = self.download(&format!("https://data.geopf.fr/wms-r/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&STYLES=&CRS=EPSG:3857&LAYERS=IGNF_LIDAR-HD_MNH_ELEVATION.ELEVATIONGRIDCOVERAGE.LAMB93&FORMAT=image/x-bil;bits=32&WIDTH={FINE}&HEIGHT={FINE}&BBOX={},{},{},{}", x, y - w, x + w, y))?;
        if b.len() != FINE * FINE * 4 { return Err(format!("canopy {t:?}: {}", String::from_utf8_lossy(&b[..b.len().min(120)]))) }
        // Beyond the survey (Italy, Switzerland) there is no value, which counts as bare.
        let quarter_m: Vec<u8> = bytemuck::pod_collect_to_vec::<u8, f32>(&b).iter().map(|&h| if (0.5..150.0).contains(&h) { (h * 4.0).round().min(255.0) as u8 } else { 0 }).collect();
        self.keep(&file, &quarter_m); Ok(Canopy { tile: t, size: FINE as u32, quarter_m })
    }
    pub(crate) fn buildings(&self, t: Tile) -> Result<Vec<Building>, String> {
        self.features("buildings", t, "batiment", "nature,usage_1,construction_legere,etat_de_l_objet,hauteur,nombre_d_etages,altitude_minimale_sol,altitude_minimale_toit,altitude_maximale_toit,materiaux_de_la_toiture", |all: Vec<Feature<House>>| {
            let ground = self.heights(t)?;
            Ok(all.into_iter().filter(|f| in_service(&f.properties.state)).flat_map(|f| { let p = f.properties; f.geometry.coordinates.into_iter().map(move |r| (p.clone(), r)) }).filter_map(|(p, rings)| {
                let mut ring = outline(rings.first()?); if ring.len() < 3 || Tile::at(ring[0].0, ring[0].1, t.z) != t { return None }
                if area(&ring) < 0.0 { ring.reverse() }
                let ground_m = ring.iter().map(|q| ground.at(q.0, q.1).0 as f32).fold(f32::MAX, f32::min);
                let storeys = p.storeys.filter(|&n| n > 0.0).map(|n| n * 2.9 + 0.4);
                let height_m = p.height.or_else(|| Some(p.eaves? - p.foot?)).or(storeys).unwrap_or(if p.light == Some(true) { 2.6 } else { 5.0 }).clamp(2.0, 120.0);
                let ridge_m = p.eaves.zip(p.ridge).map(|(a, b)| (b - a).clamp(0.0, 25.0));
                let (nature, usage) = (p.nature.as_deref().unwrap_or(""), p.usage.as_deref().unwrap_or(""));
                let hangar = airports().iter().any(|a| a.hangars.iter().any(|h| inside(&ring, h.0, h.1)));
                let use_ = match (nature, usage) {
                    _ if hangar => Use::Hangar,
                    ("Eglise" | "Église" | "Chapelle", _) | (_, "Religieux") => Use::Church,
                    ("Serre" | "Silo", _) | (_, "Agricole") => Use::Farm,
                    (_, "Industriel") | ("Industriel, agricole ou commercial", _) => Use::Industry,
                    (_, "Résidentiel") => Use::House,
                    _ => Use::Other,
                };
                // Two digits: the main and the second material, as the land registry codes them.
                let roof = match p.roof.as_deref().and_then(|c| c.chars().find(|c| *c != '0')) { Some('1') => Roof::Tiles, Some('2') => Roof::Slate, Some('3') => Roof::Metal, Some('4') => Roof::Concrete, _ => Roof::Unknown };
                Some(Building { ring, ground_m, height_m, use_, ridge_m, roof, light: p.light == Some(true), year: 0 })
            }).collect())
        })
    }
    pub(crate) fn water(&self, t: Tile) -> Result<Vec<Water>, String> {
        self.features("water", t, "surface_hydrographique", "nature,position_par_rapport_au_sol,persistance,etat_de_l_objet,cpx_toponyme_de_plan_d_eau,cpx_toponyme_de_cours_d_eau", |all: Vec<Feature<Pool>>| {
            let ground = self.heights(t)?;
            Ok(all.into_iter().filter(|f| { let p = &f.properties; in_service(&p.state) && p.lasting.as_deref() == Some("Permanent") && !p.level.as_deref().is_some_and(|l| l.starts_with('-')) && p.nature.as_deref() != Some("Marais") }).flat_map(|f| {
                let name = f.properties.lake.or(f.properties.river).unwrap_or_default(); let flowing = f.properties.nature.as_deref().is_some_and(|n| n.starts_with("Ecoulement") || n == "Canal");
                f.geometry.coordinates.into_iter().map(move |r| (name.clone(), flowing, r))
            }).filter_map(|(name, flowing, raw)| {
                let rings: Vec<_> = raw.iter().map(|r| outline(r)).collect(); if rings.first()?.len() < 3 { return None }
                let levels: Vec<Vec<f32>> = raw.iter().zip(&rings).map(|(r, o)| r.iter().zip(o).map(|(p, q)| p.get(2).filter(|&&z| z > 0.0).map_or_else(|| ground.at(q.0, q.1).0, |&z| z) as f32).collect()).collect();
                let mut sorted = levels[0].clone(); sorted.sort_by(f32::total_cmp);
                Some(Water { name, rings, level_m: sorted[sorted.len() / 2], levels, flowing })
            }).collect())
        })
    }
    pub(crate) fn streets(&self, t: Tile) -> Result<Streets, String> {
        let here = |line: &[Vec<f64>]| line.first().is_some_and(|p| p.len() > 1 && Tile::at(p[1], p[0], t.z) == t); let points = |line: &[Vec<f64>]| line.iter().filter(|p| p.len() > 1).map(|p| (p[1], p[0], p.get(2).filter(|&&z| z > 0.0).map_or(0.0, |&z| z as f32))).collect::<Vec<_>>();
        let level = |l: &Option<String>| l.as_deref().and_then(|l| l.parse::<i8>().ok()).map_or(-1, |l| l.signum());
        let mut ways = self.features("roads", t, "troncon_de_route", "nature,importance,fictif,position_par_rapport_au_sol,etat_de_l_objet,nombre_de_voies,largeur_de_chaussee,sens_de_circulation,vitesse_moyenne_vl,urbain,acces_vehicule_leger", |all: Vec<Feature<Road, Line>>| Ok(all.into_iter().filter_map(|f| {
            let p = f.properties; let line = f.geometry.coordinates; if !in_service(&p.state) || p.made_up == Some(true) || !here(&line) || !matches!(p.access.as_deref(), None | Some("Libre" | "A péage" | "À péage")) { return None }
            let rank: u8 = p.importance.as_deref()?.parse().ok()?; let nature = p.nature.as_deref().unwrap_or(""); if rank > 5 || !matches!(nature, "Type autoroutier" | "Route à 2 chaussées" | "Route à 1 chaussée" | "Bretelle" | "Rond-point") { return None }
            let carries = match (nature, rank) { ("Type autoroutier", _) => Carries::Motorway, (_, 1..=3) => Carries::Main, _ => Carries::Local }; let lanes = p.lanes.unwrap_or(2.0).clamp(1.0, 6.0); let one_way = match p.sense.as_deref() { Some("Sens direct") => 1, Some("Sens inverse") => -1, _ => 0 };
            Some(Way { line: points(&line), carries, kmh: p.kmh.filter(|&v| v > 5.0).unwrap_or(match carries { Carries::Motorway => 120.0, Carries::Main => 70.0, _ => 40.0 }).min(130.0), width_m: p.width.filter(|&w| w > 2.0).unwrap_or(lanes * 3.0), lanes: lanes as u8, one_way, level: level(&p.level), town: p.town == Some(true) })
        }).collect()))?;
        ways.extend(self.features("rails", t, "troncon_de_voie_ferree", "nature,position_par_rapport_au_sol,etat_de_l_objet,nombre_de_voies", |all: Vec<Feature<Rail, Line>>| Ok(all.into_iter().filter_map(|f| {
            let p = f.properties; let line = f.geometry.coordinates; if !in_service(&p.state) || !here(&line) { return None } let fast = match p.nature.as_deref()? { "LGV" => true, "Voie ferrée principale" => false, _ => return None }; let tracks = p.tracks.unwrap_or(1.0).clamp(1.0, 2.0);
            Some(Way { line: points(&line), carries: if fast { Carries::FastTrain } else { Carries::Train }, kmh: if fast { 270.0 } else { 100.0 }, width_m: tracks * 4.2, lanes: tracks as u8, one_way: 0, level: level(&p.level), town: false })
        }).collect()))?);
        let lots = self.features("lots", t, "equipement_de_transport", "nature,etat_de_l_objet", |all: Vec<Feature<Lot>>| Ok(all.into_iter().filter(|f| in_service(&f.properties.state) && f.properties.nature.as_deref() == Some("Parking")).flat_map(|f| f.geometry.coordinates).filter_map(|r| { let r = outline(r.first()?); (r.len() > 2 && Tile::at(r[0].0, r[0].1, t.z) == t).then_some(r) }).collect()))?;
        Ok(Streets { ways, lots })
    }
    /// Asks BD TOPO for what lies in a tile and keeps what `make` takes out of the answer, which is about a tenth of its size.
    fn features<P: DeserializeOwned, G: DeserializeOwned, T: Serialize + DeserializeOwned>(&self, folder: &str, t: Tile, kind: &str, fields: &str, make: impl FnOnce(Vec<Feature<P, G>>) -> Result<Vec<T>, String>) -> Result<Vec<T>, String> {
        let file = self.home(t).join(format!("{folder}/{}/{}/{}.json", t.z, t.x, t.y));
        if let Some(kept) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) { return Ok(kept) }
        const PAGE: usize = 5000;
        let ((n, w), (s, e)) = (t.lat_lon(0.0, 0.0), t.lat_lon(1.0, 1.0)); let mut all = vec![];
        loop {
            let b = self.download(&format!("https://data.geopf.fr/wfs/ows?SERVICE=WFS&VERSION=2.0.0&REQUEST=GetFeature&OUTPUTFORMAT=application/json&SRSNAME=EPSG:4326&TYPENAMES=BDTOPO_V3:{kind}&COUNT={PAGE}&STARTINDEX={}&PROPERTYNAME=geometrie,{fields}&BBOX={s},{w},{n},{e},urn:ogc:def:crs:EPSG::4326", all.len()))?;
            let page: Collection<P, G> = serde_json::from_slice(&b).map_err(|e| format!("{folder} {t:?}: {e}: {}", String::from_utf8_lossy(&b[..b.len().min(160)])))?;
            let last = page.features.len() < PAGE; all.extend(page.features); if last { break }
        }
        let made = make(all)?; if let Ok(b) = serde_json::to_vec(&made) { self.keep(&file, &b) } Ok(made)
    }
}
fn in_service(state: &Option<String>) -> bool { state.as_deref().is_none_or(|s| s == "En service") }
/// Longitude first in the data, latitude first with us; the repeated last point goes.
fn outline(ring: &[Vec<f64>]) -> Vec<(f64, f64)> {
    let mut r: Vec<_> = ring.iter().filter(|p| p.len() > 1).map(|p| (p[1], p[0])).collect(); if r.len() > 1 && r.first() == r.last() { r.pop(); } r
}
/// Twice the area in square degrees, positive when it runs counter-clockwise seen from above.
fn area(r: &[(f64, f64)]) -> f64 { (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.1 * b.0 - b.1 * a.0 }).sum() }

#[derive(Deserialize)] #[serde(bound = "P: DeserializeOwned, G: DeserializeOwned")] struct Collection<P, G> { features: Vec<Feature<P, G>> }
#[derive(Deserialize)] struct Feature<P, G = Shape> { geometry: G, properties: P }
#[derive(Deserialize)] struct Line { coordinates: Vec<Vec<f64>> }
/// Polygons, each an outline and its holes, each a list of longitude, latitude and height.
#[derive(Deserialize)] struct Shape { coordinates: Vec<Vec<Vec<Vec<f64>>>> }
#[derive(Clone, Deserialize)] struct House {
    nature: Option<String>, #[serde(rename = "usage_1")] usage: Option<String>, #[serde(rename = "construction_legere")] light: Option<bool>, #[serde(rename = "etat_de_l_objet")] state: Option<String>,
    #[serde(rename = "hauteur")] height: Option<f32>, #[serde(rename = "nombre_d_etages")] storeys: Option<f32>, #[serde(rename = "altitude_minimale_sol")] foot: Option<f32>,
    #[serde(rename = "altitude_minimale_toit")] eaves: Option<f32>, #[serde(rename = "altitude_maximale_toit")] ridge: Option<f32>, #[serde(rename = "materiaux_de_la_toiture")] roof: Option<String>,
}
#[derive(Deserialize)] struct Road {
    nature: Option<String>, importance: Option<String>, #[serde(rename = "fictif")] made_up: Option<bool>, #[serde(rename = "position_par_rapport_au_sol")] level: Option<String>, #[serde(rename = "etat_de_l_objet")] state: Option<String>, #[serde(rename = "nombre_de_voies")] lanes: Option<f32>,
    #[serde(rename = "largeur_de_chaussee")] width: Option<f32>, #[serde(rename = "sens_de_circulation")] sense: Option<String>, #[serde(rename = "vitesse_moyenne_vl")] kmh: Option<f32>, #[serde(rename = "urbain")] town: Option<bool>, #[serde(rename = "acces_vehicule_leger")] access: Option<String>,
}
#[derive(Deserialize)] struct Rail { nature: Option<String>, #[serde(rename = "position_par_rapport_au_sol")] level: Option<String>, #[serde(rename = "etat_de_l_objet")] state: Option<String>, #[serde(rename = "nombre_de_voies")] tracks: Option<f32> }
#[derive(Deserialize)] struct Lot { nature: Option<String>, #[serde(rename = "etat_de_l_objet")] state: Option<String> }
#[derive(Deserialize)] struct Pool {
    nature: Option<String>, #[serde(rename = "position_par_rapport_au_sol")] level: Option<String>, #[serde(rename = "persistance")] lasting: Option<String>, #[serde(rename = "etat_de_l_objet")] state: Option<String>,
    #[serde(rename = "cpx_toponyme_de_plan_d_eau")] lake: Option<String>, #[serde(rename = "cpx_toponyme_de_cours_d_eau")] river: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::World;
    fn world() -> World { World::open(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cache")), false) }
    /// These need the network the first time.
    #[test] fn courchevel_has_a_hangar_and_spruces() {
        let w = world(); let t = Tile::at(45.3972, 6.6345, 15); let all: Vec<_> = [t, Tile { y: t.y + 1, ..t }, Tile { x: t.x - 1, ..t }].into_iter().flat_map(|t| w.0.buildings(t).unwrap()).collect();
        let hangars: Vec<_> = all.iter().filter(|b| b.use_ == Use::Hangar).collect(); println!("{} buildings, hangars {:?}", all.len(), hangars.iter().map(|b| (b.height_m, b.ridge_m, b.ground_m)).collect::<Vec<_>>());
        assert!(hangars.len() == 1 && all.len() > 20 && all.iter().all(|b| area(&b.ring) > 0.0) && (hangars[0].ground_m - 2006.0).abs() < 8.0);
        // The forest east of the runway against the bare runway itself.
        let c = w.0.canopy(Tile::at(45.3985, 6.6400, 16)).unwrap(); let tall = c.quarter_m.iter().filter(|&&q| q > 40).count(); println!("{} % of the tile is higher than 10 m, highest {} m", tall * 100 / c.quarter_m.len(), *c.quarter_m.iter().max().unwrap() as f32 / 4.0); assert!(tall * 100 / c.quarter_m.len() > 15);
        let r = &airports()[0].runways[0]; for along in [150.0, 300.0, 450.0] { let (lat, lon) = r.at(along, 0.0); let t = Tile::at(lat, lon, 16); let c = w.0.canopy(t).unwrap(); let (x, y) = Tile::units(lat, lon, 16); let (i, j) = ((x.fract() * 256.0) as usize, (y.fract() * 256.0) as usize); assert!(c.quarter_m[j * 256 + i] < 4); }
    }
    #[test] fn lyon_airport_has_a_motorway_a_fast_railway_and_car_parks() {
        let s = world().0.streets(Tile::at(45.7205, 5.0800, 14)).unwrap(); let km = |c: Carries| s.ways.iter().filter(|w| w.carries == c).map(|w| w.line.windows(2).map(|p| geo::distance_bearing((p[0].0, p[0].1), (p[1].0, p[1].1)).0).sum::<f64>()).sum::<f64>() / 1000.0;
        println!("{} ways, {:.1} km of motorway, {:.1} main, {:.1} local, {:.1} rail; {} bridges, {} tunnels, {} car parks", s.ways.len(), km(Carries::Motorway), km(Carries::Main), km(Carries::Local), km(Carries::FastTrain), s.ways.iter().filter(|w| w.level > 0).count(), s.ways.iter().filter(|w| w.level < 0).count(), s.lots.len());
        assert!(km(Carries::FastTrain) > 1.0 && km(Carries::Main) + km(Carries::Local) > 4.0 && s.lots.len() > 3 && s.ways.iter().all(|w| w.line.len() > 1));
    }
    #[test] fn lake_annecy_is_level() {
        let all = world().0.water(Tile::at(45.86, 6.17, 12)).unwrap(); let lake = all.iter().max_by_key(|w| w.rings[0].len()).unwrap(); println!("{} waters; {:?} at {} m with {} islands", all.len(), lake.name, lake.level_m, lake.rings.len() - 1);
        assert!(all.iter().any(|w| w.name.contains("Annecy") && (w.level_m - 446.9).abs() < 0.6 && !w.flowing));
    }
}
