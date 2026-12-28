//! Attack assignments and frame data for this game. Each pair is a clip and
//! the 30 Hz pose at contact. Timing below uses 60 Hz simulation ticks.
use crate::{COUNT, fight::Action};
use kumite_sdk::button::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    Strike,
    Kick,
    Power,
    Sweep,
    Low,
    Lunge,
    Drive,
    Hook,
    Arc,
    Special,
    Leap,
    Throw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    High,
    Mid,
    Low,
    Grab,
}

#[derive(Clone, Copy)]
pub struct Move {
    pub startup: u16,
    pub duration: u16,
    pub active: u16,
    pub reach: f32,
    pub width: f32,
    pub damage: u8,
    pub travel: f32,
    pub level: Level,
    pub knockdown: bool,
    slot: u16,
    peak: u16,
}

// Light, kick, power, sweep, low, lunge, drive, hook, arc, special, leap.
// Both costumes share pose indices. Throws use the common reaching pose.
#[rustfmt::skip]
const MOTIONS: [[(u16,u16);11];COUNT] = [
    [(130,9),(141,14),(165,13),(139,10),(201,5),(133,12),(194,18),(174,5),(182,11),(189,21),(203,10)],
    [(130,7),(140,10),(145,10),(167,6),(207,13),(149,7),(194,12),(166,10),(213,11),(215,15),(206,7)],
    [(128,7),(130,9),(155,9),(138,15),(213,5),(136,7),(198,9),(129,4),(148,16),(194,13),(184,5)],
    [(140,5),(164,7),(158,9),(198,9),(201,5),(143,5),(181,11),(142,8),(206,13),(203,13),(215,7)],
    [(116,7),(139,10),(153,11),(157,8),(201,5),(166,6),(206,14),(144,5),(125,10),(134,14),(215,10)],
    [(132,7),(136,9),(147,17),(160,13),(201,5),(175,6),(153,10),(177,6),(152,12),(151,14),(215,10)],
    [(139,9),(137,12),(153,9),(143,16),(163,6),(142,8),(188,13),(187,8),(172,15),(215,13),(206,13)],
    [(135,7),(159,9),(167,9),(143,8),(201,8),(141,5),(203,7),(162,5),(133,10),(168,7),(215,7)],
    [(131,8),(151,8),(159,11),(141,9),(213,5),(193,9),(206,13),(160,4),(215,6),(134,14),(179,10)],
    [(151,7),(159,9),(132,11),(131,5),(206,4),(149,4),(194,11),(153,8),(168,10),(161,14),(215,7)],
    [(130,8),(143,9),(203,9),(148,12),(213,4),(206,7),(140,11),(207,8),(209,12),(212,9),(194,15)],
];

pub const GUARD: u16 = 4 | TARGET | SHOULDERS[3];

impl Attack {
    pub const ALL: [Self; 12] = [
        Self::Strike,
        Self::Kick,
        Self::Power,
        Self::Sweep,
        Self::Low,
        Self::Lunge,
        Self::Drive,
        Self::Hook,
        Self::Arc,
        Self::Special,
        Self::Leap,
        Self::Throw,
    ];

    pub fn command(pad: u16, press: u16, forward: u16) -> Option<Self> {
        let back = (LEFT | RIGHT) ^ forward;
        if pad & GUARD != 0 && pad & 1 != 0 && press & (1 | GUARD) != 0 {
            Some(Self::Throw)
        } else if press & 8 != 0 || press & 3 == 3 {
            Some(if pad & forward != 0 { Self::Special } else { Self::Power })
        } else if press & 2 != 0 {
            Some(if pad & DOWN != 0 {
                Self::Sweep
            } else if pad & UP != 0 {
                Self::Leap
            } else if pad & forward != 0 {
                Self::Drive
            } else if pad & back != 0 {
                Self::Arc
            } else {
                Self::Kick
            })
        } else if press & 1 != 0 {
            Some(if pad & DOWN != 0 {
                Self::Low
            } else if pad & forward != 0 {
                Self::Lunge
            } else if pad & back != 0 {
                Self::Hook
            } else {
                Self::Strike
            })
        } else {
            None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Strike => "JAB",
            Self::Kick => "KICK",
            Self::Power => "HEAVY",
            Self::Sweep => "SWEEP",
            Self::Low => "LOW STRIKE",
            Self::Lunge => "LUNGE",
            Self::Drive => "DRIVE",
            Self::Hook => "HOOK",
            Self::Arc => "ROUNDHOUSE",
            Self::Special => "FINISHER",
            Self::Leap => "JUMP KICK",
            Self::Throw => "THROW",
        }
    }

    // The jab string can continue on a miss or block. Other cancels
    // require a hit. The hit count is independent of the input sequence.
    pub fn link(self, next: Self, count: u8, confirmed: bool) -> Option<Self> {
        use Attack::*;
        match (self, next) {
            (Strike, Strike) => Some(Hook),
            (Hook, Strike) => Some(Lunge),
            _ if !confirmed => None,
            (Strike | Lunge | Low, Kick | Hook | Drive) if count == 1 => Some(next),
            (Strike | Lunge | Low | Hook | Kick | Drive, Power | Sweep | Arc | Special) if count < 3 => Some(next),
            (Hook, Kick | Drive) if count < 3 => Some(next),
            _ => None,
        }
    }

