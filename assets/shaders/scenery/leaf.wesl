// A tree close by. Its own colour, luck and altitude are packed into the instance's tag; in.uv_b holds the shade inside the crown and how far
// a point sways.
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(!PREPASS_PIPELINE) import bevy_pbr::render::{forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::globals};
// The prepass keeps the clock in another place.
@if(PREPASS_PIPELINE) import bevy_render::globals::Globals;
@if(PREPASS_PIPELINE) @group(0) @binding(1) var<uniform> globals: Globals;

struct Look { near: f32, reach: f32, snow_line: f32, wind: f32, blow: vec2<f32>, spare: vec2<f32> }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Look;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var shape: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var shape_edge: sampler;

// The whole crown leans with the gusts and its boughs tremble.
fn sway(v: vec3<f32>, much: f32, tall: f32, luck: f32, time: f32) -> vec3<f32> {
    let gust = 0.55 + 0.45 * sin(time * 0.7 + luck * 6.0) + 0.25 * sin(time * 2.1 + luck * 19.0); let shiver = sin(time * 5.3 + v.x * 31.0 + v.z * 23.0 + luck * 40.0) * 0.012;
    return vec3(g.blow.x, 0.0, g.blow.y) * much * tall * g.wind * 0.035 * gust + vec3(shiver, shiver * 0.6, -shiver) * g.wind * tall * 0.12 * step(0.01, much);
}
@vertex fn vertex(raw: Vertex) -> VertexOutput {
    var out: VertexOutput; let v = decompress_vertex(raw, raw.instance_index); let model = mesh_functions::get_world_from_local(raw.instance_index); let tag = mesh_functions::get_tag(raw.instance_index); let luck = f32((tag >> 16u) & 15u) / 15.0;
    let tall = length(model[1].xyz); let mid = model[3].xyz + model[1].xyz * 0.5; let here = select(0.0, 1.0, distance(view.lod_view_world_position, mid) < g.near); let local = vec4(v.position * here, 1.0);
    let at = (model * local).xyz + sway(v.position, v.uv_b.y, tall, luck, globals.time) * here;
    out.world_position = vec4(at, 1.0); out.position = position_world_to_clip(at); out.uv = v.uv; out.uv_b = v.uv_b; @if(VERTEX_OUTPUT_INSTANCE_INDEX) { out.instance_index = raw.instance_index; }
    @if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) { out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, raw.instance_index); }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) { out.previous_world_position = vec4((mesh_functions::get_previous_world_from_local(raw.instance_index) * local).xyz + sway(v.position, v.uv_b.y, tall, luck, globals.time - globals.delta_time) * here, 1.0); }
    @if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) { out.unclipped_depth = out.position.z; out.position.z = min(out.position.z, 1.0); }
    return out;
}
@if(!PREPASS_PIPELINE) @fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front); let covered = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color); let tag = mesh_functions::get_tag(in.instance_index);
    let tint = vec3(f32((tag >> 11u) & 31u) / 31.0, f32((tag >> 5u) & 63u) / 63.0, f32(tag & 31u) / 31.0) * 2.0; let luck = f32((tag >> 16u) & 15u) / 15.0; let altitude = f32(tag >> 20u);
    let s = textureSample(shape, shape_edge, in.uv); let shade = in.uv_b.x * (0.5 + 0.5 * s.w); let n = normalize(in.world_normal); let lean = s.xyz * 2.0 - 1.0; let side = normalize(cross(n, vec3(0.31, 0.2, 0.93))); let normal = normalize(n + (side * lean.x + cross(n, side) * lean.y) * 0.45);
    let snow = smoothstep(-80.0, 80.0, altitude - g.snow_line + (luck - 0.5) * 120.0) * smoothstep(-0.1, 0.65, normal.y) * smoothstep(0.35, 0.8, shade);
    let color = covered.rgb * tint * mix(0.55, 1.0, shade);
    pbr.N = normal; pbr.world_normal = n; pbr.material.base_color = vec4(mix(color, vec3(0.80, 0.83, 0.87), snow * 0.85), 1.0); pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(shade)); pbr.material.perceptual_roughness = 0.75;
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr)); return out;
}
