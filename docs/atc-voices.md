# What controllers and other pilots can say aloud

All of it is cut out of recordings of real air traffic radio (source and licence: `docs/credits/voices.md`; **take it out before the game is ever sold**). `scripts/atc-voices.mjs` makes it, `scripts/atc-cover.mjs` prints the tables below again, `scripts/atc-listen.mjs` makes the listening files.
A sentence that a desk never said comes whole from another controller (`controller-1` to `-3` are there only for that); pilots help one another in the same way. What nobody said is only written.

## Who is who

| Folder | Voice | Words understood by whisper in finished sentences (how many sentences) |
|---|---|---|
| `ground` | woman, about 195 Hz | 70 % (9) |
| `tower` | man, 145 Hz | 73 % (7) |
| `approach` | man, 136 Hz | 56 % (6) |
| `controller-1` | woman, 235 Hz | 72 % (2) |
| `controller-2` | man, 131 Hz | 80 % (1) |
| `controller-3` | woman, 195 Hz, same as ground | not tried |
| `pilot-1` | man, 127 Hz | 70 % (7) |
| `pilot-2` | man, higher, 163 Hz | 71 % (3) |
| `pilot-3` | high, 182 Hz, perhaps a woman | 62 % (3) |
| `pilot-4` | man, deep, 107 Hz | 58 % (3) |
| `pilot-5` | woman, about 200 Hz | 57 % (2) |
| `pilot-6` | man, 121 Hz | 50 % (3) |

Folders are told apart by measured voice, nobody listened to them: "man" and "woman" are guesses from the pitch. `ground` and `controller-3` are the same person. Pilots are put together from several people who sound alike.

## How sure this is

- Single words and pairs of digits: checked only by our own sound models (does it sound most like itself among about 60 radio words, or among all digits?). Whisper cannot judge half a second of radio.
- Longer phrases: whisper wrote down each one alone. It understood 82 word for word and 92 by half or more; what stayed below half was dropped. A phrase with a number, left or right in it had to be heard with exactly these.
- Finished sentences: see the table above. For comparison: whole transmissions straight from the recordings, uncut, are understood to 41 to 84 % depending on the speaker. So a wrong word there is often whisper, not the cut. It is no proof that every number is clear.

## Better wording

These would be spoken more often, or at all, if the game said them this way:

| Now | Better | Why |
|---|---|---|
| start up and push back approved | `start and push approved` (ground), `start up approved` (pilots) | recorded in one breath; `sound` already swaps it, the page still shows the long form |
| request start up and push back | `request push back` | one pilot said it; already swapped |
| request taxi | `ready for taxi` | already swapped |
| runway vacated | leave it out: `{cs} request taxi` says enough | nobody usable said "vacated" |
| taxi to stand / parking (readback) | `roger {cs}` | the pilots hardly ever said it |
| lined up runway .., ready for departure | `runway .. ready for departure` | "lined up" is swapped or left out |
| vacate left when able | `vacate to the left` | recorded in one breath; already swapped |
| good day (approach) | `hello` | already swapped |
| fly heading .. | `turn left / right heading ..` | recorded in one breath, much more often |
| .. five hundred feet | whole thousands, or a flight level | "hundred feet" is missing in the approach voice |
| unable runway .. expect runway .. | `expect runway ..` | nobody said "unable" |
| roger cancelled | `roger` | nobody said "cancelled" |
| join downwind / base, make straight in | none found | stays text |
| go around | none found | **no controller in 20 hours says it.** Stays text, so the page must make it stand out. Two of the pilot voices do say "going around" |
| you are on the runway / departed / landed without clearance | none found | stays text; `hold position` alone could be spoken |

## What a person should listen to

`shots/voices/atc-ground.wav`, `atc-tower.wav`, `atc-approach.wav`, `atc-pilots.wav`. Please listen for:
1. `approach`, `pilot-4`, `pilot-5`, `pilot-6`: the least clear by whisper. Are they still pleasant and understandable?
2. "left" and "right" behind a runway: whisper wrote "catch" for "left" of `pilot-1` and "guide" for "right" of `ground`. The transcript says the word is right, but it may be too short.
3. Tower "contact departure goodbye" (Swiss 907): whisper heard nothing in it once and most of it the other time.
4. Joints: sentences with many pieces, such as tower "Austrian 328, wind 070 degrees 8 knots, runway 13, cleared to land".
5. Whether a flight that suddenly speaks with another pilot's voice is disturbing: it happens whenever its own voice lacks a sentence.

