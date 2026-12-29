//! Draws the aircraft: takes the parts from `fgmodel`, gives them real surfaces, moves them every frame, and lets the pilot click them.
use bevy::{asset::RenderAssetUsages, camera::primitives::Aabb, light::NotShadowCaster, mesh::{Indices, PrimitiveTopology}, prelude::*, tasks::AsyncComputeTaskPool};
use common::*;
use fgmodel::Model;
use surface::{Look, Pictures, Surface};
use std::{collections::HashMap, sync::Arc};
use textures::{Kind, Picture, Textures};

mod clicks;
mod letters;
mod lights;
mod registration;
mod screens;
mod shade;
mod surface;
mod tape;
mod textures;

pub struct PlaneViewPlugin;
impl Plugin for PlaneViewPlugin {
    fn build(&self, app: &mut App) {
        screens::plug(app);
        app.add_plugins(MaterialPlugin::<Surface>::default()).insert_non_send(Hangar::default())
            .add_systems(Update, ((clicks::hands, clicks::notches).chain().run_if(common::replay::live).in_set(Frame::Input), follow.in_set(Frame::Camera), (load, registration::paint, screens::paint, animate, lights::shine, surface::wet).chain().in_set(Frame::View)));
    }
}

/// The aircraft being drawn, if there is one.
#[derive(Default)] pub struct Hangar(pub Option<Plane>);
impl Hangar {
    /// Everything that shows has its pictures.
    pub fn settled(&self) -> bool { self.0.as_ref().is_some_and(|p| p.shade.is_some() && p.waiting.is_empty() && p.textures.waiting().0 == 0) }
}
/// Everything of the aircraft hangs below this.
#[derive(Component)] pub struct Body;

pub struct Plane {
    pub model: Model, body: Entity, drawn: Vec<Option<Drawn>>, /// Parts that should show but whose pictures are still being read.
    waiting: Vec<usize>, /// Smallest and largest corner of each mesh.
    bounds: Vec<(Vec3, Vec3)>, textures: Textures, /// Surfaces that several parts share.
    shared: Vec<(fgmodel::Material, Look, Handle<Surface>)>, /// Known once the first pictures are in, because only they tell a window from a wall.
    shade: Option<shade::Grid>, /// By the name the model uses.
    fonts: HashMap<String, Arc<letters::Font>>, /// Parts that carry the registration, and the picture of it.
    plates: Vec<usize>, registration: Option<Picture>, screens: screens::Screens, /// Where everything was.
    tape: tape::Tape,
}
struct Drawn { entity: Entity, surface: Handle<Surface>, shared: bool, material: fgmodel::Material, uv: Mat3, /// The text on it now, for parts made of letters.
    letters: Option<(Handle<Mesh>, String)> }

