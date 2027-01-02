//! The disc's own fighting rules, as `src/rules.rs` of the builder writes them: commands, moves, the volumes that hit
//! and get hit, and the paired motions of throws. Angles are 4096 a turn, lengths 256 a metre, times 30 a second.
use anyhow::{Context, Result, ensure};
use std::{cell::RefCell, sync::Arc};

/// The longest leap to the opponent, in units.
pub const HOMING: f32 = 3000.;
pub const UNIT: f32 = 1. / 256.;
/// The bits of a pad as the disc's commands name them.
pub mod pad {
    pub const PUNCH: u16 = 0x20;
    pub const KICK: u16 = 0x40;
    pub const GUARD: u16 = 0x80;
    pub const UP: u16 = 0x1000;
    pub const FORWARD: u16 = 0x2000;
    pub const DOWN: u16 = 0x4000;
    pub const BACK: u16 = 0x8000;
}

pub struct Step {
    pub window: u16,
    /// -1: pressed; otherwise the ticks it must be held.
    pub hold: i16,
    pub masks: Vec<u16>,
}
/// Its steps, the latest first, and the moves it turns into others.
pub struct Command {
    pub steps: Vec<Step>,
    pub pairs: Vec<[u16; 2]>,
}
impl Command {
    /// Whether the pad did this; `held(n)` is what was held `n` ticks ago.
    pub fn done(&self, held: impl Fn(usize) -> u16) -> bool {
        let mut start = 0;
        for step in &self.steps {
            let mut end = start;
            for &mask in &step.masks {
                let on = |p: u16| if mask & 0xf000 != 0 { p & 0xf000 == mask } else { p & mask == mask };
                let mut at = start;
                let mut count = 0;
                loop {
                    if step.hold > 0 && count == step.hold {
                        break;
                    }
                    if at - start == usize::from(step.window) {
                        return false;
                    }
                    let now = on(held(at));
                    at += 1;
                    if step.hold < 0 {
                        if count == 1 && !now {
                            break;
                        }
                        count |= i16::from(now);
                    } else {
                        count = if now { count + 1 } else { 0 };
                    }
                }
                end = at - 1;
            }
            start = end;
        }
        true
    }
    /// How the move list writes it: U D F B for the directions, G P K for the buttons.
    fn label(&self) -> String {
        let mut out = String::new();
        let mut held = false;
        for step in self.steps.iter().rev() {
            let all = step.masks.iter().fold(0, |a, m| a | m);
            let names = [
                (pad::UP, "U"),
                (pad::DOWN, "D"),
                (pad::FORWARD, "F"),
                (pad::BACK, "B"),
                (pad::GUARD, "G"),
                (pad::PUNCH, "P"),
                (pad::KICK, "K"),
            ];
            let text = names.iter().filter(|n| all & n.0 != 0).map(|n| n.1).collect::<Vec<_>>().join("+");
            if text.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push(if held && all & 0xf000 == 0 { '+' } else { ' ' });
            }
            out += &text;
            held = step.hold > 0;
        }
        out
    }
    /// The pads that do it, from the first to the last tick.
    pub fn inputs(&self) -> Vec<u16> {
        let mut out = Vec::new();
        for step in self.steps.iter().rev() {
            let all = step.masks.iter().fold(0, |a, m| a | m);
            if step.hold < 0 {
                // Buttons are pressed over a direction still held.
                let under = if all & 0xf000 == 0 { out.last().copied().unwrap_or(0) & 0xf000 } else { 0 };
                out.extend([under, under | all]);
            } else {
                out.extend(std::iter::repeat_n(all, step.hold.max(1) as usize));
            }
        }
        out
    }
}

