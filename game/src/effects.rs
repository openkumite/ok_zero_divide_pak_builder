//! The disc's own effects: where each animation plays, how each sound is played, and what a blow sets off. They move in
//! the steps of the fight, but nothing in the fight depends on them.
use anyhow::{Context, Result};
use glam::{Vec2, Vec3};
use kumite_sdk::{self as sdk, SoundFile, scene::Vertex};

/// The animations of the disc's list.
/// How many steps the tenth arena's lines flash.
pub const JOLT: u8 = 8;
pub const SPARKS: u8 = 0;
pub const CHIP: u8 = 1;
pub const PUFF: u8 = 2;
pub const BURST: u8 = 3;
pub const RAY: u8 = 5;
pub const TRAIL: u8 = 6;
pub const BLAST: u8 = 7;
const DROP: u8 = 9;
const SPLASH: u8 = 10;
pub const FLAME: u8 = 11;
pub const FOAM: u8 = 12;
const BIRD: u8 = 14;
const NECK: u8 = 15;
const FIRE: u8 = 16;
/// One of the picture's lines in metres, and one of its columns: the disc draws 512 of them across the screen.
const TALL: f32 = 0.018;
const WIDE: f32 = TALL * 0.625;
/// What a falling chip gains in a step.
const WEIGHT: f32 = 0.011;
/// The sprites a picture can hold.
pub const MOST: usize = 160;

#[derive(Clone, Copy)]
pub struct Spark {
    pub kind: u8,
    pub age: u8,
    pub place: Vec3,
    /// Metres a step.
    pub speed: Vec3,
    pub size: f32,
    /// Steps until it shows.
    pub wait: u8,
    /// Steps until a flame stands still.
    pub stop: u8,
}
/// What is left of the speed of something of this age that slows evenly until it stands still.
pub fn slowing(age: u8, stop: u8) -> f32 {
    if age < stop { 1. - 1. / f32::from(stop + 1 - age) } else { 0. }
}
impl Spark {
    pub fn new(kind: u8, place: Vec3, speed: Vec3) -> Self {
        Self { kind, age: 0, place, speed, size: 1., wait: 0, stop: 0 }
    }
    fn life(&self) -> u8 {
        match self.kind {
            SPARKS | TRAIL => 6,
            CHIP => 24,
            PUFF => 8,
            BURST => 14,
            RAY => 40,
            FLAME => 31,
            _ => 20,
        }
    }
    fn step(&mut self) -> bool {
        if self.wait > 0 {
            self.wait -= 1;
            return true;
        }
        self.age += 1;
        self.place += self.speed;
        if self.kind == FLAME {
            self.speed *= slowing(self.age, self.stop);
        }
        if self.kind == PUFF {
            self.speed *= 0.9;
        }
        if self.kind == CHIP {
            self.speed.y -= WEIGHT;
            if self.place.y < 0.02 && self.speed.y < 0. {
                self.speed *= Vec3::new(0.5, -0.4, 0.5);
            }
        }
        self.age < self.life()
    }
}

/// What lives in an arena, `ticks` into the round.
pub fn scenery(arena: usize, ticks: u32) -> Vec<Spark> {
    let seconds = ticks as f32 / 60.;
    // Far sprites are as large as the disc's: one of the picture's lines each.
    let far = |kind, age: u32, at: [f32; 3], distance: f32| Spark {
        age: age as u8,
        size: distance / 256. / TALL,
        ..Spark::new(kind, Vec3::from(at), Vec3::ZERO)
    };
    // Around the ring, 0 behind it, to the left as time passes.
    let round = |kind, age, degrees: f32, distance: f32, y| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        far(kind, age, [sin * distance, y, -cos * distance], distance)
    };
    match arena {
        5 => {
            let bird = |(n, degrees): (u32, f32)| {
                let y = 17.5 + (seconds * 0.4 + n as f32 * 2.1).sin() * 1.5;
                round(BIRD, (ticks / 2 + n * 11) % 34, degrees - seconds * 7.8, 60., y)
            };
            let birds = [(0, 40.), (1, 66.), (2, 150.), (3, 176.), (4, 205.), (5, 300.)].into_iter().map(bird);
            birds.chain([round(NECK, ticks / 2 % 30, 90. - seconds * 2.65, 100., 1.7)]).collect()
        }
        6 => {
            let fire = |(n, [x, z]): (u32, [f32; 2])| far(FIRE, (ticks / 2 + n * 5) % 12, [x, 11.45, z], 32.);
            let corners = [[-1., -1.], [-1., 1.], [1., -1.], [1., 1.]].map(|c| c.map(|c: f32| c * 27.34));
            (0..).zip(corners).map(fire).collect()
        }
        7 => {
            // Water drips from somewhere above.
            let (n, step) = (ticks / 2 / 40, ticks / 2 % 40);
            let (sin, cos) = (n as f32 * 2.4).sin_cos();
            let [x, z] = [sin, cos].map(|v| v * (1. + (n * 7 % 11) as f32 * 0.4));
            let small =
                |kind, age, y| Spark { size: 0.5, ..Spark { age, ..Spark::new(kind, Vec3::new(x, y, z), Vec3::ZERO) } };
            match step {
                0..18 => vec![small(DROP, step as u8, 6.3 - step as f32 * 0.35)],
                18..27 => vec![small(SPLASH, step as u8 - 18, 0.08)],
                _ => vec![],
            }
        }
        _ => vec![],
    }
}