impl Plane {
    fn new(model: Model, body: Entity, fonts: HashMap<String, Arc<letters::Font>>) -> Self {
        let bounds = model.meshes.iter().map(|m| m.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(Vec3::from(*p)), b.max(Vec3::from(*p))))).collect();
        let waiting = (0..model.parts.len()).filter(|&i| model.now[i].visible).collect(); let plates = (0..model.parts.len()).filter(|&i| model.parts[i].name.starts_with("Immat")).collect();
        Self { fonts, plates, registration: None, screens: default(), tape: default(), drawn: model.parts.iter().map(|_| None).collect(), waiting, bounds, textures: default(), shared: vec![], shade: None, body, model }
    }
    /// The camera in body axes.
    pub fn eye(&self, eye: &Eye, flight: &Flight) -> Vec3 { (flight.rot.inverse() * (eye.pos - flight.pos)).as_vec3() }
    /// Megabytes of pictures on the graphics card.
    pub fn picture_mb(&self) -> usize { self.textures.bytes / 1_000_000 }
    fn material(&self, i: usize) -> fgmodel::Material { self.model.now[i].material.clone().unwrap_or_else(|| self.model.parts[i].material.clone()) }
    /// `None` while any of them is still being read.
    fn pictures(&mut self, i: usize, m: &fgmodel::Material) -> Option<Pictures> {
        if self.plates.contains(&i) && self.registration.is_some() { return Some(Pictures { colour: self.registration.clone(), ..default() }) }
        if let Some(p) = self.screens.on(i) { return Some(Pictures { colour: Some(p.clone()), ..default() }) }
        let map = |name: &str| m.maps.iter().find(|x| x.0 == name).map(|x| x.1);
        let wanted = [(m.texture, Kind::Colour), (map("lightmap"), Kind::Colour), (map("normalmap"), Kind::Numbers)];
        // Ask for all of them before giving up on the first, so that they are read side by side.
        let [colour, lamps, relief] = wanted.map(|(t, kind)| match t { None => Ok(None), Some(t) => self.textures.get(&self.model.textures[t], kind) });
        Some(Pictures { colour: colour.ok()?, lamps: lamps.ok()?, relief: relief.ok()? })
    }
    fn look(&self, i: usize, m: &fgmodel::Material, p: &Pictures) -> Look {
        if self.plates.contains(&i) || self.screens.clear(i) { return Look::Clear }
        surface::look(m, &self.model.meshes[self.model.parts[i].mesh], self.model.now[i].uv, p.colour.as_ref().and_then(|c| c.alpha.as_deref())) }
    /// True if the pictures of this part have been asked for and are still being read.
    fn asked(&self, i: usize) -> bool { self.model.parts[i].text.is_none() && self.material(i).texture.is_some_and(|t| self.textures.coming(&self.model.textures[t])) }
    /// Draws a part made of letters.
    fn write(&mut self, i: usize, commands: &mut Commands, meshes: &mut Assets<Mesh>, surfaces: &mut Assets<Surface>) {
        let (part, now) = (&self.model.parts[i], &self.model.now[i]); let look = part.text.as_ref().unwrap();
        let Some(font) = self.fonts.get(&look.font) else { return };
        let m = fgmodel::Material { diffuse: look.colour, ..self.material(i) };
        let mut ink = surface::surface(&m, Mat3::IDENTITY, Look::Clear, &Pictures { colour: Some(Picture { image: font.image.clone(), alpha: None }), ..default() });
        // Letters lie flat on their screen.
        ink.base.depth_bias = 2.0;
        let (mesh, surface) = (meshes.add(font.mesh(&now.text, look)), surfaces.add(ink));
        let entity = commands.spawn((ChildOf(self.body), Mesh3d(mesh.clone()), MeshMaterial3d(surface.clone()), NotShadowCaster, bevy::camera::visibility::NoFrustumCulling, Transform::from_matrix(now.place.into()), Visibility::Inherited)).id();
        self.drawn[i] = Some(Drawn { entity, surface, shared: false, uv: now.uv, letters: Some((mesh, now.text.clone())), material: m });
    }
    /// Every picture is in: work out where the cabin is dark.
    fn build_shade(&mut self) {
        let shown: Vec<usize> = (0..self.model.parts.len()).filter(|&i| self.model.now[i].visible && self.model.parts[i].text.is_none()).collect();
        let solid: Vec<usize> = shown.into_iter().filter(|&i| { let m = self.material(i); !m.no_shadow && self.pictures(i, &m).is_some_and(|p| self.look(i, &m, &p) == Look::Solid) }).collect();
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for &i in &solid { let place = self.model.now[i].place; let (a, b) = self.bounds[self.model.parts[i].mesh]; for k in 0..8 { let p = place.transform_point3(Vec3::select(BVec3::new(k & 1 != 0, k & 2 != 0, k & 4 != 0), a, b)); low = low.min(p); high = high.max(p) } }
        let mut grid = shade::Grid::new(low.max(Vec3::splat(-12.0)), high.min(Vec3::splat(12.0)));
        for &i in &solid { grid.fill(&self.model.meshes[self.model.parts[i].mesh], self.model.now[i].place) }
        self.shade = Some(grid);
    }
}

