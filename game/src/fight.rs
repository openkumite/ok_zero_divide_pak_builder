//! Matches by the disc's rules, 30 steps a second; the picture is drawn between two steps. All blows use the
//! same step. Three or four fighters are this game's own: each of them fights one other by the same rules, and its blows
//! hit every opponent they reach.
use crate::{
    cpu::Cpu,
    effects::{self, Effects},
    player::{ARMOR, EDGE, FULL, MOST, PARTS, Player, Reaction, Ring, facing, heading},
    rules::{Clip, Move, Rules, Throw, UNIT, pad},
};
use anyhow::{Result, ensure};
use glam::{Vec2, Vec3};
use kumite_sdk::{Input, Key, button::*};
use std::{collections::VecDeque, f32::consts::FRAC_PI_2, sync::Arc};

pub mod guest;

pub const CLOCK: u16 = 60 * 60;
/// The ticks left of a round's opening when it is still dark, from the first picture and from GO on.
pub const READY: u16 = SET + 13;
pub const SET: u16 = 146 + GO;
pub const GO: u16 = 30;
/// The ticks from the end of a round to the winner's pose, to the word over it, and to the next round.
pub const POSE: u16 = 150;
pub const WINNER: u16 = 290;
pub const OVER: u16 = 348;
/// After a fall: when the picture leaves the fallen one for the winner, the steps from the landing to that, and the next
/// round if it ended by the fall itself.
pub const CUT: u16 = 229;
const LYING: u16 = 63;
const OUT: u16 = CUT + 226;
/// The two bosses of the arcade speak while the camera comes, and when they are beaten for good: the ticks of their
/// openings, when their last words start, and when those are over.
const SPEECH: [[u16; 3]; 2] = [[974, 214, 1194], [1757, 226, 790]];
/// When TIME OVER shows; DRAW, also after a K.O. of both; and the end of a round that nobody won.
pub const TIMEOUT: [u16; 2] = [6, 126];
pub const DRAW: [u16; 2] = [136, 256];
const DRAWN: u16 = 260;
/// How high the water stands on the fifth ring.
const WATER: f32 = 0.37;
/// The pose of the winner.
pub const PROUD: u16 = 0xd9;
/// The longest wait for the end of the winner's last move.
const PATIENCE: u16 = 300;
/// When the beaten one starts to dissolve, and for how long.
pub const GONE: [u16; 2] = [72, 90];
/// Armour of a level below this is broken: the diagram shows it red.
pub const BROKEN: u8 = 3 << 4;
/// The tick after a knock-out that one who fell out of the ring is at when it lands.
const LANDED: u16 = 54;
/// The ground around the ring, in units; that of the sixth and the eighth arena is higher.
const ABYSS: f32 = -6000.;
const NEAR: [(usize, f32); 2] = [(5, -3640.), (7, -3960.)];
/// Where a fall is seen from: metres out of the ring from the one who falls, and above its floor.
const OUTSIDE: [f32; 2] = [8., 2.3];
pub fn seen(from: Vec2, push: i32) -> Vec3 {
    let at = from + facing(push) * OUTSIDE[0];
    Vec3::new(at.x, OUTSIDE[1], at.y)
}
/// The arena that stands in water.
const SEA: usize = 4;
/// The tenth arena floats in nothing, and its ring is far smaller (measured in the running game).
pub const GRID: usize = 9;
pub const SMALL: f32 = 1365. * UNIT;
/// The buttons of the pad: square guards, cross kicks, circle punches, triangle grabs. TARGET takes the next opponent.
pub const GUARD: u16 = 1 | SHOULDERS[3];
pub const GRAB: u16 = 2;
pub const KICK: u16 = 4;
pub const PUNCH: u16 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    Arcade,
    Solo,
    Versus,
    Practice,
    Demo,
    /// Up to four, here or in a room.
    Party,
}

