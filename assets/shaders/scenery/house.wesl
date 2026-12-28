// Walls with windows, shutters and doors drawn from numbers, and roofs. in.uv is in metres: along a wall and up from the ground, or along the
// ridge and up the slope. in.color.a says what the face is made of, and its fraction is the building's own random number.
import bevy_pbr::render::{forward_io::{VertexOutput, FragmentOutput}, pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::view};

struct Look { snow_line: f32, night: f32, wet: f32, altitude: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> g: Look;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var stuff: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var tiled: sampler;
const AVERAGE: f32 = 0.4;
const PLASTER = 0; const CHALET = 1; const SLATE = 2; const TILES = 3; const METAL = 4; const GRAVEL = 5; const SHEET = 6; const DOOR = 7; const TIMBER = 8; const STONE = 9; const BLOCK = 10; const BRICK = 11; const GLASS = 12;
const STOREY: f32 = 2.8;

// Measured with the same photographs: slope along u and v, roughness, open sky.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var relief: texture_2d_array<f32>;
struct Grain { color: vec3<f32>, slope: vec2<f32>, rough: f32, open: f32 }
fn slopes(r: vec4<f32>, layer: i32) -> vec2<f32> { var reach = array<f32, 9>(58.75, 13.46, 33.89, 76.90, 73.84, 213.57, 43.90, 61.59, 73.34); return (r.xy * 255.0 - 128.0) / 127.0 * reach[layer]; }
// A photographed surface `wide` metres across whose relief is `deep` metres. Close by only: far off it is even.
fn grain(uv: vec2<f32>, turn: vec4<f32>, layer: i32, wide: f32, deep: f32, near: f32) -> Grain {
    let at = uv / wide; let dx = turn.xy / wide; let dy = turn.zw / wide; let c = textureSampleGrad(stuff, tiled, at, layer, dx, dy); let r = textureSampleGrad(relief, tiled, at, layer, dx, dy);
    return Grain(mix(vec3(1.0), c.rgb / AVERAGE, near), slopes(r, layer) * deep / wide * near, r.z, mix(1.0, r.w, 0.8 * near));
}
fn dice(p: vec3<f32>) -> f32 { let q = fract(p * vec3(0.1031, 0.1030, 0.0973)); let r = q + dot(q, q.yzx + 33.33); return fract((r.x + r.y) * r.z); }
// 1 inside a box of half size h round the zero point, with edges as soft as a pixel is wide.
fn box(p: vec2<f32>, h: vec2<f32>, soft: vec2<f32>) -> f32 { let d = clamp((h - abs(p)) / soft + 0.5, vec2(0.0), vec2(1.0)); return d.x * d.y; }

@fragment fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let kind = i32(floor(in.color.a)); 
    // Corners pass these on not quite exactly, and dice thrown with them would fall differently on every pixel.
    let seed = round(fract(in.color.a) * 256.0) / 256.0; let uv = in.uv; let turn = vec4(dpdx(uv), dpdy(uv)); let soft = max(abs(turn.xy) + abs(turn.zw), vec2(0.01));
    let near = 1.0 - smoothstep(40.0, 260.0, distance(view.world_position.xyz, in.world_position.xyz));
    let tint = in.color.rgb; var color = tint; var slope = vec2(0.0); var rough = 0.9; var open = 1.0; var glow = vec3(0.0); var shine = 0.35;
    let cloudy = textureSampleGrad(stuff, tiled, uv / 17.0 + seed * 7.0, 1, turn.xy / 17.0, turn.zw / 17.0).a - 0.5;
    let n = pbr.world_normal;

