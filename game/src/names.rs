//! The page for the player's name: a ring of signs that turns under a fixed cursor.
use glam::Vec2;
use kumite_sdk::{Key, button};

/// What the ring's letters write. The font has an infinity at `<`, a star at `>`, and the signs of Mars and Venus in
/// the square brackets.
const SIGNS: &[u8; 48] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.-()^_:;[]<>";
const BACK: usize = SIGNS.len();
const END: usize = BACK + 1;
const COUNT: usize = END + 1;
pub const LONGEST: usize = 8;
/// The ticks of one step, and those a key is held before it repeats.
const STEP: u32 = 5;
const WAIT: u32 = 30;
/// The place of a sign on the ring in degrees, and its model on the disc.
fn place(n: usize) -> (f32, usize) {
    match n {
        END => (-8.324, 39),
        BACK => (-15.545, 38),
        // (the disc's 42nd is a plain block)
        n => (
            n as f32 * 7.033,
            n + if n < 38 {
                0
            } else if n < 40 {
                2
            } else {
                3
            },
        ),
    }
}

#[derive(Default)]
pub struct Names {
    pub name: String,
    at: usize,
    /// How far the ring still is from its place, in degrees, and the ticks it needs.
    left: (f32, u32),
    held: u32,
    /// Ticks since the last letter.
    fresh: u32,
}
/// A sign as it is shown: its model, and where a point of it goes: the disc's dots and the depth.
pub struct Sign {
    pub model: usize,
    pub put: Box<dyn Fn([f32; 3]) -> (Vec2, f32)>,
    /// A letter of the name, not of the ring.
    pub own: bool,
}
impl Names {
    pub fn chosen(&self) -> usize {
        self.at
    }
    fn turn(&mut self, to: usize) {
        let by = (place(to).0 - place(self.at).0 + 180.).rem_euclid(360.) - 180.;
        (self.at, self.left) = (to, (by, STEP));
    }
    /// Returns whether the name is done.
    pub fn step(&mut self, key: Option<Key>, pads: u16) -> bool {
        self.fresh += 1;
        self.left.1 = self.left.1.saturating_sub(1);
        let side = match (pads & button::LEFT != 0, pads & button::RIGHT != 0) {
            (true, false) => 1,
            (false, true) => COUNT - 1,
            _ => 0,
        };
        if side == 0 {
            self.held = 0;
        } else {
            if self.held == 0 || self.held >= WAIT && (self.held - WAIT).is_multiple_of(STEP) {
                self.turn((self.at + side) % COUNT);
            }
            self.held += 1;
        }
        match key {
            Some(Key::Start | Key::Button(_)) => match self.at {
                END => return true,
                BACK => _ = self.name.pop(),
                n => {
                    self.name.push(char::from(SIGNS[n]));
                    self.fresh = 0;
                    if self.name.len() == LONGEST {
                        (self.at, self.left) = (END, (0., 0));
                    }
                }
            },
            Some(Key::Back) => _ = self.name.pop(),
            _ => {}
        }
        false
    }
    /// All signs on the display, measured against the disc.
    pub fn signs(&self) -> Vec<Sign> {
        let now = place(self.at).0 - self.left.0 * self.left.1 as f32 / STEP as f32;
        let ring = (0..COUNT).map(|n| {
            let (angle, model) = place(n);
            Sign { model, own: false, put: Box::new(move |p| ring((angle - now).to_radians(), p)) }
        });
        let last = self.name.len().wrapping_sub(1);
        let name = self.name.bytes().enumerate().filter_map(|(i, b)| {
            // The last letter comes flying from far away.
            let far = if i == last { 64. * 0.75f32.powi(self.fresh.min(99) as i32) } else { 0. };
            let size = 1. / (1. + far);
            let at = Vec2::new(-166.5 + 48.4 * i as f32, 13.5);
            let put =
                move |p: [f32; 3]| (Vec2::new(256., 120.) + (at + Vec2::new(190. * p[0], -113. * p[1])) * size, 0.);
            let model = place(SIGNS.iter().position(|&s| s == b)?).1;
            Some(Sign { model, own: true, put: Box::new(put) })
        });
        ring.chain(name).collect()
    }
}
/// Where the camera sees a point of a sign that stands on the ring.
fn ring(angle: f32, p: [f32; 3]) -> (Vec2, f32) {
    const EYE: [f32; 2] = [0.43, 1.363];
    const LENS: f32 = 126.435;
    let ((ps, pc), (ls, lc)) = (0.096f32.sin_cos(), 0.198f32.sin_cos());
    let high = p[1] * 0.631;
    let out = 1. + high * ls;
    let (x, y, z) = (p[0] * 0.631 * 0.85 + out * angle.sin(), high * lc - EYE[0], EYE[1] - out * angle.cos());
    let (up, deep) = (y * pc + z * ps, z * pc - y * ps);
    (Vec2::new(256. + LENS * 1.6 * x / deep, 85.05 - LENS * up / deep), deep)
}
/// Which tile of the floor a dot of the display shows, `clock` ticks after the page came.
pub fn floor(x: f32, y: f32, clock: u32) -> [f32; 2] {
    let w = y + 79.05;
    [(x - 255.5) / (0.6405 * w) + 0.0168, -(2316.8 / w + 0.7456 + (clock % 100) as f32 / 100.)]
}
/// How orange the cursors' green is, 0 to 9: it comes and goes.
pub fn glow(clock: u32) -> usize {
    const RISE: [u32; 9] = [65, 76, 85, 92, 97, 102, 107, 112, 117];
    const FALL: [u32; 7] = [153, 156, 159, 164, 171, 180, 191];
    let t = clock % 204;
    RISE.iter().filter(|&&n| t >= n).count() - FALL.iter().filter(|&&n| t >= n).count()
}

#[test]
fn a_name_is_written() {
    let mut n = Names::default();
    let press = |n: &mut Names, pads| {
        n.step(None, pads);
        (0..STEP).for_each(|_| _ = n.step(None, 0));
    };
    let typed = |n: &mut Names| n.step(Some(Key::Button(2)), 0);
    press(&mut n, button::LEFT);
    assert!(!typed(&mut n) && n.name == "B");
    press(&mut n, button::RIGHT);
    press(&mut n, button::RIGHT);
    press(&mut n, button::RIGHT);
    assert!(!typed(&mut n) && n.name.is_empty());
    press(&mut n, button::RIGHT);
    assert!(!typed(&mut n) && n.name == ">");
    press(&mut n, button::LEFT);
    press(&mut n, button::LEFT);
    assert!(typed(&mut n), "END");
    press(&mut n, button::LEFT);
    for _ in 1..LONGEST {
        typed(&mut n);
    }
    assert_eq!((n.name.as_str(), n.at), (">AAAAAAA", END));
    // The chosen sign stands in the cursor.
    let (at, _) = (n.signs()[END].put)([0.; 3]);
    assert!((at - Vec2::new(256., 208.)).length() < 3., "{at}");
    // A held key waits, then runs.
    let from = n.at;
    (0..WAIT + STEP + 1).for_each(|_| _ = n.step(None, button::LEFT));
    assert_eq!(n.at, (from + 3) % COUNT);
    assert_eq!([0, 64, 65, 117, 152, 153, 203].map(glow), [0, 0, 1, 9, 9, 8, 2]);
}
