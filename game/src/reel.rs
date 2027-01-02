//! Rounds kept to be watched again: what a player pressed in each, played by the same rules. The disc's page for
//! them, and the cameras that watch.
use crate::{COUNT, Pick, STAGES, cycle, fight::Fight, fight::Mode, sdk};
use anyhow::Result;
use kumite_sdk::{Input, Key};
use serde::{Deserialize, Serialize};

/// A round of two from its first tick.
/// shortcut: a pak with other rules plays an old one differently, keep the rules' version when that matters
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Reel {
    mode: Mode,
    pub picks: [Pick; 2],
    pub arena: usize,
    boss: Option<usize>,
    round: u16,
    wins: Vec<u8>,
    seed: u32,
    skill: u8,
    /// Ticks.
    limit: u16,
    goal: u8,
    breaks: bool,
    health: [u8; 2],
    #[serde(default)]
    seat: usize,
    #[serde(default)]
    watch: bool,
    /// What both held, and for how many ticks.
    runs: Vec<(u16, [u16; 2])>,
    /// It cannot be deleted.
    #[serde(default)]
    pub locked: bool,
}
impl Reel {
    pub fn new(g: &Fight, picks: [Pick; 2], arena: usize) -> Self {
        Self {
            mode: g.mode,
            picks,
            arena,
            boss: g.boss,
            round: g.round,
            wins: g.wins.clone(),
            seed: g.seed,
            skill: g.skill,
            limit: g.limit,
            goal: g.goal,
            breaks: g.breaks,
            health: g.health,
            seat: g.seat,
            watch: g.watch,
            runs: vec![],
            locked: false,
        }
    }
    pub fn add(&mut self, pads: [u16; 2]) {
        match self.runs.last_mut() {
            Some((n, held)) if *held == pads && *n < u16::MAX => *n += 1,
            _ => self.runs.push((1, pads)),
        }
    }
    /// The round as it began.
    pub fn fight(&self) -> Result<Fight> {
        let mut g = Fight::new(self.mode, self.picks.map(|p| p.id))?;
        g.enter(self.arena);
        g.set_handicap(self.health);
        (g.seat, g.watch) = (self.seat, self.watch);
        (g.round, g.wins, g.seed, g.skill) = (self.round, self.wins.clone(), self.seed, self.skill);
        (g.limit, g.time, g.goal, g.breaks) = (self.limit, self.limit, self.goal, self.breaks);
        match self.boss {
            Some(boss) if self.round == 1 => g.meet(boss),
            boss => g.boss = boss,
        }
        Ok(g)
    }
    /// A changed file must not break the game.
    fn sound(&self) -> bool {
        self.picks.iter().all(|p| p.id < COUNT && p.costume < 2)
            && self.arena < STAGES
            && self.boss.is_none_or(|b| b < 2)
            && self.wins.len() == 2
            && self.seat < 2
            && matches!(self.mode, Mode::Arcade | Mode::Solo | Mode::Versus)
    }
}

