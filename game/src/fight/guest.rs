//! A fighter of this game in a match with those of others. The one they face is known here only by what a `View` says
//! of them, which the second fighter of the fight stands for: ZERO, as the disc has motions for each of its fighters in
//! each other's throws, and he is built most like a person.
use super::*;
use crate::{
    COUNT, NAMES,
    model::{Bones, open},
    player::{GRAVITY, IDLE},
};
use anyhow::Context;
use glam::{Mat4, Quat};
use ok_pak_common::{
    input::Pad,
    rig::{Joint, Rig},
    versus::{Attack, Contact as Met, Grab, Impulse, Level, Phase as Stage, Sweep, View},
};

/// What the bar of a fighter is full of.
pub const LIFE: i32 = FULL;
/// How long hands that caught somebody wait for them, in ticks.
const PATIENCE: u8 = 24;
/// How well the computer plays, of nine.
const SKILL: u8 = 6;
/// What a fall leaves of the balance, all of which a fighter needs to get up.
const SHAKEN: i32 = 90;
const LYING: [u16; 2] = [0x42, 0x43];
const POSE: u16 = 0xd9;
/// The state of a body part that lies.
const STRETCHED: i16 = 4;

/// A file of the pack to hear, and how loud.
pub type Call = (String, f32);

/// The moves that stand for what the other one does: [`Guest::mirror`].
struct Like {
    /// A punch and a kick.
    blows: [u16; 2],
}
struct Data {
    /// The guest's own, and those of who is thrown.
    rigs: [Rig; 2],
    bones: [Bones; 2],
    /// What a body lacks that others have, about its first bone.
    more: [&'static [(Joint, [f32; 3])]; 2],
    like: Like,
    sounds: effects::Sounds,
    /// The head and all that is on it.
    head: Vec<usize>,
}

#[derive(Clone)]
pub struct Guest {
    data: Arc<Data>,
    fight: Fight,
    health: i32,
    floor: f32,
    cpu: bool,
    /// The throw whose hands caught them, and how long it waits.
    wants: Option<(u16, u8)>,
    /// Who was in the hands had so much; none: nobody is.
    pair: Option<i32>,
    /// Every bone as it is shown: of the guest, and of whom they throw.
    shown: [Vec<Mat4>; 2],
    /// How far the head is turned to the other, to the side and up.
    gaze: Vec2,
    calls: Vec<Call>,
}

/// What is out.
#[derive(Clone, Copy)]
enum Out {
    Limb(i16),
    Shot,
}

type Joints = &'static [(Joint, usize)];
#[rustfmt::skip]
fn joints(id: usize) -> (Joints, &'static [(Joint, [f32; 3])]) {
    use Joint::*;
    match id {
        1 => (&[(Hips, 0), (Chest, 2), (Head, 1), (ArmL, 3), (ElbowL, 4), (HandL, 5), (ArmR, 6), (ElbowR, 7), (HandR, 8),
            (ThighL, 9), (KneeL, 10), (FootL, 11), (ThighR, 15), (KneeR, 16), (FootR, 17)], &[]),
        6 | 7 => (&[(Hips, 0), (Chest, 3), (Head, 1), (ArmL, 4), (ElbowL, 5), (HandL, 6), (ArmR, 10), (ElbowR, 11), (HandR, 12),
            (ThighL, 16), (KneeL, 17), (FootL, 18), (ThighR, 19), (KneeR, 20), (FootR, 21)], &[]),
        // (a face with two hands, and a cat's head with short limbs)
        9 => (&[(Hips, 0), (ElbowL, 1), (HandL, 2), (ElbowR, 6), (HandR, 7)],
            &[(Head, [0., 0.55, 0.]), (ThighL, [-0.15, -0.1, 0.]), (KneeL, [-0.15, -0.5, 0.]), (FootL, [-0.15, -0.93, 0.]),
              (ThighR, [0.15, -0.1, 0.]), (KneeR, [0.15, -0.5, 0.]), (FootR, [0.15, -0.93, 0.])]),
        10 => (&[(Hips, 0), (ArmL, 2), (ElbowL, 3), (HandL, 4), (ArmR, 9), (ElbowR, 10), (HandR, 11)],
            &[(Head, [0., 0.45, 0.]), (ThighL, [-0.2, -0.1, 0.]), (KneeL, [-0.25, -0.35, 0.]), (FootL, [-0.27, -0.6, 0.]),
              (ThighR, [0.2, -0.1, 0.]), (KneeR, [0.25, -0.35, 0.]), (FootR, [0.27, -0.6, 0.])]),
        _ => (&[(Hips, 0), (Chest, 2), (Head, 1), (ArmL, 3), (ElbowL, 4), (HandL, 5), (ArmR, 7), (ElbowR, 8), (HandR, 9),
            (ThighL, 11), (KneeL, 12), (FootL, 13), (ThighR, 14), (KneeR, 15), (FootR, 16)], &[]),
    }
}
/// Upright, as the model has it, on the floor.
fn rig(id: usize, bones: &Bones) -> Rig {
    let (own, more) = joints(id);
    let mut bind = bones.world(Mat4::IDENTITY, &bones.still().0);
    let mut parent = bones.parents.clone();
    let mut kind = vec![None; bind.len()];
    own.iter().for_each(|&(j, n)| kind[n] = Some(j));
    for &(j, at) in more {
        bind.push(Mat4::from_translation(at.into()));
        parent.push(Some(0));
        kind.push(Some(j));
    }
    let foot = kind.iter().position(|k| *k == Some(Joint::FootL)).map_or(0., |n| bind[n].w_axis.y);
    let up = Mat4::from_translation(Vec3::Y * (0.12 - foot));
    Rig::new(bind.into_iter().map(|m| up * m).collect(), parent, kind, 1., None)
}
fn flat_of(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
fn flat(v: Vec2) -> Vec3 {
    Vec3::new(v.x, 0., v.y)
}
/// Life in this game's points of what is left of 10000.
fn points(health: i32) -> i32 {
    if health > 0 { health * FULL / 10000 } else { -1 }
}
/// The part of a body that stands for a height: the head, the chest and the hips.
fn part(row: usize) -> usize {
    [2, 4, 3][row.min(2)]
}
/// The sound of a blow.
fn struck(blocked: bool, heavy: bool, low: bool) -> u8 {
    match (blocked, heavy) {
        (true, _) => effects::GUARDED,
        (_, true) => effects::FELLED,
        _ if low => effects::LOW,
        _ => effects::HIT,
    }
}

impl Guest {
    fn sound(&mut self, id: u8) {
        self.calls.extend(self.data.sounds.of(id).map(|(file, volume, _)| (file, volume)));
    }
    /// `read` gives a file of the pack. `id` is one of [`COUNT`], `costume` 0 or 1.
    pub fn load(id: usize, costume: usize, read: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<Self> {
        ensure!(id < COUNT && costume < 2, "No such fighter");
        let bones = |id, costume| {
            let file = Self::file(id, costume);
            Bones::read(&open(&read(&file)?)?, true).context(file)
        };
        let bones = [bones(id, costume)?, bones(0, 0)?];
        let rules = [id, 0].map(|id| Ok::<_, anyhow::Error>(Arc::new(Rules::parse(&read(&Rules::file(id))?)?)));
        let [own, theirs] = rules;
        let (own, theirs) = (own?, theirs?);
        let throws = Throw::parse(&read(&Throw::file(id))?, &[0])?.remove(0);
        let blow = |bit: u16| {
            let is = |n: &u16| theirs.get(*n).is_some_and(|m| m.class() & (0x8001 | bit) == 0x8001 | bit);
            (0..0x140).find(is).context("ZERO does not strike")
        };
        let under = |n: usize| {
            let head = joints(id).0.iter().find(|j| j.0 == Joint::Head).map(|j| j.1);
            std::iter::successors(Some(n), |n| bones[0].parents[*n]).any(|n| Some(n) == head)
        };
        let data = Data {
            rigs: [rig(id, &bones[0]), rig(0, &bones[1])],
            more: [joints(id).1, joints(0).1],
            sounds: effects::Sounds::parse(&read("rules/sounds.bin")?),
            like: Like { blows: [blow(0x400)?, blow(0x800)?] },
            head: (0..bones[0].parents.len()).filter(|n| under(*n)).collect(),
            bones,
        };
        let none = Arc::new(vec![]);
        let throws = vec![vec![none.clone(), throws], vec![none; 2]];
        let mut guest = Self {
            data: Arc::new(data),
            fight: Fight::with(Mode::Versus, &[id, 0], false, vec![own, theirs], throws),
            health: 10000,
            floor: 0.,
            cpu: false,
            wants: None,
            pair: None,
            shown: Default::default(),
            gaze: Vec2::ZERO,
            calls: vec![],
        };
        guest.reset(Vec3::ZERO, Vec3::X);
        Ok(guest)
    }
    pub fn file(id: usize, costume: usize) -> String {
        format!("fighters/{}_{}.glb", NAMES[id].to_ascii_lowercase(), costume + 1)
    }

    pub fn bones(&self) -> &Bones {
        &self.data.bones[0]
    }
    pub fn rig(&self) -> Rig {
        self.data.rigs[0].clone()
    }
    /// Of [`Self::partner_pose`].
    pub fn partner_rig(&self) -> Rig {
        self.data.rigs[1].clone()
    }
    /// Not built like a person: a scorpion, a face with two hands and a cat's head.
    pub fn beast(&self) -> bool {
        matches!(self.me().fighter, 1 | 9 | 10)
    }
    /// Whose armour is gone: above, in the middle and below.
    pub fn broken(&self) -> [bool; 3] {
        [0, 1, 2].map(|row| self.me().armor[part(row)] == 0)
    }
    fn me(&self) -> &Player {
        &self.fight.players[0]
    }
    fn mix(&self) -> f32 {
        if self.fight.ticks.is_multiple_of(2) { 1. } else { 0.5 }
    }
    pub fn position(&self) -> Vec3 {
        self.stands(0)
    }
    /// A throw's motions carry both along, and the camera and the walls follow.
    fn stands(&self, i: usize) -> Vec3 {
        let held = self.fight.holds[0].and_then(|h| h.shown(self.mix()));
        let at = match (held, self.shown[i].first()) {
            (Some(_), Some(hips)) => flat_of(hips.w_axis.truncate()),
            _ => self.fight.players[i].placed(self.mix()).0,
        };
        let height = if held.is_some() { 0. } else { self.fight.players[i].placed(self.mix()).1.max(0.) };
        flat(at) + Vec3::Y * (self.floor + height)
    }
    pub fn motion(&self) -> String {
        format!("zerodivide_{:x}", self.me().id)
    }
    pub fn checksum(&self) -> u64 {
        let shots = self.fight.shots.iter().flatten().flat_map(|s| s.place.to_array()).map(f32::to_bits);
        let own = [self.fight.hash(), self.health as u32];
        shots.chain(own).fold(0xcbf2_9ce4_8422_2325, |h, n| (h ^ u64::from(n)).wrapping_mul(0x100_0000_01b3))
    }
    pub fn set_cpu(&mut self, on: bool) {
        if on && !self.cpu {
            // two of them in one match do not think alike
            self.fight.seed = 9029 ^ (self.me().pos.x * 1000.) as i32 as u32 | 1;
        }
        self.cpu = on;
    }
    /// They stand and may do as they please.
    pub fn free(&self) -> bool {
        let p = self.me();
        self.health > 0 && p.reaction.is_none() && self.fight.rules[0].get(p.id).is_some_and(|m| m.kind() & 1 != 0)
    }
    pub fn shift(&mut self, d: Vec3) {
        for p in &mut self.fight.players {
            p.carry(flat_of(d));
        }
        self.fight.shots.iter_mut().flatten().for_each(|s| s.place += d.with_y(0.));
        self.fight.impact.iter_mut().for_each(|i| i.point += d.with_y(0.));
        self.shown.iter_mut().flatten().for_each(|m| m.w_axis += d.extend(0.));
        self.floor += d.y;
    }
    pub fn set_floor(&mut self, y: f32) {
        self.shift(Vec3::Y * (y - self.floor));
    }

    pub fn pose(&mut self, at: Vec3, forward: Vec3) {
        let (spot, ahead) = (flat_of(at), flat_of(forward).normalize_or(Vec2::X));
        let places = [spot, spot + ahead * 3.];
        let f = &mut self.fight;
        for i in 0..2 {
            let old = f.players[i];
            f.players[i] = Player::new(old.fighter, places[i], 1 - i, places[1 - i]);
            (f.players[i].hp, f.players[i].armor) = (points(self.health), old.armor);
            f.pads[i].fill(0);
        }
        f.holds.fill(None);
        f.shots.fill(None);
        (f.impact, f.latched, f.before) = (None, Default::default(), Default::default());
        (f.cpu, f.axis) = (Default::default(), ahead);
        f.heard.clear();
        self.floor = at.y;
        (self.wants, self.pair, self.gaze) = (None, None, Vec2::ZERO);
        self.calls.clear();
        self.settle(None);
    }
    /// How long it takes, in ticks.
    pub fn win(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.pose(at, forward);
        self.fight.ring().start(0, POSE);
        self.settle(None);
        let rules = &self.fight.rules[0];
        rules.get(POSE).and_then(|m| rules.clip(m)).map_or(0, |c| u32::from(c.ticks) * 2) + 60
    }
    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.health = 10000;
        self.fight.players.iter_mut().for_each(|p| p.armor = [ARMOR; PARTS]);
        self.pose(at, other - at);
    }

    /// Takes the picture of this tick. `foe`: the other's head.
    fn settle(&mut self, foe: Option<Vec3>) {
        let (mix, data, f) = (self.mix(), self.data.clone(), &self.fight);
        let up = Mat4::from_translation(Vec3::Y * self.floor);
        let stand = |p: &Player, mix: f32| {
            let (pos, height, turn) = p.placed(mix);
            up * Mat4::from_translation(Vec3::new(pos.x, height, pos.y)) * Mat4::from_rotation_y(turn)
        };
        let held = f.holds[0].and_then(|h| Some((h, h.shown(mix)?)));
        for i in 0..2 {
            if i == 1 && self.pair.is_none() {
                self.shown[1].clear();
                continue;
            }
            let (p, bones) = (&f.players[i], &data.bones[i]);
            let throw = held.and_then(|(h, t)| Some((f.throws[0][1].get(h.throw)?, t)));
            let (place, pose) = if let Some((throw, t)) = throw {
                let track = &throw.tracks[i];
                // (both play it about the thrower)
                (stand(&f.players[0], 1.), bones.throw([track.pose(t as u16), track.pose(t as u16 + 1)], t.fract()))
            } else {
                let motion = p.motion(&f.rules[i], mix);
                let pose = motion.and_then(|(slot, time, before)| bones.play(slot, time, before).ok());
                (stand(p, mix), pose.unwrap_or_else(|| bones.still()))
            };
            let mut world = bones.world(place, &pose.0);
            let hips = world[0];
            world.extend(data.more[i].iter().map(|m| hips * Mat4::from_translation(m.1.into())));
            self.shown[i] = world;
        }
        let (Some(&first), free) = (self.data.head.first(), self.free()) else { return };
        let (head, face) = (self.shown[0][first].w_axis.truncate(), facing(self.me().heading));
        let wish = foe.filter(|_| free).map_or(Vec2::ZERO, |foe| {
            let way = foe - head;
            let side = -face.perp_dot(flat_of(way)).atan2(flat_of(way).dot(face));
            Vec2::new(side.clamp(-0.7, 0.7), way.y.atan2(flat_of(way).length().max(0.3)).clamp(-0.45, 0.45))
        });
        self.gaze += (wish - self.gaze) * 0.15;
        let turn = Quat::from_rotation_y(self.gaze.x) * Quat::from_axis_angle(flat(face).cross(Vec3::Y), self.gaze.y);
        let turn = Mat4::from_translation(head) * Mat4::from_quat(turn) * Mat4::from_translation(-head);
        self.data.head.iter().for_each(|n| self.shown[0][*n] = turn * self.shown[0][*n]);
    }
    pub fn matrices(&self) -> Vec<Mat4> {
        self.shown[0].clone()
    }
    pub fn partner_pose(&self) -> Vec<Mat4> {
        self.shown[1].clone()
    }
    fn head(&self, i: usize) -> Option<Vec3> {
        let slot = self.data.rigs[i].slot(Joint::Head)?;
        self.shown[i].get(slot).map(|m| m.w_axis.truncate())
    }
    /// The blow that landed last.
    pub fn impact(&self) -> Option<Impact> {
        let up = Vec3::Y * self.floor;
        self.fight.impact.map(|i| Impact { point: i.point + up, ..i })
    }
    /// The shot in the air, its way and its age in steps.
    pub fn shot(&self) -> Option<(Vec3, Vec3, u8)> {
        let s = self.fight.shots[0]?;
        Some((s.place + Vec3::Y * self.floor, flat(facing(s.heading)), s.age))
    }

    /// Makes no sound, for whoever does not step now.
    pub fn hush(&mut self) {
        self.calls.clear();
    }
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }
    fn hear(&mut self) {
        let sounds = &self.data.sounds;
        let heard = self.fight.heard.drain(..).filter_map(|n| sounds.of(n));
        // shortcut: the disc's pitch is lost, until a call can carry a speed
        self.calls.extend(heard.map(|(file, volume, _)| (file, volume)));
    }

    /// The other one's place, and about what they do.
    fn mirror(&mut self, other: &View) {
        let busy = other.windup.as_ref().map(|w| &w.0).or(other.attack.as_ref());
        let coming = other.windup.as_ref().map_or(0, |w| (w.1 / 2) as u16);
        let s = &mut self.fight.players[1];
        s.id = match () {
            _ if other.down => LYING[0],
            _ if other.air => 0x15,
            _ if other.attacking => self.data.like.blows[usize::from(busy.and_then(|a| a.kick) == Some(true))],
            _ if other.guard => [0x0a, 0x10][usize::from(other.crouch)],
            _ if other.crouch => 0x0d,
            _ => IDLE,
        };
        s.before = s.id;
        let start = self.fight.rules[1].strike(s.id).map_or(0, |s| s.start);
        s.frame = if busy.is_some() { start.saturating_sub(coming) } else { start + 9 };
        s.tick = 9;
        s.marks = if other.down || other.invulnerable { 0x4000 } else { 0 };
        s.height = if other.air { ((other.position.y - self.floor) / UNIT).max(1.) } else { 0. };
        s.heading = heading(flat_of(other.forward));
        s.hp = points(other.health);
        s.carry(flat_of(other.position) - s.pos);
        s.reaction = None;
    }

    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Stage) {
        self.calls.clear();
        self.pair = None;
        self.mirror(other);
        self.wants = self.wants.filter(|w| w.1 > 0).map(|w| (w.0, w.1 - 1));
        let fights = phase == Stage::Fight && self.health > 0;
        let line = flat_of(axis).normalize_or(Vec2::X);
        let ways = [(pad.up, pad::UP), (pad.right, pad::FORWARD), (pad.down, pad::DOWN), (pad.left, pad::BACK)];
        let mut held = ways.into_iter().fold(0, |all, (on, bit)| if on { all | bit } else { all });
        for (n, bits) in [pad::GUARD, pad::PUNCH, pad::KICK, pad::PUNCH | pad::GUARD].into_iter().enumerate() {
            held |= if pad.buttons >> n & 1 != 0 { bits } else { 0 };
        }
        let f = &mut self.fight;
        f.phase = if fights { Phase::Play } else { Phase::Result(0) };
        f.latched[0] |= held & !f.before[0];
        f.before[0] = held;
        self.age();
        let f = &mut self.fight;
        if !f.ticks.is_multiple_of(2) {
            f.axis = line;
            f.look();
            f.axis = line;
            let held = match (fights, self.cpu) {
                (false, _) => 0,
                (true, false) => held | f.latched[0],
                (true, true) => {
                    let (mut cpu, mut seed) = (std::mem::take(&mut f.cpu[0]), f.seed);
                    let asked = cpu.input(0, &f.ring(), SKILL, &mut seed);
                    (f.cpu[0], f.seed) = (cpu, seed);
                    f.players[0].read(asked)
                }
            };
            f.latched[0] = 0;
            f.pads[0].insert(0, held);
            f.pads[0].truncate(64);
            f.ring().step(0);
            f.hear(0);
            f.look();
            f.axis = line;
            f.fly(0);
            f.players[1].balance = (f.players[1].balance + 4).min(FULL);
            if let Some((id, wait)) = f.players[0].grab {
                f.players[0].grab = (wait > 0).then_some((id, wait - 1));
                if wait == 0 && f.ring().grabs(0, id).is_ok() {
                    self.wants = Some((id, PATIENCE));
                }
            }
        }
        self.hear();
        self.settle(Some(other.head.unwrap_or(other.position + Vec3::Y * 1.6)));
    }
    fn age(&mut self) {
        let f = &mut self.fight;
        f.ticks = f.ticks.wrapping_add(1);
        f.impact = f.impact.map(|i| Impact { age: i.age + 1, ..i }).filter(|i| i.age < 15);
    }

