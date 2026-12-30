//! Draw the converter's indexed GLBs. A fighter vertex has one rigid joint.
//! Stage nodes can share a mesh, rotate independently and carry morph targets.
use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec3};
use gltf::{animation::util::ReadOutputs, mesh::Mode};
use kumite_sdk::scene::{self, Filter, Surface, Vertex};

#[derive(Clone, Copy)]
pub struct Local {
    t: Vec3,
    r: Quat,
}

enum Keys {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Morph(Vec<f32>, usize),
}

struct Channel {
    node: usize,
    times: Vec<f32>,
    keys: Keys,
}

pub struct Clip {
    pub slot: u16,
    pub seconds: f32,
    channels: Vec<Channel>,
}

impl Clip {
    fn read(a: gltf::Animation, blob: &[u8], actor: bool) -> Result<Self> {
        let slot = if actor {
            a.name().and_then(|s| s.strip_prefix("motion_")).context("Missing motion number")?.parse()?
        } else {
            0
        };
        let mut seconds = 0f32;
        let mut channels = Vec::new();
        for c in a.channels() {
            let node = c.target().node().index();
            let read = c.reader(|_| Some(blob));
            let times: Vec<_> = read.read_inputs().context("Missing times")?.collect();
            seconds = seconds.max(*times.last().context("Empty channel")?);
            let n = times.len();
            let keys = match read.read_outputs().context("Missing keys")? {
                ReadOutputs::Translations(v) if v.len() == n => Keys::Translation(v.map(Vec3::from).collect()),
                ReadOutputs::Rotations(v) => {
                    let q: Vec<_> = v.into_f32().map(|r| Quat::from_array(r).normalize()).collect();
                    ensure!(q.len() == n, "Rotation count");
                    Keys::Rotation(q)
                }
                ReadOutputs::MorphTargetWeights(v) => {
                    let w: Vec<_> = v.into_f32().collect();
                    ensure!(!w.is_empty() && w.len().is_multiple_of(n), "Weight count");
                    let count = w.len() / n;
                    Keys::Morph(w, count)
                }
                _ => bail!("Unsupported channel"),
            };
            channels.push(Channel { node, times, keys });
        }
        Ok(Self { slot, seconds, channels })
    }

    fn sample(&self, time: f32, local: &mut [Local], weights: &mut [Vec<f32>]) {
        // Arena tracks use different sample rates. Constant rotations have one key.
        for Channel { node, times, keys } in &self.channels {
            let j = times.partition_point(|t| *t <= time).min(times.len() - 1);
            let i = j.saturating_sub(1);
            let f = if i == j { 0. } else { ((time - times[i]) / (times[j] - times[i])).clamp(0., 1.) };
            match keys {
                Keys::Translation(t) => local[*node].t = t[i].lerp(t[j], f),
                Keys::Rotation(q) => local[*node].r = q[i].lerp(q[j], f),
                Keys::Morph(w, n) => {
                    weights[*node].extend((0..*n).map(|k| w[i * n + k] * (1. - f) + w[j * n + k] * f));
                }
            }
        }
    }
}

struct Part {
    mesh: u32,
    node: usize,
    points: Vec<Vertex>,
    joints: Vec<usize>,
    morphs: Vec<Vec<Vec3>>,
    posed: Vec<Vertex>,
}

/// The bones of a model and its motions.
pub struct Bones {
    pub clips: Vec<Clip>,
    pub parents: Vec<Option<usize>>,
    rest: Vec<Local>,
    order: Vec<(usize, Option<usize>)>,
    /// Of each joint of the skin its node and what takes a vertex to it.
    pub skin: Vec<(usize, Mat4)>,
}

/// Each node before its parent moves it, and how much of each morph is seen.
type Pose = (Vec<Local>, Vec<Vec<f32>>);

