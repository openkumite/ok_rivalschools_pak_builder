//! The 3D picture: the arena and the fighters, posed as the fight says.
use crate::data::{Catalog, Kit, Pose, Swung, BONES, TRAVEL};
use crate::fight::{place, Act, Fight};
use anyhow::{anyhow, ensure, Context, Result};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::{self as glb, ModelData};
use kumite_sdk::scene::{self, Filter, Light, Scene, Shadow, Surface, Vertex};
use kumite_sdk::{self as sdk};
use std::rc::Rc;

/// The numbers of the arena's meshes and textures; those of the fighters' come after them.
const ARENA: u32 = 0;
const ACTORS: u32 = 16;
const FOV: f32 = 0.6;

pub fn image(id: u32, path: &str) -> Result<[u32; 2]> {
    let data = sdk::file(path).with_context(|| format!("no {path}"))?;
    let png = image::load_from_memory_with_format(&data, image::ImageFormat::Png)?.into_rgba8();
    let size = [png.width(), png.height()];
    ensure!(sdk::texture(id, size, true, &png), "{path} cannot be shown");
    Ok(size)
}

/// A fighter's model on the graphics card.
struct Actor {
    kit: Rc<Kit>,
    id: u32,
    vertices: Vec<Vertex>,
    /// The nodes that move each vertex: the node a rigid part hangs on.
    nodes: Vec<Option<usize>>,
    rest: Vec<Mat4>,
    /// Its hair and clothes, the thigh that lifts each, and the tick they have come to.
    swung: Vec<(Swung, Option<usize>)>,
    tick: u32,
}

impl Actor {
    fn new(kit: Rc<Kit>, id: u32) -> Result<Self> {
        let m = &kit.model;
        let skin = m.prims.first().and_then(|p| p.texture).and_then(|t| m.images.get(t)).context("no clothes")?;
        ensure!(scene::material(id, [skin.width, skin.height], Filter::Sharp, &skin.rgba), "clothes refused");
        // (no highlight; its exponent is not 0, as some screens' 0 to the power of 0 is black)
        let vertex = |v: &glb::Vertex| Vertex { pos: v.pos, uv: v.uv, color: v.color, material: [0., 1., 0., 1.], normal: [v.normal[0], v.normal[1], v.normal[2], 0.] };
        let vertices: Vec<_> = m.vertices.iter().map(vertex).collect();
        let mut nodes = vec![None; vertices.len()];
        for p in &m.prims {
            let soft = m.nodes.get(p.node as usize).is_none_or(|n| n.name == "soft");
            let range = p.first_index as usize..(p.first_index + p.count) as usize;
            for &i in m.indices.get(range).context("a broken mesh")? {
                *nodes.get_mut(i as usize).context("a broken mesh")? = (!soft).then_some(p.node as usize);
            }
        }
        let bones = m.joints.len();
        ensure!(nodes.iter().zip(&m.vertices).all(|(n, v)| n.is_some() || v.joints.iter().all(|&j| (j as usize) < bones)), "a broken skin");
        ensure!(scene::mesh(id, id, Surface::Actor, true, &vertices, &m.indices), "a fighter refused");
        let rest = glb::rest_globals(&m.nodes).iter().map(Mat4::inverse).collect();
        let named = |name: &str| m.nodes.iter().position(|n| n.name == name);
        let swung = kit.swings.iter().map(|(i, s)| (Swung::new(m.nodes[*i].r), s.thigh().and_then(named))).collect();
        Ok(Self { id, vertices, nodes, rest, swung, tick: 0, kit })
    }

