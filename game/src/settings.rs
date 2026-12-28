//! Session settings. Map the selected physical layout to the simulation's
//! punch, kick, guard and heavy bits before detecting new button presses.
use crate::cycle;

pub const ITEMS: [&str; 12] = [
    "COM LEVEL",
    "MATCH POINT",
    "TIME LIMIT",
    "VIEW MODE",
    "1P VS HANDI",
    "2P VS HANDI",
    "UNIT BREAK",
    "KEY SETTING",
    "MUSIC",
    "BONUS FIGHTERS",
    "EXTRAS",
    "RETURN",
];
pub const EXTRAS: usize = ITEMS.len() - 2;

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
    pub armor: bool,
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
            classic: true,
            armor: false,
            music: true,
            bonus: false,
        }
    }
}

impl Settings {
    pub fn change(&mut self, row: usize, d: isize) {
        match row {
            0 => self.difficulty = cycle(self.difficulty, d, 3),
            1 => self.goal = 1 + cycle(self.goal as usize - 1, d, 5) as u8,
            2 => {
                let times = [30, 45, 60, 75, 90, 0];
                let i = times.iter().position(|t| *t == self.seconds).unwrap_or(2);
                self.seconds = times[cycle(i, d, times.len())];
            }
            3 => self.camera = Camera::ALL[cycle(self.camera as usize, d, Camera::ALL.len())],
            4 | 5 => {
                let hp = &mut self.health[row - 4];
                *hp = 100 - 25 * cycle(usize::from((100 - *hp) / 25), d, 4) as u8;
            }
            6 => self.armor = !self.armor,
            7 => self.classic = !self.classic,
            8 => self.music = !self.music,
            9 => self.bonus = !self.bonus,
            _ => {}
        }
    }
    pub fn value(self, row: usize) -> String {
        let toggle = |on| if on { "ON" } else { "OFF" };
        match row {
            0 => ["EASY", "NORMAL", "HARD"][self.difficulty],
            1 => return self.goal.to_string(),
            2 if self.seconds == 0 => "NO LIMIT",
            2 => return format!("{} SEC", self.seconds),
            3 => self.camera.label(),
            4 | 5 => return format!("{}%", self.health[row - 4]),
            6 => toggle(self.armor),
            7 => {
                if self.classic {
                    "3 BUTTON"
                } else {
                    "4 BUTTON"
                }
            }
            8 => toggle(self.music),
            9 => toggle(self.bonus),
            _ => "",
        }
        .to_string()
    }
    pub fn buttons(self, pad: u16) -> u16 {
        if !self.classic {
            return pad;
        }
        let mut out = pad & !15;
        if pad & 1 != 0 {
            out |= 4;
        }
        if pad & 6 != 0 {
            out |= 1;
        }
        if pad & 8 != 0 {
            out |= 2;
        }
        if out & 3 == 3 {
            out |= 8;
        }
        out
    }
}