pub struct Move {
    fields: [i16; 22],
    /// What follows, by the direction held: none, up, then clockwise.
    pub next: [i16; 9],
    cancels: Vec<i16>,
}
#[rustfmt::skip]
impl Move {
    fn word(&self, i: usize) -> u16 { self.fields[i] as u16 }
    pub fn clip(&self) -> usize { usize::from(self.word(0)) }
    /// 0: with its motion; 1: on landing; 2: when the balance is back.
    pub fn end(&self) -> i16 { self.fields[1] }
    pub fn after(&self) -> u16 { self.word(2) }
    pub fn lift(&self) -> i16 { self.fields[3] }
    /// Which of DRACO's three breaths it is: ahead, up or low.
    pub fn breath(&self) -> Option<usize> { (self.word(4) >> 8 == 0x82).then_some(usize::from(self.word(4) & 255)) }
    pub fn speed(&self) -> i16 { self.fields[5] }
    pub fn heading(&self) -> i32 { self.fields[6].into() }
    pub fn flags(&self) -> u16 { self.word(7) }
    pub fn range(&self) -> i16 { self.fields[8] }
    pub fn extra(&self) -> usize { usize::from(self.word(9)) }
    pub fn marks(&self) -> u16 { self.word(10) }
    pub fn breaks(&self) -> u16 { self.word(11) }
    pub fn life(&self) -> i32 { self.fields[12].into() }
    pub fn kind(&self) -> u16 { self.word(13) }
    pub fn balance(&self) -> i32 { self.fields[14].into() }
    pub fn gravity(&self) -> i16 { self.fields[15] }
    pub fn id(&self) -> i16 { self.fields[16] }
    pub fn class(&self) -> u16 { self.word(17) }
    /// A sound and the step it comes at.
    pub fn sound(&self) -> Option<(u8, u16)> { Some(((self.word(18) >> 8) as u8, self.word(18) & 255)).filter(|s| s.0 > 0) }
    pub fn launch(&self) -> [i16; 2] { [self.fields[20], self.fields[21]] }
    pub fn throws(&self) -> bool { self.flags() & 0x8000 != 0 }
    pub fn shoots(&self) -> bool { self.flags() & 0x4000 != 0 }
    pub fn attacks(&self) -> bool { self.class() & 0x8000 != 0 || self.throws() || self.shoots() }
    /// A leap that lands on the opponent, from as far as `HOMING`.
    pub fn homes(&self) -> bool { self.kind() & 8 != 0 }
    /// Whether it may cut `other` short.
    pub fn cancels(&self, other: u16) -> bool { self.cancels.contains(&(other as i16)) }
}

pub struct Clip {
    /// The converter's animation: moves can share one.
    pub slot: u16,
    pub ticks: u16,
    pub turn: i16,
    root: Vec<[i16; 2]>,
    rooted: bool,
    at: usize,
}
impl Clip {
    /// The ground covered at a tick, to the right and forward; none when the move's own speed counts.
    pub fn root(&self, tick: u16) -> Option<[f32; 2]> {
        self.rooted.then(|| self.root.get(usize::from(tick)).map_or([0.; 2], |v| v.map(f32::from)))
    }
}

/// What an attack does, read off its volumes.
#[derive(Clone, Copy)]
pub struct Strike {
    pub reach: f32,
    /// How far ahead it takes the fighter, besides a leap to the opponent.
    pub carry: f32,
    pub homes: bool,
    pub start: u16,
    /// High, mid, low, and on the ground.
    pub levels: [bool; 4],
    pub damage: i32,
}

pub struct Rules {
    pub commands: Vec<Command>,
    moves: Vec<Option<Move>>,
    clips: Vec<Option<Clip>>,
    pub radii: Vec<i16>,
    /// The part of the body each volume, and each joint of the model, belongs to: 2 to 15.
    pub parts: Vec<usize>,
    pub joints: Vec<usize>,
    volumes: Vec<i16>,
    strikes: Vec<Option<Strike>>,
}

struct Reader(std::vec::IntoIter<i16>);
impl Reader {
    fn open(data: &[u8]) -> Result<Self> {
        let words: Vec<_> = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        let mut r = Self(words.into_iter());
        ensure!(r.next()? == 2, "The fighting rules are another version's: build the pak again");
        Ok(r)
    }
    fn next(&mut self) -> Result<i16> {
        self.0.next().context("The fighting rules are cut short")
    }
    fn count(&mut self) -> Result<usize> {
        Ok(usize::try_from(self.next()?)?)
    }
    fn many(&mut self, n: usize) -> Result<Vec<i16>> {
        let v: Vec<_> = self.0.by_ref().take(n).collect();
        ensure!(v.len() == n, "The fighting rules are cut short");
        Ok(v)
    }
    fn array<const N: usize>(&mut self) -> Result<[i16; N]> {
        self.many(N)?.try_into().ok().context("The fighting rules are cut short")
    }
}

thread_local! {
    static KEPT: RefCell<Vec<(usize, Arc<Rules>)>> = const { RefCell::new(Vec::new()) };
}

