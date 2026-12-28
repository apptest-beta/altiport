// Makes crates/world/src/airfields.json: every airfield of the area with its runways, painted lines, pavement and parking.
//   node crates/world/tools/airfields.mjs <folder for downloads> [codes of the only fields to make again; the others stay as they are]
// Figures (length, width, thresholds, lights, radio, which way to land) are from the French aeronautical publication, October and November 2026.
// Radio: Megève from the FFPLUM field guide, Méribel from a 2019 listing; the newer publication could not be read for these two.
// Outlines come from OpenStreetMap and IGN BD TOPO, heights from IGN, and the painted lines were measured on IGN's 20 cm aerial photos.
import fs from 'node:fs'; import path from 'node:path';
const dir = process.argv[2], only = process.argv.slice(3); if (!dir) throw new Error('where should downloads go?'); fs.mkdirSync(dir, { recursive: true });
const here = import.meta.dirname, M = 6378137 * Math.PI / 180, mx = lon => lon * M, my = lat => Math.log(Math.tan(Math.PI / 4 + lat * Math.PI / 360)) * 6378137;
const round = (v, n = 7) => +v.toFixed(n);
async function get(name, url, form) {
  const f = path.join(dir, name); if (fs.existsSync(f)) return fs.readFileSync(f);
  for (let go = 1; ; go++) try {
    const r = await fetch(url, { headers: { 'user-agent': 'flight-sim/0.1' }, signal: AbortSignal.timeout(90e3), ...(form && { method: 'POST', body: new URLSearchParams(form) }) }); if (!r.ok) throw new Error(`${name}: ${r.status}`);
    const b = Buffer.from(await r.arrayBuffer()); fs.writeFileSync(f, b); return b;
  } catch (e) { if (go > 4) throw e; await new Promise(r => setTimeout(r, go * 3e3)) }
}