## Every sentence, in percent

Drawn 200 times each with chance callsigns, runways, winds and heights.

### ground: 89 % with its own voice, 89 % with help

| Sentence | own voice % | with help % | helped by |
|---|---|---|---|
| `{cs} good day start up and push back approved facing north {q}` | 100 | 100 |  |
| `{cs} good day start up and push back approved {q}` | 100 | 100 |  |
| `{cs} start up and push back approved` | 100 | 100 |  |
| `{cs} good day start up approved {q}` | 100 | 100 |  |
| `{cs} taxi to holding point runway {rwy} follow the greens` | 100 | 100 |  |
| `{cs} taxi to holding point runway {rwy}` | 100 | 100 |  |
| `{cs} good day taxi to holding point runway {rwy} {q}` | 100 | 100 |  |
| `{cs} hold short of runway {rwy} contact tower {freq}` | 100 | 100 |  |
| `{cs} hold short of runway {rwy} contact tower` | 100 | 100 |  |
| `{cs} good day taxi to stand {n} follow the greens` | 100 | 100 |  |
| `{cs} taxi to stand {n}` | 100 | 100 |  |
| `{cs} taxi to parking` | 100 | 100 |  |
| `{cs} cross runway {rwy}` | 100 | 100 |  |
| `{cs} hold short of runway {rwy}` | 100 | 100 |  |
| `{cs} runway {rwy} approved` | 100 | 100 |  |
| `{cs} unable runway {rwy} expect runway {rwy}` | 0 | 0 |  |
| `{cs} hold position` | 100 | 100 |  |
| `{cs} continue taxi` | 100 | 100 |  |
| `{cs} roger cancelled` | 0 | 0 |  |

### tower: 34 % with its own voice, 82 % with help

| Sentence | own voice % | with help % | helped by |
|---|---|---|---|
| `{cs} good day continue to holding point runway {rwy}` | 100 | 100 |  |
| `{cs} hold short of runway {rwy} traffic on final` | 0 | 100 | controller-1, controller-3 |
| `{cs} hold short of runway {rwy} traffic on the runway` | 0 | 100 | controller-1, controller-3 |
| `{cs} runway {rwy} line up and wait` | 100 | 100 |  |
| `{cs} hold position` | 0 | 100 | ground |
| `{cs} {wind} runway {rwy} cleared for takeoff` | 100 | 100 |  |
| `{cs} contact departure goodbye` | 100 | 100 |  |
| `{cs} contact approach` | 100 | 100 |  |
| `{cs} good day continue approach runway {rwy} {wind}` | 100 | 100 |  |
| `{cs} continue approach runway {rwy}` | 100 | 100 |  |
| `{cs} continue approach traffic on the runway` | 0 | 100 | controller-1 |
| `{cs} continue approach traffic on final` | 0 | 100 | controller-1 |
| `{cs} {wind} runway {rwy} cleared to land` | 100 | 100 |  |
| `{cs} go around i say again go around climb straight ahead {alt}` | 0 | 0 |  |
| `{cs} roger climb straight ahead {alt}` | 0 | 77 | controller-3 |
| `{cs} welcome vacate {side} when able contact ground {freq}` | 0 | 100 | controller-1, controller-2 |
| `{cs} welcome vacate {side} when able contact ground` | 0 | 100 | controller-1, controller-2 |
| `{cs} welcome vacate when able contact ground` | 0 | 100 | controller-1 |
| `{cs} you are on the runway without clearance hold position` | 0 | 0 |  |
| `{cs} you departed without clearance continue climb` | 0 | 0 |  |
| `{cs} you landed without clearance vacate the runway` | 0 | 0 |  |
| `{cs} runway {rwy} approved` | 0 | 100 | ground |
| `{cs} unable runway {rwy} expect runway {rwy}` | 0 | 0 |  |
| `{cs} roger report final runway {rwy}` | 100 | 100 |  |
| `{cs} cross runway {rwy}` | 0 | 100 | ground |
| `{cs} taxi to holding point runway {rwy}` | 0 | 100 | ground |
| `{cs} taxi to stand {n}` | 0 | 100 | ground |
| `{cs} continue taxi` | 100 | 100 |  |
| `{cs} start up and push back approved` | 0 | 100 | ground |

