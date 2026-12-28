//! Movement, command buffering and reactions. A change of action remembers
//! the outgoing pose so the renderer can blend it without owning game state.
use crate::moves::{Attack, GUARD, Level};
use glam::Vec2;
use kumite_sdk::button::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    Crouch,
    Jump,
    Step(bool),
    Dash(bool),
    Block(bool),
    Guarded(bool),
    Attack(Attack),
    Hit(Level),
    Down,
    Rise,
    Toss,
    Thrown,
    Catch,
    Hang,
    Climb,
    Fall,
}

pub const ARMOR: u8 = 30;
pub const TAKEOFF: u16 = 13;
pub const RECOVER: u16 = 14;

#[derive(Clone, Copy)]
pub struct Player {
    pub fighter: usize,
    pub pos: Vec2,
    pub hp: u8,
    pub armor: [u8; 3],
    pub fracture: u8,
    pub trailing_hp: u8,
    pub action: Action,
    pub frame: u16,
    pub previous: (Action, u16),
    pub combo: u8,
    pub combo_time: u8,
    pub contact: bool,
    pub confirmed: bool,
    pub caught: bool,
    pub locked: Vec2,
    pub stun: u16,
    pub recoil: Vec2,
    buffer: Option<(Attack, u8)>,
    tap: (u16, u8),
    dash: Option<bool>,
    guard_press: u8,
    jump_press: u8,
    pub air: u16,
    high_jump: bool,
    drift: Vec2,
}