    /// The parts of the body, each with its state.
    fn parts(&self) -> Vec<(i16, Sweep)> {
        let up = Vec3::Y * self.floor;
        let ball = |&(state, at, radius): &(i16, Vec3, f32)| {
            let at = at * UNIT + up;
            (state, Sweep { from: at, to: at, radius: radius * UNIT })
        };
        self.fight.body(0).iter().flat_map(|b| &b.volumes).map(ball).collect()
    }
    /// What others bump into: a column, which nobody slides under.
    pub fn body(&self) -> Vec<Sweep> {
        let p = self.me();
        if p.felled(&self.fight.rules[0]) {
            return vec![];
        }
        let at = |y: f32| self.position() + Vec3::Y * y;
        let radius = if self.beast() { 0.75 } else { 0.4 };
        [0.4, 0.8, 1.2].iter().map(|&y| Sweep { from: at(y), to: at(y), radius }).collect()
    }

    /// What strikes now, and where.
    fn out(&self) -> Option<(Out, Blow, Vec<Sweep>)> {
        let f = &self.fight;
        let p = self.me();
        let m = f.rules[0].get(p.id)?;
        if m.class() & 0x8000 != 0 && m.kind() & 0x80 == 0 && m.id() != f.players[1].taken[0] && p.reaction.is_none() {
            let parts: Vec<_> = self.parts().into_iter().filter(|v| v.0 >= 0).collect();
            // of several heights the one the other is open to
            let foe = &f.players[1];
            let wanted = |zone: i16| match zone / 3 {
                3 => foe.id == LYING[0],
                0 => foe.id == IDLE,
                _ => true,
            };
            if let Some(zone) = parts.iter().map(|v| v.0).find(|z| wanted(*z)).or(parts.first().map(|v| v.0)) {
                let volumes = parts.iter().filter(|v| v.0 / 3 == zone / 3).map(|v| v.1).collect();
                let blow = Blow {
                    life: m.life(),
                    balance: m.balance(),
                    launch: m.launch(),
                    breaks: m.breaks(),
                    push: p.heading,
                    side: 0,
                };
                return Some((Out::Limb(zone), blow, volumes));
            }
        }
        let s = f.shots[0]?;
        let (damage, launch, ..) = SHOTS[s.kind];
        let blow = Blow { life: damage[0], balance: damage[1], launch, breaks: 0, push: s.heading, side: 0 };
        let to = s.place + Vec3::Y * self.floor;
        let from = to - flat(facing(s.heading)) * s.speed * UNIT;
        Some((Out::Shot, blow, vec![Sweep { from, to, radius: SHOT_RADIUS * UNIT }]))
    }
    fn row(&self, out: Out) -> usize {
        let shot = self.fight.shots[0].map_or(0, |s| SHOTS[s.kind].3);
        usize::from(if let Out::Limb(zone) = out { zone } else { shot } as u16 / 3).min(3)
    }
    /// What it takes of life and of balance, as [`Fight::land`] has it.
    fn takes(&self, row: usize, blow: &Blow, counter: bool) -> [i32; 2] {
        let foe = &self.fight.players[1];
        let bonus = match (counter, !foe.grounded()) {
            (true, false) => 4,
            (true, true) => 6,
            (false, true) => 3,
            _ => 0,
        };
        let life = blow.life + blow.life * bonus / 8;
        let plate = worn(foe.armor[part(row)], life);
        let life = life + life / PLATES[usize::from(plate >> 4)];
        [life, blow.balance + blow.balance * bonus * 3 / 16]
    }
    /// How far a reaction carries, how fast in the first of its steps, and how long it is.
    fn slide(&self, id: u16) -> (Impulse, u32) {
        let rules = &self.fight.rules[1];
        let Some((m, clip)) = rules.get(id).and_then(|m| Some((m, rules.clip(m)?))) else {
            return (Impulse { speed: 0., travel: 0. }, 0);
        };
        let gone = |tick| clip.root(tick).map_or(f32::from(m.speed()) / 16., |[_, z]| z.abs());
        let travel = (0..clip.ticks).map(gone).sum::<f32>() * UNIT;
        (Impulse { speed: gone(0) * UNIT / 2., travel }, u32::from(clip.ticks) * 2)
    }
    fn strike(&self, out: Out, blow: &Blow, volumes: Vec<Sweep>) -> Attack {
        let row = self.row(out);
        let foe = &self.fight.players[1];
        let hits = [false, true].map(|counter| self.takes(row, blow, counter));
        let falls = hits.map(|h| row < 3 && (!foe.grounded() || foe.balance <= h[1]));
        let of = |state| contact(row as i16 * 3, state, false, false, false);
        let (stagger, fall) = match of(if row == 3 { STRETCHED } else { 0 }) {
            Some(Contact::Hit { stagger, fall, .. }) => (stagger[0], fall[0]),
            _ => (IDLE, IDLE),
        };
        let (guard, open) = match of(if row == 2 { 3 } else { 2 }) {
            Some(Contact::Block { guard, broken }) => {
                (guard[0], broken.filter(|_| blow.breaks & [2, 2, 4, 0][row] != 0).map(|b| b[0]))
            }
            _ => (IDLE, None),
        };
        let (up, away) = if blow.breaks & 1 != 0 { (0., 0.) } else { (blow.launch[0].into(), blow.launch[1].into()) };
        let fall = self.fight.rules[1].get(fall);
        let gravity = fall.map_or(5., |m| f32::from(m.gravity()) * GRAVITY).max(1.);
        let (up, away): (f32, f32) = (up, away / 16. * UNIT);
        let landing = fall.map_or(0., |m| self.slide(m.after()).0.travel / 2.);
        let thrown =
            Impulse { speed: away / 2., travel: away * 2. * up / gravity + if away > 0. { landing } else { 0. } };
        let (slid, stun) = self.slide(stagger);
        let (pushed, held) = self.slide(guard);
        let stop = |life: i32| (life / 5).max(0) as u32 * 2;
        let part = |falls: bool| if falls { thrown } else { slid };
        let damage = hits.map(|h| h[0] * 10000 / FULL);
        Attack {
            name: self.motion(),
            level: [Level::High, Level::Mid, Level::Low, Level::Ground][row],
            damage: damage[0],
            native_damage: hits[0][0],
            impulses: Some([part(falls[0]), part(falls[1]), pushed]),
            turn: None,
            limb: row as u32,
            kick: self.fight.rules[0].get(self.me().id).map(|m| m.class() & 0x800 != 0),
            stun: stun + stop(hits[0][0]),
            knockdown: falls[0],
            counter_knockdown: falls[1],
            // over ZERO's hips
            rise: Some((up * up / (2. * gravity) * UNIT / 1.22).min(2.2)),
            counter_stun: stun + stop(hits[1][0]),
            guard_stun: open.map_or(held, |id| self.slide(id).1) + stop(blow.life),
            counter_damage: damage[1],
            unblockable: false,
            volumes,
        }
    }
    /// The blow to come of the move that is on, and in how many ticks.
    fn windup(&self) -> Option<(Attack, u32)> {
        let (rules, p) = (&self.fight.rules[0], self.me());
        let m = rules.get(p.id).filter(|m| m.class() & 0x8000 != 0 && p.reaction.is_none())?;
        let s = rules.strike(p.id).filter(|s| s.start > p.frame)?;
        let row = s.levels.iter().position(|l| *l)?;
        let blow = Blow {
            life: s.damage,
            balance: m.balance(),
            launch: m.launch(),
            breaks: m.breaks(),
            push: p.heading,
            side: 0,
        };
        Some((self.strike(Out::Limb(row as i16 * 3), &blow, vec![]), u32::from(s.start - p.frame) * 2))
    }

