//! Whole matches and pages under any buttons: what must hold whoever plays and however.
use super::*;

/// Repeatable luck.
struct Dice(u32);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 16) as usize % n
    }
    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.roll(of.len())]
    }
}
const WAYS: [u16; 9] = [0, LEFT, RIGHT, UP, DOWN, UP | LEFT, UP | RIGHT, DOWN | LEFT, DOWN | RIGHT];
const BUTTONS: [u16; 9] = [0, 0, PUNCH, KICK, GRAB, GUARD, PUNCH | KICK, KICK | GRAB, PUNCH | GUARD];
/// Mashes the buttons of one player.
struct Hands {
    dice: Dice,
    held: u16,
    left: usize,
}
impl Hands {
    fn new(seed: u32) -> Self {
        Self { dice: Dice(seed), held: 0, left: 0 }
    }
    fn pad(&mut self) -> u16 {
        if self.left == 0 {
            self.left = 1 + self.dice.roll(12);
            self.held = self.dice.one(&WAYS) | self.dice.one(&BUTTONS);
        }
        self.left -= 1;
        self.held
    }
}
/// What holds in every tick of every fight.
fn sound(f: &Fight, who: &str) {
    for (i, p) in f.players.iter().enumerate() {
        assert!(p.pos.is_finite() && p.height.is_finite() && p.lift.is_finite() && p.sunk.is_finite(), "{who}: {i}");
        assert!((-1..=FULL).contains(&p.hp), "{who}: {i} has {} life", p.hp);
        assert!(p.foe != i && f.side(p.foe) != f.side(i), "{who}: {i} fights its own side");
        assert!(f.rules[i].get(p.id).is_some(), "{who}: {i} does {:#x}, which it has not got", p.id);
        assert!((0..4096).contains(&p.heading), "{who}: {i} heads {}", p.heading);
        let far = p.pos.abs().max_element();
        assert!(p.out || p.hp < 0 || p.sunk < 0. || far < EDGE + 2., "{who}: {i} at {far} and not out");
    }
    assert!(f.wins.iter().all(|&w| w <= f.goal), "{who}: {:?}", f.wins);
}

#[test]
fn any_buttons_end_in_a_match() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut ends = [0; 3];
    for seed in 0..44 {
        let mut dice = Dice(seed * 7919 + 1);
        let ids = [seed as usize % COUNT, dice.roll(COUNT)];
        let who = format!("seed {seed}, {} against {}", NAMES[ids[0]], NAMES[ids[1]]);
        let mut f = Fight::new(if seed % 3 == 2 { Mode::Solo } else { Mode::Versus }, ids)?;
        f.enter(dice.roll(STAGES));
        (f.breaks, f.skill, f.goal) = (seed % 2 == 1, dice.roll(10) as u8, 2 + dice.roll(3) as u8);
        f.limit = [30 * 60, 60 * 60][dice.roll(2)];
        f.time = f.limit;
        f.set_handicap([25 * (1 + dice.roll(4) as u8), 25 * (1 + dice.roll(4) as u8)]);
        let mut hands = [Hands::new(seed + 1), Hands::new(seed + 1000)];
        let (mut round, mut since) = (f.round, 0);
        let mut life = both(&f, |p| p.hp);
        while !(f.finished() && matches!(f.phase, Phase::Result(n) if n > f.end())) {
            let pad = hands.each_mut().map(Hands::pad);
            f.tick(&pads(pad[0], pad[1]));
            sound(&f, &who);
            since += 1;
            if f.round != round {
                (round, since) = (f.round, 0);
                life = both(&f, |p| p.hp);
            }
            let now = both(&f, |p| p.hp);
            assert!(now[0] <= life[0] && now[1] <= life[1], "{who}: life {life:?} grew to {now:?}");
            life = now;
            let most = u32::from(f.limit) + 3000;
            assert!(since < most, "{who}: round {round} does not end: {:?}, {:x?}", f.phase, both(&f, |p| p.id));
            if matches!(f.phase, Phase::Result(0)) {
                ends[if f.ring_out { 0 } else { usize::from(f.players.iter().any(|p| p.hp < 0)) + 1 }] += 1;
            }
        }
        assert!(f.round <= u16::from(f.goal) * 2, "{who}: {} rounds", f.round);
    }
    println!("ring outs, by time, knockouts: {ends:?}");
    assert!(ends.iter().all(|&n| n > 0), "{ends:?}");
    Ok(())
}