impl Rules {
    /// The rules of a fighter. The last four stay in memory.
    pub fn load(id: usize) -> Result<Arc<Self>> {
        if let Some(r) = KEPT.with_borrow(|k| k.iter().find(|(n, _)| *n == id).map(|(_, r)| r.clone())) {
            return Ok(r);
        }
        let rules = Arc::new(Self::parse(&crate::read(&Self::file(id))?)?);
        KEPT.with_borrow_mut(|k| {
            k.truncate(3);
            k.insert(0, (id, rules.clone()));
        });
        Ok(rules)
    }
    pub fn file(id: usize) -> String {
        format!("rules/{}.bin", crate::NAMES[id].to_ascii_lowercase())
    }
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::open(data)?;
        let mut commands = Vec::new();
        for _ in 0..r.count()? {
            let mut steps = Vec::new();
            for _ in 0..r.count()? {
                let (window, hold, masks) = (r.next()? as u16, r.next()?, r.count()?);
                steps.push(Step { window, hold, masks: r.many(masks)?.into_iter().map(|m| m as u16).collect() });
            }
            let mut pairs = Vec::new();
            for _ in 0..r.count()? {
                pairs.push(r.array::<2>()?.map(|m| m as u16));
            }
            commands.push(Command { steps, pairs });
        }
        let mut moves = Vec::new();
        for _ in 0..r.count()? {
            moves.push(if r.next()? == 0 {
                None
            } else {
                let (fields, next, n) = (r.array()?, r.array()?, r.count()?);
                Some(Move { fields, next, cancels: r.many(n)? })
            });
        }
        let n = r.count()?;
        let radii = r.many(n)?;
        let part =
            |p: i16| usize::try_from(p).ok().filter(|p| (2..16).contains(p)).context("An unknown part of a body");
        let parts = r.many(n)?.into_iter().map(part).collect::<Result<_>>()?;
        let n_joints = r.count()?;
        let joints = r.many(n_joints)?.into_iter().map(part).collect::<Result<_>>()?;
        let (mut clips, mut volumes) = (Vec::new(), Vec::new());
        while let Ok(slot) = r.next() {
            clips.push(if slot < 0 {
                None
            } else {
                let (ticks, turn) = (r.count()?, r.next()?);
                let root = (0..ticks).map(|_| r.array()).collect::<Result<_>>()?;
                let rooted = r.next()? != 0;
                let at = volumes.len();
                volumes.extend(r.many(ticks * n * 4)?);
                Some(Clip { slot: slot as u16, ticks: ticks as u16, turn, root, rooted, at })
            });
        }
        let mut rules = Self { commands, moves, clips, radii, parts, joints, volumes, strikes: vec![] };
        for m in rules.moves.iter().flatten() {
            ensure!(rules.clips.get(m.clip()).is_some_and(Option::is_some), "A move has no motion {}", m.clip());
        }
        ensure!(rules.get(0).is_some(), "The fighting rules have no stance");
        rules.strikes = (0..rules.moves.len()).map(|m| rules.measure(m as u16)).collect();
        Ok(rules)
    }
    pub fn get(&self, id: u16) -> Option<&Move> {
        self.moves.get(usize::from(id))?.as_ref()
    }
    pub fn clip(&self, m: &Move) -> Option<&Clip> {
        self.clips.get(m.clip())?.as_ref()
    }
    /// The state of each volume of the body, and its place before the fighter's.
    pub fn volumes(&self, clip: &Clip, tick: u16) -> impl Iterator<Item = (i16, [f32; 3])> + '_ {
        let size = self.radii.len() * 4;
        let at = clip.at + usize::from(tick.min(clip.ticks.saturating_sub(1))) * size;
        self.volumes[at..at + size].as_chunks::<4>().0.iter().map(|&[s, x, y, z]| (s, [x, y, z].map(f32::from)))
    }
    pub fn strike(&self, id: u16) -> Option<Strike> {
        self.strikes.get(usize::from(id)).copied().flatten()
    }
    /// A blow and the moves it goes on into by itself.
    fn parts(&self, id: u16) -> impl Iterator<Item = &Move> {
        let next = |m: &&Move| self.get(if m.end() == 1 { m.after() } else { m.next[0] as u16 });
        std::iter::successors(self.get(id), next).take(3).take_while(|m| m.attacks())
    }
    /// The blows to be had from a stance and the strings that go on from them, with the pad's part of each.
    pub fn list(&self) -> Vec<(String, u16)> {
        let mut out: Vec<(String, u16)> = Vec::new();
        let find = |from: &[u16], before: &str, out: &mut Vec<(String, u16)>| {
            for c in &self.commands {
                // Those of a fighter who turns its back are left out.
                let ahead = |to| self.get(to).is_some_and(|m| m.kind() & 0x40 == 0 && m.attacks());
                let Some(&[_, to]) = c.pairs.iter().find(|p| from.contains(&p[0]) && ahead(p[1])) else { continue };
                let text = if before.is_empty() { c.label() } else { format!("{before}, {}", c.label()) };
                let good = text.len() < 16 && !from.contains(&to);
                if good && !out.iter().any(|(t, id)| *t == text || (before.is_empty() && *id == to)) {
                    out.push((text, to));
                }
            }
        };
        find(&[0], "", &mut out);
        find(&[0x0c, 0x0d], "", &mut out);
        let mut at = 0;
        while let Some((text, id)) = out.get(at).cloned() {
            let then = self.get(id).map_or(id, |m| m.next[0] as u16);
            if self.get(id).is_some_and(|m| !m.throws()) {
                find(&[id, if self.get(then).is_some_and(Move::attacks) { then } else { id }], &text, &mut out);
            }
            at += 1;
        }
        out
    }
    fn measure(&self, id: u16) -> Option<Strike> {
        let first = self.get(id)?;
        if first.throws() {
            return Some(Strike {
                reach: first.range().into(),
                carry: 0.,
                homes: false,
                start: 0,
                levels: [false; 4],
                damage: first.life(),
            });
        }
        if first.class() & 0x8000 == 0 {
            return None;
        }
        let mut out = Strike { reach: 0., carry: 0., homes: false, start: 0, levels: [false; 4], damage: 0 };
        let (mut gone, mut before, mut speed) = (0., 0, 0.);
        for m in self.parts(id) {
            let clip = self.clip(m)?;
            // A leap ends on the ground, whatever its motion.
            let air = 2. * f32::from(m.lift()) / (f32::from(m.gravity()) * crate::player::GRAVITY).max(0.1);
            out.homes |= m.homes();
            // (as `Ring::travel` goes)
            let back = if m.kind() & 0x2000 != 0 { -1. } else { 1. };
            if m.lift() >= 0 {
                speed = f32::from(m.speed()) / 16.;
            }
            let ticks = if m.end() == 1 { clip.ticks.min(air as u16 + 1) } else { clip.ticks };
            for tick in 0..ticks {
                gone += if m.homes() { 0. } else { clip.root(tick).map_or(speed, |[_, z]| z * back) };
                for ((state, [_, _, z]), &r) in self.volumes(clip, tick).zip(&self.radii) {
                    if state < 0 {
                        continue;
                    }
                    if out.reach == 0. {
                        out.start = before + tick;
                    }
                    out.reach = out.reach.max(gone + z + f32::from(r));
                    out.levels[usize::from(state as u16 / 3).min(3)] = true;
                    out.damage = out.damage.max(m.life());
                }
            }
            before += ticks;
        }
        out.carry = gone;
        if out.homes {
            out.reach = HOMING;
        }
        (out.reach > 0.).then_some(out)
    }
}