// `x` is metres from the runway's end, measured in the direction of flight. Marks: bar [x], stripes [x, length, pairs], digits [x, height],
// aim and touch [x, length, middle, width], arrows and chevrons [x of each start], step [x, length, width] at the edges before a break in slope.
// centre: first dash from ends[0], its length, distance from one to the next, last end; edge: distance from the middle, line width, from, to.
// `slide` moves an end sideways (right of the direction of flight from ends[0]) onto the painted centre line, `more` lengthens the runway there.
const wide = (stripes, digits, aim) => ({ stripes, digits, aim });
const FIELDS = [
  { icao: 'LFLJ', name: 'Courchevel', lat: 45.3975, lon: 6.635, ele: 2006.5, freq: 120.08,
    about: 'Land uphill on 22, take off downhill on 04, with no going round once you are on final. The middle of the runway climbs at 18.6 %; keep power on after touchdown to reach the flat top.',
    runways: [{ names: ['04', '22'], a: [45.3959895, 6.6328622], b: [45.3992289, 6.637304], more: [27.2, 9], slide: [0, .7], width: 40, land: 1,
      ends: [{ step: [[121.6, 10, 3.2], [136.2, 5, 2.2], [146.2, 5, 1.3]] }, { line: 9, ...wide([13, 30, 4], [55, 17.6], [81, 30, 8.8, 3]) }], centre: [59.6, 30, 57.7, 440], edge: [19.2, 1, 121.6, 527.8] }],
    stands: [[45.395800, 6.633388, 314], [45.395962, 6.633657, 314], [45.396096, 6.633925, 314], [45.396960, 6.632851, 134], [45.396744, 6.633081, 134]] },
  { icao: 'LFHM', name: 'Megève', lat: 45.8226, lon: 6.6496, ele: 1472.2, freq: 132.055,
    about: 'Land uphill on 15, take off downhill on 33. Cable cars without markings cross near the circuit, and in foehn the last kilometre is rough and sinking.',
    runways: [{ names: ['15', '33'], a: [45.8254078, 6.6477915], b: [45.8201071, 6.6513529], width: 18, land: 0, displaced: [107.4, 0],
      ends: [{ bar: 107.4, stripes: [115, 15.4, 2], digits: [133, 9.4], chevrons: [37.6, 77.6] }, { line: 0 }], centre: [160, 30, 59.4, 607], edge: [8.7, .6, 23, 651.6] }],
    stands: [[45.820163, 6.650617, 65], [45.820009, 6.650793, 65]] },
  { icao: 'LFKX', name: 'Méribel', lat: 45.4075, lon: 6.5776, ele: 1718.8, freq: 118.75,
    about: 'A narrow strip between golf greens. Land uphill on 15, take off downhill on 33. It is not cleared of snow.',
    runways: [{ names: ['15', '33'], a: [45.4091834, 6.5764844], b: [45.4058773, 6.5786942], slide: [-.4, -.4], width: 15, land: 0,
      ends: [{ stripes: [5.4, 15.2, 2] }, {}], centre: [35.4, 15, 30, 380], edge: null }],
    stands: [[45.406308, 6.579423, 235], [45.406173, 6.579615, 235]] },
  { icao: 'LFHU', name: "L'Alpe d'Huez", lat: 45.0878, lon: 6.0838, ele: 1860.2, freq: 120.605,
    about: 'Land uphill on 06, take off downhill on 24 and turn left. The slope reaches 15.5 % just before the platform.',
    runways: [{ names: ['06', '24'], a: [45.0863922, 6.0811468], b: [45.0883967, 6.0860411], slide: [.7, -.2], width: 30, land: 0,
      ends: [wide([4.6, 30, 4], [46, 9], [75, 30, 8.8, 2.8]), { step: [[113, 10, 3], [128, 5, 2.2], [138, 5, .8]] }], centre: [66, 29.6, 58.7, 444], edge: [14.7, .8, 0, 444.7] }],
    stands: [[45.088623, 6.084818, 150], [45.088700, 6.085072, 150], [45.088777, 6.085327, 150]] },
  { icao: 'LFLP', name: 'Annecy Haute-Savoie Mont Blanc', lat: 45.929, lon: 6.0987, ele: 463.6, freq: 118.205, lights: 'Edge',
    about: 'A full-length runway at the north end of the lake. The approach to 22 is steep, 5.3 degrees, to clear the hills.',
    runways: [{ names: ['04', '22'], a: [45.9234158, 6.0922119], b: [45.9348849, 6.1053258], slide: [-.4, 0], width: 30, displaced: [268.2, 230], papi: [[3.5], [5.3]],
      ends: [{ bar: 268.2, ...wide([273.2, 30, 4], [315, 18.2], [518, 45, 11.9, 5.8]), arrows: [32.6, 93, 153, 213] }, { bar: 230, ...wide([235, 30, 4], [277, 18.2], [489.8, 45, 11.9, 5.8]), arrows: [-5, 55, 115, 175] }],
      centre: [334.6, 30, 60, 1326], edge: [14.4, .9, 268.2, 1401] },
      { names: ['04R', '22L'], a: [45.9255302, 6.0969775], b: [45.9314925, 6.1037608], width: 60, surface: 'Grass' }],
    stands: ['9', '10', '11'].map(ref => ({ ref })) },
  { icao: 'LFLB', name: 'Chambéry Savoie', lat: 45.638, lon: 5.8802, ele: 237.4, freq: 118.305, lights: 'Full',
    about: 'The valley airport at the south end of the Lac du Bourget, 2,020 m long. Expect a north or south wind along the lake.',
    runways: [{ names: ['18', '36'], a: [45.6471192, 5.8794825], b: [45.6289667, 5.8809644], width: 45, displaced: [232.6, 138], papi: [[4.5], [4]],
      ends: [{ bar: 232.6, ...wide([238.6, 30, 6], [280.6, 18.4], [432.4, 45, 13.5, 9.2]), touch: [382.8, 533, 683], arrows: [37, 87, 137, 187] }, { bar: 138, ...wide([144, 30, 6], [186, 18.6], [392.8, 45, 13.5, 9.2]), arrows: [43, 91] }],
      centre: [311, 30.6, 50.6, 1810], edge: [22, .8, 145, 2024] },
      { names: ['18L', '36R'], a: [45.6380425, 5.8811524], b: [45.6317803, 5.881658], width: 60, surface: 'Grass' }],
    stands: ['2', '4', '6', '8', '41', '42', '43'].map(ref => ({ ref })) },
  { icao: 'LFKA', name: 'Albertville', lat: 45.626, lon: 6.3281, ele: 315.5, freq: 123.5,
    about: 'A quiet field beside the Isère. Runway 23 is preferred, into the valley breeze.',
    runways: [{ names: ['05', '23'], a: [45.624162, 6.3246428], b: [45.628618, 6.3326962], width: 21, displaced: [0, 121],
      ends: [{ stripes: [5.6, 30, 3], digits: [47.4, 9.2] }, { bar: 121, stripes: [127, 30, 3], digits: [169, 9], arrows: [27, 77] }], centre: [68, 30, 51.2, 620], edge: null }],
    stands: [[45.626347, 6.326228, 141], [45.626578, 6.326669, 141], [45.627388, 6.328100, 141]] },
  { icao: 'LFLE', name: 'Chambéry Challes-les-Eaux', lat: 45.5611, lon: 5.9757, ele: 296.6, freq: 118.405,
    about: 'Home of a big gliding school. Gliders use the grass beside the runway and are winched from it.',
    runways: [{ names: ['14', '32'], a: [45.56434, 5.9719105], b: [45.5571483, 5.9793261], slide: [-.5, -1], width: 20,
      ends: [{ stripes: [5.4, 30, 2], digits: [47, 18.6] }, { stripes: [3.4, 30, 2], digits: [45.4, 18.4] }], centre: [65, 30, 60, 912], edge: null },
      { names: ['14L', '32R'], a: [45.5639432, 5.9731284], b: [45.5574671, 5.979817], width: 80, surface: 'Grass' }],
    stands: [[45.559839, 5.973973, 55], [45.559630, 5.974211, 55]] },
  { icao: 'LFKR', name: 'Saint-Rémy-de-Maurienne', lat: 45.3767, lon: 6.2769, ele: 426.4, freq: 123.5,
    about: 'Grass in the floor of the Maurienne, with a power line running beside it. Descend no lower than 1,800 ft before final.',
    runways: [{ names: ['16', '34'], a: [45.3799517, 6.2750322], b: [45.3736545, 6.2786433], more: [0, 90], width: 45, surface: 'Grass', displaced: [215, 90] }],
    stands: [[45.375039, 6.276297, 70], [45.374862, 6.276398, 70]] },
  // Letters [x, height] stand before the figures; zones are touchdown blocks [x, how many bars on each side].
  { icao: 'LFLL', name: 'Lyon Saint-Exupéry', lat: 45.7256, lon: 5.0811, ele: 250.5, freq: 120.45, lights: 'Full', wide: [.0235, .022], back: 13.2,
    about: 'The big airport of the region, on the plain west of the Alps. Two parallel runways, 4,000 and 2,670 m long, and room for any airliner.',
    runways: [{ names: ['17R', '35L'], a: [45.7466038, 5.0859091], b: [45.7107482, 5.0903235], slide: [-1.7, 1.6], width: 45, papi: [[3], [3]],
      ends: [{ stripes: [6.5, 30, 6], letter: [49, 18], digits: [79, 18], aim: [426, 45, 13.4, 9], zones: [[151, 3], [301, 3], [601, 2], [751, 1], [901, 1]] },
        { stripes: [5.5, 30, 6], letter: [47, 18], digits: [77.5, 18], aim: [400, 45, 13.4, 9], zones: [[150, 3], [300, 3], [601, 2], [751, 1], [901, 1]] }], centre: [109, 30.3, 60.5, 3892], edge: [21.3, 1, 75, 3925] },
      { names: ['17L', '35R'], a: [45.7349463, 5.0918914], b: [45.7108573, 5.0948076], slide: [1.7, .9], more: [0, -20], width: 45, papi: [[3], [3]],
      ends: [{ stripes: [6, 30, 6], letter: [48, 18], digits: [79, 18], aim: [326, 45, 13.4, 9], zones: [[150.5, 3], [451, 2], [601, 2], [751, 1], [901, 1]] },
        { stripes: [3, 30, 6], letter: [44, 18], digits: [75, 18], aim: [398, 45, 13.4, 9], zones: [[147.5, 3], [297.5, 3], [598, 2], [748, 1], [898, 1]] }], centre: [126, 30.3, 60.3, 2543], edge: [21.3, 1, 70, 2600] }],
    stands: ['B73', 'B83', 'B63', 'D23', 'E13', 'K52', 'C41', 'M22', 'J35', 'L15'].map(ref => ({ ref, drawnBackwards: ['K52', 'J35', 'L15'].includes(ref) })),
    // Modelled for FlightGear's scenery; its files give the headings the other way round.
    models: [['LFLL-BAT-TECH01', 45.7262214, 5.0782528, 285.2], ['LFLL-BAT-TECH02', 45.7261983, 5.07867638, 285.2], ['LFLL-BAT-TECH03', 45.7260482, 5.07861336, 285.2], ['LFLL-BAT-TECH04', 45.7260021, 5.08155836, 195.5], ['LFLL-BAT-TECH-FD', 45.7263456, 5.08162185, 195.5], ['LFLL-BAT-TECH-PD', 45.7265793, 5.0806313, 284.9], ['LFLL-BAT-TECH-TOWER', 45.7257708, 5.08122325, 285], ['LFLL-BAT-AF-TERM', 45.7234794, 5.08095576, 282.8], ['LFLL-BAT-AF-TERM-ARM', 45.7242123, 5.0798274, 289.9], ['LFLL-BAT-AF-TERM-ARM', 45.723921, 5.08231828, 76], ['LFLL-TERM-CENTER', 45.720271, 5.079503, 232], ['LFLL-TERM-01', 45.718728, 5.079857, 232], ['LFLL-TERM-02', 45.721596, 5.080608, 232]] },
];

