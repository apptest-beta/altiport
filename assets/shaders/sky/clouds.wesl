// Volumetric clouds in three passes: `march` through the layers at half resolution, `resolve` against the last frames, `blend` into the picture.
// Positions are map metres (x east, y up, z south); the Earth curves away below them.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Layer { base: f32, top: f32, /* weather value above which there is cloud */ from_value: f32, /* light lost per metre in the densest part */ density: f32, /* 0 cumulus, 1 stratus, 2 storm, 3 cirrus */ kind: f32, a: f32, b: f32, c: f32 }
struct Clouds {
    // xyz unit axes of the camera; w is half the picture's width and height at distance 1.
    right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, eye: vec4<f32>,
    old_right: vec4<f32>, old_up: vec4<f32>, old_forward: vec4<f32>, old_eye: vec4<f32>,
    // Light outside the cloud: sun in lux, as it is at the height in `sun.w`, sky and ground in nits. `sun_dir.w` is how much longer the sun's way through the air is than straight down.
    sun_dir: vec4<f32>, sun: vec4<f32>, sky: vec4<f32>, ground: vec4<f32>,
    layers: array<Layer, 4>,
    drift: vec2<f32>, size: vec2<f32>,
    count: u32, frame: u32, steps: u32, fresh: u32,
    exposure: f32, near: f32, haze_far: f32, haze: f32,
}
@group(0) @binding(0) var<uniform> c: Clouds;
@group(0) @binding(1) var weather: texture_2d<f32>;
@group(0) @binding(2) var shape: texture_3d<f32>;
@group(0) @binding(3) var detail: texture_3d<f32>;
@group(0) @binding(4) var dither: texture_3d<f32>;
@group(0) @binding(5) var tiled: sampler;
@group(0) @binding(6) var depth: texture_depth_2d;
@group(0) @binding(7) var haze_lut: texture_3d<f32>;
@group(0) @binding(8) var clamped: sampler;
@group(1) @binding(0) var now_light: texture_2d<f32>;
@group(1) @binding(1) var now_far: texture_2d<f32>;
@group(1) @binding(2) var before: texture_2d<f32>;

const EARTH: f32 = 6371000.0;
const FAR: f32 = 110000.0;
const PI: f32 = 3.14159265;

fn ray(uv: vec2<f32>) -> vec3<f32> { let p = uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0); return c.forward.xyz + c.right.xyz * (c.right.w * p.x) + c.up.xyz * (c.up.w * p.y); }
fn altitude(p: vec3<f32>) -> f32 { return p.y + dot(p.xz, p.xz) / (2.0 * EARTH); }
fn remap(v: f32, a: f32, b: f32) -> f32 { return saturate((v - a) / (b - a)); }

// Where a ray is at a given height: both distances, or none (-1).
fn at_height(h: f32, d: vec3<f32>) -> vec2<f32> {
    let a = max(dot(d.xz, d.xz) / (2.0 * EARTH), 1e-11); let b = d.y + dot(c.eye.xz, d.xz) / EARTH; let k = altitude(c.eye.xyz) - h;
    let s = b * b - 4.0 * a * k; if s < 0.0 { return vec2(-1.0); }
    let q = -0.5 * (b + select(-1.0, 1.0, b >= 0.0) * sqrt(s)); let r = vec2(q / a, k / q); return vec2(min(r.x, r.y), max(r.x, r.y));
}
fn first(r: vec2<f32>) -> f32 { return select(select(1e9, r.y, r.y > 0.0), r.x, r.x > 0.0); }
// The stretch of the ray inside a layer; start beyond end if it never enters.
fn span(l: Layer, d: vec3<f32>) -> vec2<f32> {
    let h = altitude(c.eye.xyz); let low = at_height(l.base, d); let high = at_height(l.top, d);
    if h < l.base { return vec2(first(low), first(high)); }
    if h > l.top { let t = first(high); let b = first(low); return vec2(t, select(b, high.y, b > 1e8)); }
    return vec2(0.0, min(first(low), first(high)));
}

