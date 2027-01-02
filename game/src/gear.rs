//! What hangs on a fighter without a bone of its own: tails, flaps, belts, drills.

use glam::{Mat3, Mat4, Quat, Vec3};

/// How it moves.
#[derive(Clone, Copy)]
pub enum Hold {
    /// Swings, and leans towards its rest with a strength from 0 to 1; how much of the body's slope it takes.
    Swing(f32, f32),
    /// Swings on a hinge, and never into the body.
    Flap,
    /// Turns around the way it points, so much each tick.
    Spin(f32),
}
/// A row of the disc's spare objects, each at the end of the one before.
pub struct Gear {
    /// The bone that carries it.
    joint: usize,
    /// Its place, the way it points and its outer side, while the fighter stands straight.
    root: [f32; 3],
    way: [f32; 3],
    out: [f32; 3],
    /// Each object and its length.
    pub links: &'static [(usize, f32)],
    hold: Hold,
    /// The disc's shadow shows it.
    pub cast: bool,
}

const TAIL: [(usize, f32); 7] = [(0, 0.2), (0, 0.2), (0, 0.2), (0, 0.2), (0, 0.2), (0, 0.2), (1, 0.2)];
const BELT: [(usize, f32); 2] = [(0, 0.21), (1, 0.27)];
const FEELER: [(usize, f32); 3] = [(0, 0.54), (1, 0.54), (2, 0.54)];
const DOWN: [f32; 3] = [0., -1., 0.];
const FRONT: [f32; 3] = [0., 0., 1.];
const BACK: [f32; 3] = [0., 0., -1.];

const fn flap(root: [f32; 3], out: [f32; 3], links: &'static [(usize, f32)]) -> Gear {
    Gear { joint: 0, root, way: DOWN, out, links, hold: Hold::Flap, cast: true }
}
const fn drill(joint: usize, root: [f32; 3], way: [f32; 3], links: &'static [(usize, f32)]) -> Gear {
    Gear { joint, root, way, out: FRONT, links, hold: Hold::Spin(0.0491), cast: true }
}
const fn feeler(x: f32, y: f32, way: [f32; 3]) -> Gear {
    Gear {
        joint: 2,
        root: [x, y, -0.42],
        way,
        out: [0., 1., 0.],
        links: &FEELER,
        hold: Hold::Swing(0.2, 1.),
        cast: false,
    }
}

static IO: [Gear; 1] = [Gear {
    joint: 0,
    root: [0., -0.055, -0.2],
    way: [0., 0.5, -1.],
    out: [0., 1., 0.],
    links: &TAIL,
    hold: Hold::Swing(0.1, 0.3),
    cast: false,
}];
static EOS: [Gear; 3] = [
    flap([0., -0.05, -0.215], BACK, &[(2, 0.47)]),
    flap([-0.04, -0.15, 0.25], FRONT, &BELT),
    flap([0.04, -0.15, 0.25], FRONT, &BELT),
];
static CYGNUS: [Gear; 2] = [
    flap([0., -0.1, 0.16], FRONT, &[(0, 0.11), (1, 0.17), (2, 0.28)]),
    flap([0., -0.06, -0.2], BACK, &[(3, 0.11), (4, 0.17), (5, 0.26)]),
];
static NEREID: [Gear; 3] = [
    drill(3, [0., 0.395, 0.445], FRONT, &[(0, 0.24)]),
    drill(24, [-0.64, -1.09, -0.445], DOWN, &[(1, 0.38)]),
    drill(27, [0.64, -1.09, -0.445], DOWN, &[(2, 0.38)]),
];
static ZULU: [Gear; 4] = [
    feeler(-0.05, 0.52, [-0.5, 0.15, -1.1]),
    feeler(0.05, 0.52, [0.5, 0.15, -1.1]),
    feeler(-0.05, 0.42, [-0.6, -0.5, -0.64]),
    feeler(0.05, 0.42, [0.6, -0.5, -0.64]),
];
static XTAL: [Gear; 1] = [Gear {
    joint: 0,
    root: [0., -0.95, -0.55],
    way: [0., -0.6, -1.],
    out: [0., 1., 0.],
    links: &[(14, 0.34), (14, 0.34), (14, 0.34), (14, 0.34), (15, 0.34)],
    hold: Hold::Swing(0.05, 1.),
    cast: false,
}];