#[test]
fn whoever_lets_go_stands_again() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (id, name) in NAMES.iter().enumerate() {
        for seed in 0..12 {
            let who = format!("{}, seed {seed}", name);
            let mut f = Fight::new(Mode::Practice, [id, (id + seed) % COUNT])?;
            let mut hands = [Hands::new(seed as u32 * 31 + 5), Hands::new(seed as u32 * 17 + 9)];
            for _ in 0..600 {
                let pad = hands.each_mut().map(Hands::pad);
                f.tick(&pads(pad[0], pad[1]));
                sound(&f, &who);
            }
            if f.players.iter().any(|p| p.out) {
                continue;
            }
            for _ in 0..900 {
                f.tick(&Input::default());
            }
            let now = both(&f, |p| (p.id, p.height, p.bound, p.ledge));
            assert!(
                f.players.iter().any(|p| p.out) || now.iter().all(|p| *p == (0, 0., false, None)),
                "{who}: {now:x?}"
            );
        }
    }
    Ok(())
}

#[test]
fn everyone_throws_everyone_from_both_sides() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (a, one) in NAMES.iter().enumerate() {
        let rules = Rules::load(a)?;
        for (b, other) in NAMES.iter().enumerate() {
            let who = format!("{} throws {}", one, other);
            let mut held = [0; 2];
            for c in &rules.commands {
                let Some(&[_, to]) = c.pairs.iter().find(|p| p[0] == 0) else { continue };
                if !rules.get(to).is_some_and(|m| m.throws()) {
                    continue;
                }
                for (behind, gap) in [(0, 1.0), (0, 1.4), (1, 1.0), (1, 1.4)] {
                    let mut f = fight(Mode::Versus, [a, b], gap)?;
                    if behind == 1 {
                        f.players[1].heading = (f.players[1].heading + 2048) % 4096;
                        f.players[1].away = true;
                    }
                    let inputs = c.inputs();
                    let mut n = 0;
                    while f.holds[0].is_none() && n < 60 {
                        let pad = inputs.get(n).map_or(0, |&p| screen(p));
                        play(&mut f, &[pad], 0, 0);
                        n += 1;
                    }
                    if f.holds[0].is_none() {
                        continue;
                    }
                    held[behind] += 1;
                    let mut n = 0;
                    while f.holds[0].is_some() {
                        f.tick(&Input::default());
                        sound(&f, &who);
                        n += 1;
                        assert!(n < 1200, "{who} by {to:#x} and never lets go");
                    }
                    play(&mut f, &[], 0, 400);
                    assert!(f.players[1].hp < FULL, "{who} by {to:#x} and it does not hurt");
                    assert_eq!(f.players[0].hp, FULL, "{who} by {to:#x} and it hurts itself");
                    let now = both(&f, |p| (p.id, p.bound, p.height));
                    assert!(f.phase != Phase::Play || now == [(0, false, 0.); 2], "{who} by {to:#x}: {now:x?}");
                }
            }
            assert!(held[0] > 0, "{who}: never");
        }
    }
    Ok(())
}
/// A pad of the rules for the one on the left, as the screen's.
fn screen(p: u16) -> u16 {
    [
        (pad::UP, UP),
        (pad::DOWN, DOWN),
        (pad::FORWARD, RIGHT),
        (pad::BACK, LEFT),
        (pad::PUNCH, PUNCH),
        (pad::KICK, KICK),
        (pad::GUARD, GUARD),
    ]
    .into_iter()
    .fold(0, |out, (bit, to)| if p & bit != 0 { out | to } else { out })
}

