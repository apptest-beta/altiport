# Switzerland (`crates/world/src/ch.rs`)

Free use of all of it with the source named: general terms of the Federal Spatial Data Infrastructure (geo.admin.ch, 30 May 2022), read on 26 December 2026.

| What | Source | Credit line |
|---|---|---|
| Aerial photos | SWISSIMAGE, `wmts.geo.admin.ch` | "© swisstopo" |
| Heights, 10 m, also of a belt of the neighbours | swissALTIRegio, `data.geo.admin.ch` | "© swisstopo" |
| Houses with heights, roads, railways, lakes, car parks | base map `ch.swisstopo.base.vt`, `vectortiles0-4.geo.admin.ch` | "© swisstopo" |
| Tree heights, 2 m | vegetation height model of the national forest inventory (LFI), laser surveys of 2017 to 2025; `trees-ch.bin` says where each square lies in them (`tools/trees-ch.mjs`) | "BAFU, LFI" |

The map draws houses without roofs; small ones get a pitched roof under the measured height.
