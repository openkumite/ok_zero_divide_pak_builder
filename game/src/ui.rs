//! The screen uses a 960 x 540 safe area. The arena fills the display.
use crate::{
    Divide, MENU, NAMES, Page,
    fight::{Fight, Mode, Phase, Response, Snapshot},
    party::{self, Party, Rule, Way},
    player::{FULL, Ledge},
    rules::Rules,
};
use glam::{Vec2, Vec3};
use kumite_sdk::{Align, Draw, Row, scene::Scene};

type Color = [u8; 4];
const WHITE: Color = [241, 249, 255, 255];
const GOLD: Color = [255, 194, 70, 255];
const CYAN: Color = [88, 222, 255, 255];
const NAVY: Color = [6, 17, 34, 243];
const FAINT: Color = [151, 185, 206, 255];
const DARK: Color = [4, 11, 22, 255];
/// The four players'.
const SEATS: [Color; 4] = [CYAN, GOLD, [131, 240, 122, 255], [255, 138, 196, 255]];

struct Canvas {
    scale: f32,
    x: f32,
    y: f32,
    list: Vec<Draw>,
}

impl Canvas {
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
    fn choices(&mut self, x: f32, y: f32, items: &[&str], selected: usize) {
        for (i, item) in items.iter().enumerate() {
            let y = y + 49. * i as f32;
            let on = i == selected;
            let (fg, bg) = if on { (DARK, GOLD) } else { (WHITE, NAVY) };
            self.ribbon([x, y, 305., 42.], 11., bg);
            self.ribbon([x - 9., y, 5., 42.], 11., if on { GOLD } else { CYAN });
            self.text(x + 25., y + 21., 21., *item, fg, Align::Left);
            if on {
                self.text(x + 285., y + 21., 21., ">", fg, Align::Right);
            }
        }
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
    fn crest(&mut self, id: usize, x: f32, y: f32, w: f32) {
        if id < crate::STANDARD {
            let cell = [0, 1, 2, 3, 4, 7, 6, 5][id];
            self.sprite(
                30 + id as u32,
                [40. * (cell % 6) as f32, 64. + 24. * (cell / 6) as f32, 40., 24.],
                [x - w * 0.5, y - w * 0.3, w, w * 0.6],
                [255; 4],
            );
        } else {
            self.letters(x, y, NAMES[id], [w / 4., w * 0.3], false, WHITE);
        }
    }
    fn option_line(&mut self, y: f32, text: &str, on: bool, clock: u32) {
        let pulse = 231. + 24. * (clock as f32 * 0.105).cos();
        let tint = if on { [pulse as u8, pulse as u8, 255, 255] } else { [120, 135, 178, 214] };
        self.letters(480., y + 2., text, [17., 30.], false, [0, 0, 0, 255]);
        self.letters(480., y, text, [17., 30.], false, tint);
    }
    fn title(&mut self, g: &Divide) {
        self.rect(self.screen(), [0, 0, 0, 255]);
        self.image(2, self.screen());
        if g.page == Page::Options {
            self.sprite(4, [0., 0., 256., 24.], [210., 29., 540., 51.], [255; 4]);
            self.rect([205., 90., 550., 385.], [0, 0, 0, 162]);
            for (i, name) in crate::settings::ITEMS.iter().enumerate() {
                let y = 108. + i as f32 * 31.;
                let on = g.option == i;
                let val = g.options.value(i);
                let tint = if on { [255; 4] } else { [134, 152, 195, 220] };
                if val.is_empty() {
                    self.letters(480., y, name, [14., 26.], false, tint);
                } else {
                    self.letters(464. - name.len() as f32 * 7., y, name, [14., 26.], false, tint);
                    self.letters(500. + val.len() as f32 * 7., y, &val, [14., 26.], false, tint);
                }
                if on {
                    self.letters(246., y, ">", [16., 25.], false, WHITE);
                    self.letters(714., y, "<", [16., 25.], false, WHITE);
                }
            }
            self.letters(480., 501., "LEFT / RIGHT   CHANGE       SELECT / ESC   BACK", [10., 17.], false, WHITE);
            return;
        }
        self.image(1, [192., -19., 576., 396.]);
        self.sprite(38, [0., 224., 181., 16.], [317., 344., 326., 26.], [255; 4]);
        if g.page == Page::Title {
            for (i, item) in crate::FRONT.iter().enumerate() {
                self.option_line(392. + 38. * i as f32, item, g.front == i, g.clock);
            }
        } else {
            for (i, &mode) in crate::EXTRAS.iter().enumerate() {
                self.option_line(392. + 38. * i as f32, MENU[mode], g.extra == i, g.clock);
            }
        }
    }
    fn circuit(&mut self, dest: [f32; 4]) {
        let [x, y, w, h] = dest;
        self.rect(dest, [0, 0, 0, 255]);
        let w = (x + w).min(960.) - x.max(0.);
        let h = (y + h).min(540.) - y.max(0.);
        let x = x.max(0.);
        let y = y.max(0.);
        self.list.push(Draw::Image {
            texture: 3,
            at: self.at([x, y, w, h]),
            from: [x / 960., y / 540., w / 960., h / 540.],
            tint: [255; 4],
        });
    }
    fn select(&mut self, g: &Divide, side: usize) {
        let duel = g.page == Page::Duel;
        // The two windows cut through the circuit board to the live models.
        let [sx, sy, sw, sh] = self.screen();
        for box_ in [
            [sx, sy, sw, 86. - sy],
            [sx, 326., sw, sh + sy - 326.],
            [sx, 86., 55. - sx, 240.],
            [415., 86., if duel { 130. } else { sw + sx - 415. }, 240.],
            [905., 86., sw + sx - 905., 240.],
        ] {
            self.circuit(box_);
        }
        self.letters(480., 45., "PLAYER SELECT", [26., 27.], true, WHITE);
        for i in 0..if duel { 2 } else { 1 } {
            let x = 55. + 490. * i as f32;
            let player = if duel { i } else { side };
            let p = g.picks[player];
            let tint = if player == 0 { WHITE } else { [255, 141, 81, 255] };
            let tag = if player == 0 {
                "1P"
            } else if duel {
                "2P"
            } else {
                "CPU"
            };
            self.letters(if i == 0 { x + 38. } else { x + 322. }, 60., tag, [23., 23.], true, tint);
            let c = if g.locked[player] { GOLD } else { [164, 178, 211, 255] };
            for line in
                [[x - 2., 84., 364., 2.], [x - 2., 326., 364., 2.], [x - 2., 86., 2., 240.], [x + 360., 86., 2., 240.]]
            {
                self.rect(line, c);
            }
            let name = NAMES[p.id];
            self.rect([x, 86., 22. + 20. * name.len() as f32, 34.], [0, 0, 0, 138]);
            self.letters(x + 12. + 10. * name.len() as f32, 104., name, [20., 20.], true, [94, 255, 116, 255]);
            if g.locked[player] {
                self.letters(x + 303., 305., "READY", [15., 22.], false, GOLD);
            } else if p.costume == 1 {
                self.letters(x + 304., 305., "2P COLOR", [12., 20.], false, WHITE);
            }
        }
        if duel {
            self.letters(480., 193., "VS", [37., 33.], true, WHITE);
        } else {
            let pick = g.picks[side];
            self.crest(pick.id, 709., 176., 145.);
            self.letters(709., 254., MENU[g.cursor], [15., 24.], false, WHITE);
            self.letters(709., 293., "UP / DOWN   COLOR", [11., 17.], false, FAINT);
        }
        if duel || g.cursor == 0 {
            let left = crate::SELECT_TICKS.saturating_sub(g.clock);
            self.letters(
                480.,
                291.,
                &format!("{:02}", left.div_ceil(60)),
                [27., 27.],
                true,
                if left < 600 { GOLD } else { WHITE },
            );
        }
        let count = g.roster();
        let width = 888. / count as f32;
        for i in 0..count {
            let center = 36. + (i as f32 + 0.5) * width;
            let x = center - width * 0.5 + 3.;
            let a = g.picks[side].id == i;
            let b = duel && g.picks[1].id == i;
            let frame = if a {
                [65, 124, 255, 255]
            } else if b {
                [255, 96, 52, 255]
            } else {
                [66, 71, 81, 255]
            };
            self.rect([x, 349., width - 6., 102.], frame);
            self.rect(
                [x + 2., 351., width - 10., 98.],
                if i >= crate::STANDARD { [72, 85, 109, 255] } else { [11, 14, 23, 255] },
            );
            let w = (width - 8.).min(104.);
            self.image(11 + i as u32, [center - w * 0.5, 400. - w * 0.42, w, w * 0.84]);
            if a {
                self.rect([x, 349., width - 6., 102.], [15, 52, 251, 68]);
            }
            if b {
                self.rect([x, 349., width - 6., 102.], [239, 35, 25, 75]);
                self.rect([x, 445., width - 6., 6.], [255, 96, 52, 255]);
            }
            self.crest(i, center, 483., width * 0.75);
        }
    }
    fn briefing(&mut self, g: &Divide) {
        self.rect(self.screen(), [0, 14, 77, 175]);
        self.letters(480., 70., "ARCADE ROUTE", [28., 30.], true, WHITE);
        for (i, p) in g.picks.iter().enumerate() {
            let x = 165. + 630. * i as f32;
            self.rect([x - 105., 144., 210., 230.], [3, 11, 28, 217]);
            self.image(11 + p.id as u32, [x - 99., 150., 198., 165.]);
            self.letters(x, 344., NAMES[p.id], [22., 24.], true, WHITE);
        }
        self.letters(480., 175., &format!("STAGE {:02}", g.bout + 1), [18., 26.], true, GOLD);
        self.letters(480., 248., "VS", [37., 40.], true, WHITE);
        self.letters(480., 333., &format!("SCORE {:07}", g.arcade_score), [13., 23.], false, WHITE);
        self.rect([120., 438., 720., 3.], FAINT);
        for k in 0..crate::STAGES {
            let x = 120. + k as f32 * 80.;
            let color = if k == g.bout {
                GOLD
            } else if k < g.bout {
                CYAN
            } else {
                FAINT
            };
            let r = if k == g.bout { 20. + 3. * (g.clock as f32 * 0.12).sin() } else { 14. };
            self.list.push(Draw::Polygon {
                corners: [[x - r, 439.], [x, 439. - r], [x + r, 439.], [x, 439. + r]]
                    .map(|[a, b]| [self.x + a * self.scale, self.y + b * self.scale])
                    .to_vec(),
                color,
            });
            self.letters(x, 483., &format!("{:02}", k + 1), [12., 19.], false, color);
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
        for (i, p) in f.players.iter().enumerate().filter(|_| !many) {
            let left = i == 0;
            let dir = if left { 1. } else { -1. };
            let color = if left { CYAN } else { GOLD };
            let x = if left { 87. } else { 528. };
            let width = 345.;
            self.rect([x - 3., 23., width + 6., 22.], DARK);
            self.rect([x - 2., 24., width + 4., 20.], [213, 217, 189, 255]);
            self.rect([x, 26., width, 16.], [55, 25, 35, 255]);
            let trail = width * p.trailing_hp.max(0) as f32 / FULL as f32;
            let hp = width * p.hp.max(0) as f32 / FULL as f32;
            if trail > hp {
                self.rect([if left { x + width - trail } else { x }, 26., trail, 16.], [233, 83, 40, 255]);
            }
            if hp > 0. {
                let start = if left { x + width - hp } else { x };
                let colors = if p.hp > FULL / 5 {
                    [[255, 249, 161, 255], [255, 198, 37, 255], [193, 117, 15, 255], [115, 61, 13, 255]]
                } else {
                    [[255, 195, 121, 255], [255, 97, 54, 255], [187, 28, 17, 255], [85, 18, 16, 255]]
                };
                for (j, shade) in colors.into_iter().enumerate() {
                    self.rect([start, 26. + j as f32 * 4., hp, 4.], shade);
                }
            }
            self.crest(p.fighter, if left { 43. } else { 917. }, 51., 68.);
            let edge = if left { x } else { x + width };
            let align = if left { Align::Left } else { Align::Right };
            for k in 0..f.goal {
                let at = if left { x + width - 17. - k as f32 * 19. } else { x + k as f32 * 19. };
                self.ribbon([at, 50., 13., 11.], 3. * dir, if k < f.wins[i] { GOLD } else { [160, 175, 196, 235] });
            }
            if f.mode != Mode::Practice {
                self.rect([if left { x } else { x + width - 108. }, 46., 108., 20.], [0, 0, 0, 163]);
                self.letters(edge + dir * 54., 56., &format!("{:08}", f.score[i]), [12., 16.], false, WHITE);
            }
            if f.armor {
                for (zone, n) in p.armor.into_iter().enumerate() {
                    let at = x + (if left { 110. } else { 96. }) + zone as f32 * 46.;
                    self.letters(at + 7., 56., ["H", "M", "L"][zone], [10., 15.], false, WHITE);
                    self.rect([at + 15., 53., 27., 7.], [104, 39, 23, 255]);
                    self.rect(
                        [at + 15., 53., 27. * f32::from(n) / f32::from(crate::player::ARMOR), 7.],
                        if n <= 42 { [255, 120, 67, 255] } else { color },
                    );
                }
            }
            let mut label = String::new();
            if let Some((side, response, damage, _)) = f.feedback
                && side == i
            {
                label = match response {
                    Response::Blocked if f.mode == Mode::Practice => "BLOCK".into(),
                    Response::Counter => "COUNTER".into(),
                    Response::Throw => "THROW".into(),
                    Response::Broken => "GUARD BREAK".into(),
                    _ => String::new(),
                };
                if f.mode == Mode::Practice && damage > 0 {
                    label = format!("{label}  {damage} DMG");
                }
            }
            if p.combo > 1 {
                label = format!("{} HIT  {label}", p.combo);
            }
            if p.fracture > 0 {
                label = "ARMOR BREAK".into();
            }
            if matches!(p.ledge, Some(Ledge::Grab | Ledge::Hang)) {
                label = "TAP BUTTONS TO CLIMB".into();
            }
            if !label.is_empty() {
                let text = label.trim();
                let w = text.len() as f32 * 11. + 23.;
                self.ribbon([if left { edge - 5. } else { edge - w + 5. }, 85., w, 29.], dir * 5., NAVY);
                self.text(edge, 99., 17., text, color, align);
            }
        }
        let row = if many { 90. } else { 42. };
        self.rect([441., row - 20., 78., 41.], [4, 8, 19, 245]);
        let time = if f.mode == Mode::Practice || f.limit == 0 {
            "--".to_owned()
        } else {
            format!("{:02}", f.time.div_ceil(60))
        };
        self.letters(480., row, &time, [33., 33.], true, if f.time != 0 && f.time <= 600 { GOLD } else { WHITE });
        self.y = margin;
        if f.paused {
            self.rect(self.screen(), [3, 6, 15, 165]);
            if f.guide {
                self.guide(f, g.options.classic);
                return;
            }
            self.center(144., 30., "PAUSED", WHITE);
            self.choices(325., 190., &["RESUME", "SELECT FIGHTER", "TITLE"], g.pause_choice);
            self.center(366., 16., "START / Enter   Confirm", WHITE);
            self.center(391., 16., "1 / U   Move list     3 / J   Restart", WHITE);
            if f.mode == Mode::Practice {
                self.center(
                    418.,
                    17.,
                    format!("2 / I   Training dummy    < {} >", ["STAND", "GUARD", "LOW GUARD"][f.dummy]),
                    CYAN,
                );
            }
            return;
        }
        match f.phase {
            Phase::Ready(t) => {
                let row = if t <= 22 { 2. } else { 1. };
                let scale = if t <= 22 { 1. + 0.18 * f32::from(t) / 22. } else { 1. };
                self.sprite(
                    7,
                    [0., row * 64., 256., 64.],
                    [480. - 204. * scale, 250. - 54. * scale, 408. * scale, 108. * scale],
                    [255; 4],
                );
            }
            Phase::Result(n) => {
                let (page, row) = if f.winner().is_none() {
                    (8, 0.)
                } else if n >= 45 {
                    (9, 2.)
                } else if f.ring_out {
                    (9, 0.)
                } else if f.time == 0 && f.limit != 0 {
                    (9, 1.)
                } else {
                    (8, 3.)
                };
                self.sprite(page, [0., 64. * row, 256., 64.], [264., 187., 432., 108.], [255; 4]);
                if n >= 45
                    && let Some(winner) = f.winner()
                {
                    let name = if f.teams {
                        ["TEAM 1+3", "TEAM 2+4"][winner].to_owned()
                    } else if f.mode == Mode::Party {
                        format!("{}P {}", winner + 1, NAMES[f.players[winner].fighter])
                    } else {
                        NAMES[f.players[winner].fighter].to_owned()
                    };
                    self.letters(480., 324., &name, [26., 28.], true, WHITE);
                }
                if f.finished() && n >= 45 && f.mode != Mode::Demo {
                    self.footer(if f.mode == Mode::Arcade && f.wins[0] == f.goal {
                        "START / Enter   Advance       2 / I   Replay"
                    } else if f.mode == Mode::Party && g.party.online() {
                        "START / Enter   Select fighters\nSELECT / Esc twice   Leave the room"
                    } else if f.mode == Mode::Party {
                        "START / Enter   Select fighters\n2 / I   Replay       SELECT / Esc   Back"
                    } else {
                        "START / Enter   Rematch\n2 / I   Replay       SELECT / Esc   Title"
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
            Mode::Demo => "DEMO    START to play".into(),
        };
        if !(matches!(f.phase,Phase::Result(n) if n>=45) && f.finished() && !matches!(f.mode, Mode::Demo | Mode::Party))
        {
            let bottom = margin / self.scale;
            self.rect([345., 498. + bottom, 270., 31.], NAVY);
            self.center(513. + bottom, 15., caption, WHITE);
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
            let Some(c) = project(scene, Vec3::new(pos.x, height + head, pos.y), size) else { continue };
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
        let others = if s.humans < s.fighters { "      2   Change CPU" } else { "" };
        self.footer(format!(
            "Left / Right   Fighter      Up / Down   Color{others}\nSTART / 3 / 4   Ready      1   Cancel      SELECT / Esc   Back"
        ));
    }

    /// A shot in flight: a glow, as the disc's own sprites for them are not converted.
    fn shot(&mut self, scene: &Scene, place: Vec3, [w, h]: [f32; 2]) {
        let eye = Vec3::from(scene.eye);
        let forward = (Vec3::from(scene.target) - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let spot = place - eye;
        let k = 0.5 * h / (spot.dot(forward).max(0.1) * (scene.fov * 0.5).tan());
        let c = Vec2::new(w, h) * 0.5 + Vec2::new(spot.dot(right), -spot.dot(right.cross(forward))) * k;
        for (r, color) in [(0.30, [70, 150, 255, 90]), (0.20, [130, 215, 255, 170]), (0.10, [255; 4])] {
            let corner = |i: u8| (c + Vec2::from_angle(f32::from(i) * std::f32::consts::TAU / 16.) * r * k).to_array();
            self.list.push(Draw::Polygon { corners: (0..16).map(corner).collect(), color });
        }
    }

    fn impact(&mut self, scene: &Scene, hit: crate::fight::Impact, [w, h]: [f32; 2]) {
        let eye = Vec3::from(scene.eye);
        let forward = (Vec3::from(scene.target) - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let spot = hit.point - eye;
        let k = 0.5 * h / (spot.dot(forward) * (scene.fov * 0.5).tan());
        let c = Vec2::new(w, h) * 0.5 + Vec2::new(spot.dot(right), -spot.dot(right.cross(forward))) * k;
        let a = hit.age as f32;
        let power = if hit.heavy { 1.65 } else { 1. };
        let fade = 255 - hit.age * 17;
        if hit.age < 9 {
            let r = (7. + a * 4.) * power * self.scale;
            let shade = if hit.blocked { [98, 221, 255, fade] } else { [255, 217, 130, fade] };
            for i in 0..20 {
                let ends =
                    [i, i + 1].map(|j| (c + Vec2::from_angle(j as f32 * std::f32::consts::TAU / 20.) * r).to_array());
                self.list.push(Draw::Line { ends, width: (3.2 - a * 0.28) * self.scale, color: shade });
            }
        }
        for i in 0..if hit.heavy { 23 } else { 14 } {
            let d = Vec2::from_angle(i as f32 * 2.4) * (1. + (i % 3) as f32 * 0.44) * self.scale * power;
            let ends = [c + d * (a * 2.3), c + d * (a * 1.5 + 14.)].map(|v| v.to_array());
            let mut color = if i % 2 == 0 {
                WHITE
            } else if hit.blocked {
                CYAN
            } else {
                GOLD
            };
            color[3] = fade;
            self.list.push(Draw::Line { ends, width: 2.8 * self.scale, color });
        }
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

pub fn draw(g: &Divide, [w, h]: [f32; 2], slot: u16, camera: Option<&Scene>) -> Vec<Draw> {
    let scale = (w / 960.).min(h / 540.).max(0.01);
    let mut s = Canvas { scale, x: (w - 960. * scale) * 0.5, y: (h - 540. * scale) * 0.5, list: vec![] };
    match g.page {
        Page::Title | Page::Mode | Page::Options => s.title(g),
        Page::Duel => s.select(g, 0),
        Page::Party => s.party(g),
        Page::Briefing => s.briefing(g),
        Page::Select(i) => s.select(g, i),
        Page::Battle => {
            if let Some(f) = &g.game {
                let shown = f.displayed();
                for shot in shown.shots.iter().flatten() {
                    if let Some(c) = camera {
                        s.shot(c, shot.place, [w, h]);
                    }
                }
                if let (Some(c), Some(hit)) = (camera, shown.impact) {
                    s.impact(c, hit, [w, h]);
                }
                if let Some(c) = camera.filter(|_| shown.players.len() > 2) {
                    s.tags(c, &g.party, f, &shown, [w, h]);
                }
                s.hud(g, f);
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
        Page::Clear => {
            s.header("ARCADE CLEAR", format!("{}    10 / 10", NAMES[g.picks[0].id]));
            s.footer(format!("SCORE   {:07}         START / Enter   Return to title", g.arcade_score));
        }
    }
    s.list
}
