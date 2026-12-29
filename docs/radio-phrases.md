# What the controllers say

Written by the `atc` crate for whoever makes the voices. `Say.spoken` is always one of the patterns below, in small letters, without signs, numbers as words.
Only controllers (`Ground`, `Tower`, `Approach`, and `Information`) have a `spoken`; the pilot's lines are written only.
A test in `atc` holds every sentence it can say against the word list at the end, so nothing outside that list will come.
`text` may say more than `spoken` (names of stations, for example): names of places are never spoken.

## Variable parts

| Part | Words | Example |
|---|---|---|
| `{cs}` | airline and three or four digits, or letters. After first contact a registration is cut to its first letter and the last two | `scandinavian four five one`, `oscar hotel charlie tango lima`, then `oscar tango lima` |
| `{rwy}` | two digits, sometimes `left`, `right` or `center` | `three five left`, `zero four` |
| `{wind}` | `wind`, three digits, `degrees`, one or two digits, `knots`; or `wind calm`; or, with gusts, more digits after `gusting` | `wind two four zero degrees one two knots`, `wind two four zero degrees one two gusting two five knots` |
| `{qnh}` | `qnh` and three or four digits | `qnh one zero one three`, `qnh nine nine eight` |
| `{hdg}` | three digits | `zero five zero` |
| `{alt}` | `two thousand five hundred feet`, or `flight level one two zero` | `four thousand feet` |
| `{freq}` | digits with `decimal`; left out altogether where we do not know the real one | `one two zero decimal four five zero` |
| `{letter}` | an ICAO letter | `bravo` |
| `{side}` | `left` or `right` | |

Digits are `zero one two three four five six seven eight nine` (never `niner`), one after the other.

## Ground (`Voice::Ground`)

1. `{cs} good day start up and push back approved facing north|east|south|west {qnh}` (`facing` and its word may be missing)
2. `{cs} good day start up approved {qnh}`
3. `{cs} taxi to holding point runway {rwy} follow the greens` (with `good day` after `{cs}` and `{qnh}` at the end on first contact; `follow the greens` is missing where no taxiway leads there)
4. `{cs} hold short of runway {rwy} contact tower {freq}`
5. `{cs} good day taxi to stand {number} follow the greens`, or `... taxi to parking follow the greens` (`{number}` is one to three digits, `two three`)
   - a second time, without `good day`, if somebody else has taken the stand
   - `{cs} cross runway {rwy}` and `{cs} hold short of runway {rwy}` where the way leads over another runway
6. `{cs} runway {rwy} approved` / `{cs} unable runway {rwy} expect runway {rwy}`
7. `{cs} hold position`
   - Clearances (docs/real-atc.md): `{cs} runway {rwy} climb and maintain {alt}`, small aircraft `{cs} runway {rwy} maintain {alt}`, then `{cs} roger`. Destination, route and squawk are only written, there are no recordings of them.

## Tower (`Voice::Tower`)

8. `{cs} good day continue to holding point runway {rwy}`
9. `{cs} hold short of runway {rwy} traffic on final` / `... traffic on the runway`
10. `{cs} runway {rwy} line up and wait`
    - `{cs} hold position` to somebody already on the runway
11. `{cs} {wind} runway {rwy} cleared for takeoff`, to airliners with `fly runway heading climb and maintain {alt}` (or only `climb and maintain {alt}` between mountains) before `{wind}`
12. `{cs} contact departure goodbye`, after a missed landing `{cs} contact approach`
13. `{cs} good day continue approach runway {rwy} {wind}`
14. `{cs} continue approach traffic on the runway`, `{cs} continue approach traffic on final`
15. `{cs} {wind} runway {rwy} cleared to land`
16. `{cs} go around i say again go around climb straight ahead {alt}` ; and `{cs} roger climb straight ahead {alt}` if the pilot goes around by himself
17. `{cs} welcome vacate {side} when able contact ground {freq}`, without `{side}` where both or none are possible
18. `{cs} you are on the runway without clearance hold position`
19. `{cs} you departed without clearance continue climb`
20. `{cs} you landed without clearance vacate the runway`
21. `{cs} runway {rwy} approved` / `{cs} unable runway {rwy} expect runway {rwy}`
22. `{cs} roger report final runway {rwy}`

## Approach and departure (`Voice::Approach`)

Every pattern may have `good day` after `{cs}` when that station speaks for the first time.

23. `{cs} good day radar contact climb {alt}`; airliners: `radar contact climb and maintain {alt}`, later `climb and maintain {alt}`, `descend and maintain {alt}`, `maintain {alt}`, `turn left|right heading {hdg} climb and maintain {alt}`, `roger`, `unable maintain {alt}`, `contact approach goodbye`, `goodbye`
24. `{cs} frequency change approved goodbye`
25. `{cs} good day radar contact {qnh} expect ils|visual approach runway {rwy}`
26. `{cs} turn left|right heading {hdg}`, `{cs} fly heading {hdg}`, each with or without `descend {alt}`, `climb {alt}` or `maintain {alt}` after it
27. `{cs} turn left|right heading {hdg} cleared ils|visual approach runway {rwy} report final`, also `fly heading`; `descend {alt}` or `climb {alt}` may stand after the heading
    - small aircraft are not led by headings: `{cs} good day {qnh} join left|right downwind runway {rwy} report final`, `... join left|right base runway {rwy} report final`, `... make straight in approach runway {rwy} report final`
28. `{cs} contact tower {freq}`

## All of them

30. `{cs} say again` is only the pilot's. The answer is the last sentence once more, with `i say again` after `{cs}`.
31. `{cs} roger cancelled`

## Weather broadcast (`Voice::Information`)

32. `information {letter} runway in use {rwy} {wind} visibility ... clouds ... temperature ... dew point ... {qnh}` in these pieces, in this order:
    - `information {letter}`
    - `runway in use {rwy}`
    - `{wind}`
    - `visibility one zero kilometers or more` / `visibility five kilometers` / `visibility one thousand two hundred meters` / `visibility three hundred meters`
    - `rain`, `heavy rain`, `snow`, `thunderstorm`, `fog` (none, one or two of them)
    - `sky clear`, or up to three of `few|scattered|broken|overcast three thousand five hundred feet`
    - `temperature one six` / `temperature minus three`, `dew point minus one two`
    - `{qnh}`
    - `end of information {letter}`

## Where nobody controls

Nobody answers there; the pilot's own calls are written lines. Nothing to record.

## Word list

<!-- words -->
zero one two three four five six seven eight nine decimal hundred thousand minus
alfa bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november oscar papa quebec romeo sierra tango uniform victor whiskey xray yankee zulu
scandinavian speedbird swiss austrian american
good day start up and push back approved facing north east south west qnh taxi to holding point runway follow the greens hold short of contact tower
stand parking left right center unable expect position continue traffic on final line wait wind calm degrees knots gusting cleared for takeoff departure goodbye approach
land go around i say again climb straight ahead feet flight level welcome vacate when able ground you are without clearance departed landed
cross join downwind base make straight in
roger report frequency change radar ils visual turn heading fly descend maintain cancelled
information in use visibility kilometers or more meters rain heavy snow thunderstorm fog sky clear few scattered broken overcast clouds temperature dew end
<!-- /words -->