    /// The turns of what swings, after the ticks since the last picture.
    fn swing(&mut self, at: Mat4, pose: &mut Pose, tick: u32) {
        let steps = tick.saturating_sub(self.tick).min(4);
        self.tick = tick;
        let mut now = self.kit.nodes(pose);
        for n in 0..self.swung.len() {
            let (i, swing) = &self.kit.swings[n];
            let held = swing.straight && n > 0 && self.swung[n - 1].0.lowest;
            let (s, thigh) = &mut self.swung[n];
            let Some(parent) = self.kit.model.nodes[*i].parent else { continue };
            // (the thigh's turn about its x, the first of its three)
            let leg = thigh.map(|t| Mat3::from_quat(pose[t].1).z_axis).map(|z| (-z.y).atan2(z.z));
            let on = at * now[parent];
            for _ in 0..steps {
                pose[*i].1 = swing.step(s, &on, pose[*i].0, leg, held);
            }
            if steps == 0 {
                pose[*i].1 = Quat::from_rotation_y(s.at.y) * Quat::from_rotation_x(s.at.x);
            }
            now[*i] = now[parent] * Mat4::from_rotation_translation(pose[*i].1, pose[*i].0);
        }
    }

    fn pose(&mut self, pos: Vec3, face: Vec2, pose: &Pose, models: &[[usize; 2]], tick: u32) -> Result<()> {
        let at = place(pos, face);
        let mut pose = pose.clone();
        self.swing(at, &mut pose, tick);
        let m = &self.kit.model;
        let mut now: Vec<_> = self.kit.nodes(&pose).into_iter().map(|n| at * n).collect();
        // what is not worn now shrinks to a point; (no bone hangs on another one's model)
        let hidden = self.kit.extras.iter().filter(|e| models.iter().all(|m| m[0] != **e)).chain(models.iter().map(|m| &m[1]));
        let hidden: Vec<_> = hidden.copied().collect();
        let skin: Vec<_> = m.joints.iter().zip(&m.inverse_bind).map(|(&j, b)| now[j] * *b).collect();
        for i in hidden {
            now[i] *= Mat4::from_scale(Vec3::ZERO);
        }
        let rigid: Vec<_> = now.iter().zip(&self.rest).map(|(n, r)| *n * *r).collect();
        for ((v, node), out) in m.vertices.iter().zip(&self.nodes).zip(&mut self.vertices) {
            let by = match node {
                Some(n) => rigid[*n],
                None => {
                    let part = |i: usize| skin[v.joints[i] as usize] * v.weights[i];
                    part(0) + part(1) + part(2) + part(3)
                }
            };
            out.pos = by.transform_point3(v.pos.into()).into();
            out.normal = by.transform_vector3(v.normal.into()).normalize_or_zero().extend(0.).into();
        }
        ensure!(scene::mesh_move(self.id, &self.vertices), "a fighter that cannot move");
        Ok(())
    }
}
impl Drop for Actor {
    fn drop(&mut self) {
        scene::mesh(self.id, 0, Surface::Scenery, false, &[], &[]);
        scene::material(self.id, [0, 0], Filter::Sharp, &[]);
    }
}

#[derive(Default)]
pub struct View {
    arena: Option<(usize, Vec<u32>)>,
    actors: [Option<Actor>; 4],
}

impl View {
    fn arena(&mut self, catalog: &Catalog, n: usize) -> Result<()> {
        if self.arena.as_ref().is_some_and(|a| a.0 == n) {
            return Ok(());
        }
        for id in self.arena.take().map_or(vec![], |a| a.1) {
            scene::mesh(id, 0, Surface::Scenery, false, &[], &[]);
            scene::material(id, [0, 0], Filter::Sharp, &[]);
        }
        let file = &catalog.arenas[n].file;
        let bytes = sdk::file(&format!("assets/{file}")).with_context(|| format!("no {file}"))?;
        let m = ModelData::from_glb(&bytes).map_err(|e| anyhow!("{file}: {e}"))?;
        ensure!(m.prims.len() < ACTORS as usize, "{file} has too many parts");
        let mut meshes = vec![];
        for (i, p) in m.prims.iter().enumerate() {
            let id = ARENA + i as u32;
            let t = p.texture.and_then(|t| m.images.get(t)).context("an arena without a texture")?;
            ensure!(scene::material(id, [t.width, t.height], Filter::Smooth, &t.rgba), "{file} refused");
            let range = p.first_index as usize..(p.first_index + p.count) as usize;
            let indices = m.indices.get(range).context("a broken mesh")?;
            // (the illusory space is only lights in the dark)
            let lights = m.prim_node(p) == "sprites";
            let vertex = |v: &glb::Vertex| Vertex { pos: v.pos, uv: v.uv, color: v.color, material: if lights { [1., 1., 1., 1.] } else { [0.; 4] }, normal: [0., 1., 0., 0.] };
            let vertices: Vec<_> = m.vertices.iter().map(vertex).collect();
            let surface = if lights { Surface::Additive } else { Surface::Scenery };
            ensure!(scene::mesh(id, id, surface, false, &vertices, indices), "{file} refused");
            meshes.push(id);
        }
        self.arena = Some((n, meshes));
        Ok(())
    }

