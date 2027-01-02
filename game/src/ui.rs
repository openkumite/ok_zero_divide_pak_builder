//! The disc's screens are 512 x 240 in the middle of the display, at 4:3. What it did not have uses a 960 x 540 area.
use crate::{
    Divide, NAMES, Page,
    ending::{self, Show},
    fight::{self, Fight, Mode, Phase, Response, Snapshot},
    party::{self, Party, Rule, Way},
    player::{FULL, Ledge},
    rules::Rules,
};
use glam::{Vec2, Vec3};
use kumite_sdk::{Align, Draw, Mix, Row, scene::Scene};

type Color = [u8; 4];
const WHITE: Color = [241, 249, 255, 255];
const GOLD: Color = [255, 194, 70, 255];
const CYAN: Color = [88, 222, 255, 255];
const NAVY: Color = [6, 17, 34, 243];
const FAINT: Color = [151, 185, 206, 255];
const DARK: Color = [4, 11, 22, 255];
/// The pictures' numbers; `open` loads them.
/// The ticks of the title's opening, and when its quarters have met.
pub const OPENING: u32 = JOINED + 27;
const JOINED: u32 = 114;
pub mod picture {
    /// The title's three pictures in negative, then overexposed.
    pub const NEGATIVE: u32 = 60;
    pub const BLUE: u32 = 5;
    pub const WIDE: u32 = 6;
    pub const SET: u32 = 7;
    pub const DRAW: u32 = 8;
    pub const RED: u32 = 9;
    pub const WINNER: u32 = 39;
    pub const OVER: u32 = 183;
    pub const MARKS: u32 = 184;
    pub const FAINT: u32 = 185;
    pub const GREEN: u32 = 40;
    pub const RUST: u32 = 41;
    pub const PLAIN: u32 = 42;
    pub const GOLD: u32 = 43;
    pub const WIDE_RED: u32 = 44;
    pub const WIDE_GREEN: u32 = 45;
    pub const WIDE_GOLD: u32 = 46;
    pub const KO: u32 = 47;
    pub const SILVER: u32 = 48;
    pub const STONE: u32 = 49;
    /// The state of each of two fighters.
    pub const UNITS: u32 = 52;
    /// One white dot, as a picture and to take light off what is below.
    pub const WHITE: u32 = 56;
    /// What the name page's cursors add, then their frames and their words.
    pub const CURSORS: u32 = 57;
    pub const CAPTIONS: u32 = 51;
    pub const HEADER: u32 = 180;
    pub const WIDE_BLUE: u32 = 181;
    pub const WIDE_LIT: u32 = 182;
    /// Of the endings: the texts, the picture's parts, the noise and the cards.
    pub const STORY: u32 = 100;
    pub const SCENE: u32 = 130;
    pub const CARDS: u32 = 140;
    /// The circuit behind the map's fighters: its light runs outwards in 14 steps.
    pub const BOARD: u32 = 150;
    /// The two bosses' colors of the page with the crests.
    pub const CRESTS: u32 = 170;
    pub const SHADES: u32 = 54;
}
use picture as pic;
/// Under a table's captions.
const LINE: Color = [206, 0, 0, 255];
/// The four players'.
const SEATS: [Color; 4] = [CYAN, GOLD, [131, 240, 122, 255], [255, 138, 196, 255]];

struct Canvas {
    scale: f32,
    x: f32,
    y: f32,
    /// The disc's picture: where it starts and how large one of its dots is.
    corner: [f32; 2],
    dot: [f32; 2],
    list: Vec<Draw>,
}
/// What is not chosen.
const DIM: Color = [74, 74, 84, 255];
const FULL_TINT: Color = [255; 4];