/// What a fighter's model wears.
pub fn of(file: &str) -> &'static [Gear] {
    match file.rsplit('/').next().and_then(|f| f.split_once('_')) {
        Some((name, "1.glb" | "2.glb")) => match name {
            "io" => &IO,
            "eos" => &EOS,
            "cygnus" => &CYGNUS,
            "nereid" => &NEREID,
            "zulu" => &ZULU,
            "xtal" => &XTAL,
            _ => &[],
        },
        _ => &[],
    }
}

/// The gear of one fighter as it is now.
#[derive(Default)]
pub struct Worn {
    gear: &'static [Gear],
    /// Of each row its ends, now and a tick ago.
    rows: Vec<Vec<[Vec3; 2]>>,
    tick: Option<u32>,
}
/// Each tick a thing falls so much faster, and keeps so much of its speed.
const FALL: f32 = 0.005;
const KEEP: f32 = 0.85;
/// How much of its root's movement it takes at once.
const PULL: f32 = 0.7;

impl Worn {
    pub fn new(gear: &'static [Gear]) -> Self {
        Self { gear, rows: vec![vec![]; gear.len()], tick: None }
    }
    /// The place of every link, row after row. `skin` is where each bone takes the standing body.
    pub fn hang(&mut self, skin: &[Mat4], tick: u32) -> Vec<Mat4> {
        // After a pause or a jump in time it has come to rest.
        let gone = self.tick.map_or(u32::MAX, |t| tick.wrapping_sub(t));
        self.tick = Some(tick);
        let (steps, fresh) = if gone > 30 { (90, true) } else { (gone, false) };
        let mut all = vec![];
        for (g, row) in self.gear.iter().zip(&mut self.rows) {
            let body = skin[g.joint];
            let size = body.x_axis.truncate().length();
            let root = body.transform_point3(g.root.into());
            let [mut way, out] = [g.way, g.out].map(|v| body.transform_vector3(v.into()).normalize_or_zero());
            if let Hold::Swing(_, slope) = g.hold {
                way.y *= slope;
                way = way.normalize_or(Vec3::NEG_Y);
            }
            if let Hold::Spin(speed) = g.hold {
                let turn = Quat::from_axis_angle(g.way.into(), tick as f32 * speed);
                all.push(body * Mat4::from_rotation_translation(turn, g.root.into()));
                continue;
            }
            if fresh || row.is_empty() {
                let mut at = root;
                *row = vec![[at; 2]];
                row.extend(g.links.iter().map(|l| {
                    at += way * l.1 * size;
                    [at; 2]
                }));
            }
            let from = row[0][0];
            for step in 1..=steps {
                row[0] = [from.lerp(root, step as f32 / steps as f32), row[0][0]];
                let mut rest = way;
                for (i, &(_, long)) in g.links.iter().enumerate() {
                    let (long, base, [now, old]) = (long * size, row[i][0], row[i + 1]);
                    let pulled = (base - row[i][1]) * PULL;
                    let mut next = now + pulled + (now - old - pulled) * KEEP - Vec3::Y * FALL * size;
                    if let Hold::Swing(hold, _) = g.hold {
                        next = next.lerp(base + rest * long, hold);
                    }
                    let mut line = (next - base).normalize_or(rest);
                    if let Hold::Flap = g.hold {
                        // The hinge lets it out, not aside and not into the body.
                        let side = way.cross(out);
                        line -= side * line.dot(side);
                        line += out * (-line.dot(out)).max(0.);
                        line = line.normalize_or(rest);
                    }
                    next = base + line * long;
                    // On the floor, if it is a fight's.
                    if size > 0.99 && size < 1.01 && base.y > 0. && next.y < 0.03 {
                        let down = (base.y - 0.03).min(long);
                        let flat = Vec3::new(line.x, 0., line.z)
                            .normalize_or(Vec3::new(way.x, 0., way.z).normalize_or(Vec3::X));
                        next = base - Vec3::Y * down + flat * (long * long - down * down).max(0.).sqrt();
                        line = (next - base) / long;
                    }
                    row[i + 1] = [next, now];
                    rest = line;
                }
            }
            row[0] = [root; 2];
            let mut at = root;
            // The disc has every flap with its front side to the front.
            let face = if let Hold::Flap = g.hold { body.z_axis.truncate().normalize_or_zero() } else { out };
            for (ends, l) in row.windows(2).zip(g.links) {
                let x = (ends[1][0] - ends[0][0]).normalize_or(way);
                let y = face.cross(x).normalize_or(way.cross(out));
                let turn = Mat3::from_cols(x, y, x.cross(y)) * size;
                all.push(Mat4::from_translation(at) * Mat4::from_mat3(turn));
                at += x * l.1 * size;
            }
        }
        all
    }
}
