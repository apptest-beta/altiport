// The ground: the aerial photo for colour, close-up photographs for grain, snow by height, and water where the map says so.
import bevy_pbr::render::{forward_io::{VertexOutput, FragmentOutput}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::{globals, view}, pbr_bindings};

struct Ground { /* how many of the finest tiles this one is wide */ tiles: f32, snow_line: f32, /* 0 calm to 1 storm */ wind: f32, /* metres across the finest tile */ width: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Ground;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var water: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var water_edge: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var close: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var close_tiled: sampler;
// Measured with the same photographs: slope east and south, roughness, and how much of the sky each spot sees.
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var relief: texture_2d_array<f32>;

const AVERAGE: f32 = 0.4;
struct Grain { color: vec3<f32>, /* slope of its surface, east and south */ slope: vec2<f32>, rough: f32, open: f32, /* how high this spot of it stands, 0 to 1 */ high: f32 }
// The steepest slope a layer of the relief can hold (scripts/make-pbr.mjs prints them).
fn slopes(r: vec4<f32>, layer: i32) -> vec2<f32> { var reach = array<f32, 4>(19.73, 13.76, 18.52, 16.32); return (r.xy * 255.0 - 128.0) / 127.0 * reach[layer]; }

// `turn` holds how far `at` moves from one pixel to the next, across and down.
// A close-up `times` across the finest tile, `rough` metres from its lowest to its highest point.
fn grain(at: vec2<f32>, turn: vec4<f32>, layer: i32, times: f32, rough: f32) -> Grain {
    let uv = at * times; let dx = turn.xy * times; let dy = turn.zw * times;
    let c = textureSampleGrad(close, close_tiled, uv, layer, dx, dy); let r = textureSampleGrad(relief, close_tiled, uv, layer, dx, dy);
    return Grain(c.rgb / AVERAGE, slopes(r, layer) * rough * times / g.width, r.z, r.w, c.a);
}
// Slow noise, 0 to 1, a few close-ups wide.
fn chance(p: vec2<f32>) -> f32 { var q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn slow(p: vec2<f32>) -> f32 { let i = floor(p); let f = smoothstep(vec2(0.0), vec2(1.0), p - i); return mix(mix(chance(i), chance(i + vec2(1.0, 0.0)), f.x), mix(chance(i + vec2(0.0, 1.0)), chance(i + vec2(1.0, 1.0)), f.x), f.y); }
// The same close-up without a repeat that the eye can find: the noise picks which shifted copy each spot sees, and one copy runs into the next.
fn strewn(at: vec2<f32>, turn: vec4<f32>, layer: i32, times: f32, rough: f32) -> Grain {
    let k = slow(at * times * 0.55) * 8.0; let i = floor(k); let shift = 1.0 / times;
    let a = grain(at + sin(vec2(3.0, 7.0) * i) * shift, turn, layer, times, rough); let b = grain(at + sin(vec2(3.0, 7.0) * (i + 1.0)) * shift, turn, layer, times, rough);
    return mixed(a, b, smoothstep(0.2, 0.8, k - i - 0.1 * dot(a.color - b.color, vec3(1.0))));
}
fn mixed(a: Grain, b: Grain, t: f32) -> Grain { return Grain(mix(a.color, b.color, t), mix(a.slope, b.slope, t), mix(a.rough, b.rough, t), mix(a.open, b.open, t), mix(a.high, b.high, t)); }
// Where one surface gives way to another, the higher parts of either show first: stones stand out of the grass, and snow lies between them.
fn sunk(a: Grain, b: Grain, t: f32) -> Grain { let x = a.high + 2.0 * (1.0 - t); let y = b.high + 2.0 * t; let floor_ = max(x, y) - 0.30; let p = max(x - floor_, 0.0); let q = max(y - floor_, 0.0); return mixed(a, b, select(q / (p + q), t, t < 0.01 || t > 0.99)); }
// Ten trains of waves, from 22 metres long to 60 centimetres, each at the speed its length gives it on deep water. All fit a whole number of times on the finest tile,
// so they meet at every edge. Gives the slope, and how steep the waves are that lie closer than the pixels: those only blur the reflection.
fn sea(at: vec2<f32>, turn: vec4<f32>, t: f32, steep: f32) -> vec3<f32> {
    var trains = array<vec3<f32>, 10>(vec3(15.0, 12.0, 0.030), vec3(30.0, 8.0, 0.036), vec3(33.0, 35.0, 0.044), vec3(69.0, -13.0, 0.046), vec3(62.0, 81.0, 0.050), vec3(141.0, 46.0, 0.052), vec3(131.0, -170.0, 0.046), vec3(290.0, 131.0, 0.050), vec3(211.0, 429.0, 0.046), vec3(690.0, -190.0, 0.044));
    let bend = 6.2832 * vec2(dot(at, vec2(5.0, -3.0)), dot(at, vec2(-4.0, 7.0))); var out = vec3(0.0);
    for (var i = 0; i < 10; i++) {
        let k = trains[i].xy; let size = length(k); let s = trains[i].z * steep; let n = f32(i); let pixel = max(abs(dot(turn.xy, k)), abs(dot(turn.zw, k))); let seen = exp(-8.0 * pixel * pixel); out.z += s * s * 0.5 * (1.0 - seen * seen); if seen < 0.01 { continue; }
        // The crests bend, or ten straight trains would weave a pattern.
        let phase = 6.2832 * dot(at, k) - t * sqrt(9.81 * 6.2832 * size / g.width) + 2.1 * sin(bend.x + n * 1.7) + 1.8 * sin(bend.y + n * 2.9);
        out += vec3(k / size * cos(phase) * s * seen, 0.0);
    }
    return out;
}
// Leans a normal by a surface slope (x east, z south).
fn lean(n: vec3<f32>, slope: vec2<f32>) -> vec3<f32> { return normalize(n - vec3(slope.x, 0.0, slope.y) + n * dot(n, vec3(slope.x, 0.0, slope.y))); }

// Rock seen from the side: the close-up lies on the cliff instead of being drawn out down it. `up`: height in finest tiles, and how it moves from pixel to pixel.
struct Crag { tone: f32, lean: vec3<f32>, rough: f32, open: f32 }
fn crag(at: vec2<f32>, turn: vec4<f32>, up: vec3<f32>, n: vec3<f32>, layer: i32, times: f32, rough: f32) -> Crag {
    let scale = rough * times / g.width; var out = Crag(0.0, vec3(0.0), 0.0, 0.0);
    var w = max(abs(n) - vec3(0.12), vec3(0.0)); w /= max(w.x + w.y + w.z, 1e-4);
    // Faces towards east and west, towards north and south, and the tops.
    if w.x > 0.02 { let uv = vec2(at.y, -up.x) * times; let dx = vec2(turn.y, -up.y) * times; let dy = vec2(turn.w, -up.z) * times; let c = textureSampleGrad(close, close_tiled, uv, layer, dx, dy).a; let r = textureSampleGrad(relief, close_tiled, uv, layer, dx, dy); let s = slopes(r, layer); out.tone += w.x * (c - 0.5); out.lean += w.x * vec3(0.0, -s.y, s.x); out.rough += w.x * r.z; out.open += w.x * r.w; }
    if w.z > 0.02 { let uv = vec2(at.x, -up.x) * times; let dx = vec2(turn.x, -up.y) * times; let dy = vec2(turn.z, -up.z) * times; let c = textureSampleGrad(close, close_tiled, uv, layer, dx, dy).a; let r = textureSampleGrad(relief, close_tiled, uv, layer, dx, dy); let s = slopes(r, layer); out.tone += w.z * (c - 0.5); out.lean += w.z * vec3(s.x, -s.y, 0.0); out.rough += w.z * r.z; out.open += w.z * r.w; }
    if w.y > 0.02 { let uv = at * times; let dx = turn.xy * times; let dy = turn.zw * times; let c = textureSampleGrad(close, close_tiled, uv, layer, dx, dy).a; let r = textureSampleGrad(relief, close_tiled, uv, layer, dx, dy); let s = slopes(r, layer); out.tone += w.y * (c - 0.5); out.lean += w.y * vec3(s.x, 0.0, s.y); out.rough += w.y * r.z; out.open += w.y * r.w; }
    out.lean *= scale; return out;
}
// Leans a normal by the steepness of small relief on it.
fn carve(n: vec3<f32>, by: vec3<f32>) -> vec3<f32> { return normalize(n - (by - n * dot(n, by))); }

@fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let photo = pbr.material.base_color.rgb; let at = in.uv * g.tiles; let step_ = vec4(dpdx(at), dpdy(at)); let altitude = in.uv_b.x; let away = distance(view.world_position.xyz, in.world_position.xyz);
    let light = dot(photo, vec3(0.2126, 0.7152, 0.0722)); let flat_ = pbr.world_normal.y;
    var color = photo; var slope = vec2(0.0); var rough = 0.95; var open = 1.0;

    // What the photo shows here: green is grass, bright and colourless is snow or limestone, steep is rock.
    let green = smoothstep(0.02, 0.22, (photo.g - max(photo.r * 0.94, photo.b)) / max(photo.g, 0.01));
    let steep = 1.0 - smoothstep(0.62, 0.80, flat_);
    let white = smoothstep(0.42, 0.62, light) * (1.0 - green) * smoothstep(1700.0, 2300.0, altitude);

    // Flat, low and without colour: roads, yards, aprons and roofs. Low ground that is neither green nor paved is dry grass or soil; only high up is it scree.
    let vivid = (max(photo.r, max(photo.g, photo.b)) - min(photo.r, min(photo.g, photo.b))) / max(max(photo.r, max(photo.g, photo.b)), 0.01);
    let built = (1.0 - smoothstep(0.16, 0.30, vivid)) * smoothstep(0.05, 0.10, light) * smoothstep(0.93, 0.985, flat_) * (1.0 - smoothstep(1500.0, 2000.0, altitude));

    // Relief finer than the survey's: ribs and gullies, ledges, blocks. It is what makes rock look like rock from a kilometre and more away.
    let high = smoothstep(1300.0, 1900.0, altitude) * (1.0 - green); let stony = max(steep, high * 0.55) * (1.0 - built); let rise = vec3(altitude, dpdx(altitude), dpdy(altitude)) / g.width; var carved = pbr.world_normal; var tone = 0.0;
    if stony > 0.02 && away < 16000.0 {
        // Real strata bend and break. Where the close-up is looked up wanders about slowly, so that no row of ledges repeats.
        let w1 = textureSampleLevel(close, close_tiled, at + rise.x, 1, 6.0).a - 0.5; let w2 = textureSampleLevel(close, close_tiled, at.yx - rise.x + 0.37, 2, 6.0).a - 0.5; let w3 = textureSampleLevel(close, close_tiled, at * 2.0 + vec2(rise.x, -rise.x), 0, 6.0).a - 0.5;
        let here = at + vec2(w1, w2) * 0.55; let tall = vec3(rise.x + (w3 + w1) * 0.45, rise.yz);
        // How much each size of relief shows changes from place to place.
        let more = clamp(1.0 + 3.0 * w2, 0.35, 1.7); let k = stony * (1.0 - smoothstep(9000.0, 16000.0, away)); let ribs = crag(here, step_, tall, pbr.world_normal, 1, 3.0, 15.0); let ledges = crag(here.yx + 0.31, step_.yxwz, vec3(-tall.x, -tall.yz), pbr.world_normal.zyx, 1, 7.0, 6.0 * more); let blocks = crag(here, step_, tall, pbr.world_normal, 2, 19.0, 1.4 * (2.0 - more));
        carved = carve(pbr.world_normal, (ribs.lean * 0.65 + ledges.lean.zyx * vec3(1.0, -1.0, 1.0) * 0.7 + blocks.lean * 0.55) * k); tone = (ribs.tone * 0.9 + ledges.tone * 0.9 + blocks.tone * 0.5) * k;
        // Little of the sky reaches the bottom of a gully, and broken rock is duller than a clean face.
        open = mix(1.0, clamp(ribs.open * 1.2, 0.0, 1.0) * clamp(ledges.open * 1.2, 0.0, 1.0), 0.8 * k); rough = mix(rough, 0.5 * (ledges.rough + blocks.rough), k);
    }
    let shelf = mix(flat_, carved.y, 0.8);

    let broad = textureSample(close, close_tiled, at * 3.0, 1).a - 0.5; let patchy = textureSample(close, close_tiled, at * 11.0, 0).a - 0.5;
    let snow = max(white, smoothstep(-70.0, 130.0, altitude - g.snow_line + broad * 260.0 + patchy * 120.0 + (shelf - 0.8) * 500.0) * smoothstep(0.52, 0.68, shelf + patchy * 0.12));
    // Hollows are darker and catch less of the sky.
    color *= clamp(1.0 + tone * 1.5 * (1.0 - snow), 0.45, 1.6);
    if snow > 0.05 && away < 12000.0 { let drift = grain(at, step_, 3, 5.0, 3.0); carved = carve(carved, vec3(drift.slope.x, 0.0, drift.slope.y) * 0.4 * snow * (1.0 - smoothstep(7000.0, 12000.0, away))); }

    // Meadows and woods are never one even green: damp hollows, dry backs, places that were mown. It carries on where the close-ups end.
    color *= mix(vec3(1.0), vec3(1.0 + 0.30 * broad, 1.0 + 0.20 * broad, 1.0 + 0.10 * broad) * (1.0 + 0.16 * patchy), green * (1.0 - snow) * (1.0 - smoothstep(6000.0, 14000.0, away)));
    let near = 1.0 - smoothstep(250.0, 1800.0, away);
    if near > 0.0 {
        let rock = grain(at, step_, 1, 9.0, 3.0); let rock_near = grain(at, step_, 1, 97.0, 0.35);
        let stones = strewn(at, step_, 2, 131.0, 0.12); let grass = strewn(at, step_, 0, 29.0, 0.35); let grass_near = grain(at, step_, 0, 173.0, 0.06); let drift = strewn(at, step_, 3, 61.0, 0.25);
        let hard = Grain(mix(vec3(1.0), rock.color, 0.7) * mix(vec3(1.0), rock_near.color, 0.55), rock.slope * 0.6 + rock_near.slope * 0.6, rock_near.rough, rock.open * rock_near.open, 0.5 * (rock.high + rock_near.high));
        // Of the close-up of a meadow only the light and dark, or its clover turns every field lilac.
        let blades = mix(vec3(dot(grass.color, vec3(0.3, 0.6, 0.1))), grass.color, 0.25); let blades_near = mix(vec3(dot(grass_near.color, vec3(0.3, 0.6, 0.1))), grass_near.color, 0.25);
        let soft = Grain(mix(vec3(1.0), blades, 0.45) * mix(vec3(1.0), blades_near, 0.55), grass.slope * 0.4 + grass_near.slope * 0.5, 0.95, 0.35 + 0.65 * grass_near.open, 0.5 * (grass.high + grass_near.high));
        let alpine = smoothstep(1500.0, 2150.0, altitude + broad * 500.0); let bare = sunk(soft, stones, alpine); let paved = Grain(mix(vec3(1.0), vec3(stones.color.g), 0.16), stones.slope * 0.08, 0.86, 1.0, stones.high);
        var k = mixed(mixed(bare, soft, green), paved, built); k = sunk(k, hard, steep); k = sunk(k, Grain(mix(vec3(1.0), drift.color, 0.5), drift.slope * 0.5, 0.62, 0.5 + 0.5 * drift.open, 0.35 + 0.3 * drift.high), snow);
        color *= mix(vec3(1.0), clamp(k.color, vec3(0.25), vec3(2.2)), near * 0.85); slope = k.slope * near; rough = mix(rough, k.rough, near); open *= mix(1.0, k.open, 0.75 * near);
    }
    // Beyond the last drawn house a town is only its photo, which lacks the shade between the walls.
    color *= 1.0 - mix(0.22, 0.52, smoothstep(4500.0, 7500.0, away)) * built * smoothstep(0.1, 0.4, light);
    color = mix(color, vec3(0.80, 0.83, 0.87) * (0.93 + 0.14 * patchy), snow * (1.0 - white * 0.6)); rough = mix(rough, 0.62, snow);

    let wet = smoothstep(0.35, 0.65, textureSample(water, water_edge, in.uv).r);
    if wet > 0.0 {
        let t = globals.time; let chop = mix(0.3, 1.25, g.wind);
        // Gusts roughen some patches and leave others smooth: the light and dark streaks one sees on every lake.
        let gust = smoothstep(-0.12, 0.12, textureSampleGrad(close, close_tiled, at + t * 0.0006, 1, step_.xy, step_.zw).a - 0.5);
        // The photo keeps its shallows and colour, but a camera looking straight down sees far more of the bed than a pilot does.
        // Taken from a smaller copy of the photo, for the tiny squares of its compression show on even water.
        let bed = textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, in.uv, 5.0).rgb;
        color = mix(color, bed * 0.30 + vec3(0.002, 0.012, 0.016), wet); let run = sea(at, step_, t, chop * mix(0.6, 1.2, gust)); slope = mix(slope, run.xy, wet);
        rough = mix(rough, sqrt(sqrt(0.0016 + 2.0 * run.z)), wet); pbr.material.reflectance = mix(pbr.material.reflectance, vec3(0.35), wet);
        pbr.world_normal = normalize(mix(pbr.world_normal, vec3(0.0, 1.0, 0.0), wet));
    }
    pbr.N = lean(normalize(mix(carved, pbr.world_normal, wet)), slope);
    // A wave that would mirror the ground below the horizon shows the next wave instead, and that one shows the low sky.
    if wet > 0.5 { let r = reflect(-pbr.V, pbr.N); if r.y < 0.06 { pbr.N = normalize(pbr.V + normalize(vec3(r.x, 0.06 + 0.3 * (0.06 - r.y), r.z))); } }
    pbr.material.base_color = vec4(color, 1.0); pbr.material.perceptual_roughness = rough;
    open = mix(open, 1.0, wet); pbr.diffuse_occlusion *= open; pbr.specular_occlusion *= open;
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr)); return out;
}