#[test]
fn both_sides_are_equal() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let turned = |p: u16| {
        let swap = |a: u16, b: u16| if p & a != 0 { b } else { 0 };
        p & !(LEFT | RIGHT) | swap(LEFT, RIGHT) | swap(RIGHT, LEFT)
    };
    // One attacks and the other walks: of two who attack at once the first goes first, as on the disc. And no steps
    // aside, which go to the same side of the screen for both.
    for id in 0..COUNT {
        let ids = [id, (id + 3) % COUNT];
        for walks in [0, LEFT, RIGHT] {
            let mut a = fight(Mode::Versus, ids, 2.4)?;
            let mut b = fight(Mode::Versus, [ids[1], ids[0]], 2.4)?;
            let mut hands = Hands::new(id as u32 + 3);
            for n in 0..1800 {
                let pad = hands.pad() & !(UP | DOWN);
                a.tick(&pads(pad, walks));
                b.tick(&pads(turned(walks), turned(pad)));
                // (roundings differ, and grow)
                let apart = (0..2).map(|i| a.players[i].pos.distance(-b.players[1 - i].pos)).fold(0., f32::max);
                assert!(apart < 0.05, "{} against {}, tick {n}: {apart} apart", NAMES[ids[0]], NAMES[ids[1]]);
                if apart > 0.0001 {
                    break;
                }
                let (now, other) = (both(&a, |p| (p.id, p.hp)), both(&b, |p| (p.id, p.hp)));
                assert_eq!(now, [other[1], other[0]], "{} against {}, tick {n}", NAMES[ids[0]], NAMES[ids[1]]);
                if a.phase != Phase::Play {
                    break;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn the_computer_beats_who_stands_and_who_only_guards() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (id, name) in NAMES.iter().enumerate() {
        for (skill, held) in [(0, 0), (4, 0), (9, 0), (9, GUARD), (9, GUARD | DOWN)] {
            let (mut life, mut won) = (0, 0);
            for seed in 0..8 {
                let mut f = Fight::new(Mode::Solo, [1, id])?;
                (f.skill, f.phase, f.seed) = (skill, Phase::Play, 9029 + seed * 77);
                while f.phase == Phase::Play {
                    f.tick(&pads(held, 0));
                }
                life += FULL - f.players[0].hp;
                won += u32::from(f.winner() == Some(1));
            }
            // At its best it beats who does nothing, and mostly who never hits back.
            let least = [0, 4, 5][usize::from(skill == 9) + usize::from(skill == 9 && held == 0)];
            let who = format!("{} at {skill} against {held:#x}: {won} of 8 won, {} life a round", name, life / 8);
            println!("{who}");
            assert!(won >= least && life / 8 > FULL / 8, "{who}");
        }
    }
    Ok(())
}

#[test]
fn every_arena_is_shown_from_the_opening_to_the_winner() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut g = Divide::open()?;
    for arena in 0..STAGES {
        for (camera, out) in [(0, false), (1, true), (2, false), (3, true)] {
            g.options = settings::Settings::default();
            (0..camera).for_each(|_| g.options.change(3, 1));
            g.options.breaks = true;
            g.cursor = 2;
            g.arena = arena;
            g.picks = [Pick { id: arena % COUNT, costume: 0 }, Pick { id: (arena + camera + 1) % COUNT, costume: 1 }];
            g.start(Mode::Versus);
            let mut n = 0;
            loop {
                g.tick(&Input::default());
                n += 1;
                if n % 9 == 0 {
                    g.draw([[960., 540.], [640., 480.], [400., 900.]][n / 9 % 3])?;
                }
                let f = g.game.as_mut().unwrap();
                sound(f, &format!("arena {arena}"));
                if f.phase == Phase::Play {
                    f.wins = vec![1, 0];
                    let p = &mut f.players[1];
                    if out {
                        // (in the air: on foot they would hang on)
                        (p.pos.x, p.height, p.lift) = (f.edge + 1., 200., 1.);
                    } else {
                        p.hp = -1;
                    }
                }
                if g.asks() {
                    break;
                }
                assert!(n < 4000, "arena {arena}: {:?}", g.game.as_ref().unwrap().phase);
            }
            g.draw([960., 540.])?;
            assert_eq!(g.game.as_ref().unwrap().wins, [2, 0], "arena {arena}, camera {camera}");
        }
    }
    Ok(())
}

#[test]
fn every_option_goes_round_and_counts() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for row in 0..settings::ITEMS.len() {
        for by in [-1, 1] {
            let mut s = settings::Settings::default();
            let (first, mut seen) = (s.value(row), vec![]);
            loop {
                s.change(row, by);
                seen.push(s.value(row));
                if s.value(row) == first {
                    break;
                }
                assert!(seen.len() < 9, "row {row}: {seen:?}");
            }
        }
    }
    let mut g = Divide::open()?;
    for (level, row) in [(0, 30), (1, 45), (2, 75)] {
        let s = &mut g.options;
        (s.difficulty, s.seconds, s.goal, s.health, s.breaks) = (level, row, 2 + level as u8, [50, 75], level == 1);
        g.start(Mode::Versus);
        let f = g.game.as_ref().unwrap();
        assert_eq!((f.limit, f.time, f.goal, f.breaks), (row * 60, row * 60, 2 + level as u8, level == 1));
        assert_eq!(both(f, |p| p.hp), [FULL / 2, FULL * 3 / 4]);
        g.start(Mode::Solo);
        let f = g.game.as_ref().unwrap();
        assert_eq!((usize::from(f.skill), both(f, |p| p.hp)), ([1, 4, 8][level], [FULL; 2]));
    }
    // Three buttons have no throw.
    g.options.classic = true;
    assert_eq!(g.options.buttons(GRAB | PUNCH), PUNCH);
    Ok(())
}

#[test]
fn the_title_shows_fights_until_someone_plays() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut g = Divide::open()?;
    let mut shows = 0;
    let mut before = Page::Title;
    for n in 0..60000 {
        g.tick(&Input::default());
        if n % 97 == 0 {
            g.draw([960., 540.])?;
        }
        if g.page != before {
            shows += usize::from(g.page == Page::Battle);
            before = g.page;
        }
    }
    assert!(shows > 3, "{shows}");
    while g.page != Page::Battle {
        g.tick(&Input::default());
    }
    g.tick(&key(Key::Back));
    assert_eq!(g.page, Page::Title);
    Ok(())
}

