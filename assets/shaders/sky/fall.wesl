// Rain and snow around the camera. Every drop has its place in a box that goes along with the camera; one that leaves it on one side comes in on the other.
// A shutter stands open for a moment, so a drop is drawn as the line it falls along meanwhile, as seen by the moving camera.
// Drawn after the frames were smoothed over time: a drop is in one place for one frame only, and the smoothing would take it for a mistake.

struct Fall { /* unit axes of the camera; w is half the picture's width and height at distance 1, and the nearest depth */ right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>,
    /* towards the tail; w is how far the cabin reaches that way, 0 outside */ aft: vec4<f32>,
    /* where the box is, in boxes */ shift: vec3<f32>, /* metres along a side of the box */ side: f32, /* of a drop past the camera, metres per second */ speed: vec3<f32>, /* share of all drops that fall */ amount: f32,
    /* 1 for snow */ snow: f32, /* nothing is drawn nearer than this */ clear: f32, day: f32, time: f32, /* pixels from top to bottom */ high: f32 }
@group(0) @binding(0) var<uniform> f: Fall;
@group(0) @binding(1) var depth: texture_depth_2d;
struct Seen { @builtin(position) position: vec4<f32>, @location(0) corner: vec2<f32>, @location(1) light: vec4<f32>,
    /* half the length of the line, in half widths */ @location(2) half_line: f32 }

// Three numbers between 0 and 1 for every number (Jarzynski and Olano).
fn dice(n: u32) -> vec3<f32> {
    var v = vec3(n, n ^ 0x5bd1e995u, n + 0x9e3779b9u) * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y; v ^= v >> vec3(16u); v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return vec3<f32>(v >> vec3(8u)) / 16777216.0;
}
@vertex fn vertex(@builtin(vertex_index) index: u32) -> Seen {
    var corners = array<vec2<f32>, 6>(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = corners[index % 6u]; let own = dice(index / 6u); let luck = fract(own.x * 91.7 + own.y * 37.3);
    var at = (fract(own + f.shift) - 0.5) * f.side;
    // Flakes sway as they sink.
    at += f.snow * 0.25 * vec3(sin(f.time * 1.3 + luck * 40.0), 0.0, cos(f.time * 1.1 + luck * 70.0));
    let far = length(at); let line = f.speed * mix(0.018, 0.010, f.snow); let long_ = max(length(line), 1e-3); let along = line / long_;
    let across = normalize(cross(along, at / max(far, 0.01)) + vec3(1e-5, 0.0, 0.0));
    let real = mix(0.0030, 0.0085, f.snow) * (0.6 + 0.8 * luck); let pixel = 2.0 * far * f.up.w / f.high; let wide = max(real, pixel * 0.75);
    let half_line = 0.5 * long_ / wide; let place = at + (across * corner.x + along * corner.y * (half_line + 1.0)) * wide;
    // Thinner than a pixel, a drop only tints it. Near the walls of the box everything fades, so that nothing pops up.
    var seen = min(real / wide, 1.0) * mix(0.60, 0.95, f.snow) * smoothstep(0.5, 0.36, far / f.side) * smoothstep(f.clear, f.clear + 0.6, far);
    // The faster it goes by, the less of the time it is in front of one pixel.
    seen *= mix(min(1.0, 0.45 / long_ + 0.5), min(1.0, 0.05 / long_ + 0.45), f.snow);
    // The cabin is dry, all the way to its end.
    let back = dot(at, f.aft.xyz); if back > -f.clear && back < f.aft.w && length(at - f.aft.xyz * back) < f.clear { seen = 0.0; }
    let color = mix(vec3(0.66, 0.70, 0.74), vec3(0.86, 0.89, 0.93), f.snow) * mix(0.03, 1.0, f.day);
    let v = vec3(dot(place, f.right.xyz), dot(place, f.up.xyz), dot(place, f.forward.xyz));
    var out = Seen(vec4(v.x / f.right.w, v.y / f.up.w, f.forward.w, v.z), vec2(corner.x, corner.y * (half_line + 1.0)), vec4(color, seen), half_line); if seen <= 0.002 { out.position = vec4(0.0, 0.0, 0.0, 1.0); } return out;
}
@fragment fn fragment(in: Seen) -> @location(0) vec4<f32> {
    // Near is 1 and far is 0.
    if in.position.z < textureLoad(depth, vec2<i32>(in.position.xy), 0) { discard; }
    // Round at both ends, and softer towards the rim: how far this is from the line down the middle.
    let away = length(vec2(in.corner.x, max(abs(in.corner.y) - in.half_line, 0.0))); let soft = 1.0 - smoothstep(mix(0.0, 0.15, f.snow), 1.0, away); return vec4(in.light.rgb, in.light.a * soft);
}
