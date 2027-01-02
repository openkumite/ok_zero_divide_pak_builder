//! One fighter: the disc's moves played 30 times a second. ZERO.EXE's own steps are followed in their order
//! (0x80048c28, 0x8004b60c), with the numbers of `rules`.
use crate::rules::{HOMING, Rules, UNIT, pad};
use glam::Vec2;

/// The most fighters in a match.
pub const MOST: usize = 4;
pub const FULL: i32 = 208;
/// Of each part of the body, and how many parts the diagrams can tell apart.
pub const ARMOR: u8 = 120;
pub const PARTS: usize = 16;
/// Half the ring's side.
pub const EDGE: f32 = 3000. * UNIT;
const TURN: i32 = 4096;
/// A gravity of 1, in units a tick each tick.
pub const GRAVITY: f32 = 5242. / 65536.;

pub const IDLE: u16 = 0;
pub const TURN_ROUND: u16 = 0x4e;
const HANG: [u16; 2] = [0x53, 0x54];
const DOWN: u16 = 0x1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ledge {
    Grab,
    Hang,
    /// Climbing back, with nothing, up or down held.
    Climb(u8),
}

#[derive(Clone, Copy)]
pub struct Reaction {
    pub id: u16,
    pub damage: i32,
    /// Knocked down: speeds up and away.
    pub launch: Option<[i16; 2]>,
}

#[derive(Clone, Copy)]
pub struct Player {
    pub fighter: usize,
    pub pos: Vec2,
    /// Above the floor, in units.
    pub height: f32,
    pub lift: f32,
    pub gravity: f32,
    pub speed: f32,
    drift: i32,
    /// 0 looks along +Y, 1024 along -X.
    pub heading: i32,
    /// The heading that looks at the opponent, and the one a blow pushes along.
    pub toward: i32,
    pub push: i32,
    /// Where the opponent is: 0 ahead, 1 behind, 2 and 3 at the sides.
    pub quarter: u8,
    pub away: bool,
    pub mirrored: bool,
    pub hp: i32,
    pub balance: i32,
    pub armor: [u8; PARTS],
    /// The part hit last, and the steps its picture still blinks.
    pub flash: (usize, u8),
    pub trailing_hp: i32,
    pub id: u16,
    pub before: u16,
    pub frame: u16,
    pub tick: u16,
    ended: bool,
    turning: i32,
    pub marks: u16,
    pub stop: i32,
    pub reaction: Option<Reaction>,
    pub queued: Option<u16>,
    /// A grab about to connect.
    pub grab: Option<(u16, i8)>,
    /// The last blow taken from each: one counts once.
    pub taken: [i16; MOST],
    /// The one it fights, the one who threw it last, and whether a throw holds it.
    pub foe: usize,
    pub thrower: usize,
    pub bound: bool,
    /// Steps left to turn to another opponent.
    pub swing: u8,
    /// It was told to take the next opponent, and it keeps the one it was told to take.
    pub next: bool,
    pub picked: bool,
    /// The steps it has been at the bottom, out of the ring.
    pub rest: u16,
    pub combo: u8,
    /// The last long combo and the steps it is still told.
    pub praise: (u8, u8),
    pub ledge: Option<Ledge>,
    pub out: bool,
    /// How far it went down after the one it knocked out of the ring: 0 or less.
    pub sunk: f32,
    /// Damage a throw does on landing.
    pub pending: Option<[i32; 2]>,
    pub landed: Option<[i32; 2]>,
    /// The pose to blend from: a clip and its tick.
    pub previous: Option<(u16, u16)>,
    /// The tick of the clip at the last step.
    pub since: u16,
    last: (Vec2, f32, i32),
}

pub fn facing(heading: i32) -> Vec2 {
    let a = heading.rem_euclid(TURN) as f32 / TURN as f32 * std::f32::consts::TAU;
    Vec2::new(-a.sin(), a.cos())
}
pub fn heading(v: Vec2) -> i32 {
    let a = (-v.x).atan2(v.y) / std::f32::consts::TAU * TURN as f32;
    (a.round() as i32).rem_euclid(TURN)
}

/// The motion before the one that is on, the seconds into it, and how much of the new one is seen.
pub type Before = (u16, f32, f32);

