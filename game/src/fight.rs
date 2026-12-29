//! Matches by the disc's rules, 30 steps a second; the picture is drawn between two steps. Both fighters' blows use the
//! same step.
use crate::{
    cpu::Cpu,
    player::{ARMOR, EDGE, FULL, Player, Reaction, Ring, facing, heading},
    rules::{Clip, Move, Rules, Throw, UNIT, pad},
};
use anyhow::Result;
use glam::{Vec2, Vec3};
use kumite_sdk::{Input, Key, button::*};
use std::{collections::VecDeque, rc::Rc};

pub const CLOCK: u16 = 60 * 60;
const READY: u16 = 80;
/// How far a fighter falls out of the ring, in units.
const ABYSS: f32 = -6000.;
/// The buttons of the pad: square guards, cross kicks, circle punches, triangle grabs.
pub const GUARD: u16 = 1 | TARGET | SHOULDERS[3];
pub const GRAB: u16 = 2;
pub const KICK: u16 = 4;
pub const PUNCH: u16 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Arcade,
    Solo,
    Versus,
    Practice,
    Demo,
}

#[derive(Clone, Copy)]
pub struct Impact {
    pub point: Vec3,
    pub blocked: bool,
    pub heavy: bool,
    pub age: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready(u16),
    Play,
    Result(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Response {
    Hit,
    Counter,
    Blocked,
    /// A guard broken open.
    Broken,
    Throw,
}

/// A throw under way: its step, and the steps the thrower takes to its place.
#[derive(Clone, Copy)]
pub struct Hold {
    pub by: usize,
    id: u16,
    pub throw: usize,
    walk: Option<(Vec2, i32, u16)>,
    pub tick: u16,
    damage: [i32; 2],
}

/// WILD3's three shots, from the table at 0x800b1278: life, balance, launch, pitch and the volume that hits.
const SHOTS: [([i32; 2], [i16; 2], i32, i16); 3] =
    [([45, 240], [48, 768], 0, 0), ([10, 90], [48, 256], 341, 9), ([40, 240], [32, 640], 0, 6)];
const SHOT_RADIUS: f32 = 100.;
#[derive(Clone, Copy)]
pub struct Shot {
    pub place: Vec3,
    heading: i32,
    kind: usize,
    speed: f32,
    age: u8,
}

/// Only the last two seconds of the round are kept. The replay reads
/// snapshots without re-running gameplay, input handling or audio.
#[derive(Clone, Copy)]
pub struct Snapshot {
    pub players: [Player; 2],
    pub impact: Option<Impact>,
    pub hold: Option<Hold>,
    pub shots: [Option<Shot>; 2],
    /// From the player on the left of the screen to the other.
    pub axis: Vec2,
    /// How far the picture is from the last step to this one.
    pub mix: f32,
    pub ticks: u32,
}

pub struct Fight {
    pub mode: Mode,
    pub rules: [Rc<Rules>; 2],
    pub throws: [Rc<Vec<Throw>>; 2],
    pub players: [Player; 2],
    pub wins: [u8; 2],
    pub score: [u32; 2],
    pub phase: Phase,
    pub time: u16,
    pub limit: u16,
    pub goal: u8,
    pub armor: bool,
    pub camera: crate::settings::Camera,
    health: [u8; 2],
    pub paused: bool,
    pub impact: Option<Impact>,
    pub hold: Option<Hold>,
    pub shots: [Option<Shot>; 2],
    pub round: u16,
    pub ticks: u32,
    pub feedback: Option<(usize, Response, i32, u8)>,
    pub skill: u8,
    pub dummy: usize,
    pub guide: bool,
    axis: Vec2,
    history: VecDeque<Snapshot>,
    replay: Option<usize>,
    pads: [Vec<u16>; 2],
    latched: [u16; 2],
    before: [u16; 2],
    pub ring_out: bool,
    quiet: u16,
    seed: u32,
    cpu: [Cpu; 2],
}

#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    None,
    Hit,
    Guard,
    Round,
    Finish(usize),
    Continue,
    Leave,
}

enum Contact {
    Hit { stagger: [u16; 4], fall: [u16; 4], forced: bool, zone: usize },
    Block { guard: [u16; 4], broken: Option<[u16; 4]> },
}

/// What a volume does to the body it touches (the tables from 0x8004ef14 to 0x8004f194). The four moves are those of a
/// blow from ahead, from a side, from behind and from the other side.
fn contact(zone: i16, state: i16, away: bool, airborne: bool, flipped: bool) -> Option<Contact> {
    const STAGGER: [[u16; 4]; 3] = [[0x1d, 0x1e, 0x20, 0x1f], [0x21, 0x22, 0x24, 0x23], [0x25, 0x26, 0x28, 0x27]];
    const CROUCH: [[u16; 4]; 3] = [[0; 4], [0x29, 0x2a, 0x2c, 0x2b], [0x2d, 0x2e, 0x30, 0x2f]];
    const FALL: [[u16; 4]; 3] = [[0x31, 0x33, 0x37, 0x35], [0x31, 0x33, 0x37, 0x35], [0x39, 0x3b, 0x40, 0x3d]];
    let row = usize::try_from(zone / 3).ok()?;
    let state = state & 0x7f;
    if row == 3 {
        let id = [0x51, 0x52][usize::from(matches!(state, 5))] + if flipped { 0xb4 } else { 0 };
        return matches!(state, 4 | 5).then_some(Contact::Hit {
            stagger: [id; 4],
            fall: [id; 4],
            forced: false,
            zone: 2,
        });
    }
    // A guard does not cover the back.
    let state = if away && matches!(state, 2 | 3) { state - 2 } else { state };
    let hit = |stagger: [[u16; 4]; 3]| {
        Some(Contact::Hit { stagger: stagger[row], fall: FALL[row], forced: false, zone: row })
    };
    match (state, row) {
        (0 | 1, _) if airborne => Some(Contact::Hit { stagger: STAGGER[0], fall: FALL[0], forced: true, zone: row }),
        (_, _) if airborne => None,
        (0, _) | (2, 2) => hit(STAGGER),
        (1, 1 | 2) | (3, 1) => hit(CROUCH),
        (2, _) => Some(Contact::Block { guard: [0x17, 0x18, 0x17, 0x19], broken: Some([0x58, 0x58, 0, 0x58]) }),
        (3, 2) => Some(Contact::Block { guard: [0x1a, 0x1b, 0x1a, 0x1c], broken: Some([0x59, 0x59, 0, 0x59]) }),
        _ => None,
    }
}

/// The distance the disc compares (0x800540cc).
fn far(a: Vec3, b: Vec3) -> f32 {
    let d = (a - b).abs();
    let flat = d.x.max(d.y) + d.x.min(d.y) / 4.;
    flat.max(d.z) + flat.min(d.z) / 4.
}

struct Body {
    volumes: Vec<(i16, Vec3, f32)>,
}
impl Body {
    fn new(p: &Player, rules: &Rules, m: &Move, clip: &Clip) -> Self {
        let turned = if m.kind() & 0x2000 != 0 { 2048 } else { 0 };
        let ahead = facing(p.heading + turned);
        let base = p.pos / UNIT;
        let volumes = rules.volumes(clip, p.frame).zip(&rules.radii).map(|((state, [x, y, z]), &r)| {
            let at = Vec3::new(base.x + ahead.y * x + ahead.x * z, p.height + y, base.y - ahead.x * x + ahead.y * z);
            (state, at, f32::from(r))
        });
        Self { volumes: volumes.collect() }
    }
    /// What this body strikes the other with, on what and where; `None` for its state when both strike there.
    fn strikes(&self, other: &Self) -> Option<(i16, i16, Vec3)> {
        let mut both = None;
        for &(zone, at, r) in self.volumes.iter().filter(|v| v.0 >= 0) {
            for &(state, there, size) in &other.volumes {
                if far(at, there) <= r + size {
                    let hit = (zone, state, (at + there) * 0.5 * UNIT);
                    if state < 0 {
                        return Some(hit);
                    }
                    both.get_or_insert((zone, 0x80, hit.2));
                }
            }
        }
        both
    }
    fn touches(&self, other: &Self) -> bool {
        self.volumes.iter().any(|a| other.volumes.iter().any(|b| far(a.1, b.1) <= a.2 + b.2))
    }
}

struct Blow {
    life: i32,
    balance: i32,
    launch: [i16; 2],
    breaks: u16,
    push: i32,
    side: usize,
}

impl Hold {
    /// The step of the throw that is shown, once the thrower stands in its place.
    pub fn shown(&self, mix: f32) -> Option<f32> {
        (self.walk.is_none() && self.tick > 0).then(|| (f32::from(self.tick) - 2. + mix).max(0.))
    }
}

impl Fight {
    pub fn new(mode: Mode, ids: [usize; 2]) -> Result<Self> {
        let rules = [Rules::load(ids[0])?, Rules::load(ids[1])?];
        let throws = [Throw::load(ids[0], ids[1])?, Throw::load(ids[1], ids[0])?];
        Ok(Self::with(mode, ids, rules, throws))
    }
    fn with(mode: Mode, ids: [usize; 2], rules: [Rc<Rules>; 2], throws: [Rc<Vec<Throw>>; 2]) -> Self {
        Self {
            mode,
            rules,
            throws,
            ring_out: false,
            // The disc starts them 800 units apart.
            players: [Player::new(ids[0], -400. * UNIT), Player::new(ids[1], 400. * UNIT)],
            phase: if mode == Mode::Practice { Phase::Play } else { Phase::Ready(READY) },
            wins: [0; 2],
            score: [0; 2],
            time: CLOCK,
            limit: CLOCK,
            goal: 2,
            armor: true,
            camera: Default::default(),
            health: [100; 2],
            paused: false,
            pads: [vec![0; 64], vec![0; 64]],
            latched: [0; 2],
            before: [0; 2],
            impact: None,
            hold: None,
            shots: [None; 2],
            feedback: None,
            round: 1,
            ticks: 0,
            quiet: 0,
            seed: 9029,
            skill: 4,
            dummy: 0,
            guide: false,
            axis: Vec2::X,
            history: VecDeque::new(),
            replay: None,
            cpu: Default::default(),
        }
    }
    pub fn set_handicap(&mut self, health: [u8; 2]) {
        if self.mode == Mode::Versus {
            self.health = health;
            for (player, percent) in self.players.iter_mut().zip(health) {
                player.hp = FULL * i32::from(percent) / 100;
                player.trailing_hp = player.hp;
            }
        }
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            players: self.players,
            impact: self.impact,
            hold: self.hold,
            shots: self.shots,
            axis: self.axis,
            mix: if self.ticks.is_multiple_of(2) { 1. } else { 0.5 },
            ticks: self.ticks,
        }
    }
    fn record(&mut self) {
        if self.history.len() == 120 {
            self.history.pop_front();
        }
        self.history.push_back(self.snapshot());
    }
    pub fn displayed(&self) -> Snapshot {
        self.replay.and_then(|n| self.history.get(n / 2)).copied().unwrap_or_else(|| self.snapshot())
    }
    pub fn progress(&self) -> Option<f32> {
        self.replay.map(|n| n as f32 / (self.history.len() * 2) as f32)
    }
    pub fn winner(&self) -> Option<usize> {
        let [a, b] = self.players.map(|p| (!p.out, p.hp.max(-1)));
        (a != b).then_some(usize::from(a < b))
    }
    pub fn finished(&self) -> bool {
        self.wins.contains(&self.goal)
    }
    fn playing(&self) -> bool {
        self.phase == Phase::Play
    }
    fn live(&self) -> [bool; 2] {
        let winner = self.winner();
        [0, 1].map(|i| self.playing() || (winner == Some(i) && !self.players[i].out))
    }
    fn ring(&mut self) -> Ring<'_> {
        let live = self.live();
        let [a, b] = &self.rules;
        Ring {
            players: &mut self.players,
            rules: [a, b],
            history: [&self.pads[0], &self.pads[1]],
            live,
            shot: self.shots.map(|s| s.is_some()),
        }
    }
    fn look(&mut self) {
        let [a, b] = self.players.map(|p| p.pos);
        self.players[0].face(b);
        self.players[1].face(a);
        // The camera follows the shorter way round, so a jump over the opponent swaps the sides of the screen.
        let mut line = (b - a).normalize_or(self.axis);
        if line.dot(self.axis) < 0. {
            line = -line;
        }
        self.axis = self.axis.lerp(line, 0.35).normalize_or(line);
        for p in &mut self.players {
            let ahead = facing(p.heading).dot(self.axis);
            if ahead.abs() > 0.2 {
                p.mirrored = ahead < 0.;
            }
        }
    }

    fn step(&mut self) -> Event {
        self.look();
        for p in &mut self.players {
            p.fracture = p.fracture.saturating_sub(1);
            p.trailing_hp = (p.trailing_hp - 4).max(p.hp);
        }
        if self.hold.is_some() {
            return self.holding();
        }
        for i in 0..2 {
            if self.players[i].out { self.fall(i) } else { self.ring().step(i) }
        }
        self.look();
        for i in 0..2 {
            // A throw that hurts on landing.
            if let Some(damage) = self.players[i].landed.take() {
                self.hurt(1 - i, damage);
            }
        }
        let mut event = self.shoot();
        if event == Event::None {
            event = self.strike();
        }
        for i in 0..2 {
            self.edge(i);
        }
        for i in 0..2 {
            if let Some((id, wait)) = self.players[i].grab {
                if wait > 0 {
                    self.players[i].grab = Some((id, wait - 1));
                    continue;
                }
                self.players[i].grab = None;
                if self.ring().grabs(i, id).is_ok() {
                    self.seize(i, id);
                    break;
                }
            }
        }
        event
    }

    fn body(&self, i: usize) -> Option<Body> {
        let p = &self.players[i];
        let m = self.rules[i].get(p.id)?;
        Some(Body::new(p, &self.rules[i], m, self.rules[i].clip(m)?))
    }
    /// The blows and the bodies of this step (0x8004f19c).
    fn strike(&mut self) -> Event {
        let barred = |p: &Player, r: &Rules| {
            p.ledge.is_some() || p.out || p.hp < 0 || r.get(p.id).is_some_and(|m| m.kind() & 0x80 != 0)
        };
        if (0..2).any(|i| barred(&self.players[i], &self.rules[i])) {
            return Event::None;
        }
        let (Some(a), Some(b)) = (self.body(0), self.body(1)) else { return Event::None };
        let mut hits = [a.strikes(&b), b.strikes(&a)];
        for (i, hit) in hits.iter_mut().enumerate() {
            let m = self.rules[i].get(self.players[i].id);
            if m.is_none_or(|m| m.class() & 0x8000 == 0 || m.id() == self.players[1 - i].taken) {
                *hit = None;
            }
        }
        let life = [0, 1].map(|i| self.rules[i].get(self.players[i].id).map_or(0, |m| m.life()));
        if hits.iter().all(Option::is_some) && life[0] != life[1] {
            // The harder blow of two wins; equal ones trade.
            hits[usize::from(life[0] > life[1])] = None;
        }
        let before = self.players;
        let mut event = Event::None;
        for i in 0..2 {
            let (Some((zone, state, at)), Some(m)) = (hits[i], self.rules[i].get(before[i].id)) else { continue };
            let side = if zone == 9 { 0 } else { zone as usize % 3 };
            let blow = Blow {
                life: m.life(),
                balance: m.balance(),
                launch: m.launch(),
                breaks: m.breaks(),
                push: before[i].heading + if before[i].quarter == 1 { 2048 } else { 0 } + [0, -192, 192][side],
                side,
            };
            let id = m.id();
            match self.land(i, &before[1 - i], zone, state, at, blow) {
                Event::None => {}
                e => {
                    self.players[1 - i].taken = id;
                    event = e;
                }
            }
        }
        if event == Event::None && a.touches(&b) {
            self.part();
        }
        event
    }
    /// A blow on the opponent of `i`, who was `b`.
    fn land(&mut self, i: usize, b: &Player, zone: i16, state: i16, at: Vec3, blow: Blow) -> Event {
        let rules = self.rules[1 - i].clone();
        let Some(theirs) = rules.get(b.id) else { return Event::None };
        let Some(contact) = contact(zone, state, b.away, !b.grounded(), theirs.kind() & 0x2000 != 0) else {
            return Event::None;
        };
        // The quarter the blow comes from, as the side of the attack turns it.
        let from = ((self.players[i].toward + 2048 - b.heading + 512).rem_euclid(4096) >> 10) as usize;
        let quarter = (from + [0, 3, 1][blow.side]) % 4;
        self.quiet = 0;
        let target = &mut self.players[1 - i];
        target.push = blow.push.rem_euclid(4096);
        let (stagger, fall, forced, zone) = match contact {
            Contact::Block { guard, broken } => {
                let bit = if guard[0] == 0x17 { 2 } else { 4 };
                let broken = broken.map(|b| b[quarter]).filter(|&id| blow.breaks & bit != 0 && id != 0);
                if let Some(id) = broken.or((theirs.flags() & 8 == 0).then_some(guard[quarter])) {
                    target.reaction = Some(Reaction { id, damage: blow.life, launch: None });
                }
                let response = if broken.is_some() { Response::Broken } else { Response::Blocked };
                self.feedback = Some((i, response, 0, 32));
                self.impact = Some(Impact { point: at, blocked: true, heavy: broken.is_some(), age: 0 });
                return Event::Guard;
            }
            Contact::Hit { stagger, fall, forced, zone } => (stagger, fall, forced, zone),
        };
        let airborne = !b.grounded();
        let counter = theirs.class() & 0x8001 == 0x8001;
        // In eighths of the damage.
        let bonus = match (b.away, counter, airborne) {
            (true, _, false) | (false, true, false) => 4,
            (true, _, true) => 5,
            (false, true, true) => 6,
            (false, false, true) => 3,
            _ => 0,
        };
        let mut life = blow.life + blow.life * bonus / 8;
        if self.armor {
            let plate = &mut target.armor[zone];
            let whole = *plate;
            *plate = u8::try_from(i32::from(whole) - 2 * blow.life).unwrap_or(0);
            life += blow.life / [3, 3, 3, 4, 5, 6, 7, 8][usize::from(*plate >> 4)];
            if whole > 0 && *plate == 0 {
                target.fracture = 36;
            }
        }
        target.hp = (target.hp - life).max(if self.mode == Mode::Practice { 0 } else { -1 });
        target.balance -= blow.balance + blow.balance * bonus * 3 / 16;
        let ground = stagger == fall;
        let down = !ground && (forced || target.hp <= 0 || target.balance <= 0 || theirs.flags() & 0x1000 != 0);
        let (id, launch) = if !down {
            (stagger[quarter], None)
        } else if blow.breaks & 1 != 0 {
            (target.height, target.lift) = (0., 0.);
            (0x5f, Some([0; 2]))
        } else {
            (fall[quarter], Some(blow.launch))
        };
        if down {
            target.marks |= 0x4000;
        }
        target.reaction = Some(Reaction { id, damage: life, launch });
        let combo = if theirs.flags() & 0x10 != 0 { self.players[i].combo.saturating_add(1) } else { 1 };
        self.players[i].combo = combo;
        self.score[i] = self.score[i].saturating_add(life.max(0) as u32 * 50 * u32::from(combo));
        self.feedback = Some((i, if counter { Response::Counter } else { Response::Hit }, life, 38));
        self.impact = Some(Impact { point: at, blocked: false, heavy: down, age: 0 });
        Event::Hit
    }
    /// Bodies do not share a place (0x800504a4).
    fn part(&mut self) {
        let gap = self.players[0].pos.distance(self.players[1].pos) / UNIT;
        let airborne = self.players.iter().any(|p| !p.grounded());
        let by = match gap {
            _ if airborne && gap < 512. => (512. - gap) / 8. + 8.,
            0. ..128. => (128. - gap) * 4. + 32.,
            128. ..256. => 256. - gap + 16.,
            256. ..512. => (512. - gap) / 8. + 4.,
            _ => 3.,
        };
        let line = (self.players[1].pos - self.players[0].pos).normalize_or(self.axis);
        let of = |i: usize| self.rules[i].get(self.players[i].id).map_or((0, 0), |m| (m.flags(), m.kind()));
        let both = [of(0), of(1)];
        let moves = |i: usize| {
            let (own, other) = (both[i], both[1 - i]);
            // One in the air or reeling gives way alone.
            let yields = own.0 & 2 != 0 || (other.0 & 2 == 0 && other.0 & 0x10 != 0 && own.0 & 0x10 == 0);
            !yields && own.1 & 0x10 == 0
        };
        let moved = [moves(0), moves(1)];
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            if moved[i] {
                self.players[i].pos += line * side * by * UNIT;
            }
        }
    }
    /// The ring's edge (0x80041c38).
    fn edge(&mut self, i: usize) {
        let other = &self.players[1 - i];
        let (gone, hanging) = (other.out, other.ledge.is_some());
        let playing = self.playing();
        let p = &mut self.players[i];
        if p.pos.abs().max_element() < EDGE || p.ledge.is_some() || p.out {
            return;
        }
        if self.mode == Mode::Practice || (!playing && p.hp >= 0) {
            p.pos = p.pos.clamp(Vec2::splat(-EDGE + 0.01), Vec2::splat(EDGE - 0.01));
            return;
        }
        if gone || (p.grounded() && p.hp >= 0 && !hanging) {
            self.ring().hang(i);
        } else {
            p.out = true;
            p.push = heading(p.pos);
            p.speed = 16.;
            p.gravity = 5242. / 65536. * 100.;
            p.lift = p.lift.min(0.) - 16.;
            p.reaction = None;
            self.ring_out = true;
            let id = if p.away { 0x43 } else { 0x42 };
            self.ring().start(i, id);
            let p = &mut self.players[i];
            (p.lift, p.gravity) = (-16., 8.);
        }
    }
    fn fall(&mut self, i: usize) {
        let p = &mut self.players[i];
        p.remember();
        p.tick = p.tick.saturating_add(1);
        if p.height > ABYSS {
            p.pos += facing(p.push) * 16. * UNIT;
            p.height = (p.height + p.lift).max(ABYSS);
            p.lift -= p.gravity;
        }
    }

    fn shoot(&mut self) -> Event {
        let mut event = Event::None;
        for i in 0..2 {
            let p = self.players[i];
            if p.tick == 1
                && let Some(m) = self.rules[i].get(p.id)
                && m.shoots()
                && m.extra() < SHOTS.len()
            {
                let ahead = facing(p.heading);
                let at = p.pos + ahead * 256. * UNIT;
                let place = Vec3::new(at.x, (p.height + if m.extra() == 2 { 120. } else { 400. }) * UNIT, at.y);
                self.shots[i] = Some(Shot { place, heading: p.heading, kind: m.extra(), speed: 32., age: 0 });
            }
            let Some(mut s) = self.shots[i] else { continue };
            let (damage, launch, pitch, zone) = SHOTS[s.kind];
            s.speed = (s.speed + 8.).min(256.);
            let ahead = facing(s.heading);
            let fall = if pitch == 0 { 0. } else { (pitch as f32 / 4096. * std::f32::consts::TAU).sin() };
            s.place += Vec3::new(ahead.x, -fall, ahead.y) * s.speed * UNIT;
            s.age += 1;
            let over = s.place.y < 0. || s.age >= 90 || s.place.x.abs().max(s.place.z.abs()) > EDGE;
            self.shots[i] = (!over).then_some(s);
            let victim = self.players[1 - i];
            let Some(body) = self.body(1 - i).filter(|_| victim.ledge.is_none() && !victim.out && victim.hp >= 0)
            else {
                continue;
            };
            let at = s.place / UNIT;
            let touched = body.volumes.iter().filter(|v| far(v.1, at) <= v.2 + SHOT_RADIUS);
            for state in touched.map(|v| if v.0 < 0 { v.0 } else { 0x80 }).collect::<Vec<_>>() {
                let blow = Blow { life: damage[0], balance: damage[1], launch, breaks: 0, push: s.heading, side: 0 };
                let e = self.land(i, &victim, zone, state, s.place, blow);
                if e != Event::None {
                    self.shots[i] = None;
                    event = e;
                    break;
                }
            }
        }
        event
    }

    /// A grab that holds: the thrower takes its place, then both play the throw.
    fn seize(&mut self, i: usize, id: u16) {
        let rules = self.rules[i].clone();
        let Some(m) = rules.get(id) else { return };
        let Some(throw) = self.throws[i].get(m.extra()) else { return };
        let gap = self.players[0].pos.distance(self.players[1].pos) / UNIT;
        // A closer grab hurts more.
        let near = (((f32::from(m.range()) - gap) / 13.) as i32).clamp(0, 50);
        let damage = [m.life() + near, m.balance() + near * 3 / 2];
        let victim = self.players[1 - i];
        let ahead = facing(victim.heading);
        let behind = matches!(m.next[5] & 15, 1 | 2 | 9 | 10);
        let sign = if behind { -1. } else { 1. };
        let place = (Vec2::new(-ahead.y, ahead.x) * throw.place[0] + ahead * throw.place[1]) * sign;
        let look = if behind { victim.heading } else { victim.heading + 2048 };
        let ticks = rules.clip(m).map_or(1, |c| c.ticks.max(1));
        let walk = (m.next[2] as u16 & 0x8000 == 0).then_some((victim.pos + place * UNIT, look, ticks));
        self.hold = Some(Hold { by: i, id, throw: m.extra(), walk, tick: 0, damage });
        for p in &mut self.players {
            (p.reaction, p.grab, p.queued) = (None, None, None);
            p.stop = -1;
            p.combo = 0;
        }
        let low = m.next[5] & 15 >= 8;
        let mut ring = self.ring();
        ring.start(i, id);
        ring.start(1 - i, if low { 0x0d } else { 0 });
        self.quiet = 0;
    }
    fn holding(&mut self) -> Event {
        let Some(mut h) = self.hold else { return Event::None };
        let (i, j) = (h.by, 1 - h.by);
        for p in &mut self.players {
            p.remember();
        }
        if let Some((to, look, ticks)) = h.walk {
            let p = &mut self.players[i];
            let left = f32::from(ticks);
            p.pos += (to - p.pos) / left;
            let turn = (look - p.heading + 2048).rem_euclid(4096) - 2048;
            p.heading = (p.heading + turn / i32::from(ticks)).rem_euclid(4096);
            p.frame = p.frame.saturating_add(1);
            for p in &mut self.players {
                p.tick = p.tick.saturating_add(1);
            }
            h.walk = (ticks > 1).then_some((to, look, ticks - 1));
            self.hold = Some(h);
            return Event::None;
        }
        h.tick += 1;
        self.hold = Some(h);
        let throws = self.throws[i].clone();
        let Some(t) = throws.get(h.throw) else {
            self.hold = None;
            return Event::None;
        };
        if h.tick < t.tracks[0].ticks() {
            if i32::from(h.tick) == i32::from(t.hurt) {
                self.hurt(i, h.damage);
                return Event::Hit;
            }
            return Event::None;
        }
        self.hold = None;
        let rules = self.rules[i].clone();
        let Some(m) = rules.get(h.id) else { return Event::None };
        let how = m.next[2] as u16;
        let base = self.players[i];
        let ahead = facing(base.heading);
        let ends = [t.tracks[0].last(), t.tracks[1].last()];
        let spot = |[x, _, z]: [f32; 3]| base.pos + (Vec2::new(ahead.y, -ahead.x) * x + ahead * z) * UNIT;
        self.players[j].heading = (base.heading + 2048).rem_euclid(4096);
        if how & 1 != 0 {
            self.players[j].pos = spot(ends[1]);
        }
        if how & 0x200 != 0 {
            self.players[i].pos = spot(ends[0]);
        }
        if how & 2 != 0 {
            self.players[j].heading = base.heading;
        }
        self.players[j].push = base.heading;
        let mut ring = self.ring();
        ring.start(i, m.next[0] as u16);
        ring.start(j, m.next[1] as u16);
        let victim = &mut self.players[j];
        if how & 0x20 != 0 {
            victim.height = (ends[1][1] - 380.).max(0.);
        }
        /// Speed, lift, gravity and direction (0x800ae82c).
        const LAUNCH: [[i32; 4]; 4] = [[208, 108, 72, 2048], [768, 64, 96, 0], [160, 80, 80, 0], [1024, 64, 96, 2048]];
        if let Some([speed, lift, gravity, turn]) = usize::try_from(m.next[3]).ok().and_then(|n| LAUNCH.get(n)) {
            victim.speed = *speed as f32 / 16.;
            victim.lift = *lift as f32;
            victim.gravity = *gravity as f32 * 5242. / 65536.;
            victim.push = (base.heading + turn).rem_euclid(4096);
        }
        victim.marks |= 0x4000;
        if how & 0x100 != 0 {
            victim.pending = Some(h.damage);
        }
        let done = how & 0x180 == 0;
        if done {
            self.hurt(i, h.damage);
        }
        for p in &mut self.players {
            p.remember();
            p.previous = None;
        }
        if done { Event::Hit } else { Event::None }
    }
    /// The damage of a throw by `i`.
    fn hurt(&mut self, i: usize, [life, balance]: [i32; 2]) {
        let floor = if self.mode == Mode::Practice { 0 } else { -1 };
        let victim = &mut self.players[1 - i];
        victim.hp = (victim.hp - life).max(floor);
        victim.balance -= balance;
        let point = Vec3::new(victim.pos.x, 0.8, victim.pos.y);
        self.impact = Some(Impact { point, blocked: false, heavy: true, age: 0 });
        self.score[i] = self.score[i].saturating_add(life.max(0) as u32 * 50);
        self.feedback = Some((i, Response::Throw, life, 38));
    }

    fn restart(&mut self, next_round: bool) {
        let ids = self.players.map(|p| p.fighter);
        let mut next = Self::with(self.mode, ids, self.rules.clone(), self.throws.clone());
        next.skill = self.skill;
        next.limit = self.limit;
        next.time = self.limit;
        next.goal = self.goal;
        next.armor = self.armor;
        next.camera = self.camera;
        next.set_handicap(self.health);
        next.dummy = self.dummy;
        if next_round {
            next.wins = self.wins;
            next.score = self.score;
            next.round = self.round.saturating_add(1);
            next.seed = self.seed;
        }
        *self = next;
    }
    pub fn tick(&mut self, input: &Input) -> Event {
        let key = |k| input.keys.iter().any(|v| v.1 == k);
        if let Some(n) = self.replay {
            if key(Key::Back) || key(Key::Start) || n + 1 >= self.history.len() * 2 {
                self.replay = None;
            } else if !input.blurred {
                self.replay = Some(n + 1);
            }
            return Event::None;
        }
        if self.mode != Mode::Demo
            && !self.paused
            && self.finished()
            && key(Key::Button(1))
            && matches!(self.phase,Phase::Result(n) if n>=45)
            && !self.history.is_empty()
        {
            self.replay = Some(0);
            return Event::None;
        }
        if key(Key::Back) {
            return Event::Leave;
        }
        if self.mode == Mode::Demo && key(Key::Start) {
            self.mode = Mode::Solo;
            self.paused = false;
            return Event::None;
        }
        if input.blurred {
            self.paused = true;
        } else if key(Key::Start) {
            if !self.paused && matches!(self.phase, Phase::Result(n) if n >= 45) && self.finished() {
                return Event::Continue;
            }
            if !matches!(self.phase, Phase::Result(_)) || self.paused {
                self.paused = !self.paused;
            }
            return Event::None;
        }
        if self.paused {
            if key(Key::Button(2)) {
                self.restart(false);
            }
            return Event::None;
        }
        if self.mode != Mode::Practice && matches!(self.phase, Phase::Play | Phase::Result(0..=29)) {
            self.record();
        }
        self.ticks = self.ticks.wrapping_add(1);
        if let Some(h) = &mut self.impact {
            h.age += 1;
            if h.age >= 15 {
                self.impact = None
            }
        }
        self.feedback = self.feedback.and_then(|(i, r, d, n)| (n > 1).then_some((i, r, d, n - 1)));
        for ((latched, before), pad) in self.latched.iter_mut().zip(&mut self.before).zip(input.pads) {
            let now = original(pad);
            *latched |= now & !*before;
            *before = now;
        }
        let mut event = Event::None;
        // A step at every second tick; a tap between two steps still counts.
        if !self.ticks.is_multiple_of(2) {
            for i in 0..2 {
                let pad = self.pad(i, input.pads[i]);
                self.latched[i] = 0;
                self.pads[i].insert(0, pad);
                self.pads[i].truncate(64);
            }
            event = self.step();
        }
        match self.phase {
            Phase::Ready(n) => {
                self.phase = if n <= 1 { Phase::Play } else { Phase::Ready(n - 1) };
                return if n == 1 { Event::Round } else { Event::None };
            }
            Phase::Result(n) => {
                self.phase = Phase::Result(n.saturating_add(1));
                if n >= 145 {
                    if !self.finished() {
                        self.restart(true)
                    } else if self.mode == Mode::Demo {
                        return Event::Leave;
                    }
                }
                return Event::None;
            }
            Phase::Play => {}
        }
        if self.mode == Mode::Practice {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet > 120 {
                self.players[1].hp = FULL;
                self.players[1].armor = [ARMOR; 3];
            }
            return event;
        }
        if self.limit != 0 {
            self.time = self.time.saturating_sub(1);
        }
        let over = self.players.iter().any(|p| p.hp < 0 || p.out);
        if (self.limit != 0 && self.time == 0 && self.hold.is_none()) || over {
            self.phase = Phase::Result(0);
            if let Some(i) = self.winner() {
                self.wins[i] += 1;
                self.score[i] = self.score[i].saturating_add(1000 + u32::from(self.time / 60) * 50);
                return Event::Finish(i);
            }
        }
        event
    }
    /// What fighter `i` holds in this step, left and right as on the screen.
    fn pad(&mut self, i: usize, held: u16) -> u16 {
        if !self.playing() {
            return 0;
        }
        if self.mode == Mode::Demo || (i == 1 && matches!(self.mode, Mode::Solo | Mode::Arcade)) {
            let mut cpu = std::mem::take(&mut self.cpu[i]);
            let mut seed = self.seed;
            let (skill, held) = (self.skill, self.hold.is_some());
            let asked = if held { 0 } else { cpu.input(i, &self.ring(), skill, &mut seed) };
            (self.cpu[i], self.seed) = (cpu, seed);
            return self.players[i].read(asked);
        }
        if i == 1 && self.mode == Mode::Practice {
            return [0, pad::GUARD, pad::GUARD | pad::DOWN][self.dummy];
        }
        original(held) | self.latched[i]
    }
}

/// A pad as the disc's commands read it.
fn original(held: u16) -> u16 {
    [
        (UP, pad::UP),
        (RIGHT, pad::FORWARD),
        (DOWN, pad::DOWN),
        (LEFT, pad::BACK),
        (GUARD, pad::GUARD),
        (KICK, pad::KICK),
        (PUNCH, pad::PUNCH),
        (GRAB, pad::PUNCH | pad::GUARD),
    ]
    .into_iter()
    .fold(0, |out, (bit, to)| if held & bit != 0 { out | to } else { out })
}
