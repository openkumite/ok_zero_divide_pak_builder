//! The computer plays with the disc's own commands: it picks one the fighter can do now and enters it on the pad, so it
//! has no move a player lacks. How it chooses is this game's; the disc's own opponent is not read.
use crate::{
    player::{Ledge, Ring, facing},
    rules::{HOMING, UNIT, pad::*},
};

#[derive(Clone, Default)]
pub struct Cpu {
    /// What is still to be entered, the last first.
    plan: Vec<u16>,
    hold: u16,
    wait: u8,
    opening: u16,
    engaged: bool,
}

impl Cpu {
    fn keep(&mut self, held: u16, steps: u8) -> u16 {
        (self.hold, self.wait) = (held, steps);
        held
    }
    /// The pad for a step, forward being where the fighter looks.
    pub fn input(&mut self, i: usize, ring: &Ring, skill: u8, seed: &mut u32) -> u16 {
        let me = &ring.players[i];
        let other = &ring.players[me.foe];
        let (rules, theirs) = (ring.rules[i], ring.rules[me.foe]);
        let (Some(own), Some(foe)) = (rules.get(me.id), theirs.get(other.id)) else { return 0 };
        let gap = ring.gap(i);
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let roll = (*seed >> 16) % 100;
        let skill = u32::from(skill.min(9));
        // Let the first arcade opponent test the distance before closing.
        // A player who takes the initiative can end the opening at any time.
        if !self.engaged {
            self.opening += 1;
            self.engaged = u32::from(self.opening) > 100 / (skill + 1) || gap < 560. || foe.attacks();
            if !self.engaged {
                return if self.opening % 40 < 12 && gap < 900. { BACK } else { 0 };
            }
        }
        if me.felled(rules) || matches!(me.ledge, Some(Ledge::Hang)) {
            self.plan.clear();
            self.wait = 0;
            // Shake free, faster with skill.
            return if roll < 12 + skill * 7 { if self.toggle() { PUNCH } else { KICK } } else { self.hold };
        }
        if own.flags() & 0x10 != 0 {
            self.plan.clear();
            return self.keep(0, 0);
        }
        if let Some(held) = self.plan.pop() {
            return held;
        }
        let ahead = if me.away { BACK } else { FORWARD };
        let defense = 22 + skill * 7;
        // A blow on its way: guard at its height, or step aside.
        let strike = theirs.strike(other.id).filter(|s| foe.class() & 1 != 0 && other.frame <= s.start + 2);
        if let Some(s) = strike.filter(|s| gap < s.reach + 260.)
            && !own.attacks()
            && self.wait <= 200
        {
            if roll < defense {
                let low = s.levels[2] && !s.levels[1];
                let held = if low { GUARD | DOWN } else { GUARD };
                return self.keep(held, 201 + (s.start / 2).min(8) as u8);
            }
            self.wait = self.wait.max(1);
        }
        if self.wait > 200 {
            self.wait = if self.wait == 201 { 0 } else { self.wait - 1 };
            return self.hold;
        }
        if own.attacks() {
            // Go on with a string, mostly one that touched.
            let keen = if other.reaction.is_some() || foe.flags() & 0x18 != 0 { 20 + skill * 7 } else { 4 + skill * 2 };
            return if me.queued.is_none() && roll < keen && self.choose(i, ring, gap, seed) {
                self.plan.pop().unwrap_or(0)
            } else {
                self.keep(0, 0)
            };
        }
        if self.wait > 0 {
            self.wait -= 1;
            return self.hold;
        }
        let edge = me.pos.abs().max_element() > ring.edge - 2.;
        if me.away {
            return self.keep(BACK, 1);
        }
        if other.ledge.is_some() || other.felled(theirs) {
            return if gap > 750. && !edge {
                self.keep(ahead, 3)
            } else if roll < 10 + skill * 2 && self.choose(i, ring, gap, seed) {
                self.plan.pop().unwrap_or(0)
            } else {
                self.keep(if gap < 420. && !edge { BACK } else { 0 }, 5)
            };
        }
        if gap > 900. {
            if roll < 25 {
                self.plan = vec![FORWARD, FORWARD, 0, FORWARD];
                return 0;
            }
            return self.keep(FORWARD, 6);
        }
        let idle = 34 - skill * 3;
        if roll < idle {
            let away = roll < idle / 3 && !edge;
            return self.keep(if away { BACK } else { 0 }, (12 - skill) as u8);
        }
        if self.choose(i, ring, gap, seed) {
            return self.plan.pop().unwrap_or(0);
        }
        self.keep(if gap > 380. { ahead } else { 0 }, 3)
    }
    fn toggle(&mut self) -> bool {
        self.hold = if self.hold == PUNCH { KICK } else { PUNCH };
        self.hold == PUNCH
    }
    /// Plans an attack that reaches from here.
    fn choose(&mut self, i: usize, ring: &Ring, gap: f32, seed: &mut u32) -> bool {
        let me = &ring.players[i];
        let rules = ring.rules[i];
        // (a string goes on from where its last blow ends)
        let under_way = rules.strike(me.id).map_or(0., |s| s.carry);
        let mut found = Vec::new();
        for c in &rules.commands {
            // A command does the first of its moves that is allowed.
            let to = c.pairs.iter().find(|p| p[0] == me.id && ring.allows(i, p[1])).map(|p| p[1]);
            let Some(m) = to.and_then(|to| rules.get(to)) else { continue };
            let (reach, carry) = match to.and_then(|to| rules.strike(to)) {
                _ if m.shoots() => (4000., 0.),
                Some(s) => (s.reach, s.carry + if s.homes { gap.min(HOMING) } else { 0. }),
                None => continue,
            };
            // Never over the edge: who hangs on, lies there or steps aside does not stop it.
            if (me.pos + facing(me.heading) * (under_way + carry) * UNIT).abs().max_element() > ring.edge - 0.6 {
                continue;
            }
            if m.attacks() && gap < reach + 240. {
                // Mostly the plain ones: every step on the pad takes time.
                let inputs = c.inputs();
                let weight = 12 / inputs.len().clamp(2, 12);
                found.extend(std::iter::repeat_n(c, weight.max(1)));
            }
        }
        if found.is_empty() {
            return false;
        }
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let pick = found[(*seed >> 16) as usize % found.len()];
        self.plan = pick.inputs();
        self.plan.push(0);
        self.plan.reverse();
        // Released at once, so that the next press counts.
        self.plan.insert(0, 0);
        true
    }
}