#[derive(Clone, Copy)]
pub struct Impact {
    pub point: Vec3,
    pub blocked: bool,
    pub heavy: bool,
    pub age: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready(u16),
    Play,
    Result(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Response {
    Hit,
    Counter,
    Blocked,
    /// A guard broken open.
    Broken,
    Throw,
}

/// A throw under way: its step, and the steps the thrower takes to its place.
#[derive(Clone, Copy)]
pub struct Hold {
    pub by: usize,
    pub on: usize,
    id: u16,
    pub throw: usize,
    walk: Option<(Vec2, i32, u16)>,
    pub tick: u16,
    damage: [i32; 2],
}

/// WILD3's three shots, from the table at 0x800b1278: life, balance, launch, pitch and the volume that hits.
const SHOTS: [([i32; 2], [i16; 2], i32, i16); 3] =
    [([45, 240], [48, 768], 0, 0), ([10, 90], [48, 256], 341, 9), ([40, 240], [32, 640], 0, 6)];
/// What part of a blow goes through what is left of the armour.
const PLATES: [i32; 8] = [3, 3, 3, 4, 5, 6, 7, 8];
const SHOT_RADIUS: f32 = 100.;
/// How many steps a long combo is told: five times four, with pauses as long.
const PRAISE: u8 = 36;
/// DRACO's breaths, from 0x800b1338 on: the way ahead and up, the launch and the volume that hits.
const BREATHS: [(Vec2, [i16; 2], i16); 3] = [
    (Vec2::new(0.996, -0.086), [44, 224], 0),
    (Vec2::new(0.996, 0.96), [44, 224], 0),
    (Vec2::new(0.996, 0.086), [32, 448], 6),
];
const BREATH: [i32; 2] = [3, 20];
const PUFF_RADIUS: f32 = 32.;
/// What a blow or a throw is worth.
fn points([life, balance]: [i32; 2]) -> u32 {
    (life * 100 + balance / 8 * 10).max(0) as u32
}
/// A puff of a breath: it hurts once.
#[derive(Clone, Copy)]
struct Puff {
    by: usize,
    kind: usize,
    heading: i32,
    place: Vec3,
    speed: Vec3,
    age: u8,
    /// Steps until it stands still.
    stop: u8,
}
#[derive(Clone, Copy)]
pub struct Shot {
    pub place: Vec3,
    heading: i32,
    kind: usize,
    speed: f32,
    pub age: u8,
}
impl Shot {
    pub fn way(&self) -> Vec3 {
        let (ahead, pitch) = (facing(self.heading), SHOTS[self.kind].2);
        let fall = if pitch == 0 { 0. } else { (pitch as f32 / 4096. * std::f32::consts::TAU).sin() };
        Vec3::new(ahead.x, -fall, ahead.y)
    }
    /// Where the picture has it between two steps.
    pub fn shown(&self, mix: f32) -> Vec3 {
        self.place - self.way() * self.speed * UNIT * (1. - mix)
    }
}

/// Only the last two seconds of the round are kept. The replay reads
/// snapshots without re-running gameplay, input handling or audio.
#[derive(Clone)]
pub struct Snapshot {
    pub players: Vec<Player>,
    pub impact: Option<Impact>,
    /// The throws, each at its thrower's place.
    pub holds: Vec<Option<Hold>>,
    pub shots: Vec<Option<Shot>>,
    pub effects: Effects,
    /// From the player on the left of the screen to the other.
    pub axis: Vec2,
    /// How far the picture is from the last step to this one.
    pub mix: f32,
    pub ticks: u32,
    pub phase: Phase,
}

#[derive(Clone)]
pub struct Fight {
    pub mode: Mode,
    pub rules: Vec<Arc<Rules>>,
    /// Of each fighter on each.
    pub throws: Vec<Vec<Arc<Vec<Throw>>>>,
    pub players: Vec<Player>,
    /// The first and the third fight the others.
    pub teams: bool,
    /// The seats people play in a [`Mode::Party`].
    pub humans: usize,
    /// Of each side.
    pub wins: Vec<u8>,
    pub score: [u32; MOST],
    pub phase: Phase,
    pub time: u16,
    pub limit: u16,
    pub goal: u8,
    /// The ticks fought in this match, and what the winner needed for a new record.
    pub clock: u32,
    pub record: Option<u32>,
    /// What the announcer says in this tick.
    pub said: Option<u8>,
    /// Which boss of the arcade the second player is.
    pub boss: Option<usize>,
    /// How long the winner's last move has been waited for.
    late: u16,
    pub armor: bool,
    /// Broken units come off.
    pub breaks: bool,
    /// There is water on the floor.
    pub wet: bool,
    pub ground: f32,
    pub edge: f32,
    pub camera: crate::settings::Camera,
    pub health: [u8; 2],
    /// Which of the two plays against the computer.
    pub seat: usize,
    /// The computer plays both of a versus match.
    pub watch: bool,
    /// A question keeps the end of the round.
    pub hold: bool,
    /// From where it is seen, and for how long, when not from the side.
    pub angle: Option<(crate::reel::Angle, u32)>,
    pub paused: bool,
    /// Ticks of the pause so far.
    pub rest: u32,
    pub impact: Option<Impact>,
    pub holds: Vec<Option<Hold>>,
    pub shots: Vec<Option<Shot>>,
    puffs: Vec<Puff>,
    /// When a breath last sounded as it burned.
    burnt: u32,
    pub effects: Effects,
    pub round: u16,
    pub ticks: u32,
    pub feedback: Option<(usize, Response, i32, u8)>,
    pub skill: u8,
    pub dummy: usize,
    pub guide: bool,
    axis: Vec2,
    history: VecDeque<Snapshot>,
    pub replay: Option<usize>,
    pads: Vec<Vec<u16>>,
    latched: [u16; MOST],
    /// Who held TARGET in the last tick.
    aiming: [bool; MOST],
    before: [u16; MOST],
    pub ring_out: bool,
    quiet: u16,
    pub seed: u32,
    /// The sounds of the blows and the moves in this tick, by their numbers on the disc.
    pub heard: Vec<u8>,
    cpu: [Cpu; MOST],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    None,
    Hit,
    Guard,
    Round,
    Finish(usize),
    Continue,
    Leave,
}

impl Event {
    /// The later of two in one step.
    fn or(self, later: Self) -> Self {
        if later == Self::None { self } else { later }
    }
}

enum Contact {
    Hit { stagger: [u16; 4], fall: [u16; 4], forced: bool, zone: usize },
    Block { guard: [u16; 4], broken: Option<[u16; 4]> },
}

/// What a volume does to the body it touches (the tables from 0x8004ef14 to 0x8004f194). The four moves are those of a
/// blow from ahead, from a side, from behind and from the other side.
fn contact(zone: i16, state: i16, away: bool, airborne: bool, flipped: bool) -> Option<Contact> {
    const STAGGER: [[u16; 4]; 3] = [[0x1d, 0x1e, 0x20, 0x1f], [0x21, 0x22, 0x24, 0x23], [0x25, 0x26, 0x28, 0x27]];
    const CROUCH: [[u16; 4]; 3] = [[0; 4], [0x29, 0x2a, 0x2c, 0x2b], [0x2d, 0x2e, 0x30, 0x2f]];
    const FALL: [[u16; 4]; 3] = [[0x31, 0x33, 0x37, 0x35], [0x31, 0x33, 0x37, 0x35], [0x39, 0x3b, 0x40, 0x3d]];
    let row = usize::try_from(zone / 3).ok()?;
    let state = state & 0x7f;
    if row == 3 {
        let id = [0x51, 0x52][usize::from(matches!(state, 5))] + if flipped { 0xb4 } else { 0 };
        return matches!(state, 4 | 5).then_some(Contact::Hit {
            stagger: [id; 4],
            fall: [id; 4],
            forced: false,
            zone: 2,
        });
    }
    // A guard does not cover the back.
    let state = if away && matches!(state, 2 | 3) { state - 2 } else { state };
    let hit = |stagger: [[u16; 4]; 3]| {
        Some(Contact::Hit { stagger: stagger[row], fall: FALL[row], forced: false, zone: row })
    };
    match (state, row) {
        (0 | 1, _) if airborne => Some(Contact::Hit { stagger: STAGGER[0], fall: FALL[0], forced: true, zone: row }),
        (_, _) if airborne => None,
        (0, _) | (2, 2) => hit(STAGGER),
        (1, 1 | 2) | (3, 1) => hit(CROUCH),
        (2, _) => Some(Contact::Block { guard: [0x17, 0x18, 0x17, 0x19], broken: Some([0x58, 0x58, 0, 0x58]) }),
        (3, 2) => Some(Contact::Block { guard: [0x1a, 0x1b, 0x1a, 0x1c], broken: Some([0x59, 0x59, 0, 0x59]) }),
        _ => None,
    }
}

/// What a blow leaves of a part's armour.
fn worn(plate: u8, life: i32) -> u8 {
    u8::try_from(i32::from(plate) - 2 * life).unwrap_or(0)
}
/// The distance the disc compares (0x800540cc).
fn far(a: Vec3, b: Vec3) -> f32 {
    let d = (a - b).abs();
    let flat = d.x.max(d.y) + d.x.min(d.y) / 4.;
    flat.max(d.z) + flat.min(d.z) / 4.
}

struct Body {
    volumes: Vec<(i16, Vec3, f32)>,
}
impl Body {
    fn new(p: &Player, rules: &Rules, m: &Move, clip: &Clip) -> Self {
        let turned = if m.kind() & 0x2000 != 0 { 2048 } else { 0 };
        let ahead = facing(p.heading + turned);
        let base = p.pos / UNIT;
        let volumes = rules.volumes(clip, p.frame).zip(&rules.radii).map(|((state, [x, y, z]), &r)| {
            let at = Vec3::new(base.x + ahead.y * x + ahead.x * z, p.height + y, base.y - ahead.x * x + ahead.y * z);
            (state, at, f32::from(r))
        });
        Self { volumes: volumes.collect() }
    }
    /// What this body strikes the other with, on what, where, and which volume of the other's.
    fn strikes(&self, other: &Self) -> Option<(i16, i16, Vec3, usize)> {
        let mut both = None;
        for &(zone, at, r) in self.volumes.iter().filter(|v| v.0 >= 0) {
            for (n, &(state, there, size)) in other.volumes.iter().enumerate() {
                if far(at, there) <= r + size {
                    let hit = (zone, state, (at + there) * 0.5 * UNIT, n);
                    if state < 0 {
                        return Some(hit);
                    }
                    both.get_or_insert((zone, 0x80, hit.2, n));
                }
            }
        }
        both
    }
    fn touches(&self, other: &Self) -> bool {
        self.volumes.iter().any(|a| other.volumes.iter().any(|b| far(a.1, b.1) <= a.2 + b.2))
    }
}

#[derive(Clone, Copy)]
struct Blow {
    life: i32,
    balance: i32,
    launch: [i16; 2],
    breaks: u16,
    push: i32,
    side: usize,
}

impl Hold {
    /// The step of the throw that is shown, once the thrower stands in its place.
    pub fn shown(&self, mix: f32) -> Option<f32> {
        (self.walk.is_none() && self.tick > 0).then(|| (f32::from(self.tick) - 2. + mix).max(0.))
    }
}

impl Fight {
    pub fn new(mode: Mode, ids: [usize; 2]) -> Result<Self> {
        Self::among(mode, &ids, false)
    }
    pub fn among(mode: Mode, ids: &[usize], teams: bool) -> Result<Self> {
        ensure!(
            (2..=MOST).contains(&ids.len()) && (!teams || ids.len() == MOST),
            "No match for {} fighters",
            ids.len()
        );
        let rules = ids.iter().map(|&id| Rules::load(id)).collect::<Result<_>>()?;
        let throws = ids.iter().map(|&id| Throw::load(id, ids)).collect::<Result<_>>()?;
        Ok(Self::with(mode, ids, teams, rules, throws))
    }
    fn with(mode: Mode, ids: &[usize], teams: bool, rules: Vec<Arc<Rules>>, throws: Vec<Vec<Arc<Vec<Throw>>>>) -> Self {
        let places: &[[f32; 2]] = match ids.len() {
            2 => &[[-384., 0.], [384., 0.]],
            3 => &[[-560., 320.], [560., 320.], [0., -640.]],
            _ => &[[-520., 420.], [520., 420.], [-520., -420.], [520., -420.]],
        };
        let n = ids.len();
        let spot = |i: usize| Vec2::from(places[i]) * UNIT;
        let foe = |i: usize| if i ^ 1 < n { i ^ 1 } else { 0 };
        Self {
            mode,
            rules,
            throws,
            teams,
            humans: n,
            ring_out: false,
            players: (0..n).map(|i| Player::new(ids[i], spot(i), foe(i), spot(foe(i)))).collect(),
            phase: if mode == Mode::Practice { Phase::Play } else { Phase::Ready(READY) },
            wins: vec![0; if teams { 2 } else { n }],
            score: [0; MOST],
            time: CLOCK,
            limit: CLOCK,
            goal: 2,
            armor: true,
            breaks: false,
            wet: false,
            watch: false,
            ground: ABYSS,
            edge: EDGE,
            camera: Default::default(),
            health: [100; 2],
            seat: 0,
            hold: false,
            angle: None,
            paused: false,
            rest: 0,
            pads: vec![vec![0; 64]; n],
            latched: [0; MOST],
            aiming: [false; MOST],
            before: [0; MOST],
            impact: None,
            holds: vec![None; n],
            shots: vec![None; n],
            puffs: vec![],
            burnt: 0,
            effects: Effects::default(),
            clock: 0,
            record: None,
            said: None,
            boss: None,
            late: 0,
            feedback: None,
            round: 1,
            ticks: 0,
            quiet: 0,
            seed: 9029,
            heard: vec![],
            skill: 4,
            dummy: 0,
            guide: false,
            axis: Vec2::X,
            history: VecDeque::new(),
            replay: None,
            cpu: Default::default(),
        }
    }
    pub fn set_handicap(&mut self, health: [u8; 2]) {
        if self.mode == Mode::Versus {
            self.health = health;
            for (player, percent) in self.players.iter_mut().zip(health) {
                player.hp = FULL * i32::from(percent) / 100;
                player.trailing_hp = player.hp;
            }
        }
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            players: self.players.clone(),
            impact: self.impact,
            holds: self.holds.clone(),
            shots: self.shots.clone(),
            effects: self.effects.clone(),
            axis: self.axis,
            mix: if self.ticks.is_multiple_of(2) { 1. } else { 0.5 },
            ticks: self.ticks,
            phase: self.phase,
        }
    }
    fn record(&mut self) {
        if self.history.len() == 120 {
            self.history.pop_front();
        }
        self.history.push_back(self.snapshot());
    }
    pub fn displayed(&self) -> Snapshot {
        self.replay.and_then(|n| self.history.get(n / 2)).cloned().unwrap_or_else(|| self.snapshot())
    }
    pub fn progress(&self) -> Option<f32> {
        self.replay.map(|n| n as f32 / (self.history.len() * 2) as f32)
    }
    /// The side a fighter is on.
    pub fn side(&self, i: usize) -> usize {
        if self.teams { i % 2 } else { i }
    }
    /// The side that is ahead.
    pub fn winner(&self) -> Option<usize> {
        if let [a, b] = &self.players[..] {
            let [a, b] = [a, b].map(|p| (!p.out, p.hp.max(-1)));
            return (a != b).then_some(usize::from(a < b));
        }
        let mut sides = vec![(false, 0); self.wins.len()];
        for (i, p) in self.players.iter().enumerate().filter(|(_, p)| p.alive()) {
            let side = &mut sides[self.side(i)];
            *side = (true, side.1 + p.hp);
        }
        let best = *sides.iter().max()?;
        let mut ahead = (0..sides.len()).filter(|&s| sides[s] == best);
        ahead.next().filter(|_| ahead.next().is_none())
    }
    /// One side at most still stands.
    fn over(&self) -> bool {
        if self.players.len() == 2 {
            return self.players.iter().any(|p| !p.alive());
        }
        let mut standing = (0..self.players.len()).filter(|&i| self.players[i].alive()).map(|i| self.side(i));
        let first = standing.next();
        standing.all(|s| Some(s) == first)
    }
    pub fn finished(&self) -> bool {
        self.wins.contains(&self.goal)
    }
    fn playing(&self) -> bool {
        self.phase == Phase::Play
    }
    fn live(&self) -> Vec<bool> {
        let (winner, playing) = (self.winner(), self.playing());
        let two = self.players.len() == 2;
        let live = |(i, p): (usize, &Player)| {
            if playing { two || p.alive() } else { winner == Some(self.side(i)) && !p.out && (two || p.hp >= 0) }
        };
        self.players.iter().enumerate().map(live).collect()
    }
    fn ring(&mut self) -> Ring<'_> {
        let mut live = self.live();
        // Who still falls after the one they knocked out does not get up in the air.
        for (live, p) in live.iter_mut().zip(&self.players) {
            *live &= p.sunk == 0. || p.sunk == self.ground;
        }
        Ring {
            players: &mut self.players,
            edge: self.edge,
            rules: self.rules.iter().map(|r| &**r).collect(),
            history: self.pads.iter().map(|p| &p[..]).collect(),
            live,
            shot: self.shots.iter().map(Option::is_some).collect(),
        }
    }
    /// Whom each of more than two fights: the one its player picked, or the nearest opponent, changed between moves and
    /// not for a small difference.
    fn aim(&mut self) {
        for i in 0..self.players.len() {
            let p = &self.players[i];
            let free = self.rules[i].get(p.id).is_some_and(|m| m.kind() & 1 != 0);
            let old = &self.players[p.foe];
            if p.bound || !p.alive() || !(free || old.out) {
                continue;
            }
            let far = |j: usize| self.players[j].pos.distance(p.pos);
            let others = (0..self.players.len()).filter(|&j| self.side(j) != self.side(i) && self.players[j].alive());
            let after = others.clone().find(|&j| j > p.foe).or_else(|| others.clone().next());
            let Some(near) = others.min_by(|&a, &b| far(a).total_cmp(&far(b))) else { continue };
            let closer = !old.alive() || (!p.picked && far(near) < far(p.foe) * 0.65);
            let (foe, picked) = match after {
                Some(j) if p.next => (j, true),
                _ if closer => (near, false),
                _ => (p.foe, p.picked),
            };
            let p = &mut self.players[i];
            if foe != p.foe {
                p.swing = 16;
            }
            (p.foe, p.picked, p.next) = (foe, picked, false);
        }
        for i in 0..self.players.len() {
            let to = self.players[self.players[i].foe].pos;
            let free = self.rules[i].get(self.players[i].id).is_some_and(|m| m.kind() & 1 != 0);
            let p = &mut self.players[i];
            if p.swing > 0 && free && !p.bound {
                p.swing -= 1;
                p.face(to);
                let turn = (p.toward - p.heading + 2048).rem_euclid(4096) - 2048;
                p.heading = (p.heading + turn.clamp(-320, 320)).rem_euclid(4096);
            }
        }
    }
    /// The line along which the screen shows them.
    fn line(&self) -> Option<(Vec2, f32)> {
        if let [a, b] = &self.players[..] {
            return Some(((b.pos - a.pos).normalize_or(self.axis), 0.35));
        }
        let standing: Vec<_> = self.players.iter().filter(|p| p.alive()).map(|p| p.pos).collect();
        let mid = standing.iter().sum::<Vec2>() / standing.len().max(1) as f32;
        let [mut x, mut y, mut both] = [0f32; 3];
        for d in standing.iter().map(|p| *p - mid) {
            (x, y, both) = (x + d.x * d.x, y + d.y * d.y, both + d.x * d.y);
        }
        // Slower the less they stand in a line: the sides of the screen must not jump about.
        let clear = ((x - y).powi(2) + 4. * both * both).sqrt() / (x + y).max(0.01);
        (standing.len() > 1).then(|| (Vec2::from_angle(0.5 * (2. * both).atan2(x - y)), 0.12 * clear))
    }
    fn look(&mut self) {
        for i in 0..self.players.len() {
            let to = self.players[self.players[i].foe].pos;
            self.players[i].face(to);
        }
        // The camera follows the shorter way round, so a jump over the opponent swaps the sides of the screen.
        if let Some((mut line, pace)) = self.line() {
            if line.dot(self.axis) < 0. {
                line = -line;
            }
            self.axis = self.axis.lerp(line, pace).normalize_or(line);
        }
        for p in &mut self.players {
            let ahead = facing(p.heading).dot(self.axis);
            if ahead.abs() > 0.2 {
                p.mirrored = ahead < 0.;
            }
        }
    }

