//! An OpenKumite game using the player's converted Zero Divide disc.
#![cfg_attr(not(feature = "game"), allow(dead_code))]
mod cpu;
pub mod fight;
pub mod model;
mod party;
mod player;
pub mod rules;
mod settings;
mod ui;
mod view;

use anyhow::{Context, Result, ensure};
use fight::{Event, Fight, Mode};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, SoundFile, TouchButton, TouchPlace, button};
use serde::Deserialize;
use std::f32::consts::FRAC_PI_2;

pub const NAMES: [&str; 11] =
    ["ZERO", "TAU", "WILD3", "IO", "EOS", "CYGNUS", "DRACO", "NEREID", "ZULU", "XTAL", "NECO"];
pub const COUNT: usize = NAMES.len();
pub const STAGES: usize = 10;
const MENU: [&str; 5] = ["ARCADE", "VS CPU", "VS PLAYER", "PRACTICE", "MOTION GALLERY"];
const FRONT: [&str; 4] = ["1 PLAYER", "VS PLAY", "MULTIPLAYER", "OPTION"];
const STANDARD: usize = 8;
const SELECT_TICKS: u32 = 99 * 60;
const EXTRAS: [usize; 3] = [1, 3, 4];
const MODES: [Mode; 4] = [Mode::Arcade, Mode::Solo, Mode::Versus, Mode::Practice];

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
    fn model(&self, p: Pick) -> &Model {
        &self.fighters[p.id * 2 + p.costume].models[0]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Pick {
    id: usize,
    costume: usize,
}
const DEFAULTS: [Pick; 2] = [Pick { id: 0, costume: 0 }, Pick { id: 4, costume: 0 }];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Title,
    Mode,
    Options,
    Duel,
    Briefing,
    Select(usize),
    Arena,
    Party,
    Battle,
    Gallery,
    Clear,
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
    bout: usize,
    arcade_score: u32,
    exhibition: usize,
    clock: u32,
    game: Option<Fight>,
    pause_choice: usize,
    clip: usize,
    paused: bool,
    yaw: f32,
    zoom: f32,
    track: Option<usize>,
}
fn cycle(i: usize, by: isize, count: usize) -> usize {
    (i as isize + by).rem_euclid(count as isize) as usize
}
/// The on-screen face buttons, numbered as in the move list. `buttons` holds the engine's pad bits:
/// cross, circle, square, triangle.
fn touch_buttons() -> Vec<TouchButton> {
    [(TouchPlace::Left, "1", 4), (TouchPlace::Top, "2", 8), (TouchPlace::Bottom, "3", 1), (TouchPlace::Right, "4", 2)]
        .into_iter()
        .map(|(place, label, buttons)| TouchButton { place, label: label.into(), buttons })
        .collect()
}
fn play(id: u8, volume: f32) {
    let path = format!("assets/sounds/effect_{id:02}.flac");
    sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
}