impl Player {
    pub fn new(fighter: usize, pos: Vec2, foe: usize, at: Vec2) -> Self {
        let look = heading(at - pos);
        Self {
            fighter,
            pos,
            height: 0.,
            lift: 0.,
            gravity: 0.,
            speed: 0.,
            drift: 0,
            heading: look,
            toward: look,
            push: look,
            quarter: 0,
            away: false,
            mirrored: pos.x > at.x,
            hp: FULL,
            balance: FULL,
            armor: [ARMOR; PARTS],
            flash: (0, 0),
            trailing_hp: FULL,
            id: IDLE,
            before: IDLE,
            frame: 0,
            tick: 0,
            ended: false,
            turning: 0,
            marks: 0,
            stop: -1,
            reaction: None,
            queued: None,
            grab: None,
            taken: [-1; MOST],
            foe,
            thrower: foe,
            bound: false,
            swing: 0,
            next: false,
            picked: false,
            rest: 0,
            combo: 0,
            praise: (0, 0),
            ledge: None,
            out: false,
            sunk: 0.,
            pending: None,
            landed: None,
            previous: None,
            since: 0,
            last: (pos, 0., look),
        }
    }
    /// Its place, height and heading, `mix` of the way from the last step to this one.
    pub fn placed(&self, mix: f32) -> (Vec2, f32, f32) {
        let (pos, height, from) = self.last;
        let turned = (self.heading - from + TURN / 2).rem_euclid(TURN) - TURN / 2;
        // A half turn between two moves swaps the pose too: it is not a movement.
        let turned = if turned.abs() > TURN / 4 { 0. } else { turned as f32 * (1. - mix) };
        let angle = (self.heading as f32 - turned) / TURN as f32 * std::f32::consts::TAU;
        (pos.lerp(self.pos, mix), (height + (self.height + self.sunk - height) * mix) * UNIT, -angle)
    }
    /// The motion it is in, `mix` of the way from the last step to this one, and the seconds into it; then the one it
    /// comes from, the seconds into that, and how much of this one is seen already.
    pub fn motion(&self, rules: &Rules, mix: f32) -> Option<(u16, f32, Option<Before>)> {
        let slot = rules.clip(rules.get(self.id)?)?.slot;
        let (from, to) = (f32::from(self.since), f32::from(self.frame));
        let seen = (f32::from(self.tick) - 1. + mix).max(0.) / 3.;
        let previous = self.previous.filter(|_| seen < 1.).map(|(slot, frame)| (slot, f32::from(frame) / 30., seen));
        Some((slot, (from + (to - from) * mix) / 30., previous))
    }
    /// Moves it without a movement.
    pub fn carry(&mut self, by: Vec2) {
        self.pos += by;
        self.last.0 += by;
    }
    pub fn remember(&mut self) {
        self.last = (self.pos, self.height + self.sunk, self.heading);
        self.since = self.frame;
    }
    pub fn grounded(&self) -> bool {
        self.height == 0.
    }
    /// Lying, falling or getting up.
    pub fn felled(&self, rules: &Rules) -> bool {
        self.marks & (DOWN | 0x4000) != 0 || rules.get(self.id).is_some_and(|m| m.kind() & 0x4000 != 0)
    }
    pub fn face(&mut self, other: Vec2) {
        if other.distance_squared(self.pos) > 1e-6 {
            self.toward = heading(other - self.pos);
        }
        let side = (self.toward - self.heading).rem_euclid(TURN);
        (self.quarter, self.away) = match side {
            0x200..=0x600 => (3, side > 0x400),
            0x601..=0x9ff => (1, true),
            0xa00..=0xe00 => (2, side < 0xc00),
            _ => (0, false),
        };
    }
    /// The same fighter as one at `other` sees it.
    pub fn seen(mut self, other: Vec2) -> Self {
        self.face(other);
        self
    }
    pub fn alive(&self) -> bool {
        self.hp >= 0 && !self.out
    }
    /// What the pad says to a fighter looking left or right.
    pub fn read(&self, held: u16) -> u16 {
        if !self.mirrored {
            return held;
        }
        let swap = |from: u16, to: u16| if held & from != 0 { to } else { 0 };
        held & !(pad::FORWARD | pad::BACK) | swap(pad::FORWARD, pad::BACK) | swap(pad::BACK, pad::FORWARD)
    }
}