    if kind == PLASTER || kind == CHALET || kind == BLOCK || kind == STONE || kind == BRICK {
        let side = round(in.uv_b.x * 8.0) / 8.0; let top = in.uv_b.y;
        var k = grain(uv, turn, 2, 2.4, 0.006, near); color = tint * mix(vec3(1.0), k.color, 0.5);
        // Rain has darkened the foot of the wall.
        color *= 1.0 - 0.25 * exp(-max(uv.y, 0.0) * 1.6);
        let foot = select(select(0.7, STOREY, seed > 0.45), 0.0, kind != CHALET);
        if kind == CHALET {
            let wood = pick_wood(seed); let planks = grain(uv, turn, 3, 1.9, 0.02, near); let stone = grain(uv, turn, 4, 1.8, 0.05, near);
            let low = 1.0 - smoothstep(foot - soft.y, foot + soft.y, uv.y); let rocky = step(0.62, fract(seed * 7.3)) * low;
            color = mix(wood * planks.color, mix(color, vec3(0.30, 0.27, 0.24) * stone.color, rocky), low); k.slope = mix(planks.slope, mix(k.slope, stone.slope, rocky), low); k.rough = mix(planks.rough, mix(k.rough, stone.rough, rocky), low); k.open = mix(planks.open, mix(k.open, stone.open, rocky), low);
        }
        if kind == STONE { let s = grain(uv, turn, 4, 1.8, 0.03, near); color = tint * mix(vec3(1.0), s.color, 0.35); k.slope = s.slope * 0.6; k.rough = s.rough; k.open = s.open; }
        if kind == BRICK {
            // Courses of brick with pale joints; every brick was fired a little differently.
            let row = floor(uv.y / 0.0625); let x = uv.x / 0.22 + 0.5 * fract(row * 0.5) * 2.0; let cell = vec2(fract(x) - 0.5, fract(uv.y / 0.0625) - 0.5); let fine = 1.0 - smoothstep(0.012, 0.05, max(soft.x * 0.4, soft.y));
            let joint = 1.0 - box(cell, vec2(0.475, 0.42), soft / vec2(0.22, 0.0625)); let fired = 0.72 + 0.56 * dice(vec3(floor(x) + 2.0, row + 9.0, seed * 91.0)); color = tint * mix(vec3(1.0), k.color, 0.35) * (1.0 + 0.5 * cloudy) * (1.0 - 0.18 * exp(-max(uv.y, 0.0) * 1.2));
            color = mix(color, mix(color * fired, vec3(0.30, 0.28, 0.25), joint * 0.75), fine); k.rough = 0.88;
        }
        slope = k.slope; rough = k.rough; open = k.open;
        if kind != STONE && side > 2.2 {
            let dutch = kind == BRICK; let columns = max(1.0, floor(side / select(select(3.1, 2.7, kind == BLOCK), 1.95, dutch))); let cell = side / columns; let column = floor(uv.x / cell); let row = floor((uv.y - 0.15) / STOREY);
            let p = vec2(uv.x - (column + 0.5) * cell, uv.y - 0.15 - row * STOREY); let luck = dice(vec3(column + 3.0, row + 5.0, seed * 977.0 + side));
            let fits = step((row + 0.86) * STOREY, top) * step(0.0, row);
            let front = step(luck, 0.11) * step(row, 0.5) * step(4.0, side); let window = fits * step(0.14, luck) * (1.0 - front);
            let half = select(vec2(select(0.52, 0.75, kind == BLOCK || fract(luck * 13.0) > 0.8), select(0.60, 0.72, kind == BLOCK)), vec2(0.56, 0.84), dutch); let q = p - vec2(0.0, 1.55);
            let frame = box(q, half + 0.09, soft) * window; let bars = box(q, half, soft) * window; let glass = bars * (1.0 - max(box(vec2(q.x, 0.0), vec2(0.035, 1.0), soft), select(0.0, box(vec2(0.0, q.y - 0.18), vec2(1.0, 0.035), soft), dutch)) * near);
            // Shutters stand open against the wall.
            let leaf = pick_leaf(seed); let shutters = box(vec2(abs(q.x) - half.x - 0.36, q.y), vec2(0.27, half.y + 0.03), soft) * window * select(1.0, 0.0, kind == BLOCK || dutch) * step(1.0, cell / 2.0 - half.x);
            color = mix(color, leaf * (1.0 - 0.25 * near * step(0.5, fract(q.y * 9.0))), shutters); color = mix(color, select(vec3(0.62), leaf * 0.8 + 0.05, kind == CHALET), frame);
            let door = box(p - vec2(0.0, 1.0), vec2(select(0.55, 1.2, fract(luck * 91.0) > 0.45), 1.05), soft) * front * fits; color = mix(color, leaf * 0.6 + 0.02, door);
            let curtain = smoothstep(0.2, 0.5, abs(q.x) / half.x) * step(0.4, fract(luck * 37.0)) * 0.12; color = mix(color, vec3(0.018, 0.022, 0.026) + curtain, glass); rough = mix(rough, 0.07, glass); shine = mix(shine, 0.55, glass); slope *= 1.0 - max(glass, frame); open = mix(open, 1.0, max(glass, frame));
            // Some rooms are lit at night.
            let lit = step(fract(luck * 57.0), 0.34) * g.night; glow = mix(vec3(1.0, 0.62, 0.30), vec3(0.9, 0.85, 0.75), step(0.75, fract(luck * 23.0))) * glass * lit * mix(12.0, 70.0, fract(luck * 71.0));
            // Balconies of blocks of flats, drawn as shade and railing.
            if kind == BLOCK && row > 0.5 && fits > 0.5 && fract(column * 0.5 + floor(seed * 2.0) * 0.5) < 0.25 { let rail = box(p - vec2(0.0, 0.55), vec2(cell * 0.48, 0.5), soft); color = mix(color, tint * 0.75, rail); rough = mix(rough, 0.8, rail); glow *= 1.0 - rail; }
        }
    } else if kind == GLASS {
        // Floors four and a half metres high: a band of metal panels, then glass between thin posts. The lowest floor is mostly wall and gates.
        const FLOOR: f32 = 4.5; let top = in.uv_b.y; let row = floor(uv.y / FLOOR); let y = uv.y - row * FLOOR; let panel = fract(uv.x / 3.2); let post = (fract(uv.x / 1.6) - 0.5) * 1.6; let bay = floor(uv.x / 9.6); let luck = dice(vec3(bay + 3.0, row + 5.0, seed * 977.0));
        let k = grain(uv, turn, 5, 2.4, 0.004, near); color = tint * mix(vec3(1.0), k.color, 0.2) * (1.0 + 0.25 * cloudy) * (1.0 - 0.15 * exp(-max(uv.y, 0.0))); rough = 0.42;
        let seam = 1.0 - smoothstep(0.0, 1.0, (min(panel, 1.0 - panel) * 3.2 - 0.012) / soft.x + 0.5); color *= 1.0 - 0.35 * seam * near;
        let high = step(uv.y, top - 0.9) * step(0.0, uv.y); let closed = step(row, 0.5) * step(0.45, luck);
        let pane = box(vec2(0.0, y - 2.75), vec2(1.0, 1.65), soft) * high * (1.0 - closed); let posts = max(1.0 - box(vec2(post, 0.0), vec2(0.755, 1.0), soft), box(vec2(0.0, y - 3.3), vec2(1.0, 0.03), soft) * near); let glass = pane * (1.0 - posts);
        color = mix(color, vec3(0.10, 0.105, 0.11), pane * posts); color = mix(color, mix(vec3(0.012, 0.024, 0.027), vec3(0.030, 0.045, 0.045), fract(luck * 37.0)), glass); rough = mix(rough, 0.05, glass); shine = mix(shine, 0.62, glass);
        let gate = box(vec2((fract(uv.x / 9.6) - 0.5) * 9.6, uv.y - 1.6), vec2(1.7, 1.6), soft) * closed; color = mix(color, vec3(0.16, 0.17, 0.18), gate);
        let lit = step(fract(luck * 57.0), 0.8) * g.night; glow = mix(vec3(1.0, 0.86, 0.66), vec3(0.85, 0.93, 1.0), step(0.6, fract(luck * 23.0))) * glass * lit * mix(20.0, 60.0, fract(luck * 71.0)) * mix(0.5, 1.0, smoothstep(1.2, 4.2, y));
    } else if kind == SHEET || kind == DOOR {
        let k = grain(uv, turn, 5, 2.0, 0.035, near); color = tint * mix(vec3(1.0), k.color, 0.5); slope = k.slope; rough = k.rough * 0.68; open = k.open;
        if kind == DOOR {
            let side = in.uv_b.x; let high = min(in.uv_b.y - 0.5, 7.0); let half = side * 0.5 - 0.8; let p = vec2(uv.x - side * 0.5, uv.y - high * 0.5); let panel = max(2.0, floor(half * 2.0 / 3.6)); let x = fract((p.x / half * 0.5 + 0.5) * panel) - 0.5;
            let door = box(p, vec2(half, high * 0.5), soft); let seam = 1.0 - smoothstep(0.012, 0.012 + soft.x / 3.6 + 0.006, 0.5 - abs(x)); color = mix(color, tint * 0.72 * (1.0 - 0.6 * seam), door);
            let pane = box(vec2(x * 3.6, uv.y - high * 0.72), vec2(1.25, 0.4), soft) * door; color = mix(color, vec3(0.03, 0.035, 0.04), pane); rough = mix(rough, 0.1, pane); glow = vec3(1.0, 0.9, 0.7) * pane * g.night * 25.0;
        }
    } else if kind == TIMBER {
        let k = grain(uv, turn, 3, 1.9, 0.02, near); color = tint * k.color; slope = k.slope; rough = k.rough; open = k.open;
    } else if kind == SLATE { let k = grain(uv, turn, 6, 2.8, 0.05, near); color = tint * mix(vec3(1.0), k.color, 0.8) * (1.0 + 0.5 * cloudy); slope = k.slope; rough = k.rough * 0.86; open = k.open;
    } else if kind == TILES { let k = grain(uv, turn, 7, 2.6, 0.07, near); color = tint * mix(vec3(1.0), k.color, 0.7) * (1.0 + 0.6 * cloudy); slope = k.slope; rough = k.rough; open = k.open;
    } else if kind == METAL { let k = grain(uv, turn, 5, 2.4, 0.04, near); color = tint * mix(vec3(1.0), k.color, 0.4) * (1.0 + 0.3 * cloudy); slope = k.slope; rough = k.rough * 0.58; open = k.open; shine = 0.6;
    } else { let k = grain(uv, turn, 0, 3.0, 0.01, near); color = tint * mix(vec3(1.0), k.color, 0.7) * (1.0 + 0.5 * cloudy); slope = k.slope; rough = k.rough; open = k.open; }