/// A unit torn off a fighter.
#[derive(Clone, Copy)]
pub struct Shard {
    pub part: usize,
    pub age: u8,
    pub place: Vec3,
    pub speed: Vec3,
}

#[derive(Clone, Default)]
pub struct Effects {
    pub sparks: Vec<Spark>,
    /// Of each fighter the last one.
    pub shards: [Option<Shard>; crate::player::MOST],
    seed: u32,
    /// Steps left of the flash of the tenth arena's lines.
    pub jolt: u8,
}
impl Effects {
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }
    fn way(&mut self) -> Vec3 {
        let turn = Vec2::from_angle(self.random() * std::f32::consts::TAU);
        let up = self.random() * 1.4 - 0.5;
        Vec3::new(turn.x, up, turn.y).normalize_or(Vec3::Y)
    }
    pub fn step(&mut self) {
        self.jolt = self.jolt.saturating_sub(1);
        self.sparks.retain_mut(Spark::step);
        for shard in &mut self.shards {
            if let Some(s) = shard {
                s.age += 1;
                s.place += s.speed;
                s.speed.y -= WEIGHT;
                if s.age > 45 {
                    *shard = None;
                }
            }
        }
    }
    pub fn add(&mut self, kind: u8, place: Vec3, speed: Vec3) {
        self.later(0, kind, place, speed);
    }
    /// A puff of a breath.
    pub fn flame(&mut self, place: Vec3, speed: Vec3, stop: u8) {
        if self.sparks.len() < MOST {
            self.sparks.push(Spark { stop, ..Spark::new(FLAME, place, speed) });
        }
    }
    /// Takes away the flame that burned someone here.
    pub fn douse(&mut self, at: Vec3) {
        let far = |s: &Spark| s.place.distance_squared(at);
        let flames = self.sparks.iter().enumerate().filter(|(_, s)| s.kind == FLAME);
        if let Some((i, _)) = flames.min_by(|a, b| far(a.1).total_cmp(&far(b.1))) {
            self.sparks.remove(i);
        }
    }
    /// One that shows `wait` steps from now.
    fn later(&mut self, wait: u8, kind: u8, place: Vec3, speed: Vec3) {
        if self.sparks.len() < MOST {
            self.sparks.push(Spark { wait, ..Spark::new(kind, place, speed) });
        }
    }
    /// Five puffs, or for one that falls a burst and a few puffs around it, late ones too.
    pub fn hit(&mut self, at: Vec3, down: bool) {
        self.jolt = JOLT;
        self.burst(at, down, 1.);
    }
    /// One lands out of the ring: the burst is as large as the far sprites, and nearer, so the ground does not cut it.
    pub fn land(&mut self, at: Vec3, eye: Vec3) {
        let near = at.lerp(eye, 0.1);
        self.burst(near, true, near.distance(eye) / 256. / TALL);
    }
    fn burst(&mut self, at: Vec3, down: bool, size: f32) {
        let chip = self.way() * 0.06;
        self.add(CHIP, at, chip);
        if down {
            if self.sparks.len() < MOST {
                self.sparks.push(Spark { wait: 2, size, ..Spark::new(BURST, at, Vec3::ZERO) });
            }
            for wait in [1, 7, 15] {
                let way = self.way();
                self.later(wait, PUFF, at + way * 1.1, way * 0.03);
            }
            return;
        }
        for wait in [1, 1, 2, 2, 2] {
            let way = self.way() * (0.6 + 0.6 * self.random());
            self.later(wait, PUFF, at + way * 0.35 * f32::from(wait - 1), way * 0.11);
        }
    }
    pub fn guard(&mut self, at: Vec3) {
        self.later(1, SPARKS, at, Vec3::ZERO);
    }
    /// A shot bursts three times at once, and twice more behind.
    pub fn blast(&mut self, at: Vec3) {
        for (wait, n) in [(0, 3), (5, 2)] {
            for _ in 0..n {
                let place = at + self.way() * 0.4;
                self.later(wait, BURST, place, Vec3::ZERO);
            }
        }
    }
    /// A unit flies off `who`, away from the blow.
    pub fn tear(&mut self, who: usize, part: usize, at: Vec3, away: Vec2) {
        self.add(BLAST, at, Vec3::ZERO);
        let speed = Vec3::new(away.x * 0.05, 0.16, away.y * 0.05);
        self.shards[who] = Some(Shard { part, age: 0, place: at, speed });
    }
    /// A broken unit loses sparks.
    pub fn leak(&mut self, at: Vec3) {
        let way = self.way() * 0.015;
        self.add(CHIP, at, way);
    }
    /// The beaten one goes up in rays of light.
    pub fn rays(&mut self, at: Vec3) {
        for _ in 0..3 {
            let [x, z] = [0; 2].map(|_| (self.random() - 0.5) * 2.2);
            self.add(RAY, at + Vec3::new(x, 0.2, z), Vec3::Y * 0.34);
        }
    }
}