/// What the fighters share in a step.
pub struct Ring<'a> {
    pub players: &'a mut [Player],
    /// From the middle of the ring to its edge, in meters.
    pub edge: f32,
    pub rules: Vec<&'a Rules>,
    /// The pads, the latest first.
    pub history: Vec<&'a [u16]>,
    /// Who may still act: nobody but the winner once the round is over.
    pub live: Vec<bool>,
    pub shot: Vec<bool>,
}

impl Ring<'_> {
    pub fn start(&mut self, i: usize, id: u16) {
        let rules = self.rules[i];
        let Some(m) = rules.get(id) else { return };
        let gap = self.gap(i);
        let p = &mut self.players[i];
        // Moves that turn round swap the pose at once.
        let turned = (p.heading - p.last.2 + TURN / 2).rem_euclid(TURN) - TURN / 2;
        let clip = rules.get(p.id).and_then(|m| rules.clip(m));
        p.previous = clip.filter(|_| turned.abs() <= TURN / 4).map(|c| (c.slot, p.frame));
        p.since = 0;
        (p.before, p.id) = (p.id, id);
        (p.frame, p.tick, p.ended) = (0, 0, false);
        p.marks |= m.marks();
        p.turning = rules.clip(m).map_or(0, |c| c.turn.into());
        if m.lift() != -1 {
            p.gravity = f32::from(m.gravity()) * GRAVITY;
            p.lift = f32::from(m.lift().max(0));
            if m.lift() >= 0 {
                p.speed = f32::from(m.speed()) / 16.;
            }
            p.drift = m.heading();
        }
        if m.homes() {
            let landing = rules.get(m.after()).and_then(|m| rules.clip(m)).map_or(0, |c| c.turn / 5).min(4);
            let ticks = 2. * (p.lift / p.gravity.max(0.01)).floor() + f32::from(landing);
            p.push = p.toward;
            p.speed = if ticks > 0. { gap.min(HOMING) / ticks } else { 0. };
        }
        let class = m.class();
        let taken = if class & 0x8001 == 0 { m.id() } else { -1 };
        if class & 0x8001 != 0x8000 {
            self.players.iter_mut().for_each(|p| p.taken[i] = taken);
        }
    }
    /// Between a fighter and its opponent, in units.
    pub fn gap(&self, i: usize) -> f32 {
        let p = &self.players[i];
        p.pos.distance(self.players[p.foe].pos) / UNIT
    }
    /// From where its opponent sees `i`, who may look at another one.
    fn quarters(&self, i: usize) -> (u8, u8) {
        let p = &self.players[i];
        let other = self.players[p.foe];
        (p.quarter, if other.foe == i { other.quarter } else { other.seen(p.pos).quarter })
    }
    fn held(&self, i: usize, ago: usize) -> u16 {
        self.players[i].read(self.history[i].get(ago).copied().unwrap_or(0))
    }
    /// The move the pad asks for (0x8004d1f0).
    fn command(&self, i: usize) -> Option<u16> {
        let p = &self.players[i];
        let done = self.rules[i].commands.iter().filter(|c| c.done(|n| self.held(i, n)));
        done.flat_map(|c| &c.pairs).find(|[from, to]| *from == p.id && self.allows(i, *to)).map(|[_, to]| *to)
    }
    /// Whether the fighters stand as a move wants them.
    pub fn allows(&self, i: usize, id: u16) -> bool {
        let p = &self.players[i];
        let Some(m) = self.rules[i].get(id) else { return false };
        let (range, gap) = (f32::from(m.range()), self.gap(i));
        if (range > 0. && gap >= range) || (range < 0. && gap <= -range) {
            return false;
        }
        if m.kind() & 0x40 != 0 {
            return p.away;
        }
        if m.flags() & 0x2000 != 0 {
            let theirs = self.rules[p.foe].get(self.players[p.foe].id).map_or(0, |m| m.kind());
            return theirs & 0x4000 != 0 && (m.kind() & 0x400 == 0 || theirs & 0x800 == 0);
        }
        if m.throws() {
            return stands(m.next[5]) == self.quarters(i);
        }
        m.class() & 0x80 == 0 || !self.shot[i]
    }
    /// Whether a grab of the opponent holds (0x8004bcbc); otherwise whether it is only too late.
    pub fn grabs(&self, i: usize, id: u16) -> Result<(), bool> {
        let p = &self.players[i];
        let other = &self.players[p.foe];
        let (Some(m), Some(o)) = (self.rules[i].get(id), self.rules[p.foe].get(other.id)) else { return Err(false) };
        let near = self.live[i]
            && self.live[p.foe]
            && !other.bound
            && p.grounded()
            && other.grounded()
            && other.marks & 0x7000 == 0
            && other.reaction.is_none()
            && self.gap(i) < f32::from(m.range());
        if !near {
            return Err(false);
        }
        let (class, flags) = (o.class(), o.flags());
        let open = match (m.next[5] & 0x30, m.next[5] & 15) {
            // These catch a punch or a kick.
            (catch @ (0x10 | 0x20), _) => {
                let bit = if catch == 0x10 { 0x400 } else { 0x800 };
                let earlier = self.rules[p.foe].get(other.before).map_or(0, |m| m.class());
                class & bit != 0 || (earlier & bit != 0 && other.tick < 7)
            }
            (_, 8..) => class & 0x100 != 0 || (class & 0x8000 != 0 && flags & 0x400 != 0),
            _ => {
                let rising = o.kind() & 0x800 != 0 && class & 0xa001 == 0xa001;
                flags & 0x800 != 0 || (class & 0x8000 != 0 && flags & 0x200 != 0 && !rising)
            }
        };
        if open && stands(m.next[5]) == self.quarters(i) { Ok(()) } else { Err(true) }
    }
    /// The move that follows the one that ended.
    fn follow(&self, i: usize) -> u16 {
        let Some(m) = self.rules[i].get(self.players[i].id) else { return IDLE };
        let held = self.held(i, 0);
        let (guard, down) = (held & pad::GUARD != 0, held & pad::DOWN != 0);
        match (m.flags() & 0x600, guard, down) {
            (0x200 | 0x600, true, low) => [0x0a, 0x12][usize::from(low)],
            (0x200 | 0x600, false, true) => 0x0c,
            (0x400, true, low) => [0x13, 0x10][usize::from(low)],
            (0x400, false, low) => [0x0e, 0x0d][usize::from(low)],
            _ => self.direction(i, m.next),
        }
    }
    fn direction(&self, i: usize, next: [i16; 9]) -> u16 {
        let held = self.held(i, 0);
        let on = |bit| held & bit != 0;
        let across = i32::from(on(pad::FORWARD)) - i32::from(on(pad::BACK));
        let up = i32::from(on(pad::UP)) - i32::from(on(pad::DOWN));
        next[match (across, up) {
            (0, 1) => 1,
            (1, 1) => 2,
            (1, 0) => 3,
            (1, -1) => 4,
            (0, -1) => 5,
            (-1, -1) => 6,
            (-1, 0) => 7,
            (-1, 1) => 8,
            _ => 0,
        }] as u16
    }
    fn turn_round(&mut self, i: usize) {
        let other = self.players[self.players[i].foe].pos;
        let p = &mut self.players[i];
        p.heading = (p.heading + TURN / 2).rem_euclid(TURN);
        p.mirrored = !p.mirrored;
        p.face(other);
    }
    fn flags(&self, i: usize) -> u16 {
        self.rules[i].get(self.players[i].id).map_or(0, |m| m.flags())
    }
    fn kind(&self, i: usize) -> u16 {
        self.rules[i].get(self.players[i].id).map_or(0, |m| m.kind())
    }

    pub fn step(&mut self, i: usize) {
        self.players[i].remember();
        let mashed = 3 * (self.history[i][0] ^ self.history[i][1]).count_ones() as i32;
        let mut rest = 4;
        if self.players[i].ledge.is_some() {
            if self.ledge(i) {
                rest += mashed;
            }
            self.recover(i, rest);
            self.animate(i);
            return;
        }
        if let Some(r) = self.players[i].reaction.take() {
            self.react(i, r);
        } else if self.players[i].marks & DOWN != 0 {
            rest += mashed;
            // A blow to one on the ground leaves it lying again.
            if self.players[i].ended && self.rules[i].get(self.players[i].id).is_some_and(|m| m.end() == 0) {
                self.start(i, self.follow(i));
            }
        } else {
            self.act(i);
        }
        self.finish(i);
        self.travel(i);
        self.animate(i);
        self.recover(i, rest);
    }
    fn recover(&mut self, i: usize, by: i32) {
        if self.live[i] && self.flags(i) & 0x40 == 0 {
            let p = &mut self.players[i];
            p.balance = (p.balance + by).min(FULL);
        }
    }
    fn react(&mut self, i: usize, r: Reaction) {
        let was = self.rules[i].get(self.players[i].id).map_or((0, 0), |m| (m.flags(), m.class()));
        self.players[i].queued = None;
        self.players[i].grab = None;
        if was.0 & 0x80 != 0 && self.kind(i) & 0x800 == 0 {
            // Hit in the middle of a turn.
            self.turn_round(i);
        }
        self.start(i, r.id);
        let p = &mut self.players[i];
        p.stop = if (0x17..0x31).contains(&r.id) { r.damage / 5 } else { -1 };
        if let Some([up, away]) = r.launch {
            // A second blow in the air lifts less.
            let again = p.height > 0. && was.0 & 0x10 != 0;
            p.speed = f32::from(away) / 16. * if again { 0.8 } else { 1. };
            p.lift = f32::from(up) * if again { 0.65 } else { 1. };
            if was.1 & 8 != 0 {
                p.lift = 16.;
            }
            if away == 0 {
                p.lift = 0.;
            }
        }
    }
    fn act(&mut self, i: usize) {
        if self.players[i].ended {
            let flags = self.flags(i);
            if flags & 0x80 != 0 {
                self.turn_round(i);
            }
            let next = self.players[i].queued.take().unwrap_or_else(|| self.follow(i));
            if flags & 0x10 == 0 || next != self.players[i].id {
                self.start(i, next);
            }
        }
        let (held, was) = (self.held(i, 0), self.held(i, 1));
        if held & pad::UP != 0 && self.kind(i) & 1 != 0 {
            let jump = match held & (pad::FORWARD | pad::BACK) {
                pad::FORWARD => 0x116,
                pad::BACK => 0x118,
                _ => 0x14,
            };
            self.start(i, jump);
        } else if let Some(stance) = stance(self.players[i].id, held, was) {
            self.start(i, stance);
        }
        let Some(id) = self.command(i) else { return };
        let Some(m) = self.rules[i].get(id) else { return };
        let p = &mut self.players[i];
        if m.kind() & 0x100 != 0 && p.height < 160. && p.lift < 0. {
            return;
        }
        if id == TURN_ROUND {
            p.heading = (p.toward + TURN / 2).rem_euclid(TURN);
        }
        if m.throws() {
            if p.grab.is_some() {
                return;
            }
            match self.grabs(i, id) {
                Ok(()) => {
                    let wait = if m.next[5] & 0x30 != 0 { 0 } else { 2 };
                    self.players[i].grab = Some((id, wait));
                }
                Err(true) if matches!(m.next[6], 0x46 | 0x48) => self.start(i, m.next[6] as u16),
                Err(_) => {}
            }
        } else if m.lift() == -1 && p.height == 0. {
        } else if m.cancels(p.id) {
            p.queued = None;
            // The disc names the sidesteps for a fighter on the right.
            let swap = matches!(id, 0x74 | 0x76) && !p.mirrored;
            self.start(i, if swap { id ^ 2 } else { id });
        } else {
            p.queued = Some(id);
        }
    }
    /// The end of a jump, of a fall and of lying down.
    fn finish(&mut self, i: usize) {
        let Some(m) = self.rules[i].get(self.players[i].id) else { return };
        let p = &mut self.players[i];
        if m.end() == 1 && p.height + p.lift < 0. {
            p.landed = p.pending.take();
            if m.flags() & 0x80 != 0 {
                self.turn_round(i);
            }
            let p = &mut self.players[i];
            (p.height, p.lift) = (0., 0.);
            self.start(i, m.after());
        } else if m.end() == 2 {
            p.marks &= !0x4000;
            if p.balance < FULL || !self.live[i] || p.hp < 0 {
                return;
            }
            p.queued = None;
            p.marks &= !DOWN;
            let asked = self.command(i);
            let behind = self.players[i].away;
            let front = self.players[i].id == 0x42;
            let pick = |a, b| if behind { b } else { a };
            let up = match (asked, front) {
                (Some(0xc0), true) => pick(0xc0, 0xc3),
                (Some(0xcc), true) => pick(0xcc, 0xcf),
                (Some(0xcf), true) => pick(0xcf, 0xcc),
                (Some(0x5a), true) => pick(0x5a, 0x5c),
                (Some(0x70), true) => pick(0x70, 0x72),
                (_, true) => pick(0x44, 0x4f),
                (Some(0xc0), false) => pick(0xc9, 0xc6),
                (Some(0xcc), false) => pick(0xd5, 0xd2),
                (Some(0xcf), false) => pick(0xd2, 0xd5),
                (Some(0x5a), false) => pick(0x5b, 0x5d),
                (Some(0x70), false) => pick(0x71, 0x73),
                (_, false) => pick(0x45, 0x50),
            };
            self.start(i, up);
        }
    }
    fn travel(&mut self, i: usize) {
        let rules = self.rules[i];
        let p = &mut self.players[i];
        let Some(m) = rules.get(p.id) else { return };
        let (flags, kind) = (m.flags(), m.kind());
        let ahead = facing(p.heading);
        let step = if m.homes() {
            facing(p.push) * p.speed
        } else if let Some([side, forward]) = rules.clip(m).and_then(|c| c.root(p.tick)) {
            if kind & 0x1000 != 0 {
                Vec2::new(-ahead.y, ahead.x) * side + ahead * forward
            } else if kind & 0x2000 != 0 {
                ahead * -forward
            } else {
                ahead * forward
            }
        } else if flags & 0x18 != 0 {
            facing(p.push) * p.speed
        } else {
            facing(p.heading + p.drift) * p.speed
        };
        p.pos += step * UNIT;
        p.height += p.lift;
        if p.height < 0. && !p.out {
            (p.height, p.lift) = (0., 0.);
        } else if p.height != 0. {
            p.lift -= p.gravity;
        }
        if flags & 0x20 != 0 && p.turning > 0 {
            let back = if flags & 0x80 != 0 || p.away { TURN / 2 } else { 0 };
            let turn = (p.toward + back - p.heading).rem_euclid(TURN);
            let turn = if turn < TURN / 2 { turn } else { turn - TURN };
            p.heading = (p.heading + turn / p.turning).rem_euclid(TURN);
        }
        p.turning -= 1;
        p.tick = p.tick.saturating_add(1);
    }
    fn animate(&mut self, i: usize) {
        let rules = self.rules[i];
        let p = &mut self.players[i];
        if p.stop > 0 {
            p.stop -= 1;
            return;
        }
        let ticks = rules.get(p.id).and_then(|m| rules.clip(m)).map_or(1, |c| c.ticks.max(1));
        if p.ended {
            (p.frame, p.since) = (0, 0);
        } else {
            p.frame += 1;
        }
        p.ended = p.frame >= ticks;
        p.frame = p.frame.min(ticks - 1);
    }
    pub fn hang(&mut self, i: usize) {
        let p = &mut self.players[i];
        p.balance = 0;
        p.ledge = Some(Ledge::Grab);
        p.marks = 0;
        p.queued = None;
        p.grab = None;
        p.reaction = None;
        p.stop = -1;
        let limit = Vec2::splat(self.edge);
        p.pos = p.pos.clamp(-limit, limit);
        (p.height, p.lift) = (0., 0.);
        p.heading = heading(-p.pos);
        self.start(i, HANG[0]);
    }
    /// A step on the edge; whether the buttons help.
    fn ledge(&mut self, i: usize) -> bool {
        let held = self.held(i, 0);
        let p = &mut self.players[i];
        match p.ledge {
            Some(Ledge::Grab) => {
                if p.ended {
                    p.ledge = Some(Ledge::Hang);
                    self.start(i, HANG[1]);
                }
            }
            Some(Ledge::Hang) => {
                if p.balance >= FULL && self.live[i] {
                    let way = if held & pad::UP != 0 {
                        1
                    } else if held & pad::DOWN != 0 {
                        2
                    } else {
                        0
                    };
                    p.ledge = Some(Ledge::Climb(way));
                    self.start(i, [0x55, 0x62, 0x64][usize::from(way)]);
                } else if p.ended {
                    self.start(i, HANG[1]);
                }
                return true;
            }
            Some(Ledge::Climb(way)) => {
                if p.ended {
                    let next = match self.rules[i].get(p.id) {
                        Some(m) if way > 0 => self.direction(i, m.next),
                        _ if self.command(i) == Some(0x60) => 0x60,
                        _ => 0x111,
                    };
                    self.start(i, next);
                }
                self.finish(i);
                self.travel(i);
                let p = &mut self.players[i];
                if p.pos.abs().max_element() < self.edge {
                    p.ledge = None;
                }
            }
            None => {}
        }
        false
    }
}