#[test]
fn any_keys_keep_the_pages_whole_and_back_leads_home() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    const KEYS: [Key; 11] = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Start,
        Key::Start,
        Key::Back,
        Key::Button(0),
        Key::Button(1),
        Key::Button(2),
        Key::Button(3),
    ];
    in_parts(24, |seed| any_keys(seed, &KEYS))
}
fn any_keys(seed: u32, keys: &[Key]) -> Result<()> {
    SAVES.with_borrow_mut(|s| s.clear());
    let mut g = Divide::open()?;
    // Half of them find the shelf full of fights.
    if seed % 2 == 1 {
        g.shelf.keep = true;
        for n in 0..14 {
            assert!(g.shelf.put(reel(n)?));
        }
    }
    g.opening = ui::OPENING;
    let mut dice = Dice(seed * 104729 + 11);
    let mut hands = [Hands::new(seed + 50), Hands::new(seed + 90)];
    for n in 0..6000 {
        let mut input = pads(hands[0].pad(), hands[1].pad());
        if dice.roll(9) == 0 {
            let k = dice.one(keys);
            // (that would leave the game)
            if (g.page, k) != (Page::Title, Key::Back) {
                input.keys.push((dice.roll(8).saturating_sub(6) as u8, k));
            }
        }
        input.blurred = dice.roll(500) == 0;
        // Now and then a match ends soon.
        if dice.roll(400) == 0
            && let Some(f) = g.game.as_mut().filter(|f| f.phase == Phase::Play && f.mode != Mode::Practice)
        {
            f.players[dice.roll(2)].hp = 0;
            f.time = 5;
        }
        g.tick(&input);
        if n % 11 == 0 {
            g.draw([[960., 540.], [640., 480.], [1600., 600.]][n / 11 % 3])
                .map_err(|e| anyhow::anyhow!("seed {seed}, tick {n}, {:?}: {e:#}", g.page))?;
        }
        if let Some(f) = &g.game {
            sound(f, &format!("seed {seed}, tick {n}"));
        }
    }
    for _ in 0..200 {
        if g.page == Page::Title {
            break;
        }
        g.tick(&key(if g.page == Page::Names { Key::Start } else { Key::Back }));
        (0..20).for_each(|_| g.tick(&Input::default()));
    }
    assert_eq!(g.page, Page::Title, "seed {seed}: no way home");
    Ok(())
}
/// Runs it for every number below `all`, a quarter of them at a time each.
fn in_parts(all: u32, run: impl Fn(u32) -> Result<()> + Sync) -> Result<()> {
    let run = &run;
    std::thread::scope(|s| {
        let part = |first| {
            s.spawn(move || {
                pak()?;
                (first..all).step_by(4).try_for_each(run)
            })
        };
        [0, 1, 2, 3].map(part).into_iter().try_for_each(|t| t.join().unwrap())
    })
}
/// A short kept fight.
fn reel(seed: u32) -> Result<reel::Reel> {
    let mut dice = Dice(seed * 31 + 5);
    let mut g = Divide::open()?;
    g.picks = [0, 1].map(|costume| Pick { id: dice.roll(COUNT), costume });
    (g.arena, g.options.breaks) = (dice.roll(STAGES), seed.is_multiple_of(2));
    g.start(Mode::Versus);
    let mut hands = [Hands::new(seed), Hands::new(seed + 9)];
    for n in 0.. {
        g.battle(&pads(hands[0].pad(), hands[1].pad()));
        if let Some(reel) = g.last.take() {
            return Ok(reel);
        }
        if n > 500 && g.game.as_ref().unwrap().phase == Phase::Play {
            g.game.as_mut().unwrap().players[0].hp = -1;
        }
    }
    unreachable!()
}

