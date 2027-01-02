//! An OpenKumite game using the player's converted Zero Divide disc.
#![cfg_attr(not(feature = "game"), allow(dead_code))]
mod cpu;
mod effects;
mod ending;
pub mod fight;
mod gear;
pub mod model;
mod names;
mod party;
mod player;
mod records;
mod reel;
pub mod rules;
mod settings;
mod ui;
mod view;

use anyhow::{Context, Result, ensure};
use fight::{Event, Fight, Mode, Phase};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, SoundFile, TouchButton, TouchPlace, button};
use serde::Deserialize;
use std::f32::consts::FRAC_PI_2;
use ui::picture;

pub const NAMES: [&str; 11] =
    ["ZERO", "TAU", "WILD3", "IO", "EOS", "CYGNUS", "DRACO", "NEREID", "ZULU", "XTAL", "NECO"];
pub const COUNT: usize = NAMES.len();
pub const STAGES: usize = 10;
/// The disc's three, and multiplayer.
const FRONT: [&str; 5] = ["1PLAYER", "VS PLAY", "4PLAYER", "ONLINE", "OPTION"];
/// What the disc did not have, or hid.
const EXTRAS: [&str; 4] = ["CPU", "TRAIN", "MOTION", "ALL"];
/// The boxes' choices in a match.
const PAUSE: [&str; 3] = ["EXIT", "UNIT CHANGE", "RESET"];
const OVER: [&str; 3] = ["CONTINUE", "UNIT CHANGE", "RESET"];
/// For who lost the tower to the other.
const CONTEST: [&str; 3] = ["CONTINUE", "UNIT CHANGE", "GIVE UP"];
/// How long a new challenger is announced.
const COMES: u32 = 80;
/// When GAMEOVER comes after the last RESET, and when it goes.
const GONE: [u32; 2] = [40, 242];
const STANDARD: usize = 8;
const SELECT_TICKS: u32 = 99 * 60;
/// From the last choice to what comes next: the row leaves, then the data show.
const CHOSEN: u32 = 130;
const MODES: [Mode; 4] = [Mode::Arcade, Mode::Solo, Mode::Versus, Mode::Practice];
/// The disc's card of each fighter: type, main and second weapon, number of units.
const DATA: [[&str; 4]; COUNT] = [
    ["FIGHTER", "COMBINATION", "THROW", "21"],
    ["CREATURE", "NEIL", "TAIL NEEDLE", "30"],
    ["SOLDIER", "KNIFE", "SHOT GUN", "24"],
    ["BIZARRE", "NEIL", "HEEL", "27"],
    ["J.U.D.O.", "KARATE", "THROW", "25"],
    ["NINJA", "LIGHTBLADE", "NINPO", "28"],
    ["DRAGON", "TAIL", "BREATH", "22"],
    ["MONSTER", "NEIL", "DRILL", "31"],
    ["DEMON", "UNKNOWN", "UNKNOWN", "UNKNOWN"],
    ["GOD", "GOD HAND", "SECRET...", "I DON'T KNOW"],
    ["NECO", "DANCE", "LOVE&PEACE", "?"],
];
/// The arena each fighter is at home in, from the disc's list.
const HOMES: [usize; COUNT] = [2, 0, 7, 3, 6, 4, 5, 1, 8, 9, 0];
/// The rooms of each level of the tower, from the lowest. The last one is only for who lost no round before it.
const LEVELS: [usize; 5] = [3, 4, 1, 1, 1];
const ROOMS: usize = 10;
/// The level of the next fight, its first room and the one after its last.
fn floor(beaten: u16) -> (usize, usize, usize) {
    let mut first = 0;
    for (level, rooms) in LEVELS.into_iter().enumerate() {
        let end = first + rooms;
        if (first..end).any(|room| beaten >> room & 1 == 0) || end == ROOMS {
            return (level, first, end);
        }
        first = end;
    }
    (LEVELS.len() - 1, ROOMS - 1, ROOMS)
}
/// Who waits in each room, from the disc's list. The hero meets a double too.
const FOES: [usize; ROOMS] = [1, 2, 3, 5, 7, 4, 6, 0, 8, 9];

#[derive(Deserialize)]
struct Catalog {
    pack: String,
    format: u32,
    source: String,
    fighters: Vec<Fighter>,
    arenas: Vec<Model>,
    models: Vec<Model>,
    music: Vec<Track>,
}
#[derive(Deserialize)]
struct Fighter {
    name: String,
    costume: usize,
    models: Vec<Model>,
}
#[derive(Deserialize)]
struct Model {
    file: String,
    clips: usize,
}
#[derive(Deserialize)]
struct Track {
    file: String,
}

fn read(file: &str) -> Result<Vec<u8>> {
    sdk::file(&format!("assets/{file}")).with_context(|| format!("Missing {file}"))
}
fn png(bytes: &[u8]) -> Result<image::RgbaImage> {
    Ok(image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.into_rgba8())
}
/// The pictures of an ending; its texts are dark on light.
fn story(ending: usize) -> Result<()> {
    let set = ["zulued", "xtaled"][ending];
    for n in (0..6).chain(ending::LINES) {
        let mut im = png(&read(&format!("images/{set}_text_{n:02}.png"))?)?;
        for p in im.pixels_mut() {
            *p = image::Rgba([255, 255, 255, 255 - p[0]]);
        }
        ensure!(sdk::texture(picture::STORY + n as u32, im.dimensions().into(), false, &im), "Cannot display {set}");
    }
    let scene = [["zulued_00_06", "zulued_00_07"], ["xtaled_04_00", "xtaled_04_01"]][ending];
    image(picture::SCENE, scene[0])?;
    image(picture::SCENE + 1, scene[1])?;
    image(picture::SCENE + 2, "march")?;
    for n in 25..=32 {
        image(picture::CARDS + n - 25, &format!("{set}_00_{n}"))?;
    }
    Ok(())
}
fn image(id: u32, name: &str) -> Result<()> {
    let im = png(&read(&format!("images/{name}.png"))?)?;
    ensure!(sdk::texture(id, [im.width(), im.height()], false, &im), "Cannot display {name}");
    Ok(())
}
impl Catalog {
    fn load() -> Result<Self> {
        let c: Self = serde_json::from_slice(&read("manifest.json")?)?;
        ensure!(
            c.pack == "zd"
                && c.source == "SLUS-00183"
                && c.format == 1
                && c.arenas.len() == STAGES
                && c.fighters.len() == 2 * COUNT,
            "Rebuild this pak from the USA disc"
        );
        for (i, f) in c.fighters.iter().enumerate() {
            ensure!(
                f.name == NAMES[i / 2] && f.costume == i % 2 + 1 && f.models.first().is_some_and(|m| m.clips > 0),
                "Incomplete fighter {}",
                f.name
            );
        }
        Ok(c)
    }
    fn portrait(&self, id: usize) -> Result<&str> {
        let path = format!("models/select_{}.glb", NAMES[id].to_ascii_lowercase());
        self.models.iter().find(|m| m.file == path).map(|m| m.file.as_str()).with_context(|| format!("Missing {path}"))
    }
    /// What is under the units.
    fn bare(&self, p: Pick) -> &Model {
        let models = &self.fighters[p.id * 2 + p.costume].models;
        models.get(1).unwrap_or(&models[0])
    }
    fn model(&self, p: Pick) -> &Model {
        &self.fighters[p.id * 2 + p.costume].models[0]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, Deserialize)]