fn load(aircraft: Option<NonSend<fgsys::Aircraft>>, mut hangar: NonSendMut<Hangar>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut glows: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, setup: Option<Res<common::Setup>>, mut notices: MessageWriter<Notice>) {
    let Some(aircraft) = aircraft else { if let Some(p) = hangar.0.take() { commands.entity(p.body).despawn() } return };
    // A freshly read aircraft comes with fresh properties, so a mark left there tells whether this one is already drawn.
    let mark = aircraft.props.node("/sim/altiport/drawn"); if mark.bool() { return }
    mark.set_bool(true);
    if let Some(p) = hangar.0.take() { commands.entity(p.body).despawn() }
    let started = std::time::Instant::now();
    match Model::load(&aircraft.props, &aircraft.paths, &aircraft.model()) {
        Ok(mut model) => {
            if let Some(s) = &setup { lights::dress(&mut model, &aircraft.props, &s.aircraft, aircraft.views()[0].eye.as_vec3()) }
            for p in &model.problems { warn!("model: {p}") }
            info!("aircraft model read in {:.1} s, {} parts", started.elapsed().as_secs_f32(), model.parts.len());
            let body = commands.spawn((Body, MapPos::default(), common::Steady, Visibility::Hidden)).id();
            lights::fit(&mut commands, body, &model, &mut meshes, &mut glows);
            let mut fonts = HashMap::new();
            for t in model.parts.iter().filter_map(|p| p.text.as_ref()) {
                if fonts.contains_key(&t.font) { continue }
                match aircraft.paths.find(&format!("Fonts/{}", t.font), None).ok_or("not found".to_string()).and_then(|f| letters::Font::load(&f, &mut images)) { Ok(f) => { fonts.insert(t.font.clone(), f); } Err(e) => warn!("font {}: {e}", t.font) }
            }
            hangar.0 = Some(Plane::new(model, body, fonts));
        }
        Err(e) => { error!("{e}"); notices.write(Notice(format!("The aircraft cannot be shown: {e}"))); }
    }
}

fn follow(hangar: NonSend<Hangar>, flight: Res<Flight>, stage: Res<State<Stage>>, mut bodies: Query<(&mut MapPos, &mut Transform, &mut Visibility), With<Body>>) {
    let Some(p) = &hangar.0 else { return };
    let Ok((mut at, mut t, mut seen)) = bodies.get_mut(p.body) else { return };
    at.0 = flight.pos; t.rotation = flight.rot.as_quat();
    seen.set_if_neq(if *stage.get() == Stage::Menu { Visibility::Hidden } else { Visibility::Visible });
}

