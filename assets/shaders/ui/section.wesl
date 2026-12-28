// The weather as a cut through the mountains, drawn flat like the profile along the edge of a chart.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Cut {
    /// Height of the ground at 128 points from west to east.
    ground: array<vec4<f32>, 32>,
    /// Kind (1 cumulus, 2 stratus, 3 storm, 4 cirrus), base, top, share of the sky.
    layers: array<vec4<f32>, 4>,
    /// Snow line, top of the fog, top of the picture in metres, visibility in kilometres.
    air: vec4<f32>,
    /// Rain, snowfall, lightning.
    falling: vec4<f32>,
}
@group(1) @binding(0) var<uniform> cut: Cut;

fn srgb(r: f32, g: f32, b: f32) -> vec3<f32> { return pow(vec3(r, g, b), vec3(2.2)); }
fn hash(n: f32) -> f32 { return fract(sin(n * 127.1 + 11.7) * 43758.547); }
fn wave(x: f32) -> f32 { let i = floor(x); let f = fract(x); return mix(hash(i), hash(i + 1.0), f * f * (3.0 - 2.0 * f)); }
fn ground(x: f32) -> f32 {
    let at = clamp(x, 0.0, 1.0) * 127.0;
    let i = i32(min(floor(at), 126.0));
    return mix(cut.ground[i / 4][i % 4], cut.ground[(i + 1) / 4][(i + 1) % 4], at - f32(i));
}
/// Distance into a row of round heaps standing on `base`, in metres; negative outside. `wide` is the metres one heap takes.
fn heaps(x: f32, h: f32, base: f32, top: f32, cover: f32, wide: f32, seed: f32) -> f32 {
    var best = -1e5;
    let cell = floor(x / wide);
    for (var i = -1; i <= 1; i++) {
        let c = cell + f32(i);
        if hash(c + seed) > cover * 1.25 { continue; }
        let tall = (top - base) * (0.55 + 0.45 * hash(c * 3.1 + seed));
        // Each heap is four balls, the middle ones highest.
        for (var b = 0; b < 4; b++) {
            let r = tall * (0.30 + 0.24 * hash(c * 7.0 + f32(b) + seed));
            let mid = vec2((c + 0.5 + (hash(c + 5.0 + seed) - 0.5) * 0.4) * wide + (f32(b) - 1.5) * tall * 0.42, base + select(r * 0.7, tall - r, b == 1 || b == 2));
            best = max(best, r - distance(vec2(x, h), mid));
        }
    }
    return min(best, h - base);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let tall = cut.air.z;
    let per_pixel = tall / in.size.y;
    let h = (1.0 - in.uv.y) * tall;
    let x = in.uv.x * in.size.x * per_pixel;
    let g = ground(in.uv.x);

    let haze = clamp(1.0 - cut.air.w / 60.0, 0.0, 1.0);
    var colour = mix(srgb(0.86, 0.91, 0.92), srgb(0.60, 0.75, 0.84), smoothstep(0.0, 1.0, in.uv.y * -1.0 + 1.0));
    colour = mix(colour, srgb(0.83, 0.86, 0.87), haze * 0.8);

    let outline = srgb(0.36, 0.45, 0.51);
    for (var i = 0; i < 4; i++) {
        let l = cut.layers[i];
        if l.x < 0.5 || l.w <= 0.01 { continue; }
        var inside = -1e5;
        if l.x < 1.5 { inside = heaps(x, h, l.y, l.z, l.w, max((l.z - l.y) * 1.7, 1500.0), f32(i) * 17.0); }
        else if l.x < 2.5 {
            let edge = (wave(x / 900.0 + f32(i) * 9.0) - 0.5) * 220.0;
            inside = min(h - l.y - edge * 0.4, l.z + edge - h);
            // A broken layer has gaps.
            inside = min(inside, (l.w * 1.3 - wave(x / 2600.0 + 40.0)) * 2600.0);
        }
        else if l.x < 3.5 {
            inside = heaps(x, h, l.y, l.z * 0.8, max(l.w, 0.45), 9000.0, 3.0);
            // The anvil spreads out under the ceiling of the weather.
            let away = abs(fract(x / 9000.0) - 0.5) * 9000.0;
            if hash(floor(x / 9000.0) + 3.0) <= max(l.w, 0.45) * 1.25 { inside = max(inside, min(l.z - h, (h - l.z * 0.80) * 2.2 - away * 0.35 + 900.0)); }
        }
        else {
            let streak = wave(x / 2600.0 - h / 500.0) * wave(x / 700.0 - h / 170.0 + 7.0);
            inside = (streak - 0.62 + l.w * 0.3) * 260.0 * step(l.y, h) * step(h, l.z) - 1.0;
        }
        let body = clamp(inside / per_pixel + 0.5, 0.0, 1.0);
        let rim = body * (1.0 - clamp((inside / per_pixel - 1.2) + 0.5, 0.0, 1.0));
        let thick = select(1.0, 0.7, l.x > 3.5);
        colour = mix(colour, mix(srgb(0.80, 0.84, 0.87), srgb(0.985, 0.99, 0.99), smoothstep(l.y, l.z, h)), body * thick);
        colour = mix(colour, outline, rim * select(0.75, 0.25, l.x > 3.5));
        // What falls from it, as slanted hatching.
        let fall = max(cut.falling.x, cut.falling.y);
        if fall > 0.01 && l.x < 3.5 && h < l.y + 60.0 && h > g {
            let slant = fract((x + h * 0.35) / (per_pixel * 9.0));
            let dash = step(fract(h / (per_pixel * 13.0) + floor((x + h * 0.35) / (per_pixel * 9.0)) * 0.37), 0.6);
            colour = mix(colour, select(srgb(0.30, 0.48, 0.60), srgb(1.0, 1.0, 1.0), h > cut.air.x), step(slant, 0.14) * dash * clamp(fall * 1.4, 0.25, 0.9));
        }
    }

    // The ground: green below, bare above, white from the snow line up.
    let slope = max(abs(ground(in.uv.x + 1.0 / in.size.x) - ground(in.uv.x - 1.0 / in.size.x)) * 0.5 / per_pixel, 0.0);
    let into = (g - h) / per_pixel / sqrt(1.0 + slope * slope);
    var earth = mix(srgb(0.66, 0.76, 0.60), srgb(0.80, 0.79, 0.76), smoothstep(1700.0, 2300.0, h));
    let snow = cut.air.x + (wave(x / 350.0) - 0.5) * 260.0;
    earth = mix(earth, srgb(0.97, 0.98, 0.99), smoothstep(snow - 40.0, snow + 40.0, h));
    colour = mix(colour, earth, clamp(into + 0.5, 0.0, 1.0));
    colour = mix(colour, srgb(0.45, 0.30, 0.19), clamp(1.1 - abs(into), 0.0, 1.0) * 0.9);

    // Fog fills the valleys up to its top.
    let fog = cut.air.y + (wave(x / 1500.0 + 3.0) - 0.5) * 90.0;
    if cut.air.y > 1.0 { colour = mix(colour, srgb(0.93, 0.95, 0.96), clamp((fog - h) / 60.0, 0.0, 1.0) * 0.9 * clamp((h - g) / per_pixel + 0.5, 0.0, 1.0)); }
    return vec4(colour, 1.0);
}