impl Canvas {
    fn spot(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let ([cx, cy], [dx, dy]) = (self.corner, self.dot);
        [cx + x * dx, cy + y * dy, w * dx, h * dy]
    }
    /// The whole display in the disc's dots.
    fn whole(&self) -> [f32; 4] {
        let [x, y, w, h] = self.screen();
        let ([cx, cy], [dx, dy]) = (self.corner, self.dot);
        let [left, top] = [self.x + x * self.scale, self.y + y * self.scale];
        [(left - cx) / dx, (top - cy) / dy, w * self.scale / dx, h * self.scale / dy]
    }
    fn fill(&mut self, at: [f32; 4], color: Color) {
        self.list.push(Draw::Rect { at: self.spot(at), round: 0., color });
    }
    fn piece(&mut self, texture: u32, src: [f32; 4], at: [f32; 4], tint: Color) {
        self.list.push(Draw::Image { texture, at: self.spot(at), from: src.map(|v| v / 256.), tint });
    }
    fn frame(&mut self, [x, y, w, h]: [f32; 4], color: Color) {
        for side in [[x, y, w, 1.], [x, y + h - 1., w, 1.], [x, y, 1., h], [x + w - 1., y, 1., h]] {
            self.fill(side, color);
        }
    }
    /// The font of 8 x 16.
    fn font(&mut self, texture: u32, x: f32, y: f32, text: &str, tint: Color) {
        self.low(texture, x, y, 16., text, tint);
    }
    /// The same, `h` high.
    fn low(&mut self, texture: u32, x: f32, y: f32, h: f32, text: &str, tint: Color) {
        for (i, b) in text.bytes().enumerate().filter(|(_, b)| (33..=95).contains(b)) {
            let src = [f32::from(b % 32) * 8., f32::from(b / 32) * 16., 8., 16.];
            self.piece(texture, src, [x + i as f32 * 8., y, 8., h], tint);
        }
    }
    /// The font of 16 x 16.
    fn big(&mut self, texture: u32, x: f32, y: f32, text: &str, tint: Color) {
        for (i, b) in text.bytes().enumerate().filter(|(_, b)| (33..=95).contains(b)) {
            let src = [f32::from(b % 16) * 16., f32::from(b / 16 - 2) * 16., 16., 16.];
            self.piece(texture, src, [x + i as f32 * 16., y, 16., 16.], tint);
        }
    }
    /// The font of 8 x 8, its letters `step` apart.
    fn small(&mut self, texture: u32, x: f32, y: f32, text: &str, step: f32, tint: Color) {
        for (i, b) in text.bytes().enumerate().filter(|(_, b)| (33..=95).contains(b)) {
            let src = [f32::from(b % 32) * 8., 40. + f32::from(b / 32) * 8., 8., 8.];
            self.piece(texture, src, [x + i as f32 * step, y, 8., 8.], tint);
        }
    }
    fn emblem(&mut self, id: usize, x: f32, y: f32, alpha: u8) {
        let cell = [0, 1, 2, 3, 4, 7, 6, 5, 8, 9, 10][id];
        let texture = [30, 31, 32, 33, 34, 35, 36, 37, pic::CRESTS, pic::CRESTS + 1, 38][id];
        let src = [40. * (cell % 6) as f32, 64. + 24. * (cell / 6) as f32, 40., 24.];
        self.piece(texture, src, [x - 20., y - 12., 40., 24.], [255, 255, 255, alpha]);
    }
    /// A grey box of choices.
    fn menu(&mut self, items: &[&str], chosen: usize) {
        let h = 13. + 16. * items.len() as f32;
        let wide = items.iter().map(|t| t.len()).max().unwrap_or(0) as f32 * 16. + 27.;
        let (x, y) = (252. - wide * 0.5, 97.);
        self.fill([x, y, wide, h], [112, 112, 112, 255]);
        self.fill([x + 2., y + 2., wide - 2., h - 2.], [56, 56, 56, 255]);
        self.fill([x + 4., y + 4., wide - 8., h - 8.], [0, 0, 0, 255]);
        for (i, text) in items.iter().enumerate() {
            let tint = if i == chosen { FULL_TINT } else { [112, 112, 112, 255] };
            self.big(pic::WIDE, 252. - 8. * text.len() as f32, y + 6.5 + 16. * i as f32, text, tint);
        }
    }
    /// The choices of a pause: the same letters, half as wide.
    fn pause(&mut self, items: &[&str], chosen: usize, lit: bool) {
        let wide = items.iter().map(|t| t.len()).max().unwrap_or(0) as f32 * 9. + 19.;
        self.fill([256. - wide * 0.5, 81., wide, 4. + 16. * items.len() as f32], [0, 0, 0, 255]);
        let title = lit.then_some((pic::WIDE_GOLD, 64., "PAUSE", FULL_TINT));
        let rows = items.iter().enumerate().map(|(i, text)| {
            (pic::WIDE, 84. + 16. * i as f32, *text, if i == chosen { FULL_TINT } else { [112, 112, 112, 255] })
        });
        for (font, y, text, tint) in title.into_iter().chain(rows) {
            for (i, b) in text.bytes().enumerate().filter(|(_, b)| (33..=95).contains(b)) {
                let src = [f32::from(b % 16) * 16., f32::from(b / 16 - 2) * 16., 16., 16.];
                self.piece(font, src, [256.5 - 4.5 * text.len() as f32 + 9. * i as f32, y, 8., 16.], tint);
            }
        }
    }
    fn at(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        [self.x + x * self.scale, self.y + y * self.scale, w * self.scale, h * self.scale]
    }
    fn rect(&mut self, at: [f32; 4], color: Color) {
        self.list.push(Draw::Rect { at: self.at(at), round: 0., color });
    }
    fn image(&mut self, texture: u32, at: [f32; 4]) {
        self.list.push(Draw::Image { texture, at: self.at(at), from: [0., 0., 1., 1.], tint: [255; 4] });
    }
    fn text(&mut self, x: f32, y: f32, size: f32, text: impl Into<String>, color: Color, align: Align) {
        let at = [self.x + x * self.scale, self.y + y * self.scale];
        self.list.push(Draw::Text {
            text: text.into(),
            at,
            size: size * self.scale,
            align,
            row: Row::Middle,
            mono: true,
            color,
        });
    }
    fn center(&mut self, y: f32, size: f32, text: impl Into<String>, color: Color) {
        self.text(480., y, size, text, color, Align::Center);
    }
    fn ribbon(&mut self, at: [f32; 4], skew: f32, color: Color) {
        let [x, y, w, h] = self.at(at);
        let d = skew * self.scale;
        self.list.push(Draw::Polygon { corners: vec![[x + d, y], [x + w + d, y], [x + w, y + h], [x, y + h]], color });
    }
    /// One line, or two of a smaller size: a long one would run under the on-screen pad.
    fn footer(&mut self, text: impl Into<String>) {
        let [x, _, w, h] = self.screen();
        self.rect([x, 220. + h * 0.5, w, 50.], NAVY);
        self.rect([x, 220. + h * 0.5, w, 1.], CYAN);
        let text = text.into();
        match text.split_once('\n') {
            Some((top, bottom)) => {
                self.center(234. + h * 0.5, 14., top, WHITE);
                self.center(256. + h * 0.5, 14., bottom, WHITE);
            }
            None => self.center(245. + h * 0.5, 16., text, WHITE),
        }
    }
    fn screen(&self) -> [f32; 4] {
        let (dx, dy) = (self.x / self.scale, self.y / self.scale);
        [-dx, -dy, 960. + 2. * dx, 540. + 2. * dy]
    }
    fn header(&mut self, left: &str, right: impl Into<String>) {
        let [x, y, w, _] = self.screen();
        self.rect([x, y, w, 65.], NAVY);
        self.rect([x, y + 64., w, 2.], CYAN);
        self.text(30., y + 33., 25., left, WHITE, Align::Left);
        self.text(930., y + 33., 18., right, GOLD, Align::Right);
    }
    fn sprite(&mut self, texture: u32, src: [f32; 4], dest: [f32; 4], tint: Color) {
        self.list.push(Draw::Image { texture, at: self.at(dest), from: src.map(|v| v / 256.), tint });
    }
    // Both font pages use ASCII order. The system font is twice as wide.
    fn letters(&mut self, x: f32, y: f32, text: &str, size: [f32; 2], wide: bool, tint: Color) {
        let [w, h] = size;
        let cell = if wide { 16. } else { 8. };
        let start = x - text.len() as f32 * w * 0.5;
        for (i, b) in text.bytes().enumerate() {
            if !(33..=95).contains(&b) {
                continue;
            }
            let (n, cols) = if wide { (b - 32, 16) } else { (b, 32) };
            self.sprite(
                if wide { 6 } else { 5 },
                [f32::from(n % cols) * cell, f32::from(n / cols) * 16., cell, 16.],
                [start + i as f32 * w, y - h * 0.5, w, h],
                tint,
            );
        }
    }
    fn board(&mut self) {
        self.rect(self.screen(), [0, 0, 0, 255]);
        self.piece(2, [0., 0., 256., 256.], self.whole(), [95, 95, 95, 255]);
    }
    /// The title comes over a screen of digits in four quarters, as its own grey negative, and lights up.
    fn opening(&mut self, t: u32) {
        let [sx, sy, sw, sh] = self.whole();
        self.rect(self.screen(), [0, 0, 0, 255]);
        if t >= JOINED + 25 {
            return;
        }
        let light = (t as f32 / 72.).min(1.);
        let mut seed = t;
        for row in 0..18 {
            for col in (sx / 14.).floor() as i32..((sx + sw) / 14.).ceil() as i32 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let color = if seed >> 16 & 31 == 0 { [90., 255., 150.] } else { [45., 112., 66.] };
                let [r, g, b] = color.map(|c| (c * light) as u8);
                let digit = (seed >> 22) % 10;
                self.small(pic::PLAIN, 5. + 14. * col as f32, 14. * row as f32, &digit.to_string(), 8., [r, g, b, 255]);
            }
        }
        if t < JOINED - 42 {
            return;
        }
        let apart = if t < JOINED { 100. * 0.5f32.powf((t + 45 - JOINED) as f32 / 8.3) } else { 0. };
        // The last set is overexposed.
        let (set, grey) = match t.saturating_sub(JOINED) {
            n @ 0..=8 => (pic::NEGATIVE, 56 + 16 * n as u8),
            _ => (pic::NEGATIVE + 3, 255),
        };
        for (x, left, right) in [(-apart, sx, 256.), (apart, 256., sx + sw)] {
            for (y, top, bottom) in [(-apart, sy, 120.), (apart, 120., sy + sh)] {
                for (n, src, at) in [
                    (0, [0., 0., 256., 256.], [sx, sy, sw, sh]),
                    (1, [0., 0., 256., 256.], [128., 0., 256., 176.]),
                    (2, [0., 224., 181., 16.], [166., 160., 181., 16.]),
                ] {
                    let (x0, x1) = (at[0].max(left), (at[0] + at[2]).min(right));
                    let (y0, y1) = (at[1].max(top), (at[1] + at[3]).min(bottom));
                    let (u, v) = (src[2] / at[2], src[3] / at[3]);
                    let part = [src[0] + (x0 - at[0]) * u, src[1] + (y0 - at[1]) * v, (x1 - x0) * u, (y1 - y0) * v];
                    self.piece(set + n, part, [x0 + x, y0 + y, x1 - x0, y1 - y0], [grey, grey, grey, 255]);
                }
            }
        }
    }
    fn title(&mut self, g: &Divide) {
        if g.opening < OPENING {
            self.opening(g.opening);
            return;
        }
        self.board();
        self.piece(1, [0., 0., 256., 256.], [128., 0., 256., 176.], FULL_TINT);
        self.piece(38, [0., 224., 181., 16.], [166., 160., 181., 16.], FULL_TINT);
        for (i, item) in crate::FRONT.iter().enumerate() {
            let tint = if g.front == i { FULL_TINT } else { DIM };
            // (five have to fit where the disc has three)
            self.low(pic::BLUE, 228., 173. + 13. * i as f32, 14., item, tint);
        }
    }
    fn options(&mut self, g: &Divide) {
        self.board();
        self.piece(4, [0., 0., 256., 24.], [129., 16., 256., 24.], FULL_TINT);
        for (i, name) in crate::settings::ITEMS.iter().enumerate() {
            let y = 45. + 15. * i as f32;
            let tint = if g.option == i { FULL_TINT } else { DIM };
            self.font(pic::BLUE, 252. - 8. * name.len() as f32, y, name, tint);
            let (items, chosen): (&[&str], _) = match i {
                crate::settings::RECORD => (&["TIME", "SCORE", "UNIT"], g.shown),
                crate::settings::EXTRA => (&crate::EXTRAS, g.extra),
                _ => {
                    self.font(pic::BLUE, 260., y, &g.options.value(i), tint);
                    continue;
                }
            };
            let mut x = 260.;
            for (n, item) in items.iter().enumerate() {
                self.font(pic::BLUE, x, y, item, if g.option == i && n == chosen { FULL_TINT } else { DIM });
                x += 8. * (item.len() + 1) as f32;
            }
        }
        self.font(pic::RUST, 16., 213., &format!("BEST TIME {}", seconds(g.saved.time)), FULL_TINT);
        self.small(pic::PLAIN, 196., 220., "@:ENTER  [:EXIT", 7., FULL_TINT);
        self.font(pic::GREEN, 388., 196., &format!("SAVE COUNT {:03}", g.saved.count % 1000), FULL_TINT);
        let t = g.saved.played;
        let text = format!("PLAY TIME {:03}:{:02}'{:02}", t / 3600 % 1000, t / 60 % 60, t % 60);
        self.font(pic::GREEN, 348., 213., &text, FULL_TINT);
    }
    /// A small box with a no and a yes.
    fn doubt(&mut self, [x, y]: [f32; 2], answer: usize) {
        self.fill([x, y, 65., 41.], [206, 206, 206, 255]);
        self.fill([x + 1., y + 1., 63., 39.], [0, 0, 0, 255]);
        for (i, text) in ["NO", "YES"].into_iter().enumerate() {
            let tint = if i == answer { FULL_TINT } else { [112, 112, 112, 255] };
            self.big(pic::WIDE, x + 9., y + 4. + 18. * i as f32, text, tint);
        }
    }
    /// A challenger comes, and chooses in a small window on their side.
    fn join(&mut self, g: &Divide, n: u32) {
        if n < crate::COMES {
            if (n / 8).is_multiple_of(2) {
                self.big(pic::WIDE, 88., 101., "NEW CHALLENGER COMES!", FULL_TINT);
            }
            return;
        }
        let x = [94., 311.][1 - g.seat];
        if n / 16 % 2 == 1 {
            self.small(pic::PLAIN, x + 4., 86., "PLAYER SELECT", 8., FULL_TINT);
        }
        self.fill([x, 97., 107., 86.], [112, 112, 112, 255]);
        self.fill([x + 2., 99., 105., 84.], [56, 56, 56, 255]);
        self.fill([x + 5., 101., 97., 79.], [0, 0, 0, 255]);
        self.piece(11 + g.rival.id as u32, [0., 0., 256., 256.], [x + 5., 100., 96., 80.], FULL_TINT);
        self.small(pic::BLUE, x + 8., 102., NAMES[g.rival.id], 8., FULL_TINT);
    }
    /// The kept rounds and what can be done with them.
    fn reels(&mut self, s: &crate::reel::Shelf) {
        self.heading(4, 0., "");
        for (i, (name, y)) in crate::reel::ROWS.into_iter().enumerate() {
            let tint = if s.row == i && s.at.is_none() { FULL_TINT } else { DIM };
            let value = match i {
                3 => crate::reel::VIEWS[s.view],
                4 => ["OFF", "ON"][usize::from(s.keep)],
                _ => "",
            };
            self.font(pic::BLUE, 64., y, &format!("{name} {value}"), tint);
        }
        if s.reels.is_empty() {
            self.small(pic::PLAIN, 342., 48., "NO REPLAY DATA", 7., FULL_TINT);
        }
        for (i, r) in s.reels.iter().enumerate() {
            let y = 48. + 11. * i as f32;
            let at = s.at == Some(i);
            if at {
                self.fill([252., y - 2., 225., 12.], LINE);
                self.fill([253., y - 1., 223., 10.], [0, 0, 0, 255]);
            }
            let (font, tint) = match (s.marks[i], at) {
                (true, true) => (pic::BLUE, FULL_TINT),
                (true, false) => (pic::BLUE, [140, 140, 140, 255]),
                (false, true) => (pic::PLAIN, FULL_TINT),
                (false, false) => (pic::PLAIN, DIM),
            };
            let [a, b] = r.picks.map(|p| NAMES[p.id]);
            let key = if r.locked { "\\" } else { "" };
            let text = format!("{key:<2}#{i:02} {a:<7}VS {b:<7}STAGE {:02}", r.arena);
            self.small(font, 256., y, &text, 7., tint);
        }
        self.small(pic::PLAIN, 132., 220., "@:ENTER  [:EXIT  ^:REPLAY START", 7., FULL_TINT);
        if let Some(answer) = s.ask {
            let (name, y) = crate::reel::ROWS[s.row];
            let y = (y - 22.).min(166.);
            self.small(pic::BLUE, 165., y, name, 7., FULL_TINT);
            self.doubt([164., y + 10.], answer);
        }
    }
    /// What lies over a round that is watched.
    fn show(&mut self, show: &crate::reel::Show, f: &Fight, blink: bool) {
        if show.alone {
            if blink {
                self.big(pic::WIDE, 208., 56., "REPLAY", FULL_TINT);
            }
            return;
        }
        let text = format!("REPLAY #{:02} {:02}/{:02}", show.reels[show.n].0, show.n + 1, show.reels.len());
        self.fill([12., 214., 376., 12.], [0, 0, 0, 255]);
        self.small(pic::GREEN, 16., 216., &format!("{text}  @:SKIP [:EXIT $:SLOW ^:PAUSE"), 8., FULL_TINT);
        if f.mode != Mode::Versus {
            self.small(pic::GREEN, 468., 65., "COM", 8., FULL_TINT);
        }
    }
    /// A page of the records under its heading, the sheet's `row`th.
    fn heading(&mut self, row: usize, x: f32, under: &str) {
        self.board();
        self.piece(4, [0., 24. * row as f32, 256., 24.], [129., 16., 256., 24.], FULL_TINT);
        self.small(pic::PLAIN, x, 40., under, 8., FULL_TINT);
    }
    /// The captions of a table: each one's column and row on the disc's sheet, and its place.
    fn captions(&mut self, y: f32, all: &[(f32, f32, f32)]) {
        for &(column, row, x) in all {
            self.piece(pic::CAPTIONS, [40. * column, 16. * row, 40., 16.], [x, y, 40., 16.], FULL_TINT);
        }
    }
    /// The best of the tower, eight to a page.
    fn ranking(&mut self, g: &Divide, page: usize) {
        self.heading(1 + g.shown, 185., "MATCH POINT 2 ONLY");
        self.captions(
            51.,
            &[(0., 0., 16.), (0., 1. + g.shown as f32, 65.), (0., 3., 208.), (0., 4., 353.), (0., 5., 433.)],
        );
        self.fill([16., 64., 481., 1.], LINE);
        for (i, r) in g.saved.ranks[g.shown].iter().enumerate().skip(8 * page).take(8) {
            let y = 66. + 18. * (i % 8) as f32;
            let value = if g.shown == 0 { clock(r.value) } else { r.value.to_string() };
            self.big(pic::WIDE, 16., y, &format!("{:>2}", i + 1), [223, 223, 223, 255]);
            self.big(pic::WIDE, 192. - 16. * value.len() as f32, y, &value, [223, 223, 223, 255]);
            self.big(pic::WIDE, 208., y, &r.name, [223, 223, 223, 255]);
            self.font(pic::BLUE, 352., y, NAMES[r.unit], [223, 223, 223, 255]);
            self.font(pic::BLUE, 432., y, crate::settings::LEVELS[r.level], [223, 223, 223, 255]);
        }
        self.small(pic::PLAIN, 196., 220., "@:NEXT   [:EXIT", 7., FULL_TINT);
    }
    fn units(&mut self, g: &Divide, page: usize) {
        if page == 0 {
            self.heading(5, 0., "");
            for (i, name) in NAMES.iter().enumerate().take(g.recorded()) {
                let at = [208. + 128. * (i / 8) as f32, 64. + 16. * (i % 8) as f32];
                let (font, tint) = if g.unit == i { (pic::WIDE_LIT, FULL_TINT) } else { (pic::WIDE_GOLD, DIM) };
                self.big(font, at[0], at[1], name, tint);
            }
            self.small(pic::PLAIN, 196., 220., "@:ENTER  [:EXIT", 7., FULL_TINT);
            return;
        }
        self.heading(5, 208., "V.S. PLAY ONLY");
        let (unit, at) = (&g.saved.units[g.unit], [33., 40., 96., 80.]);
        self.piece(pic::BOARD + g.clock / 3 % 14, [0., 0., 256., 256.], at, [107, 107, 107, 255]);
        self.piece(11 + g.unit as u32, [0., 0., 256., 256.], at, FULL_TINT);
        self.big(pic::WIDE_GREEN, 160., 56., NAMES[g.unit], FULL_TINT);
        for (i, (text, n)) in
            [("TOTAL USE COUNT", unit.used), ("MAX BEAT COUNT", unit.beats[1])].into_iter().enumerate()
        {
            let y = 80. + 16. * i as f32;
            for (i, b) in format!("{text:<16}...").chars().enumerate() {
                self.font(pic::BLUE, 160. + 9. * i as f32, y, b.encode_utf8(&mut [0; 4]), FULL_TINT);
            }
            self.font(pic::BLUE, 340., y, &format!("{n:>5}"), FULL_TINT);
        }
        for side in [0., 248.] {
            self.captions(
                122.,
                &[(0., 3., 16. + side), (1., 0., 131. + side), (1., 1., 175. + side), (1., 2., 217. + side)],
            );
            self.fill([16. + side, 134., 233., 1.], LINE);
        }
        for (i, name) in NAMES.iter().enumerate().take(g.recorded()) {
            let (x, y) = (16. + 248. * (i % 2) as f32, 136. + 16. * (i / 2) as f32);
            self.big(pic::WIDE_BLUE, x, y, name, FULL_TINT);
            for (n, count) in unit.against[i].into_iter().enumerate() {
                self.font(pic::BLUE, x + 106. + 45. * n as f32, y, &format!("{count:>4}"), FULL_TINT);
            }
        }
        self.small(pic::PLAIN, 336., 224., "PRESS BUTTON TO EXIT", 8., FULL_TINT);
    }
    /// The page for the name. Its ring and its floor are behind this.
    fn names(&mut self, g: &Divide) {
        for (i, b) in "INPUT YOUR NAME".bytes().enumerate().filter(|(_, b)| *b != b' ') {
            let n = b - b'A' + 2;
            let src = [f32::from(n % 8) * 32., 128. + f32::from(n / 8) * 32., 32., 32.];
            self.piece(pic::HEADER, src, [16. + 32. * i as f32, 16., 32., 32.], FULL_TINT);
        }
        let values = [g.arcade_time, g.arcade_score];
        for (i, place) in g.saved.places(values).into_iter().enumerate() {
            let (y, n) = (64. + 20. * i as f32, place.map(|n| n + 1));
            let value = if i == 0 { clock(values[0]) } else { values[1].to_string() };
            self.big(pic::WIDE, 104., y, ["TIME", "SCORE"][i], FULL_TINT);
            self.big(pic::WIDE, 328. - 16. * value.len() as f32, y, &value, FULL_TINT);
            if let Some(n) = n {
                let end = ["TH", "ST", "ND", "RD"][if n < 4 { n } else { 0 }];
                self.big(pic::WIDE, 344., y, &format!("{n:>2}{end}"), FULL_TINT);
            }
        }
        let glow = crate::names::glow(g.clock) as u8;
        let tints = [
            FULL_TINT,
            [0, 156 - 9 * glow, 33 - (8 * glow).min(33), 255],
            [140 + 10 * glow, 198 - 5 * glow, 99 - 6 * glow, 255],
        ];
        let word = (g.names.name.len() < crate::names::LONGEST).then_some(64. + 48.4 * g.names.name.len() as f32);
        for (n, tint) in tints.into_iter().enumerate() {
            let texture = pic::CURSORS + n as u32;
            for (src, at) in [([0., 0., 80., 48.], Some([216., 184.])), ([80., 0., 40., 36.], word.map(|x| [x, 120.]))]
            {
                let Some([x, y]) = at else { continue };
                let (at, from) = (self.spot([x, y, src[2], src[3]]), src.map(|v| v / 256.));
                self.list.push(if n == 0 {
                    Draw::Light { texture, at, from, tint: [255; 3] }
                } else {
                    Draw::Image { texture, at, from, tint }
                });
            }
        }
    }
    /// The circuit runs on past the disc's picture.
    fn circuit(&mut self, [x, y, w, h]: [f32; 4]) {
        self.fill([x, y, w, h], [0, 0, 0, 255]);
        let (right, bottom) = (x + w, y + h);
        let mut top = (y / 256.).floor() * 256.;
        while top < bottom {
            let mut left = (x / 256.).floor() * 256.;
            while left < right {
                let (x0, y0) = (left.max(x), top.max(y));
                let (w, h) = ((left + 256.).min(right) - x0, (top + 256.).min(bottom) - y0);
                self.piece(3, [x0 - left, y0 - top, w, h], [x0, y0, w, h], FULL_TINT);
                left += 256.;
            }
            top += 256.;
        }
    }
    fn select(&mut self, g: &Divide, side: usize) {
        let duel = g.page == Page::Duel;
        let windows = if duel { 2 } else { 1 };
        // The windows cut through the circuit to the live models.
        let [sx, sy, sw, sh] = self.whole();
        let end = if duel { 308. } else { sx + sw };
        self.circuit([sx, sy, sw, 40. - sy]);
        self.circuit([sx, 155., sw, sh + sy - 155.]);
        self.circuit([sx, 40., 28. - sx, 115.]);
        self.circuit([204., 40., end - 204., 115.]);
        if duel {
            self.circuit([484., 40., sw + sx - 484., 115.]);
        }
        self.big(pic::WIDE, 152., 16., "PLAYER SELECT", FULL_TINT);
        for i in 0..windows {
            let player = if duel { i } else { side };
            let (x, p) = (28. + 280. * i as f32, g.picks[player]);
            self.frame([x, 40., 176., 115.], [190, 190, 190, 255]);
            self.frame([x + 1., 41., 174., 113.], [120, 120, 120, 255]);
            let (font, tag) = if player == 0 { (pic::WIDE, "1P") } else { (pic::WIDE_RED, "2P") };
            self.big(font, if i == 0 { 32. } else { 452. }, 24., tag, FULL_TINT);
            self.big(pic::WIDE_GREEN, x + 4., 42., NAMES[p.id], FULL_TINT);
            if p.costume == 1 {
                self.small(pic::PLAIN, x + 108., 144., "2P COLOR", 8., FULL_TINT);
            }
        }
        if duel {
            for (n, src) in [[224., 192.], [128., 192.]].into_iter().enumerate() {
                let at = [224. + 32. * n as f32, 80., 32., 32.];
                self.piece(pic::SILVER, [src[0], src[1], 32., 32.], at, FULL_TINT);
            }
        }
        // The choices leave, then the data of the chosen come.
        let gone = (g.chosen as f32 / 30.).min(1.);
        if gone == 1. {
            for (i, pick) in g.picks.iter().enumerate().take(windows) {
                let x = 24. + 280. * i as f32;
                self.fill([x, 168., 185., 45.], [32, 32, 32, 128]);
                self.frame([x, 168., 185., 45.], if i == 0 { [0, 0, 130, 255] } else { [130, 0, 0, 255] });
                let [kind, main, second, units] = crate::DATA[pick.id];
                let lines = [(5., "TYPE:", kind), (5., "MAIN:", main), (6., "SUB:", second), (4., "N.O.U:", units)];
                for (n, (indent, name, value)) in lines.into_iter().enumerate() {
                    let at = [x + 8. + 7. * indent, 172. + 8. * n as f32];
                    self.small(pic::GREEN, at[0], at[1], &format!("{name}{value}"), 7., FULL_TINT);
                }
            }
            return;
        }
        if g.chosen > 0 {
            // Nothing is counted any more.
        } else if duel || g.arcade() {
            let left = crate::SELECT_TICKS.saturating_sub(g.clock);
            self.big(pic::WIDE, 232., 127., &format!("{:02}", left / 60), FULL_TINT);
            self.small(pic::PLAIN, 265., 135., &format!("{:02}", left % 60 * 100 / 60), 7., FULL_TINT);
        } else {
            self.font(pic::BLUE, 262., 88., g.label(), FULL_TINT);
        }
        let count = g.roster();
        let pitch = 480. / count as f32;
        let size = (1. - gone) * (g.entered as f32 / 42.).min(1.);
        for i in 0..count {
            let w = (pitch - 4.) * size;
            let (x, h) = (16. + pitch * i as f32 + (pitch - 4. - w) * 0.5, 46. * size);
            let y = 183. - h * 0.5;
            self.piece(pic::STONE, [0., 0., 128., 128.], [x, y, w, h], [150, 150, 150, 255]);
            self.piece(11 + i as u32, [0., 0., 256., 256.], [x, y, w, h], FULL_TINT);
            let (a, b) = (g.picks[if duel { 0 } else { side }].id == i, duel && g.picks[1].id == i);
            let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|[x, y]| self.spot([x, y, 0., 0.]));
            // The edge goes to yellow and back.
            let glow = ((g.clock % 48) as i32 - 24).unsigned_abs() as u8 * 8;
            let marks = [
                (a, 2, [0, 0, 128, 128], [glow, glow, 189 - glow.min(189), 255]),
                (b, 0, [128, 0, 0, 128], [189, glow, 0, 255]),
            ];
            for (on, skip, color, edge) in marks {
                if on && g.chosen == 0 {
                    let three: Vec<_> = (0..4).filter(|n| *n != skip).map(|n| [corners[n][0], corners[n][1]]).collect();
                    for n in 0..3 {
                        let ends = [three[n], three[(n + 1) % 3]];
                        self.list.push(Draw::Line { ends, width: self.dot[1], color: edge });
                    }
                    self.list.push(Draw::Polygon { corners: three, color });
                }
            }
            self.emblem(i, x + w * 0.5, 220., (size * 2. * 255.).min(255.) as u8);
        }
    }
    /// Takes light off the whole display.
    fn dim(&mut self, by: f32) {
        let at = self.spot(self.whole());
        self.list.push(Draw::Mixed { picture: pic::WHITE, at, mix: Mix::Subtract(by) });
    }
    fn ending(&mut self, g: &Divide) {
        let (show, dark) = ending::show(g.ending(), g.clock);
        let all = [0., 0., 256., 256.];
        if g.ending() == 1 || !matches!(show, Show::Story(_)) {
            self.fill(self.whole(), [0, 0, 0, 255]);
        }
        match show {
            Show::Nothing => {}
            Show::Story(page) => {
                let (x, n) = if g.ending() == 0 { (224., [0, 2, 1][page]) } else { (128., page as u32) };
                self.piece(pic::STORY + n, all, [x, 32., 256., 128.], FULL_TINT);
                self.piece(pic::STORY + 3 + page as u32, all, [128., 128., 256., 128.], FULL_TINT);
            }
            Show::Credits(by, lines) => {
                self.list.push(Draw::Clip(Some(self.spot([0., 0., 512., 240.]))));
                for (n, wide) in [256., 256., 512.].into_iter().enumerate().take(2 + g.ending()) {
                    let at = [256. * n as f32 - by, 0., wide, 240.];
                    self.piece(pic::SCENE + n as u32, [0., 0., 256., 240.], at, FULL_TINT);
                }
                for (n, y) in lines {
                    self.piece(pic::STORY + n as u32, all, [128., y, 256., 32.], FULL_TINT);
                }
                self.list.push(Draw::Clip(None));
            }
            Show::Noise | Show::Card => {
                let first = if show == Show::Noise { 0 } else { 2 + 2 * g.options.difficulty as u32 };
                for n in 0..2 {
                    self.piece(
                        pic::CARDS + first + n,
                        [0., 0., 256., 256.],
                        [256. * n as f32, 0., 256., 240.],
                        FULL_TINT,
                    );
                }
            }
        }
        self.dim(dark);
    }
    /// The tower's map. Its solids are behind this.
    fn map(&mut self, g: &Divide, wire: &[[Vec2; 2]]) {
        let [sx, sy, sw, sh] = self.whole();
        for (i, line) in wire.iter().enumerate().filter(|_| g.clock >= 22) {
            let color = if i < wire.len() / 2 { [112, 112, 112, 255] } else { [210, 210, 210, 255] };
            let ends = line.map(|p| self.spot([p.x, p.y, 0., 0.])).map(|[x, y, ..]| [x, y]);
            self.list.push(Draw::Line { ends, width: self.dot[1] * 0.8, color });
        }
        let text = |s: &mut Self, x: f32, y: f32, t: &str| s.small(pic::PLAIN, x, y, t, 7., FULL_TINT);
        let right = |s: &mut Self, x: f32, y: f32, t: String| text(s, x - 7. * t.len() as f32, y, &t);
        text(self, 32., 104., "TIME");
        right(self, 105., 112., clock(g.arcade_time));
        text(self, 32., 120., "SCORE");
        right(self, 105., 128., g.arcade_score.to_string());
        for (n, (name, value)) in ["WIN", "LOSE", "CONTINUE"].into_iter().zip(g.tally).enumerate() {
            let y = 180. + 12. * n as f32;
            text(self, 128., y, name);
            right(self, 230., y, value.to_string());
        }
        if g.beats > 0 {
            text(self, 128., 216., "BEAT");
            right(self, 230., 216., g.beats.to_string());
        }
        for (x, y, name) in [
            (328., 44., "LEVEL 4"),
            (328., 90., "LEVEL 3"),
            (432., 124., "LEVEL 2"),
            (376., 168., "LEVEL 1"),
            (330., 204., "I/O PORT"),
        ] {
            text(self, x, y, name);
        }
        let [mine, other] = [[pic::WIDE, pic::WIDE_RED], [pic::WIDE_RED, pic::WIDE]][g.seat];
        let boxes = [(24., 144., mine), (392., 16., other)];
        for ((x, y, font), id) in boxes.into_iter().zip([g.picks[g.seat].id, g.foe()]) {
            self.fill([x, y, 96., 80.], [0, 0, 0, 255]);
            let step = pic::BOARD + g.clock / 3 % 14;
            self.piece(step, [0., 0., 256., 256.], [x, y, 96., 80.], [107, 107, 107, 255]);
            self.piece(11 + id as u32, [0., 0., 256., 256.], [x, y, 96., 80.], FULL_TINT);
            self.big(font, x, y + 64., NAMES[id], FULL_TINT);
        }
        let (level, first, _) = crate::floor(g.beaten);
        self.font(pic::GREEN, 416., 184., &format!("LEVEL {}", level + 1), FULL_TINT);
        let room = char::from(b'A' + (g.room - first) as u8);
        self.font(pic::GREEN, 416., 202., &format!("ROOM  {room}"), FULL_TINT);
        // The picture opens from a line and closes to one.
        let open = (g.clock as f32 / 14.).min(1.) * (1. - (g.chosen as f32 / 14.).min(1.));
        let h = (1. - open) * sh * 0.5;
        self.fill([sx, sy, sw, h], [0, 0, 0, 255]);
        self.fill([sx, sy + sh - h, sw, h], [0, 0, 0, 255]);
        // It comes on as a tube does: a line, then the picture.
        if g.clock < 16 {
            let t = g.clock as f32;
            let w = sw * ((t + 1.) / 9.).min(1.);
            let h = (sh * (t - 7.) / 8.).max(4.);
            let (x, y) = (sx + (sw - w) * 0.5, sy + (sh - h) * 0.5);
            for at in [[sx, sy, sw, y - sy], [sx, y + h, sw, y - sy], [sx, y, x - sx, h], [x + w, y, x - sx, h]] {
                self.fill(at, [0, 0, 0, 255]);
            }
        }
    }
    fn guide(&mut self, f: &Fight, classic: bool) {
        let id = f.players[0].fighter;
        self.rect([67., 32., 826., 476.], NAVY);
        self.ribbon([67., 32., 814., 42.], 12., CYAN);
        self.text(98., 53., 21., format!("{}    /    MOVE LIST", NAMES[id]), DARK, Align::Left);
        self.text(864., 53., 16., "F / B  forward / back", DARK, Align::Right);
        let rules = &f.rules[0];
        for (i, (text, id)) in rules.list().into_iter().take(36).enumerate() {
            let x = 93. + 262. * (i / 12) as f32;
            let y = 114. + 19. * (i % 12) as f32;
            if i % 12 == 0 {
                self.text(x, 92., 12., "COMMAND", FAINT, Align::Left);
                self.text(x + 246., 92., 12., "HEIGHT  DMG", FAINT, Align::Right);
            }
            self.rect([x - 5., y - 9., 256., 18.], if i % 2 == 0 { [22, 45, 67, 255] } else { [14, 32, 50, 255] });
            self.text(x, y, 13., text, GOLD, Align::Left);
            self.text(x + 200., y, 13., height(rules, id), CYAN, Align::Right);
            self.text(x + 246., y, 13., rules.strike(id).map_or(0, |s| s.damage).to_string(), WHITE, Align::Right);
        }
        self.rect([89., 340., 782., 1.], FAINT);
        let keys = if f.mode == Mode::Versus {
            "Shared keyboard     P1   F G V B       P2   ; ' . /"
        } else {
            "Solo keyboard     1  U      2  I      3  J      4  K"
        };
        self.center(365., 16., keys, CYAN);
        let throw = if classic { "G+P  Throw" } else { "2 or G+P  Throw" };
        self.center(392., 16., format!("1  G  Guard     4  P  Punch     3  K  Kick     {throw}"), WHITE);
        self.center(416., 16., "U Jump   D Crouch   F F Dash   B B Back off   D D G or U U G Sidestep", WHITE);
        self.center(440., 16., "Tap buttons to get up or to climb back faster.", WHITE);
        self.center(468., 16., "START / Enter   Return to pause menu", GOLD);
    }
    fn hud(&mut self, g: &Divide, f: &Fight) {
        if let Some(progress) = f.progress() {
            self.ribbon([37., 34., 122., 30.], 8., NAVY);
            self.text(101., 49., 18., "REPLAY", GOLD, Align::Center);
            self.rect([214., 471., 532., 37.], NAVY);
            self.center(489., 16., "1/2 SPEED     START / Enter   Return to result", WHITE);
            self.rect([214., 508., 532. * progress, 3.], CYAN);
            return;
        }
        let margin = self.y;
        self.y = 0.;
        let many = f.players.len() > 2;
        if many {
            self.panels(&g.party, f);
        }
        if many {
            self.rect([441., 70., 78., 41.], [4, 8, 19, 245]);
            self.letters(480., 90., &timer(f), [33., 33.], true, WHITE);
        } else {
            self.bars(g, f);
            if let Some(show) = &g.show {
                self.show(show, f, g.blink());
            }
        }
        self.y = margin;
        if let Some(n) = g.join {
            return self.join(g, n);
        }
        if g.gone.is_some_and(|n| n >= crate::GONE[0]) {
            return self.piece(pic::OVER, [0., 192., 256., 64.], [128., 80., 256., 64.], FULL_TINT);
        }
        if f.paused {
            if f.guide {
                self.rect(self.screen(), [3, 6, 15, 165]);
                self.guide(f, g.options.classic);
                return;
            }
            self.pause(g.pause_items(), g.pause_choice, f.rest % 64 < 32);
            self.small(pic::PLAIN, 212., 220., "1:MOVE LIST", 8., FULL_TINT);
            if f.mode == Mode::Practice {
                let dummy = ["STAND", "GUARD", "LOW GUARD"][f.dummy];
                self.small(pic::PLAIN, 212., 208., &format!("2:DUMMY {dummy}"), 8., FULL_TINT);
            }
            return;
        }
        match f.phase {
            Phase::Ready(t) if t > fight::SET => {
                if f.opening().is_none_or(|o| o.0 == 0) {
                    self.rect(self.screen(), [0, 0, 0, 255]);
                }
            }
            Phase::Ready(t) if t > fight::SET - 4 => {}
            Phase::Ready(t) if t > fight::SET - 54 => {
                self.piece(pic::SET, [0., 64., 256., 64.], [128., 80., 256., 64.], FULL_TINT);
            }
            Phase::Ready(t) if t <= fight::GO => {
                let size = (f32::from(fight::GO + 1 - t) / 19.).min(1.);
                let at = [256. - 128. * size, 112. - 32. * size, 256. * size, 64. * size];
                self.piece(pic::SET, [0., 128., 256., 64.], at, FULL_TINT);
            }
            Phase::Ready(_) => {}
            Phase::Result(n) => {
                let within = |[from, to]: [u16; 2]| (from..to).contains(&n);
                let word = if f.timeout() {
                    within(fight::TIMEOUT).then_some((pic::RED, 64., 0.))
                } else {
                    let slide = 374. * 0.75f32.powi(i32::from(n / 2));
                    let (word, end) = if f.ring_out { ((pic::RED, 0., 0.), 60) } else { ((pic::KO, 192., slide), 118) };
                    (n < end).then_some(word)
                };
                let draw = f.winner().is_none() && within(fight::DRAW);
                if let Some((page, row, slide)) = word.or(draw.then_some((pic::DRAW, 0., 0.))) {
                    self.piece(page, [0., row, 256., 64.], [128. + slide, 80., 256., 64.], FULL_TINT);
                    if let Some(time) = f.record {
                        let font = [pic::WIDE, pic::WIDE_GOLD, pic::WIDE_RED, pic::WIDE_GREEN][usize::from(n / 20 % 4)];
                        self.big(font, 160., 160., "NEW RECORD!!", FULL_TINT);
                        self.big(pic::WIDE_GOLD, 216., 178., &seconds(time), FULL_TINT);
                    }
                }
                let from = if f.ring_out { fight::CUT } else { fight::WINNER };
                if ((from..f.end()).contains(&n) || g.saving.is_some())
                    && f.winner().is_some()
                    && f.last_words().is_none()
                {
                    self.piece(pic::WINNER, [0., 128., 256., 64.], [128., 160., 256., 64.], FULL_TINT);
                }
                if g.asks() {
                    self.menu(g.over_items(), g.pause_choice);
                }
                if let Some(answer) = g.saving {
                    self.big(pic::WIDE_GREEN, 160., 80., "REPLAY SAVE?", FULL_TINT);
                    self.doubt([224., 100.], answer);
                }
                if n >= 45
                    && word.is_none()
                    && many
                    && let Some(winner) = f.winner()
                {
                    let name = if f.teams {
                        ["TEAM 1+3", "TEAM 2+4"][winner].to_owned()
                    } else if f.mode == Mode::Party {
                        format!("{}P {}", winner + 1, NAMES[f.players[winner].fighter])
                    } else {
                        NAMES[f.players[winner].fighter].to_owned()
                    };
                    self.letters(480., 300., &name, [26., 28.], true, WHITE);
                }
                if f.finished() && n >= 45 && many {
                    self.footer(if g.party.online() {
                        "START / Enter   Select fighters\nSELECT / Esc twice   Leave the room"
                    } else {
                        "START / Enter   Select fighters\n2 / I   Replay       SELECT / Esc   Back"
                    });
                }
            }
            _ => {}
        }
        let caption = match f.mode {
            Mode::Arcade => return,
            Mode::Practice => {
                let (rules, id) = (&f.rules[0], f.players[0].id);
                if let Some(s) = rules.strike(id) {
                    format!("{}    {}F    {} DMG", height(rules, id), s.start * 2, s.damage)
                } else {
                    format!("PRACTICE   /   {}", ["STAND", "GUARD", "LOW GUARD"][f.dummy])
                }
            }
            Mode::Party if g.party.leaving > 0 => "SELECT again: leave the room".into(),
            Mode::Party if g.party.stalled > 30 => "Waiting for the others".into(),
            Mode::Party | Mode::Versus => return,
            Mode::Solo => return,
            Mode::Demo => {
                if g.blink() {
                    self.big(pic::WIDE, 160., 112., "PRESS BUTTON", FULL_TINT);
                }
                return;
            }
        };
        if !(matches!(f.phase,Phase::Result(n) if n>=45) && f.finished() && !matches!(f.mode, Mode::Demo | Mode::Party))
        {
            let bottom = margin / self.scale;
            self.rect([345., 498. + bottom, 270., 31.], NAVY);
            self.center(513. + bottom, 15., caption, WHITE);
        }
    }

    /// The state of two, as on the disc.
    fn bars(&mut self, g: &Divide, f: &Fight) {
        const EDGE: Color = [160, 168, 192, 255];
        const EMPTY: Color = [0, 16, 48, 255];
        /// The disc's lines of the two bars, from the top one down.
        const LIFE: [[u8; 3]; 8] = [
            [8, 8, 8],
            [216, 200, 96],
            [232, 216, 152],
            [200, 176, 72],
            [192, 168, 64],
            [168, 136, 32],
            [136, 96, 0],
            [0, 16, 48],
        ];
        const POISE: [[u8; 3]; 5] = [[0, 0, 0], [160, 224, 208], [120, 200, 176], [64, 168, 128], [0, 16, 48]];
        for (i, p) in f.players.iter().enumerate() {
            let left = i == 0;
            // The same on both sides, as in a mirror.
            let at = |x: f32, w: f32| if left { x } else { 512. - x - w };
            let panel = self.spot([at(8., 48.), 22., 48., 32.]);
            self.list.push(Draw::Mixed { picture: pic::SHADES + i as u32, at: panel, mix: Mix::Subtract(1.) });
            self.piece(pic::UNITS + i as u32, [0., 0., 256., 256.], [at(8., 48.), 22., 48., 32.], FULL_TINT);
            self.emblem(p.fighter, at(32., 0.), 69., 255);
            let life = 170. * p.trailing_hp.clamp(0, FULL) as f32 / FULL as f32;
            let poise = 98. * p.balance.clamp(0, FULL) as f32 / FULL as f32;
            for ([x, y, w, h], full, colors) in
                [([59., 23., 172., 10.], life, &LIFE[..]), ([131., 34., 100., 7.], poise, &POISE[..])]
            {
                self.fill([at(x, w), y, w, h], EDGE);
                self.fill([at(x + 1., w - 2.), y + 1., w - 2., h - 2.], EMPTY);
                // The frame is darker below.
                self.fill([at(x, w), y + h - 1., w, 1.], [112, 128, 152, 255]);
                for (line, &[r, g, b]) in colors.iter().enumerate() {
                    self.fill([at(x + w - 1. - full, full), y + 1. + line as f32, full, 1.], [r, g, b, 255]);
                }
            }
            if f.mode != Mode::Practice {
                let text = format!("{:08}", f.score[i]);
                let zeros = text.len() - f.score[i].checked_ilog10().map_or(0, |n| n as usize + 1).min(8);
                let x = at(63., 64.);
                // (what adds light shows more before the light skies of these arenas)
                let faint = if matches!(g.arena, 4 | 5) { [190, 255, 255, 255] } else { [255, 255, 255, 128] };
                self.small(pic::FAINT, x, 34., &text[..zeros], 8., faint);
                self.small(pic::PLAIN, x + 8. * zeros as f32, 34., &text[zeros..], 8., FULL_TINT);
                let (blows, left) = p.praise;
                if left > 0 && (left - 1) / 4 % 2 == 0 {
                    self.small(pic::GOLD, x + 2., 47., &format!("COMBO  {blows:02}"), 7., FULL_TINT);
                }
                // That of a round the time ended shows after the word.
                let late = f.timeout() && matches!(f.phase, Phase::Result(n) if n < fight::TIMEOUT[1] + 4);
                let won = late && f.winner().is_none_or(|w| w == i);
                let wins = f.wins[i] - u8::from(won);
                for k in 0..f.goal {
                    let src = if k < wins { 0. } else { 8. };
                    self.piece(
                        pic::MARKS,
                        [src, 8., 8., 8.],
                        [at(208. - 9. * f32::from(k), 8.), 42., 8., 8.],
                        FULL_TINT,
                    );
                }
            }
            if f.mode == Mode::Practice
                && let Some((side, response, damage, _)) = f.feedback
                && side == i
            {
                let name = match response {
                    Response::Blocked => "BLOCK",
                    Response::Counter => "COUNTER",
                    Response::Throw => "THROW",
                    Response::Broken => "GUARD BREAK",
                    _ => "HIT",
                };
                let text = format!("{name} {damage}");
                self.small(pic::GOLD, at(63., 8. * text.len() as f32), 46., &text, 8., FULL_TINT);
            }
        }
        self.fill([236., 23., 40., 18.], EDGE);
        self.fill([237., 24., 38., 16.], EMPTY);
        self.big(pic::WIDE, 240., 24., &timer(f), FULL_TINT);
        if g.welcome() && g.blink() && g.join.is_none() {
            self.piece(pic::PLAIN, [0., 120., 152., 8.], [[296., 64.][f.seat], 14., 152., 8.], FULL_TINT);
        }
        if g.beats > 0 && g.show.is_none() && f.mode == Mode::Arcade {
            let text = format!("BEAT {}", g.beats);
            self.small(pic::PLAIN, [64., 448. - 8. * text.len() as f32][g.seat], 14., &text, 8., FULL_TINT);
        }
        if f.mode != Mode::Practice {
            self.small(pic::GOLD, 432., 216., &long(f.clock), 8., FULL_TINT);
        }
    }
    /// The state of three or four, side by side.
    fn panels(&mut self, party: &Party, f: &Fight) {
        let n = f.players.len();
        let w = 948. / n as f32;
        for (i, p) in f.players.iter().enumerate() {
            let (x, color) = (6. + w * i as f32, SEATS[i]);
            let gone = !p.alive();
            self.rect([x + 2., 8., w - 4., 55.], [4, 11, 22, 205]);
            self.rect([x + 2., 8., 4., 55.], if f.teams { SEATS[i % 2] } else { color });
            self.text(x + 14., 21., 17., seat(party, f, i), color, Align::Left);
            self.text(x + w - 11., 21., 16., NAMES[p.fighter], if gone { FAINT } else { WHITE }, Align::Right);
            let bar = w - 25.;
            self.rect([x + 14., 34., bar, 13.], [55, 25, 35, 255]);
            let part = |hp: i32| bar * hp.max(0) as f32 / FULL as f32;
            self.rect([x + 14., 34., part(p.trailing_hp), 13.], [233, 83, 40, 255]);
            self.rect(
                [x + 14., 34., part(p.hp), 13.],
                if p.hp > FULL / 5 { [255, 198, 37, 255] } else { [255, 97, 54, 255] },
            );
            for k in 0..f.goal {
                let on = k < f.wins[f.side(i)];
                self.ribbon([x + 14. + k as f32 * 17., 51., 11., 8.], 3., if on { GOLD } else { [92, 108, 130, 235] });
            }
            let label = if p.out {
                "RING OUT"
            } else if p.hp < 0 {
                "K.O."
            } else if matches!(p.ledge, Some(Ledge::Grab | Ledge::Hang)) {
                "TAP TO CLIMB"
            } else {
                ""
            };
            self.text(x + w - 11., 55., 12., label, GOLD, Align::Right);
        }
    }
    /// Who is who, over their heads.
    fn tags(&mut self, scene: &Scene, party: &Party, f: &Fight, shown: &Snapshot, size: [f32; 2]) {
        for (i, p) in shown.players.iter().enumerate().filter(|(_, p)| p.alive()) {
            let (pos, height, _) = p.placed(shown.mix);
            let head = if p.felled(&f.rules[i]) { 1.2 } else { 2.75 };
            let Some(mut c) = project(scene, Vec3::new(pos.x, height + head, pos.y), size) else { continue };
            // Whom the players here fight.
            let here = |j: usize| if party.online() { j == party.seat } else { j < f.humans };
            let hunters: Vec<_> = (0..shown.players.len())
                .filter(|&j| here(j) && shown.players[j].alive() && shown.players[j].foe == i)
                .collect();
            // Never behind the health bars.
            c.y = c.y.max(self.y + self.scale * (89. + 18. * hunters.len() as f32));
            let color = SEATS[i];
            let d = 6. * self.scale;
            self.list.push(Draw::Polygon {
                corners: vec![[c.x - d, c.y - d], [c.x + d, c.y - d], [c.x, c.y + d * 0.6]],
                color,
            });
            let at = [(c.x - self.x) / self.scale, (c.y - self.y) / self.scale - 15.];
            let text = seat(party, f, i);
            let w = text.len() as f32 * 9. + 8.;
            self.rect([at[0] - w * 0.5, at[1] - 9., w, 18.], [4, 11, 22, 170]);
            self.text(at[0], at[1], 15., text, color, Align::Center);
            for (n, j) in hunters.into_iter().enumerate() {
                let text = if party.online() || f.humans == 1 { "TARGET".into() } else { format!("{}P TARGET", j + 1) };
                let (w, y) = (text.len() as f32 * 7.4 + 8., at[1] - 18. * (n + 1) as f32);
                self.rect([at[0] - w * 0.5, y - 8., w, 16.], SEATS[j]);
                self.text(at[0], y, 12., text, DARK, Align::Center);
            }
        }
    }
    fn party(&mut self, g: &Divide) {
        let p = &g.party;
        self.rect(self.screen(), [0, 0, 0, 255]);
        self.image(2, self.screen());
        match p.phase {
            party::Phase::Select | party::Phase::Battle => self.seats(p),
            party::Phase::Waiting => {
                self.letters(480., 90., "MULTIPLAYER", [26., 28.], true, WHITE);
                self.rect([230., 150., 500., 230.], [0, 0, 0, 190]);
                self.letters(480., 195., &format!("ROOM {}", p.code()), [24., 30.], true, GOLD);
                let people = p.setup.humans;
                self.center(255., 21., format!("{} of {people} players are here", p.connected.max(1)), WHITE);
                self.center(300., 15., p.server(), FAINT);
                self.center(345., 16., "SELECT / Esc   Leave", CYAN);
            }
            party::Phase::Setup => {
                self.letters(480., 62., "MULTIPLAYER", [26., 28.], true, WHITE);
                self.rect([165., 100., 630., 350.], [0, 0, 0, 185]);
                let s = &p.setup;
                for (i, row) in p.rows().iter().enumerate() {
                    let y = 128. + 41. * i as f32;
                    let on = i == p.row;
                    if on {
                        self.rect([173., y - 18., 614., 36.], [22, 58, 92, 255]);
                        self.rect([173., y - 18., 4., 36.], GOLD);
                    }
                    let (name, value) = match row {
                        party::Row::Way => {
                            ("PLAY ON", ["THIS DEVICE", "HOST A ROOM", "JOIN A ROOM"][p.way as usize].to_owned())
                        }
                        party::Row::Rule => ("MODE", s.rule.label().to_owned()),
                        party::Row::Fighters => ("FIGHTERS", s.fighters.to_string()),
                        party::Row::Players if p.way == Way::Join => ("PLAYERS", format!("{} IN THE ROOM", s.humans)),
                        party::Row::Players => {
                            let cpu = s.fighters - s.humans;
                            let rest = if cpu > 0 { format!("  +  {cpu} CPU") } else { String::new() };
                            ("PLAYERS", format!("{}{rest}", s.humans))
                        }
                        party::Row::Arena => ("ARENA", format!("{:02}", s.arena + 1)),
                        party::Row::Code => ("ROOM CODE", p.code()),
                        party::Row::Server => ("SERVER", p.server()),
                        party::Row::Play => {
                            (["CHOOSE FIGHTERS", "OPEN THE ROOM", "JOIN THE ROOM"][p.way as usize], String::new())
                        }
                    };
                    self.text(195., y, 18., name, if on { GOLD } else { CYAN }, Align::Left);
                    let size = 19.;
                    // Each letter apart: the digit being changed is marked.
                    let tail: String = value.chars().rev().take(32).collect::<Vec<_>>().into_iter().rev().collect();
                    for (n, c) in tail.chars().enumerate() {
                        let x = 415. + 11.4 * n as f32;
                        if on && p.caret() == Some(n) {
                            self.rect([x - 6.5, y - 14., 13., 28.], GOLD);
                            self.text(x, y, size, c, DARK, Align::Center);
                        } else {
                            self.text(x, y, size, c, WHITE, Align::Center);
                        }
                    }
                }
                let hint = if !p.note.is_empty() {
                    p.note.chars().take(76).collect()
                } else if p.digit.is_some() {
                    "Left / Right   Digit      Up / Down   Change\nSTART / 4   Done".into()
                } else {
                    "Up / Down   Move      Left / Right   Change\nSTART / 4   Confirm      SELECT / Esc   Back"
                        .to_owned()
                };
                let color = if p.note.is_empty() { WHITE } else { GOLD };
                for (n, line) in hint.lines().enumerate() {
                    self.center(478. + 22. * n as f32, 14., line, color);
                }
            }
        }
    }
    fn seats(&mut self, p: &Party) {
        let s = &p.setup;
        self.letters(480., 40., s.rule.label(), [24., 27.], true, WHITE);
        let w = 912. / s.fighters as f32;
        for i in 0..s.fighters {
            let (x, pick, color) = (24. + w * i as f32, p.picks[i], SEATS[i]);
            let mid = x + w * 0.5;
            self.rect([x + 5., 68., w - 10., 252.], if p.ready[i] { color } else { [66, 71, 81, 255] });
            self.rect([x + 8., 71., w - 16., 246.], DARK);
            let who = if i >= s.humans {
                "CPU".to_owned()
            } else if p.online() && p.seat == i {
                format!("{}P  YOU", i + 1)
            } else {
                format!("{}P", i + 1)
            };
            self.text(mid, 90., 20., who, color, Align::Center);
            let face = (w - 30.).min(172.);
            self.image(11 + pick.id as u32, [mid - face * 0.5, 105., face, face * 0.84]);
            self.letters(mid, 266., NAMES[pick.id], [19., 22.], true, WHITE);
            let state = if p.ready[i] {
                "READY"
            } else if pick.costume == 1 {
                "2P COLOR"
            } else {
                "1P COLOR"
            };
            self.text(mid, 289., 15., state, if p.ready[i] { GOLD } else { FAINT }, Align::Center);
            if s.rule == Rule::Teams {
                self.rect([x + 8., 303., w - 16., 14.], SEATS[i % 2]);
                self.text(mid, 310., 12., ["TEAM 1+3", "TEAM 2+4"][i % 2], DARK, Align::Center);
            }
        }
        if s.fighters > 2 {
            let hint = "In the fight TARGET switches the opponent:   R3   or   O / Tab   (2P keyboard: comma)";
            self.text(480., 352., 15., hint, FAINT, Align::Center);
        }
        let others = if s.humans < s.fighters { "      2   Change CPU" } else { "" };
        self.footer(format!(
            "Left / Right   Fighter      Up / Down   Color{others}\nSTART / 3 / 4   Ready      1   Cancel      SELECT / Esc   Back"
        ));
    }
}

