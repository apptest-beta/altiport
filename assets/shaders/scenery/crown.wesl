// Trees from afar: one square each, turned to face whoever looks, showing the picture taken from the nearest height. For shadows the sun is
// the one who looks. Closer than `near` the square folds up and a real model stands there instead.
// v.uv: corner (0 to 3) + 4 x kind + half the width factor as a fraction, and height; v.uv_b: colour packed as 5-6-5, and altitude + luck.
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(!PREPASS_PIPELINE) import bevy_pbr::render::{forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing}};

struct Look { near: f32, reach: f32, snow_line: f32, wind: f32, blow: vec2<f32>, spare: vec2<f32> }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Look;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var shape: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var shape_edge: sampler;
const KINDS: f32 = 10.0; const VIEWS: f32 = 5.0; const FRAME: f32 = 1.06;
// How much of its picture each kind fills, across.
fn girth(kind: i32) -> f32 { var share = array<f32, 10>(0.40, 0.50, 0.33, 0.45, 0.54, 0.80, 0.70, 0.94, 0.52, 1.0); return share[kind]; }

struct Stand { at: vec3<f32>, uv: vec2<f32>, toward: vec3<f32> }
fn across(toward: vec3<f32>) -> vec3<f32> { let r = vec3(toward.z, 0.0, -toward.x); let l = length(r); return select(vec3(1.0, 0.0, 0.0), r / max(l, 1e-4), l > 1e-3); }
fn unfold(foot: vec3<f32>, uv: vec2<f32>, luck: f32) -> Stand {
    let code = i32(floor(uv.x)); let corner = code % 4; let kind = code / 4; let wide = fract(uv.x) * 2.0; let tall = uv.y; let mid = foot + vec3(0.0, tall * 0.5, 0.0);
    let far = distance(view.lod_view_world_position, mid); let flat_view = view.clip_from_view[3].w == 1.0;
    var out: Stand; let to = view.world_position - mid; out.toward = select(normalize(to), normalize(view.world_from_view[2].xyz), flat_view);
    let up = degrees(asin(clamp(out.toward.y, 0.0, 1.0))) + (luck - 0.5) * 7.0; let column = f32(i32(up > 10.0) + i32(up > 31.0) + i32(up > 53.5) + i32(up > 77.5));
    let right = across(out.toward); let above = cross(out.toward, right); let c = vec2(select(-1.0, 1.0, corner == 1 || corner == 2), select(-1.0, 1.0, corner >= 2)); let fill = girth(kind);
    // Trees at the rim of the wood grow up one by one as they come nearer.
    let grown = (1.0 - smoothstep(0.86, 1.0, far / (g.reach * (0.72 + 0.28 * luck)))) * step(g.near, far);
    let half = tall * FRAME * 0.5 * grown; let flip = select(-1.0, 1.0, luck > 0.5);
    out.at = mix(foot, mid, grown) + right * c.x * half * fill * wide + above * c.y * half * mix(1.0, wide, max(out.toward.y, 0.0));
    // A little nearer to the eye, at the same place in the picture, so that rising ground does not cut the square.
    if !flat_view { let away = max(length(to), 0.1); out.at = view.world_position + (out.at - view.world_position) * (1.0 - min(tall * 0.22 * wide / away, 0.5)); }
    out.uv = vec2((column + 0.5 + 0.5 * c.x * fill * flip) / VIEWS, (f32(kind) + 0.5 - 0.5 * c.y) / KINDS); return out;
}

@vertex fn vertex(raw: Vertex) -> VertexOutput {
    var out: VertexOutput; let v = decompress_vertex(raw, raw.instance_index); let foot = (mesh_functions::get_world_from_local(raw.instance_index) * vec4(v.position, 1.0)).xyz;
    let s = unfold(foot, v.uv, fract(v.uv_b.y)); out.world_position = vec4(s.at, 1.0); out.position = position_world_to_clip(s.at); out.uv = s.uv; out.uv_b = v.uv_b; @if(VERTEX_OUTPUT_INSTANCE_INDEX) { out.instance_index = raw.instance_index; }
    @if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) { out.world_normal = s.toward; }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) { out.previous_world_position = vec4((mesh_functions::get_previous_world_from_local(raw.instance_index) * vec4(v.position, 1.0)).xyz + s.at - foot, 1.0); }
    @if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) { out.unclipped_depth = out.position.z; out.position.z = min(out.position.z, 1.0); }
    return out;
}

@if(!PREPASS_PIPELINE) fn unpack(c: f32) -> vec3<f32> { let k = i32(round(c)); return vec3(f32(k / 2048) / 31.0, f32((k / 32) % 64) / 63.0, f32(k % 32) / 31.0) * 2.0; }
@if(!PREPASS_PIPELINE) @fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front); let covered = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    let luck = fract(in.uv_b.y); let altitude = floor(in.uv_b.y); let s = textureSample(shape, shape_edge, in.uv); let toward = normalize(in.world_normal); let right = across(toward);
    var n = s.xyz * 2.0 - 1.0; n.x *= select(-1.0, 1.0, luck > 0.5); let normal = normalize(right * n.x + cross(toward, right) * n.y + toward * n.z);
    let snow = smoothstep(-80.0, 80.0, altitude - g.snow_line + (luck - 0.5) * 120.0) * smoothstep(-0.1, 0.65, normal.y) * smoothstep(0.35, 0.8, s.w);
    let color = covered.rgb * unpack(in.uv_b.x) * mix(0.55, 1.0, s.w);
    pbr.N = normal; pbr.world_normal = normal; pbr.material.base_color = vec4(mix(color, vec3(0.80, 0.83, 0.87), snow * 0.85), 1.0); pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(s.w)); pbr.material.perceptual_roughness = 0.85;
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr)); return out;
}
