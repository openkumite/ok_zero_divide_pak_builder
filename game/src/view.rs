//! Only the displayed stage and the active costumes stay resident.
use crate::{
    Catalog, Pick, ROOMS,
    effects::Sheet,
    fight::{self, Fight, Phase, READY, SET, Snapshot},
    model::{self, Look, Model},
    names::Sign,
    player::{Ledge, MOST, Player},
    reel::Angle,
    rules::UNIT,
    settings::Camera,
};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
use kumite_sdk::scene::{self, Filter, Light, Scene, Surface, Vertex};

fn xyz(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

/// The disc's lens: 240 lines seen from 256 lines away.
const LENS: f32 = 0.876;

/// How far a fighter is over the ring's edge, from 0 to 1.
fn overhang(p: &Player, mix: f32) -> f32 {
    let tick = f32::from(p.tick) - 1. + mix;
    match p.ledge {
        _ if p.out => (tick / 9.).clamp(0., 1.),
        Some(Ledge::Grab) => (tick / 9.).clamp(0., 1.),
        Some(Ledge::Hang) => 1.,
        Some(Ledge::Climb(_)) => (1. - tick / 15.).clamp(0., 1.),
        None => 0.,
    }
}

/// The map's solids: twelve flat sides of five corners, from the middle of the solid to a corner.
const SOLID: f32 = 14.;
/// Where the way through the tower starts, and the color of what is beaten.
const PORT: Vec3 = Vec3::new(293., 208., 0.);
const BEATEN: Vec3 = Vec3::new(0., 0., 1.25);
/// What is not reached yet.
const GREY: Vec3 = Vec3::splat(0.43);
/// The rings' degrees when the map comes, and how many they turn back in a second.
const TURN: [f32; 2] = [85., 26.37];
/// The lines' number among `backs`.
const WAY: u32 = 99;
/// The disc squeezes the map's models a little.
const SLIM: f32 = 0.93;
/// A mesh of the menus.
fn flat(file: &str) -> Result<(Vec<Vertex>, Vec<u32>)> {
    let glb = model::open(&crate::read(&format!("models/{file}.glb"))?)?;
    let piece = model::pieces(&glb, false)?.pop().with_context(|| format!("Empty {file}"))?;
    Ok((piece.points, piece.indices))
}
/// A scene where one unit is one line of the disc's picture.
fn lined() -> Scene {
    Scene { clip: [3000., 6000.], ..Scene::new([0., 0., 4000.], [0.; 3], 2. * (120f32 / 4000.).atan()) }
}
/// A color under the menus' one lamp.
fn lit(normal: Vec3, color: Vec3) -> [f32; 4] {
    (color * (0.44 + 0.98 * normal.dot(Vec3::new(-0.43, 0.76, 0.49)).max(0.))).min(Vec3::ONE).extend(1.).into()
}
/// The map's solids stand under another, higher one.
fn high(normal: Vec3, color: Vec3) -> [f32; 4] {
    (color * (0.39 + 0.6 * normal.dot(Vec3::new(-0.24, 0.92, 0.31)).max(0.))).min(Vec3::ONE).extend(1.).into()
}
fn solid() -> (Vec<Vertex>, Vec<u32>) {
    let long = (1. + 5f32.sqrt()) * 0.5;
    let mut corners = vec![];
    for a in [-1., 1.] {
        for b in [-1., 1.] {
            corners.extend([-1., 1.].map(|c| Vec3::new(a, b, c)));
            let (a, b) = (a / long, b * long);
            corners.extend([Vec3::new(0., a, b), Vec3::new(a, b, 0.), Vec3::new(b, 0., a)]);
        }
    }
    let (mut points, mut indices) = (vec![], vec![]);
    for a in [-1., 1.] {
        for b in [-long, long] {
            for side in [Vec3::new(0., b, a), Vec3::new(b, a, 0.), Vec3::new(a, 0., b)] {
                let side = side.normalize();
                let mut five = corners.clone();
                five.sort_by(|p, q| q.dot(side).total_cmp(&p.dot(side)));
                five.truncate(5);
                let middle = five.iter().sum::<Vec3>() / 5.;
                let (x, y) = ((five[0] - middle).normalize(), side.cross(five[0] - middle).normalize());
                let angle = |p: &Vec3| (*p - middle).dot(y).atan2((*p - middle).dot(x));
                five.sort_by(|p, q| angle(p).total_cmp(&angle(q)));
                let first = points.len() as u32;
                points.extend(five.iter().map(|p| Vertex {
                    pos: (*p / 3f32.sqrt()).into(),
                    color: [1.; 4],
                    material: [0., 1., 0., 1.],
                    normal: side.extend(0.).into(),
                    ..Vertex::default()
                }));
                indices.extend([0, 2, 1, 0, 3, 2, 0, 4, 3].map(|n| first + n));
            }
        }
    }
    (points, indices)
}
/// The edges of a cube, in the disc's dots: two of them turn around the chosen solid.
fn lines(mat: Mat4, units: f32) -> Vec<[Vec2; 2]> {
    let mut edges = vec![];
    for axis in 0..3 {
        for (a, b) in [(-1., -1.), (-1., 1.), (1., 1.), (1., -1.)] {
            edges.push([-1., 1.].map(|c| {
                let mut v = [a, b, c];
                v.rotate_right(axis);
                let at = mat.transform_point3(v.into()) / units;
                Vec2::new(at.x / 0.625 + 256., 120. - at.y)
            }));
        }
    }
    edges
}
/// Where a replay's camera is, and what it looks at.
fn aside(angle: Angle, age: f32, at: &[Vec2], axis: Vec2, edge: f32) -> [Vec3; 2] {
    let (mid, gap) = ((at[0] + at[1]) * 0.5, at[0].distance(at[1]));
    let around = |turn: f32| Vec2::from_angle(turn).rotate(axis.perp());
    match angle {
        Angle::Far => [Vec3::new(0., 3.8, edge * 2.35), Vec3::new(0., 1.4, 0.)],
        Angle::Shoulder => {
            let way = (at[1] - at[0]).normalize_or(axis);
            [xyz(at[0] - way * 2.3 + around(0.) * 1.1, 1.6), xyz(at[1].lerp(at[0], 0.2), 1.1)]
        }
        Angle::Corner(turn) => [xyz(Vec2::from_angle(turn) * edge * 1.05, 2.8), xyz(mid, 1.)],
        Angle::Orbit(turn) => [xyz(mid + around(turn + age * 0.025) * (gap + 2.8), 1.4), xyz(mid, 1.)],
        Angle::Above(turn) => [xyz(mid + around(turn) * 2.2, 6.), xyz(mid, 0.3)],
        Angle::Free([turn, rise]) => {
            let away = (0.5 + gap * 1.03).max(3.5);
            [xyz(mid + around(turn) * away * rise.cos(), 1.2 + away * rise.sin()), xyz(mid, 1.2)]
        }
    }
}
/// How much brighter a flash makes everything.
const FLASH: f32 = 1.4;
/// Which flash it is over arena 3, and its step: first it lights the sky alone, then everything.
pub fn lightning(ticks: u32) -> Option<(usize, usize)> {
    // The steps of the flashes on the disc, over sixteen seconds.
    const FLASHES: [u32; 13] = [0, 53, 58, 101, 134, 204, 247, 290, 296, 339, 392, 397, 440];
    let step = ticks / 2 % 485;
    FLASHES.iter().enumerate().find_map(|(i, &f)| (step.wrapping_sub(f) < 2).then(|| (i, (step - f) as usize + 1)))
}
/// Ticks of a pause before the camera goes around.
const AROUND: u32 = 126;
/// The tick of a result when the picture leaves the one who fell.
/// How far the camera and what it looks at are from their places when a round opens, by turns:
/// to the right, up and back.
const OPENINGS: [[Vec3; 2]; 4] = [
    [Vec3::new(-90., 41., 0.), Vec3::ZERO],
    [Vec3::new(0.3, 35., 0.5), Vec3::ZERO],
    [Vec3::new(0., 12., 88.), Vec3::new(0., 9., 0.)],
    [Vec3::new(34., 5., 80.), Vec3::new(-12., 17., 0.)],
];

/// The camera's way while a boss speaks: seconds, degrees around the two from its usual side to the boss's, metres
/// away and above the floor. It ends at the usual place.
const ARRIVALS: [&[[f32; 4]]; 2] = [
    &[
        [0., 0., 30., 3.],
        [0.5, -4., 24.5, 2.8],
        [1.1, -8., 20., 2.5],
        [2.1, -24., 16.5, 2.2],
        [4.1, -84., 14.4, 1.9],
        [6.1, -142., 14., 1.9],
        [8.1, -206., 14., 1.9],
        [10.1, -262., 14., 1.9],
        [10.9, -271., 12.8, 1.9],
        [11.3, -276., 11.6, 1.8],
        [11.8, -284., 9., 1.6],
        [12.6, -300., 5.1, 1.4],
        [14.1, -340., 3.8, 1.2],
        [16.2, -360., 3.59, 1.17],
    ],
    &[
        [0., -150., 31., -18.],
        [3., -140., 27., -16.],
        [6., -120., 20., -12.],
        [8., -105., 13.5, -7.5],
        [8.6, -97., 9.5, -5.3],
        [9.15, -90., 6.5, -3.5],
        [9.65, -60., 4.2, -1.5],
        [10.15, -15., 3.4, 0.3],
        [10.65, 50., 5.6, -0.4],
        [11.15, 75., 10.5, -0.5],
        [12.15, 90., 16.5, 0.],
        [13.15, 98., 18.5, 0.4],
        [14.15, 105., 19.5, 0.7],
        [15.15, 112., 18.5, 1.],
        [16.15, 125., 16.5, 1.3],
        [17.15, 150., 13., 1.6],
        [18.15, 178., 9.5, 1.8],
        [19.15, 217., 6., 1.7],
        [19.65, 228., 4.9, 1.6],
        [20.15, 248., 4., 1.5],
        [20.65, 270., 3.7, 1.4],
        [21.15, 300., 4.6, 1.4],
        [22.15, 338., 8.6, 1.7],
        [23.15, 348., 9.7, 1.8],
        [24.15, 350., 9.4, 1.8],
        [25.65, 354., 5.9, 1.5],
        [27.15, 358., 3.9, 1.2],
        [29.3, 360., 3.59, 1.17],
    ],
];
/// Where the camera is on that way. It passes through the places of the list without a stop.
fn arrival(way: &[[f32; 4]], t: f32) -> [f32; 3] {
    let k = way.partition_point(|p| p[0] <= t).clamp(1, way.len() - 1);
    let at = |i: usize| way[i.min(way.len() - 1)];
    let (a, b) = (at(k - 1), at(k));
    let wide = b[0] - a[0];
    let s = ((t - a[0]) / wide).clamp(0., 1.);
    std::array::from_fn(|i| {
        let slope = |k: usize| {
            let (p, q) = (at(k.saturating_sub(1)), at(k + 1));
            if k == 0 || k + 1 >= way.len() { 0. } else { (q[i + 1] - p[i + 1]) / (q[0] - p[0]) }
        };
        let (p, q) = (a[i + 1], b[i + 1]);
        let (u, v) = (slope(k - 1) * wide, slope(k) * wide);
        p + s * (u + s * (3. * (q - p) - 2. * u - v + s * (2. * (p - q) + u + v)))
    })
}

/// The red behind the ninth arena: it comes and goes in steps of eight.
pub fn ember(tick: u32) -> u8 {
    (27 - (tick % 54).abs_diff(27)) as u8 & !7
}
/// Where a round's winner is seen from: how far to the side of where they look, how far away and how high.
pub fn spot(clock: u32) -> [f32; 3] {
    let part = |n: u32| ((clock + 1).wrapping_mul(n) >> 16) as f32 / 65535.;
    [(part(0x9E37_79B9) - 0.5) * std::f32::consts::PI, 2. + 2. * part(0x85EB_CA77), 0.4 + 0.8 * part(0xC2B2_AE3D)]
}
/// How much of the camera's way is left after some ticks: an eighth less at each step.
fn nearer(ticks: u16) -> f32 {
    0.875f32.powf(f32::from(ticks) / 2.)
}

#[derive(Default)]
pub struct View {
    /// How much wider than usual the lens is.
    wide: f32,
    slots: [Option<Model>; 1 + MOST],
    /// Where the camera looks and from how far, while it follows more than two.
    seen: Option<(Vec2, f32)>,
    /// The rounds opened so far, and whether the last one still is opening.
    opened: (usize, bool),
    sheet: Option<Sheet>,
    /// How dark the first arena is: 0 to 1 at dusk, then 2.
    night: Option<f32>,
    /// The pictures behind the models of the menus, by their places.
    backs: Vec<u32>,
    solid: Option<Vec<Vertex>>,
    face: Option<Vec<Vertex>>,
    /// The boss's face at rest and its six shapes.
    shapes: Vec<(Vec<Vertex>, Vec<u32>)>,
    /// The signs of the page for the name.
    signs: Vec<(Vec<Vertex>, Vec<u32>)>,
    shell: Option<Vec<Vertex>>,
    bolts: bool,
    flags: bool,
    /// A flash lights everything.
    flash: bool,
    jolt: u8,
}
/// How far back shadows fall in each arena, for each meter of height (measured in the running game).
const LEAN: [f32; 10] = [-0.65, -1.8, -0.1, -0.1, -0.65, -0.67, -0.67, -1.1, -0.62, -0.65];
/// After those of the models.
const EFFECTS: u32 = (1 + MOST as u32) * 128;
const TALK: u32 = EFFECTS + 42;

/// From 0 to 1, without a jolt at either end.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Where the creature beside the second ring is, seconds into the match: every so often it picks another spot around
/// the ring, and glides there ever slower.
pub fn flight(seconds: f32) -> Vec3 {
    const STAY: f32 = 11.1;
    // (the angles of the spots from where the camera looks)
    const SPOTS: [f32; 9] = [-0.19, 3., 1.9, -2.2, 1.4, -0.16, 0.2, -2.7, 2.4];
    let spot = |n: usize| {
        let (sin, cos) = SPOTS[n % SPOTS.len()].sin_cos();
        Vec3::new(sin * 23.9, 8.5 - (n % 3) as f32 * 0.6, cos * -23.9)
    };
    let n = (seconds / STAY) as usize;
    let t = (seconds - n as f32 * STAY).max(0.);
    let from = n.checked_sub(1).map_or(spot(0) + Vec3::new(1.5, -2., 0.), spot);
    spot(n).lerp(from, (-0.5 * t).exp())
}

/// A flag on its pole: pairs of a place, its brightness and its spot on the picture. Each piece of the cloth does what
/// the one before it did, a little later.
pub fn cloth(top: Vec3, seconds: f32) -> Vec<(Vec3, f32, [f32; 2])> {
    const PIECES: usize = 10;
    let mut at = top;
    let mut all = vec![];
    for i in 0..=PIECES {
        let along = i as f32 / PIECES as f32;
        let yaw = (seconds * 5. - i as f32 * 0.45).sin() * (0.6 + 1.3 * along);
        let pitch = -0.22 + (seconds * 3.4 - i as f32 * 0.5).sin() * (0.25 + 0.55 * along);
        let way = Vec3::new(yaw.cos() * pitch.cos(), pitch.sin(), yaw.sin() * pitch.cos());
        let up = way.cross(Vec3::Y).cross(way).normalize_or(Vec3::Y);
        // It is tied to the pole by its tip. One side of it is in the light.
        let half = if i == 0 { 0.15 } else { 0.85 };
        let color = 1.25 + 0.55 * yaw.cos();
        all.extend([(at + up * half, color, [1., along]), (at - up * half, color, [0., along])]);
        at += way * 0.74;
    }
    all
}

impl View {
    pub fn load(&mut self, slot: usize, file: &str) -> Result<&mut Model> {
        let entry = &mut self.slots[slot];
        if entry.as_ref().is_none_or(|m| m.file != file) {
            *entry = None;
            *entry = Some(Model::load(file, slot as u32)?);
        }
        entry.as_mut().context("Missing model")
    }
    fn stage(&mut self, data: &Catalog, arena: usize, clock: u32) -> Result<()> {
        let m = self.load(0, &data.arenas[arena].file)?;
        let flash = lightning(clock).filter(|_| arena == 2).map_or(0, |f| f.1);
        if arena == 2 {
            m.paint(0, [0, 2, 3][flash], 1.)?;
        }
        let cloud = [1., 1.9, 1.9][flash];
        let bright = [1., 1., FLASH][flash];
        m.mood = match arena {
            2 => Some(([0.33, 0.34, 0.34], [0.9, 0.9, 0.88])),
            1 | 5 => Some(([0.5; 3], [1.5; 3])),
            3 => Some(([0.26, 0.29, 0.29], [1.3, 1.2, 1.4])),
            7 => Some(([0.7; 3], [1.1; 3])),
            _ => None,
        }
        .map(|(all, above)| model::Mood {
            all: Vec3::from(all) * bright,
            above: Vec3::from(above) * bright,
            floor: Vec3::new(1.58, 1.6, 1.46) * if flash == 2 { 1.14 } else { 1. },
            cloud,
        });
        // (before the pose, as it makes meshes anew)
        m.run(clock)?;
        m.bones.fly(flight(clock as f32 / 60.));
        // (one that does not move still has its light)
        let clip = m.bones.clips.first().map(|c| (clock as f32 / 60.) % c.seconds.max(0.01));
        if clip.is_some() || m.mood.is_some() {
            m.pose(Mat4::IDENTITY, clip.map(|_| 0), clip.unwrap_or(0.))?;
        }
        self.flash = flash == 2;
        Ok(())
    }
    fn show(&mut self, eye: Vec3, aim: Vec3, actors: &[Vec2], tick: u32) -> Result<Scene> {
        if let Some(m) = &mut self.slots[0] {
            if m.file.ends_with("arena_10.glb") {
                m.grid(eye, aim, tick, self.jolt)?;
            } else {
                m.follow(eye)?;
            }
        }
        let mut s = Scene::new(eye.into(), aim.into(), 0.64);
        s.background = self.slots[0].as_ref().map(|m| m.sky);
        s.tick = tick;
        // What is in the shade and what the light adds (measured in the running game, where not: as most arenas).
        // (a hue in the shade would colour the arena too, whose light is its own)
        let arena = self.slots[0].as_ref().and_then(|m| m.file.split(['_', '.']).nth(1)?.parse().ok());
        let (shade, light) = match arena.unwrap_or(0) {
            2 => (0.63, [0.92; 3]),
            4 => (0.5, [0.6, 0.61, 0.76]),
            5 => (0.73, [0.93, 1.3, 1.26]),
            6 => (0.66, [0.8; 3]),
            7 => (0.65, [0.96; 3]),
            10 => (0.71, [0.73, 0.86, 0.85]),
            _ => (0.65, [0.9; 3]),
        };
        if arena == Some(9) {
            s.background = Some([ember(tick), 0, 0]);
        }
        s.ambient = [shade; 3];
        s.lights[0].color = [0.; 3];
        // (not the first: that one casts shadows of its own)
        s.lights[1] = Light { toward: [-0.44, 0.87, 0.23], color: light };
        if self.night.is_some_and(|n| n > 1.) {
            // Lit by the lamps in the floor.
            s.ambient = [0.18; 3];
            s.lights[0].color = [0.12; 3];
            s.lights[1] = Light { toward: [0.1, -0.75, 0.65], color: [0.95, 0.95, 1.] };
            s.lights[2] = Light { toward: [-0.1, -0.75, -0.65], color: [0.95, 0.95, 1.] };
        }
        if self.flash {
            let colors = s.lights.iter_mut().map(|l| &mut l.color).chain([&mut s.ambient]);
            colors.for_each(|c| *c = c.map(|v| v * FLASH));
        }
        s.meshes.extend(self.slots[1..].iter().take(actors.len()).flatten().filter_map(Model::shadow));
        for clear in [false, true] {
            for m in self.slots.iter().take(1 + actors.len()).flatten() {
                s.meshes.extend(m.meshes(clear));
            }
        }
        Ok(s)
    }
    pub fn battle(&mut self, data: &Catalog, picks: &[Pick], arena: usize, f: &Fight, aspect: f32) -> Result<Scene> {
        let shot = f.displayed();
        self.jolt = shot.effects.jolt;
        self.stage(data, arena, shot.ticks)?;
        // Dusk falls on the first arena, and from the second round on it is night.
        self.night = if arena != 0 {
            None
        } else if f.round > 1 {
            Some(2.)
        } else {
            Some((f.clock as f32 / 1200.).min(1.))
        };
        if let (Some(night), Some(m)) = (self.night, &mut self.slots[0]) {
            m.dusk(night)?;
        }
        let mut height = 0f32;
        let mut at = vec![Vec2::ZERO; shot.players.len()];
        let mut lift = 0f32;
        for (i, p) in shot.players.iter().enumerate() {
            let m = self.load(i + 1, &data.model(picks[i]).file)?;
            m.lean = Vec2::new(0., LEAN[arena]);
            m.floor = if p.sunk < 0. { f.ground * UNIT } else { 0. };
            m.tick = shot.ticks;
            m.run(shot.ticks)?;
            m.cast = if arena == fight::GRID { [0., 0.753, 0.125, 1.] } else { [0., 0., 0., 1.] };
            m.arm(&data.bare(picks[i]).file, i as u32 + 1, &f.rules[i].joints)?;
            let mut look = Look::WHOLE;
            if f.breaks {
                let broken = (0..16).filter(|&n| n > 1 && p.armor[n] < fight::BROKEN);
                look.broken = broken.fold(0, |all, n| all | 1 << n);
            }
            if let Phase::Result(n) = shot.phase
                && let Some(n) = f.gone(i, n)
            {
                look.size = 1. - ease((f32::from(n) - f32::from(fight::GONE[0])) / f32::from(fight::GONE[1]));
            }
            if let (Phase::Result(n), Some(size)) = (shot.phase, f.farewell())
                && f.winner() != Some(f.side(i))
            {
                look.size = size(n);
            }
            look.loose = shot.effects.shards[i].map(|s| {
                let spin = (f32::from(s.age) + shot.mix) * 0.35;
                let at = s.place - s.speed * (1. - shot.mix);
                (s.part, Mat4::from_translation(at) * Mat4::from_rotation_x(spin) * Mat4::from_rotation_y(spin * 0.7))
            });
            height = height.max(m.standing_height);
            let place = |p: &Player, mix: f32| {
                let (pos, height, turn) = p.placed(mix);
                // The hands reach over the lip, the body hangs outside it.
                let pos = if p.ledge.is_some() {
                    pos - Vec2::new(turn.sin(), turn.cos()) * overhang(p, mix) * 0.3
                } else {
                    pos
                };
                Mat4::from_translation(xyz(pos, height)) * Mat4::from_rotation_y(turn)
            };
            let held = shot.holds.iter().flatten().find(|h| h.by == i || h.on == i);
            if let Some((h, t)) = held.and_then(|h| Some((h, h.shown(shot.mix)?))) {
                // Both play the throw around the thrower.
                let throw = f.throws[h.by][h.on].get(h.throw).context("Missing throw")?;
                let track = &throw.tracks[usize::from(i != h.by)];
                let poses = [track.pose(t as u16), track.pose(t as u16 + 1)];
                let mat = place(&shot.players[h.by], 1.);
                m.throw(mat, poses, t.fract(), &look)?;
                let root = poses[0].first().map_or(Vec3::ZERO, |b| Vec3::from([b[4], b[5], b[6]].map(f32::from)));
                let spot = mat.transform_point3(root * UNIT);
                at[i] = Vec2::new(spot.x, spot.z);
                continue;
            }
            at[i] = p.placed(shot.mix).0;
            lift = lift.max(p.placed(shot.mix).1);
            let (slot, time, previous) = p.motion(&f.rules[i], shot.mix).context("Missing move")?;
            m.play(place(p, shot.mix), slot, time, previous, &look)?;
            m.haunt(shot.ticks / 2)?;
        }
        let mut scene = if at.len() > 2 {
            self.among(f, &shot, &at, height, lift.max(0.), aspect)?
        } else {
            let duel = self.between(f, &shot, &at, height, lift, aspect)?;
            Scene { fov: LENS + self.wide, ..duel }
        };
        self.sprites(&mut scene, &shot, arena)?;
        scene::show(Some(scene.clone()));
        Ok(scene)
    }
    /// The disc's effects turn to the camera.
    fn sprites(&mut self, scene: &mut Scene, shot: &Snapshot, arena: usize) -> Result<()> {
        // Two squares for a sprite.
        const MANY: usize = (crate::effects::MOST + 16) * 2;
        let sheet = if let Some(sheet) = &self.sheet {
            sheet
        } else {
            let im = crate::png(&crate::read("images/effects.png")?)?;
            ensure!(scene::material(EFFECTS, im.dimensions().into(), Filter::Sharp, &im), "Effects rejected");
            let indices: Vec<_> = (0..MANY as u32).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|n| i * 4 + n)).collect();
            for (n, surface) in [Surface::Translucent, Surface::Additive].into_iter().enumerate() {
                let none = vec![Vertex::default(); MANY * 4];
                ensure!(scene::mesh(EFFECTS + n as u32, EFFECTS, surface, true, &none, &indices), "Effects rejected");
            }
            self.sheet.insert(Sheet::load()?)
        };
        let mut all = crate::effects::scenery(arena, shot.ticks);
        all.extend(&shot.effects.sparks);
        let mut shells = vec![];
        for s in shot.shots.iter().flatten() {
            let at = Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, s.way()), s.shown(shot.mix));
            shells.push(at);
        }
        let forward = (Vec3::from(scene.target) - Vec3::from(scene.eye)).normalize();
        let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        for (n, mut quads) in sheet.quads(&all, shot.mix, right, right.cross(forward)).into_iter().enumerate() {
            if quads.is_empty() {
                continue;
            }
            quads.resize(MANY * 4, Vertex::default());
            ensure!(scene::mesh_move(EFFECTS + n as u32, &quads), "Effects rejected");
            scene.meshes.push(EFFECTS + n as u32);
        }
        if !shells.is_empty() {
            self.shells(scene, &shells)?;
        }
        if arena == 4 {
            self.flags(scene, shot.ticks as f32 / 60.)?;
        }
        if let Some((which, _)) = lightning(shot.ticks).filter(|_| arena == 2) {
            self.bolt(scene, which)?;
        }
        Ok(())
    }
    /// The three flags around the fifth ring.
    fn flags(&mut self, scene: &mut Scene, seconds: f32) -> Result<()> {
        const FLAG: u32 = EFFECTS + 41;
        if !self.flags {
            let im = crate::png(&crate::read("images/flag.png")?)?;
            ensure!(scene::material(FLAG, im.dimensions().into(), Filter::Sharp, &im), "Flags rejected");
            self.flags = true;
        }
        let (mut points, mut indices) = (vec![], vec![]);
        for (n, top) in [[0., 7.8, -15.6], [-12.5, 7.8, 12.5], [12.5, 5.86, 12.5]].into_iter().enumerate() {
            let first = points.len() as u32;
            for (pos, color, [u, v]) in cloth(top.into(), seconds + n as f32 * 1.7) {
                let color = [color, color, color, 1.];
                points.push(Vertex { pos: pos.into(), uv: [u, v], color, material: [1.; 4], normal: [0.; 4] });
            }
            for i in (first..points.len() as u32 - 2).step_by(2) {
                indices.extend([0, 1, 2, 2, 1, 3].map(|k| i + k));
            }
        }
        ensure!(scene::mesh(FLAG, FLAG, Surface::Translucent, true, &points, &indices), "Flags rejected");
        scene.meshes.push(FLAG);
        Ok(())
    }
    /// The bolt of a flash, from the clouds to the horizon.
    fn bolt(&mut self, scene: &mut Scene, which: usize) -> Result<()> {
        const BOLT: u32 = EFFECTS + 40;
        if !self.bolts {
            let im = crate::png(&crate::read("images/bolts.png")?)?;
            ensure!(scene::material(BOLT, im.dimensions().into(), Filter::Sharp, &im), "Bolts rejected");
            self.bolts = true;
        }
        // Around where the picture looks at the start of a round: some are behind the walls.
        let (sin, cos) = (std::f32::consts::PI + ((which * 7 % 13) as f32 - 6.) * 0.12).sin_cos();
        let (middle, aside) = (Vec3::new(sin, 0., cos) * 110., Vec3::new(cos, 0., -sin) * 3.);
        // They lie on the sheet, one below the other.
        let row = (which % 2) as f32 * 0.5;
        let corner = |across: f32, down: f32| Vertex {
            pos: (middle + aside * (across * 2. - 1.) + Vec3::Y * (29. - 30. * down)).into(),
            uv: [down * 144. / 256., row + across * 0.48],
            color: [1.; 4],
            material: [1.; 4],
            normal: [0.; 4],
        };
        let points = [corner(0., 0.), corner(1., 0.), corner(1., 1.), corner(0., 1.)];
        ensure!(scene::mesh(BOLT, BOLT, Surface::Translucent, true, &points, &[0, 1, 2, 0, 2, 3]), "Bolts rejected");
        scene.meshes.push(BOLT);
        Ok(())
    }
    /// WILD3's shells in the air.
    fn shells(&mut self, scene: &mut Scene, all: &[Mat4]) -> Result<()> {
        const SHELL: u32 = EFFECTS + 30;
        if self.shell.is_none() {
            let glb = model::open(&crate::read("models/shell.glb")?)?;
            let shell = model::pieces(&glb, true)?.pop().context("Empty shell")?;
            ensure!(scene::material(SHELL, [1, 1], Filter::Sharp, &[255; 4]), "White texture");
            for n in 0..MOST as u32 {
                let (points, indices) = (&shell.points, &shell.indices);
                ensure!(scene::mesh(SHELL + n, SHELL, Surface::Actor, true, points, indices), "Mesh rejected");
            }
            self.shell = Some(shell.points);
        }
        for (id, at) in (SHELL..).zip(all) {
            let mut points = self.shell.clone().context("No shell")?;
            for v in &mut points {
                v.pos = at.transform_point3(v.pos.into()).into();
                v.normal = at.transform_vector3(Vec3::from_slice(&v.normal[..3])).extend(0.).into();
            }
            ensure!(scene::mesh_move(id, &points), "Cannot pose a shell");
            scene.meshes.push(id);
        }
        Ok(())
    }
    /// The picture of three or four: from higher, to tell who stands behind whom.
    fn among(&mut self, f: &Fight, shot: &Snapshot, at: &[Vec2], height: f32, rise: f32, aspect: f32) -> Result<Scene> {
        let mut shown: Vec<_> = (0..at.len()).filter(|&i| shot.players[i].alive()).map(|i| at[i]).collect();
        if shown.is_empty() {
            shown = at.to_vec();
        }
        let (axis, deep) = (shot.axis, shot.axis.perp());
        let range = |v: Vec2| {
            let along = shown.iter().map(|p| p.dot(v));
            (along.clone().fold(f32::MAX, f32::min), along.fold(f32::MIN, f32::max))
        };
        let ((left, right), (far, near)) = (range(axis), range(deep));
        let middle = axis * (left + right) * 0.5 + deep * (far + near) * 0.5;
        let need = ((right - left + 2.9) / (aspect * 0.62)).max(height * 2.3 + rise * 1.5) + (near - far) * 0.62;
        // Those who fall out of the match let the camera go to the others, but not at once.
        let (mid, distance) = match self.seen.filter(|_| !matches!(f.phase, Phase::Ready(_))) {
            Some((mid, distance)) => (mid.lerp(middle, 0.08), distance + (need - distance) * 0.08),
            None => (middle, need),
        };
        self.seen = Some((mid, distance));
        let angle = f.progress().map_or(0., |t| 0.4 - 0.6 * t);
        let orbit = Vec2::from_angle(angle).rotate(deep);
        let center = height * 0.5 + rise * 0.4;
        let eye = xyz(mid + orbit * distance * 0.94, center + 0.5 + distance * 0.3);
        let [from, to] = self.enter(f, axis);
        self.show(eye + from, xyz(mid, center) + to, at, shot.ticks)
    }
    fn between(
        &mut self,
        f: &Fight,
        shot: &Snapshot,
        at: &[Vec2],
        height: f32,
        lift: f32,
        aspect: f32,
    ) -> Result<Scene> {
        let axis = shot.axis;
        self.wide = 0.;
        let phase = if f.progress().is_some() { Phase::Play } else { f.phase };
        let fallen = shot.players.iter().position(|p| p.out);
        if let (Some(i), Phase::Result(n)) = (fallen, phase)
            && (n < fight::CUT || shot.players.iter().any(|p| p.sunk < 0.))
        {
            // From outside the ring, after the one who falls.
            let p = &shot.players[i];
            return self.show(fight::seen(at[i], p.push), xyz(at[i], p.placed(shot.mix).1), at, shot.ticks);
        }
        if let (Some(_), Phase::Result(_), Some(w)) = (fallen, phase, f.winner()) {
            let eye = at[w] + crate::player::facing(shot.players[w].heading) * 2.3;
            return self.show(xyz(eye, 1.35), xyz(at[w], 0.98), at, shot.ticks);
        }
        if let Some((angle, age)) = f.angle
            && matches!(phase, Phase::Play | Phase::Result(..fight::POSE))
        {
            let [eye, aim] = aside(angle, age as f32, at, axis, f.edge);
            return self.show(eye, aim, at, shot.ticks);
        }
        let mid = (at[0] + at[1]) * 0.5;
        let gap = at[0].distance(at[1]);
        let over = [0, 1].map(|i| overhang(&shot.players[i], shot.mix));
        let edge = over[0].max(over[1]);
        // Seen from outside the ring, a fighter below its edge is not behind the floor.
        let side = (over[0] - over[1]) * (at[1] - at[0]).dot(axis).signum() * 1.05;
        let rise = lift.max(0.);
        let mut end = 0.;
        // The winner alone, from somewhere before them.
        let mut pride = [Vec3::ZERO; 2];
        if let (Phase::Result(n), Some(w), None) = (phase, f.winner(), f.last_words()) {
            end = 1. - nearer(n.saturating_sub(fight::POSE));
            let [turn, away, high] = spot(f.clock);
            let ahead = Vec2::from_angle(turn).rotate(crate::player::facing(shot.players[w].heading));
            pride = [xyz(at[w] + ahead * away, high), xyz(at[w], 1.5)];
        }
        // The disc's distance, farther away on a screen narrower than its own; it comes closer slowly.
        let need = ((0.58 + gap * 1.03) * (4. / 3. / aspect).max(1.)).max(3.58) + rise * 0.9 + edge * 1.8;
        let near = match self.seen {
            Some((_, near)) if matches!(phase, Phase::Play) => {
                near + (need - near) * if need > near { 0.15 } else { 0.012 }
            }
            _ => need,
        };
        self.seen = Some((mid, near));
        let distance = near;
        let t = shot.ticks.saturating_sub(u32::from(READY)) as f32;
        let fade = (t / 45.).min(1.);
        let (turn, zoom) = match f.camera {
            Camera::Normal => (0., 1.),
            Camera::Player => {
                // From closer, through a wider lens.
                self.wide = 0.235 * fade * (1. - end);
                (1.13 * fade, 1. - 0.2 * fade * (1. - end))
            }
            Camera::Rolling => ((t * 0.010).sin() * 0.74, 1. + 0.19 * (t * 0.005).sin().abs()),
            Camera::Switch => (if f.round.is_multiple_of(2) { 0.41 * fade } else { -0.41 * fade }, 1.),
        };
        let distance = distance * zoom;
        // A pause that lasts is looked at from all around.
        if f.paused && f.rest >= AROUND {
            let distance = distance * 1.15;
            let orbit = Vec2::from_angle(0.3 - (f.rest - AROUND) as f32 * 0.003).rotate(axis.perp());
            let eye = xyz(mid + orbit * distance, height * 0.56 + distance * 0.25);
            return self.show(eye, xyz(mid, height * 0.5), at, shot.ticks);
        }
        let angle = side + f.progress().map_or(turn, |t| 0.53 - 0.83 * t);
        let orbit = Vec2::from_angle(angle).rotate(axis.perp());
        let center = (near * 0.205).max(1.17) + rise * 0.54 - edge * 0.8;
        let eye = xyz(mid + orbit * distance, center - 0.12 + edge * 0.6);
        // It looks up a little, and through the wider lens more, and towards the one in front.
        let center = center - 0.025 + near * 0.075 + self.wide * 0.33;
        let mid = mid.lerp(at[0], self.wide * 0.5);
        if let (Some((n, _)), Some(boss)) = (f.opening(), f.boss) {
            let way = ARRIVALS[boss];
            let [turn, away, high] = arrival(way, f32::from(n) / 60.);
            let orbit = Vec2::from_angle(angle + turn.to_radians() * [1., -1.][f.seat]).rotate(axis.perp());
            let eye = xyz(mid + orbit * away * distance / way[way.len() - 1][2], high);
            return self.show(eye, xyz(mid, center), at, shot.ticks);
        }
        let [from, to] = self.enter(f, axis);
        // It flies straight, and may pass close by.
        let (eye, aim) = (eye.lerp(pride[0], end), xyz(mid, center).lerp(pride[1], end));
        self.show(eye + from, aim + to, at, shot.ticks)
    }

    /// Where the camera and what it looks at still are from their places.
    fn enter(&mut self, f: &Fight, axis: Vec2) -> [Vec3; 2] {
        let (Phase::Ready(n), None) = (f.phase, f.boss.filter(|_| f.round == 1)) else {
            self.opened.1 = false;
            return [Vec3::ZERO; 2];
        };
        if !self.opened.1 {
            self.opened = (self.opened.0 + 1, true);
        }
        let back = axis.perp();
        OPENINGS[(self.opened.0 - 1) % 4].map(|v| (xyz(axis * v.x + back * v.z, v.y)) * nearer(SET.saturating_sub(n)))
    }

    #[allow(clippy::too_many_arguments)]
    /// A picture of the menus behind the models: `at` in the disc's dots, `from` in parts of the picture.
    fn back(
        &mut self,
        scene: &mut Scene,
        n: u32,
        name: &str,
        at: [f32; 4],
        from: [f32; 4],
        tint: [f32; 4],
        units: f32,
    ) -> Result<()> {
        let id = EFFECTS + 30 + n;
        let [x, y, w, h] = at;
        let far = -700. - 20. * n as f32;
        // It is as large as if it were in the middle of the scene.
        let size = units * (4000. - far) / 4000.;
        let points = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[u, v]| Vertex {
            pos: [(x + w * u - 256.) * 0.625 * size, (120. - y - h * v) * size, far],
            uv: [from[0] + from[2] * u, from[1] + from[3] * v],
            color: tint,
            normal: [0., 0., 1., 0.],
            ..Vertex::default()
        });
        if !self.backs.contains(&n) {
            let im = crate::png(&crate::read(&format!("images/{name}.png"))?)?;
            ensure!(scene::material(id, im.dimensions().into(), Filter::Sharp, &im), "Cannot display {name}");
            let made = scene::mesh(id, id, Surface::Scenery, true, &points, &[0, 2, 1, 0, 3, 2]);
            ensure!(made, "Cannot display {name}");
            self.backs.push(n);
        }
        ensure!(scene::mesh_move(id, &points), "Cannot display {name}");
        scene.meshes.push(id);
        Ok(())
    }
    /// Put the two unskinned busts on a common plane in the UI safe area.
    /// A shallow field of view keeps both portraits front-facing off axis.
    pub fn portraits(
        &mut self,
        data: &Catalog,
        picks: [Pick; 2],
        locked: [bool; 2],
        ticks: [u32; 2],
        aspect: f32,
        duel: bool,
    ) -> Result<()> {
        let units = (aspect * 0.75).min(1.);
        let mut scene = Scene::new([0., 0., 4000.], [0., 0., 0.], 2. * (270f32 / 4000.).atan());
        scene.clip = [3000., 5000.];
        scene.ambient = [0.6; 3];
        scene.lights[0].color = [0.; 3];
        scene.lights[1] = Light { toward: [-0.4, 0.6, 0.69], color: [1.; 3] };
        for (i, pick) in picks.into_iter().enumerate().take(if duel { 2 } else { 1 }) {
            let window = [28. + 280. * i as f32, 40., 176., 115.];
            self.back(&mut scene, i as u32, "select_05_pal02", window, [0., 0., 0.5, 0.5], [1.; 4], units * 2.25)?;
            let tick = ticks[i];
            let dir = if i == 0 { 1. } else { -1. };
            let angle = if locked[i] { 0. } else { -(tick as f32).to_radians() };
            let model = if pick.id < crate::STANDARD {
                let m = self.load(i + 1, data.portrait(pick.id)?)?;
                // How high each is and how large (measured in the running game, as the camera before it).
                let (up, scale) = [
                    (-0.17, 130.),
                    (-0.55, 124.),
                    (-0.05, 96.),
                    (-0.1, 106.),
                    (-0.75, 95.),
                    (-0.58, 110.),
                    (-1.16, 93.),
                    (-0.62, 61.),
                ][pick.id];
                let anchor = Vec3::new(-197. * dir, 56., 0.) * units;
                let mat = Mat4::from_translation(anchor)
                    * Mat4::from_scale(Vec3::new(1., 1.07, 1.) * units * scale)
                    * Mat4::from_translation(Vec3::Y * up)
                    * Mat4::from_rotation_x(-0.1)
                    * Mat4::from_rotation_y(angle);
                m.pose(mat, None, 0.)?;
                m.near(anchor, 10. * scale * units)?;
                m
            } else {
                let m = self.load(i + 1, &data.model(pick).file)?;
                let mat = Mat4::from_scale(Vec3::splat(units))
                    * Mat4::from_translation(Vec3::new(-197. * dir, -60., 0.))
                    * Mat4::from_rotation_y(angle)
                    * Mat4::from_scale(Vec3::splat(215. / m.standing_height));
                m.tick = tick;
                m.run(tick)?;
                m.pose(mat, Some(0), (tick as f32 / 60.) % m.bones.clips[0].seconds.max(0.01))?;
                m
            };
            scene.meshes.extend(model.meshes(false).chain(model.meshes(true)));
        }
        scene::show(Some(scene));
        Ok(())
    }
    /// The face of the tower's boss as it speaks, `shapes` of it mixed.
    pub fn face(&mut self, shapes: [f32; 6], aspect: f32) -> Result<()> {
        if self.shapes.is_empty() {
            for file in ["map_face", "map_face_0", "map_face_1", "map_face_2", "map_face_3", "map_face_4", "map_face_5"]
            {
                self.shapes.push(flat(file)?);
            }
            ensure!(scene::material(TALK, [1, 1], Filter::Sharp, &[255; 4]), "White texture");
            let (points, indices) = &self.shapes[0];
            ensure!(scene::mesh(TALK, TALK, Surface::Scenery, true, points, indices), "Mesh rejected");
        }
        let mut scene = lined();
        scene.background = Some([0; 3]);
        let units = (aspect * 0.75).min(1.);
        let spot = |p: [f32; 3]| {
            [
                (p[0] * SLIM * 43. + (156. - 256.) * 0.625) * units,
                (p[1] * 43. + 120. - 104.) * units,
                p[2] * 43. * units,
            ]
        };
        let mut points = self.shapes[0].0.clone();
        for (n, v) in points.iter_mut().enumerate() {
            let rest = Vec3::from(v.pos);
            v.pos = (rest + (0..6).map(|k| (Vec3::from(self.shapes[k + 1].0[n].pos) - rest) * shapes[k]).sum::<Vec3>())
                .into();
        }
        for tri in points.as_chunks_mut::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(tri[k].pos));
            let normal = (b - a).cross(c - a).normalize_or(Vec3::Z);
            for v in tri {
                (v.color, v.pos) = (lit(normal, Vec3::ONE), spot(v.pos));
            }
        }
        ensure!(scene::mesh_move(TALK, &points), "Cannot pose the face");
        scene.meshes.push(TALK);
        scene::show(Some(scene));
        Ok(())
    }
    /// The ring of signs of the page for the name, the name itself and the floor that runs below.
    pub fn names(&mut self, signs: &[Sign], clock: u32, aspect: f32) -> Result<()> {
        const RING: u32 = EFFECTS + 44;
        const FLOOR: u32 = RING + 1;
        // The most corners the signs can have: the ring's, and a name of the largest sign.
        const ROOM: usize = 3 * 1500;
        // (the floor's columns run far past the disc's picture, for a wide display)
        const ROWS: u32 = 32;
        const COLUMNS: u32 = 48;
        const TILES: u32 = 14;
        if self.signs.is_empty() {
            let glb = model::open(&crate::read("models/name_entry_letters.glb")?)?;
            self.signs = model::pieces(&glb, false)?.into_iter().map(|p| (p.points, p.indices)).collect();
            ensure!(self.signs.len() == 51, "Wrong signs");
            let sky = crate::png(&crate::read("images/entry_07.png")?)?;
            ensure!(scene::material(RING, sky.dimensions().into(), Filter::Sharp, &sky), "Cannot load the signs");
            let tile = crate::png(&crate::read("images/entry_09.png")?)?;
            // (sharp textures repeat to the sides only, and the floor shows a dozen of them one after another)
            let tile = image::RgbaImage::from_fn(128, 128 * TILES, |x, y| *tile.get_pixel(x, y % 128));
            ensure!(scene::material(FLOOR, [128, 128 * TILES], Filter::Sharp, &tile), "Cannot load the floor");
            let none = vec![Vertex::default(); ROOM];
            let indices: Vec<_> = (0..ROOM as u32).collect();
            ensure!(scene::mesh(RING, RING, Surface::Scenery, true, &none, &indices), "Mesh rejected");
            let none = vec![Vertex::default(); ((ROWS + 1) * (COLUMNS + 1)) as usize];
            let corner = |n: u32| (n / COLUMNS) * (COLUMNS + 1) + n % COLUMNS;
            let indices: Vec<_> = (0..ROWS * COLUMNS)
                .flat_map(|n| [0, COLUMNS + 1, 1, 1, COLUMNS + 1, COLUMNS + 2].map(|k| corner(n) + k))
                .collect();
            ensure!(scene::mesh(FLOOR, FLOOR, Surface::Scenery, true, &none, &indices), "Mesh rejected");
        }
        let units = (aspect * 0.75).min(1.);
        // (what lies deeper is that much larger, so that it keeps its place)
        let spot = |at: Vec2, z: f32| {
            let units = units * (4000. - z) / 4000.;
            [(at.x - 256.) * 0.625 * units, (120. - at.y) * units, z]
        };
        let mut points = Vec::with_capacity(ROOM);
        for sign in signs {
            let (corners, indices) = &self.signs[sign.model];
            for &i in indices {
                let v = corners[i as usize];
                let (at, deep) = (sign.put)(v.pos);
                // The ring goes dark blue as it goes away.
                let near = if sign.own { 1. } else { (0.532 / deep - 0.29).clamp(0., 1.) };
                let tint = if sign.own { Vec3::ONE } else { Vec3::new(1.12, 1.11, 0.87) };
                let color = (tint * near + Vec3::Z * 0.32 * (1. - near)).extend(1.).into();
                let z = if sign.own { 100. } else { -100. * deep };
                points.push(Vertex { pos: spot(at, z), color, ..v });
            }
        }
        ensure!(points.len() <= ROOM, "Too many signs");
        points.resize(ROOM, Vertex::default());
        ensure!(scene::mesh_move(RING, &points), "Cannot turn the signs");
        let mut floor = vec![];
        for row in 0..=ROWS {
            for column in 0..=COLUMNS {
                let at = Vec2::new(-512. + 32. * column as f32, 132. + 4. * row as f32);
                // Farther away it loses more light, the same of every color.
                let less = 4.25 * (159. - at.y).max(0.);
                let light = [16., 33., 107.].map(|v: f32| (1. - less / v).max(0.));
                let color = Vec3::from(light).extend(1.).into();
                let [u, v] = crate::names::floor(at.x, at.y, clock);
                let uv = [u, 1. + v / TILES as f32];
                floor.push(Vertex { pos: spot(at, -1000.), uv, color, ..Vertex::default() });
            }
        }
        ensure!(scene::mesh_move(FLOOR, &floor), "Cannot move the floor");
        let mut scene = lined();
        scene.background = Some([0; 3]);
        scene.meshes = vec![FLOOR, RING];
        scene::show(Some(scene));
        Ok(())
    }
    /// The solids of the tower's map. Returns the lines of the frame around the chosen room, in the disc's dots.
    pub fn tower(
        &mut self,
        seat: usize,
        beaten: u16,
        room: usize,
        path: &[usize],
        clock: u32,
        aspect: f32,
    ) -> Result<Vec<[Vec2; 2]>> {
        const FACE: u32 = EFFECTS + 10;
        if self.solid.is_none() {
            ensure!(scene::material(FACE, [1, 1], Filter::Sharp, &[255; 4]), "White texture");
            let ((points, indices), face) = (solid(), flat("map_face")?);
            for n in 0..=11 {
                let (points, indices) = if n == 0 { (&face.0, &face.1) } else { (&points, &indices) };
                ensure!(scene::mesh(FACE + n, FACE, Surface::Scenery, true, points, indices), "Mesh rejected");
            }
            (self.solid, self.face) = (Some(points), Some(face.0));
        }
        let units = (aspect * 0.75).min(1.);
        let mut scene = lined();
        // The clouds pass behind the panel. Before the last boss only their red stays.
        let last = crate::floor(beaten).0 == crate::LEVELS.len() - 1;
        let cold = if last { (1. - (clock as f32 / 60. - 0.2).max(0.) / 1.9).max(0.) } else { 1. };
        let wide = 512. * (aspect * 0.75).max(1.);
        let by = (clock as f32 * 0.25) % wide;
        for n in 0..2 {
            let at = [256. - wide * 0.5 - by + wide * n as f32, 0., wide, 240.];
            self.back(&mut scene, 30 + n, "map_sky", at, [0., 0., 1., 1.], [1., cold, cold, 1.], units)?;
        }
        self.back(&mut scene, 3, "map_frames", [16., 16., 256., 256.], [0., 0., 1., 1.], [1.; 4], units)?;
        let (solid, face) = (self.solid.as_ref().context("No solid")?, self.face.as_ref().context("No face")?);
        // One unit is one line of the disc's picture, and a dot is 0.625 of it wide.
        let mut put = |which: u32, piece: &[Vertex], at: Vec3, turn: Quat, size: f32, color: Vec3| {
            let mat = Mat4::from_scale(Vec3::splat(units))
                * Mat4::from_translation(Vec3::new((at.x - 256.) * 0.625, 120. - at.y, at.z))
                * Mat4::from_scale(Vec3::new(SLIM, 1., 1.) * size)
                * Mat4::from_quat(turn);
            let mut points = piece.to_vec();
            for v in &mut points {
                v.pos = mat.transform_point3(v.pos.into()).into();
                let n = mat.transform_vector3(Vec3::from_slice(&v.normal[..3])).normalize_or(Vec3::Y);
                v.color = if which == 0 { lit(n, color) } else { high(n, color) };
            }
            ensure!(scene::mesh_move(FACE + which, &points), "Cannot pose the map");
            scene.meshes.push(FACE + which);
            Ok(mat)
        };
        let t = clock as f32 / 60.;
        // All is turned as one.
        let turned = Quat::from_rotation_y((90.4 - TURN[1] * t).to_radians())
            * Quat::from_rotation_x(0.17)
            * Quat::from_rotation_z(0.056);
        put(0, face, Vec3::new(198., 53., 0.), Quat::IDENTITY, 43., Vec3::ONE)?;
        let beat = [BEATEN, Vec3::X * 1.25][seat];
        put(11, solid, PORT, turned, SOLID, beat)?;
        let (level, ..) = crate::floor(beaten);
        let mut wire = vec![];
        let mut places = vec![];
        for (floor, rooms) in crate::LEVELS.into_iter().enumerate() {
            let (radius, deep, y) =
                [(50., 5., 169.), (102., 10., 128.), (0., 0., 94.), (0., 0., 50.), (0., 0., 0.)][floor];
            for k in 0..rooms {
                let n = places.len();
                let (sin, cos) = (TURN[0] - TURN[1] * t + 360. * k as f32 / rooms as f32).to_radians().sin_cos();
                let mut at = Vec3::new(293. + radius * sin, y + deep * cos, radius * 0.625 * cos);
                let (mut size, mut color) = (SOLID, if floor == level { Vec3::ONE } else { GREY });
                if beaten >> n & 1 == 1 {
                    color = beat;
                }
                // Before the last boss the fourth level goes away, and something large comes down.
                if last && floor == level - 1 {
                    let near = 1. / (1. + 1.35 * (t - 0.3).max(0.));
                    (size, at.y, color) = (SOLID * near, 80. - 30. * near, GREY);
                    if t > 1.95 {
                        size = 0.;
                    }
                } else if floor == crate::LEVELS.len() - 1 {
                    // It is behind the panel, and as large as if it were not.
                    const FAR: f32 = 1.25;
                    at = Vec3::new(
                        37. * FAR + 256.,
                        ((30.5 * (t - 2.42)).min(81.) - 205.) * FAR + 120.,
                        4000. * (1. - FAR),
                    );
                    (size, color) = (91. * FAR, GREY);
                    if !last {
                        size = 0.;
                    }
                }
                places.push(at);
                let mat = put(n as u32 + 1, solid, at, turned, size, color)?;
                if n == room && !last {
                    let still = mat * Mat4::from_quat(turned.inverse());
                    for turn in [
                        Quat::from_rotation_y(-t * 0.9) * Quat::from_rotation_x(t * 0.4),
                        Quat::from_rotation_z(t * 0.5) * Quat::from_rotation_y(t * 1.3),
                    ] {
                        wire.extend(lines(still * Mat4::from_quat(turn), units));
                    }
                }
            }
        }
        // The way so far, from surface to surface.
        let real = |v: Vec3| Vec3::new((v.x - 256.) * 0.625, 120. - v.y, v.z);
        let mut way =
            [Vertex { color: [0.78, 0.78, 0.75, 1.], normal: [0., 0., 1., 0.], ..Vertex::default() }; 4 * ROOMS];
        let mut from = PORT;
        for (quad, &n) in way.as_chunks_mut::<4>().0.iter_mut().zip(path.iter().filter(|&&n| !last || n < ROOMS - 2)) {
            let (a, b) = (real(from), real(places[n]));
            let along = (b - a).normalize_or_zero() * SOLID * 0.75;
            let wide = Vec3::new(a.y - b.y, b.x - a.x, 0.).normalize_or(Vec3::Y) * 0.5;
            for (v, at) in quad.iter_mut().zip([a + along + wide, b - along + wide, b - along - wide, a + along - wide])
            {
                v.pos = (at * units).into();
            }
            from = places[n];
        }
        if !self.backs.contains(&WAY) {
            let indices: Vec<u32> =
                (0..ROOMS as u32).flat_map(|n| [0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|i| 4 * n + i)).collect();
            ensure!(scene::mesh(EFFECTS + 43, FACE, Surface::Scenery, true, &way, &indices), "Mesh rejected");
            self.backs.push(WAY);
        }
        ensure!(scene::mesh_move(EFFECTS + 43, &way), "Cannot draw the way");
        scene.meshes.push(EFFECTS + 43);
        scene::show(Some(scene));
        Ok(wire)
    }
    pub fn preview(
        &mut self,
        data: &Catalog,
        arena: usize,
        who: Option<Pick>,
        clip: usize,
        clock: u32,
        camera: [f32; 3],
    ) -> Result<u16> {
        self.stage(data, arena, clock)?;
        let [yaw, mut distance, mut offset] = camera;
        let mut center = 0.;
        let mut slot = 0;
        let actors: &[Vec2] = if let Some(pick) = who {
            let def = data.model(pick);
            let model = self.load(1, &def.file)?;
            let scale = model.standing_height / 2.2;
            center = model.standing_height * 0.51;
            distance *= scale;
            offset *= scale;
            ensure!(model.bones.clips.len() == def.clips, "Wrong motion count");
            model.run(clock)?;
            let c = model.bones.clips.get(clip).context("Missing clip")?;
            slot = c.slot;
            model.tick = clock;
            model.pose(Mat4::IDENTITY, Some(clip), (clock as f32 / 60.) % c.seconds.max(0.01))?;
            &[Vec2::ZERO]
        } else {
            &[]
        };
        let direction = Vec2::from_angle(yaw);
        let mid = direction.perp() * offset;
        let aim = xyz(mid, center);
        let height = if who.is_some() { center + 0.35 } else { 6.2 };
        scene::show(Some(self.show(xyz(mid + direction * distance, height), aim, actors, clock)?));
        Ok(slot)
    }
}