impl Bones {
    pub fn read(glb: &gltf::Gltf, actor: bool) -> Result<Self> {
        let blob = glb.blob.as_deref().context("Missing GLB buffer")?;
        let mut skin = vec![];
        if let Some(s) = glb.skins().next() {
            let read = s.reader(|b| (b.index() == 0).then_some(blob));
            let matrices = read.read_inverse_bind_matrices().context("Missing bind matrices")?;
            skin = s.joints().zip(matrices).map(|(n, m)| (n.index(), Mat4::from_cols_array_2d(&m))).collect();
        }
        let mut parents = vec![None; glb.nodes().len()];
        let mut rest = vec![];
        for node in glb.nodes() {
            let (t, r, _) = node.transform().decomposed();
            rest.push(Local { t: t.into(), r: Quat::from_array(r) });
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }
        let mut order = vec![];
        let mut done = vec![false; parents.len()];
        while order.len() < parents.len() {
            let before = order.len();
            for (i, &parent) in parents.iter().enumerate() {
                if !done[i] && parent.is_none_or(|p| done[p]) {
                    order.push((i, parent));
                    done[i] = true;
                }
            }
            ensure!(order.len() > before, "Cycle in skeleton");
        }
        let clips = glb.animations().map(|a| Clip::read(a, blob, actor)).collect::<Result<_>>()?;
        Ok(Self { clips, parents, rest, order, skin })
    }
    pub fn still(&self) -> Pose {
        (self.rest.clone(), vec![vec![]; self.rest.len()])
    }
    /// Where a motion has them at a time; then the same of one it comes from, and how much of the new one is seen.
    pub fn blend(&self, motion: Option<usize>, time: f32, previous: Option<(usize, f32, f32)>) -> Result<Pose> {
        let (mut local, mut weights) = self.still();
        if let Some(i) = motion {
            self.clips.get(i).context("Unknown motion")?.sample(time, &mut local, &mut weights);
        }
        // Blend in local bone space so elbows and knees keep their length.
        // Only fighters transition between clips. Stage morphs use pose().
        if let Some((index, old_time, mix)) = previous {
            let mut from = self.rest.clone();
            self.clips.get(index).context("Unknown motion")?.sample(old_time, &mut from, &mut weights);
            for (a, b) in local.iter_mut().zip(from) {
                a.r = b.r.slerp(a.r, mix);
                a.t = b.t.lerp(a.t, mix);
            }
        }
        Ok((local, weights))
    }
    /// The same by the motions' numbers.
    pub fn play(&self, slot: u16, time: f32, previous: Option<crate::player::Before>) -> Result<Pose> {
        let find = |slot: u16| {
            self.clips.iter().position(|c| c.slot == slot).with_context(|| format!("Missing motion {slot}"))
        };
        let previous =
            previous.map(|(slot, time, mix)| Ok::<_, anyhow::Error>((find(slot)?, time, mix))).transpose()?;
        self.blend(Some(find(slot)?), time, previous)
    }
    /// A pose of a paired motion, `mix` of the way from one step to the next: a rotation and a place for each bone.
    pub fn throw(&self, poses: [&[[i16; 7]]; 2], mix: f32) -> Pose {
        let (mut local, weights) = self.still();
        let read = |[x, y, z, w, a, b, c]: [i16; 7]| {
            let turn = Quat::from_array([x, y, z, w].map(f32::from)).normalize();
            (turn, Vec3::from([a, b, c].map(f32::from)) * crate::rules::UNIT)
        };
        for ((&(node, _), &from), &to) in self.skin.iter().zip(poses[0]).zip(poses[1]) {
            let (a, b) = (read(from), read(to));
            local[node] = Local { r: a.0.slerp(b.0, mix), t: a.1.lerp(b.1, mix) };
        }
        (local, weights)
    }
    pub fn world(&self, placement: Mat4, local: &[Local]) -> Vec<Mat4> {
        let mut world = vec![Mat4::IDENTITY; local.len()];
        for &(i, parent) in &self.order {
            let n = local[i];
            world[i] = parent.map_or(placement, |p| world[p]) * Mat4::from_rotation_translation(n.r, n.t);
        }
        world
    }
}

pub struct Model {
    pub file: String,
    pub bones: Bones,
    pub standing_height: f32,
    portrait: bool,
    zones: Vec<usize>,
    materials: Vec<u32>,
    parts: Vec<Part>,
}

impl Drop for Model {
    fn drop(&mut self) {
        for p in &self.parts {
            scene::mesh(p.mesh, 0, Surface::Scenery, false, &[], &[]);
        }
        for &id in &self.materials {
            scene::material(id, [0; 2], Filter::Sharp, &[]);
        }
    }
}

// OpenKumite accepts triangles. Give arena 10's line grid a narrow, flat ribbon per line.
fn grid(points: &mut Vec<Vertex>, indices: &mut Vec<u32>) -> Result<()> {
    let source = std::mem::take(points);
    for pair in std::mem::take(indices).as_chunks::<2>().0 {
        let a = *source.get(pair[0] as usize).context("Grid start")?;
        let b = *source.get(pair[1] as usize).context("Grid end")?;
        let delta = Vec3::from(b.pos) - Vec3::from(a.pos);
        let side = delta.cross(Vec3::Y).normalize_or_zero() * 0.016;
        let first = points.len() as u32;
        for (v, t) in [(a, side), (a, -side), (b, side), (b, -side)] {
            points.push(Vertex { pos: (Vec3::from(v.pos) + t).into(), ..v });
        }
        indices.extend([0, 1, 2, 2, 1, 3].map(|i| first + i));
    }
    Ok(())
}