#[test]
fn a_damaged_save_breaks_nothing() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    use serde_json::Value;
    fn numbers<'a>(v: &'a mut Value, out: &mut Vec<&'a mut Value>) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(|v| numbers(v, out)),
            Value::Object(o) => o.values_mut().for_each(|v| numbers(v, out)),
            Value::Number(_) => out.push(v),
            _ => {}
        }
    }
    let mut shelf = reel::Shelf::load();
    for n in 0..2 {
        assert!(shelf.put(reel(n)?));
    }
    records::Saved::load().save();
    let good = SAVES.with_borrow(|s| s.clone());
    assert_eq!(good.len(), 2);
    in_parts(400, |seed| {
        let mut dice = Dice(seed * 6007 + 3);
        let mut what = String::new();
        for (name, data) in &good {
            let mut data = data.clone();
            if seed % 8 == 0 {
                data.truncate(dice.roll(data.len()));
            } else {
                let mut all: Value = serde_json::from_slice(&data)?;
                let mut found = vec![];
                numbers(&mut all, &mut found);
                let (n, to) = (dice.roll(found.len().min(60)), dice.one(&[0, 1, 2, 3, 11, 255, 65535, 4294967295u32]));
                what += &format!("{name}: number {n} to {to}. ");
                *found[n] = to.into();
                data = serde_json::to_vec(&all)?;
            }
            SAVES.with_borrow_mut(|s| s.insert(name.clone(), data));
        }
        println!("{seed}: {what}");
        let mut g = Divide::open()?;
        for page in [Page::Record(0), Page::Record(1), Page::Names, Page::Reels] {
            g.go(page);
            g.tick(&Input::default());
            g.draw([960., 540.])?;
        }
        for k in [Key::Down, Key::Button(0), Key::Start] {
            g.tick(&key(k));
        }
        for n in 0..300 {
            g.tick(&Input::default());
            if n % 60 == 0 {
                g.draw([960., 540.])?;
            }
        }
        Ok(())
    })
}

