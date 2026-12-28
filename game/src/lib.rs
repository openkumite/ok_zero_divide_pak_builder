//! An offline OpenKumite game using the player's converted Zero Divide disc.
mod cpu;
mod fight;
mod model;
mod moves;
mod player;
mod ui;
mod view;

use anyhow::{Context, Result, ensure};
use fight::{Event, Fight, Mode};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, SoundFile, button};
use serde::Deserialize;
use std::f32::consts::FRAC_PI_2;

const NAMES: [&str; 11] = ["ZERO", "TAU", "WILD3", "IO", "EOS", "CYGNUS", "DRACO", "NEREID", "ZULU", "XTAL", "NECO"];
const COUNT: usize = NAMES.len();
const STAGES: usize = 10;
const MENU: [&str; 5] = ["ARCADE", "VS CPU", "VS PLAYER", "PRACTICE", "MOTION GALLERY"];
const MODES: [Mode; 4] = [Mode::Arcade, Mode::Solo, Mode::Versus, Mode::Practice];

#[derive(Deserialize)]
struct Catalog {
    pack: String,
    format: u32,
    source: String,
    fighters: Vec<Fighter>,
    arenas: Vec<Model>,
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
    Select(usize),
    Arena,
    Battle,
    Gallery,
    Clear,
}

struct Divide {
    data: Catalog,
    view: view::View,
    page: Page,
    cursor: usize,
    picks: [Pick; 2],
    arena: usize,
    bout: usize,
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
fn play(id: u8, volume: f32) {
    let path = format!("assets/sounds/effect_{id:02}.flac");
    sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
}

impl Divide {
    fn open() -> Result<Self> {
        let data = Catalog::load()?;
        image(1, "select_00")?;
        image(2, "select_02")?;
        for i in 1..=COUNT {
            image(10 + i as u32, &format!("sysall_02_{i:02}"))?;
        }
        sdk::touch_menu(true);
        Ok(Self {
            data,
            view: Default::default(),
            page: Page::Title,
            cursor: 0,
            picks: DEFAULTS,
            arena: 0,
            bout: 0,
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
            Page::Title | Page::Mode => 1,
            Page::Battle | Page::Gallery => 5 + self.arena,
            Page::Clear => 3,
            _ => 2,
        };
        if self.track == Some(n) {
            return;
        }
        self.track = Some(n);
        let file = self.data.music.get(n).map(|m| format!("assets/{}", m.file));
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
        self.clock = 0;
        self.pause_choice = 0;
        if page != Page::Battle {
            self.game = None;
            sdk::share_keyboard(false);
            sdk::duck(false);
        }
        sdk::release_keys();
        sdk::touch_menu(page != Page::Battle);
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
        let mut game = Fight::new(mode, self.picks.map(|p| p.id));
        if mode == Mode::Arcade {
            game.skill = self.bout.min(9) as u8;
        }
        self.game = Some(game);
        sdk::share_keyboard(mode == Mode::Versus);
        self.go(Page::Battle);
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
                            self.go(Page::Select(0));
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
        let event = g.tick(input);
        if paused != g.paused {
            self.pause_choice = 0;
            sdk::duck(g.paused);
            sdk::release_keys();
        }
        match event {
            Event::None => {}
            Event::Round => play(15, 0.5),
            Event::Guard => play(21, 0.6),
            Event::Hit => {
                let heavy = g.impact.is_some_and(|hit| hit.heavy);
                let sound = if heavy { 26 + (g.ticks % 2) as u8 } else { 22 + (g.ticks % 4) as u8 };
                play(sound, if heavy { 0.94 } else { 0.79 });
            }
            Event::Finish(_) => play(3, 0.8),
            Event::Leave => self.go(Page::Title),
            Event::Continue => {
                let mode = g.mode;
                if mode == Mode::Arcade && g.wins[0] == 2 {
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
    fn menu(&mut self, key: Key) {
        let by = if matches!(key, Key::Up | Key::Left | Key::Button(0)) { -1 } else { 1 };
        let confirm = matches!(key, Key::Start | Key::Button(2 | 3));
        let back = key == Key::Back;
        if self.page != Page::Gallery {
            play(if confirm { 15 } else { 13 }, 0.32);
        }
        match self.page {
            Page::Title => match key {
                Key::Button(2 | 3) => self.quick(key == Key::Button(2)),
                Key::Back => sdk::exit(""),
                _ => {
                    self.cursor = match key {
                        Key::Up | Key::Left => MENU.len() - 1,
                        Key::Down | Key::Right => 1,
                        _ => 0,
                    };
                    self.go(Page::Mode);
                }
            },
            Page::Mode => match key {
                Key::Left | Key::Right | Key::Up | Key::Down => self.cursor = cycle(self.cursor, by, MENU.len()),
                Key::Back => self.go(Page::Title),
                _ if confirm => {
                    self.bout = 0;
                    self.picks = DEFAULTS;
                    self.arena = 0;
                    self.go(Page::Select(0));
                }
                _ => {}
            },
            Page::Select(side) => {
                let p = &mut self.picks[side];
                match key {
                    Key::Left | Key::Right => p.id = cycle(p.id, by, COUNT),
                    Key::Up | Key::Down => p.id = if p.id < 6 { (p.id + 6).min(COUNT - 1) } else { p.id - 6 },
                    Key::Button(0 | 1) => p.costume ^= 1,
                    _ if back => self.go(if side == 1 { Page::Select(0) } else { Page::Mode }),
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
            Page::Battle => {}
        }
    }
    fn tick(&mut self, input: &Input) {
        if self.page == Page::Battle {
            self.battle(input);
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
            } else if self.page == Page::Title && self.clock >= 900 {
                self.quick(true);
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
            Page::Title | Page::Mode => sdk::scene::show(None),
            Page::Battle => {
                let g = self.game.as_ref().context("Missing fight")?;
                camera = Some(self.view.battle(&self.data, self.picks, self.arena, g, aspect)?);
            }
            Page::Arena => {
                self.view.preview(&self.data, self.arena, None, 0, self.clock, [t * 0.004, 17., 0.])?;
            }
            Page::Select(side) => {
                let d = 5.98f32.max(7.8 / aspect);
                self.view.preview(
                    &self.data,
                    0,
                    Some(self.picks[side]),
                    0,
                    self.clock,
                    [1.84 + 0.28 * (t * 0.014).sin(), d, -0.16 * d * aspect.min(1.85)],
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
sdk::game!(App);

#[cfg(test)]
mod tests;