/// Triangles of one picture on one node.
pub struct Piece {
    pub node: usize,
    pub picture: Option<usize>,
    /// Seen through.
    pub clear: bool,
    pub points: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Of each vertex the joint of the skin, if there is one.
    pub joints: Vec<usize>,
    pub morphs: Vec<Vec<Vec3>>,
}

pub fn open(data: &[u8]) -> Result<gltf::Gltf> {
    Ok(gltf::Gltf::from_slice(data)?)
}
pub fn pictures(glb: &gltf::Gltf) -> Result<Vec<image::RgbaImage>> {
    let blob = glb.blob.as_deref().context("Missing GLB buffer")?;
    let read = |im: gltf::Image| {
        let gltf::image::Source::View { view, .. } = im.source() else { bail!("External image") };
        crate::png(blob.get(view.offset()..).and_then(|b| b.get(..view.length())).context("Texture range")?)
    };
    glb.images().map(read).collect()
}

pub fn pieces(glb: &gltf::Gltf, actor: bool) -> Result<Vec<Piece>> {
    let blob = glb.blob.as_deref().context("Missing GLB buffer")?;
    let buffer = |b: gltf::Buffer| (b.index() == 0).then_some(blob);
    let bones = glb.skins().next().map_or(0, |s| s.joints().len());
    let mut all = vec![];
    for node in glb.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        for prim in mesh.primitives() {
            let read = prim.reader(buffer);
            let mat = prim.material();
            let pbr = mat.pbr_metallic_roughness();
            let picture = pbr.base_color_texture().map(|v| v.texture().source().index());
            let factor = pbr.base_color_factor();
            let mut colors = read.read_colors(0).map(|c| c.into_rgba_f32());
            let mut normals = read.read_normals();
            let mut uv = read.read_tex_coords(0).map(|u| u.into_f32());
            let mut points = vec![];
            for pos in read.read_positions().context("Missing positions")? {
                let normal = normals.as_mut().and_then(Iterator::next).unwrap_or([0., 1., 0.]);
                let mut color = colors.as_mut().and_then(Iterator::next).unwrap_or([1.; 4]);
                for (c, scale) in color.iter_mut().zip(factor) {
                    *c *= scale;
                }
                for c in &mut color[..3] {
                    *c = c.powf(1. / 2.2);
                }
                let uv = uv.as_mut().and_then(Iterator::next).unwrap_or_default();
                points.push(Vertex {
                    pos,
                    uv,
                    color,
                    normal: [normal[0], normal[1], normal[2], 0.],
                    material: if actor { [0.16, 22., 0., 1.] } else { [0.; 4] },
                });
            }
            let mut indices: Vec<_> = read.read_indices().context("Missing indices")?.into_u32().collect();
            match prim.mode() {
                Mode::Lines if !actor => grid(&mut points, &mut indices)?,
                Mode::Triangles => {}
                _ => bail!("Unexpected primitive"),
            }
            let mut joints = vec![];
            if bones > 0 {
                let read = read.read_joints(0).context("Missing joint indices")?;
                joints = read.into_u16().map(|x| usize::from(x[0])).collect();
                ensure!(joints.len() == points.len() && joints.iter().all(|&i| i < bones), "Invalid skin");
            }
            let mut morphs = vec![];
            for (p, _, _) in read.read_morph_targets() {
                let deltas: Vec<_> = p.context("Missing morph deltas")?.map(Vec3::from).collect();
                ensure!(deltas.len() == points.len(), "Morph count");
                morphs.push(deltas);
            }
            let clear = mat.alpha_mode() == gltf::material::AlphaMode::Blend;
            all.push(Piece { node: node.index(), picture, clear, points, indices, joints, morphs });
        }
    }
    Ok(all)
}