    fn step(&mut self) -> Event {
        let count = self.players.len();
        if count > 2 {
            self.aim();
        }
        self.look();
        for p in &mut self.players {
            p.flash.1 = p.flash.1.saturating_sub(1);
            p.trailing_hp = (p.trailing_hp - 4).max(p.hp);
        }
        self.effects.step();
        let mut event = Event::None;
        // Those in a throw do nothing else in this step.
        let bound: Vec<_> = self.players.iter().map(|p| p.bound).collect();
        for h in self.holds.clone().into_iter().flatten() {
            event = event.or(self.holding(h));
            self.hear(h.by);
        }
        if bound.iter().all(|&b| b) {
            return event;
        }
        let free: Vec<_> = (0..count).filter(|&i| !bound[i]).collect();
        for &i in &free {
            if self.players[i].out {
                self.fall(i);
            } else {
                self.ring().step(i);
                self.hear(i);
            }
        }
        self.look();
        for i in 0..self.players.len() {
            let (foe, rules) = (&self.players[self.players[i].foe], &self.rules[self.players[i].foe]);
            let reels = foe.reaction.is_some() || rules.get(foe.id).is_some_and(|m| m.flags() & 0x10 != 0);
            let p = &mut self.players[i];
            p.praise.1 = p.praise.1.saturating_sub(1);
            if p.combo > 0 && !reels {
                if p.combo > 2 {
                    p.praise = (p.combo, PRAISE);
                }
                p.combo = 0;
            }
        }
        for &i in &free {
            // A throw that hurts on landing.
            if let Some(damage) = self.players[i].landed.take() {
                self.hurt(self.players[i].thrower, i, damage);
            }
        }
        let shot = self.shoot(&bound).or(self.breathe(&bound));
        event = event.or(shot);
        if shot == Event::None {
            event = event.or(self.strike(&bound));
        }
        for &i in &free {
            self.edge(i);
        }
        for &i in &free {
            if let Some((id, wait)) = self.players[i].grab {
                if wait > 0 {
                    self.players[i].grab = Some((id, wait - 1));
                    continue;
                }
                self.players[i].grab = None;
                if self.ring().grabs(i, id).is_ok() {
                    self.seize(i, id);
                }
            }
        }
        self.glow();
        event
    }

