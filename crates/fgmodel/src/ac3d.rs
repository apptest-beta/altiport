//! AC3D files, read the way FlightGear reads them: crease-angle smoothing per object, one mesh per material and sidedness.
//! Vertices come out in body axes (x = -ac.z, y = ac.y, z = ac.x) with `loc` and `rot` already applied.
use crate::Mesh;
use glam::{Mat3, Vec2, Vec3};
use std::{collections::HashMap, str::Lines};

pub struct AcMaterial { pub diffuse: Vec3, pub ambient: Vec3, pub emission: Vec3, pub specular: Vec3, pub shininess: f32, pub alpha: f32 }
/// The triangles (or lines) of one object that share a material.
pub struct Geom { pub mesh: Mesh, pub material: usize, pub two_sided: bool }
pub struct Object { pub name: String, pub texture: Option<String>, pub geoms: Vec<Geom>, pub kids: Vec<Object> }
pub struct Ac { pub materials: Vec<AcMaterial>, pub root: Object }

struct Surface { flags: u32, material: usize, refs: Vec<(usize, Vec2)> }

/// The next token of a line, which may be quoted.
fn token<'a>(s: &mut &'a str) -> &'a str {
    let t = s.trim_start();
    let (word, rest) = match t.strip_prefix('"') {
        Some(q) => q.split_once('"').unwrap_or((q, "")),
        None => t.split_once(char::is_whitespace).unwrap_or((t, "")),
    };
    *s = rest;
    word
}
fn number(s: &mut &str) -> f32 { token(s).parse().ok().filter(|v: &f32| v.is_finite()).unwrap_or(0.0) }
fn vector(s: &mut &str) -> Vec3 { Vec3::new(number(s), number(s), number(s)) }

pub fn parse(text: &str) -> Result<Ac, String> {
    let mut lines = text.lines();
    if !lines.next().is_some_and(|l| l.starts_with("AC3D")) { return Err("not an AC3D file".into()) }
    let (mut materials, mut roots) = (Vec::new(), Vec::new());
    while let Some(mut line) = lines.next() {
        match token(&mut line) {
            "MATERIAL" => {
                token(&mut line);
                let field = |line: &mut &str| { token(line); vector(line) };
                let (diffuse, ambient, emission, specular) = (field(&mut line), field(&mut line), field(&mut line), field(&mut line));
                token(&mut line);
                let shininess = number(&mut line);
                token(&mut line);
                materials.push(AcMaterial { diffuse, ambient, emission, specular, shininess, alpha: 1.0 - number(&mut line) });
            }
            "OBJECT" => roots.push(object(&mut lines, Mat3::IDENTITY, Vec3::ZERO)?),
            _ => {}
        }
    }
    if materials.is_empty() { materials.push(AcMaterial { diffuse: Vec3::ONE, ambient: Vec3::ONE, emission: Vec3::ZERO, specular: Vec3::ZERO, shininess: 0.0, alpha: 1.0 }) }
    let root = if roots.len() == 1 { roots.pop().unwrap() } else { Object { name: String::new(), texture: None, geoms: vec![], kids: roots } };
    Ok(Ac { materials, root })
}

