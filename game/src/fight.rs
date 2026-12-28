//! Local 60 Hz matches. Both players' contacts use the same snapshot.
pub use crate::player::Action;
use crate::{
    cpu::Cpu,
    moves::{Attack, Level, Move},
    player::Player,
};
use glam::Vec2;
use kumite_sdk::{Input, Key, button::*};
use std::collections::VecDeque;

pub const CLOCK: u16 = 60 * 60;
const READY: u16 = 80;
const GAP: f32 = 1.1;
const EDGE: f32 = 11.7;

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
    pub point: Vec2,
    pub low: bool,
    pub blocked: bool,
    pub heavy: bool,
    pub age: u8,
}
impl Impact {
    pub fn position(self) -> glam::Vec3 {
        glam::Vec3::new(self.point.x, if self.low { 0.42 } else { 1.4 }, self.point.y)
    }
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
    Escape,
    Throw,
}

/// Only the last two seconds of the round are kept. The replay reads
/// snapshots without re-running gameplay, input handling or audio.
#[derive(Clone, Copy)]
pub struct Snapshot {
    pub players: [Player; 2],
    pub impact: Option<Impact>,
    pub ticks: u32,
}
impl Snapshot {
    pub fn axis(self) -> Vec2 {
        (self.players[1].pos - self.players[0].pos).normalize_or(Vec2::X)
    }
}