fn cover(l: Layer, p: vec2<f32>) -> f32 {
    if l.kind == 1.0 { return remap(textureSampleLevel(weather, tiled, p / 71000.0, 0.0).b, l.from_value, l.from_value + 0.22); }
    if l.kind == 2.0 { return remap(textureSampleLevel(weather, tiled, p / 96000.0, 0.0).a, l.from_value, l.from_value + 0.3); }
    return remap(textureSampleLevel(weather, tiled, p / 52000.0, 0.0).a, l.from_value, l.from_value + 0.35);
}
fn thickness(l: Layer, p: vec3<f32>, alt: f32, fine: bool) -> f32 {
    let q = p + vec3(c.drift.x, 0.0, c.drift.y); let w = cover(l, q.xz); if w <= 0.0 { return 0.0; }
    let h = (alt - l.base) / (l.top - l.base); var body: f32;
    if l.kind == 1.0 { body = smoothstep(0.0, 0.2, h) * (1.0 - smoothstep(0.55, 1.0, h)) * w; }
    // Small clouds stay flat, big ones tower; the foot of a cumulus is level.
    else { let own = h / mix(0.3, 1.0, w); let foot = smoothstep(0.0, select(0.10, 0.04, l.kind == 2.0), h); body = foot * (1.0 - smoothstep(0.35, 1.0, own)) * sqrt(w); }
    if body <= 0.01 { return 0.0; }
    let size = select(4600.0, 9000.0, l.kind == 1.0);
    // The stored shapes are coarse. Close by their straight edges would show, so there every place is pushed aside a little.
    let close = select(0.0, 1.0 - smoothstep(800.0, 4000.0, distance(p, c.eye.xyz)), fine); var bent = q;
    if close > 0.0 { bent += (vec3(textureSampleLevel(detail, tiled, q / 390.0, 0.0).r, textureSampleLevel(detail, tiled, q.yzx / 330.0 + 0.37, 0.0).r, textureSampleLevel(detail, tiled, q.zxy / 360.0 + 0.71, 0.0).r) - 0.6) * 55.0 * close; }
    let n = saturate((textureSampleLevel(shape, tiled, bent / size + vec3(0.0, c.drift.x / 90000.0, 0.0), 0.0).r - 0.55) / 0.40);
    var d = saturate((n - (1.0 - body)) / max(body, 0.02)) * mix(0.55, 1.0, body);
    if fine && d > 0.0 {
        // Wispy below, cauliflower above.
        let e = saturate((textureSampleLevel(detail, tiled, q / 640.0, 0.0).r - 0.38) / 0.5); let e2 = saturate((textureSampleLevel(detail, tiled, q / 170.0, 0.0).r - 0.38) / 0.5);
        // Close by one sees the small billows too, and firmer edges.
        var eat = mix(e, 1.0 - e, saturate(h * 5.0)) * 0.34 + mix(e2, 1.0 - e2, saturate(h * 5.0)) * (0.14 + 0.10 * close);
        if close > 0.0 { let e3 = saturate((textureSampleLevel(detail, tiled, q.zxy / 61.0, 0.0).r - 0.38) / 0.5); eat += mix(e3, 1.0 - e3, saturate(h * 5.0)) * 0.17 * close; }
        d = saturate((d - eat * (1.0 - d)) / (1.0 - eat * (1.0 - d))); d = saturate(d * (1.0 + 0.2 * close));
    }
    return d * l.density;
}
fn all(p: vec3<f32>, fine: bool) -> f32 {
    let alt = altitude(p); var d = 0.0;
    for (var i = 0u; i < c.count; i++) { let l = c.layers[i]; if l.kind < 2.5 && alt > l.base && alt < l.top { d = max(d, thickness(l, p, alt, fine)); } }
    return d;
}
fn height_in(p: vec3<f32>) -> f32 {
    let alt = altitude(p); for (var i = 0u; i < c.count; i++) { let l = c.layers[i]; if l.kind < 2.5 && alt > l.base && alt < l.top { return (alt - l.base) / (l.top - l.base); } } return 0.5;
}
fn hg(mu: f32, g: f32) -> f32 { let k = 1.0 + g * g - 2.0 * g * mu; return (1.0 - g * g) / (4.0 * PI * k * sqrt(k)); }

