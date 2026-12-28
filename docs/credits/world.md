# Map data

| What | Source | Licence and credit line |
|---|---|---|
| Heights in France (zoom 12 and up) | IGN Géoplateforme, `ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES` | Licence Ouverte / Etalab 2.0. "© IGN" plus the download date (December 2026) |
| Aerial photos in France | IGN Géoplateforme, `ORTHOIMAGERY.ORTHOPHOTOS` | Licence Ouverte / Etalab 2.0. "© IGN" |
| Tree heights | IGN Géoplateforme, LiDAR HD, `IGNF_LIDAR-HD_MNH_ELEVATION` | Licence Ouverte / Etalab 2.0. "© IGN" |
| Buildings, water, airfield outlines and pavement | IGN BD TOPO V3 (`batiment`, `surface_hydrographique`, `aerodrome`, `piste_d_aerodrome`) | Licence Ouverte / Etalab 2.0. "© IGN" |
| Runway ends, windsocks, hangars, numbered stands (in `crates/world/src/airfields.json`) | OpenStreetMap | ODbL 1.0. "© OpenStreetMap contributors" with a link to openstreetmap.org/copyright. That file is a derived database and stays under ODbL |
| Lengths, elevations, surfaces, cross-check | OurAirports (ourairports.com/data) | Public domain |
| Declared distances, thresholds, slopes, lights, radio, direction of landing | Figures read from the French aeronautical publication (SIA), October and November 2026; no charts or text copied | Facts. "Not for real navigation" |
| Heights far away and outside France | Terrain Tiles (Terrarium) on the AWS open data registry | Several open sources, mainly SRTM and EU-DEM. Credit list: https://github.com/tilezen/joerd/blob/master/docs/attribution.md |
| Satellite pictures outside France | Sentinel-2 cloudless 2020 by EOX | CC BY-NC-SA 4.0, **non-commercial only**. "Sentinel-2 cloudless – https://s2maps.eu by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2020)" |

The EOX pictures must be replaced before the simulator is ever sold.
The game shows these lines under Credits in the main menu.

## Airfields: what is certain and what is not

- Checked by test against published lengths, headings and slopes: Courchevel, Megève, Méribel, L'Alpe d'Huez, Annecy, Chambéry, Albertville, Challes-les-Eaux, Saint-Rémy-de-Maurienne.
- Painted lines were measured on IGN's 20 cm photos, to about 0.3 m.
- Méribel's radio frequency (118.750) is from a 2019 listing and Megève's (132.055) from the FFPLUM field guide; the current official pages for these two could not be read.
- Parking places at the altiports were picked by eye on the photos; those at Annecy and Chambéry are the real numbered stands.
- Sallanches (LFHZ) is left out: a decree of 24 July 2020 closed it on 1 September 2020 and it no longer exists on the ground. Grenoble Alpes Isère (LFLS, 5.33 E) lies outside the detailed area.

## The Netherlands

| What | From | Licence |
|---|---|---|
| Aerial photos | Beeldmateriaal.nl, served by PDOK (https://www.pdok.nl) | CC BY 4.0 |
| Heights, height of trees and roofs | Actueel Hoogtebestand Nederland (AHN), served by PDOK | CC0 |
| Buildings and their years | BAG, Kadaster, served by PDOK | public domain |
| Roads, railways, water, car parks | TOP10NL, Kadaster, served by PDOK | CC BY 4.0 |
| Runways, taxiways, stands, holding points | © OpenStreetMap contributors | ODbL 1.0 |
| Rivers, roads and names on the chart | © OpenStreetMap contributors | ODbL 1.0 |

Runway lengths and headings of Schiphol are checked by test against the published ones.