    fn actor(&mut self, slot: usize, kit: &Rc<Kit>) -> Result<&mut Actor> {
        let entry = &mut self.actors[slot];
        if !entry.as_ref().is_some_and(|a| Rc::ptr_eq(&a.kit, kit)) {
            *entry = None;
            *entry = Some(Actor::new(kit.clone(), ACTORS + slot as u32)?);
        }
        entry.as_mut().context("no fighter")
    }

    fn show(&self, eye: Vec3, aim: Vec3, around: [Vec3; 2], shown: &[usize], tick: u32) -> Scene {
        let mut s = Scene::new(eye.into(), aim.into(), FOV);
        s.background = Some([6, 6, 16]);
        s.tick = tick;
        s.ambient = [0.72; 3];
        let toward = [0.35, 0.85, 0.4];
        s.lights[0] = Light { toward, color: [0.42, 0.4, 0.36] };
        let dark = self.arena.as_ref().is_some_and(|a| a.1.len() < 2);
        if !dark {
            s.shadow = Some(Shadow { toward, floor: 0., alpha: 0.5, around: around.map(|p| p.to_array()) });
        }
        if let Some((_, meshes)) = &self.arena {
            s.meshes.extend(meshes);
        }
        s.meshes.extend(shown.iter().map(|&n| ACTORS + n as u32));
        scene::show(Some(s.clone()));
        s
    }

    pub fn battle(&mut self, catalog: &Catalog, arena: usize, f: &Fight, aspect: f32) -> Result<Scene> {
        self.arena(catalog, arena)?;
        let mut shown = vec![];
        let mut high = 0f32;
        for (i, p) in f.fighters.iter().enumerate() {
            self.actor(i, &p.kit)?.pose(p.pos, p.face, &p.pose, p.models(), f.ticks)?;
            shown.push(i);
            high = high.max(p.bones()[0].y - 1.);
            if let Some(h) = &p.helper {
                self.actor(2 + i, &h.kit)?.pose(h.pos, h.face, &h.pose, h.models(), f.ticks)?;
                shown.push(2 + i);
            }
        }
        let [a, b] = [0, 1].map(|i| f.fighters[i].pos);
        let gap = Vec2::new(a.x - b.x, a.z - b.z).length();
        let mid = (a + b) * 0.5;
        // wide enough for both, and for the one in the air
        let far = ((gap + 1.7) / (2. * (FOV * 0.5).tan() * aspect.max(0.6))).max(3.9 + high * 0.9);
        let away = Vec3::new(-f.right.y, 0., f.right.x);
        let team = f.fighters.iter().any(|p| p.act == Act::Team && p.helper.is_some());
        let far = if team { far.max(5.) } else { far };
        let aim = Vec3::new(mid.x, 1.06 + high * 0.5, mid.z);
        let eye = aim + away * far + Vec3::Y * (0.12 + far * 0.03);
        Ok(self.show(eye, aim, [a, b], &shown, f.ticks))
    }

    /// The arena alone, or a fighter in it.
    pub fn preview(&mut self, catalog: &Catalog, arena: usize, tick: u32) -> Result<()> {
        self.arena(catalog, arena)?;
        let turn = Vec2::from_angle(tick as f32 * 0.004);
        let aim = Vec3::new(0., 2., 0.);
        self.show(aim + Vec3::new(turn.x, 0.02, turn.y) * 6., aim, [Vec3::ZERO; 2], &[], tick);
        Ok(())
    }
}

/// Only the nodes of a skeleton move a fighter.
const _: () = assert!(TRAVEL < BONES);