#[test]
fn the_shelf_copies_deletes_and_locks_the_marked() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut s = reel::Shelf::load();
    for n in 0..3 {
        let mut reel = reel(n)?;
        reel.arena = n as usize;
        assert!(s.put(reel));
    }
    let arenas = |s: &reel::Shelf| s.reels.iter().map(|r| r.arena).collect::<Vec<_>>();
    let doing = |s: &mut reel::Shelf, marks: &[usize], row: usize, yes: bool| {
        s.marks.fill(false);
        marks.iter().for_each(|&i| s.marks[i] = true);
        (s.row, s.at, s.ask) = (row, None, None);
        let _ = s.key(Key::Button(0));
        assert_eq!(s.ask, (!marks.is_empty()).then_some(0), "it asks first, and no is the answer");
        if marks.is_empty() {
            return;
        }
        if yes {
            let _ = s.key(Key::Down);
        }
        let _ = s.key(Key::Button(0));
        assert!(s.ask.is_none() && s.marks.len() == s.reels.len());
    };
    doing(&mut s, &[], 6, true);
    doing(&mut s, &[0, 1, 2], 6, false);
    assert_eq!(arenas(&s), [0, 1, 2]);
    doing(&mut s, &[1], 5, true);
    assert_eq!(arenas(&s), [0, 1, 2, 1]);
    doing(&mut s, &[0, 2], 7, true);
    doing(&mut s, &[0, 1, 3], 6, true);
    assert_eq!(arenas(&s), [0, 2], "the locked ones stay");
    doing(&mut s, &[0], 8, true);
    doing(&mut s, &[0, 1], 6, true);
    assert_eq!(arenas(&s), [2]);
    // It is all on the disk, and no more than the page has room for.
    assert_eq!(arenas(&reel::Shelf::load()), [2]);
    for _ in 0..5 {
        let every: Vec<_> = (0..s.reels.len()).collect();
        doing(&mut s, &every, 5, true);
    }
    assert_eq!(s.reels.len(), 15);
    assert!(!s.put(reel(4)?));
    SAVES.with_borrow_mut(|f| {
        _ = f.insert("replays.json".into(), serde_json::to_vec(&[&s.reels[..], &s.reels].concat()).unwrap())
    });
    assert_eq!(reel::Shelf::load().reels.len(), 15);
    Ok(())
}

#[test]
fn both_bosses_come_speak_and_leave() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for boss in 0..2 {
        for (wins, seat) in [(true, 0), (true, 1), (false, 0)] {
            let mut g = Divide::open()?;
            g.picks = [Pick { id: 2, costume: 0 }, Pick { id: 8 + boss, costume: 0 }];
            g.picks.rotate_left(seat);
            (g.room, g.arena) = (ROOMS - 2 + boss, 8 + boss);
            g.start(Mode::Arcade);
            let f = g.game.as_mut().unwrap();
            f.seat = seat;
            f.meet(boss);
            let mut spoke = [false; 2];
            for n in 0.. {
                g.tick(&Input::default());
                if n % 7 == 0 {
                    g.draw([960., 540.])?;
                }
                let asks = g.asks();
                let Some(f) = g.game.as_mut().filter(|_| g.page == Page::Battle) else { break };
                if asks || f.lost() && matches!(f.phase, Phase::Result(n) if n > 400) {
                    break;
                }
                sound(f, &format!("boss {boss}"));
                spoke[0] |= f.opening().is_some();
                spoke[1] |= f.last_words().is_some();
                if f.phase == Phase::Play {
                    f.players[if wins { 1 - seat } else { seat }].hp = -1;
                }
                assert!(n < 9000, "boss {boss}, won {wins}: {:?} {:?}", f.phase, f.wins);
            }
            assert_eq!(spoke, [true, wins], "boss {boss}, won {wins}");
        }
    }
    Ok(())
}

#[test]
fn time_gives_the_round_to_the_side_with_more_left() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (teams, life, winner) in [
        (false, [50, 90, 20, 80], Some(1)),
        (false, [90, 20, 90, 80], None),
        // Two of a side count together, and a fallen one not at all.
        (true, [60, 90, 60, 10], Some(0)),
        (true, [50, 200, -1, -1], Some(1)),
        (true, [50, 60, 40, 30], None),
    ] {
        let mut f = Fight::among(Mode::Party, &[0, 1, 2, 3], teams)?;
        (f.phase, f.time, f.humans) = (Phase::Play, 1, 4);
        f.players.iter_mut().zip(life).for_each(|(p, hp)| p.hp = hp);
        (0..4).for_each(|_| _ = f.tick(&Input::default()));
        assert!(matches!(f.phase, Phase::Result(_)), "{:?}", f.phase);
        assert_eq!(f.winner(), winner, "teams {teams}, {life:?}");
    }
    Ok(())
}