/// Where on the screen a place is.
fn project(scene: &Scene, place: Vec3, [w, h]: [f32; 2]) -> Option<Vec2> {
    let eye = Vec3::from(scene.eye);
    let forward = (Vec3::from(scene.target) - eye).normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let spot = place - eye;
    let depth = spot.dot(forward);
    let k = 0.5 * h / (depth * (scene.fov * 0.5).tan());
    let up = right.cross(forward);
    (depth > 0.1).then(|| Vec2::new(w, h) * 0.5 + Vec2::new(spot.dot(right), -spot.dot(up)) * k)
}

/// What a fighter is called in a match of more than two.
fn seat(party: &Party, f: &Fight, i: usize) -> String {
    if i >= f.humans {
        format!("CPU{}", i + 1)
    } else if party.online() && party.seat == i {
        "YOU".into()
    } else {
        format!("{}P", i + 1)
    }
}

/// Where an attack has to be guarded.
fn height(rules: &Rules, id: u16) -> String {
    let Some(m) = rules.get(id) else { return String::new() };
    if m.throws() {
        return "THROW".into();
    }
    if m.shoots() {
        return "SHOT".into();
    }
    let levels = rules.strike(id).map_or([false; 4], |s| s.levels);
    let names = ["HIGH", "MID", "LOW", "DOWN"].into_iter().zip(levels).filter(|(_, on)| *on);
    names.map(|(n, _)| n).collect::<Vec<_>>().join("/")
}

