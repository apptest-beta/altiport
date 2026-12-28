# Altiport

A flight simulator for Windows: real aircraft physics, cockpits you can click, real aerial photos and heights, live airports, air traffic control and a tower mode.

## Play it

1. [Download the test version](../../raw/play/Altiport-test.zip) (about 1 GB; you have to be signed in and invited to this repo).
2. Unzip the whole folder, then start `Altiport.exe`. The game does not run from inside the zip.
3. If Windows does not know the program, click "More info", then "Run anyway".

You need Windows 10 or 11 (64-bit), a proper graphics card and internet: the map downloads while you fly, about 100 to 200 MB for each new area.
If the game crashes, send back `data\last-crash.txt` from its folder.

## What is in here

- `crates/`: the game, in Rust with Bevy. `crates/app` is the program itself.
- `assets/`: sounds, voices, menu pictures, airport models and shaders.
- `scripts/` and `crates/world/tools/`: what builds the game and makes the airports.
- `vendor/jsbsim`: the flight physics.
- `docs/credits/`: who made the aircraft, voices, models and maps, and under which licence.

The code is newer than the test version.

## Build it

The aircraft are too big for here. Copy the folder `assets-src` out of the zip into this folder first. Then:

```
node scripts/q.mjs engine
node scripts/q.mjs raw cargo build -j 1 -p altiport
```

## Rights

The aircraft come from FlightGear (GPL). Some radio voices and satellite pictures are for non-commercial use only, so the game must not be sold with them in it. See `docs/credits/`.
