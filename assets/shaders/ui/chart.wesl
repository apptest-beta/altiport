// The chart: relief shaded from the north-west with contour lines, in the manner of the Swiss and French national maps.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Chart {
    /// Centre in pixels of the relief picture, its pixels per screen pixel, metres between contour lines.
    place: vec4<f32>,
    /// Metres on the ground per screen pixel, 0 day to 1 night, screen pixels per interface unit, 0 for the overview and 1 for a detailed sheet on top of it.
    look: vec4<f32>,
    /// First grid line in pixels of the relief picture, and the distance between them.
    grid: vec4<f32>,
}
@group(1) @binding(0) var<uniform> chart: Chart;
/// Metres, with coarser copies.
@group(1) @binding(1) var relief: texture_2d<f32>;
/// Woods, houses, ice, water: the share of each pixel.
@group(1) @binding(2) var cover: texture_2d<f32>;
@group(1) @binding(3) var soft: sampler;
/// Distance to the nearest river, main road, other road.
@group(1) @binding(4) var lines: texture_2d<f32>;

/// Height and its slope per relief pixel, from the sixteen points around, so that contour lines are round.
fn height_at(p: vec2<f32>, level: i32) -> vec3<f32> {
    let step = f32(1 << u32(level));
    let q = p / step - 0.5;
    let i = floor(q);
    let f = q - i;
    let g = 1.0 - f;
    var w = array(g * g * g / 6.0, (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0, (4.0 - 6.0 * g * g + 3.0 * g * g * g) / 6.0, f * f * f / 6.0);
    var d = array(-g * g / 2.0, (3.0 * f * f - 4.0 * f) / 2.0, (4.0 * g - 3.0 * g * g) / 2.0, f * f / 2.0);
    let last = vec2<i32>(textureDimensions(relief, level)) - 1;
    var sum = vec3(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let h = textureLoad(relief, clamp(vec2<i32>(i) + vec2(x - 1, y - 1), vec2(0), last), level).r;
            sum += h * vec3(w[x].x * w[y].y, d[x].x * w[y].y / step, w[x].x * d[y].y / step);
        }
    }
    return sum;
}
/// How much of the pixel a line of `width` covers whose middle is `away` pixels off.
fn stroke(away: f32, width: f32) -> f32 { return clamp(width * 0.5 - away + 0.5, 0.0, 1.0) * min(width, 1.0); }
fn srgb(r: f32, g: f32, b: f32) -> vec3<f32> { return pow(vec3(r, g, b), vec3(2.2)); }

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let k = chart.place.z;
    let unit = chart.look.z;
    let at = chart.place.xy + (in.uv - 0.5) * in.size * k;
    let size = vec2<f32>(textureDimensions(relief, 0));
    let edge = min(min(at.x, at.y), min(size.x - at.x, size.y - at.y)) / k;

    let detail = clamp(log2(k), 0.0, 5.0);
    let level = i32(detail);
    let h = mix(height_at(at, level), height_at(at, min(level + 1, 5)), fract(detail));
    // Rise in metres per metre: x east, y south.
    let rise = h.yz * k / chart.look.x;
    let steep = length(rise);
    let uv = at / size;
    let land = textureSampleLevel(cover, soft, uv, detail);
    // Between two pixels the stored distance never quite reaches zero, which would break thin lines into dashes.
    let away = textureSampleLevel(lines, soft, uv, detail).rgb * 255.0 / 40.0;
    // The stored distance ends at 6.4 pixels; from far out all the land would count as near.
    let near = max(away - 0.4, vec3(0.0)) / k / unit + smoothstep(vec3(3.6), vec3(5.4), away) * 9.0;

    let ice = smoothstep(0.44, 0.56, land.b);
    let water = smoothstep(0.5 - 0.06 * min(k, 4.0), 0.5 + 0.06 * min(k, 4.0), land.a);
    let rock = smoothstep(0.62, 0.95, steep) * (1.0 - ice) * (1.0 - land.r);

    // Valley floors are tinted, heights go towards white.
    var colour = mix(srgb(0.86, 0.90, 0.82), srgb(0.96, 0.96, 0.95), smoothstep(400.0, 2300.0, h.x));
    colour = mix(colour, srgb(0.72, 0.81, 0.66), land.r * 0.85);
    colour = mix(colour, srgb(0.80, 0.80, 0.80), rock * 0.6);
    colour = mix(colour, srgb(0.93, 0.97, 0.99), ice);
    colour = mix(colour, srgb(0.77, 0.70, 0.69), clamp(land.g * 1.3, 0.0, 0.85));

    // The light comes from the north-west; slopes away from it turn blue-grey, slopes towards it slightly warm.
    let normal = normalize(vec3(-rise * 1.5, 1.0));
    let light = dot(normal, normalize(vec3(-0.6, -0.6, 0.75)));
    let flat_light = 0.662;
    colour *= mix(vec3(1.0), srgb(0.42, 0.50, 0.60), clamp((flat_light - light) * 1.15, 0.0, 0.92));
    colour = mix(colour, srgb(1.0, 0.985, 0.90), clamp((light - flat_light) * 1.5, 0.0, 0.5));

    // Contour lines thin out where the ground is so steep that they would run together.
    let every = chart.place.w;
    let n = h.x / every;
    let slope = max(length(h.yz) * k / every, 1e-5);
    let line = stroke(abs(fract(n + 0.5) - 0.5) / slope / unit, 0.75);
    let main = stroke(abs(fract(n / 5.0 + 0.5) - 0.5) * 5.0 / slope / unit, 1.35);
    var contour = mix(srgb(0.66, 0.42, 0.24), srgb(0.30, 0.30, 0.32), rock);
    contour = mix(contour, srgb(0.22, 0.50, 0.72), ice);
    let open = 1.0 - clamp(land.g * 2.0, 0.0, 0.7);
    colour = mix(colour, contour, max(line * 0.55 * (1.0 - smoothstep(0.18, 0.34, slope)), main * 0.8 * (1.0 - smoothstep(0.8, 1.6, slope))) * open);

    let zoomed = clamp(2.2 / k, 0.0, 1.0);
    let blue = srgb(0.36, 0.63, 0.80);
    colour = mix(colour, blue, stroke(near.r, 0.9 + zoomed) * 0.9);
    colour = mix(colour, mix(blue, srgb(0.66, 0.84, 0.92), smoothstep(0.55, 0.85, land.a)), water);
    // The overview has borders where the others have small roads.
    if chart.look.w < 0.5 { colour = mix(colour, srgb(0.52, 0.18, 0.40), stroke(near.b, 1.6) * 0.75 * (1.0 - water)); }
    else { colour = mix(colour, srgb(0.42, 0.42, 0.42), stroke(near.b, 0.55 + zoomed) * zoomed * 0.75); }
    colour = mix(colour, srgb(0.40, 0.36, 0.30), stroke(near.g, 1.9 + 1.8 * zoomed));
    colour = mix(colour, srgb(0.98, 0.84, 0.42), stroke(near.g, 0.7 + 1.7 * zoomed));

    // Latitude and longitude.
    let cells = (at - chart.grid.xy) / chart.grid.zw;
    let cross = abs(fract(cells + 0.5) - 0.5) * chart.grid.zw / k / unit;
    colour = mix(colour, srgb(0.10, 0.15, 0.20), stroke(min(cross.x, cross.y), 0.6) * 0.4);

    colour = mix(srgb(0.945, 0.957, 0.957), colour, max(clamp(edge, 0.0, 1.0), chart.look.w));
    colour *= mix(vec3(1.0), srgb(0.34, 0.36, 0.42), chart.look.y);
    // A sheet lies on the overview with soft edges.
    return vec4(colour, mix(1.0, smoothstep(0.0, 24.0, edge), chart.look.w));
}