const box = '45.05,5.00,46.05,7.05';
const osm = JSON.parse(await get('osm-aeroway.json', 'https://overpass-api.de/api/interpreter', { data: `[out:json][timeout:60];nwr["aeroway"~"^(windsock|parking_position|hangar)$"](${box});out geom;` })).elements;
const topo = async type => JSON.parse(await get(`${type}.json`, `https://data.geopf.fr/wfs/ows?SERVICE=WFS&VERSION=2.0.0&REQUEST=GetFeature&TYPENAMES=BDTOPO_V3:${type}&OUTPUTFORMAT=application/json&COUNT=5000&SRSNAME=EPSG:4326&BBOX=${box},urn:ogc:def:crs:EPSG::4326`)).features;
const [paved, bounds] = [await topo('piste_d_aerodrome'), await topo('aerodrome')];

/** Metres east and north of a place, good over a few kilometres. */
const plane = (lat, lon) => { const s = Math.sin(lat * Math.PI / 180), w = 1 - .00669437999014 * s * s, n = 6378137 * (1 - .00669437999014) / w ** 1.5 * Math.PI / 180, e = 6378137 / Math.sqrt(w) * Math.cos(lat * Math.PI / 180) * Math.PI / 180; return { to: (a, o) => [(o - lon) * e, (a - lat) * n], from: (x, y) => [lat + y / n, lon + x / e] } };
const near = (f, p) => Math.abs(p[0] - f.lat) < (f.wide?.[0] ?? .013) && Math.abs(p[1] - f.lon) < (f.wide?.[1] ?? .013);
const inside = (ring, [a, o]) => { let c = false; for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) if (ring[i][0] > a !== ring[j][0] > a && o < (ring[j][1] - ring[i][1]) * (a - ring[i][0]) / (ring[j][0] - ring[i][0]) + ring[i][1]) c = !c; return c };
const mid = g => [g.reduce((s, p) => s + p.lat, 0) / g.length, g.reduce((s, p) => s + p.lon, 0) / g.length];

