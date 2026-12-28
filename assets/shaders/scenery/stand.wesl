// What stands on an airfield: aircraft, vehicles, bridges, buildings. The pavement below them comes towards the camera with the distance (lift.wesl),
// 27 m of it two kilometres away, and used to swallow wings first and then whole aircraft. They come along by as much and a little more.
// Only the depth changes: the place in the picture stays the same, and light and shadow are worked out where the thing really is.
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(!PREPASS_PIPELINE) import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};

fn forward(at: vec3<f32>) -> vec3<f32> {
    // The sun looks at the world without perspective; its shadows stay where they are.
    if view.clip_from_view[3][3] > 0.5 { return at; }
    let to = view.world_position - at; let far = length(to); let closer = min(far * 0.0057 + max(far - 500.0, 0.0) * 0.012, 80.0);
    return at + to / max(far, 0.01) * min(closer, far * 0.5);
}
@vertex fn vertex(raw: Vertex) -> VertexOutput {
    var out: VertexOutput; let v = decompress_vertex(raw, raw.instance_index); let model = mesh_functions::get_world_from_local(raw.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(model, vec4<f32>(v.position, 1.0)); out.position = position_world_to_clip(forward(out.world_position.xyz));
    @if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) { out.unclipped_depth = out.position.z; out.position.z = min(out.position.z, 1.0); }
    @if(VERTEX_UVS_A) { out.uv = v.uv; }
    @if(VERTEX_UVS_B) { out.uv_b = v.uv_b; }
    @if(VERTEX_COLORS) { out.color = v.color; }
    @if(VERTEX_OUTPUT_INSTANCE_INDEX) { out.instance_index = raw.instance_index; }
    @if(VERTEX_NORMALS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)) { out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, raw.instance_index); }
    @if(VERTEX_TANGENTS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)) { out.world_tangent = mesh_functions::mesh_tangent_local_to_world(model, v.tangent, raw.instance_index); }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) { out.previous_world_position = mesh_functions::mesh_position_local_to_world(mesh_functions::get_previous_world_from_local(raw.instance_index), vec4<f32>(v.position, 1.0)); }
    @if(VISIBILITY_RANGE_DITHER) { out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(raw.instance_index, model[3]); }
    return out;
}