pub struct Fight {
    pub mode: Mode,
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
    pub round: u16,
    pub ticks: u32,
    pub feedback: Option<(usize, Response, u8, u8)>,
    pub skill: u8,
    pub dummy: usize,
    pub guide: bool,
    history: VecDeque<Snapshot>,
    replay: Option<usize>,
    previous: [u16; 2],
    pub ring_out: bool,
    freeze: u8,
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

fn contact(a: Player, b: Player) -> Option<(Attack, Move, Response)> {
    let Action::Attack(kind) = a.action else { return None };
    let m = kind.motion(a.fighter);
    if a.contact || !(m.startup..m.startup + m.active).contains(&a.frame) {
        return None;
    }
    let delta = b.pos - a.pos;
    if delta.length() > m.reach || delta.dot(a.locked) <= 0. || a.locked.perp_dot(delta).abs() > m.width {
        return None;
    }
    let low = m.level == Level::Low;
    let crouching = matches!(
        b.action,
        Action::Crouch | Action::Block(true) | Action::Guarded(true) | Action::Attack(Attack::Low | Attack::Sweep)
    );
    let airborne = b.height() > 0.22;
    match b.action {
        Action::Down | Action::Thrown | Action::Rise | Action::Catch | Action::Climb | Action::Fall => return None,
        Action::Hang if !low => return None,
        _ => {}
    }
    let separation = a.height() - b.height();
    if !(-1.35..=1.18).contains(&separation) || (m.level == Level::High && crouching) || (low && airborne) {
        return None;
    }
    let response = if m.level == Level::Grab {
        if airborne || crouching || matches!(b.action, Action::Hit(_) | Action::Guarded(_)) {
            return None;
        }
        if b.can_break() { Response::Escape } else { Response::Throw }
    } else if matches!(b.action,Action::Block(l)|Action::Guarded(l) if low==l) {
        Response::Blocked
    } else if let Action::Attack(other) = b.action
        && b.frame < other.motion(b.fighter).startup
    {
        Response::Counter
    } else {
        Response::Hit
    };
    Some((kind, m, response))
}

impl Fight {
    pub fn new(mode: Mode, ids: [usize; 2]) -> Self {
        Self {
            mode,
            ring_out: false,
            players: [Player::new(ids[0], -1.23), Player::new(ids[1], 1.23)],
            phase: if mode == Mode::Practice { Phase::Play } else { Phase::Ready(READY) },
            wins: [0; 2],
            score: [0; 2],
            time: CLOCK,
            limit: CLOCK,
            goal: 2,
            armor: false,
            camera: Default::default(),
            health: [100; 2],
            paused: false,
            previous: [0; 2],
            freeze: 0,
            impact: None,
            feedback: None,
            round: 1,
            ticks: 0,
            quiet: 0,
            seed: 9029,
            skill: 4,
            dummy: 0,
            guide: false,
            history: VecDeque::new(),
            replay: None,
            cpu: Default::default(),
        }
    }
    pub fn set_handicap(&mut self, health: [u8; 2]) {
        if self.mode == Mode::Versus {
            self.health = health;
            for (player, hp) in self.players.iter_mut().zip(health) {
                player.hp = hp;
                player.trailing_hp = hp;
            }
        }
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot { players: self.players, impact: self.impact, ticks: self.ticks }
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
    fn axis(&self) -> Vec2 {
        self.snapshot().axis()
    }
    pub fn winner(&self) -> Option<usize> {
        let [a, b] = self.players.map(|p| p.hp);
        (a != b).then_some(usize::from(a < b))
    }
    pub fn finished(&self) -> bool {
        self.wins.contains(&self.goal)
    }
    fn space(&mut self) {
        let axis = self.axis();
        let [a, b] = &mut self.players;
        let push = (GAP - a.pos.distance(b.pos)).max(0.);
        let share = if a.off_edge() {
            0.
        } else if b.off_edge() {
            1.
        } else {
            0.5
        };
        a.pos -= axis * push * share;
        b.pos += axis * push * (1. - share);
        for p in [a, b] {
            let displaced = matches!(p.action, Action::Hit(_) | Action::Down | Action::Thrown);
            if p.pos.abs().max_element() > EDGE && self.mode != Mode::Practice && displaced && p.hp > 0 {
                p.locked = if p.pos.x.abs() >= p.pos.y.abs() {
                    -Vec2::X * p.pos.x.signum()
                } else {
                    -Vec2::Y * p.pos.y.signum()
                };
                if p.caught {
                    p.react(Action::Fall, 0, Vec2::ZERO);
                    p.hp = 0;
                } else {
                    p.react(Action::Catch, 0, Vec2::ZERO);
                    p.caught = true;
                }
            }
            p.pos = p.pos.clamp(Vec2::splat(-EDGE), Vec2::splat(EDGE));
            self.ring_out |= p.action == Action::Fall;
        }
    }
    fn resolve(&mut self) -> Event {
        let before = self.players;
        let hits = [contact(before[0], before[1]), contact(before[1], before[0])];
        let mut sound = Event::None;
        for i in 0..2 {
            let j = 1 - i;
            let Some((kind, m, response)) = hits[i] else { continue };
            // A simultaneous strike beats a grab. Two grabs break each other.
            if kind == Attack::Throw && hits[j].is_some() && (response != Response::Escape || i == 1) {
                continue;
            }
            let (a, b) = (before[i], before[j]);
            let blocked = matches!(response, Response::Blocked | Response::Escape);
            let low = m.level == Level::Low;
            let heavy = m.knockdown && !blocked;
            self.freeze = self.freeze.max(if blocked {
                3
            } else if heavy {
                8
            } else {
                5
            });
            self.quiet = 0;
            self.impact = Some(Impact { point: b.pos - a.locked * 0.30, low, blocked, heavy, age: 0 });
            self.players[i].contact = true;
            if blocked {
                let push = if response == Response::Escape { 0.10 } else { 0.033 };
                if response == Response::Escape {
                    self.players[i].react(Action::Guarded(false), 13, -a.locked * push);
                }
                self.players[j].react(Action::Guarded(low), if m.knockdown { 13 } else { 8 }, a.locked * push);
                self.feedback = Some((i, response, 0, 32));
                sound = Event::Guard;
                continue;
            }
            let combo = if matches!(b.action, Action::Hit(_)) { a.combo.saturating_add(1) } else { 1 };
            let damage = if response == Response::Counter {
                m.damage + 3
            } else {
                ((u16::from(m.damage) * u16::from(11 - combo.min(4)) / 10) as u8).max(1)
            };
            let target = &mut self.players[j];
            let damage = if self.armor { target.absorb(m.level, damage) } else { damage };
            let points = u32::from(damage.min(target.hp)) * 100 * u32::from(combo);
            self.score[i] = self.score[i].saturating_add(points);
            target.hp = target.hp.saturating_sub(damage).max(u8::from(self.mode == Mode::Practice));
            let stun = match kind {
                Attack::Strike | Attack::Lunge | Attack::Low => 26,
                _ => 30,
            };
            let push = if kind == Attack::Throw {
                0.41
            } else if heavy {
                0.20
            } else {
                0.042
            };
            let hurt = if b.action == Action::Hang {
                target.hp = 0;
                Action::Fall
            } else if kind == Attack::Throw {
                Action::Thrown
            } else if heavy || b.height() > 0.22 || combo >= 3 || target.hp == 0 {
                Action::Down
            } else {
                Action::Hit(m.level)
            };
            target.react(hurt, stun, a.locked * push);
            if hurt == Action::Fall {
                target.recoil = Vec2::ZERO;
            }
            // A trade interrupts both attacks. Neither side can cancel out of hit stun.
            let attacker = &mut self.players[i];
            if matches!(attacker.action, Action::Attack(_)) {
                if kind == Attack::Throw {
                    attacker.start(Action::Toss);
                }
                attacker.confirmed = true;
                attacker.combo = combo;
                attacker.combo_time = 48;
            }
            self.feedback = Some((i, response, damage, 38));
            sound = Event::Hit;
        }
        self.space();
        sound
    }
    fn restart(&mut self, next_round: bool) {
        let mut next = Self::new(self.mode, self.players.map(|p| p.fighter));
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
        match self.phase {
            Phase::Ready(n) => {
                self.phase = if n <= 1 { Phase::Play } else { Phase::Ready(n - 1) };
                for p in &mut self.players {
                    p.frame += 1;
                }
                return if n == 1 { Event::Round } else { Event::None };
            }
            Phase::Result(n) => {
                // Let the winning attack finish before returning to neutral.
                for p in &mut self.players {
                    if p.hp > 0 && n == 19 && matches!(p.action, Action::Attack(_) | Action::Toss) {
                        p.start(Action::Idle);
                    }
                    p.age();
                    p.slide();
                    p.pos = p.pos.clamp(Vec2::splat(-EDGE), Vec2::splat(EDGE));
                }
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
        let mut pads = [input.pads[0], input.pads[1]];
        for (i, pad) in pads.iter_mut().enumerate() {
            if self.mode == Mode::Demo || (i == 1 && matches!(self.mode, Mode::Solo | Mode::Arcade)) {
                *pad = if self.freeze > 0 {
                    self.previous[i]
                } else {
                    self.cpu[i].input(i, self.players, self.skill, &mut self.seed)
                };
            } else if i == 1 && self.mode == Mode::Practice {
                *pad = [0, 4, 4 | DOWN][self.dummy];
            }
            self.players[i].queue(*pad, *pad & !self.previous[i], if i == 0 { RIGHT } else { LEFT }, self.freeze > 0);
        }
        self.previous = pads;
        if self.freeze > 0 {
            self.freeze -= 1;
            return Event::None;
        }
        let axis = self.axis();
        self.players[0].advance(pads[0], axis, 1.);
        self.players[1].advance(pads[1], -axis, -1.);
        self.space();
        let event = self.resolve();
        if self.mode == Mode::Practice {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet > 120 {
                self.players[1].hp = 100;
                self.players[1].armor = [crate::player::ARMOR; 3];
            }
        } else {
            if self.limit != 0 {
                self.time = self.time.saturating_sub(1);
            }
            if (self.limit != 0 && self.time == 0) || self.players.iter().any(|p| p.hp == 0) {
                self.phase = Phase::Result(0);
                for p in &mut self.players {
                    p.air = 0;
                    if p.hp > 0 {
                        if !p.confirmed || !matches!(p.action, Action::Attack(_) | Action::Toss) {
                            p.start(Action::Idle);
                        }
                    } else if !matches!(p.action, Action::Down | Action::Thrown | Action::Fall) {
                        p.start(Action::Down);
                    }
                }
                if let Some(i) = self.winner() {
                    self.wins[i] += 1;
                    self.score[i] = self.score[i].saturating_add(1000 + u32::from(self.time / 60) * 50);
                    return Event::Finish(i);
                }
            }
        }
        event
    }
}