impl Model {
    pub fn load(file: &str, slot: u32) -> Result<Self> {
        let glb = open(&crate::read(file)?).with_context(|| file.to_string())?;
        let actor = slot != 0;
        let skinned = glb.skins().next().is_some();
        ensure!(actor || !skinned, "Unexpected skin on arena");
        let mut model = Self {
            file: file.to_owned(),
            bones: Bones::read(&glb, actor)?,
            standing_height: 0.,
            portrait: actor && !skinned,
            zones: vec![],
            materials: vec![],
            parts: vec![],
        };
        let base = slot * 128;
        ensure!(glb.images().len() < 127 && glb.nodes().len() <= 128, "Oversize model");
        ensure!(scene::material(base, [1, 1], Filter::Sharp, &[255; 4]), "White texture");
        model.materials.push(base);
        for (i, png) in pictures(&glb)?.into_iter().enumerate() {
            let id = base + 1 + i as u32;
            ensure!(scene::material(id, [png.width(), png.height()], Filter::Sharp, &png), "Texture rejected");
            model.materials.push(id);
        }
        for Piece { node, picture, points, indices, joints, morphs, .. } in pieces(&glb, actor)? {
            ensure!(model.parts.len() < 128, "Too many primitives");
            let id = base + model.parts.len() as u32;
            let surface = if actor { Surface::Actor } else { Surface::Scenery };
            let material = model.materials[picture.map_or(0, |n| n + 1)];
            ensure!(scene::mesh(id, material, surface, true, &points, &indices), "Mesh rejected");
            model.parts.push(Part { mesh: id, node, posed: points.clone(), points, joints, morphs });
        }
        ensure!(!model.parts.is_empty(), "Empty model");
        // Frame a costume once from its neutral stance so the camera stays steady during a move.
        model.zones.resize(model.bones.skin.len(), 0);
        model.pose(Mat4::IDENTITY, skinned.then_some(0), 0.)?;
        if skinned {
            let top = model.parts.iter().flat_map(|p| &p.posed).map(|v| v.pos[1]).fold(0., f32::max);
            model.standing_height = top.max(2.2);
            // Partition rigid joints in neutral stance. Damage stays on that
            // joint as it moves, even on the non-humanoid rigs.
            let mut heights = vec![(0f32, 0u32); model.bones.skin.len()];
            for part in &model.parts {
                for (&joint, v) in part.joints.iter().zip(&part.posed) {
                    heights[joint].0 += v.pos[1];
                    heights[joint].1 += 1;
                }
            }
            model.zones = heights
                .into_iter()
                .map(|(sum, n)| {
                    let h = sum / n.max(1) as f32;
                    if h > 0.68 * top {
                        0
                    } else if h > 0.33 * top {
                        1
                    } else {
                        2
                    }
                })
                .collect();
        }
        Ok(model)
    }

    pub fn meshes(&self) -> impl Iterator<Item = u32> + '_ {
        self.parts.iter().map(|p| p.mesh)
    }

    pub fn pose(&mut self, placement: Mat4, motion: Option<usize>, time: f32) -> Result<()> {
        let pose = self.bones.blend(motion, time, None)?;
        self.put(placement, pose, [crate::player::ARMOR; 3])
    }
    /// A fighter's motion and the one before it, by their numbers.
    pub fn play(
        &mut self,
        placement: Mat4,
        slot: u16,
        time: f32,
        previous: Option<crate::player::Before>,
        armor: [u8; 3],
    ) -> Result<()> {
        let pose = self.bones.play(slot, time, previous).with_context(|| self.file.clone())?;
        self.put(placement, pose, armor)
    }
    pub fn throw(&mut self, placement: Mat4, poses: [&[[i16; 7]]; 2], mix: f32, armor: [u8; 3]) -> Result<()> {
        let pose = self.bones.throw(poses, mix);
        self.put(placement, pose, armor)
    }
    fn put(&mut self, placement: Mat4, (local, weights): Pose, armor: [u8; 3]) -> Result<()> {
        let world = self.bones.world(placement, &local);
        let skin: Vec<_> = self.bones.skin.iter().map(|(i, bind)| world[*i] * *bind).collect();
        for p in &mut self.parts {
            for (i, (v, out)) in p.points.iter().zip(&mut p.posed).enumerate() {
                let transform = if skin.is_empty() {
                    world[p.node]
                } else {
                    let joint = p.joints[i];
                    let integrity = armor[self.zones[joint]];
                    let exposure = if integrity == 0 {
                        0.43
                    } else {
                        0.8 + 0.2 * f32::from(integrity) / f32::from(crate::player::ARMOR)
                    };
                    out.material[0] = if integrity == 0 { 0.02 } else { v.material[0] };
                    out.material[3] = exposure;
                    skin[joint]
                };
                let mut pos = Vec3::from(v.pos);
                for (m, &w) in p.morphs.iter().zip(&weights[p.node]) {
                    pos += m[i] * w;
                }
                out.pos = transform.transform_point3(pos).into();
                // Some busts include a long rear assembly. Keep it behind the
                // central divider instead of letting it enter the other window.
                if self.portrait && out.pos[0] * placement.w_axis.x < 0. {
                    out.pos[0] = 0.;
                }
                let [x, y, z, _] = v.normal;
                out.normal = transform.transform_vector3(Vec3::new(x, y, z)).extend(0.).into();
            }
            ensure!(scene::mesh_move(p.mesh, &p.posed), "Cannot pose {}", self.file);
        }
        Ok(())
    }
}