struct Pick {
    id: usize,
    costume: usize,
}
const DEFAULTS: [Pick; 2] = [Pick { id: 0, costume: 0 }, Pick { id: 4, costume: 0 }];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Title,
    Options,
    Duel,
    Briefing,
    Select(usize),
    Arena,
    Party,
    Battle,
    Gallery,
    Ending,
    /// The player writes a name for the rankings.
    Names,
    /// The ranking or the unit records that the options' row names, and its page.
    Record(usize),
    /// The kept rounds.
    Reels,
}

struct Divide {
    data: Catalog,
    view: view::View,
    page: Page,
    options: settings::Settings,
    party: party::Party,
    cursor: usize,
    front: usize,
    extra: usize,
    option: usize,
    locked: [bool; 2],
    hover: [u32; 2],
    picks: [Pick; 2],
    arena: usize,
    /// The rooms of the tower that are done, and the next one.
    beaten: u16,
    /// The beaten rooms in their order.
    path: Vec<usize>,
    room: usize,
    arcade_score: u32,
    arcade_time: u32,
    /// The match's clock when its round began.
    round_start: u32,
    /// Won, lost and continued.
    tally: [u32; 3],
    /// Which record the options show.
    shown: usize,
    /// The unit whose record is read.
    unit: usize,
    names: names::Names,
    /// Who of the two is in the tower, and how many challengers they have beaten in a row.
    seat: usize,
    beats: u32,
    /// A match for the tower is on.
    contest: bool,
    /// Versus was chosen with the original's secret: the computer plays both.
    watch: bool,
    /// How long a challenger has been choosing, and whom.
    join: Option<u32>,
    /// How long the tower has been given up.
    gone: Option<u32>,
    rival: Pick,
    shelf: reel::Shelf,
    /// The round that is fought, and the last one that ended.
    reel: Option<reel::Reel>,
    last: Option<reel::Reel>,
    /// What is being watched.
    show: Option<reel::Show>,
    /// The answer to whether to keep the round, no or yes.
    saving: Option<usize>,
    /// The camera of the title's own fights, and whether the last round was shown before them.
    cuts: reel::Cuts,
    reshown: bool,
    saved: records::Saved,
    sounds: effects::Sounds,
    units: image::RgbaImage,
    /// The colours of the two fighters' units as they are shown.
    painted: [Option<[u8; 16]>; 2],
    /// Ticks since this page came, and since all have chosen.
    entered: u32,
    chosen: u32,
    exhibition: usize,
    clock: u32,
    /// Of the title's opening.
    opening: u32,
    game: Option<Fight>,
    pause_choice: usize,
    clip: usize,
    paused: bool,
    yaw: f32,
    zoom: f32,
    /// What was last asked for: a track, or silence.
    track: Option<Option<usize>>,
}
fn cycle(i: usize, by: isize, count: usize) -> usize {
    (i as isize + by).rem_euclid(count as isize) as usize
}
/// The on-screen face buttons, numbered as in the move list. `buttons` holds the engine's pad bits:
/// cross, circle, square, triangle, and R3 to take another opponent in a fight of `many`.
fn touch_buttons(many: bool) -> Vec<TouchButton> {
    let target = many.then_some((TouchPlace::BottomLeft, "TARGET", 1 << 11));
    [(TouchPlace::Left, "1", 4), (TouchPlace::Top, "2", 8), (TouchPlace::Bottom, "3", 1), (TouchPlace::Right, "4", 2)]
        .into_iter()
        .chain(target)
        .map(|(place, label, buttons)| TouchButton { place, label: label.into(), buttons })
        .collect()
}
fn play(id: u8) {
    let volume = if id == CONFIRM { 0.26 } else { 0.45 };
    let path = format!("assets/sounds/effect_{id:02}.flac");
    sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
}

/// The disc's sounds of the menus.
const MOVE: u8 = 13;
const CONFIRM: u8 = 14;
/// The announcer.
fn say(id: u8) {
    let path = format!("assets/sounds/voice_{id:02}.flac");
    sdk::sound_file(SoundFile { path: &path, volume: 0.42, speed: 1., voice: None, loop_at: None });
}

/// The track of a boss that speaks, or the silence around it.
fn speech(f: &Fight) -> Option<Option<usize>> {
    let boss = f.boss?;
    if let Some((n, _)) = f.opening() {
        return Some((n >= 17).then_some([3, 1][boss]));
    }
    let Phase::Result(n) = f.phase else { return None };
    f.last_words().filter(|w| n >= w[0]).map(|_| Some([4, 2][boss]))
}