/// Where each must see the other for a throw.
fn stands(place: i16) -> (u8, u8) {
    match place & 7 {
        1 => (0, 1),
        2 => (1, 0),
        _ => (0, 0),
    }
}

/// The stances a pressed and a released guard lead to, those of a crouch, and what is made of both together
/// (0x800aec9c, 0x800aed18, 0x800aed8c). 0xff: nothing.
#[rustfmt::skip]
const GUARDING: [[u8; 2]; 20] = [
    [9, 11], [9, 11], [9, 11], [9, 11], [9, 11], [9, 11], [9, 11], [9, 11], [9, 11], [9, 11], [9, 11], [9, 11],
    [15, 13], [15, 17], [9, 11], [16, 13], [16, 17], [16, 13], [16, 13], [10, 14],
];
#[rustfmt::skip]
const CROUCHING: [[u8; 2]; 20] = [
    [12, 0xff], [12, 0xff], [12, 0xff], [12, 0xff], [12, 0xff], [12, 0xff], [12, 0xff], [12, 0xff], [12, 0xff],
    [18, 0xff], [18, 0xff], [12, 0xff], [0xff, 0xff], [0xff, 14], [13, 0xff], [0xff, 10], [0xff, 19], [0xff, 14],
    [0xff, 10], [16, 10],
];
#[rustfmt::skip]
const STANDING: [u8; 20] =
    [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 14, 0xff, 19, 19, 14, 10, 0xff];

