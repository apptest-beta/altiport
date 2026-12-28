// Lamps of an airfield: each is a small disc that turns towards the camera and never gets smaller than a pixel or so. Its brightness follows
// from its power in candela and the area it is drawn with, so that it is as bright from any distance as the real one.
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::{globals, view};
import bevy_pbr::render::forward_io::{Vertex, decompress_vertex};

struct Burning { /* share of full power, for the runway's lamps and for those that burn by day too */ runway: f32, always: f32, /* how much air dims light, per metre */ haze: f32, /* the same for lamps of cars */ spare: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> b: Burning;
struct Seen { @builtin(position) position: vec4<f32>, @location(0) corner: vec2<f32>, @location(1) light: vec3<f32> }

@vertex fn vertex(raw: Vertex) -> Seen {
    let v = decompress_vertex(raw, raw.instance_index); let at = (mesh_functions::get_world_from_local(raw.instance_index) * vec4(v.position, 1.0)).xyz;
    let to = view.world_position - at; let far = max(length(to), 0.1); let dir = to / far; let beam = mesh_functions::mesh_normal_local_to_world(v.normal, raw.instance_index); let kind = i32(round(v.uv_b.x)); var color = v.color.rgb; var power = v.uv_b.y;
    let off = acos(clamp(dot(dir, beam), -1.0, 1.0)); let up = degrees(asin(clamp(dir.y, -1.0, 1.0)));
    if kind == 0 { power *= exp(-pow(off / 0.17, 2.0)) + 0.012 * step(off, 1.5) + 0.02 * exp(-pow(off / 0.5, 2.0)); }
    if kind == 1 { power *= exp(-pow(off / 0.30, 2.0)); color = mix(vec3(1.0, 0.03, 0.01), color, smoothstep(-0.04, 0.04, up - v.color.a)); power *= mix(0.55, 1.0, smoothstep(-0.04, 0.04, up - v.color.a)); }
    if kind == 2 { let t = fract(globals.time); power *= exp(-pow(off / 0.6, 2.0)) * (step(t, 0.05) + step(abs(t - 0.2), 0.025)); }
    if kind == 3 { power *= exp(-pow(off / 0.36, 2.0)) + 0.035 * step(off, 1.6); }
    // Where a taxiway meets a runway two yellow lamps take turns.
    if kind == 6 { power *= exp(-pow(off / 0.42, 2.0)) * smoothstep(0.0, 0.25, sin((globals.time * 0.8 + 0.5 * v.color.a) * 6.28318)); }
    if kind == 5 { power *= exp(-pow(off / 0.75, 2.0)) + 0.05; }
    power *= select(select(b.runway, b.always, kind == 1 || kind == 2 || kind == 6), b.spare, kind >= 3 && kind != 6) * exp(-far * b.haze);
    // Half the picture's height is 1 / clip_from_view[1][1] at one metre.
    let pixel = 2.0 / (view.clip_from_view[1][1] * view.main_pass_viewport.w); let size = max(0.09, far * pixel * 1.4); let right = normalize(cross(vec3(0.0, 1.0, 0.0), dir)); let above = cross(dir, right);
    let place = at + dir * min(0.3 + far * 0.002, far * 0.5) + (right * v.uv.x + above * v.uv.y) * size * step(1e-4, power);
    // A disc that fades towards its rim holds a third of its square's light.
    return Seen(position_world_to_clip(place), v.uv, color * power / (1.4 * size * size) * view.exposure);
}
@fragment fn fragment(in: Seen) -> @location(0) vec4<f32> { let r = dot(in.corner, in.corner); let k = max(1.0 - r, 0.0); return vec4(in.light * k * k, 0.0); }
