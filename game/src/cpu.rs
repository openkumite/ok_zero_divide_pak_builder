//! Make decisions on a slower clock than the simulation. Directions and guards
//! can be held, but attacks need an intervening release just like human inputs.
use crate::{
    moves::{Attack, Level},
    player::{Action, Player},
};
use kumite_sdk::button::*;

#[derive(Default)]
pub struct Cpu {
    hold: u16,
    wait: u8,
}

impl Cpu {
    pub fn input(&mut self, i: usize, players: [Player; 2], skill: u8, seed: &mut u32) -> u16 {
        let (me, other) = (players[i], players[1 - i]);
        if self.wait > 0 {
            self.wait -= 1;
            return self.hold;
        }
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let r = (*seed >> 16) % 100;
        let (forward, back) = if i == 0 { (RIGHT, LEFT) } else { (LEFT, RIGHT) };
        let gap = me.pos.distance(other.pos);
        let power = matches!(me.fighter, 1 | 6 | 8 | 9);
        let defense = 24 + u32::from(skill) * 5;
        self.wait = 10 - skill / 2 + (*seed % 5) as u8;
        let pad = match me.action {
            Action::Catch | Action::Hang => {
                if me.frame > 7 && r < defense + 15 {
                    4
                } else {
                    0
                }
            }
            Action::Down | Action::Thrown => {
                if me.frame >= 18 && r < defense {
                    4
                } else {
                    0
                }
            }
            Action::Attack(a) => {
                self.wait = 3;
                if me.confirmed && me.frame <= a.motion(me.fighter).startup + 9 && r < defense {
                    if me.combo >= 2 || r < 13 {
                        8
                    } else if r < 31 {
                        1
                    } else {
                        2
                    }
                } else {
                    0
                }
            }
            Action::Hit(_) | Action::Guarded(_) | Action::Rise | Action::Toss | Action::Climb => {
                self.wait = 3;
                if r < defense { 4 } else { 0 }
            }
            _ => {
                if other.off_edge() {
                    if gap > 1.75 {
                        forward
                    } else if other.action == Action::Hang && r < defense {
                        DOWN | 2
                    } else {
                        0
                    }
                } else if matches!(other.action, Action::Down | Action::Thrown | Action::Rise) {
                    if gap > 1.73 {
                        forward
                    } else if r < 36 {
                        SHOULDERS[0]
                    } else {
                        0
                    }
                } else if let Action::Attack(a) = other.action
                    && other.frame <= a.motion(other.fighter).startup
                    && gap < 2.45
                    && r < defense
                {
                    let m = a.motion(other.fighter);
                    self.wait = (m.startup - other.frame + m.active).min(24) as u8;
                    match m.level {
                        Level::Grab => {
                            if r < defense / 3 {
                                5
                            } else {
                                back
                            }
                        }
                        _ if r < 10 && m.width < 0.5 => SHOULDERS[0],
                        Level::Low if r < defense * 3 / 4 => DOWN | 4,
                        _ => 4,
                    }
                } else if gap > 2.45 {
                    forward
                } else if gap > Attack::Kick.motion(me.fighter).reach {
                    match r {
                        0..=44 => forward,
                        45..=65 => forward | 1,
                        66..=82 => UP | 2,
                        _ => forward | 8,
                    }
                } else if matches!(other.action, Action::Block(_) | Action::Guarded(_)) && r < defense + 10 {
                    if gap < 1.39 {
                        5
                    } else if other.action == Action::Block(true) {
                        forward | 2
                    } else {
                        DOWN | 2
                    }
                } else if matches!(other.action, Action::Attack(_))
                    && !other.contact
                    && other.frame >= 25
                    && r < defense + 15
                {
                    forward | 1
                } else if power && r < 14 {
                    8
                } else {
                    match r {
                        0..=8 => forward,
                        9..=14 if me.pos.abs().max_element() < 10. => back,
                        15..=20 => SHOULDERS[0],
                        21..=26 => 4,
                        27..=38 => 1,
                        39..=47 => 2,
                        48..=55 => DOWN | 2,
                        56..=61 => DOWN | 1,
                        62..=68 => back | 1,
                        69..=75 => back | 2,
                        76..=81 => forward | 2,
                        82..=87 if gap < 1.36 => 5,
                        88..=93 => forward | 8,
                        _ => 8,
                    }
                }
            }
        };
        self.hold = if pad & 11 != 0 { 0 } else { pad };
        pad
    }
}
