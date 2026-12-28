//! The disc supplies motion, but no decoded move list. These assignments and timing
//! rules belong to this pak. The second number is the 30 Hz pose at extension.
use crate::{COUNT, fight::Action};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    Strike,
    Kick,
    Power,
    Sweep,
}

#[derive(Clone, Copy)]
pub struct Move {
    pub startup: u16,
    pub duration: u16,
    pub reach: f32,
    pub damage: u8,
    slot: u16,
    peak: u16,
}

// Roster order. Light, mid, heavy, low.
#[rustfmt::skip]
const MOTIONS: [[(u16,u16);4];COUNT] = [
    [(130,9),(186,10),(165,13),(139,10)],
    [(130,7),(140,10),(145,10),(167,6)],
    [(128,7),(130,9),(155,9),(138,15)],
    [(140,5),(164,7),(158,9),(198,9)],
    [(116,7),(139,10),(153,11),(157,8)],
    [(132,7),(136,9),(147,17),(160,13)],
    [(139,9),(137,12),(153,9),(143,16)],
    [(135,7),(159,9),(167,9),(143,8)],
    [(131,8),(151,8),(159,11),(141,9)],
    [(151,7),(159,9),(132,11),(131,5)],
    [(130,8),(143,9),(203,9),(148,12)],
];

impl Attack {
    pub fn motion(self, id: usize) -> Move {
        let (slot, peak) = MOTIONS[id][self as usize];
        let (startup, duration, reach, damage) = match self {
            Self::Strike => (9, 23, 1.56, 9),
            Self::Kick => (15, 34, 1.83, 14),
            Self::Power => (23, 48, 1.94, 24),
            Self::Sweep => (19, 41, 1.79, 16),
        };
        Move { startup, duration, reach, damage, slot, peak }
    }
}

impl Action {
    pub fn slot(self, id: usize) -> u16 {
        match self {
            Self::Idle => 0,
            Self::Step(true) => 1,
            Self::Step(false) => 2,
            Self::Block(false) => 10,
            Self::Block(true) => 16,
            Self::Attack(a) => a.motion(id).slot,
            Self::Hit => 29,
            Self::Down => 50,
        }
    }

    // Map simulation ticks onto the contact pose, then return to rest over recovery.
    pub fn time(self, id: usize, frame: u16, seconds: f32) -> f32 {
        let t = f32::from(frame);
        match self {
            Self::Attack(a) => {
                let m = a.motion(id);
                let peak = f32::from(m.peak) / 30.;
                if frame <= m.startup {
                    peak * t / f32::from(m.startup)
                } else {
                    peak + (seconds - peak) * f32::from(frame - m.startup) / f32::from(m.duration - m.startup)
                }
            }
            Self::Hit => seconds * t / 16.,
            Self::Down => (t / 60.).min(seconds),
            _ => (t / 60.) % seconds.max(1. / 30.),
        }
    }
}
