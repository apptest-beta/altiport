// Stars and the moon, added to the sky before the clouds are drawn over it. `crates/sky/src/stars.rs` fills in `Night`.
struct Night {
    // Turns a star's place (equator and equinox of today) into map axes: x east, y up, z south.
    turn: mat4x4<f32>,
    // xyz unit axes of the camera; w is half the picture's width and height at distance 1.
    right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>,
    // Towards the sun; w: seconds, for twinkling.
    sun: vec4<f32>,
    // Towards the moon; w: its radius in radians.
    moon: vec4<f32>,
    // North on the moon's face; w: how brightly the camera sees its lit side.
    north: vec4<f32>,
    // Share of light each air mass takes away, by colour; w: picture brightness of one nit of starlight.
    air: vec4<f32>,
    size: vec2<f32>, pad: vec2<f32>,
}
// Direction and lux; colour.
struct Star { place: vec4<f32>, colour: vec4<f32> }
@group(0) @binding(0) var<uniform> n: Night;
@group(0) @binding(1) var<storage, read> stars: array<Star>;
@group(0) @binding(2) var face: texture_2d<f32>;
@group(0) @binding(3) var smooth_: sampler;
@group(0) @binding(4) var depth: texture_depth_2d;

const PI: f32 = 3.14159265;
const NOWHERE: vec4<f32> = vec4(0.0, 0.0, -2.0, 1.0);
struct Out { @builtin(position) position: vec4<f32>, @location(0) at: vec2<f32>, @location(1) @interpolate(flat) light: vec3<f32> }

fn corner(v: u32) -> vec2<f32> { return vec2(select(-1.0, 1.0, v == 1u || v == 2u || v == 4u), select(-1.0, 1.0, v == 2u || v == 4u || v == 5u)); }
fn project(d: vec3<f32>) -> vec3<f32> { let z = dot(d, n.forward.xyz); return vec3(dot(d, n.right.xyz) / (n.right.w * z), dot(d, n.up.xyz) / (n.up.w * z), z); }
// How much more air a ray crosses than straight up.
fn air_mass(up: f32) -> f32 { return 1.0 / (max(up, 0.0) + 0.025); }
fn hidden(p: vec4<f32>) -> bool { return textureLoad(depth, vec2<i32>(p.xy), 0) > 0.0; }

@vertex fn star(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    var o: Out; let s = stars[i]; let d = (n.turn * vec4(s.place.xyz, 0.0)).xyz; let p = project(d); o.position = NOWHERE;
    if p.z < 0.05 || d.y < -0.035 || any(abs(p.xy) > vec2(1.05)) { return o; }
    // A star is a point; the eye and the lens make it a small round spot of a fixed size on screen.
    let spread = 0.75 * max(n.size.y / 1080.0, 1.0); let half = spread * 3.5; let pixel = 2.0 * n.up.w / n.size.y;
    let mass = air_mass(d.y); let seed = f32(i) * 1.618034; let shake = min(mass / 9.0, 1.0) * 0.3;
    let twinkle = 1.0 + shake * sin(n.sun.w * (9.0 + 7.0 * fract(seed)) + seed * 40.0) * sin(n.sun.w * (5.0 + 4.0 * fract(seed * 7.3)) + seed * 17.0);
    let nits = s.place.w / (pixel * pixel) / (2.0 * PI * spread * spread);
    let light = nits * n.air.w * twinkle * exp(-n.air.xyz * mass);
    if max(light.x, max(light.y, light.z)) < 0.0008 { return o; }
    o.light = min(light, vec3(40.0)) * s.colour.rgb; o.at = corner(v) * 3.5;
    o.position = vec4(p.xy + corner(v) * half * 2.0 / n.size, 0.5, 1.0); return o;
}
@fragment fn star_light(i: Out) -> @location(0) vec4<f32> {
    if hidden(i.position) { discard; }
    return vec4(i.light * exp(-0.5 * dot(i.at, i.at)), 1.0);
}

@vertex fn moon(@builtin(vertex_index) v: u32) -> Out {
    var o: Out; let c = corner(v) * 1.15; let m = n.moon.xyz; let east = cross(m, n.north.xyz);
    let p = project(m + (east * c.x + n.north.xyz * c.y) * tan(n.moon.w)); o.position = NOWHERE; if p.z < 0.05 { return o; }
    o.at = c; o.light = n.north.w * exp(-n.air.xyz * air_mass(m.y)); o.position = vec4(p.xy, 0.5, 1.0); return o;
}
@fragment fn moon_light(i: Out) -> @location(0) vec4<f32> {
    let r = length(i.at); let soft = max(fwidth(r), 1e-4); let grain = textureSample(face, smooth_, i.at * vec2(0.5, -0.5) + 0.5).r * 2.3;
    if hidden(i.position) || r > 1.0 + soft { discard; }
    let to_us = sqrt(max(1.0 - r * r, 0.0)); let normal = cross(n.moon.xyz, n.north.xyz) * i.at.x + n.north.xyz * i.at.y - n.moon.xyz * to_us;
    // Moon dust throws light back the way it came, so the full moon looks flat instead of round (Lommel and Seeliger).
    let lit = max(dot(normal, n.sun.xyz), 0.0); let shade = 2.0 * lit / (lit + to_us + 0.02);
    // The Earth lights the dark side a little.
    return vec4(i.light * grain * (shade + 0.004) * (1.0 - smoothstep(1.0 - soft, 1.0 + soft, r)), 1.0);
}
