//! Draw the converter's indexed GLBs. A fighter vertex has one rigid joint.
//! Stage nodes can share a mesh, rotate independently and carry morph targets.
use crate::gear::{self, Worn};
use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Whole,
    /// What is under the units.
    Bare,
    /// A unit in the air.
    Loose,
    /// What swings on the body, its node being the link.
    Gear,
}

/// What lights the vertices of an arena's part besides its own colours.
#[derive(Clone, Copy, PartialEq)]
enum Shade {
    None,
    /// The light from above.
    Lit,
    /// The floor of arena 3.
    Floor,
    /// Its clouds, brighter when it lightens.
    Cloud,
}
/// The light of an arena: from anywhere and from above, and the factors of the floor and the clouds.
#[derive(Clone, Copy, Default)]
pub struct Mood {
    pub all: Vec3,
    pub above: Vec3,
    pub floor: Vec3,
    pub cloud: f32,
}
/// The light of the blade's outside stays behind it for some steps, each time weaker.
struct Ghost {
    part: usize,
    meshes: Vec<u32>,
    past: Vec<Vec<Vertex>>,
    step: u32,
}
/// The light comes from above and a little from where the fight is seen.
const LIGHT: Vec3 = Vec3::new(0., 0.9, 0.436);
const FADE: [f32; 4] = [0.81, 0.61, 0.42, 0.22];