impl Divide {
    fn open() -> Result<Self> {
        let data = Catalog::load()?;
        image(1, "select_00")?;
        image(2, "select_02")?;
        image(3, "select_01")?;
        image(4, "select_07")?;
        for (id, name) in [
            (picture::BLUE, "systim_00_pal03"),
            (picture::GREEN, "systim_00_pal08"),
            (picture::RUST, "systim_00_pal10"),
            (picture::PLAIN, "systim_00_pal04"),
            (picture::GOLD, "systim_00_pal09"),
            (picture::SILVER, "systim_00_pal11"),
            (picture::WIDE, "systim_02_pal00"),
            (picture::WIDE_RED, "systim_02_pal01"),
            (picture::WIDE_GREEN, "systim_02_pal04"),
            (picture::WIDE_GOLD, "systim_02_pal03"),
            (picture::SET, "systim_05_pal01"),
            (picture::DRAW, "systim_05_pal00"),
            (picture::KO, "systim_05_pal02"),
            (picture::RED, "systim_06_pal00"),
            (picture::WINNER, "systim_06_pal01"),
            (picture::OVER, "systim_06_pal02"),
            (picture::STONE, "select_05_pal02"),
            (picture::CAPTIONS, "select_08"),
            (picture::HEADER, "systim_00_pal14"),
            (picture::MARKS, "systim_00_pal00"),
            (picture::WIDE_BLUE, "systim_02_pal02"),
        ] {
            image(id, name)?;
        }
        // The score's first zeros add a quarter of their light: the brighter a dot, the more it covers.
        let mut faint = png(&read("images/systim_00_pal03.png")?)?;
        for p in faint.pixels_mut().filter(|p| p[3] != 0) {
            let most = p.0[..3].iter().copied().max().unwrap_or(0);
            p.0 = [255, 255, 255, most / 2];
        }
        ensure!(sdk::texture(picture::FAINT, faint.dimensions().into(), false, &faint), "Cannot display the font");
        // The chosen unit of the records shines over its colors.
        let mut gold = png(&read("images/systim_02_pal03.png")?)?;
        gold.pixels_mut().flat_map(|p| &mut p.0[..3]).for_each(|v| *v = (f32::from(*v) * 1.6) as u8);
        ensure!(sdk::texture(picture::WIDE_LIT, gold.dimensions().into(), false, &gold), "Cannot display the font");
        let cursors = png(&read("images/entry_01_pal00.png")?)?;
        for (n, colors) in [&[[24, 41, 57], [82, 90, 115]][..], &[[0, 156, 33]], &[[140, 198, 99]]].iter().enumerate() {
            let mut im = cursors.clone();
            for p in im.pixels_mut() {
                let [r, g, b, _] = p.0;
                p.0 = match colors.contains(&[r, g, b]) {
                    true if n == 0 => p.0,
                    true => [255; 4],
                    false => [0; 4],
                };
            }
            ensure!(sdk::texture(picture::CURSORS + n as u32, [256; 2], false, &im), "Cannot display the cursors");
        }
        for (i, palette) in [5, 6, 7, 8, 9, 12, 11, 10].into_iter().enumerate() {
            image(30 + i as u32, &format!("systim_02_pal{palette:02}"))?;
        }
        for i in 1..=COUNT {
            image(10 + i as u32, &format!("sysall_02_{i:02}"))?;
        }
        // Only the clean palette for the copyright line. The others are for the crests on the same page.
        image(38, "systim_02_pal15")?;
        image(picture::CRESTS, "systim_02_pal13")?;
        image(picture::CRESTS + 1, "systim_02_pal14")?;
        for (n, (name, light)) in
            [("select_02", 0.37), ("select_00", 1.), ("systim_02_pal15", 1.)].into_iter().enumerate()
        {
            for (set, gain) in [(0, 1.), (3, 1.45)] {
                let mut im = png(&read(&format!("images/{name}.png"))?)?;
                for p in im.pixels_mut() {
                    let [r, g, b, a] = p.0.map(f32::from);
                    // (nothing is black on the board)
                    let a = if n == 0 { 255. } else { a };
                    let grey = (255. - (r * 0.3 + g * 0.59 + b * 0.11) * light) * gain;
                    *p = image::Rgba([grey as u8, grey as u8, grey as u8, a as u8]);
                }
                let id = picture::NEGATIVE + set + n as u32;
                ensure!(sdk::texture(id, im.dimensions().into(), false, &im), "Cannot display {name}");
            }
        }
        let board = png(&read("images/sysall_02_00_pal00.png")?)?;
        // (the 15 colors of its palette are in the order of their light)
        let mut colors: Vec<_> = board.pixels().map(|p| p.0).collect();
        colors.sort_unstable();
        colors.dedup();
        ensure!(colors.len() == 15, "Wrong circuit");
        for step in 0..14 {
            let mut im = board.clone();
            for p in im.pixels_mut() {
                if let Ok(n @ 1..) = colors.binary_search(&p.0) {
                    p.0 = colors[14 - (step + 27 - n) % 14];
                }
            }
            ensure!(sdk::texture(picture::BOARD + step as u32, [96, 80], false, &im), "Cannot display the circuit");
        }
        let white = image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]));
        ensure!(
            sdk::texture(picture::WHITE, [1, 1], false, &white) && sdk::mixed(picture::WHITE, [1, 1], &white),
            "White texture"
        );
        // The menus take buttons, not fingers, so the on-screen pad stays up on every page. Its face buttons
        // carry the numbers the move list and the hints use.
        sdk::touch_menu(false);
        sdk::touch_pad(touch_buttons(false));
        Ok(Self {
            data,
            view: Default::default(),
            page: Page::Title,
            opening: 0,
            options: settings::Settings::default(),
            party: party::Party::new(),
            cursor: 0,
            front: 0,
            extra: 0,
            option: 0,
            locked: [false; 2],
            hover: [0; 2],
            picks: DEFAULTS,
            arena: 0,
            beaten: 0,
            path: vec![],
            room: 0,
            arcade_score: 0,
            arcade_time: 0,
            round_start: 0,
            tally: [0; 3],
            shown: 0,
            unit: 0,
            names: Default::default(),
            seat: 0,
            beats: 0,
            contest: false,
            watch: false,
            join: None,
            gone: None,
            rival: DEFAULTS[0],
            shelf: reel::Shelf::load(),
            reel: None,
            last: None,
            show: None,
            saving: None,
            cuts: reel::Cuts::new(1),
            reshown: false,
            saved: records::Saved::load(),
            sounds: effects::Sounds::load()?,
            units: png(&read("images/units.png")?)?,
            painted: [None; 2],
            entered: 0,
            chosen: 0,
            exhibition: 0,
            clock: 0,
            game: None,
            pause_choice: 0,
            clip: 0,
            paused: false,
            yaw: FRAC_PI_2,
            zoom: 5.,
            track: None,
        })
    }
    fn music(&mut self) {
        // The disc's table of which of its tracks an arena has.
        const ARENAS: [usize; 10] = [5, 6, 16, 7, 9, 8, 10, 17, 18, 11];
        let n = match self.page {
            Page::Title | Page::Options | Page::Record(_) | Page::Reels => None,
            // It starts a moment after the first picture.
            Page::Battle if self.game.as_ref().is_some_and(|g| g.round == 1 && g.ticks < 23) => None,
            Page::Battle if let Some(speech) = self.game.as_ref().and_then(speech) => speech,
            Page::Battle | Page::Gallery => ARENAS.get(self.stage()).copied(),
            Page::Ending => (self.clock >= ending::span(self.ending())[1]).then_some(19 + self.ending()),
            Page::Names => (self.clock >= 28).then_some(15),
            _ => Some(14),
        };
        if self.track == Some(n) {
            return;
        }
        self.track = Some(n);
        let file = n.and_then(|n| self.data.music.get(n)).filter(|_| self.options.music);
        let file = file.map(|m| format!("assets/{}", m.file));
        sdk::music_file(file.as_deref().map(|path| MusicFile {
            path,
            gain: 0.84,
            looped: n.is_none_or(|n| (5..19).contains(&n)),
            start: 0.,
            loop_at: 0.,
        }));
    }
    /// Which of the two: the one of the last boss that was beaten.
    fn ending(&self) -> usize {
        usize::from(self.beaten >> (ROOMS - 1) & 1)
    }
    fn go(&mut self, page: Page) {
        if page == Page::Title && matches!(self.page, Page::Battle | Page::Ending | Page::Names) {
            self.opening = 0;
        }
        if page == Page::Ending
            && let Err(e) = story(self.ending())
        {
            sdk::exit(&format!("Zero Divide: {e:#}"));
        }
        self.page = page;
        let many = page == Page::Battle && self.game.as_ref().is_some_and(|g| g.players.len() > 2);
        sdk::touch_pad(touch_buttons(many));
        self.hover = [0; 2];
        self.clock = 0;
        self.pause_choice = 0;
        self.chosen = 0;
        self.entered = 0;
        (self.show, self.reel, self.saving) = (None, None, None);
        (self.join, self.gone) = (None, None);
        self.contest &= page != Page::Title;
        if !matches!(page, Page::Battle | Page::Briefing) {
            self.game = None;
            self.locked = [false; 2];
            sdk::share_keyboard(page == Page::Duel);
            sdk::duck(false);
        }
        sdk::release_keys();
    }
    fn start(&mut self, mode: Mode) {
        if mode == Mode::Arcade {
            self.picks[1 - self.seat] = Pick { id: self.foe(), costume: 0 };
            self.arena = HOMES[self.foe()];
        }
        if self.picks[0] == self.picks[1] {
            self.picks[1 - self.seat].costume ^= 1;
        }
        let mut game = match Fight::new(mode, self.picks.map(|p| p.id)) {
            Ok(game) => game,
            Err(e) => {
                sdk::exit(&format!("Zero Divide: {e:#}"));
                return;
            }
        };
        let base = if mode == Mode::Arcade { self.beaten.count_ones() as isize } else { 4 };
        game.skill = (base + [-3, 0, 4][self.options.difficulty]).clamp(0, 9) as u8;
        game.goal = self.options.goal;
        game.limit = self.options.seconds * 60;
        game.time = game.limit;
        game.breaks = self.options.breaks;
        game.enter(self.arena);
        game.camera = self.options.camera;
        game.watch = self.watch && mode == Mode::Versus && !self.contest;
        game.set_handicap(self.options.health);
        if mode == Mode::Arcade {
            game.seat = self.seat;
            game.score[self.seat] = self.arcade_score;
            if self.room >= ROOMS - 2 {
                game.meet(self.room + 2 - ROOMS);
            }
        }
        self.game = Some(game);
        self.cursor = match mode {
            Mode::Arcade => 0,
            Mode::Solo | Mode::Demo => 1,
            Mode::Versus | Mode::Party => 2,
            Mode::Practice => 3,
        };
        // (who joins the tower has a pad, and the other keeps the keys)
        sdk::share_keyboard(mode == Mode::Versus && !self.contest);
        self.go(Page::Battle);
    }
    /// Who waits in the chosen room.
    fn foe(&self) -> usize {
        FOES[self.room]
    }
    fn arcade(&self) -> bool {
        self.cursor == 0
    }
    fn label(&self) -> &'static str {
        ["", "VS CPU", "", "TRAINING", "MOTION"][self.cursor]
    }
    /// Another player may come in.
    fn welcome(&self) -> bool {
        self.game.as_ref().is_some_and(|g| {
            g.mode == Mode::Arcade
                && !g.paused
                && !matches!(g.phase, Phase::Ready(_))
                && !self.asks()
                && self.gone.is_none()
        })
    }
    fn blink(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.ticks / 32 % 2 == 0)
    }
    /// The next room of the level that is not done.
    fn turn(&mut self, by: isize) {
        let (_, first, end) = floor(self.beaten);
        for _ in first..end {
            self.room = first + cycle(self.room.clamp(first, end - 1) - first, by, end - first);
            if self.beaten >> self.room & 1 == 0 {
                return;
            }
        }
    }
    /// From the map to the next fight of the arcade.
    fn tower(&mut self) {
        let (_, first, _) = floor(self.beaten);
        (self.room, self.cursor, self.contest) = (first, 0, false);
        if self.beaten >> first & 1 != 0 {
            self.turn(1);
        }
        self.go(Page::Briefing);
    }
    fn short(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.mode == Mode::Arcade)
    }
    fn pause_items(&self) -> &'static [&'static str] {
        if self.short() || self.contest { &["EXIT", "RESET"] } else { &PAUSE }
    }
    fn over_items(&self) -> &'static [&'static str] {
        match () {
            _ if self.contest => &CONTEST,
            _ if self.short() => &["CONTINUE", "RESET"],
            _ => &OVER,
        }
    }
    /// The match of two is over, and the game asks what comes next.
    fn asks(&self) -> bool {
        let Some(g) = &self.game else { return false };
        let over = matches!(g.phase, Phase::Result(n) if n >= g.end()) && g.finished();
        over && g.replay.is_none()
            && self.show.is_none()
            && self.saving.is_none()
            && self.gone.is_none()
            && !matches!(g.mode, Mode::Demo | Mode::Party)
            && (g.mode != Mode::Arcade || g.lost())
    }
    /// The arena of the match.
    fn stage(&self) -> usize {
        if self.game.as_ref().is_some_and(|g| g.mode == Mode::Party) { self.party.setup.arena } else { self.arena }
    }
    fn begin_party(&mut self) {
        let s = self.party.setup;
        let ids: Vec<_> = self.party.picks[..s.fighters].iter().map(|p| p.id).collect();
        let mut game = match Fight::among(Mode::Party, &ids, s.rule == party::Rule::Teams) {
            Ok(game) => game,
            Err(e) => {
                sdk::exit(&format!("Zero Divide: {e:#}"));
                return;
            }
        };
        (game.humans, game.skill, game.seed) = (s.humans, s.skill, s.seed);
        (game.goal, game.breaks, game.camera) = (s.goal, s.breaks, self.options.camera);
        game.enter(s.arena);
        (game.limit, game.time) = (s.seconds * 60, s.seconds * 60);
        self.game = Some(game);
        self.go(Page::Battle);
    }
    fn party(&mut self, input: &Input) {
        if self.page == Page::Party {
            if input.keys.iter().any(|k| k.0 == 0) {
                play(MOVE);
            }
            match self.party.tick(input, &self.options) {
                party::News::None => {}
                party::News::Begin => self.begin_party(),
                party::News::Leave => self.go(Page::Title),
            }
            sdk::share_keyboard(self.page != Page::Title && !self.party.online() && self.party.setup.humans > 1);
            return;
        }
        let Some(g) = &self.game else { return };
        let over = matches!(g.phase, fight::Phase::Result(n) if n >= 45) && g.finished();
        if let Some(input) = self.party.match_input(input, &self.options, (g.hash(), over)) {
            self.battle(&input);
        }
        if self.party.phase == party::Phase::Setup {
            self.go(Page::Party);
        }
    }
    fn quick(&mut self, demo: bool) {
        self.cursor = 1;
        self.picks = DEFAULTS;
        self.arena = 0;
        if demo {
            let k = self.exhibition;
            self.picks = [Pick { id: k % COUNT, costume: k % 2 }, Pick { id: (k + 4) % COUNT, costume: k % 2 }];
            self.arena = k % STAGES;
            self.exhibition = (k + 1) % (COUNT * STAGES);
        }
        self.start(if demo { Mode::Demo } else { Mode::Solo });
    }
    /// Another player comes into the tower: the fight waits until they have chosen.
    fn joining(&mut self, n: u32, input: &Input) {
        self.join = Some(n + 1);
        let side = 1 - self.seat;
        if input.keys.iter().any(|k| k.1 == Key::Back) {
            self.join = None;
            return;
        }
        let Some(&(_, key)) = input.keys.iter().find(|k| usize::from(k.0) == side && n >= COMES) else { return };
        let count = self.roster();
        match key {
            Key::Left | Key::Right => {
                self.rival.id = cycle(self.rival.id, if key == Key::Left { -1 } else { 1 }, count);
                play(MOVE);
            }
            Key::Up | Key::Down | Key::Button(0 | 1) => {
                self.rival.costume ^= 1;
                play(MOVE);
            }
            _ => {
                play(CONFIRM);
                let Some(g) = &self.game else { return };
                let (score, clock) = (g.score[self.seat], g.clock);
                let first = !self.contest;
                self.contest = true;
                self.picks[side] = self.rival;
                self.arena = (g.seed ^ clock) as usize % STANDARD;
                self.start(Mode::Versus);
                if let Some(g) = self.game.as_mut().filter(|_| first) {
                    (g.score[self.seat], g.clock) = (score, clock);
                }
            }
        }
    }
    /// A key in one of the boxes.
    fn ask(&mut self, key: Key, items: &[&str]) {
        match key {
            Key::Up | Key::Down => {
                self.pause_choice = cycle(self.pause_choice, if key == Key::Up { -1 } else { 1 }, items.len());
                play(MOVE);
            }
            Key::Start | Key::Button(3) => {
                play(CONFIRM);
                let Some(g) = &mut self.game else { return };
                match items[self.pause_choice] {
                    "EXIT" => {
                        g.paused = false;
                        sdk::duck(false);
                        sdk::release_keys();
                    }
                    "CONTINUE" => {
                        let mode = g.mode;
                        if !self.contest {
                            self.tally[2] += 1;
                        }
                        self.start(mode);
                    }
                    "UNIT CHANGE" if self.contest => self.join = Some(COMES),
                    "GIVE UP" => self.tower(),
                    "UNIT CHANGE" => {
                        let page = match g.mode {
                            Mode::Versus => Page::Duel,
                            Mode::Party => {
                                self.party.select();
                                Page::Party
                            }
                            _ => Page::Select(0),
                        };
                        self.go(page);
                    }
                    _ if g.lost() && !g.paused => self.gone = Some(0),
                    _ => self.go(Page::Title),
                }
            }
            Key::Back => self.go(Page::Title),
            _ => {}
        }
    }
    fn screen(&mut self, show: reel::Show) {
        let game = match show.fight() {
            Ok(game) => game,
            Err(e) => {
                sdk::exit(&format!("Zero Divide: {e:#}"));
                return;
            }
        };
        (self.picks, self.arena) = (show.reel().picks, show.reel().arena);
        self.go(Page::Battle);
        (self.game, self.show) = (Some(game), Some(show));
    }
    fn watch(&mut self, mut show: reel::Show, input: &Input) {
        let Some(g) = &mut self.game else { return };
        match show.tick(input, g.phase == Phase::Play) {
            reel::Scene::Still => {}
            reel::Scene::Tick(pads) => {
                g.tick(&Input { pads: [pads[0], pads[1], 0, 0], ..Input::default() });
                g.heard.iter().for_each(|&n| self.sounds.play(n));
                g.said.into_iter().for_each(say);
            }
            reel::Scene::Begin => return self.screen(show),
            reel::Scene::End => return self.go(if show.alone { Page::Title } else { Page::Reels }),
        }
        g.angle = show.angle();
        self.show = Some(show);
    }
    fn battle(&mut self, input: &Input) {
        if let Some(show) = self.show.take() {
            return self.watch(show, input);
        }
        if let Some(answer) = self.saving {
            match input.keys.first().map(|k| k.1) {
                Some(Key::Up | Key::Down) => {
                    self.saving = Some(answer ^ 1);
                    play(MOVE);
                }
                Some(Key::Start | Key::Back | Key::Button(_)) => {
                    play(CONFIRM);
                    self.saving = None;
                    if let Some(last) = self.last.clone().filter(|_| answer == 1) {
                        self.shelf.put(last);
                    }
                }
                _ => {}
            }
            if let Some(g) = &mut self.game {
                g.hold = self.saving.is_some();
                g.tick(&Input { blurred: false, keys: vec![], ..input.clone() });
            }
            return;
        }
        if let Some(n) = self.join {
            return self.joining(n, input);
        }
        if let Some(n) = self.gone {
            self.gone = Some(n + 1);
            if n >= GONE[1] || (n > GONE[0] && !input.keys.is_empty()) {
                self.go(Page::Title);
            } else if let Some(g) = &mut self.game {
                g.tick(&Input::default());
            }
            return;
        }
        if self.welcome() && input.keys.contains(&(1 - self.seat as u8, Key::Start)) {
            play(CONFIRM);
            self.join = Some(0);
            return;
        }
        let Some(g) = &mut self.game else { return };
        if g.paused
            && let Some(&(_, key)) = input.keys.first()
        {
            if g.guide {
                if matches!(key, Key::Start | Key::Back | Key::Button(_)) {
                    g.guide = false;
                }
                return;
            }
            match key {
                Key::Button(0) => {
                    g.guide = true;
                    return;
                }
                Key::Button(1) if g.mode == Mode::Practice => {
                    g.dummy = cycle(g.dummy, 1, 3);
                    return;
                }
                _ => {
                    self.ask(key, self.pause_items());
                    return;
                }
            }
        }
        if self.asks()
            // Who lost the tower decides.
            && let Some(&(_, key)) = input.keys.iter().find(|k| !self.contest || usize::from(k.0) != self.seat)
            && key != Key::Button(1)
        {
            self.ask(key, self.over_items());
            return;
        }
        let waits = self.contest && self.asks();
        let Some(g) = &mut self.game else { return };
        let paused = g.paused;
        let mut mapped = input.clone();
        if waits {
            mapped.keys.clear();
        }
        mapped.pads = mapped.pads.map(|p| self.options.buttons(p));
        if matches!(g.phase, Phase::Ready(_)) {
            self.round_start = g.clock;
        }
        if g.ticks == 0 && matches!(g.mode, Mode::Arcade | Mode::Solo | Mode::Versus) {
            self.reel = Some(reel::Reel::new(g, self.picks, self.arena));
        }
        let (ticks, playing) = (g.ticks, g.phase == Phase::Play);
        let event = g.tick(&mapped);
        if playing && g.phase != Phase::Play && g.mode == Mode::Versus && !g.watch && g.finished() {
            let winner = (g.wins[0] != g.wins[1]).then(|| usize::from(g.wins[1] > g.wins[0]));
            self.saved.fought(self.picks.map(|p| p.id), winner);
            self.saved.save();
            if let Some(w) = winner.filter(|_| self.contest) {
                if w != self.seat {
                    // The tower starts anew for who takes it.
                    (self.seat, self.beats, self.beaten) = (w, 0, 0);
                    self.path.clear();
                    (self.arcade_score, self.arcade_time, self.tally) = (0, 0, [0; 3]);
                }
                self.beats += 1;
                self.rival = self.picks[1 - w];
            }
        }
        if let Some(reel) = &mut self.reel
            && g.ticks == ticks + 1
        {
            reel.add([mapped.pads[0], mapped.pads[1]]);
        }
        if matches!(g.phase, Phase::Result(n) if n >= g.end())
            && let Some(reel) = self.reel.take()
        {
            self.last = Some(reel);
            self.reshown = false;
            g.hold = self.shelf.keep;
            self.saving = self.shelf.keep.then_some(0);
        }
        if g.mode == Mode::Demo {
            if g.phase == Phase::Play {
                self.cuts.tick();
            }
            g.angle = self.cuts.angle.map(|a| (a, self.cuts.age));
        }
        g.heard.iter().for_each(|&n| self.sounds.play(n));
        g.said.into_iter().for_each(say);
        if paused != g.paused {
            self.pause_choice = 0;
            sdk::duck(g.paused);
            sdk::release_keys();
        }
        match event {
            Event::None | Event::Round | Event::Guard | Event::Hit => {}
            Event::Finish(who) => {
                let took = g.clock - self.round_start;
                self.saved.played += took / 60;
                let human = who == g.seat || g.mode == Mode::Versus;
                if human && !g.watch && !matches!(g.mode, Mode::Demo | Mode::Party) {
                    // A ring out is no record.
                    if took < self.saved.time && !g.ring_out {
                        self.saved.time = took;
                        g.record = Some(took);
                    }
                    self.saved.save();
                }
                if g.mode == Mode::Arcade {
                    self.tally[usize::from(who != g.seat)] += 1;
                    self.arcade_time += took;
                }
            }
            Event::Leave if g.mode == Mode::Party => {
                self.party.close("");
                self.go(Page::Party);
            }
            Event::Leave => self.go(Page::Title),
            Event::Continue => {
                let mode = g.mode;
                if mode == Mode::Party {
                    self.party.select();
                    self.go(Page::Party);
                    return;
                }
                if mode == Mode::Arcade && g.wins[g.seat] == g.goal && !g.lost() {
                    self.arcade_score = g.score[g.seat];
                    self.beaten |= 1 << self.room;
                    self.path.push(self.room);
                    let hidden = self.room == ROOMS - 2 && self.tally[1..] == [0; 2];
                    if self.room < ROOMS - 2 || hidden {
                        self.tower();
                    } else {
                        self.go(Page::Ending);
                    }
                    return;
                }
                if mode == Mode::Arcade && g.boss == Some(1) {
                    self.arcade_score = g.score[g.seat];
                    self.go(Page::Ending);
                    return;
                }
                self.start(mode);
            }
        }
    }
    /// After an ending the best write their names, in matches of two points only, as on the disc.
    fn leave_ending(&mut self) {
        let ranked = self.saved.places([self.arcade_time, self.arcade_score]).iter().any(Option::is_some);
        self.names = names::Names::default();
        self.go(if ranked && self.options.goal == 2 { Page::Names } else { Page::Title });
    }
    /// How many units the records name.
    fn recorded(&self) -> usize {
        if self.options.bonus { COUNT } else { STANDARD }
    }
    fn roster(&self) -> usize {
        if self.options.bonus || !matches!(self.cursor, 0 | 2) { COUNT } else { STANDARD }
    }
    fn choose(&mut self, mode: usize) {
        self.cursor = mode;
        (self.seat, self.beats, self.contest) = (0, 0, false);
        self.beaten = 0;
        self.path.clear();
        (self.arcade_score, self.arcade_time, self.tally) = (0, 0, [0; 3]);
        self.picks = DEFAULTS;
        if mode == 2 {
            self.picks[1].id = STANDARD - 1;
        }
        self.arena = 0;
        self.go(if mode == 2 { Page::Duel } else { Page::Select(0) });
    }

    fn duel(&mut self, input: &Input) {
        let count = self.roster();
        for &(side, key) in &input.keys {
            let side = usize::from(side);
            if side > 1 {
                continue;
            }
            if key == Key::Back {
                if self.locked.contains(&true) {
                    self.locked = [false; 2];
                } else {
                    self.go(Page::Title);
                }
                return;
            }
            if self.locked[side] || self.chosen > 0 {
                continue;
            }
            let p = &mut self.picks[side];
            match key {
                Key::Left => p.id = cycle(p.id, -1, count),
                Key::Right => p.id = cycle(p.id, 1, count),
                Key::Up | Key::Down | Key::Button(0 | 1) => p.costume ^= 1,
                Key::Button(2 | 3) | Key::Start => self.locked[side] = true,
                _ => {}
            }
            play(if self.locked[side] { CONFIRM } else { MOVE });
        }
        if self.clock >= SELECT_TICKS {
            self.locked = [true; 2];
        }
        if self.locked == [true; 2] {
            self.chosen += 1;
        }
        if self.chosen > CHOSEN {
            self.arena = HOMES[self.picks[1].id];
            self.start(Mode::Versus);
        }
    }

    fn menu(&mut self, key: Key) {
        let by = if matches!(key, Key::Up | Key::Left | Key::Button(0)) { -1 } else { 1 };
        let confirm = matches!(key, Key::Start | Key::Button(2 | 3));
        let back = key == Key::Back;
        if self.page != Page::Gallery {
            play(if confirm { CONFIRM } else { MOVE });
        }
        match self.page {
            Page::Title => {
                self.clock = 0;
                match key {
                    Key::Back => sdk::exit(""),
                    Key::Up | Key::Down | Key::Left | Key::Right => self.front = cycle(self.front, by, FRONT.len()),
                    Key::Button(1) => self.quick(true),
                    Key::Button(0 | 4..) => {}
                    Key::Start | Key::Button(2 | 3) => match self.front {
                        0 => self.choose(0),
                        1 => self.choose(2),
                        n @ (2 | 3) => {
                            self.party.open(n == 3);
                            self.go(Page::Party);
                        }
                        _ => {
                            self.option = 0;
                            self.go(Page::Options);
                        }
                    },
                }
            }
            Page::Options => match key {
                Key::Up | Key::Down => self.option = cycle(self.option, by, settings::ITEMS.len()),
                Key::Back | Key::Button(3) => self.go(Page::Title),
                _ if confirm && self.option == settings::EXTRA => match self.extra {
                    3 => self.options.bonus ^= true,
                    n => self.choose([1, 3, 4][n]),
                },
                Key::Left | Key::Right if self.option == settings::EXTRA => {
                    self.extra = cycle(self.extra, by, EXTRAS.len());
                }
                _ if confirm && self.option == settings::REPLAY => self.go(Page::Reels),
                _ if confirm && self.option == settings::RECORD => {
                    self.unit = 0;
                    self.go(Page::Record(0));
                }
                Key::Left | Key::Right if self.option == settings::RECORD => self.shown = cycle(self.shown, by, 3),
                _ if confirm || matches!(key, Key::Left | Key::Right) => {
                    let was_playing = self.options.music;
                    self.options.change(self.option, by);
                    if was_playing != self.options.music {
                        self.track = None;
                    }
                }
                _ => {}
            },
            Page::Reels => match self.shelf.key(key) {
                reel::News::None => {}
                reel::News::Leave => self.go(Page::Options),
                reel::News::Watch(marked) => {
                    let reels = marked.into_iter().map(|i| (i, self.shelf.reels[i].clone())).collect();
                    self.screen(reel::Show::new(reels, self.shelf.view, false));
                }
            },
            Page::Record(0) if self.shown == 2 => match key {
                Key::Up | Key::Down => self.unit = cycle(self.unit, by, self.recorded()),
                _ if back || key == Key::Button(3) => self.go(Page::Options),
                _ if confirm => self.go(Page::Record(1)),
                _ => {}
            },
            Page::Record(_) if self.shown == 2 => {
                if confirm || back {
                    self.go(Page::Record(0));
                }
            }
            Page::Record(page) => match key {
                _ if back || key == Key::Button(3) => self.go(Page::Options),
                _ if confirm => self.go(Page::Record(page ^ 1)),
                _ => {}
            },
            Page::Briefing if self.chosen > 0 => {}
            Page::Briefing => match key {
                Key::Left | Key::Right | Key::Up | Key::Down => self.turn(by),
                _ if back => self.go(Page::Title),
                _ if confirm => self.chosen = 1,
                _ => {}
            },
            Page::Duel => {}
            Page::Select(_) if self.chosen > 0 => {}
            Page::Select(side) => {
                let count = self.roster();
                let p = &mut self.picks[side];
                match key {
                    Key::Left | Key::Right => p.id = cycle(p.id, by, count),
                    Key::Up | Key::Down | Key::Button(0 | 1) => p.costume ^= 1,
                    _ if back => self.go(if side == 1 {
                        Page::Select(0)
                    } else if self.cursor == 0 {
                        Page::Title
                    } else {
                        Page::Options
                    }),
                    _ if confirm => {
                        if self.cursor == 4 {
                            self.clip = 0;
                            self.paused = false;
                            self.yaw = 2.2;
                            self.zoom = 5.85;
                            self.go(Page::Gallery);
                        } else if self.cursor == 0 {
                            self.chosen = 1;
                            self.locked[0] = true;
                        } else if side == 0 {
                            self.go(Page::Select(1));
                        } else {
                            self.go(Page::Arena);
                        }
                    }
                    _ => {}
                }
            }
            Page::Arena => match key {
                Key::Left | Key::Right | Key::Up | Key::Down => self.arena = cycle(self.arena, by, STAGES),
                _ if back => self.go(Page::Select(1)),
                _ if confirm => self.start(MODES[self.cursor]),
                _ => {}
            },
            Page::Gallery => match key {
                Key::Button(0 | 1) => {
                    self.clip = cycle(self.clip, by, self.data.model(self.picks[0]).clips);
                    self.clock = 0;
                }
                Key::Button(2) => self.paused = !self.paused,
                Key::Button(3) => self.arena = cycle(self.arena, 1, STAGES),
                Key::Start | Key::Back => self.go(Page::Select(0)),
                _ => {}
            },
            Page::Ending => {
                if confirm || back {
                    self.leave_ending();
                }
            }
            Page::Battle | Page::Party | Page::Names => {}
        }
    }
    fn tick(&mut self, input: &Input) {
        let old = self.picks;
        self.entered += 1;
        let party = self.game.as_ref().is_some_and(|g| g.mode == Mode::Party);
        if self.page == Page::Party || (party && self.page == Page::Battle) {
            self.clock = self.clock.wrapping_add(1);
            self.party(input);
        } else if self.page == Page::Title && self.opening < ui::OPENING {
            self.opening = if input.keys.is_empty() { self.opening + 1 } else { ui::OPENING };
        } else if self.page == Page::Battle {
            self.battle(input);
        } else if self.page == Page::Duel {
            self.clock = self.clock.wrapping_add(1);
            self.duel(input);
        } else {
            if self.page == Page::Gallery {
                let held = |b| f32::from(u8::from(input.pads.iter().any(|p| p & b != 0)));
                self.yaw += (held(button::RIGHT) - held(button::LEFT)) * 0.04;
                self.zoom = (self.zoom + (held(button::DOWN) - held(button::UP)) * 0.055).clamp(1.6, 13.);
                if input.blurred {
                    self.paused = true;
                }
            }
            if self.page == Page::Title {
                let all = button::SHOULDERS.iter().fold(button::DOWN, |a, b| a | b);
                self.watch = input.pads.iter().any(|p| p & all == all);
            }
            if self.page != Page::Gallery || !self.paused {
                self.clock = self.clock.wrapping_add(1);
            }
            if self.chosen > 0 {
                self.chosen += 1;
            }
            if self.page == Page::Ending && self.clock >= ending::span(self.ending())[2] {
                self.leave_ending();
            }
            if self.page == Page::Names {
                let at = self.names.chosen();
                let key = input.keys.first().map(|k| k.1);
                let done = self.names.step(key, input.pads[self.seat]);
                if matches!(key, Some(Key::Start | Key::Back | Key::Button(_))) {
                    play(CONFIRM);
                } else if at != self.names.chosen() {
                    play(MOVE);
                }
                if done {
                    let values = [self.arcade_time, self.arcade_score];
                    self.saved.enter(values, &self.names.name, self.picks[self.seat].id, self.options.difficulty);
                    self.saved.save();
                    self.go(Page::Title);
                }
            } else if let Some(&(side, key)) = input.keys.first() {
                if self.page == Page::Options && self.option == settings::HANDICAP {
                    // (confirm sets the other's, for who is alone)
                    match key {
                        Key::Left | Key::Right => {
                            self.options.handicap(usize::from(side % 2), if key == Key::Left { -1 } else { 1 })
                        }
                        Key::Start | Key::Button(2) => self.options.handicap(usize::from(1 - side % 2), 1),
                        _ => {}
                    }
                }
                self.menu(key);
            } else if self.page == Page::Select(0) && self.cursor == 0 && self.chosen == 0 && self.clock >= SELECT_TICKS
            {
                self.chosen = 1;
                self.locked[0] = true;
            } else if matches!(self.page, Page::Select(_)) && self.chosen > CHOSEN {
                self.tower();
            } else if self.page == Page::Briefing && self.chosen > 16 {
                self.start(Mode::Arcade);
            } else if self.page == Page::Briefing && self.clock >= 1200 {
                self.chosen = self.chosen.max(1);
            } else if self.page == Page::Title && self.clock >= 900 {
                match self.last.clone().filter(|_| !self.reshown) {
                    Some(last) => self.screen(reel::Show::new(vec![(0, last)], 0, true)),
                    None => self.quick(true),
                }
                self.reshown ^= true;
            }
        }
        if matches!(self.page, Page::Duel | Page::Select(_)) {
            for (i, pick) in old.into_iter().enumerate() {
                if self.picks[i] != pick {
                    self.hover[i] = self.clock;
                }
            }
        }
        self.music();
    }
    fn draw(&mut self, size: [f32; 2]) -> Result<()> {
        let aspect = (size[0] / size[1].max(1.)).max(0.2);
        let mut slot = 0;
        let mut camera = None;
        let mut wire = vec![];
        let t = self.clock as f32;
        match self.page {
            Page::Title | Page::Options | Page::Party | Page::Record(_) | Page::Reels => sdk::scene::show(None),
            Page::Names => self.view.names(&self.names.signs(), self.clock, aspect)?,
            Page::Briefing => {
                wire = self.view.tower(self.seat, self.beaten, self.room, &self.path, self.clock, aspect)?;
            }
            Page::Duel => self.view.portraits(
                &self.data,
                self.picks,
                self.locked,
                self.hover.map(|start| self.clock.saturating_sub(start)),
                aspect,
                true,
            )?,
            Page::Battle => {
                let g = self.game.as_ref().context("Missing fight")?;
                let picks = if g.mode == Mode::Party { &self.party.picks[..] } else { &self.picks[..] };
                if picks.len() == 2 || g.players.len() == 2 {
                    paint(&self.units, g, &mut self.painted);
                }
                camera = Some(self.view.battle(&self.data, picks, self.stage(), g, aspect)?);
            }
            Page::Arena => {
                self.view.preview(&self.data, self.arena, None, 0, self.clock, [t * 0.004, 17., 0.])?;
            }
            Page::Select(side) => {
                self.view.portraits(
                    &self.data,
                    [self.picks[side], self.picks[1 - side]],
                    [self.chosen > 0; 2],
                    [self.clock.saturating_sub(self.hover[side]); 2],
                    aspect,
                    false,
                )?;
            }
            Page::Ending => {
                let start = ending::span(0)[0];
                match ending::show(self.ending(), self.clock).0 {
                    ending::Show::Story(_) if self.ending() == 0 => {
                        self.view.face(ending::shapes(self.clock - start), aspect)?;
                    }
                    _ => sdk::scene::show(None),
                }
            }
            Page::Gallery => {
                let cam = [self.yaw, self.zoom, 0.];
                slot = self.view.preview(&self.data, self.arena, Some(self.picks[0]), self.clip, self.clock, cam)?;
            }
        }
        sdk::draw(ui::draw(self, size, slot, camera.as_ref(), &wire));
        Ok(())
    }
}