    // These attack clips finish with a limb extended. The adjacent motion
    // starts in that pose and ends back in stance. Other clips are complete.
    pub fn recovery(self, id: usize, frame: u16) -> Option<(u16, f32)> {
        const PAIRS: [&[u16]; COUNT] = [
            &[130, 141, 165, 139, 201, 174, 182, 189],
            &[130, 140, 213],
            &[128, 130, 155, 138, 213, 136],
            &[140, 164, 158, 201, 181, 142],
            &[116, 139, 153, 157, 201, 134],
            &[132, 136, 147, 160, 201, 153],
            &[139, 137, 143, 188, 172],
            &[135, 159, 143, 201, 141, 133, 168],
            &[151, 159, 141, 213, 134, 179],
            &[159, 132, 161],
            &[130, 143],
        ];
        let m = self.motion(id);
        let start = m.startup + m.active;
        if frame < start || !PAIRS[id].contains(&m.slot) {
            return None;
        }
        let progress = f32::from(frame - start) / f32::from(m.duration - start);
        Some((m.slot + 1, progress.min(1.)))
    }

    pub fn motion(self, id: usize) -> Move {
        use Level::*;
        let (slot, peak) = if self == Self::Throw { (72, 7) } else { MOTIONS[id][self as usize] };
        let (start, end, active, distance, width, base, travel, level, knockdown) = match self {
            Self::Strike => (9, 23, 3, 1.56, 0.43, 9, 0.11, High, false),
            Self::Kick if id == 0 => (20, 44, 4, 1.94, 0.49, 14, 0.56, Mid, false),
            Self::Kick => (15, 34, 4, 1.83, 0.49, 14, 0.18, Mid, false),
            Self::Power => (23, 48, 4, 1.94, 0.43, 24, 0.44, Mid, true),
            Self::Sweep => (19, 41, 5, 1.79, 0.94, 16, 0.22, Low, true),
            Self::Low => (12, 28, 3, 1.51, 0.43, 8, 0.12, Low, false),
            Self::Lunge => (13, 32, 3, 1.63, 0.32, 12, 0.72, High, false),
            Self::Drive => (17, 37, 4, 1.72, 0.46, 15, 0.56, Mid, false),
            Self::Hook => (11, 29, 4, 1.52, 0.80, 10, 0.12, High, false),
            Self::Arc => (18, 40, 6, 1.79, 1.08, 19, 0.16, High, true),
            Self::Special => (26, 56, 5, 1.88, 0.54, 28, 0.81, Mid, true),
            Self::Leap => (24, 50, 5, 1.76, 0.52, 18, 0.92, Mid, true),
            Self::Throw => (10, 37, 2, 1.39, 0.41, 21, 0.04, Grab, true),
        };
        // Longer limbs trade some speed for reach. Keep grab range universal.
        let (tempo, extra, power) = match id {
            1 | 6 | 9 => (2, 0.17, 2),
            2 | 8 => (1, 0.09, 1),
            3 | 10 => (-2, -0.06, -1),
            5 | 7 => (-1, 0.04, -1),
            _ => (0, 0., 0),
        };
        let (tempo, extra, power) = if level == Grab { (0, 0., 0) } else { (tempo, extra, power) };
        Move {
            startup: (start + tempo) as u16,
            duration: (end + tempo) as u16,
            active,
            reach: distance + extra,
            width,
            damage: (base + power) as u8,
            travel,
            level,
            knockdown,
            slot,
            peak,
        }
    }
}

impl Action {
    pub fn slot(self, id: usize) -> u16 {
        match self {
            Self::Idle => 0,
            Self::Crouch => 13,
            Self::Jump => 21,
            Self::Step(true) => 1,
            Self::Step(false) => 2,
            Self::Dash(true) => 3,
            Self::Dash(false) => 4,
            Self::Block(false) => 10,
            Self::Block(true) => 16,
            Self::Guarded(false) => 23,
            Self::Guarded(true) => 26,
            Self::Attack(a) => a.motion(id).slot,
            Self::Hit(Level::Low) => 41,
            Self::Hit(Level::Mid) => 32,
            Self::Hit(_) => 29,
            Self::Down | Self::Thrown => 50,
            Self::Rise => 68,
            Self::Toss => 73,
            Self::Catch => 83,
            Self::Hang | Self::Fall => 84,
            Self::Climb => 100,
        }
    }

    pub fn time(self, id: usize, frame: u16, seconds: f32) -> f32 {
        let t = f32::from(frame);
        let once = |ticks: f32| seconds * (t / ticks).min(1.);
        match self {
            Self::Attack(a) => {
                let m = a.motion(id);
                let peak = (f32::from(m.peak) / 30.).min(seconds);
                if frame < m.startup {
                    peak * t / f32::from(m.startup)
                } else {
                    let recovery = frame.saturating_sub(m.startup + m.active - 1);
                    peak + (seconds - peak)
                        * (f32::from(recovery) / f32::from(m.duration - m.startup - m.active + 1)).min(1.)
                }
            }
            Self::Jump => (t / 60.).min(seconds),
            Self::Hit(_) => once(21.),
            Self::Down | Self::Thrown => once(30.),
            Self::Rise | Self::Toss => once(23.),
            Self::Catch => once(23.),
            Self::Climb => once(38.),
            Self::Dash(_) => once(13.),
            Self::Guarded(_) => once(9.),
            _ => (t / 60.) % seconds.max(1. / 30.),
        }
    }
}
