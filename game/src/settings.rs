//! Session settings.
use crate::cycle;

/// The disc's rows. The last but two was for the memory card, the last for replays.
pub const ITEMS: [&str; 11] = [
    "COM LEVEL",
    "MATCH POINT",
    "TIME LIMIT",
    "VIEW MODE",
    "VS HANDI",
    "D.J.",
    "UNIT BREAK",
    "RECORD",
    "EXTRA",
    "KEY SETTING",
    "BONUS",
];
pub const LEVELS: [&str; 3] = ["EASY", "NORMAL", "HARD"];
pub const RECORD: usize = 7;
pub const EXTRA: usize = 8;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Camera {
    #[default]
    Normal,
    Switch,
    Rolling,
    Player,
    Wide,
}
impl Camera {
    const ALL: [Self; 5] = [Self::Normal, Self::Switch, Self::Rolling, Self::Player, Self::Wide];
    fn label(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Switch => "SWITCH",
            Self::Rolling => "ROLLING",
            Self::Player => "PLAYER",
            Self::Wide => "WIDE",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub difficulty: usize,
    pub goal: u8,
    pub seconds: u16,
    pub camera: Camera,
    pub health: [u8; 2],
    pub classic: bool,
    /// Broken units come off.
    pub breaks: bool,
    pub music: bool,
    pub bonus: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            difficulty: 1,
            goal: 2,
            seconds: 60,
            camera: Camera::Normal,
            health: [100; 2],
            classic: false,
            breaks: false,
            music: true,
            bonus: false,
        }
    }
}

impl Settings {
    pub fn change(&mut self, row: usize, d: isize) {
        match row {
            0 => self.difficulty = cycle(self.difficulty, d, 3),
            1 => self.goal = 2 + cycle(self.goal as usize - 2, d, 3) as u8,
            2 => {
                let times = [30, 45, 60, 75, 90, 0];
                let i = times.iter().position(|t| *t == self.seconds).unwrap_or(2);
                self.seconds = times[cycle(i, d, times.len())];
            }
            3 => self.camera = Camera::ALL[cycle(self.camera as usize, d, Camera::ALL.len())],
            // Left is for the first player, right for the second.
            4 => {
                let hp = &mut self.health[usize::from(d > 0)];
                *hp = if *hp == 25 { 100 } else { *hp - 25 };
            }
            5 => self.music = !self.music,
            6 => self.breaks = !self.breaks,
            9 => self.classic = !self.classic,
            10 => self.bonus = !self.bonus,
            _ => {}
        }
    }
    pub fn value(self, row: usize) -> String {
        let toggle = |on| if on { "ON" } else { "OFF" };
        match row {
            0 => LEVELS[self.difficulty],
            1 => return self.goal.to_string(),
            2 if self.seconds == 0 => "NO LIMIT",
            2 => return self.seconds.to_string(),
            3 => self.camera.label(),
            4 => return format!("1P {:>4}%   2P {:>3}%", self.health[0], self.health[1]),
            5 => toggle(self.music),
            6 => toggle(self.breaks),
            9 => {
                if self.classic {
                    "3 BUTTON"
                } else {
                    "4 BUTTON"
                }
            }
            10 => toggle(self.bonus),
            _ => "",
        }
        .to_string()
    }
    pub fn buttons(self, pad: u16) -> u16 {
        // The disc's three buttons; a fourth one throws.
        if self.classic { pad & !crate::fight::GRAB } else { pad }
    }
}