/// A paired motion: seven numbers a bone, a rotation and a place.
pub struct Track {
    bones: usize,
    data: Vec<i16>,
}
impl Track {
    fn read(r: &mut Reader) -> Result<Self> {
        let (ticks, bones) = (r.count()?, r.count()?);
        ensure!(ticks > 0 && bones > 0, "An empty throw");
        Ok(Self { bones, data: r.many(ticks * bones * 7)? })
    }
    pub fn ticks(&self) -> u16 {
        (self.data.len() / self.bones / 7) as u16
    }
    pub fn pose(&self, tick: u16) -> &[[i16; 7]] {
        let size = self.bones * 7;
        let at = usize::from(tick.min(self.ticks() - 1)) * size;
        self.data[at..at + size].as_chunks().0
    }
    /// Where the body is at the end.
    pub fn last(&self) -> [f32; 3] {
        let [.., x, y, z] = self.pose(u16::MAX)[0];
        [x, y, z].map(f32::from)
    }
}
pub struct Throw {
    /// The step at which it hurts; negative when only its end does.
    pub hurt: i16,
    /// Where the thrower stands, right of the opponent and in front.
    pub place: [f32; 2],
    pub tracks: [Track; 2],
}
impl Throw {
    /// What `id` can do to each of `victims`.
    pub fn load(id: usize, victims: &[usize]) -> Result<Vec<Arc<Vec<Self>>>> {
        Self::parse(&crate::read(&Self::file(id))?, victims)
    }
    pub fn file(id: usize) -> String {
        format!("rules/{}_throws.bin", crate::NAMES[id].to_ascii_lowercase())
    }
    pub fn parse(data: &[u8], victims: &[usize]) -> Result<Vec<Arc<Vec<Self>>>> {
        let mut r = Reader::open(data)?;
        let mut out: Vec<_> = (0..crate::COUNT).map(|_| Vec::new()).collect();
        for _ in 0..r.count()? {
            let hurt = r.next()?;
            for (n, all) in out.iter_mut().enumerate() {
                let place = r.array::<2>()?.map(f32::from);
                let throw = Self { hurt, place, tracks: [Track::read(&mut r)?, Track::read(&mut r)?] };
                if victims.contains(&n) {
                    all.push(throw);
                }
            }
        }
        let out: Vec<_> = out.into_iter().map(Arc::new).collect();
        Ok(victims.iter().map(|&n| out[n].clone()).collect())
    }
}
