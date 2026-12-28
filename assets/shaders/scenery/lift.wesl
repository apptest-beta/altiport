// Puts pavement and paint on top of the ground they lie on. From afar the ground is drawn with coarser triangles that may rise above the
// pavement, so every corner moves a little towards the camera along its own line of sight: its place in the picture stays the same.
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(!PREPASS_PIPELINE) import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};

// Oil and rubber (7 and 8) lie on the paint, closer than one more coat.
fn level(coat: f32) -> f32 { return select(coat, 5.4, coat > 6.5); }
fn lift(at: vec3<f32>, coat: f32) -> vec3<f32> {
    let to = view.world_position - at; let far = length(to); let closer = min(far * (0.0015 + 0.0006 * coat) + max(far - 500.0, 0.0) * 0.012, 76.0 + 0.6 * coat);
    return at + to / max(far, 0.01) * min(closer, far * 0.5);
}
@vertex fn vertex(raw: Vertex) -> VertexOutput {
    var out: VertexOutput; let v = decompress_vertex(raw, raw.instance_index); let coat = level(floor(v.color.a));
    let local = vec4(v.position + vec3(0.0, 0.004 + 0.004 * coat, 0.0), 1.0);
    let here = mesh_functions::mesh_position_local_to_world(mesh_functions::get_world_from_local(raw.instance_index), local).xyz; let lifted = lift(here, coat);
    out.world_position = vec4(lifted, 1.0); out.position = position_world_to_clip(lifted); out.uv = v.uv; out.uv_b = v.uv_b; out.color = v.color; @if(VERTEX_OUTPUT_INSTANCE_INDEX) { out.instance_index = raw.instance_index; }
    @if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) { out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, raw.instance_index); }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) { out.previous_world_position = vec4(mesh_functions::mesh_position_local_to_world(mesh_functions::get_previous_world_from_local(raw.instance_index), local).xyz + lifted - here, 1.0); }
    return out;
}