    // Snow stays on roofs and ledges that are not too steep.
    let snow = smoothstep(-60.0, 60.0, in.uv_b.x - g.snow_line + cloudy * 90.0) * smoothstep(0.55, 0.75, n.y) * step(100.0, in.uv_b.x); color = mix(color, vec3(0.80, 0.83, 0.87), snow); slope *= 1.0 - 0.85 * snow; rough = mix(rough, 0.6, snow);
    // Along the wall or ridge, and up it.
    let along = normalize(cross(select(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0), abs(n.y) > 0.98), n)); let up = cross(n, along);
    pbr.N = normalize(n - along * slope.x - up * slope.y); pbr.material.base_color = vec4(color, 1.0); pbr.material.perceptual_roughness = mix(rough, rough * 0.5, g.wet * step(0.5, n.y)); pbr.material.reflectance = vec3(shine); pbr.material.emissive = vec4(glow, 1.0); open = mix(open, 1.0, snow * 0.7); pbr.diffuse_occlusion *= open; pbr.specular_occlusion *= open;
    var out: FragmentOutput; out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr)); return out;
}
fn pick_wood(seed: f32) -> vec3<f32> { let k = fract(seed * 31.7); return mix(mix(vec3(0.075, 0.042, 0.025), vec3(0.19, 0.10, 0.048), smoothstep(0.0, 0.5, k)), vec3(0.27, 0.155, 0.075), smoothstep(0.5, 1.0, k)); }
fn pick_leaf(seed: f32) -> vec3<f32> { let k = i32(fract(seed * 53.1) * 5.0); if k == 0 { return vec3(0.10, 0.045, 0.022); } if k == 1 { return vec3(0.045, 0.09, 0.05); } if k == 2 { return vec3(0.20, 0.03, 0.022); } if k == 3 { return vec3(0.19, 0.23, 0.25); } return vec3(0.17, 0.095, 0.045); }