/// The page's rows, as on the disc.
pub const ROWS: [(&str, f32); 9] = [
    ("DATA SELECT", 48.),
    ("MARK REVERSE", 64.),
    ("MARK CLEAR", 80.),
    ("CAMERA", 104.),
    ("REPLAY SAVE", 120.),
    ("DATA COPY", 144.),
    ("DATA DELETE", 160.),
    ("DATA LOCK", 184.),
    ("DATA UNLOCK", 200.),
];
pub const VIEWS: [&str; 4] = ["AUTO", "PLAYER", "FREE", "NORMAL"];
/// As many as the page has room for.
const MOST: usize = 15;
#[derive(Default)]
pub struct Shelf {
    pub reels: Vec<Reel>,
    pub marks: Vec<bool>,
    pub row: usize,
    /// The reel that is chosen from, once the first row is entered.
    pub at: Option<usize>,
    /// The answer to the question of a row, no or yes.
    pub ask: Option<usize>,
    /// Which of [`VIEWS`] watches.
    pub view: usize,
    /// Whether every round asks to be kept.
    pub keep: bool,
}
pub enum News {
    None,
    Leave,
    Watch(Vec<usize>),
}
impl Shelf {
    const FILE: &str = "replays.json";
    pub fn load() -> Self {
        let reels: Option<Vec<Reel>> = sdk::saved(Self::FILE).and_then(|data| serde_json::from_slice(&data).ok());
        let reels: Vec<_> = reels.unwrap_or_default().into_iter().filter(Reel::sound).take(MOST).collect();
        Self { marks: vec![false; reels.len()], reels, ..Self::default() }
    }
    fn save(&self) {
        if let Ok(data) = serde_json::to_vec(&self.reels) {
            sdk::save(Self::FILE, &data);
        }
    }
    /// Returns whether there was room.
    pub fn put(&mut self, reel: Reel) -> bool {
        let room = self.reels.len() < MOST;
        if room {
            self.reels.push(reel);
            self.marks.push(false);
            self.save();
        }
        room
    }
    fn marked(&self) -> Vec<usize> {
        (0..self.reels.len()).filter(|&i| self.marks[i]).collect()
    }
    pub fn key(&mut self, key: Key) -> News {
        let by = if matches!(key, Key::Up | Key::Left) { -1 } else { 1 };
        let back = matches!(key, Key::Back | Key::Button(3));
        if let Some(answer) = self.ask {
            match key {
                Key::Up | Key::Down => self.ask = Some(answer ^ 1),
                _ if back => self.ask = None,
                Key::Button(_) | Key::Start => {
                    self.ask = None;
                    if answer == 1 {
                        self.change();
                    }
                }
                _ => {}
            }
            return News::None;
        }
        if key == Key::Start {
            let marked = self.marked();
            return if marked.is_empty() { News::None } else { News::Watch(marked) };
        }
        if let Some(at) = self.at {
            match key {
                Key::Up | Key::Down => self.at = Some(cycle(at, by, self.reels.len())),
                _ if back => self.at = None,
                Key::Button(_) => {
                    self.marks[at] ^= true;
                    self.at = Some(cycle(at, 1, self.reels.len()));
                }
                _ => {}
            }
            return News::None;
        }
        match (key, self.row) {
            (Key::Up | Key::Down, _) => self.row = cycle(self.row, by, ROWS.len()),
            _ if back => return News::Leave,
            (_, 3) => self.view = cycle(self.view, by, VIEWS.len()),
            (_, 4) => self.keep ^= true,
            (Key::Left | Key::Right, _) => {}
            (_, 0) => self.at = (!self.reels.is_empty()).then_some(0),
            (_, 1) => self.marks.iter_mut().for_each(|m| *m ^= true),
            (_, 2) => self.marks.fill(false),
            _ => self.ask = self.marks.contains(&true).then_some(0),
        }
        News::None
    }
    /// Does what the row says with the marked ones.
    fn change(&mut self) {
        let marked = self.marked();
        match self.row {
            5 => {
                let copies: Vec<_> = marked.iter().map(|&i| self.reels[i].clone()).collect();
                self.reels.extend(copies.into_iter().take(MOST - self.reels.len()));
            }
            6 => {
                let mut i = 0..;
                let gone = |r: &Reel, i: usize| marked.contains(&i) && !r.locked;
                self.reels.retain(|r| !gone(r, i.next().unwrap_or(0)));
            }
            row => marked.iter().for_each(|&i| self.reels[i].locked = row == 7),
        }
        self.marks = vec![false; self.reels.len()];
        self.at = (!self.reels.is_empty()).then_some(0);
        self.save();
    }
}

/// From where a watched round is seen, when not from its side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Angle {
    /// From outside the ring.
    Far,
    /// Over the shoulder of the first player.
    Shoulder,
    /// From a place at the ring's edge.
    Corner(f32),
    /// Around the two.
    Orbit(f32),
    Above(f32),
    /// Where the player turns it.
    Free([f32; 2]),
}
/// The cuts of the disc's camera: what it shows changes every second or two.
#[derive(Clone)]
pub struct Cuts {
    left: u32,
    seed: u32,
    pub angle: Option<Angle>,
    pub age: u32,
}
impl Cuts {
    pub fn new(seed: u32) -> Self {
        Self { left: 0, seed: seed | 1, angle: None, age: 0 }
    }
    fn roll(&mut self, n: u32) -> u32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 16) % n
    }
    pub fn tick(&mut self) {
        self.age += 1;
        self.left = self.left.saturating_sub(1);
        if self.left > 0 {
            return;
        }
        let old = self.angle;
        while self.angle == old {
            let turn = self.roll(628) as f32 / 100.;
            self.angle = Some(match self.roll(9) {
                0 | 1 => Angle::Far,
                2 | 3 => Angle::Shoulder,
                4..=6 => Angle::Corner(turn),
                7 => Angle::Orbit(turn),
                _ => Angle::Above(turn),
            });
        }
        (self.age, self.left) = (0, 42 + self.roll(4) * 32);
    }
}