/// Reads one object, up to and including its `kids` line and the children that follow.
fn object(lines: &mut Lines, parent_rot: Mat3, parent_loc: Vec3) -> Result<Object, String> {
    let (mut name, mut texture) = (String::new(), None);
    let (mut repeat, mut offset, mut crease) = (Vec2::ONE, Vec2::ZERO, 61.0f32);
    let (mut rot, mut loc) = (Mat3::IDENTITY, Vec3::ZERO);
    let (mut vertices, mut surfaces): (Vec<Vec3>, Vec<Surface>) = (vec![], vec![]);
    while let Some(mut line) = lines.next() {
        match token(&mut line) {
            "name" => name = token(&mut line).to_string(),
            "texture" => texture = Some(token(&mut line).to_string()),
            "texrep" => repeat = Vec2::new(number(&mut line), number(&mut line)),
            "texoff" => offset = Vec2::new(number(&mut line), number(&mut line)),
            "crease" => crease = number(&mut line),
            "loc" => loc = vector(&mut line),
            "rot" => rot = Mat3::from_cols(vector(&mut line), vector(&mut line), vector(&mut line)),
            "data" => {
                let mut left = number(&mut line) as usize;
                while left > 0 { let Some(l) = lines.next() else { break }; left = left.saturating_sub(l.len() + 1); }
            }
            "numvert" => {
                let count = number(&mut line) as usize;
                let (r, t) = (parent_rot * rot, parent_rot * loc + parent_loc);
                for _ in 0..count {
                    let mut l = lines.find(|l| !l.trim().is_empty()).ok_or("file ends among the vertices")?;
                    let v = r * vector(&mut l) + t;
                    vertices.push(Vec3::new(-v.z, v.y, v.x));
                }
            }
            "numsurf" => {
                let count = number(&mut line) as usize;
                for _ in 0..count {
                    let (mut flags, mut material, mut refs) = (0, 0, vec![]);
                    while let Some(mut l) = lines.next() {
                        match token(&mut l) {
                            "SURF" => { let f = token(&mut l); flags = u32::from_str_radix(f.trim_start_matches("0x").trim_start_matches("0X"), 16).unwrap_or(0) }
                            "mat" => material = number(&mut l) as usize,
                            "refs" => {
                                for _ in 0..number(&mut l) as usize {
                                    let mut r = lines.find(|l| !l.trim().is_empty()).ok_or("file ends among the surfaces")?;
                                    let i = token(&mut r).parse::<usize>().map_err(|_| "bad vertex reference")?;
                                    let uv = offset + Vec2::new(number(&mut r), number(&mut r)) * repeat;
                                    if i >= vertices.len() { return Err(format!("object '{name}' refers to a vertex it does not have")) }
                                    refs.push((i, Vec2::new(uv.x, 1.0 - uv.y)));
                                }
                                break;
                            }
                            _ => {}
                        }
                    }
                    surfaces.push(Surface { flags, material, refs });
                }
            }
            "kids" => {
                let count = number(&mut line) as usize;
                let (r, t) = (parent_rot * rot, parent_rot * loc + parent_loc);
                let mut kids = Vec::with_capacity(count.min(4096));
                // Some published files stop short; what is there is still worth showing.
                while kids.len() < count && lines.by_ref().any(|mut l| token(&mut l) == "OBJECT") { kids.push(object(lines, r, t)?) }
                return Ok(Object { geoms: meshes(&vertices, &surfaces, crease), name, texture, kids });
            }
            _ => {}
        }
    }
    Ok(Object { geoms: meshes(&vertices, &surfaces, crease), name, texture, kids: vec![] })
}

/// Area-weighted normal of a polygon (twice its area long).
fn face_normal(v: &[Vec3], refs: &[(usize, Vec2)]) -> Vec3 {
    let Some(&(first, _)) = refs.first() else { return Vec3::ZERO };
    (2..refs.len()).map(|i| (v[refs[i - 1].0] - v[first]).cross(v[refs[i].0] - v[first])).sum()
}

/// Per corner normals. Faces round a vertex are grouped while they stay within the crease angle of one another.
fn corner_normals(vertices: &[Vec3], surfaces: &[Surface], crease: f32) -> Vec<Vec<Vec3>> {
    let faces: Vec<Vec3> = surfaces.iter().map(|s| face_normal(vertices, &s.refs)).collect();
    let mut at: Vec<Vec<(usize, usize)>> = vec![vec![]; vertices.len()];
    let mut out: Vec<Vec<Vec3>> = surfaces.iter().zip(&faces).map(|(s, n)| vec![n.normalize_or(Vec3::Y); s.refs.len()]).collect();
    for (f, s) in surfaces.iter().enumerate() {
        if s.flags & 0x0f == 0 && s.flags & 0x10 != 0 { for (c, r) in s.refs.iter().enumerate() { at[r.0].push((f, c)) } }
    }
    let limit = if crease <= 0.0 { 1.0 } else if crease >= 180.0 { -1.0 } else { crease.to_radians().cos() };
    for corners in &at {
        let mut group = vec![usize::MAX; corners.len()];
        for start in 0..corners.len() {
            if group[start] != usize::MAX { continue }
            group[start] = start;
            let mut todo = vec![start];
            while let Some(a) = todo.pop() {
                let na = faces[corners[a].0];
                for b in 0..corners.len() {
                    let nb = faces[corners[b].0];
                    if group[b] == usize::MAX && limit * na.length() * nb.length() <= na.dot(nb) { group[b] = start; todo.push(b) }
                }
            }
            let sum: Vec3 = (0..corners.len()).filter(|&i| group[i] == start).map(|i| faces[corners[i].0]).sum();
            for i in 0..corners.len() {
                if group[i] == start { let (f, c) = corners[i]; if let Some(n) = sum.try_normalize() { out[f][c] = n } }
            }
        }
    }
    out
}