impl Divide {
    fn open() -> Result<Self> {
        let data = Catalog::load()?;
        image(1, "select_00")?;
        image(2, "select_02")?;
        image(3, "select_01")?;
        image(4, "select_07")?;
        image(5, "systim_00_pal03")?;
        image(6, "systim_02_pal00")?;
        image(7, "systim_05_pal01")?;
        image(8, "systim_05_pal00")?;
        image(9, "systim_06_pal00")?;
        for (i, palette) in [5, 7, 6, 8, 9, 12, 11, 10].into_iter().enumerate() {
            image(30 + i as u32, &format!("systim_02_pal{palette:02}"))?;
        }
        for i in 1..=COUNT {
            image(10 + i as u32, &format!("sysall_02_{i:02}"))?;
        }
        // Only the clean palette for the copyright line. The others are for the crests on the same page.
        image(38, "systim_02_pal15")?;
        // The menus take buttons, not fingers, so the on-screen pad stays up on every page. Its face buttons
        // carry the numbers the move list and the hints use.
        sdk::touch_menu(false);
        sdk::touch_pad(touch_buttons());
        Ok(Self {
            data,
            view: Default::default(),
            page: Page::Title,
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
            bout: 0,
            arcade_score: 0,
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
        let n = match self.page {
            Page::Title | Page::Mode | Page::Options => 1,
            Page::Battle | Page::Gallery => 5 + self.stage(),
            Page::Clear => 3,
            _ => 2,
        };
        if self.track == Some(n) {
            return;
        }
        self.track = Some(n);
        let file = self.data.music.get(n).filter(|_| self.options.music).map(|m| format!("assets/{}", m.file));
        sdk::music_file(file.as_deref().map(|path| MusicFile {
            path,
            gain: 0.37,
            looped: true,
            start: 0.,
            loop_at: 0.,
        }));
    }
    fn go(&mut self, page: Page) {
        self.page = page;
        self.hover = [0; 2];
        self.clock = 0;
        self.pause_choice = 0;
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
            let hero = self.picks[0].id;
            let id = [1, 2, 3, 4, 5, 6, 7, 0, 10, 8, 9].into_iter().filter(|&i| i != hero).nth(self.bout).unwrap_or(9);
            self.picks[1] = Pick { id, costume: 0 };
            self.arena = self.bout % STAGES;
        }
        if self.picks[0] == self.picks[1] {
            self.picks[1].costume ^= 1;
        }
        let mut game = match Fight::new(mode, self.picks.map(|p| p.id)) {
            Ok(game) => game,
            Err(e) => {
                sdk::exit(&format!("Zero Divide: {e:#}"));
                return;
            }
        };
        let base = if mode == Mode::Arcade { self.bout as isize } else { 4 };
        game.skill = (base + [-3, 0, 4][self.options.difficulty]).clamp(0, 9) as u8;
        game.goal = self.options.goal;
        game.limit = self.options.seconds * 60;
        game.time = game.limit;
        game.armor = self.options.armor;
        game.camera = self.options.camera;
        game.set_handicap(self.options.health);
        if mode == Mode::Arcade {
            if self.bout == 0 {
                self.arcade_score = 0;
            }
            game.score[0] = self.arcade_score;
        }
        self.game = Some(game);
        self.cursor = match mode {
            Mode::Arcade => 0,
            Mode::Solo | Mode::Demo => 1,
            Mode::Versus | Mode::Party => 2,
            Mode::Practice => 3,
        };
        sdk::share_keyboard(mode == Mode::Versus);
        self.go(if mode == Mode::Arcade { Page::Briefing } else { Page::Battle });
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
        (game.goal, game.armor, game.camera) = (s.goal, s.armor, self.options.camera);
        (game.limit, game.time) = (s.seconds * 60, s.seconds * 60);
        self.game = Some(game);
        self.go(Page::Battle);
    }
    fn party(&mut self, input: &Input) {
        if self.page == Page::Party {
            if input.keys.iter().any(|k| k.0 == 0) {
                play(13, 0.3);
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
    fn battle(&mut self, input: &Input) {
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
                Key::Up | Key::Down => {
                    self.pause_choice = cycle(self.pause_choice, if key == Key::Up { -1 } else { 1 }, 3);
                    play(13, 0.3);
                    return;
                }
                Key::Start | Key::Button(3) => {
                    match self.pause_choice {
                        1 => {
                            self.bout = 0;
                            let destination = match g.mode {
                                Mode::Versus => Page::Duel,
                                Mode::Party => {
                                    self.party.select();
                                    Page::Party
                                }
                                _ => Page::Select(0),
                            };
                            self.go(destination);
                        }
                        2 => self.go(Page::Title),
                        _ => {
                            g.paused = false;
                            sdk::duck(false);
                            sdk::release_keys();
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        let paused = g.paused;
        let mut mapped = input.clone();
        mapped.pads = mapped.pads.map(|p| self.options.buttons(p));
        let event = g.tick(&mapped);
        g.heard.iter().for_each(|&n| play(n, 0.4));
        if paused != g.paused {
            self.pause_choice = 0;
            sdk::duck(g.paused);
            sdk::release_keys();
        }
        match event {
            Event::None => {}
            Event::Round => play(15, 0.5),
            Event::Guard | Event::Hit => {
                let heavy = g.impact.is_some_and(|hit| hit.heavy);
                let (sound, volume) = fight::struck(event == Event::Guard, heavy, g.ticks);
                play(sound, volume);
            }
            Event::Finish(_) => play(3, 0.8),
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
                if mode == Mode::Arcade && g.wins[0] == g.goal {
                    self.arcade_score = g.score[0];
                    self.bout += 1;
                    if self.bout == COUNT - 1 {
                        self.go(Page::Clear);
                        return;
                    }
                }
                self.start(mode);
            }
        }
    }
    fn roster(&self) -> usize {
        if self.options.bonus || !matches!(self.cursor, 0 | 2) { COUNT } else { STANDARD }
    }
    fn choose(&mut self, mode: usize) {
        self.cursor = mode;
        self.bout = 0;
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
            if self.locked[side] {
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
            play(if self.locked[side] { 15 } else { 13 }, 0.32);
        }
        if self.locked == [true; 2] || self.clock >= SELECT_TICKS {
            self.arena = (self.picks[0].id + 1) % STAGES;
            self.start(Mode::Versus);
        }
    }

    fn menu(&mut self, key: Key) {
        let by = if matches!(key, Key::Up | Key::Left | Key::Button(0)) { -1 } else { 1 };
        let confirm = matches!(key, Key::Start | Key::Button(2 | 3));
        let back = key == Key::Back;
        if self.page != Page::Gallery {
            play(if confirm { 15 } else { 13 }, 0.32);
        }
        match self.page {
            Page::Title => {
                self.clock = 0;
                match key {
                    Key::Back => sdk::exit(""),
                    Key::Up | Key::Down | Key::Left | Key::Right => self.front = cycle(self.front, by, FRONT.len()),
                    Key::Button(3) => self.quick(false),
                    Key::Button(1) => self.quick(true),
                    Key::Button(4..) => {}
                    Key::Button(0) => {
                        self.extra = 0;
                        self.go(Page::Mode);
                    }
                    Key::Start | Key::Button(2) => match self.front {
                        0 => self.choose(0),
                        1 => self.choose(2),
                        2 => {
                            self.party.close("");
                            self.go(Page::Party);
                        }
                        _ => {
                            self.option = 0;
                            self.go(Page::Options);
                        }
                    },
                }
            }
            Page::Mode => match key {
                Key::Left | Key::Right | Key::Up | Key::Down => self.extra = cycle(self.extra, by, EXTRAS.len()),
                Key::Back => self.go(Page::Title),
                _ if confirm => self.choose(EXTRAS[self.extra]),
                _ => {}
            },
            Page::Options => match key {
                Key::Up | Key::Down => self.option = cycle(self.option, by, settings::ITEMS.len()),
                Key::Back => self.go(Page::Title),
                _ if confirm && self.option == settings::EXTRAS => {
                    self.extra = 0;
                    self.go(Page::Mode);
                }
                _ if confirm && self.option + 1 == settings::ITEMS.len() => self.go(Page::Title),
                _ if confirm || matches!(key, Key::Left | Key::Right) => {
                    let was_playing = self.options.music;
                    self.options.change(self.option, by);
                    if was_playing != self.options.music {
                        self.track = None;
                    }
                }
                _ => {}
            },
            Page::Briefing => {
                if back {
                    self.choose(self.cursor);
                } else if confirm {
                    self.go(Page::Battle);
                }
            }
            Page::Duel => {}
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
                        Page::Mode
                    }),
                    _ if confirm => {
                        if self.cursor == MENU.len() - 1 {
                            self.clip = 0;
                            self.paused = false;
                            self.yaw = 2.2;
                            self.zoom = 5.85;
                            self.go(Page::Gallery);
                        } else if self.cursor == 0 {
                            self.start(Mode::Arcade);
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
            Page::Clear => {
                if confirm || back {
                    self.go(Page::Title);
                }
            }
            Page::Battle | Page::Party => {}
        }
    }
    fn tick(&mut self, input: &Input) {
        let old = self.picks;
        let party = self.game.as_ref().is_some_and(|g| g.mode == Mode::Party);
        if self.page == Page::Party || (party && self.page == Page::Battle) {
            self.clock = self.clock.wrapping_add(1);
            self.party(input);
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
            if self.page != Page::Gallery || !self.paused {
                self.clock = self.clock.wrapping_add(1);
            }
            if let Some(&(_, key)) = input.keys.first() {
                self.menu(key);
            } else if self.page == Page::Select(0) && self.cursor == 0 && self.clock >= SELECT_TICKS {
                self.start(Mode::Arcade);
            } else if self.page == Page::Briefing && self.clock >= 135 {
                self.go(Page::Battle);
            } else if self.page == Page::Title && self.clock >= 900 {
                self.quick(true);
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
        let t = self.clock as f32;
        match self.page {
            Page::Title | Page::Mode | Page::Options | Page::Party => sdk::scene::show(None),
            Page::Briefing => {
                self.view.preview(&self.data, self.arena, None, 0, self.clock, [t * 0.003, 17., 0.])?;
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
                camera = Some(self.view.battle(&self.data, picks, self.stage(), g, aspect)?);
            }
            Page::Arena => {
                self.view.preview(&self.data, self.arena, None, 0, self.clock, [t * 0.004, 17., 0.])?;
            }
            Page::Select(side) => {
                self.view.portraits(
                    &self.data,
                    [self.picks[side], self.picks[1 - side]],
                    [false; 2],
                    [self.clock.saturating_sub(self.hover[side]); 2],
                    aspect,
                    false,
                )?;
            }
            Page::Gallery | Page::Clear => {
                let (clip, cam) = if self.page == Page::Gallery {
                    (self.clip, [self.yaw, self.zoom, 0.])
                } else {
                    (0, [t * 0.01, 5.6, 0.])
                };
                slot = self.view.preview(&self.data, self.arena, Some(self.picks[0]), clip, self.clock, cam)?;
            }
        }
        sdk::draw(ui::draw(self, size, slot, camera.as_ref()));
        Ok(())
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