// Sunlight reaching a point and leaving it towards the eye. Each octave stands for light that bounced more often: weaker, less directed, less blocked.
fn sunlight(p: vec3<f32>, mu: f32, detailed: bool) -> f32 {
    const AT = array<f32, 6>(30.0, 90.0, 210.0, 450.0, 930.0, 1900.0); const LONG = array<f32, 6>(60.0, 60.0, 180.0, 300.0, 660.0, 1300.0);
    var depth_ = 0.0; for (var i = 0; i < 6; i++) { depth_ += all(p + c.sun_dir.xyz * AT[i], detailed && i < 2) * LONG[i]; }
    var sum = 0.0; var weight = 1.0; var block = 1.0; var g = 1.0;
    for (var i = 0; i < 4; i++) { sum += weight * (0.72 * hg(mu, 0.82 * g) + 0.28 * hg(mu, -0.25 * g)) * exp(-depth_ * block); weight *= 0.62; block *= 0.32; g *= 0.55; }
    return sum;
}

// How much sun gets past the clouds to a point below them; the same measure as the shadows on the ground (shade.rs).
fn past(p: vec3<f32>) -> f32 {
    var lit = 1.0; let alt = altitude(p); let up = max(c.sun_dir.y, 0.06);
    for (var i = 0u; i < c.count; i++) { let l = c.layers[i]; let mid = l.base + (l.top - l.base) * 0.35; if l.kind > 2.5 || alt > mid { continue; } let q = p + c.sun_dir.xyz * ((mid - alt) / up); lit *= 0.10 + 0.90 * exp(-7.0 * cover(l, q.xz + c.drift)); }
    return lit;
}
// The air above a point, for each colour: how much light is lost on the way straight down to it.
fn column(alt: f32) -> vec3<f32> { return vec3(5.8e-6, 13.5e-6, 33.1e-6) * 8000.0 * exp(-alt / 8000.0) + c.haze * 1200.0 * exp(-alt / 1200.0); }
// What the engine has added for the haze as far as this.
fn hazy(uv: vec2<f32>, far: f32) -> vec3<f32> { let slices = f32(textureDimensions(haze_lut).z); let w = far / c.haze_far; return exp(textureSampleLevel(haze_lut, clamped, vec3(uv, saturate(w - 0.5 / slices)), 0.0).rgb) * saturate(w * slices); }
struct Marched { @location(0) light: vec4<f32>, /* distance of the cloud, distance of what is behind it */ @location(1) far: vec2<f32> }
@fragment fn march(in: FullscreenVertexOutput) -> Marched {
    let px = vec2<i32>(in.position.xy) * 2; let full = vec2<i32>(textureDimensions(depth)) - 1; var nearest = 1.0;
    for (var i = 0; i < 4; i++) { nearest = min(nearest, textureLoad(depth, min(px + vec2(i & 1, i >> 1u), full), 0)); }
    let long = ray(in.uv); let stretch = length(long); let d = long / stretch;
    let wall = select(FAR * 4.0, c.near / max(nearest, 1e-12) * stretch, nearest > 0.0);
    var light = vec3(0.0); var through = 1.0; var far_sum = 0.0; var far_weight = 0.0;
    let mu = dot(d, c.sun_dir.xyz); let noise = textureLoad(dither, vec3<i32>(vec2<i32>(in.position.xy) & vec2(127), i32(c.frame & 63u)), 0).r;

    var spans: array<vec2<f32>, 4>; var t = 1e9; var end = 0.0;
    for (var i = 0u; i < c.count; i++) {
        spans[i] = vec2(2e9, 0.0); if c.layers[i].kind > 2.5 { continue; }
        let s = span(c.layers[i], d); if s.x < s.y && s.x < min(wall, FAR) { spans[i] = vec2(s.x, min(s.y, min(wall, FAR))); t = min(t, s.x); end = max(end, spans[i].y); }
    }
    var inside = 0; var first_step = true;
    for (var i = 0u; i < c.steps && t < end; i++) {
        var here = false; var next = 1e9;
        for (var k = 0u; k < c.count; k++) { if t >= spans[k].x && t < spans[k].y { here = true; } else if spans[k].x > t { next = min(next, spans[k].x); } }
        if !here { if next > 1e8 { break; } t = next + 0.1; continue; }
        let pace = max(mix(26.0, 55.0, smoothstep(800.0, 3400.0, t)), t * 0.016); let stride = max(110.0, pace * 2.0);
        if first_step { t += pace * noise; first_step = false; }
        let p = c.eye.xyz + d * t;
        // Long steps through clear air; on touching a cloud, one step back and carefully in.
        if inside <= 0 { if all(p, false) > 0.0 { inside = 5; t = max(t - stride * 0.45, 0.0); } else { t += stride; } continue; }
        let k = all(p, t < 30000.0) * (1.0 - smoothstep(FAR * 0.65, FAR, t));
        if k > 1e-6 {
            inside = 5; let h = height_in(p);
            let ambient = c.sky.rgb * (0.35 + 0.65 * h) + c.ground.rgb * (1.0 - h) * 0.6;
            let glow = c.sun.rgb * sunlight(p, mu, t < 12000.0) + ambient * 0.32;
            // The last step ends at what stands there: the panel, half a metre away, has no fifty metres of cloud before it.
            let pass_ = exp(-k * min(pace, max(end - t, 0.0))); let gain = through * (1.0 - pass_);
            light += glow * gain; far_sum += t * gain; far_weight += gain; through *= pass_;
            if through < 0.012 { through = 0.0; break; }
        } else { inside -= 1; }
        t += pace;
    }
    // Ice clouds are a thin veil: one look is enough.
    for (var i = 0u; i < c.count; i++) {
        let l = c.layers[i]; if l.kind < 2.5 { continue; }
        let s = first(at_height((l.base + l.top) * 0.5, d)); if s > min(wall, FAR * 2.0) { continue; }
        let q = c.eye.xz + d.xz * s + c.drift * 2.2; let streak = vec2(q.x * 0.35 + q.y * 0.12, q.y * 1.15 - q.x * 0.2);
        let field = textureSampleLevel(weather, tiled, q / 118000.0, 0.0).r; let fibre = textureSampleLevel(weather, tiled, streak / 21000.0, 0.0).b * 0.65 + textureSampleLevel(weather, tiled, streak / 6100.0, 0.0).a * 0.35;
        let k = remap(field, l.from_value, l.from_value + 0.5) * smoothstep(0.25, 0.85, fibre) * l.density * (1.0 - smoothstep(FAR, FAR * 2.0, s));
        let a = 1.0 - exp(-k / max(abs(d.y), 0.12)); let glow = c.sun.rgb * (0.6 * hg(mu, 0.7) + 0.4 * hg(mu, 0.0)) * 1.5 + c.sky.rgb * 0.3;
        let gain = select(a * through, a, s < far_sum / max(far_weight, 1e-5) && far_weight > 0.0); light += glow * gain; far_sum += s * gain; far_weight += gain; through *= 1.0 - a;
    }
    let dist = select(min(wall, FAR), far_sum / max(far_weight, 1e-5), far_weight > 1e-4);
    // The air between the eye and the cloud, as for the mountains.
    let covered = 1.0 - through;
    if covered > 0.0 {
        let alt = max(0.5 * (altitude(c.eye.xyz) + altitude(c.eye.xyz + d * dist)), 0.0);
        let clear = exp(-(vec3(5.8e-6, 13.5e-6, 33.1e-6) * exp(-alt / 8000.0) + c.haze * exp(-alt / 1200.0)) * dist);
        let slices = f32(textureDimensions(haze_lut).z); let w = dist / c.haze_far;
        light = light * clear + exp(textureSampleLevel(haze_lut, clamped, vec3(in.uv, saturate(w - 0.5 / slices)), 0.0).rgb) * saturate(w * slices) * covered;
    }
    // The haze over the land and before the clouds counts every bit of air as sunlit. What lies in the shade of a cloud takes its share back, and light falls in beams through the gaps.
    if c.sun_dir.y > 0.06 && c.count > 0u {
        let far = min(mix(min(wall, 60000.0), dist, covered), 60000.0); var dark = vec3(0.0); let ways = 0.75 * (1.0 + mu * mu) / (4.0 * PI); let fore = hg(mu, 0.76); const STEPS: i32 = 14;
        let over = column(c.sun.w);
        if far > 150.0 { var from_ = 0.0; for (var i = 0; i < STEPS; i++) {
            // Short steps near the eye, long ones far off.
            let share = (f32(i) + 1.0) / f32(STEPS); let to = far * share * share; let s = mix(from_, to, noise); let p = c.eye.xyz + d * s; let alt = max(altitude(p), 0.0); let thin = vec3(5.8e-6, 13.5e-6, 33.1e-6) * exp(-alt / 8000.0); let dust = c.haze * exp(-alt / 1200.0);
            dark += (1.0 - past(p)) * (thin * ways + dust * 0.9 * fore) * exp(-(thin + dust) * s - max(column(alt) - over, vec3(0.0)) * c.sun_dir.w) * (to - from_); from_ = to;
        } }
        // What was scattered more than once gets into the shade from the side.
        // Never more than the haze that is really there, or the land would turn black.
        let there = mix(hazy(in.uv, min(wall, 60000.0)), hazy(in.uv, min(dist, 60000.0)), covered);
        light -= min(c.sun.rgb * dark * 0.72, there * 0.80) * smoothstep(0.06, 0.12, c.sun_dir.y) * smoothstep(150.0, 900.0, far);
    }
    return Marched(vec4(clamp(light * c.exposure, vec3(-4.0), vec3(200.0)), through), vec2(dist, wall));
}

