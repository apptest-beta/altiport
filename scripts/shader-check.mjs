// Serves a page that compiles a shader and lists its errors, so that mistakes show up without the engine. Open http://localhost:5190/?assets/shaders/sky/clouds.wesl
// Add &prepass for the pass that draws depth and shadows, where shaders have other parts switched on.
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';
const root = path.resolve(import.meta.dirname, '..');
// Stand-ins for what the engine provides; only names and types matter here.
const pbr = 'struct Mat_ { base_color: vec4<f32>, emissive: vec4<f32>, reflectance: vec3<f32>, perceptual_roughness: f32, metallic: f32, alpha_cutoff: f32, flags: u32 } struct PbrInput { material: Mat_, diffuse_occlusion: vec3<f32>, specular_occlusion: f32, frag_coord: vec4<f32>, world_position: vec4<f32>, world_normal: vec3<f32>, N: vec3<f32>, V: vec3<f32>, clearcoat_N: vec3<f32> }';
const known = {
  FullscreenVertexOutput: 'struct FullscreenVertexOutput { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> }',
  'UiVertexOutput': 'struct UiVertexOutput { @location(0) uv: vec2<f32>, @location(1) border_widths: vec4<f32>, @location(2) border_radius_x: vec4<f32>, @location(3) border_radius_y: vec4<f32>, @location(4) @interpolate(flat) size: vec2<f32>, @builtin(position) position: vec4<f32> }',
  'forward_io': 'struct VertexOutput { @builtin(position) position: vec4<f32>, @location(0) world_position: vec4<f32>, @location(1) world_normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) uv_b: vec2<f32>, @location(5) color: vec4<f32>, @location(6) @interpolate(flat) instance_index: u32 } struct FragmentOutput { @location(0) color: vec4<f32> }',
  'pbr_input_from_standard_material': pbr + ' fn pbr_input_from_standard_material(i: VertexOutput, f: bool) -> PbrInput { var p: PbrInput; return p; }',
  'apply_pbr_lighting': 'fn apply_pbr_lighting(p: PbrInput) -> vec4<f32> { return p.material.base_color; }',
  'main_pass_post_lighting_processing': 'fn main_pass_post_lighting_processing(p: PbrInput, c: vec4<f32>) -> vec4<f32> { return c; }',
  'globals': 'struct G_ { time: f32, delta_time: f32 } @group(0) @binding(11) var<uniform> globals: G_;',
  'view}': 'struct V_ { world_position: vec3<f32>, exposure: f32 } @group(0) @binding(0) var<uniform> view: V_;',
};
const VERTEX = '@builtin(instance_index) instance_index: u32, @location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) uv_b: vec2<f32>, @location(5) color: vec4<f32>';
Object.assign(known, {
  'decompress_vertex': `struct Vertex { ${VERTEX} } struct Plain_ { ${VERTEX} } fn decompress_vertex(v: Vertex, i: u32) -> Plain_ { var p: Plain_; return p; }`,
  'prepass::io': 'struct VertexOutput { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) uv_b: vec2<f32>, @location(2) world_normal: vec3<f32>, @location(4) world_position: vec4<f32>, @location(5) previous_world_position: vec4<f32>, @location(6) unclipped_depth: f32, @location(7) @interpolate(flat) instance_index: u32, @location(8) color: vec4<f32> }',
  'mesh_functions': 'fn mesh_functions_get_world_from_local(i: u32) -> mat4x4<f32> { var m: mat4x4<f32>; return m; } fn mesh_functions_get_previous_world_from_local(i: u32) -> mat4x4<f32> { var m: mat4x4<f32>; return m; } fn mesh_functions_mesh_position_local_to_world(m: mat4x4<f32>, p: vec4<f32>) -> vec4<f32> { return m * p; } fn mesh_functions_mesh_normal_local_to_world(n: vec3<f32>, i: u32) -> vec3<f32> { return n; } fn mesh_functions_get_tag(i: u32) -> u32 { return i; }',
  'position_world_to_clip': 'fn position_world_to_clip(p: vec3<f32>) -> vec4<f32> { return vec4(p, 1.0); }',
  'alpha_discard': 'fn alpha_discard(flags: u32, cutoff: f32, c: vec4<f32>) -> vec4<f32> { return c; }',
  'Globals': 'struct Globals { time: f32, delta_time: f32, frame_count: u32 }',
});
known['globals'] = 'struct G_ { time: f32, delta_time: f32 } @group(0) @binding(11) var<uniform> globals: G_;';
known['view'] = 'struct V_ { world_position: vec3<f32>, lod_view_world_position: vec3<f32>, exposure: f32, clip_from_view: mat4x4<f32>, world_from_view: mat4x4<f32>, main_pass_viewport: vec4<f32>, viewport: vec4<f32> } @group(0) @binding(0) var<uniform> view: V_;'; delete known['view}'];
/** Whether an import line brings in a name; short names must stand alone, so that `view` is not found in `mesh_view_bindings`. */
const brings = (line, name) => new RegExp('(?<![\\w])' + name + '(?!\\w|::)').test(line) || (name.includes('::') || ['mesh_functions', 'forward_io', 'prepass::io'].includes(name)) && line.includes(name);
/** The engine's switches: keeps what follows @if(...) when it holds and drops it otherwise. */
function switched(src, on) {
  for (let at; (at = src.indexOf('@if(')) >= 0;) {
    let end = at + 3, deep = 0; do { if (src[end] === '(') deep++; if (src[end] === ')') deep--; end++ } while (deep);
    const holds = Function('return ' + src.slice(at + 3, end).replace(/\w+/g, n => on.includes(n)))(); if (holds) { src = src.slice(0, at) + src.slice(end); continue }
    let stop = end, braces = 0; const line = /^\s*import/.test(src.slice(end));
    for (; stop < src.length; stop++) { const c = src[stop]; if (c === '{') braces++; if (c === '}' && --braces === 0 && !line) break; if (c === ';' && !braces) break }
    src = src.slice(0, at) + src.slice(at, stop + 1).replace(/[^\n]/g, '') + src.slice(stop + 1);
  }
  return src;
}
http.createServer((q, r) => {
  const [name, pass] = decodeURIComponent(new URL(q.url, 'http://x').search.slice(1)).split('&'), file = path.resolve(root, name);
  const on = ['VERTEX_UVS_A', 'VERTEX_UVS_B', 'VERTEX_NORMALS', 'VERTEX_COLORS', 'VERTEX_OUTPUT_INSTANCE_INDEX', ...(pass ? ['PREPASS_PIPELINE', 'NORMAL_PREPASS_OR_DEFERRED_PREPASS', 'MOTION_VECTOR_PREPASS', 'UNCLIPPED_DEPTH_ORTHO_EMULATION'] : [])], used = new Set();
  if (!file.startsWith(path.join(root, 'assets')) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { r.writeHead(404); return r.end('no such shader'); }
  const src = switched(fs.readFileSync(file, 'utf8'), on).replace(/^\s*import .*?;/gms, m => (Object.keys(known).filter(k => brings(m, k) && !used.has(k) && used.add(k)).map(k => known[k]).join(' ')) + '\n'.repeat(m.split('\n').length - 1)).replaceAll('constants::MATERIAL_BIND_GROUP', '3').replaceAll('mesh_functions::', 'mesh_functions_');
  r.setHeader('content-type', 'text/html; charset=utf-8');
  r.end(`<!doctype html><title>Shader check</title><pre id=o>waiting</pre><script type=module>
const src = ${JSON.stringify(src).replace(/</g, '\\u003c')}, o = document.getElementById('o');
try { const d = await (await navigator.gpu.requestAdapter({ powerPreference: 'low-power' })).requestDevice(); const i = await d.createShaderModule({ code: src }).getCompilationInfo();
o.textContent = 'finished, messages: ' + i.messages.length + '\\n' + i.messages.map(m => m.type + ' line ' + m.lineNum + ':' + m.linePos + ' ' + m.message).join('\\n') } catch (e) { o.textContent = 'failed: ' + e }</script>`);
}).listen(5190, '127.0.0.1', () => console.log('ready'));