    pub fn view(&self) -> View {
        let p = self.me();
        let parts = self.parts();
        let most = |states: [i16; 2]| {
            parts.iter().filter(|v| v.0 < 0 && states.contains(&(v.0 & 0x7f))).count() * 2 > parts.len()
        };
        let open = parts.iter().any(|v| v.0 >= 0 || v.0 & 0x7f <= STRETCHED + 1);
        let class = self.fight.rules[0].get(p.id).map_or((0, 0), |m| (m.class(), m.kind()));
        let air = !p.grounded();
        let out = self.out();
        View {
            position: self.position(),
            forward: flat(facing(p.heading)),
            health: self.health,
            crouch: !air && most([1, 3]),
            guard: most([2, 3]),
            down: !air && (self.health == 0 || most([STRETCHED, STRETCHED + 1])),
            air,
            attacking: class.0 & 0x8001 == 0x8001,
            invulnerable: !open || class.1 & 0x80 != 0,
            head: self.head(0),
            hurt: parts.iter().map(|v| v.1).collect(),
            windup: self.windup().filter(|_| out.is_none()),
            attack: out.map(|(out, blow, volumes)| self.strike(out, &blow, volumes)),
        }
    }

    pub fn connected(&mut self, h: &Met) {
        let Some((out, blow, _)) = self.out() else { return };
        let row = self.row(out);
        let taken = self.takes(row, &blow, h.counter);
        let id = self.fight.rules[0].get(self.me().id).map_or(-1, Move::id);
        let f = &mut self.fight;
        match out {
            Out::Limb(_) => f.players[1].taken[0] = id,
            Out::Shot => f.shots[0] = None,
        }
        let heavy = h.attack.knockdown;
        f.impact = Some(Impact { point: h.point - Vec3::Y * self.floor, blocked: h.blocked, heavy, age: 0 });
        if !h.blocked {
            let foe = &mut f.players[1];
            let plate = &mut foe.armor[part(row)];
            *plate = worn(*plate, if h.counter { blow.life * 3 / 2 } else { blow.life });
            foe.balance = if heavy { FULL } else { foe.balance - taken[1] };
        }
        self.sound(struck(h.blocked, heavy, row == 2));
    }

