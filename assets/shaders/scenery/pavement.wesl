// Runways, aprons and the lines on them. The colour comes from the aerial photo, the grain from photographs of asphalt.
import bevy_pbr::render::{forward_io::{VertexOutput, FragmentOutput}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::{globals, view}};

struct Look { /* metres above the sea where snow begins */ snow_line: f32, night: f32, wet: f32, /* of the airfield */ altitude: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Look;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var stuff: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var tiled: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var relief: texture_2d_array<f32>;
const AVERAGE: f32 = 0.4;
struct Pool { /* times (x, y, z, 1): height above the level that is mirrored in */ plane: vec4<f32>, on: f32, rain: f32, wet: f32, spare: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> pool: Pool;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var mirror: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var smooth_: sampler;
struct Floods { frame: vec4<f32>, near: f32, on: f32, spare: vec2<f32> }
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var<uniform> floods: Floods;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var lit: texture_2d<f32>;
// What stands above the water, seen in it. Rough ground draws every light out into a streak towards the eye.
fn mirrored(at: vec3<f32>, lean: vec2<f32>, blur: f32, pixel: vec2<f32>) -> vec4<f32> {
    // The mirror is level and the airfield is not quite: a foot of a mast must meet its own reflection, so look where this very point would be mirrored.
    let q = at - 2.0 * (dot(pool.plane.xyz, at) + pool.plane.w) * pool.plane.xyz; let c = view.unjittered_clip_from_world * vec4(q, 1.0); let uv = c.xy / c.w * vec2(0.5, -0.5) + 0.5 + lean;
    let shift = fract(52.9829189 * fract(dot(pixel + f32(globals.frame_count % 64u) * 5.588238, vec2(0.06711056, 0.00583715)))) - 0.5; var sum = vec4(0.0); var all = 0.0;
    for (var i = -4; i <= 4; i++) { let k = (f32(i) + shift) / 4.0; let w = exp(-2.2 * k * k); let s = textureSampleLevel(mirror, smooth_, clamp(uv + vec2(k * 0.10 * fract(f32(i) * 0.618), k) * blur, vec2(0.002), vec2(0.998)), 0.0); sum += vec4(min(s.rgb, vec3(12.0)), s.a) * w; all += w; }
    return sum / all;
}
// Rings that drops make: how much the water leans there.
fn rings(p: vec2<f32>, seed: f32) -> vec2<f32> {
    let cell = floor(p); let luck = fract(sin(dot(cell + seed, vec2(41.3, 289.1))) * 45758.5453); let age = fract(globals.time * 1.3 + luck); let middle = 0.5 + 0.28 * vec2(sin(luck * 61.0), cos(luck * 87.0)); let d = fract(p) - middle; let r = length(d);
    return d / max(r, 1e-3) * sin((r - age * 0.45) * 60.0) * exp(-pow((r - age * 0.45) * 16.0, 2.0)) * (1.0 - age);
}

@fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let away = distance(view.world_position.xyz, in.world_position.xyz); let near = 1.0 - smoothstep(60.0, 500.0, away);
    let coat = i32(floor(in.color.a)); let worn = fract(in.color.a); let across = in.uv_b.y;
    let fine = textureSample(stuff, tiled, in.uv / 2.3, 0); let broad = textureSample(stuff, tiled, in.uv.yx / 27.0, 1); let cloudy = textureSample(stuff, tiled, in.uv / 143.0, 1).a - 0.5;
    // Concrete with the grooves of the broom in it, and what was measured with both: slope, roughness, open sky.
    let brushed = textureSample(stuff, tiled, in.uv / 2.0, 8); let felt = textureSample(relief, tiled, in.uv / 2.3, 0); let felt_pale = textureSample(relief, tiled, in.uv / 2.0, 8);
    // Aprons for heavy aircraft are pale concrete: smooth, cast in slabs, stained where engines and wheels stand.
    let pale = smoothstep(0.16, 0.25, dot(in.color.rgb, vec3(0.333))) * select(1.0, 0.0, coat >= 1 && coat <= 5 && abs(across) < 500.0);
    let grain = mix(vec3(1.0), mix(fine.rgb, vec3(brushed.g), pale) / AVERAGE, mix(0.75, 0.65, pale) * near); let patchy = mix(vec3(1.0), mix(broad.rgb, vec3(broad.g), pale) / AVERAGE, mix(0.55, 0.10, pale));
    var color = in.color.rgb * grain * patchy * (1.0 + 0.25 * cloudy); var rough = mix(0.88, mix(felt.z * 1.12, felt_pale.z, pale), near); let open = mix(1.0, mix(felt.w, felt_pale.w, pale), 0.8 * near);
    let slab = in.uv / 7.5; let joint = abs(fract(slab + 0.5) - 0.5) * 7.5; let soft = max(fwidth(in.uv), vec2(0.02)); let lines = 1.0 - smoothstep(vec2(0.012), vec2(0.012) + soft, joint);
    let each = fract(sin(dot(floor(slab), vec2(12.9898, 78.233))) * 43758.5453) - 0.5; let stain = smoothstep(0.55, 0.9, textureSample(stuff, tiled, in.uv / 61.0, 1).a + 0.35 * cloudy);
    color = mix(color, vec3(dot(color, vec3(0.3, 0.55, 0.15))) * vec3(1.02, 1.0, 0.96), 0.6 * pale) * mix(1.0, 0.80 * (1.0 + 0.09 * each + 0.05 * step(0.43, each) - 0.06 * step(each, -0.44)) * (1.0 - 0.30 * stain) * (1.0 - 0.20 * max(lines.x, lines.y) * (1.0 - smoothstep(25.0, 160.0, away))), pale);