/** Heights every 5 m along a runway: the middle value across its width, then smoothed, so that wheels roll without steps. */
async function profile(name, a, b, width) {
  const s = 1 / Math.cos(a[0] * Math.PI / 180), P = [a, b].map(p => [mx(p[1]), my(p[0])]), pad = 60, x0 = Math.min(P[0][0], P[1][0]) - pad, x1 = Math.max(P[0][0], P[1][0]) + pad, y0 = Math.min(P[0][1], P[1][1]) - pad, y1 = Math.max(P[0][1], P[1][1]) + pad;
  const k = Math.max((x1 - x0) / 1990, (y1 - y0) / 1990, 1), W = Math.ceil((x1 - x0) / k), H = Math.ceil((y1 - y0) / k);
  // Fetched in bands from the top down, a few at once: the service is slow with large pictures.
  const g = new Float32Array(W * H), bands = []; for (let j = 0; j < H; j += 400) bands.push(j);
  const band = async j => { const n = Math.min(400, H - j), top = y0 + (H - j) * k, b = await get(`profile-${name.replace('/', '-')}-${W}x${H}-${j}.bil`, `https://data.geopf.fr/wms-r/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&STYLES=&CRS=EPSG:3857&LAYERS=ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES&FORMAT=image/x-bil;bits=32&WIDTH=${W}&HEIGHT=${n}&BBOX=${x0},${top - n * k},${x0 + W * k},${top}`); g.set(new Float32Array(b.buffer.slice(b.byteOffset, b.byteOffset + W * n * 4)), j * W) };
  await Promise.all([0, 1, 2].map(async lane => { for (let i = lane; i < bands.length; i += 3) await band(bands[i]) }));
  const at = (x, y) => { const u = (x - x0) / k - .5, v = (y0 + H * k - y) / k - .5, i = Math.floor(u), j = Math.floor(v), f = u - i, h = v - j, q = (i, j) => g[j * W + i]; return (q(i, j) * (1 - f) + q(i + 1, j) * f) * (1 - h) + (q(i, j + 1) * (1 - f) + q(i + 1, j + 1) * f) * h };
  const L = Math.hypot(P[1][0] - P[0][0], P[1][1] - P[0][1]), u = [(P[1][0] - P[0][0]) / L, (P[1][1] - P[0][1]) / L], metres = L / s, n = Math.round(metres / 5);
  const raw = Array.from({ length: n + 1 }, (_, i) => { const d = L * i / n, v = []; for (let c = -.4; c <= .41; c += .1) v.push(at(P[0][0] + u[0] * d + u[1] * c * width * s, P[0][1] + u[1] * d - u[0] * c * width * s)); return v.sort((a, b) => a - b)[4] });
  // Beyond each end the runway is taken to go on straight, or smoothing would level its ends.
  const ext = i => i < 0 ? 2 * raw[0] - raw[Math.min(-i, n)] : i > n ? 2 * raw[n] - raw[Math.max(2 * n - i, 0)] : raw[i];
  const soft = raw.map((_, i) => { let t = 0, w = 0; for (let d = -6; d <= 6; d++) { const e = Math.exp(-d * d / 8); t += e * ext(i + d); w += e } return t / w });
  const rough = Math.max(...raw.map((v, i) => Math.abs(v - soft[i]))), steep = Math.max(...soft.slice(1).map((v, i) => Math.abs(v - soft[i]) / metres * n));
  console.log(`${name}: ${metres.toFixed(1)} m, ${raw[0].toFixed(1)} to ${raw[n].toFixed(1)} m, steepest ${(steep * 100).toFixed(1)} %, moved by at most ${rough.toFixed(2)} m`);
  return soft.map(v => round(v, 2));
}

