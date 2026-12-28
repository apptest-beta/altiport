# Flight model and systems
| What | Author | Licence | Address |
|---|---|---|---|
| JSBSim | Jon S. Berndt and contributors | LGPL-2.1-or-later | https://github.com/JSBSim-Team/jsbsim |
| Cessna 172P flight model, systems and scripts | FlightGear c172p team | GPL-2.0-or-later | https://github.com/c172p-team/c172p |
| `Aircraft/Generic/limits.nas` (warnings beyond the design limits) | FlightGear contributors | GPL-2.0-or-later | https://gitlab.com/flightgear/fgdata |

Changes to the Cessna's flight model, made by `scripts/tune-c172p.mjs` and marked "Altiport" in the files: mixture gain 1.27 to 0.99, zero-lift drag 0.027 to 0.030, mixture table of the autostart refitted and reckoned from sea-level pressure, new thrust and power tables for the 75-inch propeller, all fitted to the C172P handbook.

Change to JSBSim itself, marked "Altiport:" in `vendor/jsbsim` (FGFDMExec.cpp, FGWinds.h, FGWinds.cpp): the property `atmosphere/wake-p-rad_sec` adds a rolling motion of the air, for the wake behind airliners.
