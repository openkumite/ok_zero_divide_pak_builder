//! Local 60 Hz matches. Resolve both players against the same positions so simultaneous attacks can trade.
use crate::moves::Attack;
use glam::Vec2;
use kumite_sdk::{Input, Key, button::*};

pub const CLOCK: u16 = 30 * 60;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    Step(bool),
    Block(bool),
    Attack(Attack),
    Hit,
    Down,
}

#[derive(Clone, Copy)]
pub struct Player {
    pub fighter: usize,
    pub pos: Vec2,
    pub hp: u8,
    pub action: Action,
    pub frame: u16,
    pub combo: u8,
    chain: u16,
    locked: Vec2,
    buffer: Option<(Attack, u8)>,
}

impl Player {
    fn new(fighter: usize, x: f32) -> Self {
        Self {
            fighter,
            pos: Vec2::new(x, 0.),
            hp: 100,
            action: Action::Idle,
            frame: 0,
            combo: 0,
            chain: 0,
            locked: Vec2::X,
            buffer: None,
        }
    }
    fn set(&mut self, action: Action) {
        if self.action != action {
            self.frame = 0;
            self.action = action;
        }
    }
    pub fn facing(self, axis: Vec2) -> Vec2 {
        if matches!(self.action, Action::Attack(_)) { self.locked } else { axis }
    }
    fn queue(&mut self, pad: u16, press: u16, frozen: bool) {
        let low = pad & DOWN != 0;
        let attack = if press & 8 != 0 || press & 3 == 3 {
            Some(Attack::Power)
        } else if press & 2 != 0 {
            Some(if low { Attack::Sweep } else { Attack::Kick })
        } else if press & 1 != 0 {
            Some(Attack::Strike)
        } else {
            None
        };
        if let Some(a) = attack {
            self.buffer = Some((a, 9));
        } else if !frozen {
            self.buffer = self.buffer.filter(|(_, n)| *n > 1).map(|(a, n)| (a, n - 1));
        }
    }
    fn advance(&mut self, pad: u16, axis: Vec2, sign: f32) {
        self.frame = self.frame.wrapping_add(1);
        self.chain = self.chain.saturating_sub(1);
        if self.chain == 0 {
            self.combo = 0;
        }
        let low = pad & DOWN != 0;
        match self.action {
            Action::Hit if self.frame < 16 => return,
            Action::Attack(a) => {
                let m = a.motion(self.fighter);
                if self.frame <= m.startup {
                    self.pos += self.locked * if a == Attack::Power { 0.019 } else { 0.012 };
                }
                let cancel =
                    a == Attack::Strike && self.combo > 0 && self.buffer.is_some() && self.frame >= m.startup + 6;
                if self.frame < m.duration && !cancel {
                    return;
                }
            }
            _ => {}
        }
        if let Some((a, _)) = self.buffer.take() {
            self.locked = axis;
            self.frame = 0;
            self.action = Action::Attack(a);
        } else if pad & (4 | TARGET | SHOULDERS[3]) != 0 {
            self.set(Action::Block(low));
        } else {
            let held = |bit| f32::from(u8::from(pad & bit != 0));
            let forward = sign * (held(RIGHT) - held(LEFT));
            let side = sign * (held(DOWN) - held(UP));
            self.set(if forward == 0. && side == 0. { Action::Idle } else { Action::Step(forward >= 0.) });
            self.pos += axis * forward * if forward > 0. { 0.053 } else { 0.039 };
            self.pos += axis.perp() * (side * 0.038);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Impact {
    pub point: Vec2,
    pub low: bool,
    pub blocked: bool,
    pub age: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready(u16),
    Play,
    Result(u16),
}

pub struct Fight {
    pub mode: Mode,
    pub players: [Player; 2],
    pub wins: [u8; 2],
    pub phase: Phase,
    pub time: u16,
    pub paused: bool,
    pub impact: Option<Impact>,
    pub round: u16,
    pub ticks: u32,
    previous: [u16; 2],
    pub ring_out: bool,
    freeze: u8,
    quiet: u16,
    seed: u32,
    cpu: [u16; 2],
    think: [u8; 2],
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

impl Fight {
    pub fn new(mode: Mode, ids: [usize; 2]) -> Self {
        Self {
            mode,
            ring_out: false,
            players: [Player::new(ids[0], -1.23), Player::new(ids[1], 1.23)],
            phase: if mode == Mode::Practice { Phase::Play } else { Phase::Ready(READY) },
            wins: [0; 2],
            time: CLOCK,
            paused: false,
            previous: [0; 2],

            freeze: 0,
            impact: None,
            round: 1,
            ticks: 0,
            quiet: 0,
            seed: 9029,
            cpu: [0; 2],
            think: [0; 2],
        }
    }
    pub fn axis(&self) -> Vec2 {
        (self.players[1].pos - self.players[0].pos).normalize_or(Vec2::X)
    }
    pub fn winner(&self) -> Option<usize> {
        let [a, b] = self.players.map(|p| p.hp);
        (a != b).then_some(usize::from(a < b))
    }
    pub fn finished(&self) -> bool {
        self.wins.contains(&2)
    }
    fn ai(&mut self, i: usize) -> u16 {
        if self.think[i] > 0 {
            self.think[i] -= 1;
            return self.cpu[i];
        }
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let r = (self.seed >> 16) % 100;
        let [a, b] = [self.players[i], self.players[1 - i]];
        let gap = a.pos.distance(b.pos);
        let approach = if i == 0 { RIGHT } else { LEFT };
        self.think[i] = 8 + (r % 9) as u8;
        self.cpu[i] = if gap > 1.68 {
            approach
        } else if matches!(b.action, Action::Attack(_)) && r < 39 {
            4 | if r < 13 { DOWN } else { 0 }
        } else {
            match r {
                0..=12 => approach,
                13..=20 => {
                    if i == 0 {
                        LEFT
                    } else {
                        RIGHT
                    }
                }
                21..=29 => UP,
                30..=36 => 4,
                37..=57 => 1,
                58..=73 => 2,
                74..=85 => DOWN | 2,
                _ => 8,
            }
        };
        self.cpu[i]
    }
    fn space(&mut self) {
        let axis = self.axis();
        let [a, b] = &mut self.players;
        let push = (GAP - a.pos.distance(b.pos)).max(0.) * 0.5;
        for (p, delta) in [(a, -axis * push), (b, axis * push)] {
            p.pos += delta;
            if p.pos.abs().max_element() > EDGE && self.mode != Mode::Practice && p.action == Action::Hit {
                p.hp = 0;
                self.ring_out = true;
            }
            p.pos = p.pos.clamp(Vec2::splat(-EDGE), Vec2::splat(EDGE));
        }
    }
    fn contact(&mut self) -> Event {
        let before = self.players;
        let mut sound = Event::None;
        for i in 0..2 {
            let j = 1 - i;
            let (a, b) = (before[i], before[j]);
            let Action::Attack(kind) = a.action else { continue };
            let m = kind.motion(a.fighter);
            let delta = b.pos - a.pos;
            let low = kind == Attack::Sweep;
            let width = if low { 0.9 } else { 0.43 };
            if a.frame != m.startup
                || delta.length() > m.reach
                || delta.dot(a.locked) <= 0.
                || a.locked.perp_dot(delta).abs() > width
            {
                continue;
            }
            if kind == Attack::Strike && b.action == Action::Block(true) {
                continue;
            }
            let blocked = b.action == Action::Block(low);
            self.freeze = if blocked {
                3
            } else if kind == Attack::Power {
                8
            } else {
                5
            };
            self.quiet = 0;
            self.impact = Some(Impact { point: b.pos - a.locked * 0.22, low, blocked, age: 0 });
            let target = &mut self.players[j];
            target.pos += a.locked
                * if blocked {
                    0.15
                } else if kind == Attack::Power {
                    0.69
                } else {
                    0.26
                };
            if blocked {
                sound = Event::Guard;
                continue;
            }
            target.hp = target.hp.saturating_sub(m.damage);
            if self.mode == Mode::Practice {
                target.hp = target.hp.max(1)
            }
            target.action = Action::Hit;
            target.frame = 0;
            target.buffer = None;
            let attacker = &mut self.players[i];
            attacker.combo = attacker.combo.saturating_add(1);
            attacker.chain = 35;
            sound = Event::Hit;
        }
        self.space();
        sound
    }
    fn next_round(&mut self) {
        let mut next = Self::new(self.mode, self.players.map(|p| p.fighter));
        next.wins = self.wins;
        next.round = self.round.saturating_add(1);
        next.seed = self.seed;
        *self = next;
    }
    pub fn tick(&mut self, input: &Input) -> Event {
        let key = |k| input.keys.iter().any(|v| v.1 == k);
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
                *self = Self::new(self.mode, self.players.map(|p| p.fighter));
            }
            return Event::None;
        }
        self.ticks = self.ticks.wrapping_add(1);
        if let Some(h) = &mut self.impact {
            h.age += 1;
            if h.age >= 15 {
                self.impact = None
            }
        }
        match self.phase {
            Phase::Ready(n) => {
                self.phase = if n <= 1 { Phase::Play } else { Phase::Ready(n - 1) };
                for p in &mut self.players {
                    p.frame += 1;
                }
                return if n == 1 { Event::Round } else { Event::None };
            }
            Phase::Result(n) => {
                for p in &mut self.players {
                    p.frame = p.frame.saturating_add(1);
                }
                self.phase = Phase::Result(n.saturating_add(1));
                if n >= 145 {
                    if !self.finished() {
                        self.next_round()
                    } else if self.mode == Mode::Demo {
                        return Event::Leave;
                    }
                }
                return Event::None;
            }
            Phase::Play => {}
        }
        let axis = self.axis();
        let mut pads = [input.pads[0], input.pads[1]];
        if self.mode == Mode::Demo {
            pads[0] = self.ai(0);
        }
        match self.mode {
            Mode::Practice => pads[1] = 0,
            Mode::Versus => {}
            _ => pads[1] = self.ai(1),
        }
        let event = {
            for (i, pad) in pads.into_iter().enumerate() {
                let press = pad & !self.previous[i];
                // Keep short button presses made during the impact freeze.
                self.players[i].queue(pad, press, self.freeze > 0);
            }
            self.previous = pads;
            if self.freeze > 0 {
                self.freeze -= 1;
                return Event::None;
            }
            self.players[0].advance(pads[0], axis, 1.);
            self.players[1].advance(pads[1], -axis, -1.);
            self.space();
            self.contact()
        };
        if self.mode == Mode::Practice {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet > 120 {
                self.players[1].hp = 100;
            }
        } else {
            self.time = self.time.saturating_sub(1);
            if self.time == 0 || self.players.iter().any(|p| p.hp == 0) {
                self.phase = Phase::Result(0);
                for p in &mut self.players {
                    p.set(if p.hp == 0 { Action::Down } else { Action::Idle });
                }
                if let Some(i) = self.winner() {
                    self.wins[i] += 1;
                    return Event::Finish(i);
                }
            }
        }
        event
    }
}