### approach: 62 % with its own voice, 67 % with help

| Sentence | own voice % | with help % | helped by |
|---|---|---|---|
| `{cs} good day radar contact climb {alt}` | 77 | 77 |  |
| `{cs} frequency change approved goodbye` | 0 | 100 | controller-1 |
| `{cs} good day radar contact {q} expect ils approach runway {rwy}` | 100 | 100 |  |
| `{cs} good day radar contact {q} expect visual approach runway {rwy}` | 100 | 100 |  |
| `{cs} turn {side} heading {hdg}` | 100 | 100 |  |
| `{cs} fly heading {hdg}` | 100 | 100 |  |
| `{cs} turn {side} heading {hdg} descend {alt}` | 74 | 74 |  |
| `{cs} turn {side} heading {hdg} climb {alt}` | 74 | 74 |  |
| `{cs} fly heading {hdg} maintain {alt}` | 75 | 75 |  |
| `{cs} turn {side} heading {hdg} cleared ils approach runway {rwy} report final` | 100 | 100 |  |
| `{cs} turn {side} heading {hdg} descend {alt} cleared visual approach runway {rwy} report final` | 74 | 74 |  |
| `{cs} good day {q} join {side} downwind runway {rwy} report final` | 0 | 0 |  |
| `{cs} good day {q} join {side} base runway {rwy} report final` | 0 | 0 |  |
| `{cs} good day {q} make straight in approach runway {rwy} report final` | 0 | 0 |  |
| `{cs} contact tower {freq}` | 100 | 100 |  |
| `{cs} contact tower` | 100 | 100 |  |
| `{cs} roger cancelled` | 0 | 0 |  |
| `{cs} go around i say again go around` | 0 | 0 |  |
| `{cs} contact departure goodbye` | 100 | 100 |  |

### pilot: 56 % with its own voice, 86 % with help

| Sentence | own voice % | with help % | helped by |
|---|---|---|---|
| `good day {cs} established runway {rwy}` | 90 | 100 | pilot-1 |
| `{cs} final runway {rwy}` | 67 | 100 | pilot-1 |
| `good day {cs} request start up and push back` | 17 | 100 | pilot-1 |
| `{cs} request taxi` | 67 | 100 | pilot-1 |
| `{cs} ready for departure` | 100 | 100 |  |
| `{cs} runway vacated` | 0 | 0 |  |
| `{cs} going around` | 33 | 100 | pilot-3 |
| `{cs} holding short runway {rwy}` | 57 | 100 | pilot-1 |
| `{cs} lined up runway {rwy} ready for departure` | 90 | 100 | pilot-1 |
| `cleared to land runway {rwy} {cs}` | 89 | 100 | pilot-1 |
| `cleared for takeoff runway {rwy} {cs}` | 89 | 100 | pilot-1 |
| `line up and wait runway {rwy} {cs}` | 72 | 100 | pilot-1 |
| `continue approach {cs}` | 100 | 100 |  |
| `hold position {cs}` | 34 | 100 | pilot-1 |
| `start up and push back approved {cs}` | 33 | 100 | pilot-4 |
| `taxi to holding point runway {rwy} {cs}` | 51 | 100 | pilot-1 |
| `taxi to stand {n} {cs}` | 0 | 0 |  |
| `taxi to parking {cs}` | 0 | 0 |  |
| `cross runway {rwy} {cs}` | 34 | 100 | pilot-2 |
| `contact departure {cs} goodbye` | 50 | 100 | pilot-3 |
| `roger {cs}` | 100 | 100 |  |