/// How the sheet's pictures follow each other.
pub struct Sheet {
    kinds: Vec<Vec<[i16; 10]>>,
}
impl Sheet {
    pub fn load() -> Result<Self> {
        Self::parse(&crate::read("rules/effects.bin")?)
    }
    pub fn parse(data: &[u8]) -> Result<Self> {
        let words: Vec<_> = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        let mut rest = &words[..];
        let mut kinds = vec![];
        while let Some((&n, after)) = rest.split_first() {
            let n = usize::try_from(n)?;
            let frames = after.get(..n * 10).context("The effects are cut short")?;
            kinds.push(frames.as_chunks().0.to_vec());
            rest = &after[n * 10..];
        }
        anyhow::ensure!(kinds.len() == 17 && kinds.iter().all(|k| !k.is_empty()), "Effects are missing");
        Ok(Self { kinds })
    }
    /// The squares of all sprites, two each: its solid colours and those that may be blended. Those that cover and
    /// those that shine are apart. `right` and `up` are the picture's.
    pub fn quads(&self, sparks: &[Spark], mix: f32, right: Vec3, up: Vec3) -> [Vec<Vertex>; 2] {
        let mut out = [vec![], vec![]];
        for s in sparks.iter().filter(|s| s.wait == 0) {
            let frames = &self.kinds[usize::from(s.kind)];
            let [page, flags, x, y, w, h, u, v, uw, vh] = frames[usize::from(s.age) % frames.len()];
            let solid = (0, [1.; 4]);
            let blended = match flags >> 4 & 7 {
                0 => solid,
                1 => (0, [1., 1., 1., 0.5]),
                3 => (1, [1.; 4]),
                _ => (1, [0.25, 0.25, 0.25, 1.]),
            };
            let at = s.place - s.speed * (1. - mix);
            let corner = |half: f32, color, across: bool, down: bool| {
                let part = |from: i16, size: i16, on: bool| f32::from(from + if on { size } else { 0 });
                let pos = at + right * part(x, w, across) * WIDE * s.size - up * part(y, h, down) * TALL * s.size;
                let uv = [
                    (f32::from(page % 4) * 256. + part(u, uw, across)) / 2048. + half,
                    (f32::from(page / 4) * 256. + part(v, vh, down)) / 1024.,
                ];
                Vertex { pos: pos.into(), uv, color, material: [1.; 4], normal: [0.; 4] }
            };
            for (half, (shines, color)) in [(0., solid), (0.5, blended)] {
                let sides = [(false, false), (true, false), (true, true), (false, true)];
                out[shines].extend(sides.map(|(across, down)| corner(half, color, across, down)));
            }
        }
        out
    }
}

/// How the disc plays the sounds of blows and moves: a sample, its volume and its pitch.
pub struct Sounds(Vec<[i16; 3]>);
/// Those of blows; the moves name the ones from 7 on.
pub const HIT: u8 = 0;
pub const LOW: u8 = 1;
pub const FELLED: u8 = 2;
pub const GUARDED: u8 = 3;
pub const GROUND: u8 = 6;
/// A breath that burns; the disc's table leaves its sample out.
pub const BURN: u8 = 255;
impl Sounds {
    pub fn load() -> Result<Self> {
        Ok(Self::parse(&crate::read("rules/sounds.bin")?))
    }
    pub fn parse(data: &[u8]) -> Self {
        let words: Vec<_> = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        Self(words.as_chunks().0.to_vec())
    }
    /// The file, how loud and how fast.
    pub fn of(&self, id: u8) -> Option<(String, f32, f32)> {
        let &[sample, volume, pitch] = if id == BURN { &[7, -1, -1] } else { self.0.get(usize::from(id))? };
        let volume = if volume < 0 { 0.33 } else { f32::from(volume) / 29000. };
        let speed = if pitch < 0 { 1. } else { f32::from(pitch) / 4096. * 44100. / rate(sample) };
        Some((format!("sounds/effect_{sample:02}.flac"), volume, speed))
    }
    pub fn play(&self, id: u8) {
        let Some((path, volume, speed)) = self.of(id) else { return };
        sdk::sound_file(SoundFile { path: &format!("assets/{path}"), volume, speed, voice: None, loop_at: None });
    }
}
/// Of the files that are played at another pitch than their own.
fn rate(sample: i16) -> f32 {
    if sample == 10 { 22050. } else { 16005. }
}