/// Reels that are being watched.
pub struct Show {
    /// Each with its place on the page.
    pub reels: Vec<(usize, Reel)>,
    pub n: usize,
    run: usize,
    used: u16,
    /// The title shows it by itself.
    pub alone: bool,
    pub paused: bool,
    cuts: Cuts,
    view: usize,
    free: [f32; 2],
    clock: u32,
}
pub enum Scene {
    /// Another tick of the fight, with these buttons.
    Tick([u16; 2]),
    Still,
    /// Another reel begins.
    Begin,
    End,
}
impl Show {
    pub fn new(reels: Vec<(usize, Reel)>, view: usize, alone: bool) -> Self {
        let cuts = Cuts::new(reels[0].1.seed);
        Self { reels, n: 0, run: 0, used: 0, alone, paused: false, cuts, view, free: [0.; 2], clock: 0 }
    }
    pub fn reel(&self) -> &Reel {
        &self.reels[self.n].1
    }
    pub fn fight(&self) -> Result<Fight> {
        let mut g = self.reel().fight()?;
        if self.view == 1 {
            g.camera = crate::settings::Camera::Player;
        }
        Ok(g)
    }
    pub fn angle(&self) -> Option<(Angle, u32)> {
        match self.view {
            0 => self.cuts.angle.map(|a| (a, self.cuts.age)),
            2 => Some((Angle::Free(self.free), 0)),
            _ => None,
        }
    }
    fn begin(&mut self, n: usize) -> Scene {
        (self.n, self.run, self.used) = (n, 0, 0);
        Scene::Begin
    }
    pub fn tick(&mut self, input: &Input, playing: bool) -> Scene {
        use kumite_sdk::button::{DOWN, LEFT, RIGHT, UP};
        let key = input.keys.first().map(|k| k.1);
        match key {
            Some(Key::Start | Key::Button(_)) if self.alone => return Scene::End,
            Some(Key::Back | Key::Button(3)) => return Scene::End,
            Some(Key::Button(2)) => return self.begin((self.n + 1) % self.reels.len()),
            Some(Key::Start) => self.paused ^= true,
            _ => {}
        }
        let pads = input.pads[0];
        let held = |minus, plus| f32::from(u8::from(pads & plus != 0)) - f32::from(u8::from(pads & minus != 0));
        self.free[0] += held(LEFT, RIGHT) * 0.02;
        self.free[1] = (self.free[1] + held(DOWN, UP) * 0.013).clamp(-0.1, 1.5);
        if playing {
            self.cuts.tick();
        }
        self.clock += 1;
        // (the first button is the disc's square)
        if self.paused || input.blurred || pads & 1 != 0 && !self.clock.is_multiple_of(2) {
            return Scene::Still;
        }
        let Some(&(n, held)) = self.reel().runs.get(self.run) else {
            return if self.n + 1 < self.reels.len() { self.begin(self.n + 1) } else { Scene::End };
        };
        self.used += 1;
        if self.used >= n {
            (self.run, self.used) = (self.run + 1, 0);
        }
        Scene::Tick(held)
    }
}

#[test]
fn the_page_marks_locks_and_deletes() {
    let text = r#"{"mode":"Solo","picks":[{"id":0,"costume":0},{"id":1,"costume":0}],"arena":0,"boss":null,"round":1,
        "wins":[0,0],"seed":1,"skill":4,"limit":3600,"goal":2,"breaks":false,"health":[100,100],"runs":[[9,[0,4]]]}"#;
    let reel: Reel = serde_json::from_str(text).unwrap();
    assert!(reel.sound() && !Reel { arena: STAGES, ..reel.clone() }.sound());
    let mut s = Shelf::default();
    for arena in 0..3 {
        assert!(s.put(Reel { arena, ..reel.clone() }));
    }
    let keys = |s: &mut Shelf, keys: &[Key]| keys.iter().for_each(|&k| _ = s.key(k));
    use Key::{Button, Down, Up};
    // Marks the first and, a mark moving on, the second.
    keys(&mut s, &[Button(2), Button(2), Button(2), Button(3)]);
    assert_eq!((s.at, &s.marks[..]), (None, &[true, true, false][..]));
    assert!(matches!(s.key(Key::Start), News::Watch(n) if n == [0, 1]));
    // Lock the second alone.
    keys(&mut s, &[Button(2), Button(2), Button(3), Up, Up, Button(2), Down, Button(2)]);
    assert_eq!(s.reels.iter().map(|r| r.locked).collect::<Vec<_>>(), [false, true, false]);
    // Everything but the locked one goes.
    keys(&mut s, &[Button(3), Down, Down, Down, Button(2), Down, Down, Down, Down, Down, Button(2), Down, Button(2)]);
    assert_eq!(s.reels.iter().map(|r| r.arena).collect::<Vec<_>>(), [1]);
    assert_eq!(s.marks.len(), 1);
    assert!(matches!(s.key(Key::Start), News::None));
}