    pub fn hit(&mut self, h: &Met, source: &View) {
        let states = self.parts();
        let lies = states.iter().find(|v| (STRETCHED..=STRETCHED + 1).contains(&(v.0 & 0x7f))).map(|v| v.0 & 0x7f);
        let seen = self.view();
        let row = match h.attack.level {
            Level::High => 0,
            Level::Mid => 1,
            Level::Low | Level::SpecialLow => 2,
            Level::Ground => 3,
        };
        let f = &mut self.fight;
        let p = &mut f.players[0];
        let own = h.attack.damage * FULL / 10000;
        if !h.blocked {
            self.health = (self.health - h.attack.damage).max(0);
            p.hp = points(self.health);
            let plate = &mut p.armor[part(row)];
            *plate = worn(*plate, own);
        }
        self.wants = None;
        let toward = heading(flat_of(source.position) - p.pos);
        let quarter = ((toward + 2048 - p.heading + 512).rem_euclid(4096) >> 10) as usize;
        p.push = (toward + 2048).rem_euclid(4096);
        // (what is guarded here, and whether it reaches one who crouches, the match has settled)
        let (row, state) = match (h.blocked, lies) {
            (true, _) if seen.crouch => (2, 3),
            (true, _) => (0, 2),
            (_, Some(state)) if row == 3 => (3, state),
            _ if seen.crouch => (row.clamp(1, 2), 1),
            _ => (row.min(2), 0),
        };
        let which = if h.blocked { 2 } else { usize::from(h.counter) };
        let travel = h.attack.impulses.map_or(0.3, |i| i[which].travel).clamp(0., 3.) / UNIT;
        let rules = &f.rules[0];
        let react = |id: u16, stun: u32| {
            // This game holds a struck fighter still for a fifth of the damage: here for as long as the blow stuns.
            let ticks = rules.get(id).and_then(|m| rules.clip(m)).map_or(0, |c| i32::from(c.ticks));
            Reaction { id, damage: (stun as i32 / 2 - ticks).clamp(0, 12) * 5, launch: None }
        };
        let Some(met) = contact(row as i16 * 3, state, false, false, false) else { return };
        p.reaction = Some(match met {
            Contact::Block { guard, .. } => react(guard[quarter], h.attack.guard_stun),
            Contact::Hit { stagger, fall, .. } => {
                let falls = h.attack.knockdown || h.counter && h.attack.counter_knockdown || seen.air || p.hp < 0;
                if stagger == fall || !falls {
                    react(stagger[quarter], h.attack.stun)
                } else {
                    let id = fall[quarter];
                    let gravity = rules.get(id).map_or(5., |m| f32::from(m.gravity()) * GRAVITY).max(1.);
                    let up = (h.attack.rise.unwrap_or(0.4) * 1.22 / UNIT * 2. * gravity).max(0.).sqrt().clamp(16., 90.);
                    // (half of the way is the slide after it)
                    let away = travel / 2. / (2. * up / gravity);
                    p.marks |= 0x4000;
                    p.balance = p.balance.min(SHAKEN);
                    let launch = Some([up as i16, (away * 16.).clamp(1., 1024.) as i16]);
                    Reaction { id, damage: 0, launch }
                }
            }
        });
    }