/// The two fighters' units in the colours of their armour.
fn paint(units: &image::RgbaImage, g: &Fight, painted: &mut [Option<[u8; 16]>; 2]) {
    let shown = g.displayed();
    for (i, p) in shown.players.iter().enumerate().take(2) {
        // A unit that was just hit blinks white.
        let state: [u8; 16] =
            std::array::from_fn(|n| if p.flash.1 > 0 && p.flash.0 == n { 8 } else { p.armor[n] >> 4 });
        let key = std::array::from_fn(|n| if n == 0 { p.fighter as u8 } else { state[n] });
        if painted[i] == Some(key) {
            continue;
        }
        painted[i] = Some(key);
        let [x, y] = [[0, 0], [48, 0], [0, 0], [0, 0], [0, 0], [0, 0], [144, 0], [96, 0], [0, 0], [192, 0], [192, 32]]
            [p.fighter];
        let im = image::RgbaImage::from_fn(48, 32, |dx, dy| {
            let n = units.get_pixel(x + dx, y + dy)[0];
            image::Rgba(match n {
                0 | 1 => [0; 4],
                _ => match state[usize::from(n) % 16] {
                    8 => [255; 4],
                    7 => [0; 4],
                    6 => [16, 16, 255, 255],
                    5 => [24, 200, 40, 255],
                    4 => [255, 255, 16, 255],
                    3 => [255, 160, 24, 255],
                    _ => [255, 16, 16, 255],
                },
            })
        });
        sdk::texture(picture::UNITS + i as u32, [48, 32], false, &im);
        // What the panel takes off the picture behind it: less where a unit is whole.
        let shade = image::RgbaImage::from_fn(48, 32, |dx, dy| {
            let n = units.get_pixel(x + dx, y + dy)[0];
            let corner = (dx == 0 || dx == 47) && (dy == 0 || dy == 31);
            image::Rgba(match n {
                _ if corner => [0; 4],
                0 | 1 => [80, 80, 72, 255],
                _ if state[usize::from(n) % 16] == 7 => [48, 48, 40, 255],
                _ => [0; 4],
            })
        });
        sdk::mixed(picture::SHADES + i as u32, [48, 32], &shade);
    }
}

struct App(Option<Divide>);
impl Game for App {
    fn new() -> Self {
        match Divide::open() {
            Ok(g) => Self(Some(g)),
            Err(e) => {
                sdk::exit(&format!("Zero Divide: {e:#}"));
                Self(None)
            }
        }
    }
    fn tick(&mut self, input: &Input) {
        if let Some(g) = &mut self.0 {
            g.tick(input)
        }
    }
    fn draw(&mut self, size: [f32; 2]) {
        if let Some(g) = &mut self.0
            && let Err(e) = g.draw(size)
        {
            sdk::exit(&format!("Zero Divide: {e:#}"));
            self.0 = None;
        }
    }
}
#[cfg(feature = "game")]
sdk::game!(App);

#[cfg(test)]
mod tests;
