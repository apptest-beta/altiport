// The light that a cone of haze sends towards the eye. Along the line of sight the lamp's light falls with the square of the distance; steps of equal angle
// seen from the lamp take that into account exactly, so a few of them are enough.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_functions, mesh_view_bindings::{globals, view}, view_transformations::position_ndc_to_world, view_transformations::frag_coord_to_ndc};
@if(DEPTH_PREPASS) import bevy_pbr::prepass::utils::prepass_depth;

struct Air { colour: vec3<f32>, thick: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> air: Air;
const STEPS = 10;

// A landing light sits in a wing, and its beam begins a little ahead of it: no ball of light may hang there on its own.
fn start(r: f32, long: f32) -> f32 { return select(1.0, smoothstep(2.0, 14.0, r), long > 100.0); }
@fragment fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let m = mesh_functions::get_world_from_local(in.instance_index); let candela = bitcast<f32>(mesh_functions::get_tag(in.instance_index));
    let lamp = m[3].xyz; let long = length(m[2].xyz); let axis = -m[2].xyz / long; let slope = length(m[0].xyz) / long; let edge = 1.0 / sqrt(1.0 + slope * slope);
    let eye = view.world_position; let dir = normalize(in.world_position.xyz - eye);
    // From the eye to the first solid thing, or to the far side of the cone.
    var far = distance(in.world_position.xyz, eye);
    @if(DEPTH_PREPASS) { let depth = prepass_depth(in.position, 0u); if depth > 0.0 { far = min(far, distance(position_ndc_to_world(vec3(frag_coord_to_ndc(in.position).xy, depth)), eye)); } }
    // Where the line of sight enters the cone.
    let to = eye - lamp; let da = dot(dir, axis); let oa = dot(to, axis); let k = edge * edge; let a = da * da - k; let b = da * oa - k * dot(dir, to); let c = oa * oa - k * dot(to, to);
    var near = 0.0; let inside = c > 0.0 && oa > 0.0;
    if !inside { let q = b * b - a * c; if q <= 0.0 { discard; } let r = sqrt(q); let t1 = (-b - r) / a; let t2 = (-b + r) / a; near = 1e9;
        if t1 > 0.0 && oa + t1 * da > 0.0 { near = min(near, t1); } if t2 > 0.0 && oa + t2 * da > 0.0 { near = min(near, t2); } }
    if near >= far { discard; }
    let foot = -dot(to, dir); let off = max(length(to + dir * foot), 0.12); let first = atan((near - foot) / off); let last = atan((far - foot) / off);
    let shift = fract(52.9829189 * fract(dot(in.position.xy + f32(globals.frame_count % 64u) * 5.588238, vec2(0.06711056, 0.00583715))));
    var sum = 0.0;
    for (var i = 0; i < STEPS; i++) {
        let t = foot + off * tan(mix(first, last, (f32(i) + shift) / f32(STEPS))); let p = to + dir * t; let r = length(p); let cosine = dot(p, axis) / max(r, 1e-3);
        // Brightest in the middle, gone at the rim and at the end of the cone.
        let middle = smoothstep(edge, mix(edge, 1.0, 0.75), cosine); let turned = dot(-dir, p / max(r, 1e-3)); let phase = 0.55 + 0.9 * pow(max(turned, 0.0), 6.0) + 0.35 * max(-turned, 0.0);
        sum += middle * phase * (1.0 - smoothstep(0.45, 1.0, dot(p, axis) / long)) * start(r, long);
    }
    let light = candela * air.thick * 0.0796 * 3.0 * sum / f32(STEPS) * max(last - first, 0.0) / off;
    return vec4(air.colour * min(light * view.exposure, 1.6), 0.0);
}