    /// Goes on by themselves, after another game had them.
    pub fn release(&mut self, v: &View) {
        self.health = v.health;
        self.pose(v.position, v.forward);
        if v.health <= 0 || v.down {
            let f = &mut self.fight;
            f.ring().start(0, LYING[0]);
            let p = &mut f.players[0];
            p.marks |= 0x4000;
            p.balance = SHAKEN;
            p.previous = None;
            self.settle(None);
        }
    }

    pub fn grab(&self, other: &View) -> Option<Grab> {
        let (id, _) = self.wants?;
        let range = f32::from(self.fight.rules[0].get(id)?.range()) * UNIT;
        let at = other.hurt.first()?.to;
        (flat_of(self.position() - other.position).length() < range + 0.3).then(|| Grab {
            name: format!("zerodivide_{id:x}"),
            low: other.crouch,
            volumes: vec![Sweep { from: at, to: at, radius: 0.3 }],
        })
    }
    pub fn begin_grab(&mut self, other: &View) {
        let Some((id, _)) = self.wants.take() else { return };
        self.calls.clear();
        self.mirror(other);
        self.pair = Some(other.health);
        let f = &mut self.fight;
        // what this throw takes is counted from here
        let foe = &mut f.players[1];
        (foe.hp, foe.balance, foe.height, foe.lift, foe.marks) = (FULL, FULL, 0., 0., 0);
        f.phase = Phase::Play;
        f.seize(0, id);
        self.settle(None);
    }
    /// `escape`: the other presses what breaks a throw, which nothing does in this game. True when it is over.
    pub fn step_grab(&mut self, _escape: bool) -> bool {
        self.calls.clear();
        self.age();
        let f = &mut self.fight;
        if !f.ticks.is_multiple_of(2) {
            if let Some(h) = f.holds[0] {
                f.holding(h);
            } else {
                for i in 0..2 {
                    f.pads[i].insert(0, 0);
                    f.pads[i].truncate(64);
                    f.ring().step(i);
                    if let Some(damage) = f.players[i].landed.take() {
                        f.hurt(0, 1, damage);
                    }
                }
            }
            f.hear(0);
        }
        self.hear();
        self.settle(None);
        // (the throw's own places are those it began at)
        if let (Some(i), Some(hips)) = (self.fight.impact.as_mut().filter(|i| i.age == 0), self.shown[1].first()) {
            i.point = hips.w_axis.truncate() - Vec3::Y * self.floor;
        }
        self.fight.holds[0].is_none() && LYING.contains(&self.fight.players[1].id)
    }
    pub fn victim(&self) -> View {
        let p = &self.fight.players[1];
        let taken = (FULL - p.hp) * 10000 / FULL;
        View {
            health: self.pair.map_or(0, |had| (had - taken).max(0)),
            position: self.stands(1),
            forward: flat(facing(p.heading)),
            down: LYING.contains(&p.id),
            head: self.head(1),
            ..View::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ok_pak_common::versus::{body_overlap, contacts};

    fn step(g: &mut [Guest; 2], pads: [Pad; 2]) {
        let seen = [g[0].view(), g[1].view()];
        let axis = (seen[1].position - seen[0].position).with_y(0.).normalize_or(Vec3::X);
        for i in 0..2 {
            g[i].step(pads[i], &seen[1 - i], axis, Stage::Fight);
        }
        let seen = [g[0].view(), g[1].view()];
        for h in contacts([&seen[0], &seen[1]]) {
            g[h.attacker].connected(&h);
            g[1 - h.attacker].hit(&h, &seen[h.attacker]);
        }
        let by = axis * body_overlap(&g[0].body(), &g[1].body(), axis) / 2.;
        g[0].shift(-by);
        g[1].shift(by);
    }
    fn place(g: &mut [Guest; 2], apart: f32) {
        let at = [Vec3::X * -apart / 2., Vec3::X * apart / 2.];
        (0..2).for_each(|i| g[i].reset(at[i], at[1 - i]));
        step(g, [pad(0); 2]);
    }
    fn pad(buttons: u8) -> Pad {
        Pad { buttons, ..Pad::default() }
    }
    fn throws(g: &mut [Guest; 2], who: &str) -> Option<View> {
        let other = g[1].view();
        g[0].grab(&other).filter(|x| x.touches(&other))?;
        g[0].begin_grab(&other);
        let long = (0..900).find(|_| {
            let over = g[0].step_grab(false);
            assert!(g[0].partner_pose().iter().chain(&g[0].matrices()).all(|m| m.is_finite()), "{who}");
            over
        });
        assert!(long.is_some(), "{who}: a throw without an end");
        let v = g[0].victim();
        g[1].release(&v);
        Some(v)
    }

    /// `OK_ZD_PAK`: the built pak. Everybody stands, strikes, throws, falls, gets up and wins.
    #[test]
    fn everybody_fights() {
        let Some(root) = std::env::var_os("OK_ZD_PAK") else { return };
        let root = &std::path::PathBuf::from(root);
        let bad: Vec<String> = std::thread::scope(|s| {
            let all: Vec<_> = (0..COUNT).map(|id| s.spawn(move || fights(root, id))).collect();
            all.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    fn fights(root: &std::path::Path, id: usize) -> Vec<String> {
        let mut bad = vec![];
        let who = NAMES[id];
        let load = |id, costume| {
            let pak = kumite_pak::Pak::open(std::io::BufReader::new(std::fs::File::open(root).unwrap()));
            let pak = std::cell::RefCell::new(pak.unwrap());
            let read = |f: &str| {
                let (f, mut pak) = (format!("assets/{f}"), pak.borrow_mut());
                let len = pak.size(&f).with_context(|| format!("Missing {f}"))?;
                pak.read_part(&f, 0, len as u32)
            };
            Guest::load(id, costume, &read).unwrap_or_else(|e| panic!("{who}: {e:#}"))
        };
        drop(load(id, 1));
        let me = load(id, 0);
        let rig = me.rig();
        let bone = |j| rig.bind[rig.slot(j).unwrap()].w_axis.truncate();
        assert!(bone(Joint::HandL).x < -0.1 && bone(Joint::HandR).x > 0.1 && bone(Joint::Head).y > 1., "{who}");
        assert_eq!(rig.bind.len(), me.matrices().len());
        let mut g = [me.clone(), load(0, 0)];
        place(&mut g, 2.4);
        (0..40).for_each(|_| step(&mut g, [pad(0); 2]));
        let feet = [Joint::FootL, Joint::FootR].map(|j| g[0].matrices()[rig.slot(j).unwrap()].w_axis.y);
        if !feet.iter().all(|y| (-0.05..0.6).contains(y)) {
            bad.push(format!("{who}: feet at {feet:?}"));
        }
        assert!(g[0].view().forward.x > 0.99 && g[1].view().forward.x < -0.99);
        // Each move that strikes hurts somebody at some distance, and ends.
        let rules = g[0].fight.rules[0].clone();
        let mut heard = 0;
        for id in (0x46..0x140).filter(|&id| rules.get(id).is_some_and(|m| m.attacks() && !m.throws())) {
            let own = rules.clip(rules.get(id).unwrap()).unwrap();
            if !(0..own.ticks).any(|t| rules.volumes(own, t).any(|v| v.0 >= 0)) {
                continue;
            }
            let (mut most, mut told) = (0, String::new());
            // standing, lying, behind, in the air and beside
            let tries = (0..5).flat_map(|how| [0.7, 1.0, 1.4, 2.0, 2.8, 3.4].map(|gap| (how, gap)));
            for (n, (how, gap)) in tries.enumerate() {
                place(&mut g, gap);
                if how == 1 {
                    let (at, ahead) = (g[1].position(), g[1].view().forward);
                    g[1].release(&View { position: at, forward: ahead, health: 10000, down: true, ..View::default() });
                }
                g[0].mirror(&g[1].view());
                let jumps = rules.get(id).unwrap().lift() == -1;
                if jumps {
                    // (it goes on with the lift and the gravity of the jump)
                    g[0].fight.ring().start(0, 0x15);
                }
                g[0].fight.ring().start(0, id);
                let p = &mut g[0].fight.players[0];
                if jumps {
                    (p.height, p.lift) = [(170., -20.), (350., -40.), (550., -30.), (40., 60.)][n % 4];
                }
                if how == 2 {
                    p.heading = (p.heading + 2048) % 4096;
                }
                if how == 4 {
                    g[1].shift(Vec3::Z * if n % 2 == 0 { 0.6 } else { -0.6 });
                }
                let long = (0..500).find(|_| {
                    if how == 3 {
                        let p = &mut g[1].fight.players[0];
                        (p.id, p.height, p.lift) = (0x15, 100. + 100. * (n % 6) as f32, 0.);
                    }
                    step(&mut g, [pad(0); 2]);
                    heard += g[0].calls().len();
                    g[0].free() && g[0].fight.shots[0].is_none()
                });
                let lost = 10000 - g[1].health;
                told += &format!(" {how}/{gap}:{lost}");
                most = most.max(lost);
                if long.is_none() {
                    bad.push(format!("{who}: {id:x} does not end, {}", g[0].motion()));
                }
            }
            println!("{who} {id:x}:{told}");
            // (some only open for the next)
            if (most == 0) != (rules.get(id).unwrap().life() == 0) || most > 7100 {
                bad.push(format!("{who}: {id:x} takes {most}:{told}"));
            }
        }
        assert!(heard > 200, "{who}: {heard} sounds");
        // guarded blows and a throw, with the pad
        for (button, guard) in [(2, false), (2, true), (4, false), (4, true)] {
            place(&mut g, 1.3);
            (0..60).for_each(|t| step(&mut g, [pad(if t == 12 { button } else { 0 }), pad(u8::from(guard))]));
            if (g[1].health < 10000) == guard {
                bad.push(format!("{who}: button {button}, guarded {guard}: {}", g[1].health));
            }
        }
        place(&mut g, 1.3);
        let held = (0..90).find_map(|t| {
            step(&mut g, [pad(if t == 6 { 8 } else { 0 }), pad(1)]);
            throws(&mut g, who)
        });
        println!("{who}: throw {held:?}");
        if held.as_ref().is_none_or(|v| v.health > 9700 || !v.down || v.position.distance(g[0].position()) > 9.) {
            bad.push(format!("{who}: a throw {held:?}"));
        }
        (0..400).for_each(|_| step(&mut g, [pad(0); 2]));
        if !g[0].free() || !g[1].free() {
            bad.push(format!("{who}: after a throw {} {}", g[0].motion(), g[1].motion()));
        }
        assert!(g[0].win(Vec3::ZERO, Vec3::Z) > 60);
        // two who play by themselves hit each other
        place(&mut g, 2.4);
        g.iter_mut().for_each(|g| g.set_cpu(true));
        for _ in 0..3600 {
            step(&mut g, [pad(0); 2]);
            throws(&mut g, who);
        }
        println!("{who}: by themselves {} {}", g[0].health, g[1].health);
        if g.iter().all(|g| g.health == 10000) {
            bad.push(format!("{who}: nobody hits by themselves"));
        }
        bad
    }
}
