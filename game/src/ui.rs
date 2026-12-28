//! The screen uses a 960 x 540 safe area. The arena fills the display.
use crate::{
    Divide, MENU, NAMES, Page,
    fight::{Fight, Mode, Phase},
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
    fn footer(&mut self, text: impl Into<String>) {
        let [x, _, w, h] = self.screen();
        self.rect([x, 220. + h * 0.5, w, 50.], NAVY);
        self.rect([x, 220. + h * 0.5, w, 1.], CYAN);
        self.center(245. + h * 0.5, 16., text, WHITE);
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
    fn title(&mut self, g: &Divide) {
        self.rect(self.screen(), DARK);
        self.image(2, self.screen());
        self.rect(self.screen(), [0, 9, 23, 116]);
        if g.page == Page::Title {
            self.image(1, [237., 62., 486., 334.]);
            let pulse = ((g.clock as f32 * 0.066).sin() * 30.) as i16;
            self.ribbon([342., 412., 276., 44.], 12., [255, (193 + pulse) as u8, 66, 255]);
            self.center(434., 23., "PRESS START", DARK);
            self.center(500., 15., "ENTER   Menu       J   Demo       K   Quick fight", WHITE);
        } else {
            self.image(1, [74., 139., 376., 259.]);
            self.text(543., 108., 17., "SELECT MODE", CYAN, Align::Left);
            self.choices(540., 143., &MENU, g.cursor);
            self.footer("Arrows   Move       Enter   Confirm       Esc   Back");
        }
    }
    fn select(&mut self, g: &Divide, side: usize) {
        let p = g.picks[side];
        let who = if side == 0 {
            "PLAYER 1"
        } else if g.cursor == 2 {
            "PLAYER 2"
        } else {
            "CPU"
        };
        self.header("SELECT FIGHTER", MENU[g.cursor]);
        self.rect([405., 100., 532., 352.], NAVY);
        self.text(426., 133., 20., who, CYAN, Align::Left);
        self.text(911., 133., 18., format!("COSTUME 0{}", p.costume + 1), FAINT, Align::Right);
        for (i, name) in NAMES.iter().enumerate() {
            let x = 426. + 82. * (i % 6) as f32;
            let y = 164. + 105. * (i / 6) as f32;
            let on = i == p.id;
            self.rect([x, y, 78., 100.], if on { GOLD } else { [28, 47, 69, 255] });
            self.rect([x + 3., y + 3., 72., 72.], if on { [114, 85, 43, 255] } else { DARK });
            self.image(11 + i as u32, [x - 4., y + 5., 86., 70.]);
            self.text(x + 39., y + 86., 16., *name, if on { DARK } else { WHITE }, Align::Center);
        }
        self.text(426., 410., 30., NAMES[p.id], GOLD, Align::Left);
        if side == 1 {
            self.text(910., 410., 17., format!("P1   {}", NAMES[g.picks[0].id]), WHITE, Align::Right);
        }
        self.footer("Arrows   Move      U / I   Costume      Enter   Confirm      Esc   Back");
    }
    fn hud(&mut self, g: &Divide, f: &Fight) {
        let margin = self.y;
        self.y = 0.;
        for (i, p) in f.players.iter().enumerate() {
            let left = i == 0;
            let dir = if left { 1. } else { -1. };
            let color = if left { CYAN } else { GOLD };
            let x = if left { 35. } else { 556. };
            self.ribbon([x - 4., 20., 377., 55.], dir * 10., NAVY);
            self.ribbon([x, 25., 369., 16.], dir * 4., [102, 45, 54, 255]);
            let hp = 369. * f32::from(p.hp) * 0.01;
            if hp > 0. {
                self.ribbon([if left { x + 369. - hp } else { x }, 25., hp, 16.], dir * 4., color);
            }
            for k in 1..10 {
                self.ribbon([x + 36.9 * k as f32, 25., 1., 16.], dir * 4., NAVY);
            }
            let edge = if left { x + 4. } else { x + 365. };
            let align = if left { Align::Left } else { Align::Right };
            self.text(edge, 58., 20., NAMES[p.fighter], WHITE, align);
            for k in 0..2 {
                let x = if left { x + 334. + k as f32 * 16. } else { x + 8. + k as f32 * 16. };
                self.ribbon([x, 52., 11., 11.], dir * 3., if k < f.wins[i] { color } else { [70, 83, 101, 255] });
            }
            if p.combo > 1 {
                self.text(edge, 104., 20., format!("{} HIT", p.combo), color, align);
            }
        }
        self.rect([428., 13., 104., 68.], NAVY);
        let time = if f.mode == Mode::Practice { "--".to_owned() } else { format!("{:02}", f.time.div_ceil(60)) };
        self.center(37., 35., time, if f.time <= 600 { GOLD } else { WHITE });
        self.center(67., 13., format!("ROUND {}", f.round), FAINT);
        self.y = margin;
        if f.paused {
            self.rect(self.screen(), [3, 6, 15, 165]);
            self.center(144., 30., "PAUSED", WHITE);
            self.choices(325., 190., &["RESUME", "SELECT FIGHTER", "TITLE"], g.pause_choice);
            self.center(378., 16., "Enter   Confirm       J   Restart match", WHITE);
            return;
        }
        match f.phase {
            Phase::Ready(t) => {
                let label = if t <= 22 { "FIGHT".into() } else { format!("ROUND {}", f.round) };
                self.ribbon([333., 218., 286., 64.], 13., NAVY);
                self.center(249., 37., label, GOLD);
            }
            Phase::Result(n) => {
                let label = if f.winner().is_none() {
                    "DRAW".into()
                } else if n < 45 {
                    if f.ring_out {
                        "RING OUT"
                    } else if f.time == 0 {
                        "TIME UP"
                    } else {
                        "K.O."
                    }
                    .into()
                } else {
                    format!("{} WINS", NAMES[f.players[f.winner().unwrap_or_default()].fighter])
                };
                self.ribbon([293., 210., 360., 65.], 14., NAVY);
                self.center(242., 36., label, GOLD);
                if f.finished() && n >= 45 && f.mode != Mode::Demo {
                    self.footer(if f.mode == Mode::Arcade && f.wins[0] == 2 {
                        "Enter   Advance"
                    } else {
                        "Enter   Rematch       Esc   Title"
                    });
                }
            }
            _ => {}
        }
        let caption = match f.mode {
            Mode::Arcade => format!("ARCADE   {:02} / 10", g.bout + 1),
            Mode::Practice => "PRACTICE".into(),
            Mode::Versus => "VS PLAYER".into(),
            Mode::Solo => "VS CPU".into(),
            Mode::Demo => "DEMO    Enter to play".into(),
        };
        if !(matches!(f.phase,Phase::Result(n) if n>=45) && f.finished() && f.mode != Mode::Demo) {
            let bottom = margin / self.scale;
            self.rect([345., 498. + bottom, 270., 31.], NAVY);
            self.center(513. + bottom, 15., caption, WHITE);
        }
    }

    fn impact(&mut self, scene: &Scene, hit: crate::fight::Impact, [w, h]: [f32; 2]) {
        let eye = Vec3::from(scene.eye);
        let forward = (Vec3::from(scene.target) - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let spot = Vec3::new(hit.point.x, if hit.low { 0.42 } else { 1.4 }, hit.point.y) - eye;
        let k = 0.5 * h / (spot.dot(forward) * (scene.fov * 0.5).tan());
        let c = Vec2::new(w, h) * 0.5 + Vec2::new(spot.dot(right), -spot.dot(right.cross(forward))) * k;
        let a = hit.age as f32;
        for i in 0..14 {
            let d = Vec2::from_angle(i as f32 * 2.4) * (1. + (i % 3) as f32 * 0.44) * self.scale;
            let ends = [c + d * (a * 2.3), c + d * (a * 1.5 + 14.)].map(|v| v.to_array());
            let mut color = if i % 2 == 0 {
                WHITE
            } else if hit.blocked {
                CYAN
            } else {
                GOLD
            };
            color[3] = 255 - hit.age * 17;
            self.list.push(Draw::Line { ends, width: 2.8 * self.scale, color });
        }
    }
}

pub fn draw(g: &Divide, [w, h]: [f32; 2], slot: u16, camera: Option<&Scene>) -> Vec<Draw> {
    let scale = (w / 960.).min(h / 540.).max(0.01);
    let mut s = Canvas { scale, x: (w - 960. * scale) * 0.5, y: (h - 540. * scale) * 0.5, list: vec![] };
    match g.page {
        Page::Title | Page::Mode => s.title(g),
        Page::Select(i) => s.select(g, i),
        Page::Battle => {
            if let Some(f) = &g.game {
                if let (Some(c), Some(hit)) = (camera, f.impact) {
                    s.impact(c, hit, [w, h]);
                }
                s.hud(g, f);
            }
        }
        Page::Arena => {
            s.header("SELECT ARENA", format!("{}   VS   {}", NAMES[g.picks[0].id], NAMES[g.picks[1].id]));
            s.rect([363., 413., 234., 50.], NAVY);
            s.center(438., 21., format!("<   ARENA {:02}   >", g.arena + 1), GOLD);
            s.footer("Arrows   Change arena       Enter   Fight       Esc   Back");
        }
        Page::Gallery => {
            let p = g.picks[0];
            s.header(
                NAMES[p.id],
                format!("MOTION {slot:03}     {} / {}     ARENA {:02}", g.clip + 1, g.data.model(p).clips, g.arena + 1),
            );
            s.footer(format!(
                "Arrows   Orbit / Zoom     U / I   Motion     J   {}     K   Arena     Esc   Back",
                if g.paused { "Play" } else { "Pause" }
            ));
        }
        Page::Clear => {
            s.header("ARCADE CLEAR", format!("{}    10 / 10", NAMES[g.picks[0].id]));
            s.footer("Enter   Return to title");
        }
    }
    s.list
}