    // The paver leaves a seam every five metres, and tyres leave rubber on both sides of the middle.
    // Pictures are read outside of any condition, because their sharpness depends on the neighbouring pixels.
    let streaks = textureSample(stuff, tiled, vec2(across / 7.0, in.uv_b.x / 190.0), 1).a; let blur = max(fwidth(across), 0.015);
    let on_runway = coat >= 1 && coat <= 5 && abs(across) < 500.0;
    if on_runway {
        let seam = abs(fract(across / 5.0 + 0.5) - 0.5) * 5.0; color *= 1.0 - 0.35 * near * (1.0 - smoothstep(0.02, 0.02 + blur, seam)) * smoothstep(0.35, 0.6, broad.a + 0.3);
        let track = exp(-pow((abs(across) - 2.6) / 2.4, 2.0)); color *= 1.0 - 0.62 * worn * track * smoothstep(0.15, 0.75, streaks + 0.15);
    }
    if coat >= 2 && coat <= 5 {
        var paint = select(vec3(0.74, 0.74, 0.71), vec3(0.72, 0.46, 0.04), coat == 4); if coat == 5 { paint = vec3(0.50, 0.035, 0.022); } if coat == 2 { paint = vec3(0.022, 0.022, 0.024); }
        // Paint wears off the tops of the stones first, more where wheels run.
        let kept = smoothstep(0.02, 0.32, 1.12 - fine.a * mix(0.5, 0.75, near) - 0.45 * broad.a - 0.35 * worn); color = mix(color, paint * mix(vec3(1.0), grain, 0.3), 0.92 * kept); rough = mix(rough, 0.6, kept);
    }
    let slope = mix((felt.xy * 255.0 - 128.0) / 127.0 * 58.75 * 0.010 / 2.3, (felt_pale.xy * 255.0 - 128.0) / 127.0 * 73.34 * 0.006 / 2.0, pale) * near;
    let n = pbr.world_normal; pbr.N = normalize(n - vec3(slope.x, 0.0, slope.y));
    // Ploughed, but never quite clean.
    let dust = smoothstep(-60.0, 60.0, g.altitude - g.snow_line) * smoothstep(0.50, 0.85, broad.a * 0.6 + fine.a * 0.3 + cloudy * 0.7 + select(0.0, 0.25, abs(across) > 14.0 && on_runway)); color = mix(color, vec3(0.80, 0.83, 0.87), dust * 0.8);
    // Wet ground is darker, and glossy where the water closes over the stones. It stands in hollows, in the joints of the slabs and where wheels have worn the runway down.
    let low = 0.62 * cloudy + 0.45 * (broad.a - 0.5) + 0.16 * (fine.a - 0.5) * near + 0.10 * max(lines.x, lines.y) * pale * near + select(0.0, 0.10 * exp(-pow((abs(across) - 2.6) / 1.2, 2.0)), on_runway); let deep = smoothstep(0.05, 0.15, low + 0.18 * (pool.wet - 0.72) - 0.035);
    let puddle = deep * smoothstep(0.1, 0.4, pool.wet) * (1.0 - dust); let damp = g.wet * (1.0 - dust) * (1.0 - 0.25 * smoothstep(0.0, 0.25, -low)); color *= mix(1.0, 0.56, damp) * mix(1.0, 0.80, puddle); rough = mix(mix(rough, 0.36, damp), 0.035, puddle);
    let flat = 1.0 - 0.55 * damp; var tilt = slope * mix(flat, 0.0, puddle); let drops = 1.0 - smoothstep(8.0, 45.0, away); if pool.rain > 0.02 && drops > 0.0 { tilt += (rings(in.uv * 3.1, 1.0) + rings(in.uv * 4.7 + 0.4, 9.0) + rings(in.uv * 7.3, 23.0)) * 0.05 * pool.rain * drops * (0.35 + 0.65 * puddle); }
    pbr.N = normalize(n - vec3(tilt.x, 0.0, tilt.y));
    pbr.material.base_color = vec4(color, 1.0); pbr.material.perceptual_roughness = rough; pbr.material.reflectance = vec3(mix(0.4, 0.5, damp)); pbr.diffuse_occlusion *= open; pbr.specular_occlusion *= open;
    var seen = vec4(0.0); var give = 0.0;
    if pool.on > 0.5 {
        let glance = pow(1.0 - clamp(dot(pbr.world_normal, pbr.V), 0.0, 1.0), 5.0); // Dry ground gleams too when one looks along it: what wheels and brooms have polished more than the rest.
        let polished = (0.03 + 0.09 * smoothstep(0.45, 0.80, broad.a) + 0.07 * pale) * (1.0 - dust); give = (0.02 + 0.98 * glance) * mix(max(0.42 * damp, polished), 1.0, puddle); let small = 1.0 / (1.0 + 0.02 * away);
        seen = mirrored(in.world_position.xyz, tilt * vec2(0.10, 0.22) * small, mix(mix(0.085, 0.050, smoothstep(0.0, 0.3, damp)), 0.0035, puddle) * mix(0.5, 1.0, small) + 0.006 * pool.rain * puddle, in.position.xy); pbr.specular_occlusion *= 1.0 - 0.92 * seen.a * smoothstep(0.0, 0.3, max(damp, polished));
    }
    var light = apply_pbr_lighting(pbr); light = vec4(light.rgb + seen.rgb * give, light.a);
    // The nearest masts of the apron burn; what the others give lies in a picture. A thousand candela at the brightness of the night are 0.833 before the lens.
    if floods.on > 0.5 && g.night > 0.0 { let lux = textureSampleLevel(lit, smooth_, (in.uv - floods.frame.xy) * floods.frame.zw, 0.0).rg; light += vec4(color / 3.14159 * vec3(1.0, 0.87, 0.70) * (lux.x * smoothstep(floods.near * 0.80, floods.near, away) + lux.y) * 3.17 * g.night, 0.0); }
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, light); return out;
}