struct Part {
    layer: Layer,
    shade: Shade,
    /// The backdrop, which no camera comes nearer to.
    sky: bool,
    single: bool,
    seen: bool,
    /// Seen through.
    clear: bool,
    /// In the shadow.
    cast: bool,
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
    /// The creature beside the second ring.
    flyer: Option<usize>,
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
        let flyer = glb.nodes().find(|n| n.name() == Some("flyer")).map(|n| n.index());
        Ok(Self { clips, parents, rest, flyer, order, skin })
    }
    pub fn fly(&mut self, place: Vec3) {
        if let Some(i) = self.flyer {
            self.rest[i].t = place;
        }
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

/// Lights that run along a line: each colour of the picture is one of them, and only one is lit.
struct Running {
    material: u32,
    picture: image::RgbaImage,
    order: &'static [[u8; 3]],
    color: [u8; 3],
    /// Ticks for each.
    pace: u32,
    lit: usize,
    /// What wears the picture: a mesh keeps the one it was made with, so it is made again.
    meshes: Vec<(u32, Surface, Vec<Vertex>, Vec<u32>)>,
}
const WIRES: [[u8; 3]; 15] = [
    [255, 255, 255],
    [0, 0, 255],
    [0, 255, 0],
    [0, 255, 255],
    [255, 0, 0],
    [255, 0, 255],
    [255, 255, 0],
    [0, 255, 0],
    [247, 247, 247],
    [0, 0, 247],
    [0, 247, 0],
    [0, 247, 247],
    [247, 0, 0],
    [247, 0, 247],
    [247, 247, 0],
];
const BOLTS: [[u8; 3]; 15] = [
    [255, 0, 0],
    [0, 0, 255],
    [247, 255, 0],
    [0, 255, 0],
    [255, 0, 255],
    [0, 255, 255],
    [255, 132, 0],
    [0, 132, 255],
    [132, 255, 0],
    [132, 0, 255],
    [255, 0, 132],
    [0, 255, 132],
    [82, 82, 82],
    [198, 198, 198],
    [255, 255, 255],
];
/// How far each step dims the green of the third arena's doors.
const DIM: [f32; 8] = [0.41, 0.09, 0., 0.09, 0.45, 0.7, 0.95, 1.];
/// The pyramids of a door, whose three rows follow each other.
fn door_at(picture: &image::RgbaImage, step: usize) -> image::RgbaImage {
    let mut im = picture.clone();
    for (_, y, p) in im.enumerate_pixels_mut().filter(|(x, y, _)| (136..248).contains(x) && (8..128).contains(y)) {
        let row = y as usize / 8 % 3;
        // The last row's own colours are darker than what is seen.
        let more = if row == 0 { Vec3::new(1.15, 1.15, 1.27) } else { Vec3::ONE };
        let light = more * Vec3::ONE.lerp(Vec3::new(0.45, 0.56, 0.32), DIM[(step + (row + 2) % 3) % 8]);
        for k in 0..3 {
            p[k] = (f32::from(p[k]) * light[k]) as u8;
        }
    }
    im
}
/// The colours that run through XTAL's brain, and its picture's specks in the order they follow each other.
const RING: [[u8; 3]; 6] = [[232, 32, 12], [148, 94, 12], [94, 142, 0], [47, 255, 85], [94, 142, 0], [148, 94, 12]];
const SPECKS: [[u8; 3]; 6] = [[255, 255, 0], [255, 123, 0], [255, 0, 0], [255, 0, 255], [0, 0, 255], [0, 255, 0]];
fn brain_at(picture: &image::RgbaImage, step: usize) -> image::RgbaImage {
    let mut im = picture.clone();
    for p in im.pixels_mut() {
        if let Some(n) = SPECKS.iter().position(|c| p.0[..3] == *c) {
            p.0[..3].copy_from_slice(&RING[(step + 6 - n) % 6]);
        }
    }
    im
}
fn running(file: &str, name: &str, material: u32, picture: &image::RgbaImage) -> Option<Running> {
    let (order, color, pace) = if file.ends_with("arena_04.glb") && name.ends_with("clut79c0") {
        (&WIRES[..], [176, 84, 24], 6)
    } else if file.ends_with("arena_08.glb") && name.ends_with("clut7a03") {
        (&BOLTS[..], [206, 226, 255], 2)
    } else if file.ends_with("arena_03.glb") && name.ends_with("clut7a41") {
        // Of its steps only the number counts: `door_at` has the colours.
        (&[[0; 3]; 8][..], [0; 3], 6)
    } else if file.ends_with("xtal_1.glb") && name.ends_with("clut7800") {
        (&RING[..], [0; 3], 8)
    } else if file.ends_with("arena_01.glb") && name.ends_with("clut7980") {
        return Some(Running {
            material,
            picture: picture.clone(),
            order: &[],
            color: [0; 3],
            pace: 1,
            lit: 0,
            meshes: vec![],
        });
    } else {
        return None;
    };
    Some(Running { material, picture: picture.clone(), order, color, pace, lit: usize::MAX, meshes: vec![] })
}

/// The colors of the lamps in the first arena's floor, and what they are at night, when the rest goes dark.
const LAMPS: [([u8; 3], [u8; 3]); 4] = [
    ([132, 140, 140], [225, 240, 240]),
    ([132, 140, 148], [205, 228, 228]),
    ([132, 148, 132], [165, 195, 195]),
    ([123, 140, 148], [120, 145, 148]),
];

/// Where the light of the tenth arena's tiles comes from (measured in the running game).
const LAMP: Vec3 = Vec3::new(-0.356, 0.814, 0.458);
/// How bright the tenth arena's lines are so far from the camera (measured in the running game).
fn depth(far: f32) -> f32 {
    (1. - (far - 3.2) / 15.).clamp(0., 1.)
}
/// Which of the 32 pictures a tile of the tenth arena shows: now and then, at a beat of its own, it takes another.
fn tile(n: u32, clock: u32) -> u32 {
    const BEAT: u32 = 14;
    let hash = |x: u32| {
        let x = (x ^ x >> 15).wrapping_mul(0x2c1b_3c6d);
        let x = (x ^ x >> 12).wrapping_mul(0x297a_2d39);
        x ^ x >> 15
    };
    let beat = (clock + hash(n) % BEAT) / BEAT;
    let roll = |beat: u32| hash(n.wrapping_mul(7919) ^ beat.wrapping_mul(104_729));
    let last = (beat.saturating_sub(20)..=beat).rev().find(|&b| roll(b) % 3 == 0).unwrap_or(0);
    roll(last) >> 8 & 31
}
/// The color of the tenth arena's lines, `left` steps before a flash ends.
fn wire(left: u8) -> [f32; 3] {
    if left == 0 {
        return [0., 1., 0.116];
    }
    let n = f32::from(crate::effects::JOLT - left);
    [0.85 - 0.109 * n, 0.046 + 0.119 * n, 0.046 + 0.119 * n]
}

/// What happened to a body.
pub struct Look {
    /// The broken units, a bit for each part of the body.
    pub broken: u16,
    /// What is left of each piece of the body, from 1 to 0.
    pub size: f32,
    /// A part that flies off and where.
    pub loose: Option<(usize, Mat4)>,
}
impl Look {
    pub const WHOLE: Self = Self { broken: 0, size: 1., loose: None };
}

pub struct Model {
    pub file: String,
    pub bones: Bones,
    pub standing_height: f32,
    portrait: bool,
    /// Of each joint the part of the body, and the middle of its piece.
    units: Vec<usize>,
    middles: Vec<Vec3>,
    /// The stance's bones, for what is no longer on the body.
    stance: Vec<Mat4>,
    /// There is something under the units.
    bare: bool,
    running: Vec<Running>,
    /// The backdrop's picture as the numbers of its colours, and those colours with their variants.
    backdrop: Option<Running>,
    skies: Vec<[[u8; 3]; 256]>,
    sky_now: (usize, usize, i32),
    ghost: Option<Ghost>,
    worn: Worn,
    /// The fight's time, by which the gear swings.
    pub tick: u32,
    /// The color of a fighter's shadow.
    pub cast: [f32; 4],
    /// How high the floor is that the shadow falls on.
    pub floor: f32,
    /// How far the shadow of a point falls, for each meter of its height.
    pub lean: Vec2,
    /// A fighter flat on the floor: the mesh, its triangles and vertices.
    dark: Option<(u32, Vec<u32>, Vec<Vertex>)>,
    pub mood: Option<Mood>,
    night: i32,
    /// Behind everything of an arena.
    pub sky: [u8; 3],
    materials: Vec<u32>,
    parts: Vec<Part>,
}

impl Drop for Model {
    fn drop(&mut self) {
        let ghosts = self.ghost.iter().flat_map(|g| &g.meshes);
        for id in self.parts.iter().map(|p| p.mesh).chain(ghosts.copied()).chain(self.shadow()) {
            scene::mesh(id, 0, Surface::Scenery, false, &[], &[]);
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
#[derive(Clone)]
pub struct Piece {
    pub node: usize,
    pub picture: Option<usize>,
    /// Seen through.
    pub clear: bool,
    /// Without light: its colours are its own.
    pub unlit: bool,
    /// An arena's triangles that are not seen from behind: each has its own three points.
    pub single: bool,
    pub name: String,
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
        // (a black block above the ring, whose place nobody knows)
        let Some(mesh) = node.mesh().filter(|_| node.name() != Some("secret")) else { continue };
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
            let single = !actor && !mat.double_sided() && prim.mode() == Mode::Triangles;
            if single {
                points = indices.iter().map(|&i| points[i as usize]).collect();
                morphs.iter_mut().for_each(|m| *m = indices.iter().map(|&i| m[i as usize]).collect());
                indices = (0..points.len() as u32).collect();
            }
            let clear = mat.alpha_mode() == gltf::material::AlphaMode::Blend;
            let (unlit, name) = (mat.unlit(), mat.name().unwrap_or_default().to_string());
            all.push(Piece {
                node: node.index(),
                picture,
                clear,
                unlit,
                single,
                name,
                points,
                indices,
                joints,
                morphs,
            });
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
            units: vec![],
            middles: vec![],
            stance: vec![],
            bare: false,
            running: vec![],
            backdrop: None,
            skies: vec![],
            sky_now: (0, 0, 0),
            ghost: None,
            worn: Worn::new(gear::of(file)),
            tick: 0,
            cast: [0., 0., 0., 1.],
            floor: 0.,
            lean: Vec2::ZERO,
            dark: None,
            mood: None,
            night: -1,
            sky: [0; 3],
            materials: vec![],
            parts: vec![],
        };
        let base = slot * 128;
        ensure!(glb.nodes().len() <= 128, "Oversize model");
        ensure!(scene::material(base, [1, 1], Filter::Sharp, &[255; 4]), "White texture");
        model.materials.push(base);
        model.add(&glb, slot, Layer::Whole)?;
        if !gear::of(file).is_empty() {
            let spare = file.replace(".glb", "_parts.glb");
            model.add(&open(&crate::read(&spare)?)?, slot, Layer::Gear)?;
        }
        // Frame a costume once from its neutral stance so the camera stays steady during a move.
        model.pose(Mat4::IDENTITY, skinned.then_some(0), 0.)?;
        if skinned {
            let top = model
                .parts
                .iter()
                .filter(|p| p.layer == Layer::Whole)
                .flat_map(|p| &p.posed)
                .map(|v| v.pos[1])
                .fold(0., f32::max);
            model.standing_height = top.max(2.2);
        }
        Ok(model)
    }
    /// The body under the units, and the units that can fly off. `units` tells each joint's part of the body.
    pub fn arm(&mut self, bare: &str, slot: u32, units: &[usize]) -> Result<()> {
        if !self.units.is_empty() {
            return Ok(());
        }
        ensure!(units.len() == self.bones.skin.len(), "Wrong parts");
        self.units = units.to_vec();
        let world = self.bones.world(Mat4::IDENTITY, &self.bones.blend(Some(0), 0., None)?.0);
        self.stance = self.bones.skin.iter().map(|(i, bind)| world[*i] * *bind).collect();
        let mut sums = vec![(Vec3::ZERO, 0f32); units.len()];
        for part in &self.parts {
            for (&joint, v) in part.joints.iter().zip(&part.points) {
                sums[joint].0 += Vec3::from(v.pos);
                sums[joint].1 += 1.;
            }
        }
        self.middles = sums.into_iter().map(|(sum, n)| sum / n.max(1.)).collect();
        let whole = open(&crate::read(&self.file)?)?;
        self.add(&whole, slot, Layer::Loose)?;
        let bare = open(&crate::read(bare)?)?;
        // IO and others have nothing under their units.
        if bare.skins().next().is_some_and(|s| s.joints().len() == units.len()) {
            self.add(&bare, slot, Layer::Bare)?;
            self.bare = true;
        }
        Ok(())
    }
    fn add(&mut self, glb: &gltf::Gltf, slot: u32, layer: Layer) -> Result<()> {
        let (model, base, actor) = (self, slot * 128, slot != 0);
        // The loose units share the pictures of the whole body, which came first.
        let shared = layer == Layer::Loose;
        let first = if shared { 1 } else { model.materials.len() };
        ensure!(first + glb.images().len() <= 128, "Oversize model");
        let mut all = if shared { vec![] } else { pictures(glb)? };
        let count = all.len();
        if model.file.ends_with("arena_10.glb") {
            // The other 16 pictures of its tiles, beside those the model has.
            let more = crate::png(&crate::read("images/stage10_24.png")?)?;
            let mut both = image::RgbaImage::new(all[0].width() + more.width(), all[0].height().max(more.height()));
            image::imageops::replace(&mut both, &all[0], 0, 0);
            image::imageops::replace(&mut both, &more, all[0].width().into(), 0);
            all[0] = both;
        }
        if !actor {
            // Half of an arena's picture can be glass: then its dots come apart, the solid ones and the clear ones.
            for i in 0..count {
                let mut clear = all[i].clone();
                clear.pixels_mut().for_each(|p| p[3] = if p[3] == 128 { 255 } else { 0 });
                all[i].pixels_mut().filter(|p| p[3] == 128).for_each(|p| p[3] = 0);
                all.push(clear);
            }
        }
        for (i, png) in all.into_iter().enumerate() {
            let id = base + model.materials.len() as u32;
            ensure!(scene::material(id, [png.width(), png.height()], Filter::Sharp, &png), "Texture rejected");
            model.materials.push(id);
            let users = glb.materials().filter(|m| {
                let t = m.pbr_metallic_roughness().base_color_texture();
                t.is_some_and(|t| t.texture().source().index() == i % count)
            });
            let users: Vec<_> = users.collect();
            if !actor && i < count && users.iter().any(|m| m.name() == Some("sky")) {
                // Above its picture the sky goes on in the same colour.
                let top = png.get_pixel(0, 0);
                model.sky = if top[3] == 255 { [top[0], top[1], top[2]] } else { [0; 3] };
            }
            let found = users.iter().find_map(|m| running(&model.file, m.name()?, id, &png));
            model.running.extend(found);
            if !actor {
                let skies = match &model.file {
                    f if f.ends_with("arena_01.glb") => 0..2,
                    f if f.ends_with("arena_03.glb") => 2..6,
                    _ => 0..0,
                };
                if i < count && !skies.is_empty() && users.iter().any(|m| m.name() == Some("sky")) {
                    let all = crate::read("rules/skies.bin")?;
                    let palettes = all.as_chunks::<1024>().0.get(skies).context("The skies are cut short")?;
                    let color = |p: &[u8; 1024]| std::array::from_fn(|i| [p[i * 4], p[i * 4 + 1], p[i * 4 + 2]]);
                    model.skies = palettes.iter().map(color).collect();
                    let picture = png.clone();
                    let (order, color, pace, lit, meshes) = (&[][..], [0; 3], 1, 0, vec![]);
                    model.backdrop = Some(Running { material: id, picture, order, color, pace, lit, meshes });
                }
            }
        }
        let mut all = pieces(glb, actor)?;
        let gear = gear::of(&model.file);
        let links: Vec<_> = gear.iter().flat_map(|g| g.links.iter().map(|l| (l.0, g.cast))).collect();
        if layer == Layer::Gear {
            let of = |(link, &(object, _)): (usize, &(usize, bool))| {
                let same = all.iter().filter(move |p| p.node == object);
                same.map(move |p| Piece { node: link, ..p.clone() }).collect::<Vec<_>>()
            };
            all = links.iter().enumerate().flat_map(of).collect();
        }
        for Piece { node, picture, clear, unlit, single, name, mut points, indices, joints, morphs } in all {
            let cast = layer != Layer::Gear || links[node].1;
            // What a fighter has seen through: CYGNUS's blade and crest are light itself, a quarter of their colour
            // a side (and both sides show here), feathers, flames and visors are not.
            let glow = actor && clear;
            let light = glow && model.file.contains("cygnus");
            let blade = light && unlit;
            if light {
                let lit = if unlit { 0.25 } else { 0.32 };
                points.iter_mut().for_each(|v| v.material = [1., 1., 1., lit]);
            } else if glow {
                points.iter_mut().for_each(|v| (v.color[3], v.material) = (0.5, [1.; 4]));
            }
            let clear = clear && !actor;
            let sky = !actor && name == "sky";
            let shade = match &name[..] {
                _ if actor => Shade::None,
                "page14_4bpp_clut7980" if model.file.ends_with("arena_03.glb") => Shade::Floor,
                "page25_4bpp_clut7a41" if model.file.ends_with("arena_03.glb") => Shade::None,
                "page15_4bpp_clut79c3" | "page15_4bpp_clut79c4" if unlit => Shade::Cloud,
                _ if !unlit => Shade::Lit,
                _ => Shade::None,
            };
            for glass in if clear { &[false, true][..] } else { &[false] } {
                // A plain colour is clear as a whole.
                if clear && picture.is_none() && !glass {
                    continue;
                }
                if *glass {
                    for v in &mut points {
                        v.color[3] = 0.5;
                        v.material = [1.; 4];
                    }
                }
                ensure!(model.parts.len() < 120, "Too many primitives");
                let id = base + model.parts.len() as u32;
                let surface = match (actor, glass) {
                    (true, _) if light => Surface::Additive,
                    (true, _) if glow => Surface::Translucent,
                    (true, _) => Surface::Actor,
                    (_, true) => Surface::Translucent,
                    _ => Surface::Scenery,
                };
                let skip = if *glass { count } else { 0 };
                let material = model.materials[picture.map_or(0, |n| n + first + skip)];
                ensure!(scene::mesh(id, material, surface, true, &points, &indices), "Mesh rejected");
                let pictures = model.running.iter_mut().chain(&mut model.backdrop);
                if let Some(r) = pictures.into_iter().find(|r| r.material == material) {
                    r.meshes.push((id, surface, points.clone(), indices.clone()));
                }
                if blade && layer == Layer::Whole && model.bones.skin.len() > 1 {
                    let meshes: Vec<_> = (0..FADE.len() as u32).map(|n| base + 120 + n).collect();
                    for &id in &meshes {
                        ensure!(scene::mesh(id, material, surface, true, &points, &indices), "Mesh rejected");
                    }
                    model.ghost = Some(Ghost { part: model.parts.len(), meshes, past: vec![], step: 0 });
                }
                let cast = cast && !*glass && !(glow && unlit);
                if actor && cast {
                    let (_, all, shape) = model.dark.get_or_insert((base + 126, vec![], vec![]));
                    all.extend(indices.iter().map(|i| i + shape.len() as u32));
                    shape.extend(points.iter().map(|v| Vertex { color: [0., 0., 0., 1.], material: [0.; 4], ..*v }));
                }
                model.parts.push(Part {
                    layer,
                    shade,
                    sky,
                    single,
                    seen: matches!(layer, Layer::Whole | Layer::Gear),
                    clear: *glass || glow,
                    cast,
                    mesh: id,
                    node,
                    posed: points.clone(),
                    points: points.clone(),
                    joints: joints.clone(),
                    morphs: morphs.clone(),
                });
            }
        }
        ensure!(!model.parts.is_empty(), "Empty model");
        if let Some((id, indices, shape)) = &model.dark {
            let (material, surface) = (model.materials[0], Surface::Scenery);
            ensure!(scene::mesh(*id, material, surface, true, shape, indices), "Shadow rejected");
        }
        Ok(())
    }

    /// Those that cover, or the clear ones.
    pub fn meshes(&self, clear: bool) -> impl Iterator<Item = u32> + '_ {
        let past = |g: &Ghost| g.past.len().saturating_sub(1);
        let ghosts = self.ghost.iter().filter(move |_| clear).flat_map(move |g| g.meshes.iter().take(past(g)));
        self.parts.iter().filter(move |p| p.seen && p.clear == clear).map(|p| p.mesh).chain(ghosts.copied())
    }
    pub fn shadow(&self) -> Option<u32> {
        self.dark.as_ref().map(|d| d.0)
    }
    /// Keeps where the blade was in the last steps of the fight.
    pub fn haunt(&mut self, step: u32) -> Result<()> {
        let Some(g) = &mut self.ghost else { return Ok(()) };
        if g.step != step || g.past.is_empty() {
            if step.abs_diff(g.step) > 2 {
                g.past.clear();
            }
            g.step = step;
            g.past.insert(0, self.parts[g.part].posed.clone());
            g.past.truncate(FADE.len() + 1);
        }
        for ((id, past), fade) in g.meshes.iter().zip(g.past.iter().skip(1)).zip(FADE) {
            let mut points = past.clone();
            // (the picture's right end is the inside)
            points.iter_mut().for_each(|v| v.material[3] *= if v.uv[0] > 0.72 { 0. } else { fade });
            ensure!(scene::mesh_move(*id, &points), "Cannot pose {}", self.file);
        }
        Ok(())
    }
    /// The tenth arena: its tiles change, its lines end in the dark, and a blow makes them flash.
    pub fn grid(&mut self, eye: Vec3, aim: Vec3, clock: u32, jolt: u8) -> Result<()> {
        let ahead = (aim - eye).normalize_or_zero();
        for (k, p) in self.parts.iter_mut().enumerate() {
            let lines = p.node == 2;
            let mut points = p.posed.clone();
            if lines {
                // As everywhere a line is a dot of the original's picture thick.
                for l in points.as_chunks_mut::<4>().0 {
                    let [a, b] = [0, 2].map(|i| (Vec3::from(l[i].pos) + Vec3::from(l[i + 1].pos)) * 0.5);
                    for (i, at) in [(0, a), (2, b)] {
                        let side = (b - a).cross(at - eye).normalize_or_zero();
                        let half = side * (at - eye).dot(ahead).max(0.1) / 512.;
                        (l[i].pos, l[i + 1].pos) = ((at + half).into(), (at - half).into());
                    }
                }
            }
            let corners = if p.single { 6 } else { 4 };
            for (n, tile_points) in points.chunks_mut(corners).enumerate().filter(|_| !lines) {
                let own = tile_points.iter().fold(Vec2::ONE, |a, v| a.min(v.uv.into()));
                let own = (own * 4. + 0.01).floor();
                let new = tile((k * 98 + n) as u32, clock);
                let new = Vec2::new((new % 8) as f32, (new / 8) as f32);
                let sheet = Vec2::new(8., 4.);
                tile_points.iter_mut().for_each(|v| v.uv = ((Vec2::from(v.uv) * 4. - own + new) / sheet).into());
            }
            for v in &mut points {
                let (color, light) = if lines {
                    (wire(jolt), 0.875 * depth((Vec3::from(v.pos) - eye).dot(ahead)))
                } else {
                    let lamp = Vec3::from_slice(&v.normal[..3]).dot(LAMP).max(0.);
                    ([v.color[0], v.color[1], v.color[2]], (0.5 + 0.8 * lamp).min(1.))
                };
                v.color[..3].copy_from_slice(&color.map(|c| c * light));
            }
            ensure!(scene::mesh_move(p.mesh, &points), "Cannot move {}", self.file);
        }
        Ok(())
    }
    /// As one camera for it alone would see it, so far before its middle.
    pub fn near(&mut self, middle: Vec3, far: f32) -> Result<()> {
        for p in &self.parts {
            let mut points = p.posed.clone();
            for v in &mut points {
                let from = Vec3::from(v.pos) - middle;
                let size = far / (far - from.z).max(far * 0.1);
                v.pos = (middle + from * Vec3::new(size, size, 1.)).into();
            }
            ensure!(scene::mesh_move(p.mesh, &points), "Cannot move {}", self.file);
        }
        Ok(())
    }
    /// Keeps the backdrop as far as it is from where the fight is usually seen, and leaves out what shows its back.
    pub fn follow(&mut self, eye: Vec3) -> Result<()> {
        // Two arenas' hang lower than their models say.
        let lower = match self.file.rsplit('/').next() {
            Some("arena_05.glb") => 14.5,
            Some("arena_06.glb") => 13.5,
            _ => 1.5,
        };
        for p in self.parts.iter_mut().filter(|p| p.sky || p.single) {
            let mut points = p.posed.clone();
            if p.sky {
                points.iter_mut().for_each(|v| v.pos = (Vec3::from(v.pos) + eye - Vec3::Y * lower).into());
            }
            for t in points.as_chunks_mut::<3>().0.iter_mut().filter(|_| p.single) {
                let [a, b, c] = t.each_ref().map(|v| Vec3::from(v.pos));
                if (b - a).cross(c - a).dot(eye - a) <= 0. {
                    t.iter_mut().for_each(|v| v.pos = a.into());
                }
            }
            ensure!(scene::mesh_move(p.mesh, &points), "Cannot move {}", self.file);
        }
        Ok(())
    }
    /// The backdrop in its palette `from`, or on the way from it to another.
    pub fn paint(&mut self, from: usize, to: usize, t: f32) -> Result<()> {
        let now = (from, to, (t * 64.) as i32);
        if std::mem::replace(&mut self.sky_now, now) == now {
            return Ok(());
        }
        let Some(r) = &self.backdrop else { return Ok(()) };
        let t = now.2 as f32 / 64.;
        let (first, from, to) = (&self.skies[0], &self.skies[from], &self.skies[to]);
        let mix = |i: usize| -> [u8; 3] {
            std::array::from_fn(|k| (f32::from(from[i][k]) * (1. - t) + f32::from(to[i][k]) * t) as u8)
        };
        let of: std::collections::BTreeMap<[u8; 3], [u8; 3]> = (0..256).rev().map(|i| (first[i], mix(i))).collect();
        let mut im = r.picture.clone();
        for p in im.pixels_mut().filter(|p| p[3] != 0) {
            if let Some(&[r, g, b]) = of.get(&p.0[..3]) {
                *p = image::Rgba([r, g, b, p[3]]);
            }
        }
        let top = im.get_pixel(0, 0);
        self.sky = if top[3] == 255 { [top[0], top[1], top[2]] } else { [0; 3] };
        ensure!(scene::material(r.material, im.dimensions().into(), Filter::Sharp, &im), "Texture rejected");
        for (id, surface, points, indices) in &r.meshes {
            ensure!(scene::mesh(*id, r.material, *surface, true, points, indices), "Mesh rejected");
        }
        Ok(())
    }
    /// The first arena's light from the sunset (0) to dusk (1) and night (2), as its nodes take it.
    pub fn dusk(&mut self, night: f32) -> Result<()> {
        let now = (night * 64.) as i32;
        if std::mem::replace(&mut self.night, now) == now {
            return Ok(());
        }
        let n = now as f32 / 64.;
        let mix = |keys: [[f32; 3]; 3]| {
            let (from, t) = if n > 1. { (1, n - 1.) } else { (0, n) };
            Vec3::from(keys[from]).lerp(keys[from + 1].into(), t)
        };
        let floor = mix([[0.97, 0.68, 0.72], [0.71, 0.69, 0.68], [1.; 3]]);
        // The walls: from above, from the ring, from anywhere.
        let above = mix([[1.2, 1.1, 1.08], [0.9, 0.88, 0.86], [0.2; 3]]);
        let ring = Vec3::splat(0.25 + 1.75 * n.min(1.).powi(2));
        let all = mix([[0.5, 0.45, 0.44], [0.4; 3], [0.28; 3]]);
        for p in &mut self.parts {
            for (v, base) in p.posed.iter_mut().zip(&p.points) {
                let light = match p.node {
                    0 => floor,
                    // (the posts stand too far out for the lamps)
                    3 => all * 1.3,
                    4 => Vec3::ONE,
                    _ => {
                        let normal = Vec3::from_slice(&v.normal[..3]);
                        let inward = -Vec3::new(v.pos[0], 0., v.pos[2]).normalize_or_zero();
                        all + above * normal.y.max(0.) + ring * normal.dot(inward).max(0.)
                    }
                };
                for k in 0..3 {
                    v.color[k] = base.color[k] * light[k];
                }
            }
            ensure!(scene::mesh_move(p.mesh, &p.posed), "Cannot light {}", self.file);
        }
        self.paint(0, 1, n * 0.5)?;
        // The lamps are colors of the floor's picture.
        let Some(r) = self.running.iter().find(|r| r.order.is_empty()) else { return Ok(()) };
        let mut im = r.picture.clone();
        if n > 1. {
            for p in im.pixels_mut() {
                let lamp = LAMPS.iter().find(|l| l.0 == p.0[..3]);
                let [r, g, b, a] = p.0;
                let dark = [f32::from(r) * 0.5, f32::from(g) * 0.52, f32::from(b) * 0.56].map(|c| c as u8);
                let [r, g, b] = lamp.map_or(dark, |l| l.1);
                *p = image::Rgba([r, g, b, a]);
            }
        }
        ensure!(scene::material(r.material, im.dimensions().into(), Filter::Sharp, &im), "Texture rejected");
        for (id, surface, ..) in &r.meshes {
            let Some(p) = self.parts.iter().find(|p| p.mesh == *id) else { continue };
            let indices = &r.meshes.iter().find(|m| m.0 == *id).context("No mesh")?.3;
            ensure!(scene::mesh(*id, r.material, *surface, true, &p.posed, indices), "Mesh rejected");
        }
        Ok(())
    }
    /// The running lights of an arena.
    pub fn run(&mut self, clock: u32) -> Result<()> {
        for r in self.running.iter_mut().filter(|r| !r.order.is_empty()) {
            let lit = (clock / r.pace) as usize % r.order.len();
            if std::mem::replace(&mut r.lit, lit) == lit {
                continue;
            }
            // The doors and the brain change their colours, of the rest one lamp is lit.
            let im = match r.order.len() {
                8 => door_at(&r.picture, lit),
                6 => brain_at(&r.picture, lit),
                _ => {
                    let mut im = r.picture.clone();
                    for p in im.pixels_mut().filter(|p| p[3] != 0) {
                        *p = image::Rgba(if p.0[..3] == r.order[lit] {
                            [r.color[0], r.color[1], r.color[2], 255]
                        } else {
                            [0; 4]
                        });
                    }
                    im
                }
            };
            ensure!(scene::material(r.material, im.dimensions().into(), Filter::Sharp, &im), "Texture rejected");
            for (id, surface, points, indices) in &r.meshes {
                ensure!(scene::mesh(*id, r.material, *surface, true, points, indices), "Mesh rejected");
            }
        }
        Ok(())
    }

    pub fn pose(&mut self, placement: Mat4, motion: Option<usize>, time: f32) -> Result<()> {
        let pose = self.bones.blend(motion, time, None)?;
        self.put(placement, pose, &Look::WHOLE)
    }
    /// A fighter's motion and the one before it, by their numbers.
    pub fn play(
        &mut self,
        placement: Mat4,
        slot: u16,
        time: f32,
        previous: Option<crate::player::Before>,
        look: &Look,
    ) -> Result<()> {
        let pose = self.bones.play(slot, time, previous).with_context(|| self.file.clone())?;
        self.put(placement, pose, look)
    }
    pub fn throw(&mut self, placement: Mat4, poses: [&[[i16; 7]]; 2], mix: f32, look: &Look) -> Result<()> {
        let pose = self.bones.throw(poses, mix);
        self.put(placement, pose, look)
    }
    fn put(&mut self, placement: Mat4, (local, weights): Pose, look: &Look) -> Result<()> {
        let world = self.bones.world(placement, &local);
        let skin: Vec<_> = self.bones.skin.iter().map(|(i, bind)| world[*i] * *bind).collect();
        // A unit turns in the air around its middle.
        let middle = look.loose.map(|(unit, place)| {
            let of = self.units.iter().zip(&self.middles).zip(&self.stance).filter(|((u, _), _)| **u == unit);
            let (sum, n) = of.fold((Vec3::ZERO, 0f32), |(s, n), ((_, m), to)| (s + to.transform_point3(*m), n + 1.));
            (unit, place * Mat4::from_translation(-sum / n.max(1.)))
        });
        let links = self.worn.hang(&skin, self.tick);
        for p in &mut self.parts {
            p.seen = match p.layer {
                Layer::Whole | Layer::Gear => true,
                Layer::Bare => look.broken != 0,
                Layer::Loose => look.loose.is_some(),
            };
            if !p.seen {
                continue;
            }
            for (i, (v, out)) in p.points.iter().zip(&mut p.posed).enumerate() {
                let mut pos = Vec3::from(v.pos);
                let transform = if p.layer == Layer::Gear {
                    pos *= look.size;
                    links[p.node]
                } else if skin.is_empty() {
                    world[p.node]
                } else {
                    let joint = p.joints[i];
                    let mut transform = skin[joint];
                    if let Some(&unit) = self.units.get(joint) {
                        let broken = look.broken >> unit & 1 != 0;
                        let mut size = look.size;
                        match (p.layer, middle) {
                            (Layer::Loose, Some((loose, place))) => {
                                size = f32::from(u8::from(unit == loose));
                                transform = place * self.stance[joint];
                            }
                            (Layer::Bare, _) if !broken => size = 0.,
                            (Layer::Whole, _) if broken && self.bare => size = 0.,
                            _ => {}
                        }
                        // What is not seen has no size.
                        pos = self.middles[joint] + (pos - self.middles[joint]) * size;
                    }
                    transform
                };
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
                let normal = transform.transform_vector3(Vec3::new(x, y, z));
                out.normal = normal.extend(0.).into();
                if let Some(mood) = &self.mood {
                    let light = match p.shade {
                        Shade::None => continue,
                        Shade::Lit => mood.all + mood.above * normal.normalize_or_zero().dot(LIGHT).max(0.),
                        Shade::Floor => mood.floor,
                        Shade::Cloud => Vec3::splat(mood.cloud),
                    };
                    for k in 0..3 {
                        out.color[k] = v.color[k] * light[k];
                    }
                }
            }
            ensure!(scene::mesh_move(p.mesh, &p.posed), "Cannot pose {}", self.file);
        }
        if let Some((id, _, shape)) = &mut self.dark {
            // One who fell from the arena has none.
            let over = placement.w_axis.y > self.floor - 0.1;
            let all = self.parts.iter().filter(|p| p.cast).flat_map(|p| p.posed.iter().map(|v| (p.seen && over, v)));
            for (flat, (seen, v)) in shape.iter_mut().zip(all) {
                let [x, y, z] = v.pos;
                let high = y - self.floor;
                flat.pos =
                    if seen { [x + self.lean.x * high, self.floor + 0.012, z + self.lean.y * high] } else { [0.; 3] };
                flat.color = self.cast;
            }
            ensure!(scene::mesh_move(*id, shape), "Cannot pose a shadow");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brains_colours_run_and_come_back() {
        let picture = image::RgbaImage::from_fn(7, 1, |x, _| {
            let [r, g, b] = SPECKS.get(x as usize).copied().unwrap_or([9; 3]);
            image::Rgba([r, g, b, 255])
        });
        let colour = |step, x| brain_at(&picture, step).get_pixel(x, 0).0;
        for step in 0..6 {
            assert_eq!(colour(step + 1, 1), colour(step, 0), "each speck takes the colour of the one before it");
            assert_eq!(colour(step, 6), [9, 9, 9, 255], "the rest stays");
        }
        assert_eq!(brain_at(&picture, 0), brain_at(&picture, 6));
    }
}
