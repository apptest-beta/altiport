// The aircraft's surfaces: ordinary paint and plastic, plus lamps painted onto the panel, displays, clear glass, and the shade inside the cabin.
import bevy_pbr::render::{forward_io::{VertexOutput, FragmentOutput}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::{globals, view}};
import bevy_pbr::render::mesh_functions;

struct Shine { glow: array<vec4<f32>, 4>, emission: vec4<f32>, by_channel: u32, glass: u32, gloss_map: u32, wet: f32, rush: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> shine: Shine;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var lamps: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var lamps_sampler: sampler;

// How bright white paint gets under the panel lamps turned fully up, in nits.
const LAMPLIGHT: f32 = 1.7;
// How bright a display looks next to white paint in the open, whatever the light: pilots turn them up by day and down at night, but never so far that they do not shine in a dark cabin.
const DISPLAY: f32 = 0.45; const DISPLAY_AT_NIGHT: f32 = 0.75;

// The bits of the flags that say how a surface is blended, and the last of the values that write their own normals.
const SEE_THROUGH: u32 = 7u << 29u; const OPAQUE_OR_CUT: u32 = 1u << 29u;
// How far the eye makes up for the shade: 1 not at all, 0 altogether.
const EYE: f32 = 0.185;
// The blackest plastic still gives back this much light; painters of old textures went darker than any real thing.
const BLACKEST: f32 = 0.042;
// Glass scatters next to nothing and is only faintly tinted: how much is left of the painted colour, and of how solid it was painted.
const GLASS_FILM: f32 = 0.06; const GLASS_TINT: f32 = 0.4;

fn chance(p: vec2<f32>) -> vec3<f32> { var q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973)); q += dot(q, q.yxz + 33.33); return fract((q.xxy + q.yzz) * q.zyx); }
// Drops in a net of cells: how solid (x) and how bright (y) they are here. A drop turns the view upside down, so it is bright below and dark above.
fn drops(at: vec2<f32>, cell: vec2<f32>, seed: f32, share: f32, life: f32) -> vec2<f32> {
    let p = at / cell; let pixel = fwidth(p.x); let id = floor(p); let still = chance(id + seed); let age = globals.time / life + still.z * 7.0; let luck = chance(id + seed + floor(age) * 17.0); if luck.x > share { return vec2(0.0); }
    let size = (0.13 + 0.27 * luck.y * luck.y) * smoothstep(0.0, 0.04, fract(age)) * (1.0 - smoothstep(0.75, 1.0, fract(age))); let middle = 0.5 + (chance(id + seed + 5.0 + floor(age)).xy - 0.5) * 0.45;
    let d = (fract(p) - middle) / max(size, 1e-3); let r = length(d); let soft = clamp(pixel / max(size, 0.02) + 0.12, 0.12, 1.0);
    return vec2(1.0 - smoothstep(1.0 - soft, 1.0 + soft * 0.3, r), clamp(0.42 - 0.55 * d.y + 0.35 * smoothstep(0.75, 0.2, length(d - vec2(-0.25, 0.35))), 0.05, 1.0));
}

@fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    // The normals the engine keeps for each pixel belong to whatever solid thing lies behind: a window would mirror the sun with the slopes of the mountains.
    if (pbr.material.flags & SEE_THROUGH) > OPAQUE_OR_CUT { pbr.N = normalize(pbr.world_normal); }
    // The engine leaves this one empty when it takes the normals from the prepass, and lacquer seen exactly edge-on mirrors everything.
    pbr.clearcoat_N = normalize(pbr.world_normal);
    let colour = pbr.material.base_color;
    let lit = textureSample(lamps, lamps_sampler, in.uv);
    var glow = lit.rgb * shine.glow[0].rgb;
    if shine.by_channel != 0u { glow = lit.r * shine.glow[0].rgb + lit.g * shine.glow[1].rgb + lit.b * shine.glow[2].rgb + lit.a * shine.glow[3].rgb; }
    pbr.material.emissive = vec4(colour.rgb * (glow * LAMPLIGHT * view.exposure + shine.emission.rgb * mix(DISPLAY, DISPLAY_AT_NIGHT, smoothstep(-10.0, -5.0, log2(view.exposure)))), 0.0);
    // The second texture coordinate carries how much of the sky this spot sees (see shade.rs).
    @if(VERTEX_UVS_B) {
        // The eye opens up when it looks into the cabin, a camera set for the snow outside does not: lift the shade, leave the open as it is.
        let open = pow(in.uv_b.x, EYE);
        pbr.diffuse_occlusion *= open; pbr.specular_occlusion *= open;
    }
    if shine.glass != 0u { pbr.material.base_color = vec4(colour.rgb * colour.a * GLASS_FILM, colour.a * GLASS_TINT); }
    else { pbr.material.base_color = vec4(mix(vec3(BLACKEST), vec3(1.0), colour.rgb), colour.a); }

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    if shine.glass == 2u && shine.wet > 0.0 {
        // In the pane's own axes, so that drops stay where they are while the aircraft moves.
        let m = mesh_functions::get_world_from_local(in.instance_index); let turn = transpose(mat3x3(m[0].xyz, m[1].xyz, m[2].xyz)); let q = turn * (in.world_position.xyz - m[3].xyz); let n = abs(turn * pbr.world_normal);
        // Sideways, and along the way the air blows: up a windscreen, backwards on a side window.
        var at = vec2(q.x, q.y); var flow = vec2(0.0, 1.0); if n.x > n.y && n.x > n.z { at = vec2(q.z, q.y); flow = vec2(1.0, 0.0); } else if n.y > n.z * 1.6 { at = vec2(q.x, q.z); }
        let a = drops(at, vec2(0.017), 0.0, shine.wet * mix(0.8, 0.45, shine.rush), 3.6); let b = drops(at + 0.37, vec2(0.0085), 40.0, shine.wet * 0.7, 1.9);
        // Streaks that the air pulls along. Speed changes how many there are and never how fast one runs, or all of them would jump with every change.
        let slow = at + flow * -globals.time * 0.17; let c = drops(slow, mix(vec2(0.012), vec2(0.075), flow), 80.0, shine.wet * 0.35 * shine.rush, 6.0);
        var drop = a; if b.x > drop.x { drop = b; } if c.x * 0.7 > drop.x { drop = vec2(c.x * 0.7, c.y); }
        // As bright as the picture: by day the sky it mirrors, at night next to nothing.
        let day = smoothstep(3.0, 11.0, -log2(view.exposure * 1.2)); let near = 1.0 - smoothstep(4.0, 14.0, distance(view.world_position, in.world_position.xyz)); let solid = drop.x * 0.62 * near;
        out.color = vec4(out.color.rgb * (1.0 - solid) + vec3(0.62, 0.68, 0.74) * drop.y * mix(0.02, 0.75, day) * solid, max(out.color.a, solid));
    }
    return out;
}
