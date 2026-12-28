// The last hand on the picture, after the tone curve: a print is made from the flat negative. See grade.rs.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Grade { shade: vec3<f32>, curve: f32, light: vec3<f32>, vibrance: f32, corners: f32, night: f32, frame: f32, day: f32, vivid: f32 }
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var<uniform> g: Grade;

fn weight(c: vec3<f32>) -> f32 { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
@fragment fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let seen = textureSample(picture, smooth_, in.uv);
    // Towards the corners a lens passes less light.
    let from_middle = (in.uv - 0.5) * vec2(1.0, 0.8); let lens = 1.0 - g.corners * smoothstep(0.10, 0.75, dot(from_middle, from_middle) * 2.6);
    // From here on in steps as the eye sees them.
    var c = pow(max(seen.rgb * lens, vec3(0.0)), vec3(1.0 / 2.2)); var l = weight(c);
    // In the dark the eye loses colours, red ones first; lamps are bright enough to keep theirs.
    let loud = max(c.r, max(c.g, c.b)); let pure = (loud - min(c.r, min(c.g, c.b))) / max(loud, 1e-3); let blind = g.night * (1.0 - smoothstep(0.10, 0.42, loud)) * (1.0 - smoothstep(0.55, 0.85, pure)); c = mix(c, vec3(l) * vec3(0.90, 0.99, 1.13), 0.40 * blind);
    // Shade and light pull apart; black, white and middle grey stay.
    let dark = (1.0 - smoothstep(0.0, 0.55, l)) * smoothstep(0.0, 0.10, l); let bright = smoothstep(0.42, 0.85, l) * (1.0 - smoothstep(0.90, 1.0, l));
    c *= mix(vec3(1.0), g.shade / weight(g.shade), dark) * mix(vec3(1.0), g.light, bright);
    // A soft S that never clips: snow and night sky keep their drawing. It goes by brightness, so that it does not turn colours.
    l = max(weight(c), 1e-4); let s = l * l * (3.0 - 2.0 * l); c *= mix(l, s, g.curve) / l;
    // Dull colours gain, strong ones are left alone.
    let top = max(c.r, max(c.g, c.b)); let low = min(c.r, min(c.g, c.b)); let strong = (top - low) / max(top, 1e-3); l = weight(c); c = mix(vec3(l), c, 1.0 + g.vibrance * mix(0.45, 1.0, g.vivid) * (1.0 - strong) * smoothstep(0.02, 0.15, l));
    // By day a real print on top: the veil of the air gives way to black, whites are white and not cream, meadows are green and the sky is blue. Tried out on finished pictures with target/grade-try.mjs.
    if g.day > 0.0 {
        let before = c; l = max(weight(c), 1e-4);
        var t = max(l - 0.035 * smoothstep(0.02, 0.10, l) * (1.0 - smoothstep(0.10, 0.40, l)), 0.0) / 0.97; if t > 0.8 { t = 0.8 + (1.0 - exp(-(t - 0.8) / 0.2)) * 0.2; }
        // Only what is brighter than deep shade is pulled apart; in a cabin or under trees one still wants to see something.
        t = mix(t, t * t * (3.0 - 2.0 * t), mix(0.38, 0.58, g.vivid) * smoothstep(0.06, 0.50, t)); t += 0.030 * smoothstep(0.0, 0.05, t) * (1.0 - smoothstep(0.05, 0.30, t)); c *= t / l; l = t;
        c *= mix(vec3(1.0), vec3(1.0, 1.0, 0.985), 1.0 - smoothstep(0.0, 0.5, l)) * mix(vec3(1.0), vec3(0.985, 1.0, 1.045), smoothstep(0.45, 0.85, l) * (1.0 - smoothstep(0.93, 1.0, l)));
        // Leaves and grass come out of the aerial photos as khaki.
        let leaf = smoothstep(0.0, 0.10, min(c.r, c.g) - c.b) * smoothstep(-0.045, 0.01, c.g - c.r) * (1.0 - smoothstep(0.45, 0.7, l)); c *= vec3(1.0) + leaf * mix(vec3(-0.05, -0.01, -0.02), vec3(-0.13, 0.02, -0.06), g.vivid);
        let high = max(c.r, max(c.g, c.b)); let pale = 1.0 - (high - min(c.r, min(c.g, c.b))) / max(high, 1e-3); l = weight(c);
        let green = smoothstep(0.0, 0.10, c.g - max(c.r * 0.96, c.b)); let blue = smoothstep(0.0, 0.15, c.b - c.r) * smoothstep(0.0, 0.05, c.b - c.g);
        // The sky lights the shade, but no shadow on tarmac is ink.
        let ink = blue * (1.0 - smoothstep(0.18, 0.40, l));
        // Concrete in the shade is grey with a breath of blue; the sky keeps its colour, being far stronger.
        let stone = blue * (1.0 - smoothstep(0.34, 0.66, l)) * smoothstep(0.50, 0.75, pale);
        c = mix(vec3(l), c, 1.0 - 0.55 * stone + mix(0.16, 0.34, g.vivid) * pale * smoothstep(0.03, 0.2, l) + mix(-0.10, 0.45, g.vivid) * green + mix(0.06, 0.45, g.vivid) * blue * smoothstep(0.25, 0.5, l) - 0.38 * ink * (1.0 - stone));
        c = mix(before, c, g.day);
    }
    // A trace of noise hides the steps in a clear sky.
    let p = in.position.xy + g.frame * 5.588238; let noise = fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))) - 0.5;
    return vec4(pow(clamp(c + noise / 255.0, vec3(0.0), vec3(1.0)), vec3(2.2)), seen.a);
}