/// The time left.
fn timer(f: &Fight) -> String {
    if f.mode == Mode::Practice || f.limit == 0 { "--".into() } else { format!("{:02}", f.time / 60) }
}
/// Ticks as seconds and their hundredths.
fn seconds(ticks: u32) -> String {
    format!("{:02}\"{:02}", ticks / 60, ticks % 60 * 100 / 60)
}
fn clock(ticks: u32) -> String {
    format!("{}'{}", ticks / 3600, seconds(ticks % 3600))
}
fn long(ticks: u32) -> String {
    format!("{:0>8}", clock(ticks))
}

pub fn draw(g: &Divide, [w, h]: [f32; 2], slot: u16, camera: Option<&Scene>, wire: &[[Vec2; 2]]) -> Vec<Draw> {
    let scale = (w / 960.).min(h / 540.).max(0.01);
    let tall = h.min(w * 0.75).max(1.);
    let dot = [tall * 4. / 3. / 512., tall / 240.];
    let corner = [(w - tall * 4. / 3.) * 0.5, (h - tall) * 0.5];
    let (x, y) = ((w - 960. * scale) * 0.5, (h - 540. * scale) * 0.5);
    let mut s = Canvas { scale, x, y, corner, dot, list: vec![] };
    match g.page {
        Page::Title => s.title(g),
        Page::Options => s.options(g),
        Page::Names => s.names(g),
        Page::Reels => s.reels(&g.shelf),
        Page::Record(page) if g.shown == 2 => s.units(g, page),
        Page::Record(page) => s.ranking(g, page),
        Page::Duel => s.select(g, 0),
        Page::Party => s.party(g),
        Page::Briefing => s.map(g, wire),
        Page::Select(i) => s.select(g, i),
        Page::Battle => {
            if let Some(f) = &g.game {
                let shown = f.displayed();
                if let Some(c) = camera.filter(|_| shown.players.len() > 2) {
                    s.tags(c, &g.party, f, &shown, [w, h]);
                }
                s.hud(g, f);
                // The last boss takes all with it into the light.
                if let (Phase::Result(n @ 711..), Some(_)) = (f.phase, f.farewell()) {
                    let light = ((n - 711) * 4).min(255) as u8;
                    let at = s.spot(s.whole());
                    s.list.push(Draw::Light { texture: pic::WHITE, at, from: [0., 0., 1., 1.], tint: [light; 3] });
                }
            }
        }
        Page::Arena => {
            s.header("SELECT ARENA", format!("{}   VS   {}", NAMES[g.picks[0].id], NAMES[g.picks[1].id]));
            s.rect([363., 413., 234., 50.], NAVY);
            s.center(438., 21., format!("<   ARENA {:02}   >", g.arena + 1), GOLD);
            s.footer("Arrows   Change arena\nSTART / Enter   Fight       SELECT / Esc   Back");
        }
        Page::Gallery => {
            let p = g.picks[0];
            s.header(
                NAMES[p.id],
                format!("MOTION {slot:03}     {} / {}     ARENA {:02}", g.clip + 1, g.data.model(p).clips, g.arena + 1),
            );
            s.footer(format!(
                "Arrows   Orbit / Zoom     1 / 2 (U / I)   Motion\n3 (J)   {}     4 (K)   Arena     SELECT / Esc   Back",
                if g.paused { "Play" } else { "Pause" }
            ));
        }
        Page::Ending => {
            s.ending(g);
        }
    }
    s.list
}
