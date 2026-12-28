// The room at the top of a tower. The mesh carries colours; how opaque a corner is says what it is made of: sprayed panels, laminate, metal, rubber, paper, carpet, lamps.
import bevy_pbr::render::{forward_io::{VertexOutput, FragmentOutput}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_functions, mesh_view_bindings::view};

struct Room { /* 0 the furniture, 1 the windows */ kind: f32, night: f32, low: f32, spare: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Room;
fn dice(p: vec2<f32>) -> f32 { let q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973)); let r = q + dot(q, q.yzx + 33.33); return fract((r.x + r.y) * r.z); }
fn soft(p: vec2<f32>) -> f32 { let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f); return mix(mix(dice(i), dice(i + vec2(1.0, 0.0)), u.x), mix(dice(i + vec2(0.0, 1.0)), dice(i + vec2(1.0, 1.0)), u.x), u.y); }
fn cloudy(p: vec2<f32>) -> f32 { return soft(p) * 0.55 + soft(p * 2.3 + 7.1) * 0.30 + soft(p * 5.1 + 3.3) * 0.15; }

@fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front); let what = in.color.a; let uv = in.uv; let wide = max(length(fwidth(uv)), 1e-6);
    let m = mesh_functions::get_world_from_local(in.instance_index); let turn = transpose(mat3x3(normalize(m[0].xyz), normalize(m[1].xyz), normalize(m[2].xyz))); let p = turn * (in.world_position.xyz - m[3].xyz);
    var color = in.color.rgb; var rough = 0.55; var shine = 0.5; var metal = 0.0; var slope = vec2(0.0); var glow = vec3(0.0); var alpha = 1.0;
    // How much of a pattern with grains of this size the pixels can still show.
    let fine = 1.0 - smoothstep(0.0006, 0.0022, wide); let small = 1.0 - smoothstep(0.002, 0.008, wide);
    if g.kind > 0.5 {
        // Glass that is washed twice a year: a breath of green, dried drops, and runs below the frame. In low sun one sees every one of them.
        let run = soft(vec2(uv.x * 34.0, uv.y * 1.6)) * soft(vec2(uv.x * 9.0 + 5.0, uv.y * 0.7)); let film = cloudy(uv * 3.1); let edge = 1.0 - smoothstep(0.0, 0.16, uv.y);
        color = vec3(0.56, 0.60, 0.58); rough = 1.0; shine = 0.0; alpha = 0.010 + 0.030 * smoothstep(0.30, 0.62, run) + 0.022 * smoothstep(0.45, 0.8, film) + 0.05 * edge * film;
    } else if what > 0.9 {
        // Sprayed sheet metal and moulded plastic: the skin of an orange, wiped shiny where hands go.
        let q = uv * 620.0; slope = (vec2(soft(q + vec2(0.6, 0.0)) - soft(q - vec2(0.6, 0.0)), soft(q + vec2(0.0, 0.6)) - soft(q - vec2(0.0, 0.6)))) * 0.16 * fine; let worn = cloudy(p.xz * 7.0 + p.y * 3.0); rough = 0.44 + 0.22 * worn; color *= 0.92 + 0.22 * worn; color += vec3(0.010) * smoothstep(0.62, 0.8, worn);
    } else if what > 0.7 {
        // Laminate: pale, with a fine dark and light fleck, and the film that sleeves and coffee leave.
        let f = dice(floor(uv * 900.0)); let f2 = dice(floor(uv * 410.0) + 17.0); color *= 1.0 + (0.30 * step(0.93, f) - 0.34 * step(f, 0.09) - 0.24 * step(f2, 0.05)) * small; let film = cloudy(p.xz * 9.0); rough = 0.33 + 0.30 * film; color *= 0.94 + 0.10 * film;
        let ring = abs(length(fract(p.xz * 1.35) - vec2(0.46, 0.57)) - 0.052); let some = step(0.80, dice(floor(p.xz * 1.35) + 3.0)); color *= 1.0 - 0.10 * some * (1.0 - smoothstep(0.001, 0.004, ring)) * soft(p.xz * 40.0); shine = 0.45;
    } else if what > 0.5 { metal = 0.95; rough = 0.30; color = vec3(0.50, 0.51, 0.52);
    } else if what > 0.3 { rough = 0.82; shine = 0.35; color *= 0.9 + 0.3 * cloudy(p.xz * 30.0 + p.y * 40.0);
    } else if what > 0.2 {
        // Printed lists: lines of type.
        let line = fract(uv.y * 170.0); let word = step(0.34, soft(vec2(uv.x * 260.0, floor(uv.y * 170.0) * 7.0))); let inside = step(0.02, uv.x) * step(uv.x, 0.25) * step(0.012, uv.y) * step(uv.y, 0.138); color *= 1.0 - 0.72 * inside * word * step(0.35, line) * step(line, 0.8) * mix(0.35, 1.0, small); rough = 0.9; shine = 0.3;
    } else if what > 0.05 {
        // Carpet tiles half a metre wide, laid with the pile one way and then the other.
        let tile = floor(p.xz / 0.5); let way = fract((tile.x + tile.y) * 0.5) * 2.0; let q = select(p.xz, p.zx, way > 0.5); let loops = soft(q * vec2(420.0, 160.0)); let tuft = soft(p.xz * 210.0); let walked = cloudy(p.xz * 1.7);
        let edge = min(min(fract(p.x / 0.5), 1.0 - fract(p.x / 0.5)), min(fract(p.z / 0.5), 1.0 - fract(p.z / 0.5))) * 0.5; color *= (0.80 + 0.22 * way) * (0.75 + 0.50 * walked); color *= mix(1.0, 0.45 + 1.1 * loops * tuft * 1.6, small); color += vec3(0.05, 0.055, 0.07) * step(0.965, dice(floor(p.xz * 330.0))) * fine; color *= 1.0 - 0.35 * (1.0 - smoothstep(0.0, 0.003 + wide, edge)); rough = 1.0; shine = 0.12;
        // The desk stands over it.
        let out = length(p.xz); let ahead = smoothstep(-0.5, 0.2, -p.z / max(out, 0.01)); pbr.diffuse_occlusion *= 1.0 - 0.75 * ahead * smoothstep(2.15, 2.75, out); pbr.specular_occlusion *= 0.2;
    } else { glow = color * mix(1.0, 0.55, g.night); rough = 0.3; color *= 0.4; }
    // The ceiling keeps half of the sky away.
    if g.kind < 0.5 { pbr.diffuse_occlusion *= 0.62; pbr.specular_occlusion *= 0.55; }
    if what < 0.95 || g.kind > 0.5 { slope = vec2(0.0); }
    let s = normalize(cross(pbr.world_normal, vec3(0.31, 0.89, 0.33))); let t = cross(pbr.world_normal, s);
    pbr.N = normalize(pbr.N - s * slope.x - t * slope.y);
    pbr.material.base_color = vec4(color, alpha); pbr.material.perceptual_roughness = clamp(rough, 0.08, 1.0); pbr.material.metallic = metal; pbr.material.reflectance = vec3(shine); pbr.material.emissive = vec4(glow, 0.0);
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr)); return out;
}
