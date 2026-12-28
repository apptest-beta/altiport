// Blades of grass round the camera. The colour of the ground they grow on is packed into the instance's tag; in.color holds their tone, how dry they are and how high up a point lies.
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::{forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::{globals, view}};
struct Lawn { blow: vec2<f32>, wind: f32, reach: f32, wet: f32, snow_line: f32, spare: vec2<f32> }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Lawn;

@vertex fn vertex(raw: Vertex) -> VertexOutput {
    var out: VertexOutput; let v = decompress_vertex(raw, raw.instance_index); let model = mesh_functions::get_world_from_local(raw.instance_index); let up = v.color.z; let foot = (model * vec4(v.position.x, 0.0, v.position.z, 1.0)).xyz; let away = distance(view.world_position, foot);
    // They sink into the ground towards the edge instead of ending there, and grow wider with the distance, so that none is thinner than a pixel.
    let grown = 1.0 - smoothstep(0.55, 1.0, away / max(g.reach, 1.0)); let gust = 0.5 + 0.5 * sin(globals.time * 1.9 - dot(foot.xz, g.blow) * 0.35 + sin(foot.x * 0.21 + foot.z * 0.17) * 2.0); let shiver = sin(globals.time * 7.0 + foot.x * 9.0 + foot.z * 7.0) * 0.12;
    let bend = vec3(g.blow.x, 0.0, g.blow.y) * up * up * g.wind * (0.35 + 0.8 * gust + shiver) * v.uv.y * 0.8;
    let at = (model * vec4(v.position * vec3(1.0, grown, 1.0), 1.0)).xyz + bend * grown - vec3(0.0, (1.0 - grown) * 0.03, 0.0);
    out.world_position = vec4(at, 1.0); out.position = position_world_to_clip(at); out.uv = v.uv; out.color = v.color; out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, raw.instance_index);
    @if(VERTEX_OUTPUT_INSTANCE_INDEX) { out.instance_index = raw.instance_index; }
    return out;
}
@fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front); let tag = mesh_functions::get_tag(in.instance_index); let c = vec3(f32(tag & 255u), f32((tag >> 8u) & 255u), f32((tag >> 16u) & 255u)) / 255.0; let ground = c * c;
    let up = in.color.z; let grey = dot(ground, vec3(0.3, 0.6, 0.1)); let straw = vec3(1.25, 1.02, 0.62) * grey * 1.25; let fresh = vec3(0.86, 1.04, 0.50) * grey;
    var color = mix(mix(ground, fresh, 0.30), straw, smoothstep(0.62, 0.95, in.color.y) * 0.8) * in.color.x * mix(0.85, 1.7, up); color *= 1.0 - 0.3 * g.wet;
    pbr.N = normalize(in.world_normal); pbr.world_normal = pbr.N; pbr.material.base_color = vec4(color, 1.0); pbr.material.perceptual_roughness = mix(0.85, 0.5, g.wet); pbr.diffuse_occlusion = vec3(mix(0.75, 1.0, up));
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr)); return out;
}