fn animate(mut replay: ResMut<Replay>, mut hangar: NonSendMut<Hangar>, eye: Res<Eye>, flight: Res<Flight>, time: Res<Time>, paused: Res<Paused>, stage: Res<State<Stage>>, mut loading: ResMut<Loading>, mut commands: Commands, mut images: ResMut<Assets<Image>>, mut meshes: ResMut<Assets<Mesh>>, mut surfaces: ResMut<Assets<Surface>>,
    mut placed: Query<(&mut Transform, &mut Visibility), Without<Body>>) {
    let Some(plane) = &mut hangar.0 else { return };
    if *stage.get() == Stage::Menu { return }
    if replay.on { plane.tape.show(&replay, &mut plane.model) } else if !plane.tape.end(&mut plane.model) {
        plane.model.update(if paused.0 { 0.0 } else { time.delta_secs_f64() }, plane.eye(&eye, &flight));
        if !paused.0 && *stage.get() == Stage::Flying { plane.tape.note(&mut replay, &plane.model) }
    }
    let arrived = plane.textures.collect(&mut images);
    for k in 0..plane.model.changed.len() {
        let i = plane.model.changed[k]; let now = &plane.model.now[i];
        let Some(d) = &plane.drawn[i] else { if now.visible && !plane.waiting.contains(&i) { plane.waiting.push(i) } continue };
        // A part drawn this very frame has its entity only from the next one on, and starts out right.
        if let Ok((mut t, mut seen)) = placed.get_mut(d.entity) { t.set_if_neq(Transform::from_matrix(now.place.into())); seen.set_if_neq(if now.visible { Visibility::Inherited } else { Visibility::Hidden }); }
        if let (true, Some((mesh, old)), Some(look)) = (now.visible, &d.letters, &plane.model.parts[i].text) {
            if *old != now.text && let Some(font) = plane.fonts.get(&look.font) { let _ = meshes.insert(mesh, font.mesh(&now.text, look)); plane.drawn[i].as_mut().unwrap().letters.as_mut().unwrap().1 = plane.model.now[i].text.clone() }
        } else if now.visible && (now.uv != d.uv || now.material.as_ref().is_some_and(|m| *m != d.material)) { restyle(plane, i, &mut commands, &mut surfaces) }
    }
    if plane.shade.is_none() {
        // The first time, everything appears together.
        let mut ready = true;
        for i in plane.waiting.clone() { let m = plane.material(i); ready &= plane.pictures(i, &m).is_some() }
        let (left, all) = plane.textures.waiting();
        if *stage.get() == Stage::Loading { loading.report("aircraft", 0.6 + 0.39 * (1.0 - left as f32 / all.max(1) as f32), "Painting the aircraft") }
        if !ready { return }
        let started = std::time::Instant::now();
        plane.build_shade(); info!("cabin shade measured in {:.2} s", started.elapsed().as_secs_f32());
    } else if plane.waiting.is_empty() || !arrived && plane.waiting.iter().all(|&i| plane.asked(i)) { return }
    appear(plane, &mut commands, &mut meshes, &mut surfaces);
}
/// Draws the waiting parts whose pictures have come.
fn appear(plane: &mut Plane, commands: &mut Commands, meshes: &mut Assets<Mesh>, surfaces: &mut Assets<Surface>) {
    let mut ready = vec![];
    for i in std::mem::take(&mut plane.waiting) {
        if !plane.model.now[i].visible { continue }
        if plane.model.parts[i].text.is_some() { plane.write(i, commands, meshes, surfaces); continue }
        let m = plane.material(i);
        if plane.drawn[i].is_some() { restyle(plane, i, commands, surfaces); continue }
        match plane.pictures(i, &m) { Some(p) => ready.push((i, m, p)), None => plane.waiting.push(i) }
    }
    if ready.is_empty() { return }
    let grid = plane.shade.as_ref().unwrap(); let model = &plane.model;
    let jobs: Vec<_> = ready.iter().map(|(i, ..)| (&model.meshes[model.parts[*i].mesh], model.now[*i].place)).collect();
    let light = AsyncComputeTaskPool::get().scope(|s| for (mesh, place) in jobs { s.spawn(async move { grid.light(mesh, place) }) });
    for ((i, m, p), light) in ready.into_iter().zip(light) {
        let look = plane.look(i, &m, &p); let (part, now) = (&plane.model.parts[i], &plane.model.now[i]);
        let mesh = engine_mesh(&plane.model.meshes[part.mesh], light, p.relief.is_some()); let (low, high) = plane.bounds[part.mesh];
        let alone = part.live_material || now.uv != Mat3::IDENTITY;
        let found = if alone { None } else { plane.shared.iter().find(|s| s.1 == look && s.0 == m).map(|s| s.2.clone()) };
        let surface = found.unwrap_or_else(|| { let h = surfaces.add(surface::surface(&m, now.uv, look, &p)); if !alone { plane.shared.push((m.clone(), look, h.clone())) } h });
        let mut e = commands.spawn((ChildOf(plane.body), Mesh3d(meshes.add(mesh)), MeshMaterial3d(surface.clone()), mirrored(), Aabb::from_min_max(low, high), Transform::from_matrix(now.place.into()), Visibility::Inherited));
        if m.no_shadow || matches!(look, Look::Clear | Look::Glass | Look::Window) { e.insert(NotShadowCaster); }
        plane.drawn[i] = Some(Drawn { entity: e.id(), surface, shared: !alone, material: m, uv: now.uv, letters: None });
    }
}
/// A drawn part's surface changed: a lamp was dimmed, a drum turned, or the aircraft got other paint.
fn restyle(plane: &mut Plane, i: usize, commands: &mut Commands, surfaces: &mut Assets<Surface>) {
    let m = plane.material(i); let uv = plane.model.now[i].uv;
    // The old look stays until new pictures are in; `changed` may not name this part again by then, so it is kept on the list.
    let Some(p) = plane.pictures(i, &m) else { if !plane.waiting.contains(&i) { plane.waiting.push(i) } return };
    let look = plane.look(i, &m, &p); let new = surface::surface(&m, uv, look, &p); let d = plane.drawn[i].as_mut().unwrap();
    if d.shared { d.surface = surfaces.add(new); d.shared = false; commands.entity(d.entity).insert(MeshMaterial3d(d.surface.clone())); } else { let _ = surfaces.insert(&d.surface, new); }
    d.material = m; d.uv = uv;
}
fn engine_mesh(m: &fgmodel::Mesh, light: Vec<f32>, relief: bool) -> Mesh {
    let mut mesh = Mesh::new(if m.lines { PrimitiveTopology::LineList } else { PrimitiveTopology::TriangleList }, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.positions.clone()).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normals.clone()).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uvs.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, light.into_iter().map(|l| [l, 0.0]).collect::<Vec<_>>()).with_inserted_indices(Indices::U32(m.indices.clone()));
    if relief && !m.lines && let Err(e) = mesh.generate_tangents() { warn!("no relief on a part: {e}") }
    mesh
}
