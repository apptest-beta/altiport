# Scenery: sources

Surface photographs in `assets/scenery/stuff.bin`, all from Poly Haven (https://polyhaven.com, CC0). `crates/scenery/tools/stuff.mjs`
divides each by its average colour and puts its height map in the fourth channel.

| Texture | Author | Used for | Address |
|---|---|---|---|
| Asphalt 02 | Rob Tuytel | runways, flat roofs | https://polyhaven.com/a/asphalt_02 |
| Aerial Asphalt 01 | Rob Tuytel | runways from further away, weathering | https://polyhaven.com/a/aerial_asphalt_01 |
| White Plaster 02 | Rob Tuytel | walls | https://polyhaven.com/a/white_plaster_02 |
| Weathered Planks | Dario Barresi, Dimitrios Savva | chalets, balconies, barns | https://polyhaven.com/a/weathered_planks |
| Rock Wall 08 | Amal Kumar | stone walls | https://polyhaven.com/a/rock_wall_08 |
| Corrugated Iron 03 | Charlotte Baglioni | hangars, metal roofs | https://polyhaven.com/a/corrugated_iron_03 |
| Roof Slates 02 | Rob Tuytel | roofs | https://polyhaven.com/a/roof_slates_02 |
| Clay Roof Tiles 03 | Amal Kumar | roofs | https://polyhaven.com/a/clay_roof_tiles_03 |

Runway layouts, building outlines and heights, tree heights and aerial photos come from `world`; see `world.md`.
Trees, windsocks, lamps, windows and shutters are modelled and painted by the code of this crate.
Where each building's wall material, window rhythm and colour come from: not from data. They are drawn at random to suit the building's use,
height and altitude. Outlines, heights and, where the land registry gives it, the roof covering are real.

Lyon Saint-Exupéry: terminal, tower and technical buildings (`assets/scenery/buildings`) and the vehicles on the apron (`assets/scenery/ramp`) come from the
FlightGear scenery library, https://flightgear.sourceforge.net/scenery, by its contributors. GPL-2.0. Converted, not redrawn.
Parked airliners are the A320neo named in `fgmodel.md`. Taxiways, holding points, gates and stands: © OpenStreetMap contributors, ODbL 1.0 (`crates/world/src/aprons.json`).

Showcase video: music "Silent Descent" by Eugenio Mininni, Mixkit Stock Music Free License.

Boarding bridges at Lyon (`assets/scenery/bridge`): the "glass" jetway and its texture from FlightGear's base package, https://gitlab.com/flightgear/fgdata, by its contributors. GPL-2.0-or-later. Converted and cut into moving parts, not redrawn.
Where the bridges stand: © OpenStreetMap contributors, ODbL 1.0. The airliners that fly, taxi and park are the A320neo named in `fgmodel.md`.

`assets/scenery/relief.bin` (slope, roughness and shading) and `assets/ground/relief.bin` come from the normal, roughness and occlusion maps of the same Poly Haven surfaces (CC0), packed by `scripts/make-pbr.mjs`. Ninth layer: Brushed Concrete 03, Amal Kumar, aprons and pale runways, https://polyhaven.com/a/brushed_concrete_03

## The Netherlands

Schiphol's terminals, piers, towers and hangars, the landmarks of Amsterdam, Rotterdam and Lelystad (`assets/scenery/buildings`), and the windmills, wind turbines, buoys, beacons, ships and lighthouses
(`assets/scenery/land`): FlightGear scenery library, https://flightgear.sourceforge.net/scenery, by its contributors. GPL-2.0. Converted, not redrawn; the sails and blades are cut off so that they can turn.
Where they stand comes from the same library (`assets/scenery/landmarks-nl.json`, made by `scripts/landmarks.mjs`).
Brick, window frames and stepped, neck and cornice gables are drawn by the code of this crate. Which house gets which is chance; its outline, height and year of building are real.

Big jets that fly, taxi and park (`assets/scenery/flying`, `assets/scenery/parked`), made by people of the FlightGear community. Converted, not redrawn.
- Boeing 787-9 and 787-10: the 787 family, by Omega95, islandmonkey, Jonathan Redpath, IskenderWang, Marsdolphin and others, https://github.com/legoboyvdlp/787-9 and FGAddon 787-8. Licence in its own LICENSE file.
- Airbus A350-900: A350XWB, by Sbyx, Jormappapa and others, https://github.com/FGMEMBERS/A350XWB. GPL-2.0-or-later.
- Airbus A380-800: A380-omega, by Muraleedharan (Omega95), Tapaninen, Toryx, Hamilton, Dalvi, Cunningham and Ampere, https://github.com/FGMEMBERS/A380-omega. GPL-2.0 since 31 May 2015.