    fn hear(&mut self, i: usize) {
        let p = &self.players[i];
        let sound = self.rules[i].get(p.id).and_then(Move::sound);
        self.heard.extend(sound.filter(|s| p.tick == s.1 + 1).map(|s| s.0));
    }
    /// The sparks of broken units, and the splashes.
    fn glow(&mut self) {
        for i in 0..self.players.len() {
            let p = self.players[i];
            if p.bound || p.out {
                continue;
            }
            let broken = |n: usize| self.breaks && p.armor[self.rules[i].parts[n]] < BROKEN;
            let turn = (self.ticks / 2) as usize;
            let splash = self.wet && (turn + i * 2).is_multiple_of(4);
            if !splash && !(self.breaks && turn.is_multiple_of(4)) {
                continue;
            }
            let Some(body) = self.body(i) else { continue };
            if splash {
                // Where something of them is in the water.
                let low: Vec<_> =
                    body.volumes.iter().filter(|v| v.1.y * UNIT < WATER + 0.2).map(|v| v.1 * UNIT).collect();
                if let Some(at) = low.get(turn / 4 % low.len().max(1)) {
                    self.effects.add(effects::FOAM, Vec3::new(at.x, WATER, at.z), Vec3::ZERO);
                }
            }
            let loose: Vec<_> = (0..body.volumes.len()).filter(|&n| turn.is_multiple_of(4) && broken(n)).collect();
            if let Some(&n) = loose.get(turn / 4 % loose.len().max(1)) {
                self.effects.leak(body.volumes[n].1 * UNIT);
            }
        }
    }
    fn body(&self, i: usize) -> Option<Body> {
        let p = &self.players[i];
        let m = self.rules[i].get(p.id)?;
        Some(Body::new(p, &self.rules[i], m, self.rules[i].clip(m)?))
    }
    /// The blows and the bodies of this step (0x8004f19c).
    fn strike(&mut self, bound: &[bool]) -> Event {
        let before = self.players.clone();
        let body = |(i, p): (usize, &Player)| {
            let barred = bound[i] || p.ledge.is_some() || !p.alive();
            let passes = self.rules[i].get(p.id).is_some_and(|m| m.kind() & 0x80 != 0);
            if barred || passes { None } else { self.body(i) }
        };
        let bodies: Vec<_> = before.iter().enumerate().map(body).collect();
        let mut event = Event::None;
        for i in 0..before.len() {
            for j in i + 1..before.len() {
                let (Some(a), Some(b)) = (&bodies[i], &bodies[j]) else { continue };
                let e = if self.side(i) == self.side(j) { Event::None } else { self.clash([i, j], [a, b], &before) };
                if e == Event::None && a.touches(b) {
                    self.part(i, j);
                }
                event = event.or(e);
            }
        }
        event
    }
    /// The blows of two on each other.
    fn clash(&mut self, pair: [usize; 2], [a, b]: [&Body; 2], before: &[Player]) -> Event {
        let mut hits = [a.strikes(b), b.strikes(a)];
        for (n, hit) in hits.iter_mut().enumerate() {
            let (i, j) = (pair[n], pair[1 - n]);
            let m = self.rules[i].get(before[i].id);
            if m.is_none_or(|m| m.class() & 0x8000 == 0 || m.id() == before[j].taken[i]) {
                *hit = None;
            }
        }
        let life = pair.map(|i| self.rules[i].get(before[i].id).map_or(0, |m| m.life()));
        if hits.iter().all(Option::is_some) && life[0] != life[1] {
            // The harder blow of two wins; equal ones trade.
            hits[usize::from(life[0] > life[1])] = None;
        }
        let mut event = Event::None;
        for n in 0..2 {
            let (i, j) = (pair[n], pair[1 - n]);
            let rules = self.rules[i].clone();
            let (Some((zone, state, at, part)), Some(m)) = (hits[n], rules.get(before[i].id)) else { continue };
            let side = if zone == 9 { 0 } else { zone as usize % 3 };
            let blow = Blow {
                life: m.life(),
                balance: m.balance(),
                launch: m.launch(),
                breaks: m.breaks(),
                push: before[i].heading + if before[i].quarter == 1 { 2048 } else { 0 } + [0, -192, 192][side],
                side,
            };
            match self.land([i, j], &before[j], zone, state, (at, self.rules[j].parts[part]), blow) {
                Event::None => {}
                e => {
                    self.players[j].taken[i] = m.id();
                    if e == Event::Hit {
                        let times = u32::from(self.players[i].combo) * 3 - 2;
                        self.add(i, points([m.life(), m.balance()]) * times);
                    }
                    event = e;
                }
            }
        }
        event
    }
    /// A blow of `i` on `j`, who was `b`, at a place and a part of the body.
    fn land(
        &mut self,
        [i, j]: [usize; 2],
        b: &Player,
        zone: i16,
        state: i16,
        (at, part): (Vec3, usize),
        blow: Blow,
    ) -> Event {
        let rules = self.rules[j].clone();
        let from = &self.players[i];
        // One who looks at another opponent does not guard against this one behind it.
        let b = if b.foe == i { *b } else { b.seen(from.pos) };
        let toward = if from.foe == j { from.toward } else { heading(b.pos - from.pos) };
        let Some(theirs) = rules.get(b.id) else { return Event::None };
        let Some(contact) = contact(zone, state, b.away, !b.grounded(), theirs.kind() & 0x2000 != 0) else {
            return Event::None;
        };
        // The quarter the blow comes from, as the side of the attack turns it.
        let from = ((toward + 2048 - b.heading + 512).rem_euclid(4096) >> 10) as usize;
        let quarter = (from + [0, 3, 1][blow.side]) % 4;
        self.quiet = 0;
        let target = &mut self.players[j];
        target.push = blow.push.rem_euclid(4096);
        let (stagger, fall, forced, zone) = match contact {
            Contact::Block { guard, broken } => {
                let bit = if guard[0] == 0x17 { 2 } else { 4 };
                let broken = broken.map(|b| b[quarter]).filter(|&id| blow.breaks & bit != 0 && id != 0);
                if let Some(id) = broken.or((theirs.flags() & 8 == 0).then_some(guard[quarter])) {
                    target.reaction = Some(Reaction { id, damage: blow.life, launch: None });
                }
                let response = if broken.is_some() { Response::Broken } else { Response::Blocked };
                self.feedback = Some((i, response, 0, 32));
                self.impact = Some(Impact { point: at, blocked: true, heavy: broken.is_some(), age: 0 });
                self.effects.guard(at);
                self.heard.push(effects::GUARDED);
                return Event::Guard;
            }
            Contact::Hit { stagger, fall, forced, zone } => (stagger, fall, forced, zone),
        };
        let airborne = !b.grounded();
        let counter = theirs.class() & 0x8001 == 0x8001;
        // In eighths of the damage.
        let bonus = match (b.away, counter, airborne) {
            (true, _, false) | (false, true, false) => 4,
            (true, _, true) => 5,
            (false, true, true) => 6,
            (false, false, true) => 3,
            _ => 0,
        };
        let mut life = blow.life + blow.life * bonus / 8;
        if self.armor {
            let plate = &mut target.armor[part];
            *plate = worn(*plate, life);
            life += life / PLATES[usize::from(*plate >> 4)];
            target.flash = (part, 16);
        }
        target.hp = (target.hp - life).max(if self.mode == Mode::Practice { 0 } else { -1 });
        target.balance -= blow.balance + blow.balance * bonus * 3 / 16;
        let ground = stagger == fall;
        let down = !ground && (forced || target.hp <= 0 || target.balance <= 0 || theirs.flags() & 0x1000 != 0);
        let (id, launch) = if !down {
            (stagger[quarter], None)
        } else if blow.breaks & 1 != 0 {
            (target.height, target.lift) = (0., 0.);
            (0x5f, Some([0; 2]))
        } else {
            (fall[quarter], Some(blow.launch))
        };
        if down {
            target.marks |= 0x4000;
        }
        target.reaction = Some(Reaction { id, damage: life, launch });
        let combo = if theirs.flags() & 0x10 != 0 { self.players[i].combo.saturating_add(1) } else { 1 };
        self.players[i].combo = combo;
        self.feedback = Some((i, if counter { Response::Counter } else { Response::Hit }, life, 38));
        self.impact = Some(Impact { point: at, blocked: false, heavy: down, age: 0 });
        self.heard.push(match zone {
            _ if ground => effects::GROUND,
            _ if down => effects::FELLED,
            2 => effects::LOW,
            _ => effects::HIT,
        });
        self.effects.hit(at, down);
        if counter {
            self.effects.tear(j, part, at, facing(blow.push));
        }
        Event::Hit
    }
    /// Bodies do not share a place (0x800504a4).
    fn part(&mut self, a: usize, b: usize) {
        let pair = [a, b];
        let gap = self.players[a].pos.distance(self.players[b].pos) / UNIT;
        let airborne = pair.iter().any(|&i| !self.players[i].grounded());
        let by = match gap {
            _ if airborne && gap < 512. => (512. - gap) / 8. + 8.,
            0. ..128. => (128. - gap) * 4. + 32.,
            128. ..256. => 256. - gap + 16.,
            256. ..512. => (512. - gap) / 8. + 4.,
            _ => 3.,
        };
        let line = (self.players[b].pos - self.players[a].pos).normalize_or(self.axis);
        let of = |i: usize| self.rules[i].get(self.players[i].id).map_or((0, 0), |m| (m.flags(), m.kind()));
        let both = pair.map(of);
        let moves = |i: usize| {
            let (own, other) = (both[i], both[1 - i]);
            // One in the air or reeling gives way alone.
            let yields = own.0 & 2 != 0 || (other.0 & 2 == 0 && other.0 & 0x10 != 0 && own.0 & 0x10 == 0);
            !yields && own.1 & 0x10 == 0
        };
        let moved = [moves(0), moves(1)];
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            if moved[i] {
                self.players[pair[i]].pos += line * side * by * UNIT;
            }
        }
    }
    /// The ring's edge (0x80041c38).
    fn edge(&mut self, i: usize) {
        // Of two only one can hang on. More would knock each other out too soon.
        let two = self.players.len() == 2;
        let other = &self.players[self.players[i].foe];
        let (gone, hanging) = (two && other.out, two && other.ledge.is_some());
        let playing = self.playing();
        let edge = self.edge;
        let p = &mut self.players[i];
        if p.pos.abs().max_element() < edge || p.ledge.is_some() || p.out {
            return;
        }
        // Carried on by its blow, the winner follows the one it knocked out.
        if gone && !playing && p.hp >= 0 {
            if p.sunk == self.ground {
                return;
            }
            // (XTAL stays upright and raises no dust)
            let falls = p.fighter != 9;
            let first = p.sunk == 0.;
            p.sunk = (p.sunk - (16. * -p.sunk).sqrt() - 4.).max(self.ground);
            if first {
                p.push = heading(p.pos);
            }
            p.pos += facing(p.push) * 16. * UNIT;
            if falls && p.sunk == self.ground {
                let at = Vec3::new(p.pos.x, self.ground * UNIT, p.pos.y);
                self.effects.land(at, seen(p.pos, p.push));
                self.heard.push(effects::FELLED);
            }
            if first && falls {
                let id = if p.away { 0x43 } else { 0x42 };
                self.ring().start(i, id);
            }
            return;
        }
        if self.mode == Mode::Practice || (!playing && p.hp >= 0) {
            p.pos = p.pos.clamp(Vec2::splat(-edge + 0.01), Vec2::splat(edge - 0.01));
            return;
        }
        if gone || (p.grounded() && p.hp >= 0 && !hanging) {
            self.ring().hang(i);
        } else {
            p.out = true;
            p.push = heading(p.pos);
            p.speed = 16.;
            let lift = p.lift.max(0.);
            p.reaction = None;
            if !two {
                p.hp = -1;
            }
            self.ring_out = two && p.hp >= 0;
            let id = if p.away { 0x43 } else { 0x42 };
            self.ring().start(i, id);
            let p = &mut self.players[i];
            (p.lift, p.gravity) = (lift, 5242. / 65536. * 100.);
        }
    }
    fn fall(&mut self, i: usize) {
        let p = &mut self.players[i];
        p.remember();
        p.tick = p.tick.saturating_add(1);
        if p.height > self.ground {
            p.pos += facing(p.push) * 16. * UNIT;
            p.height = (p.height + p.lift).max(self.ground);
            p.lift -= p.gravity;
            if p.height == self.ground {
                let at = Vec3::new(p.pos.x, self.ground * UNIT, p.pos.y);
                self.effects.land(at, seen(p.pos, p.push));
                self.heard.push(effects::FELLED);
            }
        } else {
            p.rest = p.rest.saturating_add(1);
        }
    }

    /// The shot of `i` leaves and goes on.
    fn fly(&mut self, i: usize) {
        let p = self.players[i];
        if p.tick == 1
            && let Some(m) = self.rules[i].get(p.id)
            && m.shoots()
            && m.extra() < SHOTS.len()
        {
            let ahead = facing(p.heading);
            let at = p.pos + ahead * 256. * UNIT;
            let place = Vec3::new(at.x, (p.height + if m.extra() == 2 { 120. } else { 400. }) * UNIT, at.y);
            self.shots[i] = Some(Shot { place, heading: p.heading, kind: m.extra(), speed: 32., age: 0 });
        }
        let Some(mut s) = self.shots[i] else { return };
        s.speed = (s.speed + 8.).min(256.);
        if s.age % 2 == 0 {
            self.effects.add(effects::TRAIL, s.place - s.way() * 64. * UNIT, Vec3::ZERO);
        }
        s.place += s.way() * s.speed * UNIT;
        s.age += 1;
        let over = s.place.y < 0. || s.age >= 90 || s.place.x.abs().max(s.place.z.abs()) > self.edge;
        self.shots[i] = (!over).then_some(s);
    }
    fn shoot(&mut self, bound: &[bool]) -> Event {
        let mut event = Event::None;
        for i in (0..self.players.len()).filter(|&i| !bound[i]) {
            self.fly(i);
            let Some(s) = self.shots[i] else { continue };
            let ([life, balance], launch, _, zone) = SHOTS[s.kind];
            let blow = Blow { life, balance, launch, breaks: 0, push: s.heading, side: 0 };
            let e = self.reach(i, s.place, SHOT_RADIUS, zone, blow, bound);
            if e != Event::None {
                self.effects.blast(s.place);
                self.shots[i] = None;
                event = e;
            }
        }
        event
    }
    /// What flies off `i` hits the first one it touches.
    fn reach(&mut self, i: usize, place: Vec3, radius: f32, zone: i16, blow: Blow, bound: &[bool]) -> Event {
        for j in 0..self.players.len() {
            let victim = self.players[j];
            if self.side(i) == self.side(j) || bound[j] || victim.ledge.is_some() || !victim.alive() {
                continue;
            }
            let Some(body) = self.body(j) else { continue };
            let touched =
                body.volumes.iter().zip(&self.rules[j].parts).filter(|(v, _)| far(v.1, place / UNIT) <= v.2 + radius);
            for (state, part) in touched.map(|(v, p)| (if v.0 < 0 { v.0 } else { 0x80 }, *p)).collect::<Vec<_>>() {
                let e = self.land([i, j], &victim, zone, state, (place, part), blow);
                if e != Event::None {
                    return e;
                }
            }
        }
        Event::None
    }
    /// DRACO breathes out a puff every other step, seven in all; each goes on by itself, slower and slower.
    fn breathe(&mut self, bound: &[bool]) -> Event {
        for i in (0..self.players.len()).filter(|&i| !bound[i]) {
            let p = self.players[i];
            let Some(kind) = self.rules[i].get(p.id).and_then(Move::breath).filter(|&k| k < BREATHS.len()) else {
                continue;
            };
            let Some(head) = self.body(i).filter(|_| p.tick % 2 == 1 && p.tick < 14).map(|b| b.volumes[0].1 * UNIT)
            else {
                continue;
            };
            let (ahead, way) = (facing(p.heading), BREATHS[kind].0);
            let way = Vec3::new(ahead.x * way.x, way.y, ahead.y * way.x);
            let (place, speed) = (head + way * 72. * UNIT, way * 40. * UNIT);
            // The later ones go further and catch up with the first (measured in recordings).
            let stop = 22 + 2 * p.tick as u8;
            self.puffs.push(Puff { by: i, kind, heading: p.heading, place, speed, age: 0, stop });
            self.effects.flame(place, speed, stop);
        }
        let mut event = Event::None;
        for mut p in std::mem::take(&mut self.puffs) {
            p.place += p.speed;
            p.age += 1;
            p.speed *= effects::slowing(p.age, p.stop);
            let (_, launch, zone) = BREATHS[p.kind];
            let blow = Blow { life: BREATH[0], balance: BREATH[1], launch, breaks: 0, push: p.heading, side: 0 };
            // While the first one that burns makes someone reel, those that arrive fly past (two recorded breaths).
            let foe = &self.players[self.players[p.by].foe];
            let fresh = matches!(foe.id, 0x17..=0x30) && foe.before != foe.id && matches!(foe.tick, 1..=5);
            if fresh && foe.pos.distance(Vec2::new(p.place.x, p.place.z)) < 0.5 {
                continue;
            }
            // No sparks or sound of a blow, and no combo.
            let (sparks, heard, combo) = (self.effects.sparks.len(), self.heard.len(), self.players[p.by].combo);
            let e = if fresh { Event::None } else { self.reach(p.by, p.place, PUFF_RADIUS, zone, blow, bound) };
            self.effects.sparks.truncate(sparks);
            self.players[p.by].combo = combo;
            match e {
                Event::None if p.age < 16 => self.puffs.push(p),
                Event::None => {}
                e => {
                    self.effects.douse(p.place);
                    self.heard.truncate(heard);
                    // At most twice in a recorded breath, a third of a second apart.
                    if self.ticks.abs_diff(self.burnt) >= 20 {
                        self.burnt = self.ticks;
                        self.heard.push(if e == Event::Guard { effects::GUARDED } else { effects::BURN });
                    }
                    event = event.or(e);
                }
            }
        }
        event
    }

    /// A grab that holds: the thrower takes its place, then both play the throw.
    fn seize(&mut self, i: usize, id: u16) {
        let rules = self.rules[i].clone();
        let Some(m) = rules.get(id) else { return };
        let j = self.players[i].foe;
        let Some(throw) = self.throws[i][j].get(m.extra()) else { return };
        let gap = self.players[i].pos.distance(self.players[j].pos) / UNIT;
        // A closer grab hurts more.
        let near = (((f32::from(m.range()) - gap) / 13.) as i32).clamp(0, 50);
        let damage = [m.life() + near, m.balance() + near * 3 / 2];
        let victim = self.players[j];
        let ahead = facing(victim.heading);
        let behind = matches!(m.next[5] & 15, 1 | 2 | 9 | 10);
        let sign = if behind { -1. } else { 1. };
        let place = (Vec2::new(-ahead.y, ahead.x) * throw.place[0] + ahead * throw.place[1]) * sign;
        let look = if behind { victim.heading } else { victim.heading + 2048 };
        let ticks = rules.clip(m).map_or(1, |c| c.ticks.max(1));
        let walk = (m.next[2] as u16 & 0x8000 == 0).then_some((victim.pos + place * UNIT, look, ticks));
        self.holds[i] = Some(Hold { by: i, on: j, id, throw: m.extra(), walk, tick: 0, damage });
        self.players[j].picked &= self.players[j].foe == i;
        (self.players[j].foe, self.players[j].thrower) = (i, i);
        for n in [i, j] {
            let p = &mut self.players[n];
            p.bound = true;
            (p.reaction, p.grab, p.queued) = (None, None, None);
            p.stop = -1;
            p.combo = 0;
        }
        let low = m.next[5] & 15 >= 8;
        let mut ring = self.ring();
        ring.start(i, id);
        ring.start(j, if low { 0x0d } else { 0 });
        self.quiet = 0;
    }
    fn holding(&mut self, mut h: Hold) -> Event {
        let (i, j) = (h.by, h.on);
        for n in [i, j] {
            self.players[n].remember();
        }
        if let Some((to, look, ticks)) = h.walk {
            let p = &mut self.players[i];
            let left = f32::from(ticks);
            p.pos += (to - p.pos) / left;
            let turn = (look - p.heading + 2048).rem_euclid(4096) - 2048;
            p.heading = (p.heading + turn / i32::from(ticks)).rem_euclid(4096);
            p.frame = p.frame.saturating_add(1);
            for n in [i, j] {
                let p = &mut self.players[n];
                p.tick = p.tick.saturating_add(1);
            }
            h.walk = (ticks > 1).then_some((to, look, ticks - 1));
            self.holds[i] = Some(h);
            return Event::None;
        }
        h.tick += 1;
        self.holds[i] = Some(h);
        let throws = self.throws[i][j].clone();
        let Some(t) = throws.get(h.throw) else {
            self.free(h);
            return Event::None;
        };
        if h.tick < t.tracks[0].ticks() {
            if i32::from(h.tick) == i32::from(t.hurt) {
                self.hurt(i, j, h.damage);
                return Event::Hit;
            }
            return Event::None;
        }
        self.free(h);
        let rules = self.rules[i].clone();
        let Some(m) = rules.get(h.id) else { return Event::None };
        let how = m.next[2] as u16;
        let base = self.players[i];
        let ahead = facing(base.heading);
        let ends = [t.tracks[0].last(), t.tracks[1].last()];
        let spot = |[x, _, z]: [f32; 3]| base.pos + (Vec2::new(ahead.y, -ahead.x) * x + ahead * z) * UNIT;
        self.players[j].heading = (base.heading + 2048).rem_euclid(4096);
        if how & 1 != 0 {
            self.players[j].pos = spot(ends[1]);
        }
        if how & 0x200 != 0 {
            self.players[i].pos = spot(ends[0]);
        }
        if how & 2 != 0 {
            self.players[j].heading = base.heading;
        }
        self.players[j].push = base.heading;
        let mut ring = self.ring();
        ring.start(i, m.next[0] as u16);
        ring.start(j, m.next[1] as u16);
        let victim = &mut self.players[j];
        if how & 0x20 != 0 {
            victim.height = (ends[1][1] - 380.).max(0.);
        }
        /// Speed, lift, gravity and direction (0x800ae82c).
        const LAUNCH: [[i32; 4]; 4] = [[208, 108, 72, 2048], [768, 64, 96, 0], [160, 80, 80, 0], [1024, 64, 96, 2048]];
        if let Some([speed, lift, gravity, turn]) = usize::try_from(m.next[3]).ok().and_then(|n| LAUNCH.get(n)) {
            victim.speed = *speed as f32 / 16.;
            victim.lift = *lift as f32;
            victim.gravity = *gravity as f32 * 5242. / 65536.;
            victim.push = (base.heading + turn).rem_euclid(4096);
        }
        victim.marks |= 0x4000;
        if how & 0x100 != 0 {
            victim.pending = Some(h.damage);
        }
        let done = how & 0x180 == 0;
        if done {
            self.hurt(i, j, h.damage);
        }
        for n in [i, j] {
            let p = &mut self.players[n];
            p.remember();
            p.previous = None;
        }
        if done { Event::Hit } else { Event::None }
    }
    fn free(&mut self, h: Hold) {
        self.holds[h.by] = None;
        for n in [h.by, h.on] {
            self.players[n].bound = false;
        }
    }
    /// The damage of a throw of `j` by `i`.
    fn hurt(&mut self, i: usize, j: usize, [life, balance]: [i32; 2]) {
        let floor = if self.mode == Mode::Practice { 0 } else { -1 };
        let victim = &mut self.players[j];
        victim.hp = (victim.hp - life).max(floor);
        victim.balance -= balance;
        let point = Vec3::new(victim.pos.x, 0.8, victim.pos.y);
        self.impact = Some(Impact { point, blocked: false, heavy: true, age: 0 });
        self.heard.push(effects::FELLED);
        self.effects.hit(point, true);
        self.add(i, points([life, balance]));
        self.feedback = Some((i, Response::Throw, life, 38));
    }

    fn restart(&mut self, next_round: bool) {
        let ids: Vec<_> = self.players.iter().map(|p| p.fighter).collect();
        let mut next = Self::with(self.mode, &ids, self.teams, self.rules.clone(), self.throws.clone());
        next.humans = self.humans;
        next.skill = self.skill;
        next.limit = self.limit;
        next.time = self.limit;
        next.goal = self.goal;
        next.armor = self.armor;
        next.breaks = self.breaks;
        (next.wet, next.ground, next.edge) = (self.wet, self.ground, self.edge);
        next.camera = self.camera;
        next.set_handicap(self.health);
        next.dummy = self.dummy;
        next.boss = self.boss;
        next.seat = self.seat;
        next.watch = self.watch;
        if next_round {
            next.wins = self.wins.clone();
            next.score = self.score;
            next.clock = self.clock;
            next.round = self.round.saturating_add(1);
            next.seed = self.seed;
        }
        *self = next;
    }
    pub fn tick(&mut self, input: &Input) -> Event {
        let key = |k| input.keys.iter().any(|v| v.1 == k);
        if let Some(n) = self.replay {
            if key(Key::Back) || key(Key::Start) || n + 1 >= self.history.len() * 2 {
                self.replay = None;
            } else if !input.blurred {
                self.replay = Some(n + 1);
            }
            return Event::None;
        }
        if self.mode != Mode::Demo
            && !self.paused
            && self.finished()
            && key(Key::Button(1))
            && matches!(self.phase,Phase::Result(n) if n>=45)
            && !self.history.is_empty()
        {
            self.replay = Some(0);
            return Event::None;
        }
        if key(Key::Back) {
            return Event::Leave;
        }
        if self.mode == Mode::Demo && key(Key::Start) {
            self.mode = Mode::Solo;
            self.paused = false;
            return Event::None;
        }
        if input.blurred {
            self.paused = true;
        } else if key(Key::Start) {
            if !self.paused && matches!(self.phase, Phase::Result(n) if n >= 45) && self.finished() {
                return Event::Continue;
            }
            if !matches!(self.phase, Phase::Result(_)) || self.paused {
                self.paused = !self.paused;
            }
            return Event::None;
        }
        self.rest = if self.paused { self.rest.saturating_add(1) } else { 0 };
        if self.paused {
            if key(Key::Button(2)) {
                self.restart(false);
            }
            return Event::None;
        }
        if self.mode != Mode::Practice && matches!(self.phase, Phase::Play | Phase::Result(0..=29)) {
            self.record();
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.heard.clear();
        self.said = match self.phase {
            Phase::Ready(SET) => Some(0),
            Phase::Ready(n) if n + 60 == SET => Some(1),
            Phase::Ready(n) if n + 140 == SET => Some(2),
            Phase::Result(0) if !self.timeout() => Some(3),
            Phase::Result(n) if n == TIMEOUT[0] && self.timeout() => Some(5),
            Phase::Result(n) if n == DRAW[0] && self.winner().is_none() => Some(4),
            Phase::Result(140)
                if self.last_words().is_none() && self.winner().is_some() && !self.lost() && !self.timeout() =>
            {
                Some(12)
            }
            _ => None,
        };
        if let Some(h) = &mut self.impact {
            h.age += 1;
            if h.age >= 15 {
                self.impact = None
            }
        }
        self.feedback = self.feedback.and_then(|(i, r, d, n)| (n > 1).then_some((i, r, d, n - 1)));
        for ((latched, before), pad) in self.latched.iter_mut().zip(&mut self.before).zip(input.pads) {
            let now = original(pad);
            *latched |= now & !*before;
            *before = now;
        }
        for ((p, aiming), pad) in self.players.iter_mut().zip(&mut self.aiming).zip(input.pads).take(self.humans) {
            let now = pad & TARGET != 0;
            p.next |= now && !*aiming && self.phase == Phase::Play;
            *aiming = now;
        }
        let mut event = Event::None;
        // A step at every second tick; a tap between two steps still counts.
        if !self.ticks.is_multiple_of(2) {
            for i in 0..self.players.len() {
                let pad = self.pad(i, input.pads[i]);
                self.latched[i] = 0;
                self.pads[i].insert(0, pad);
                self.pads[i].truncate(64);
            }
            event = self.step();
        }
        match self.phase {
            Phase::Ready(n) => {
                if n == SET {
                    self.effects.jolt = effects::JOLT;
                }
                self.phase = if n <= 1 { Phase::Play } else { Phase::Ready(n - 1) };
                return if n == 1 { Event::Round } else { Event::None };
            }
            Phase::Result(n) => {
                let pose = if self.ring_out { CUT + 46 } else { POSE };
                if n == pose && self.winner().is_some() && self.last_words().is_none() && !self.cheer() {
                    return Event::None;
                }
                let fallen = self.players.iter().find(|p| p.out).filter(|_| self.players.len() == 2 && n < CUT);
                let next = match fallen {
                    Some(p) if p.rest >= LYING => CUT,
                    Some(_) => (n + 1).min(CUT - 1),
                    None => n.saturating_add(1),
                };
                self.phase = Phase::Result(next);
                self.dissolve(n);
                if n == self.end() {
                    for i in 0..self.players.len() {
                        self.add(i, self.bonus(i));
                    }
                }
                if n >= self.end() && !self.hold {
                    if self.mode == Mode::Demo {
                        return Event::Leave;
                    } else if !self.finished() {
                        self.restart(true)
                    } else if self.mode == Mode::Arcade && !self.lost() {
                        return Event::Continue;
                    }
                }
                return Event::None;
            }
            Phase::Play => {}
        }
        if self.mode == Mode::Practice {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet > 120 {
                self.players[1].hp = FULL;
                self.players[1].armor = [ARMOR; PARTS];
            }
            return event;
        }
        self.clock += 1;
        if self.limit != 0 {
            self.time = self.time.saturating_sub(1);
        }
        let held = self.holds.iter().any(Option::is_some);
        if (self.limit != 0 && self.time == 0 && !held) || self.over() {
            self.phase = Phase::Result(0);
            if let Some(i) = self.winner() {
                self.wins[i] += 1;
                return Event::Finish(i);
            }
            // A draw counts for both.
            if self.players.len() == 2 {
                self.wins.iter_mut().for_each(|w| *w += 1);
            }
        }
        event
    }
    /// The arcade is over, if nobody continues.
    pub fn lost(&self) -> bool {
        self.mode == Mode::Arcade && self.boss != Some(1) && self.wins[1 - self.seat] == self.goal
    }
    /// Lets a boss open the match with its speech.
    pub fn meet(&mut self, boss: usize) {
        self.boss = Some(boss);
        self.phase = Phase::Ready(READY + SPEECH[boss][0]);
    }
    /// The ticks of a boss's opening so far, and how many it has.
    pub fn opening(&self) -> Option<(u16, u16)> {
        let whole = SPEECH[self.boss.filter(|_| self.round == 1)?][0];
        let Phase::Ready(n) = self.phase else { return None };
        (n > SET).then(|| ((SET + whole).saturating_sub(n), whole))
    }
    /// When the beaten boss starts to speak, and when it is through.
    pub fn last_words(&self) -> Option<[u16; 2]> {
        let [_, from, to] = SPEECH[self.boss.filter(|_| self.wins[self.seat] == self.goal)?];
        Some([from, to])
    }
    /// How large the last boss is while it says farewell: it swells, then falls into nothing.
    pub fn farewell(&self) -> Option<fn(u16) -> f32> {
        let size = |n| {
            let t = f32::from(n) - 545.;
            if t < 57. {
                1. + 0.5 * (t.max(0.) / 57. * FRAC_PI_2).sin()
            } else {
                1.5 * (1. - ((t - 57.) / 78.).min(1.).powf(2.5))
            }
        };
        self.last_words().filter(|_| self.boss == Some(1)).map(|_| size as fn(u16) -> f32)
    }
    /// The winners take their pose, once their last moves are over.
    fn cheer(&mut self) -> bool {
        let won: Vec<_> = self.live().into_iter().enumerate().filter_map(|(i, l)| l.then_some(i)).collect();
        let free = |&i: &usize| {
            let p = &self.players[i];
            p.sunk < 0.
                || p.grounded() && p.ledge.is_none() && self.rules[i].get(p.id).is_some_and(|m| m.kind() & 1 != 0)
        };
        self.late += 1;
        let early = self.timeout() && self.late <= 15;
        if early || self.late < PATIENCE && !won.iter().all(free) {
            return false;
        }
        for i in won {
            self.ring().start(i, PROUD);
        }
        true
    }
    /// The beaten one goes up in three waves of light.
    fn dissolve(&mut self, n: u16) {
        for i in 0..self.players.len() {
            let p = &self.players[i];
            let bursts = self.gone(i, n).is_some_and(|n| n % 2 == 1 && matches!(n, 72..=88 | 106..=119 | 146..=158));
            if bursts {
                self.effects.rays(Vec3::new(p.pos.x, p.height * UNIT, p.pos.y));
            }
        }
    }
    /// How long the beaten one has been gone, `n` ticks after the round: the time's loser does not fall first.
    pub fn gone(&self, i: usize, n: u16) -> Option<u16> {
        let lost = self.timeout() && self.winner().is_some_and(|w| w != self.side(i));
        let p = &self.players[i];
        if p.out {
            // It is whole until it lies at the bottom, and stays so if it was never hit.
            let whole = self.health.get(i).map_or(FULL, |&percent| FULL * i32::from(percent) / 100);
            return (p.hp < whole).then_some(if p.height > self.ground {
                0
            } else {
                LANDED + p.rest.min(200) * 2 + (self.ticks % 2) as u16
            });
        }
        // A boss lies there to say its last words.
        if p.alive() { lost.then_some(n + GONE[0] - TIMEOUT[0]) } else { self.last_words().is_none().then_some(n) }
    }
    /// The points a winner gets for the life it has left.
    pub fn bonus(&self, i: usize) -> u32 {
        if self.winner() == Some(self.side(i)) { self.players[i].hp.max(0) as u32 * 100 } else { 0 }
    }
    fn add(&mut self, i: usize, points: u32) {
        self.score[i] = self.score[i].saturating_add(points);
    }
    /// Takes the fight to an arena.
    pub fn enter(&mut self, arena: usize) {
        self.wet = arena == SEA;
        self.ground = NEAR.iter().find(|n| n.0 == arena).map_or(ABYSS, |n| n.1);
        self.edge = if arena == GRID { SMALL } else { EDGE };
    }
    /// How long the end of a round is shown.
    pub fn end(&self) -> u16 {
        match self.winner() {
            Some(_) if self.last_words().is_some() => self.last_words().map_or(OVER, |w| w[1]),
            Some(_) if self.ring_out => OUT,
            Some(_) => OVER,
            None => DRAWN,
        }
    }
    pub fn timeout(&self) -> bool {
        self.limit != 0 && self.time == 0 && !self.ring_out
    }
    /// What all computers in a room must agree on.
    pub fn hash(&self) -> u32 {
        let mut hash = 2166136261u32 ^ self.seed ^ u32::from(self.time) ^ (self.ticks << 16);
        for p in &self.players {
            let place = [p.pos.x.to_bits(), p.pos.y.to_bits(), p.height.to_bits(), p.lift.to_bits()];
            let state = [p.heading as u32, p.hp as u32, p.balance as u32, u32::from(p.id) << 16 | u32::from(p.frame)];
            for word in place.into_iter().chain(state) {
                hash = (hash ^ word).wrapping_mul(16777619).rotate_left(5);
            }
        }
        hash
    }
    /// What fighter `i` holds in this step, left and right as on the screen.
    fn pad(&mut self, i: usize, held: u16) -> u16 {
        // The winner may go on until the pose.
        let after = matches!(self.phase, Phase::Result(n) if n < POSE) && self.players[i].alive();
        if !self.playing() && !after {
            return 0;
        }
        let computer = match self.mode {
            Mode::Demo => true,
            Mode::Solo | Mode::Arcade => i != self.seat,
            Mode::Party => i >= self.humans,
            Mode::Versus => self.watch,
            Mode::Practice => false,
        };
        if computer {
            if !self.players[i].alive() || after {
                return 0;
            }
            let mut cpu = std::mem::take(&mut self.cpu[i]);
            let mut seed = self.seed;
            let (skill, held) = (self.skill, self.players[i].bound);
            let asked = if held { 0 } else { cpu.input(i, &self.ring(), skill, &mut seed) };
            (self.cpu[i], self.seed) = (cpu, seed);
            return self.players[i].read(asked);
        }
        if i == 1 && self.mode == Mode::Practice {
            return [0, pad::GUARD, pad::GUARD | pad::DOWN][self.dummy];
        }
        original(held) | self.latched[i]
    }
}

/// A pad as the disc's commands read it.
fn original(held: u16) -> u16 {
    [
        (UP, pad::UP),
        (RIGHT, pad::FORWARD),
        (DOWN, pad::DOWN),
        (LEFT, pad::BACK),
        (GUARD, pad::GUARD),
        (KICK, pad::KICK),
        (PUNCH, pad::PUNCH),
        (GRAB, pad::PUNCH | pad::GUARD),
    ]
    .into_iter()
    .fold(0, |out, (bit, to)| if held & bit != 0 { out | to } else { out })
}
