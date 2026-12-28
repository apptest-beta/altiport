// Models of buildings, vehicles and aircraft. Their pictures say what colour things are; here they get the grain, the dirt and the gloss of what they are made of,
// and windows become glass with rooms behind them.
import bevy_pbr::render::{forward_io::{VertexOutput, FragmentOutput}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing}, pbr_types, pbr_bindings, mesh_functions, mesh_view_bindings::view};

struct Cover { kind: f32, night: f32, wet: f32, /* 0 as the picture looks, 1 painted steel, 2 a tower with a steel cab */ make: f32, /* the light of the masts, and from how far on it is painted */ lit: f32, near: f32, spare: vec2<f32> }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Cover;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var stuff: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var tiled: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var relief: texture_2d_array<f32>;
const AVERAGE: f32 = 0.4;
fn dice(p: vec3<f32>) -> f32 { let q = fract(p * vec3(0.1031, 0.1030, 0.0973)); let r = q + dot(q, q.yzx + 33.33); return fract((r.x + r.y) * r.z); }

@fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front); pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    // Pictures are read outside of any condition, because their sharpness depends on the neighbouring pixels.
    let m = mesh_functions::get_world_from_local(in.instance_index); let turn = transpose(mat3x3(normalize(m[0].xyz), normalize(m[1].xyz), normalize(m[2].xyz)));
    let p = turn * (in.world_position.xyz - m[3].xyz); let n = turn * pbr.world_normal; let a = abs(n); let away = distance(view.world_position, in.world_position.xyz); let near = 1.0 - smoothstep(25.0, 180.0, away);
    // Laid on from the side that the surface faces: along the wall and up it, or flat.
    var uv = vec2(p.x, p.y); var x_way = vec3(1.0, 0.0, 0.0); var y_way = vec3(0.0, 1.0, 0.0); if a.y > a.x && a.y > a.z { uv = p.xz; y_way = vec3(0.0, 0.0, 1.0); } else if a.x > a.z { uv = vec2(p.z, p.y); x_way = vec3(0.0, 0.0, 1.0); }
    // The jump between two sides must not count as a slope.
    let dx = dpdx(p); let dy = dpdy(p); let gx = vec2(dot(dx, x_way), dot(dx, y_way)); let gy = vec2(dot(dy, x_way), dot(dy, y_way));
    let grain = textureSampleGrad(stuff, tiled, uv / 2.4, 2, gx / 2.4, gy / 2.4); let bumps = textureSampleGrad(relief, tiled, uv / 2.4, 2, gx / 2.4, gy / 2.4); let blotch = textureSampleGrad(stuff, tiled, uv / 11.0, 1, gx / 11.0, gy / 11.0).a - 0.5;
    let run = vec2(1.0 / 2.6, 1.0 / 34.0); let streak = textureSampleGrad(stuff, tiled, uv * run, 1, gx * run, gy * run).a; let wall = 1.0 - smoothstep(0.25, 0.6, a.y);
    var color = pbr.material.base_color.rgb; var rough = pbr.material.perceptual_roughness; var shine = pbr.material.reflectance.x; var slope = vec2(0.0); var open = 1.0; var glass = 0.0; var metallic = pbr.material.metallic; var glow = pbr.material.emissive.rgb;
    let ux = dpdx(in.uv); let uy = dpdy(in.uv); let bright = dot(color, vec3(0.3, 0.6, 0.1));

    if g.kind > 0.5 && g.kind < 1.5 {
        // What shines at night is a window by day.
        var pane = 0.0;
        if (pbr.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_EMISSIVE_TEXTURE_BIT) != 0u { let e = textureSampleGrad(pbr_bindings::emissive_texture, pbr_bindings::emissive_sampler, in.uv, ux, uy).rgb; pane = smoothstep(0.10, 0.30, max(e.r, max(e.g, e.b))); }
        // Some models have no picture of the night. Dark panes above the ground floor are windows there too.
        else { let c = pbr.material.base_color.rgb; pane = (1.0 - smoothstep(0.030, 0.075, max(c.r, max(c.g, c.b)))) * smoothstep(3.6, 4.4, p.y) * step(0.004, max(c.g, c.b)); glow += vec3(1.7) * g.night * pane * wall; }
        // The pictures give all light the colour of the panes.
        glow = mix(dot(glow, vec3(0.3, 0.6, 0.1)) * vec3(1.10, 0.99, 0.80), glow, 0.12 + 0.88 * (1.0 - wall));
        // The storey below the cab of the tower has sky-blue sheets where the real one has tinted glass.
        if g.make > 1.5 { let b = pbr.material.base_color.rgb; let sheet = smoothstep(0.12, 0.30, (b.b - b.r) / max(b.b, 1e-3)) * smoothstep(0.03, 0.10, b.b) * wall; pane = max(pane, sheet); color = mix(color, vec3(0.42, 0.43, 0.44), sheet); glow = max(glow, vec3(1.0, 0.92, 0.78) * g.night * sheet); }
        glass = pane * wall;
        color *= mix(vec3(1.0), grain.rgb / AVERAGE, 0.22 * near) * (1.0 + 0.13 * blotch); color *= 1.0 - 0.20 * wall * smoothstep(0.45, 0.85, streak) * smoothstep(0.08, 0.4, bright); color *= 1.0 - 0.28 * exp(-max(p.y, 0.0) * 1.3) * wall;
        rough = clamp(mix(0.62, bumps.z, 0.5) + 0.25 * blotch, 0.3, 0.95); shine = 0.42; slope = (bumps.xy * 255.0 - 128.0) / 127.0 * 33.89 * 0.004 / 2.4 * near; open = mix(1.0, bumps.w, 0.6 * near);
        // The picture tells what the wall is made of. Pale and grey: painted sheet metal, smooth, with a dent here and there. Darker or with a tint of earth: cast concrete.
        let was = pbr.material.base_color.rgb; let top = max(was.r, max(was.g, was.b)); let dye = (top - min(was.r, min(was.g, was.b))) / max(top, 1e-3); let sheet = smoothstep(0.16, 0.34, bright) * (1.0 - smoothstep(0.10, 0.24, dye)) * wall * (1.0 - pane);
        let poured = textureSampleGrad(relief, tiled, uv / 2.0, 8, gx / 2.0, gy / 2.0); let stone = (1.0 - sheet) * wall * smoothstep(0.03, 0.10, bright) * (1.0 - smoothstep(0.35, 0.6, dye));
        rough = mix(rough, 0.46 + 0.22 * blotch + 0.16 * smoothstep(0.5, 0.9, streak), sheet); shine = mix(shine, 0.5, sheet); rough = mix(rough, poured.z, 0.7 * stone); slope = mix(slope, (poured.xy * 255.0 - 128.0) / 127.0 * 73.34 * 0.005 / 2.0 * near, 0.7 * stone);
        let up_there = select(select(1.0, smoothstep(24.0, 26.0, p.y), g.make > 1.5), 0.0, g.make < 0.5);
        if g.make > 0.5 {
            // Boarding bridges, and the cab of a tower: smooth steel plates, sprayed in one colour; the frame below is galvanised, the bellows and tyres are rubber.
            let hood = step(1.1, g.make) * step(g.make, 1.4); let metal = 1.0 - pane; color = mix(color, was, 0.9 * up_there);
            let painted = smoothstep(0.20, 0.38, bright); 
            // Windows are drawn dark with a breath of blue. What is neutral and as dark is rubber, and so is every grey of the folding hood.
            let tinted = step(g.make, 1.5) * wall * (1.0 - smoothstep(0.035, 0.07, bright)) * smoothstep(0.20, 0.36, dye) * step(was.r, was.b); let rubber = max(1.0 - smoothstep(0.025, 0.06, bright), hood * (1.0 - painted) * (1.0 - smoothstep(0.20, 0.45, dye))) * metal * (1.0 - tinted); let bare = (1.0 - hood) * (1.0 - painted) * (1.0 - rubber) * (1.0 - tinted) * (1.0 - smoothstep(0.20, 0.45, dye));
            let plate = abs(fract(uv.x / 2.4 + 0.5) - 0.5) * 2.4; let fine = max(abs(gx.x) + abs(gy.x), 0.006); let seam = (1.0 - smoothstep(0.008, 0.008 + fine, plate)) * near * wall;
            // Rain washes the dirt down from every seam and window sill, and it stays longest under the edge of the roof.
            let runs = smoothstep(0.40, 0.85, streak) * wall; let grime = clamp(0.34 * runs + 0.22 * max(blotch, 0.0) + 0.45 * smoothstep(0.75, 0.95, n.y) * (0.6 + blotch) + 0.35 * smoothstep(0.3, 0.9, -n.y), 0.0, 0.75) * metal * up_there;
            color = mix(color, mix(color * 0.42, vec3(0.085, 0.066, 0.048), 0.35), grime); color *= mix(vec3(1.0), grain.rgb / AVERAGE, 0.10 * near * metal * up_there); color *= 1.0 - 0.55 * seam * up_there;
            rough = mix(rough, mix(mix(0.34, 0.40 + 0.5 * bumps.z * 0.4, 1.0 - painted), 0.72, grime), metal * up_there); rough = mix(rough, 0.88, rubber); shine = mix(shine, 0.5, metal * up_there); metallic = 0.85 * bare * (1.0 - grime) * up_there; color = mix(color, max(color, vec3(0.44, 0.45, 0.46)), bare * (1.0 - grime) * up_there);
            slope *= 1.0 - 0.8 * metal * up_there; open = mix(open, 1.0, up_there);
            color = mix(color, vec3(0.014, 0.020, 0.023) * (1.0 + 0.5 * streak), tinted); rough = mix(rough, 0.07 + 0.10 * runs, tinted); shine = mix(shine, 0.62, tinted); metallic *= 1.0 - tinted; slope *= 1.0 - tinted; open = mix(open, 1.0, tinted);
            // Tubes of light run along the ceiling inside, brighter towards the top of the pane.
            glow += vec3(1.0, 0.93, 0.80) * g.night * tinted * (0.55 + 0.25 * grain.a) * (1.0 - hood);
        }
        if g.make > 2.2 && p.y > 28.7 && p.y < select(33.7, 34.3, n.y < -0.3) {
            // Inside the cab: frames in anthracite so that nothing shines into the panes, and dark tiles that swallow sound under the roof.
            let o = vec2(p.x + 28.9, p.z + 1.45); let d = max(length(o), 0.01); let inner = (1.0 - smoothstep(0.30, 0.45, dot(n.xz, o / d)) * step(a.y, 0.8)) * step(d, 5.45); let above = step(n.y, -0.6) * step(32.9, p.y);
            var dark = vec3(0.030, 0.032, 0.036) * (0.90 + 0.25 * blotch + 0.10 * grain.a); var dull = 0.50 + 0.18 * blotch; let cell = abs(fract(p.xz / 0.6) - 0.5) * 0.6; let rail = 1.0 - smoothstep(0.008, 0.012 + length(fwidth(p.xz)), 0.3 - max(cell.x, cell.y)); let hole = step(length(fract(p.xz / 0.03) - 0.5), 0.22) * (1.0 - smoothstep(0.004, 0.012, length(fwidth(p.xz))));
            dark = mix(dark, mix(vec3(0.040, 0.042, 0.046) * (1.0 - 0.6 * hole), vec3(0.10), rail), above); dull = mix(dull, 0.92 - 0.4 * rail, above);
            let slot = atan2(o.y, o.x) * 8.0 / 6.2831853; let lamp = above * (1.0 - smoothstep(0.055, 0.060 + length(fwidth(p.xz)), length(vec2(d - 3.3, (fract(slot) - 0.5) * 6.2831853 / 8.0 * d)))); glow = mix(glow, vec3(0.30, 0.27, 0.22) * lamp, inner);
            color = mix(color, dark, inner); rough = mix(rough, dull, inner); shine = mix(shine, 0.4, inner); metallic *= 1.0 - inner; slope *= 1.0 - inner; pbr.diffuse_occlusion *= mix(1.0, 0.7, inner); pbr.specular_occlusion *= mix(1.0, 0.6, inner);
        }
        // Flat roofs gather soot and dry out in patches.
        let roof = smoothstep(0.8, 0.95, n.y) * (1.0 - up_there); color *= 1.0 - roof * (0.12 + 0.35 * smoothstep(0.4, 0.8, streak + blotch * 0.5)); rough = mix(rough, 0.9, roof);
        if glass > 0.0 {
            let v = turn * normalize(in.world_position.xyz - view.world_position); let into = max(-dot(v, n), 0.08); let along = dot(v, x_way) / into;
            // Panes one and a half metres wide between thin posts, a rail at every half storey.
            let post = abs(fract(uv.x / 1.5) - 0.5) * 1.5; let soft = max(abs(gx.x) + abs(gy.x), 0.012); let bar = 1.0 - smoothstep(0.03, 0.03 + soft, 0.75 - post); let clear = 1.0 - bar * (1.0 - smoothstep(30.0, 160.0, away)); glass *= clear;
            color = mix(color, vec3(0.012, 0.020, 0.023), glass * 0.85); rough = mix(rough, 0.05, glass); shine = mix(shine, 0.6, glass); slope *= 1.0 - glass; open = mix(open, 1.0, glass);
            // Behind them a hall nine metres deep: rows of lamps under the ceiling, a paler back wall, people's height darker with seats and counters.
            const DEEP: f32 = 9.0; const HIGH: f32 = 4.4; let level = floor(uv.y / HIGH); let up = v.y / into; let y = uv.y - level * HIGH; let t = min(DEEP, select(select(1e3, (HIGH - y) / max(up, 1e-3), up > 0.0), y / max(-up, 1e-3), up < 0.0)); let hit = vec3(uv.x + along * t, y + up * t, t);
            let hall = floor(hit.x / 7.2); let luck = dice(vec3(hall + 7.0, level + 3.0, floor(m[3].x * 0.1)));
            var room = vec3(0.52, 0.47, 0.40) * (0.75 + 0.5 * luck); // the back wall
            if t < DEEP - 0.01 { if up > 0.0 { let lamp = step(abs(fract(hit.x / 2.4) - 0.5), 0.09) * step(abs(fract(hit.z / 3.0) - 0.5), 0.36); room = vec3(0.34, 0.32, 0.29) + vec3(3.4, 3.1, 2.6) * lamp; } else { room = vec3(0.26, 0.24, 0.22) + 0.10 * step(0.5, fract(hit.x * 0.5)); } }
            else { let pillar = step(abs(fract(hit.x / 7.2) - 0.5), 0.05); room *= 1.0 - 0.45 * pillar; room = mix(room, vec3(0.20, 0.17, 0.15) * (0.6 + luck), step(hit.y, 1.1 + 0.5 * dice(vec3(floor(hit.x / 1.3), level, 4.0))) * 0.7); let sign = step(abs(hit.y - 3.0), 0.22) * step(0.72, dice(vec3(floor(hit.x / 3.6), level, 9.0))); room += vec3(1.6, 1.15, 0.12) * sign; }
            let fine = 1.0 - smoothstep(120.0, 420.0, away); let whole = vec3(0.62, 0.56, 0.47); let lit = mix(0.5, 1.15, luck) * step(0.10, luck);
            glow *= mix(vec3(1.0), mix(whole, room, fine) * lit * 1.5, wall) * mix(1.0, clear, wall);
            // By day one sees a little of the same lamps.
            glow += room * lit * wall * glass * (1.0 - g.night) * 0.010 * fine;
        }
    } else if g.kind > 1.5 && g.kind < 2.5 {
        // Working vehicles: sprayed paint, dust from the road up to the sills, worn edges.
        let low = exp(-max(p.y - 0.25, 0.0) * 1.5); color = mix(color, vec3(0.16, 0.14, 0.12), clamp(0.30 * low + 0.18 * smoothstep(0.5, 0.9, streak) * wall, 0.0, 0.5) * step(0.05, bright)); color *= 1.0 + 0.10 * blotch; rough = clamp(0.36 + 0.4 * low + 0.35 * blotch, 0.22, 0.9);
        // Tyres and bumpers are rubber; what is grey and neither pale nor black is bare metal.
        let top = max(color.r, max(color.g, color.b)); let dye = (top - min(color.r, min(color.g, color.b))) / max(top, 1e-3); metallic = 0.7 * smoothstep(0.08, 0.14, bright) * (1.0 - smoothstep(0.24, 0.34, bright)) * (1.0 - smoothstep(0.08, 0.18, dye)); if bright < 0.05 { rough = 0.85; shine = 0.3; }
    } else if g.kind < 0.5 {
        // Washed every few weeks: thin grey runs below the wings and behind the engines, and a polish that is not the same everywhere.
        // The skin is sheets of metal or resin under a lacquer that mirrors the sky; what gives it away as a real one is that no sheet is quite flat.
        let body = step(abs(p.x), 4.6) * step(a.z, 0.8); let wing = step(0.75, a.y) * step(4.0, abs(p.x)); let fin = step(0.8, a.x) * step(abs(p.x), 0.8); let span = max(length(gx) + length(gy), 0.004);
        // Dark and small: windows. Dark and near the ground: tyres.
        let dark = 1.0 - smoothstep(0.018, 0.045, bright); let rubber = dark * (1.0 - smoothstep(1.3, 1.9, p.y)); let pane = dark * smoothstep(2.4, 3.0, p.y) * body * step(0.35, a.x);
        // Along the body a joint every few metres and seams from nose to tail; on the wings from front to back.
        let along = select(p.z, abs(p.x), wing > 0.5); let across = select(atan2(p.x, p.y - 4.2) * 2.6, p.z - abs(p.x) * 0.5, wing > 0.5); let ring = abs(fract(along / 3.18) - 0.5) * 3.18; let lap = abs(fract(across / 1.62) - 0.5) * 1.62;
        let fine = 1.0 - smoothstep(0.012, 0.09, span); let joint = max(1.0 - smoothstep(0.006, 0.010 + span, 1.59 - ring), 0.6 * (1.0 - smoothstep(0.005, 0.008 + span, 0.81 - lap))) * (body + wing + fin) * fine * (1.0 - pane) * (1.0 - rubber);
        // Rivets beside the joints, only for whoever stands next to it.
        let close = 1.0 - smoothstep(6.0, 22.0, away); let spot = vec2(1.59 - ring - 0.035, (fract(across / 0.055) - 0.5) * 0.055); let rivet = (1.0 - smoothstep(0.004, 0.007 + span * 0.5, length(spot))) * close * body;
        color *= 1.0 - 0.34 * joint - 0.16 * rivet;
        // Between frames half a metre apart the sheets lie in very shallow waves.
        let wave = (1.0 - smoothstep(0.04, 0.16, span)) * (body + fin) * (1.0 - pane); slope += vec2(select(0.0, 1.0, a.x > a.z), 0.0) * (0.0085 * sin(p.z / 0.53 * 6.2831853) + 0.006 * sin(p.z * 2.1 + across * 1.7)) * wave; slope += vec2(0.0, 1.0) * 0.006 * sin(across * 3.9) * wave;
        // Washed every few weeks: grey runs from the joints, oil and brake dust below, soot behind the engines and the wheels.
        let below = smoothstep(0.25, 0.9, -n.y); let run_ = smoothstep(0.45, 0.95, streak); let grime = clamp(0.10 * run_ + 0.07 * max(blotch, 0.0) + below * (0.13 + 0.16 * run_ + 0.14 * smoothstep(-2.0, 9.0, p.z) * body) + 0.10 * wing * smoothstep(0.2, 0.5, blotch + 0.3), 0.0, 0.5) * (1.0 - pane);
        color = mix(color, color * vec3(0.40, 0.37, 0.33), grime); rough = clamp(0.17 + 0.05 * wing + 0.10 * blotch + 0.75 * grime + 0.25 * joint, 0.12, 0.6); shine = 0.54;
        rough = mix(rough, 0.05, pane); shine = mix(shine, 0.62, pane); rough = mix(rough, 0.88, rubber); shine = mix(shine, 0.30, rubber); slope *= 1.0 - rubber; color = mix(color, vec3(0.020, 0.020, 0.021) * (0.8 + 0.5 * grain.a), rubber);
        // Bare metal is grey without any tint: the lips of the engines, the edges of the wings, the legs.
        let top = max(color.r, max(color.g, color.b)); let dye = (top - min(color.r, min(color.g, color.b))) / max(top, 1e-3); let bare = smoothstep(0.22, 0.30, bright) * (1.0 - smoothstep(0.46, 0.56, bright)) * (1.0 - smoothstep(0.04, 0.10, dye)) * step(p.y, 5.2) * (1.0 - body * step(1.9, p.y)); metallic = 0.75 * bare; rough = mix(rough, 0.26 + 0.3 * grime, bare);
        // Cabins stay lit while people are on board: behind every other blind is somebody who reads.
        if g.make > 1.0 && g.night > 0.0 { let row = abs(p.y - g.make); let seat = abs(fract(p.z / 0.533) - 0.5) * 0.533; let hole = (1.0 - smoothstep(0.150, 0.160 + span, row)) * (1.0 - smoothstep(0.100, 0.110 + span, 0.2665 - seat)); let mean = 0.36 * (1.0 - smoothstep(0.150, 0.160 + span, row)); let some = step(0.22, dice(vec3(floor(p.z / 0.533), sign(p.x), floor(m[3].x)))); let far = smoothstep(0.10, 0.40, span);
            glow += vec3(1.0, 0.86, 0.66) * 2.2 * g.night * mix(hole * some, mean * 0.78, far) * body * smoothstep(0.55, 0.75, a.x); }
    }
    // Rain makes everything that lies open darker and glossier.
    let washed = g.wet * smoothstep(-0.2, 0.5, n.y) * (1.0 - glass); color *= 1.0 - 0.25 * washed * step(0.5, g.kind); rough = mix(rough, rough * 0.35, washed);
    let tilt = transpose(turn) * (x_way * slope.x + y_way * slope.y); pbr.N = normalize(pbr.N - tilt); pbr.material.base_color = vec4(color, pbr.material.base_color.a); pbr.material.perceptual_roughness = rough; pbr.material.metallic = metallic; pbr.material.reflectance = vec3(shine); pbr.material.emissive = vec4(glow, pbr.material.emissive.a);
    pbr.diffuse_occlusion *= open; pbr.specular_occlusion *= open;
    var light = apply_pbr_lighting(pbr);
    // Only the nearest masts of an airport really burn; the others give this.
    if g.lit > 0.0 && g.night > 0.0 { let high = 1.0 - smoothstep(9.0, 19.0, p.y); let there = smoothstep(g.near * 0.80, g.near, away) + 0.26; light += vec4(color * (1.0 - metallic) * vec3(1.0, 0.87, 0.70) * (0.30 + 0.34 * a.y * step(0.0, n.y) + 0.30 * wall) * high * there * g.lit * g.night * 0.62, 0.0); }
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, light); return out;
}
