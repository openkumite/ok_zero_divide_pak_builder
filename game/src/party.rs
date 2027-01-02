//! Matches of up to four, on this device or in a room. Only the setup is one's own: the choice of fighters and the
//! match itself are played from the pads that every computer has got, so all of them see the same.
use crate::{COUNT, Pick, STAGES, cycle, fight::GUARD, settings::Settings};
use kumite_sdk::{self as sdk, Input, Key, Room, button::*};
use serde::{Deserialize, Serialize};

/// What a room carries of a pad.
const CARRIED: u16 = 0x1ff | TARGET;
const CONFIRM: u16 = START | 4 | 8;
const PICKS: [Pick; 4] =
    [Pick { id: 0, costume: 0 }, Pick { id: 4, costume: 0 }, Pick { id: 1, costume: 0 }, Pick { id: 6, costume: 0 }];
const SAVE: &str = "multiplayer";
/// Ticks in which a second press of SELECT leaves a match in a room.
const LEAVE: u8 = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rule {
    Free,
    Teams,
    Duel,
}
impl Rule {
    const ALL: [Self; 3] = [Self::Free, Self::Teams, Self::Duel];
    pub fn label(self) -> &'static str {
        ["FREE FOR ALL", "2 VS 2", "1 VS 1"][self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Here,
    Host,
    Join,
}
impl Way {
    const ALL: [Self; 3] = [Self::Here, Self::Host, Self::Join];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Way,
    Rule,
    Fighters,
    Players,
    Arena,
    Code,
    Server,
    Play,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Setup,
    Waiting,
    Select,
    Battle,
}

/// What the host sends to the others.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Setup {
    pub rule: Rule,
    pub fighters: usize,
    pub humans: usize,
    pub arena: usize,
    pub goal: u8,
    pub seconds: u16,
    pub breaks: bool,
    pub skill: u8,
    pub seed: u32,
}
impl Setup {
    fn valid(&self) -> bool {
        let fighters = match self.rule {
            Rule::Free => 3..=4,
            Rule::Teams => 4..=4,
            Rule::Duel => 2..=2,
        };
        fighters.contains(&self.fighters)
            && (1..=self.fighters).contains(&self.humans)
            && self.arena < STAGES
            && (1..=5).contains(&self.goal)
            && self.seconds <= 90
            && self.skill <= 9
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    code: [u8; 5],
    server: [u8; 17],
    url: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum News {
    None,
    /// Everybody has chosen.
    Begin,
    /// Back to the title.
    Leave,
}

pub struct Party {
    pub phase: Phase,
    pub row: usize,
    pub way: Way,
    pub setup: Setup,
    pub code: [u8; 5],
    /// The server's address and its port, a digit each, unless a name was typed.
    server: [u8; 17],
    url: String,
    /// The digit being changed.
    pub digit: Option<usize>,
    pub picks: [Pick; 4],
    pub ready: [bool; 4],
    pub connected: u8,
    pub seat: usize,
    pub note: String,
    last: [u16; 4],
    /// Ticks without the others' pads, and those left for a second press of SELECT.
    pub stalled: u16,
    pub leaving: u8,
    /// Ticks in which the START that began the match does not pause it.
    fresh: u8,
}

/// A pad as a room carries it: the extra guard buttons are its first.
pub fn carried(pad: u16) -> u16 {
    (pad | u16::from(pad & GUARD != 0)) & CARRIED
}

impl Party {
    pub fn new() -> Self {
        let mut p = Self {
            phase: Phase::Setup,
            row: 0,
            way: Way::Here,
            setup: Setup {
                rule: Rule::Free,
                fighters: 4,
                humans: 1,
                arena: 0,
                goal: 2,
                seconds: 60,
                breaks: false,
                skill: 4,
                seed: 0,
            },
            code: [0; 5],
            server: [1, 2, 7, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 3, 5, 3, 6],
            url: String::new(),
            digit: None,
            picks: PICKS,
            ready: [false; 4],
            connected: 0,
            seat: 0,
            note: String::new(),
            last: [!0; 4],
            stalled: 0,
            leaving: 0,
            fresh: 0,
        };
        if let Some(s) = sdk::saved(SAVE).and_then(|s| serde_json::from_slice::<Saved>(&s).ok())
            && s.code.iter().chain(&s.server).all(|d| *d < 10)
        {
            (p.code, p.server, p.url) = (s.code, s.server, s.url);
        }
        p
    }
    pub fn online(&self) -> bool {
        self.way != Way::Here
    }
    pub fn rows(&self) -> &'static [Row] {
        match self.way {
            Way::Here => &[Row::Way, Row::Rule, Row::Fighters, Row::Players, Row::Arena, Row::Play],
            Way::Host => {
                &[Row::Way, Row::Rule, Row::Fighters, Row::Players, Row::Arena, Row::Code, Row::Server, Row::Play]
            }
            // The rest is the host's to say.
            Way::Join => &[Row::Way, Row::Players, Row::Code, Row::Server, Row::Play],
        }
    }
    pub fn code(&self) -> String {
        self.code.iter().map(|d| char::from(b'0' + d)).collect()
    }
    /// The address as it is shown, and where in it digit `n` is.
    pub fn server(&self) -> String {
        if !self.url.is_empty() {
            return self.url.clone();
        }
        let digits: Vec<_> = self.server.iter().map(|d| char::from(b'0' + d)).collect();
        let part = |a: usize, b: usize| digits[a..b].iter().collect::<String>();
        format!("{}.{}.{}.{}:{}", part(0, 3), part(3, 6), part(6, 9), part(9, 12), part(12, 17))
    }
    pub fn caret(&self) -> Option<usize> {
        match self.rows()[self.row] {
            Row::Code => self.digit,
            Row::Server if self.url.is_empty() => self.digit.map(|n| n + (n / 3).min(4)),
            _ => None,
        }
    }
    fn address(&self) -> Option<String> {
        if !self.url.is_empty() {
            let named = self.url.contains("://");
            return Some(if named { self.url.clone() } else { format!("ws://{}", self.url) });
        }
        let number = |d: &[u8]| d.iter().fold(0u32, |n, d| n * 10 + u32::from(*d));
        let (host, port) = self.server.split_at(12);
        let host: Vec<_> = host.chunks(3).map(number).collect();
        let port = number(port);
        let good = host.iter().all(|&n| n < 256) && (1..65536).contains(&port);
        good.then(|| format!("ws://{}.{}.{}.{}:{port}", host[0], host[1], host[2], host[3]))
    }
    fn keep(&self) {
        let saved = Saved { code: self.code, server: self.server, url: self.url.clone() };
        if let Ok(data) = serde_json::to_vec(&saved) {
            sdk::save(SAVE, &data);
        }
    }
    /// Back to the setup, out of a room.
    /// The page, from the title: for a room, or for who is here, with the mode to choose first.
    pub fn open(&mut self, online: bool) {
        self.close("");
        self.row = 0;
        if online != self.online() {
            while online != self.online() {
                self.change(1);
            }
            // (nobody waits for the people of a room here)
            self.setup.humans = self.seats().0;
        }
        self.row = usize::from(!online);
    }
    pub fn close(&mut self, note: &str) {
        if self.online() && self.phase != Phase::Setup {
            sdk::room_leave();
        }
        self.phase = Phase::Setup;
        self.note = note.into();
        self.edit(None);
        self.settle();
    }
    /// Nothing that is held now counts as a press.
    fn settle(&mut self) {
        self.last = [!0; 4];
        self.stalled = 0;
        self.leaving = 0;
    }
    fn edit(&mut self, digit: Option<usize>) {
        self.digit = digit;
        sdk::typing(digit.is_some() && self.rows()[self.row] == Row::Server);
    }
    pub fn select(&mut self) {
        self.phase = Phase::Select;
        self.ready = std::array::from_fn(|i| i >= self.setup.humans);
        self.settle();
        self.apart();
    }
    fn change(&mut self, by: isize) {
        let row = self.rows()[self.row];
        let s = &mut self.setup;
        match row {
            Row::Way => {
                self.way = Way::ALL[cycle(self.way as usize, by, 3)];
                if self.way == Way::Host {
                    let mut n = sdk::random();
                    for d in &mut self.code {
                        (*d, n) = ((n % 10) as u8, n / 10);
                    }
                }
            }
            Row::Rule => {
                s.rule = Rule::ALL[cycle(s.rule as usize, by, 3)];
                s.fighters = if s.rule == Rule::Duel { 2 } else { 4 };
            }
            Row::Fighters if s.rule == Rule::Free => s.fighters = 7 - s.fighters,
            Row::Players => {
                let (least, most) = self.seats();
                let s = &mut self.setup;
                s.humans = least + cycle(s.humans - least, by, most - least + 1);
            }
            Row::Arena => s.arena = cycle(s.arena, by, STAGES),
            _ => {}
        }
        let (least, most) = self.seats();
        self.setup.humans = self.setup.humans.clamp(least, most);
    }
    /// The fewest and the most people.
    fn seats(&self) -> (usize, usize) {
        match self.way {
            Way::Here => (1, self.setup.fighters),
            Way::Host => (2, self.setup.fighters),
            Way::Join => (2, 4),
        }
    }
    fn setting(&mut self, pressed: u16, input: &Input, options: &Settings) -> News {
        let row = self.rows()[self.row];
        let across = isize::from(pressed & RIGHT != 0) - isize::from(pressed & LEFT != 0);
        let down = isize::from(pressed & DOWN != 0) - isize::from(pressed & UP != 0);
        let back = input.keys.iter().any(|k| k.1 == Key::Back);
        if let Some(n) = self.digit {
            for c in input.text.chars().filter(|_| row == Row::Server) {
                if c == '\u{8}' {
                    self.url.pop();
                } else if c.is_ascii_graphic() && self.url.len() < 100 {
                    self.url.push(c);
                }
            }
            let digits = if row == Row::Code { &mut self.code[..] } else { &mut self.server[..] };
            if down != 0 {
                // Up counts up. A digit takes the place of a typed name.
                digits[n] = cycle(digits[n].into(), -down, 10) as u8;
                if row == Row::Server {
                    self.url.clear();
                }
            }
            let next = cycle(n, across, digits.len());
            let done = back || pressed & CONFIRM != 0 || input.keys.iter().any(|k| k.1 == Key::Start);
            self.edit((!done).then_some(next));
            return News::None;
        }
        if back {
            return News::Leave;
        }
        if down != 0 {
            self.row = cycle(self.row, down, self.rows().len());
        } else if across != 0 {
            self.change(across);
        } else if pressed & CONFIRM != 0 {
            match row {
                Row::Code | Row::Server => self.edit(Some(0)),
                Row::Play => return self.play(options),
                _ => self.change(1),
            }
        }
        News::None
    }
    fn play(&mut self, options: &Settings) -> News {
        self.note.clear();
        let s = &mut self.setup;
        (s.goal, s.seconds, s.breaks) = (options.goal, options.seconds, options.breaks);
        s.skill = [1, 4, 8][options.difficulty];
        s.seed = sdk::random() as u32;
        self.seat = 0;
        if !self.online() {
            self.select();
            return News::None;
        }
        let Some(address) = self.address() else {
            self.note = "THIS IS NO SERVER ADDRESS".into();
            return News::None;
        };
        self.keep();
        let setup = serde_json::to_string(&self.setup).unwrap_or_default();
        let people = self.setup.humans as u8;
        if sdk::room_open(self.way == Way::Host, &self.code(), Some(&address), people, &setup) {
            self.connected = 0;
            self.phase = Phase::Waiting;
        } else {
            self.note = "THE ROOM CANNOT BE OPENED".into();
        }
        News::None
    }
    fn choosing(&mut self, pressed: [u16; 4]) -> News {
        for (i, press) in pressed.into_iter().enumerate().take(self.setup.humans) {
            let on = |bits| press & bits != 0;
            // The computer's fighters are the first player's to change.
            if i == 0 && on(2) {
                for n in self.setup.humans..self.setup.fighters {
                    self.setup.seed = self.setup.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    self.picks[n] = Pick { id: (self.setup.seed >> 16) as usize % COUNT, costume: 0 };
                }
            }
            if self.ready[i] {
                self.ready[i] = !on(1);
                continue;
            }
            let p = &mut self.picks[i];
            if on(LEFT | RIGHT) {
                p.id = cycle(p.id, if on(LEFT) { -1 } else { 1 }, COUNT);
            }
            if on(UP | DOWN | 1) {
                p.costume ^= 1;
            }
            self.ready[i] = on(CONFIRM);
        }
        if pressed.iter().any(|p| *p != 0) {
            self.apart();
        }
        if self.ready[..self.setup.fighters].iter().all(|r| *r) {
            self.phase = Phase::Battle;
            self.settle();
            self.fresh = 15;
            return News::Begin;
        }
        News::None
    }
    /// The same fighter wears its other colour where it can.
    fn apart(&mut self) {
        for i in 1..self.setup.fighters {
            let taken = |p: Pick| self.picks[..i].contains(&p);
            let other = Pick { costume: self.picks[i].costume ^ 1, ..self.picks[i] };
            if taken(self.picks[i]) && !taken(other) {
                self.picks[i] = other;
            }
        }
    }
    /// The pads all have got, for this tick; `None` while there are none.
    fn shared(&mut self, own: [u16; 4], hash: u32) -> Option<[u16; 4]> {
        if !self.online() || self.phase == Phase::Setup {
            return Some(own);
        }
        match sdk::room() {
            Room::Failed(why) => {
                self.close(&why.to_ascii_uppercase());
                None
            }
            Room::Waiting { connected } => {
                self.connected = connected;
                None
            }
            Room::Playing { seat, setup } if self.phase == Phase::Waiting => {
                match serde_json::from_str::<Setup>(&setup) {
                    Ok(s) if s.valid() && usize::from(seat) < s.humans => {
                        self.setup = s;
                        self.seat = seat.into();
                        self.picks = PICKS;
                        self.select();
                    }
                    _ => self.close("THE HOST'S MATCH IS NOT VALID"),
                }
                None
            }
            Room::Playing { .. } => {
                let pads = sdk::room_advance(own[0], hash);
                self.stalled = if pads.is_some() { 0 } else { self.stalled.saturating_add(1) };
                pads
            }
        }
    }
    /// The state all must have alike, `fight` being the match's.
    fn hash(&self, fight: Option<u32>) -> u32 {
        let picks = self.picks.iter().zip(&self.ready).fold(self.setup.seed, |h, (p, r)| {
            (h ^ (p.id * 4 + p.costume * 2 + usize::from(*r)) as u32).wrapping_mul(16777619)
        });
        picks ^ self.phase as u32 ^ fight.unwrap_or(0)
    }
    /// A tick of the pages before the match.
    pub fn tick(&mut self, input: &Input, options: &Settings) -> News {
        let own = input.pads.map(|p| carried(options.buttons(p)));
        if self.phase != Phase::Setup && input.keys.iter().any(|k| k.1 == Key::Back) {
            self.close("");
            return News::None;
        }
        let Some(pads) = self.shared(own, self.hash(None)) else { return News::None };
        let pressed = std::array::from_fn(|i| pads[i] & !self.last[i]);
        self.last = pads;
        match self.phase {
            Phase::Setup => self.setting(pressed[0], input, options),
            Phase::Select => self.choosing(pressed),
            Phase::Waiting | Phase::Battle => News::None,
        }
    }
    /// What the match gets in a tick, or nothing while the others' pads are on their way. In a room nobody can stop it:
    /// SELECT twice leaves. `fight`: its state, and whether it is over.
    pub fn match_input(&mut self, input: &Input, options: &Settings, fight: (u32, bool)) -> Option<Input> {
        if !self.online() {
            let mut input = input.clone();
            if self.fresh > 0 {
                self.fresh -= 1;
                input.keys.clear();
            }
            return Some(input);
        }
        self.leaving = self.leaving.saturating_sub(1);
        if input.keys.iter().any(|k| k.1 == Key::Back) {
            if self.leaving > 0 {
                self.close("");
                return None;
            }
            self.leaving = LEAVE;
        }
        let own = input.pads.map(|p| carried(options.buttons(p)));
        let pads = self.shared(own, self.hash(Some(fight.0)))?;
        let start = (0..4).any(|i| pads[i] & !self.last[i] & START != 0);
        self.last = pads;
        let keys = if start && fight.1 { vec![(0, Key::Start)] } else { vec![] };
        Some(Input { pads, keys, ..Default::default() })
    }
}