impl Player {
    pub fn new(fighter: usize, x: f32) -> Self {
        Self {
            fighter,
            pos: Vec2::new(x, 0.),
            hp: 100,
            armor: [ARMOR; 3],
            fracture: 0,
            trailing_hp: 100,
            action: Action::Idle,
            frame: 0,
            previous: (Action::Idle, 0),
            combo: 0,
            combo_time: 0,
            contact: false,
            confirmed: false,
            caught: false,
            locked: Vec2::X,
            stun: 0,
            recoil: Vec2::ZERO,
            buffer: None,
            tap: (0, 0),
            dash: None,
            guard_press: 0,
            jump_press: 0,
            air: 0,
            high_jump: false,
            drift: Vec2::ZERO,
        }
    }
    pub fn start(&mut self, action: Action) {
        self.previous = (self.action, self.frame);
        self.action = action;
        self.frame = 0;
        self.confirmed = false;
        self.contact = false;
    }
    pub fn react(&mut self, action: Action, stun: u16, recoil: Vec2) {
        self.start(action);
        self.stun = stun;
        self.recoil = recoil;
        self.buffer = None;
        self.combo = 0;
        self.tap = (0, 0);
        self.air = 0;
        self.jump_press = 0;
    }
    pub fn facing(self, axis: Vec2) -> Vec2 {
        match self.action {
            Action::Attack(_)
            | Action::Dash(_)
            | Action::Toss
            | Action::Catch
            | Action::Hang
            | Action::Climb
            | Action::Fall => self.locked,
            _ => axis,
        }
    }
    pub fn landing(self) -> u16 {
        TAKEOFF + if self.high_jump { 61 } else { 40 }
    }
    pub fn height(self) -> f32 {
        let arc = |n: f32| {
            let t = (f32::from(self.frame) / n).min(1.);
            4. * t * (1. - t)
        };
        if self.air > 0 {
            let t = (f32::from(self.air.saturating_sub(TAKEOFF)) / f32::from(self.landing() - TAKEOFF)).min(1.);
            let apex = if self.high_jump { 4.45 } else { 1.9 };
            return apex * 4. * t * (1. - t);
        }
        match self.action {
            Action::Attack(Attack::Leap) => 0.54 * arc(39.),
            Action::Thrown => 0.94 * arc(30.),
            Action::Fall => -0.006 * f32::from(self.frame.min(55)).powi(2),
            _ => 0.,
        }
    }
    pub fn off_edge(self) -> bool {
        matches!(self.action, Action::Catch | Action::Hang | Action::Fall)
    }
    pub fn can_break(self) -> bool {
        matches!(self.buffer, Some((Attack::Throw, _)))
            || (self.action == Action::Attack(Attack::Throw)
                && self.frame <= Attack::Throw.motion(self.fighter).startup)
    }
    pub fn queue(&mut self, pad: u16, press: u16, forward: u16, frozen: bool) {
        if !frozen {
            self.tap.1 = self.tap.1.saturating_sub(1);
            self.guard_press = self.guard_press.saturating_sub(1);
            self.jump_press = self.jump_press.saturating_sub(1);
            self.buffer = self.buffer.filter(|(_, n)| *n > 1).map(|(a, n)| (a, n - 1));
        }
        self.dash = None;
        if press & GUARD != 0 {
            self.guard_press = 9;
        }
        if pad & UP != 0 && (self.air == 0 || self.air == self.landing() + RECOVER) && pad & (GUARD | 15) == 0 {
            self.jump_press = 6;
        }
        if let Some(a) = Attack::command(pad, press, forward) {
            self.jump_press = 0;
            let jab = a == Attack::Strike && matches!(self.action, Action::Attack(Attack::Strike | Attack::Hook));
            self.buffer = Some((a, if jab { 15 } else { 10 }));
            self.tap = (0, 0);
        } else if press & (RIGHT | LEFT) != 0 && !frozen {
            let bit = press & (RIGHT | LEFT);
            if self.tap.0 == bit && self.tap.1 > 0 {
                self.dash = Some(bit == forward);
                self.tap = (0, 0);
            } else {
                self.tap = (bit, 13);
            }
        }
    }
    /// A hit breaks one plate at most. Only subsequent hits to the same
    /// height get bonus damage. Throws bypass the plating.
    pub fn absorb(&mut self, level: Level, damage: u8) -> u8 {
        let i = match level {
            Level::High => 0,
            Level::Mid => 1,
            Level::Low => 2,
            Level::Grab => return damage,
        };
        if self.armor[i] == 0 {
            return damage + 3;
        }
        self.armor[i] = self.armor[i].saturating_sub(damage);
        if self.armor[i] == 0 {
            self.fracture = 36;
        }
        damage
    }
    pub fn age(&mut self) {
        self.fracture = self.fracture.saturating_sub(1);
        self.frame = self.frame.saturating_add(1);
        self.combo_time = self.combo_time.saturating_sub(1);
        if self.combo_time == 0 {
            self.combo = 0;
        }
        if self.trailing_hp < self.hp {
            self.trailing_hp = self.hp;
        }
        if self.frame > 12 {
            self.trailing_hp = self.trailing_hp.saturating_sub(2).max(self.hp);
        }
    }
    pub fn slide(&mut self) {
        self.pos += self.recoil;
        self.recoil *= 0.82;
        if self.recoil.length_squared() < 0.000001 {
            self.recoil = Vec2::ZERO;
        }
    }
    pub fn advance(&mut self, pad: u16, axis: Vec2, sign: f32) {
        use Action::*;
        self.age();
        self.slide();
        let low = pad & DOWN != 0;
        let held = |bit| f32::from(u8::from(pad & bit != 0));
        let forward = sign * (held(RIGHT) - held(LEFT));
        if self.air > 0 {
            self.air += 1;
            // Commit to a hop or a full jump at takeoff. Releasing Up in midair
            // cannot change the trajectory or the landing frame.
            if self.air == TAKEOFF {
                self.high_jump = pad & UP != 0;
            }
            if self.air > self.landing() + RECOVER {
                self.air = 0;
            } else if (TAKEOFF..self.landing()).contains(&self.air) {
                self.pos += self.drift;
            }
        }
        match self.action {
            Jump if self.air > 0 => {
                if self.air + 7 < self.landing()
                    && let Some((a, _)) = self.buffer.take()
                {
                    self.locked = axis;
                    let attack = if matches!(
                        a,
                        crate::moves::Attack::Strike | crate::moves::Attack::Lunge | crate::moves::Attack::Hook
                    ) {
                        crate::moves::Attack::Strike
                    } else {
                        crate::moves::Attack::Leap
                    };
                    self.start(Attack(attack));
                    if attack == crate::moves::Attack::Leap {
                        self.frame = 10;
                    }
                }
                return;
            }
            Hit(_) | Guarded(_) if self.frame < self.stun => return,
            Down | Thrown => {
                let fast = self.frame >= 25 && self.guard_press > 0;
                if fast || self.frame >= 46 {
                    self.start(Rise);
                    if fast {
                        self.recoil = -axis * 0.12;
                    }
                }
                return;
            }
            Rise | Toss if self.frame < 23 => return,
            Catch => {
                if self.frame >= 23 {
                    self.start(Hang);
                }
                return;
            }
            Hang => {
                if pad & GUARD != 0 || self.guard_press > 0 {
                    self.start(Climb);
                } else if self.frame >= 70 {
                    self.start(Fall);
                    self.hp = 0;
                }
                return;
            }
            Climb if self.frame < 38 => {
                self.pos += self.locked * (1.15 / 37.);
                return;
            }
            Fall => return,
            Dash(forward) if self.frame < 13 => {
                self.pos += self.locked * if forward { 0.104 } else { -0.087 };
                if self.frame < 6 || (self.buffer.is_none() && pad & GUARD == 0) {
                    return;
                }
            }
            Attack(a) => {
                let m = a.motion(self.fighter);
                if self.frame <= m.startup && self.air == 0 {
                    self.pos += self.locked * (m.travel / f32::from(m.startup));
                }
                if self.air > 0 && self.frame >= m.duration {
                    // Finish the jump even if an early air punch has recovered.
                    self.start(Jump);
                    self.frame = self.air - 1;
                    return;
                }
                if self.air == 0
                    && self.frame >= m.startup + 4
                    && self.frame <= m.startup + 12
                    && let Some((b, _)) = self.buffer
                    && let Some(next) = a.link(b, self.combo, self.confirmed)
                {
                    self.buffer = Some((next, 1));
                } else if self.frame < m.duration {
                    return;
                }
            }
            _ => {}
        }
        if self.air > 0 {
            return;
        }
        if let Some((a, _)) = self.buffer.take() {
            self.locked = axis;
            self.start(Attack(a));
        } else if pad & GUARD != 0 {
            if self.action != Block(low) {
                self.start(Block(low));
            }
        } else if self.jump_press > 0 && !low {
            self.jump_press = 0;
            self.air = 1;
            self.high_jump = false;
            self.drift = axis * (forward * 0.045);
            self.start(Jump);
        } else if let Some(forward) = self.dash {
            self.locked = axis;
            self.start(Dash(forward));
        } else {
            let side = sign * (held(SHOULDERS[2]) - held(SHOULDERS[0]));
            let action = if low {
                Crouch
            } else if forward == 0. && side == 0. {
                Idle
            } else {
                Step(forward >= 0.)
            };
            if self.action != action {
                self.start(action);
            }
            if low {
                return;
            }
            let speed = match self.fighter {
                1 | 6 | 9 => 0.90,
                3 | 5 | 7 | 10 => 1.10,
                _ => 1.,
            };
            let velocity = axis * forward * if forward > 0. { 0.028 } else { 0.022 } + axis.perp() * (side * 0.043);
            self.pos += velocity.clamp_length_max(0.056) * speed;
        }
    }
}
