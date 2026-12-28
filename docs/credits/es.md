# Spain (`crates/world/src/es.rs`)

| What | Source | Licence, read at the source on 26 December 2026 | Credit line |
|---|---|---|---|
| Aerial photos | PNOA máxima actualidad, `https://www.ign.es/wmts/pnoa-ma` | CC BY 4.0 (`AccessConstraints` of the service; terms: https://www.ign.es/resources/licencia/Condiciones_licenciaUso_IGN.pdf) | "Obra derivada de PNOA CC-BY 4.0 scne.es" |
| Heights, 5 m | MDT, `https://servicios.idee.es/wcs-inspire/mdt`, coverage `Elevacion4258_5` | CC BY 4.0 (`AccessConstraints`) | "Obra derivada de MDT CC-BY 4.0 scne.es" |
| Heights of trees and roofs, 2.5 m, from the first laser survey | MDSn, `https://wcs-mds.idee.es/mds`, coverages `mdsn_v025` and `mdsn_e025` | CC BY 4.0 (`AccessConstraints`) | "Obra derivada de MDSn CC-BY 4.0 scne.es" |
| Roads, railways, lakes | IGN, `https://api-features.idee.es/collections` (`roadlink`, `railwaylink`, `standingwater`) | CC BY 4.0 (the licence each collection links to is the PDF above) | "Obra derivada de IGR Redes de Transporte, IGR Hidrografía CC-BY 4.0 scne.es" |
| Outlines of houses, Balearic Islands only | BTIB 1:5000 of 2018, Institut Cartogràfic i Geogràfic de les Illes Balears, `https://ideib.caib.es/geoserveis/rest/services/public/GOIB_BTIB_IB/MapServer`, layer 18 | CC BY 4.0 (`licenseInfo` of the service) | "Obra derivada de BTIB 2018 CC-BY icgib.org" |

The pictures and heights are changed (cut, sampled again, filled), so IGN's terms ask for the words "Obra derivada de".

Not used:

- BTIB 2021: newer, but its licence text says both CC BY-SA and CC BY 4.0.
- Catastro INSPIRE buildings: `ovc.catastro.meh.es` did not answer (time-out over http and https, from two networks), so neither its data nor its licence was seen.
- ICGC / Catalan INSPIRE buildings: the service answers, but gives nothing for a box, and rounds corners to about ten metres. There are no houses on the mainland.

Note: the 5 m model holds whole metres on flat land (75 to 91 % of the points at Palma, Maó, Ibiza and Barcelona airports), so `es_heights` smooths flat ground. Before smoothing, both ends of the seven open runways at LEPA, LEIB, LEMH and LEBL agree with OurAirports within 1.4 m.