fn stance(id: u16, held: u16, was: u16) -> Option<u16> {
    let mut now = u8::try_from(id).ok()?;
    let mut changed = false;
    for (bit, table) in [(pad::GUARD, GUARDING), (pad::DOWN, CROUCHING)] {
        let on = held & bit != 0;
        if (held ^ was) & bit != 0
            && let Some(row) = table.get(usize::from(now))
            && let to @ 0..=0xfe = row[usize::from(!on)]
        {
            (now, changed) = (to, true);
        }
    }
    if !changed {
        return None;
    }
    if held & pad::DOWN == 0
        && let Some(&to @ 0..=0xfe) = STANDING.get(usize::from(now))
    {
        now = to;
    }
    Some(now.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headings_look_where_they_should() {
        for v in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            assert!(facing(heading(v)).distance(v) < 0.001);
        }
        assert_eq!(heading(Vec2::X), 0xc00);
    }
    #[test]
    fn guard_and_crouch_change_the_stance() {
        use pad::*;
        assert_eq!(stance(0, GUARD, 0), Some(9));
        assert_eq!(stance(0x0a, 0, GUARD), Some(0x0b));
        assert_eq!(stance(0, DOWN, 0), Some(0x0c));
        assert_eq!(stance(0x0d, 0, DOWN), Some(0x0e));
        assert_eq!(stance(0x0d, DOWN | GUARD, DOWN), Some(0x0f));
        assert_eq!(stance(0x46, GUARD, 0), None);
        assert_eq!(stance(0, 0, 0), None);
    }
}