@fragment fn resolve(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.position.xy); let edge = vec2<i32>(c.size) - 1; let now = textureLoad(now_light, px, 0);
    // What is this near goes along with the aircraft, and was somewhere else over the ground a moment ago.
    if c.fresh == 1u || textureLoad(now_far, px, 0).g < 25.0 { return now; }
    let place = c.eye.xyz + normalize(ray(in.uv)) * textureLoad(now_far, px, 0).r - c.old_eye.xyz;
    let z = dot(place, c.old_forward.xyz); if z <= 0.0 { return now; }
    let was = vec2(dot(place, c.old_right.xyz) / c.old_right.w, -dot(place, c.old_up.xyz) / c.old_up.w) / z * 0.5 + 0.5;
    if any(was < vec2(0.0)) || any(was > vec2(1.0)) { return now; }
    var mean = vec4(0.0); var square = vec4(0.0);
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { let s = textureLoad(now_light, clamp(px + vec2(x, y), vec2(0), edge), 0); mean += s; square += s * s; } }
    mean /= 9.0; let spread = sqrt(max(square / 9.0 - mean * mean, vec4(0.0))) * 1.6 + 0.004;
    let old = clamp(textureSampleLevel(before, clamped, was, 0.0), mean - spread, mean + spread);
    return mix(old, now, 0.09);
}

@fragment fn blend(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let raw = textureLoad(depth, vec2<i32>(in.position.xy), 0);
    let away = select(FAR * 4.0, c.near / max(raw, 1e-12) * length(ray(in.uv)), raw > 0.0); let own = log2(away);
    // The air in the cabin is clear.
    let outside = smoothstep(2.5, 5.0, away); if outside <= 0.0 { return vec4(0.0, 0.0, 0.0, 1.0); }
    let at = in.uv * c.size - 0.5; let corner = floor(at); let f = at - corner; let edge = vec2<i32>(c.size) - 1;
    var sum = vec4(0.0); var total = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2(i & 1, i >> 1u); let q = clamp(vec2<i32>(corner) + o, vec2(0), edge); let b = mix(1.0 - f, f, vec2<f32>(o));
        // Only samples that stopped at the same thing as this pixel.
        let w = (b.x * b.y + 0.002) / (0.02 + abs(log2(max(textureLoad(now_far, q, 0).g, 0.01)) - own)); sum += textureLoad(now_light, q, 0) * w; total += w;
    }
    return mix(vec4(0.0, 0.0, 0.0, 1.0), sum / total, outside);
}