const out = [], target = path.join(here, '../src/airfields.json'), before = only.length ? JSON.parse(fs.readFileSync(target)) : [];
for (const f of FIELDS) {
  if (only.length && !only.includes(f.icao)) { out.push(before.find(a => a.icao === f.icao)); continue }
  const bound = bounds.filter(b => b.properties.code_icao === f.icao)[0]?.geometry.coordinates[0][0].slice(0, -1).map(p => [round(p[1]), round(p[0])]) ?? [];
  const runways = [];
  for (const r of f.runways) {
    const q = plane(...r.a), [x, y] = q.to(...r.b), L = Math.hypot(x, y), u = [x / L, y / L], [m0, m1] = r.more ?? [0, 0], [s0, s1] = r.slide ?? [0, 0];
    const a = q.from(-u[0] * m0 + u[1] * s0, -u[1] * m0 - u[0] * s0).map(v => round(v)), b = q.from(x + u[0] * m1 + u[1] * s1, y + u[1] * m1 - u[0] * s1).map(v => round(v));
    runways.push({ names: r.names, ends: [a, b], width: r.width, surface: r.surface ?? 'Asphalt', lights: r.surface ? 'None' : f.lights ?? 'None', land_only: r.land ?? null, displaced: r.displaced ?? [0, 0], papi: r.papi?.map(p => p[0]) ?? [0, 0],
      paint: { ends: r.ends ?? [{}, {}], centre: r.centre ?? null, edge: r.edge ?? null }, profile: await profile(`${f.icao}-${r.names[0]}`, a, b, r.width) });
  }
  const pave = paved.flatMap(p => p.geometry.coordinates.map(c => ({ kind: p.properties.nature, rings: c.map(r => r.slice(0, -1).map(q => [round(q[1]), round(q[0])])) }))).filter(p => p.kind === 'Piste en dur' && near(f, p.rings[0][0]) && p.rings[0].length);
  const mine = osm.filter(e => near(f, mid(e.geometry ?? [e])));
  const stands = f.stands.map(s => { if (Array.isArray(s)) return s; const g = mine.find(e => e.tags.aeroway === 'parking_position' && e.tags.ref === s.ref && e.geometry?.length > 1)?.geometry; if (!g) throw new Error(`${f.icao} has no stand ${s.ref}`);
    // The line leads from the taxiway onto the stand, though some are drawn the other way; the aircraft stops with its nose near the far end.
    const [p, e] = s.drawnBackwards ? [g[1], g[0]] : [g.at(-2), g.at(-1)], q = plane(p.lat, p.lon), [x, y] = q.to(e.lat, e.lon), L = Math.hypot(x, y); const k = 1 - (f.back ?? 8) / L; return [...q.from(x * k, y * k).map(v => round(v)), round((Math.atan2(x, y) * 180 / Math.PI + 360) % 360, 1)] });
  for (const s of stands) if (!pave.some(p => inside(p.rings[0], s))) console.log(`  ${f.icao}: the stand at ${s} is not on pavement`);
  out.push({ icao: f.icao, name: f.name, lat: f.lat, lon: f.lon, elevation: f.ele, frequency: f.freq, about: f.about, runways, stands, windsocks: mine.filter(e => e.tags.aeroway === 'windsock' && near(f, [e.lat, e.lon])).map(e => [e.lat, e.lon]),
    hangars: mine.filter(e => e.tags.aeroway === 'hangar').map(e => mid(e.geometry ?? [e]).map(v => round(v, 6))), pavement: pave.map(p => p.rings), boundary: bound, ...(f.models && { models: f.models }) });
  const o = out.at(-1); console.log(`  ${o.windsocks.length} windsocks, ${o.hangars.length} hangars, ${o.pavement.length} paved areas, boundary of ${o.boundary.length} points`);
}
fs.writeFileSync(target, '[\n' + out.map(a => JSON.stringify(a)).join(',\n') + '\n]\n');
