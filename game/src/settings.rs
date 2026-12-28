//! Session settings. Map the selected physical layout to the simulation's
//! punch, kick, guard and heavy bits before detecting new button presses.
use crate::cycle;

pub const ITEMS: [&str; 8] =
    ["CPU LEVEL", "ROUNDS TO WIN", "TIME LIMIT", "CAMERA", "CONTROLS", "ARMOR DAMAGE", "MUSIC", "RETURN"];

#[derive(Clone, Copy)]
pub struct Settings {
    pub difficulty: usize,
    pub goal: u8,
    pub seconds: u16,
    pub wide: bool,
    pub classic: bool,
    pub armor: bool,
    pub music: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { difficulty: 1, goal: 2, seconds: 60, wide: false, classic: true, armor: false, music: true }
    }
}

impl Settings {
    pub fn change(&mut self, row: usize, d: isize) {
        match row {
            0 => self.difficulty = cycle(self.difficulty, d, 3),
            1 => self.goal = 1 + cycle(self.goal as usize - 1, d, 3) as u8,
            2 => {
                let times = [30, 45, 60, 75, 90, 0];
                let i = times.iter().position(|t| *t == self.seconds).unwrap_or(2);
                self.seconds = times[cycle(i, d, times.len())];
            }
            3 => self.wide = !self.wide,
            4 => self.classic = !self.classic,
            5 => self.armor = !self.armor,
            6 => self.music = !self.music,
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
            3 => {
                if self.wide {
                    "WIDE"
                } else {
                    "NORMAL"
                }
            }
            4 => {
                if self.classic {
                    "3 BUTTON"
                } else {
                    "4 BUTTON"
                }
            }
            5 => toggle(self.armor),
            6 => toggle(self.music),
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
