// What years of traffic leave on an apron: oil under the engines, rubber where wheels stop, dark trails along the lines that everybody follows.
// Drawn over concrete and paint alike, and only ever darkens them: the picture below is multiplied by what this gives.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::view};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var stuff: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var tiled: sampler;

@fragment fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // Ahead and to the right of where an airliner stands, or along a taxi line. Red tells how much of it there is here.
    let coat = i32(floor(in.color.a)); let worn = fract(in.color.a); let ahead = in.uv_b.x; let across = in.uv_b.y; let side = abs(across); let away = distance(view.world_position.xyz, in.world_position.xyz);
    let fine = textureSample(stuff, tiled, in.uv / 2.3, 0).a; let broad = textureSample(stuff, tiled, in.uv.yx / 27.0, 1).a; let long = textureSample(stuff, tiled, vec2(across / 2.6 + worn * 7.0, ahead / 70.0), 1).a;
    let drip = smoothstep(0.42, 0.80, 0.55 * fine + 0.55 * broad); var dirt = 0.0; var oil = 0.0;
    if coat == 7 {
        // An A320's measures: engines 5.75 m out, main wheels 3.8 m, the nose wheel 12.8 m ahead.
        let e = vec2((side - 5.75) / 1.1, (ahead - 2.6) / 2.6); oil = exp(-dot(e, e)) * (0.45 + 0.75 * drip) + 0.55 * exp(-pow(across, 2.0) - pow((ahead + 1.0) / 6.0, 2.0)) * drip;
        let wheels = vec2((side - 3.8) / 0.85, (ahead - 0.2) / 2.2); let nose = vec2(across / 0.75, (ahead - 12.8) / 2.4); dirt = 0.7 * exp(-dot(wheels, wheels)) + 0.7 * exp(-dot(nose, nose));
        dirt += 0.35 * smoothstep(0.45, 0.8, broad) * (1.0 - smoothstep(5.0, 9.0, side)) * (1.0 - smoothstep(6.0, 14.0, abs(ahead - 5.0)));
    } else { dirt = (0.55 * exp(-pow((side - 0.30) / 0.42, 2.0)) + 0.45 * exp(-pow((side - 3.8) / 0.62, 2.0))) * smoothstep(0.18, 0.72, long) * (0.75 + 0.35 * worn) * smoothstep(5.2, 4.6, side); }
    let all = clamp(dirt + oil, 0.0, 0.85) * in.color.r * (1.0 - smoothstep(1500.0, 5000.0, away)); if all < 0.004 { discard; }
    return vec4(mix(vec3(1.0), vec3(0.36, 0.345, 0.33), all), 1.0);
}