/// Cuts a polygon into triangles by clipping ears, so concave faces come out right.
pub fn triangulate(points: &[Vec3], normal: Vec3) -> Vec<[usize; 3]> {
    let n = points.len();
    if n == 3 { return vec![[0, 1, 2]] }
    // Flatten along the axis the face looks down most, keeping it counter-clockwise.
    let a = normal.abs();
    let flat: Vec<Vec2> = points.iter().map(|p| {
        let (u, v, w) = if a.x >= a.y && a.x >= a.z { (p.y, p.z, normal.x) } else if a.y >= a.z { (p.z, p.x, normal.y) } else { (p.x, p.y, normal.z) };
        if w < 0.0 { Vec2::new(v, u) } else { Vec2::new(u, v) }
    }).collect();
    let turn = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a);
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    while left.len() > 3 {
        let m = left.len();
        let ear = (0..m).find(|&i| {
            let (p, q, r) = (flat[left[(i + m - 1) % m]], flat[left[i]], flat[left[(i + 1) % m]]);
            turn(p, q, r) > 0.0 && !left.iter().any(|&k| { let x = flat[k]; x != p && x != q && x != r && turn(p, q, x) >= 0.0 && turn(q, r, x) >= 0.0 && turn(r, p, x) >= 0.0 })
        });
        // A face that crosses itself has no ear left; take any corner so it still closes.
        let i = ear.unwrap_or(0);
        out.push([left[(i + m - 1) % m], left[i], left[(i + 1) % m]]);
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

fn meshes(vertices: &[Vec3], surfaces: &[Surface], crease: f32) -> Vec<Geom> {
    let normals = corner_normals(vertices, surfaces, crease);
    let mut geoms: Vec<Geom> = vec![];
    let mut seen: Vec<HashMap<[u32; 8], u32>> = vec![];
    for (surface, normals) in surfaces.iter().zip(&normals) {
        let lines = surface.flags & 0x0f != 0;
        let two_sided = surface.flags & 0x20 != 0;
        if surface.refs.len() < if lines { 2 } else { 3 } { continue }
        let at = geoms.iter().position(|g| g.material == surface.material && g.mesh.lines == lines && g.two_sided == two_sided).unwrap_or_else(|| {
            geoms.push(Geom { mesh: Mesh { lines, ..Default::default() }, material: surface.material, two_sided });
            seen.push(HashMap::new());
            geoms.len() - 1
        });
        let mesh = &mut geoms[at].mesh;
        let corner: Vec<u32> = surface.refs.iter().zip(normals).map(|(&(v, uv), n)| {
            let p = vertices[v];
            let key = [p.x, p.y, p.z, n.x, n.y, n.z, uv.x, uv.y].map(f32::to_bits);
            *seen[at].entry(key).or_insert_with(|| {
                mesh.positions.push(p.to_array());
                mesh.normals.push(n.to_array());
                mesh.uvs.push(uv.to_array());
                mesh.positions.len() as u32 - 1
            })
        }).collect();
        if lines {
            for w in corner.windows(2) { mesh.indices.extend([w[0], w[1]]) }
            if surface.flags & 0x0f == 1 { mesh.indices.extend([corner[corner.len() - 1], corner[0]]) }
        } else {
            let points: Vec<Vec3> = surface.refs.iter().map(|r| vertices[r.0]).collect();
            for t in triangulate(&points, face_normal(vertices, &surface.refs)) { mesh.indices.extend(t.map(|i| corner[i])) }
        }
    }
    geoms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concave_face_keeps_its_area() {
        // An L shape: a plain fan from the first corner would spill outside it.
        let p = [(2.0, 0.0), (2.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0), (0.0, 0.0)].map(|(x, y)| Vec3::new(x, y, 0.0));
        let area: f32 = triangulate(&p, Vec3::Z).iter().map(|t| (p[t[1]] - p[t[0]]).cross(p[t[2]] - p[t[0]]).z / 2.0).inspect(|a| assert!(*a >= 0.0)).sum();
        assert!((area - 3.0).abs() < 1e-5, "{area}");
    }

    #[test]
    fn crease_and_axes() {
        // Two faces at right angles sharing an edge, smoothed only when the crease angle allows it.
        let file = |crease| format!("AC3Db\nMATERIAL \"m\" rgb 1 1 1  amb 1 1 1  emis 0 0 0  spec 0 0 0  shi 10  trans 0.25\nOBJECT world\nkids 1\nOBJECT poly\nname \"a b\"\ncrease {crease}\nloc 1 2 3\nnumvert 4\n0 0 0\n1 0 0\n0 1 0\n0 0 1\nnumsurf 2\nSURF 0x10\nmat 0\nrefs 3\n0 0 0\n1 1 0\n2 0 1\nSURF 0x10\nmat 0\nrefs 3\n0 0 0\n3 1 0\n1 0 1\nkids 0\n");
        let sharp = parse(&file(45)).unwrap();
        let soft = parse(&file(100)).unwrap();
        let o = &sharp.root.kids[0];
        assert_eq!(o.name, "a b");
        assert_eq!(o.geoms[0].mesh.positions[0], [-3.0, 2.0, 1.0]);
        assert_eq!(o.geoms[0].mesh.uvs[0], [0.0, 1.0]);
        assert_eq!((o.geoms[0].mesh.positions.len(), soft.root.kids[0].geoms[0].mesh.positions.len()), (6, 5));
        assert_eq!(sharp.materials[0].alpha, 0.75);
    }
}
