mod gameplay;
use super::*;
use crate::fight::{CLOCK, GRAB, GUARD, KICK, PROUD, PUNCH, Phase, Response};
use crate::player::{ARMOR, EDGE, FULL, Ledge, PARTS, Player, Reaction};
use crate::rules::{Rules, Throw, pad};
use button::{DOWN, LEFT, RIGHT, TARGET, UP};
use glam::Vec3;
use sdk::Call;
use std::{fs::File, io::BufReader};

thread_local! {
    /// What the game has saved.
    static SAVES: std::cell::RefCell<std::collections::HashMap<String, Vec<u8>>> = Default::default();
}
/// Answers the game's calls from the built pak; the fighting rules are in it, so without one there is nothing to test.
fn pak() -> Result<bool> {
    let Some(path) = std::env::var_os("OK_ZD_PAK") else { return Ok(false) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    sdk::set_handler(move |call| match call {
        Call::FileSize(name) => postcard::to_allocvec(&pak.size(name)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        Call::Scene(Some(s)) => {
            assert!(s.eye.iter().chain(&s.target).all(|x| x.is_finite()));
            assert!(!s.meshes.is_empty());
            Some(vec![])
        }
        Call::MeshMove { vertices, .. } => {
            assert!(vertices.as_chunks::<4>().0.iter().all(|v| f32::from_le_bytes(*v).is_finite()));
            Some(vec![])
        }
        Call::SoundFile(s) => {
            assert!(pak.exists(s.path));
            Some(vec![])
        }
        Call::MusicFile(m) => {
            assert!(pak.exists(m.path));
            Some(vec![])
        }
        // No page reads fingers: hiding the on-screen pad would leave a touch screen without controls.
        Call::TouchMenu(on) => {
            assert!(!on);
            Some(vec![])
        }
        Call::SaveRead(name) => SAVES.with_borrow(|s| s.get(name).cloned()),
        Call::SaveWrite { name, data } => {
            SAVES.with_borrow_mut(|s| s.insert(name.into(), data.into()));
            Some(vec![])
        }
        Call::Exit(e) | Call::Log(e) => panic!("{e}"),
        _ => Some(vec![]),
    });
    Ok(true)
}
fn key(k: Key) -> Input {
    Input { keys: vec![(0, k)], ..Default::default() }
}
fn pads(a: u16, b: u16) -> Input {
    Input { pads: [a, b, 0, 0], ..Default::default() }
}
fn fight(mode: Mode, ids: [usize; 2], gap: f32) -> Result<Fight> {
    let mut f = Fight::new(mode, ids)?;
    f.phase = Phase::Play;
    f.armor = false;
    f.players[0].pos.x = -gap * 0.5;
    f.players[1].pos.x = gap * 0.5;
    Ok(f)
}
fn both<T>(f: &Fight, get: impl Fn(Player) -> T) -> [T; 2] {
    [get(f.players[0]), get(f.players[1])]
}
/// Plays the pads a step of the disc at a time, then waits.
fn play(f: &mut Fight, first: &[u16], second: u16, wait: usize) {
    for held in first.iter().copied().chain(std::iter::repeat_n(0, wait)) {
        for _ in 0..2 {
            f.tick(&pads(held, second));
        }
    }
}
/// The life two fighters have left after the first one's pads.
fn strike(id: usize, first: &[u16], second: u16, gap: f32) -> Result<[i32; 2]> {
    let mut f = fight(Mode::Versus, [id, 0], gap)?;
    play(&mut f, &[0; 8], second, 0);
    f.players[0].pos.x = -gap * 0.5;
    f.players[1].pos.x = gap * 0.5;
    play(&mut f, first, second, 40);
    Ok(both(&f, |p| p.hp))
}

#[test]
fn guard_and_crouch_stop_what_they_stop_on_the_disc() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    const LUNGE: u16 = DOWN | RIGHT;
    // ZERO's punch and kick are high; TAU's lunging punch is mid and NEREID's is low.
    for (id, attack, stand, guard, crouch, low_guard) in [
        (0, &[PUNCH][..], true, false, false, false),
        (0, &[KICK][..], true, false, false, false),
        (1, &[LUNGE, LUNGE | PUNCH][..], true, false, true, true),
        (7, &[LUNGE, LUNGE | PUNCH][..], true, true, true, false),
    ] {
        for (held, hurts) in [(0, stand), (GUARD, guard), (DOWN, crouch), (DOWN | GUARD, low_guard)] {
            let [a, b] = strike(id, attack, held, 1.8)?;
            assert_eq!(a, FULL);
            assert_eq!(b < FULL, hurts, "{id} {attack:?} against {held}: {b}");
        }
    }
    assert_eq!(strike(0, &[PUNCH], 0, 1.6)?[1], FULL - 10);
    assert_eq!(strike(0, &[KICK], 0, 1.6)?[1], FULL - 20);
    // Out of reach.
    assert_eq!(strike(0, &[PUNCH], 0, 5.)?, [FULL; 2]);
    Ok(())
}

#[test]
fn equal_blows_trade() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [0, 0], 1.6)?;
    f.tick(&pads(PUNCH, PUNCH));
    for _ in 0..60 {
        f.tick(&Input::default());
    }
    let [a, b] = both(&f, |p| p.hp);
    assert!(a < FULL && a == b, "{a} {b}");
    Ok(())
}

#[test]
fn commands_mirror_and_a_short_tap_counts() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [0, 0], 6.)?;
    // Forward twice is a dash for either side.
    for (a, b) in [(RIGHT, LEFT), (0, 0), (RIGHT, LEFT), (0, 0)] {
        play(&mut f, &[a], b, 0);
    }
    assert_eq!(both(&f, |p| p.id), [3, 3]);
    play(&mut f, &[], 0, 30);
    assert_eq!(both(&f, |p| p.id), [0, 0]);
    // One tick of the game is half a step of the disc.
    for wait in [1, 2] {
        for _ in 0..wait {
            f.tick(&Input::default());
        }
        f.tick(&pads(PUNCH, 0));
        f.tick(&Input::default());
        f.tick(&Input::default());
        assert_eq!(f.players[0].id, 0x46);
        play(&mut f, &[], 0, 30);
    }
    Ok(())
}

#[test]
fn every_listed_command_can_be_entered() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (id, name) in NAMES.into_iter().enumerate() {
        let rules = Rules::load(id)?;
        let mut seen = 0;
        for c in &rules.commands {
            let Some(&[_, to]) = c.pairs.iter().find(|p| p[0] == 0) else { continue };
            let Some(_) = rules.get(to).filter(|m| m.attacks() && !m.throws() && m.flags() & 0x2000 == 0) else {
                continue;
            };
            let mut held = c.inputs();
            held.push(0);
            held.reverse();
            let mut done = false;
            for n in 0..held.len() {
                done |= c.done(|ago| held.get(n + ago).copied().unwrap_or(0));
            }
            assert!(done, "{} {to:#x} {held:x?}", name);
            seen += 1;
        }
        assert!(seen > 6, "{} has {seen}", name);
        let list = rules.list();
        assert!(list.len() > 9, "{}: {list:?}", name);
    }
    Ok(())
}

#[test]
fn practice_recovers_and_pause_stops_time() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Practice, [0, 0], 1.6)?;
    play(&mut f, &[KICK], PUNCH, 20);
    assert_eq!(both(&f, |p| p.hp), [FULL, FULL - 20]);
    f.tick(&key(Key::Start));
    let ticks = f.ticks;
    for _ in 0..180 {
        f.tick(&Input::default());
    }
    assert_eq!(f.ticks, ticks);
    f.tick(&key(Key::Start));
    for _ in 0..180 {
        f.tick(&Input::default());
    }
    assert_eq!(f.players[1].hp, FULL);
    assert_eq!(f.time, CLOCK);
    Ok(())
}

/// Until the next round is on, or the match is over.
fn next_round(f: &mut Fight) {
    for _ in 0..900 {
        f.tick(&Input::default());
        if f.phase == Phase::Play {
            return;
        }
    }
}

#[test]
fn knockout_and_time_are_first_to_two() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [0, 0], 1.6)?;
    f.players[1].hp = 1;
    play(&mut f, &[PUNCH], 0, 20);
    assert_eq!(f.wins, [1, 0]);
    assert!(f.players[1].felled(&f.rules[1]));
    next_round(&mut f);
    assert_eq!((f.round, f.phase), (2, Phase::Play));
    assert_eq!(f.players[1].hp, FULL);
    f.time = 1;
    f.players[1].hp = FULL - 1;
    assert_eq!(f.tick(&Input::default()), Event::Finish(0));
    assert!(f.finished());
    for _ in 0..46 {
        f.tick(&Input::default());
    }
    assert_eq!(f.tick(&key(Key::Start)), Event::Continue);
    Ok(())
}

#[test]
fn a_throw_beats_a_guard_and_leaves_both_in_the_ring() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (id, name) in NAMES.into_iter().enumerate() {
        for victim in 0..COUNT {
            assert!(!Throw::load(id, &[victim])?[0].is_empty());
        }
        let mut f = fight(Mode::Versus, [id, 0], 1.2)?;
        play(&mut f, &[0; 8], GUARD, 0);
        f.players[1].pos.x = f.players[0].pos.x + 1.7;
        let mut held = false;
        for n in 0..340 {
            f.tick(&pads(if n < 2 { GRAB } else { 0 }, if n < 10 { GUARD } else { 0 }));
            held |= f.holds[0].is_some();
            assert!(f.players.iter().all(|p| p.pos.is_finite()));
        }
        assert!(held, "{} does not throw", name);
        assert!(f.holds[0].is_none() && f.players[1].hp < FULL, "{} {}", name, f.players[1].hp);
        assert_eq!(f.players[0].hp, FULL);
    }
    // Not from afar.
    let mut f = fight(Mode::Versus, [0, 0], 3.)?;
    for n in 0..60 {
        f.tick(&pads(if n < 2 { GRAB } else { 0 }, GUARD));
        assert!(f.holds[0].is_none());
    }
    Ok(())
}

#[test]
fn a_jump_leaves_the_ground_and_comes_back() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (held, way) in [(UP, 0.), (UP | RIGHT, 1.), (UP | LEFT, -1.)] {
        for (id, name) in NAMES.into_iter().enumerate() {
            let mut f = fight(Mode::Versus, [id, 0], 8.)?;
            let start = f.players[0].pos.x;
            play(&mut f, &[held; 14], 0, 0);
            let mut top = 0f32;
            for _ in 0..90 {
                f.tick(&Input::default());
                top = top.max(f.players[0].height);
            }
            let p = f.players[0];
            assert!(top > 400. && p.grounded() && p.id == 0, "{} {top} {:#x}", name, p.id);
            let gone = p.pos.x - start;
            assert!(if way == 0. { gone.abs() < 0.1 } else { gone * way > 1. }, "{} {gone}", name);
        }
    }
    Ok(())
}

#[test]
fn a_sidestep_leaves_the_line() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (way, sign) in [(UP, -1.), (DOWN, 1.)] {
        let mut f = fight(Mode::Versus, [0, 0], 4.)?;
        play(&mut f, &[way, 0, way, GUARD], 0, 25);
        let y = f.players[0].pos.y;
        assert!(y * sign > 0.3, "{y}");
    }
    Ok(())
}

#[test]
fn the_edge_can_be_climbed_and_a_blow_beyond_it_ends_the_round() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    // Backing off the ring: the fighter hangs on, then climbs back.
    let mut f = fight(Mode::Versus, [0, 0], 4.)?;
    f.players[1].pos.x = EDGE - 0.1;
    f.players[0].pos.x = 0.;
    play(&mut f, &[0; 30], RIGHT, 0);
    assert_eq!(f.players[1].ledge, Some(Ledge::Hang));
    for n in 0..400 {
        f.tick(&pads(0, if n % 4 < 2 { PUNCH } else { 0 }));
    }
    assert!(f.players[1].ledge.is_none() && !f.ring_out && f.players[1].pos.x < EDGE);
    assert_eq!(f.phase, Phase::Play);
    // Knocked over it: out.
    for mode in [Mode::Versus, Mode::Practice] {
        let mut f = fight(mode, [0, 0], 1.6)?;
        f.players[1].pos.x = EDGE - 0.45;
        f.players[0].pos.x = EDGE - 2.35;
        f.players[1].balance = 1;
        play(&mut f, &[KICK], 0, 60);
        assert_eq!(f.ring_out, mode == Mode::Versus);
        assert_eq!(f.wins[0], u8::from(mode == Mode::Versus));
    }
    Ok(())
}

#[test]
fn the_fallen_get_up_sooner_with_buttons() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut times = [0; 2];
    for (mash, time) in times.iter_mut().enumerate() {
        let mut f = fight(Mode::Versus, [0, 0], 1.6)?;
        f.players[1].balance = 1;
        play(&mut f, &[KICK], 0, 12);
        assert!(f.players[1].felled(&f.rules[1]));
        while f.players[1].felled(&f.rules[1]) {
            *time += 1;
            assert!(*time < 600);
            f.tick(&pads(0, if mash == 1 && *time % 4 < 2 { PUNCH | KICK } else { 0 }));
        }
        play(&mut f, &[], 0, 40);
        assert_eq!(f.players[1].id, 0);
    }
    assert!(times[1] < times[0], "{times:?}");
    Ok(())
}

#[test]
fn demos_end_the_same_way_every_time() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = Fight::new(Mode::Demo, [0, 4])?;
    f.tick(&key(Key::Start));
    assert_eq!(f.mode, Mode::Solo);
    for (id, name) in NAMES.into_iter().enumerate() {
        let ids = [id, (id + 5) % COUNT];
        let mut both = [Fight::new(Mode::Demo, ids)?, Fight::new(Mode::Demo, ids)?];
        let (mut hits, mut throws) = (0, 0);
        for f in &mut both {
            f.skill = (id % 10) as u8;
        }
        for _ in 0..24000 {
            let [a, b] = &mut both;
            let event = a.tick(&Input::default());
            assert_eq!(event, b.tick(&Input::default()));
            hits += u32::from(event == Event::Hit);
            throws += u32::from(matches!(a.feedback, Some((_, Response::Throw, _, 38))));
            for (p, q) in a.players.iter().zip(&b.players) {
                assert_eq!((p.id, p.hp, p.pos), (q.id, q.hp, q.pos));
                assert!(p.pos.is_finite() && p.height.is_finite());
                assert!(p.out || p.hp < 0 || p.pos.abs().max_element() < EDGE + 2.);
            }
            if event == Event::Leave {
                break;
            }
        }
        let f = &both[0];
        println!("{} {:?}: {hits} hits, {throws} throws, {} s", name, f.wins, f.ticks / 60);
        assert!(matches!(f.phase, Phase::Result(_)), "stuck on {id}");
        assert!(hits > 0);
    }
    Ok(())
}

#[test]
fn armor_wears_off_where_it_is_hit() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Practice, [0, 0], 1.6)?;
    f.armor = true;
    play(&mut f, &[KICK], 0, 20);
    let p = f.players[1];
    // One part lost it, and nothing else.
    let worn: Vec<_> = (0..PARTS).filter(|&n| p.armor[n] != ARMOR).collect();
    assert_eq!(worn, [p.flash.0]);
    assert_eq!(p.armor[worn[0]], ARMOR - 40);
    assert!(p.hp < FULL - 20);
    play(&mut f, &[], 0, 70);
    assert_eq!(f.players[1].armor, [ARMOR; PARTS]);
    Ok(())
}

#[test]
fn replay_keeps_result_and_does_not_run_the_simulation() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [0, 0], 1.6)?;
    f.wins = vec![1, 0];
    f.players[1].hp = 1;
    play(&mut f, &[], 0, 75);
    play(&mut f, &[PUNCH], 0, 39);
    assert!(f.finished());
    let end = f.ticks;
    let phase = f.phase;
    for skip in [false, true] {
        f.tick(&key(Key::Button(1)));
        assert_eq!(f.progress(), Some(0.));
        let first = f.displayed().ticks;
        assert!(first < end);
        assert_eq!(f.displayed().players[1].hp, 1);
        f.tick(&Input::default());
        assert_eq!(f.displayed().ticks, first);
        f.tick(&Input::default());
        assert_eq!(f.displayed().ticks, first + 1);
        if skip {
            assert_eq!(f.tick(&key(Key::Start)), Event::None);
        } else {
            for _ in 2..240 {
                assert_eq!(f.tick(&pads(8, 5)), Event::None);
            }
        }
        assert!(f.progress().is_none());
        assert_eq!((f.ticks, f.phase, f.wins.clone()), (end, phase, vec![2, 0]));
    }
    assert_eq!(f.tick(&key(Key::Start)), Event::Continue);
    Ok(())
}

#[test]
fn dummy_can_guard_at_either_height_and_keeps_setting_on_restart() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    const LUNGE: u16 = DOWN | RIGHT;
    let lunge = [LUNGE, LUNGE | PUNCH];
    for (id, dummy, attack, damage) in [(0, 1, &[KICK][..], 0), (7, 2, &lunge[..], 0), (1, 2, &lunge[..], 12)] {
        let mut f = fight(Mode::Practice, [id, 0], 1.6)?;
        f.dummy = dummy;
        play(&mut f, &[], 0, 8);
        play(&mut f, attack, 0, 20);
        assert_eq!(f.players[1].hp, FULL - damage);
        f.tick(&key(Key::Start));
        f.tick(&key(Key::Button(2)));
        assert_eq!(f.dummy, dummy);
        assert_eq!(f.players[1].hp, FULL);
    }
    Ok(())
}

#[test]
fn the_buttons_are_the_discs() {
    let mut s = settings::Settings::default();
    assert_eq!(s.buttons(2), GRAB);
    s.change(9, 1);
    assert_eq!([1, 2, 4, 8, RIGHT | 8].map(|p| s.buttons(p)), [1, 0, 4, 8, RIGHT | 8]);
    // Square, triangle, cross and circle, as the engine numbers them.
    assert_eq!([GUARD & 15, GRAB, KICK, PUNCH], [1, 2, 4, 8]);
    assert_eq!(pad::GUARD | pad::KICK | pad::PUNCH, 0xe0);
}

#[test]
fn round_settings_survive_restarts_and_untimed_play() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [0, 0], 1.6)?;
    assert_eq!(f.time, 60 * 60);
    f.limit = 0;
    f.time = 0;
    f.goal = 3;
    f.breaks = true;
    f.camera = settings::Camera::Player;
    for _ in 0..3700 {
        f.tick(&Input::default());
    }
    assert_eq!(f.phase, Phase::Play);
    for round in 1..=3 {
        f.players[1].hp = -1;
        assert_eq!(f.tick(&Input::default()), Event::Finish(0));
        assert_eq!(f.finished(), round == 3);
        next_round(&mut f);
        assert_eq!(f.wins, [round, 0]);
        assert!(f.breaks && f.camera == settings::Camera::Player);
        assert_eq!(f.time, 0);
    }
    Ok(())
}

#[test]
fn versus_handicap_is_per_player_and_applies_on_every_round() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut settings = settings::Settings::default();
    settings.handicap(0, 1);
    settings.handicap(1, -1);
    assert_eq!(settings.health, [75, 25]);
    for mode in [Mode::Arcade, Mode::Practice, Mode::Solo, Mode::Versus] {
        let mut game = fight(mode, [0, 0], 3.)?;
        game.set_handicap(settings.health);
        let expected = if mode == Mode::Versus { [FULL * 3 / 4, FULL / 4] } else { [FULL; 2] };
        assert_eq!(both(&game, |p| p.hp), expected);
        if mode == Mode::Versus {
            game.time = 1;
            assert_eq!(game.tick(&Input::default()), Event::Finish(0));
            next_round(&mut game);
            assert_eq!(game.round, 2);
            assert_eq!(both(&game, |p| p.trailing_hp), expected);
        }
    }
    Ok(())
}

#[test]
fn the_first_arcade_opponent_waits_then_attacks() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = Fight::new(Mode::Arcade, [0, 1])?;
    f.skill = 0;
    f.phase = Phase::Play;
    for _ in 0..130 {
        f.tick(&Input::default());
    }
    assert_eq!(f.players[0].hp, FULL);
    for _ in 0..900 {
        f.tick(&Input::default());
    }
    assert!(f.players[0].hp < FULL);
    Ok(())
}

#[test]
fn every_costume_motion_and_stage() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut g = Divide::open()?;
    g.opening = ui::OPENING;
    let size = [960., 540.];
    g.draw(size)?;
    for k in
        [Key::Up, Key::Start, Key::Up, Key::Up, Key::Up, Key::Left, Key::Left, Key::Start, Key::Start, Key::Button(0)]
    {
        g.tick(&key(k));
    }
    assert_eq!(g.page, Page::Gallery);
    // On a 4:3 screen the control bars must sit outside the centered 16:9 safe area.
    let bars: Vec<_> = ui::draw(&g, [640., 480.], 0, None, &[])
        .into_iter()
        .filter_map(|d| match d {
            sdk::Draw::Rect { at, .. } if at[3] > 10. => Some(at),
            _ => None,
        })
        .collect();
    assert!(bars.iter().any(|r| r[1].abs() < 0.01));
    assert!(bars.iter().any(|r| (r[1] + r[3] - 480.).abs() < 0.01));
    assert_eq!(g.clip + 1, g.data.model(g.picks[0]).clips);
    g.draw(size)?;
    let mut count = 0;
    for id in 0..COUNT {
        for costume in 0..2 {
            let p = Pick { id, costume };
            let def = g.data.model(p);
            let m = g.view.load(1, &def.file)?;
            assert_eq!(m.bones.clips.len(), def.clips);
            count += m.bones.clips.len();
            for n in 0..m.bones.clips.len() {
                m.pose(glam::Mat4::IDENTITY, Some(n), m.bones.clips[n].seconds * 0.51)?;
            }
            let rules = Rules::load(id)?;
            for n in 0..400 {
                let Some(clip) = rules.get(n).and_then(|m| rules.clip(m)) else { continue };
                assert!(m.bones.clips.iter().any(|c| c.slot == clip.slot), "{} has no motion {}", def.file, clip.slot);
            }
        }
        g.arena = id % STAGES;
        g.picks = [Pick { id, costume: 1 }, Pick { id: (id + 1) % COUNT, costume: 0 }];
        g.start(Mode::Versus);
        for _ in 0..90 {
            g.tick(&Input::default());
        }
        g.draw(size)?;
        let fight = g.game.as_mut().unwrap();
        fight.impact =
            Some(fight::Impact { point: glam::Vec3::new(-1., 0.42, 2.), blocked: true, heavy: false, age: 1 });
        let scene = g.view.battle(&g.data, &g.picks, g.arena, fight, 16. / 9.)?;
        assert!(!scene.meshes.is_empty());
        for _ in 0..170 {
            g.tick(&Input::default());
        }
        g.tick(&key(Key::Start));
        g.draw(size)?;
        g.tick(&key(Key::Button(0)));
        assert!(g.game.as_ref().unwrap().guide);
        g.draw([640., 480.])?;
        g.tick(&key(Key::Back));
        assert!(!g.game.as_ref().unwrap().guide);
        g.tick(&key(Key::Down));
        g.tick(&key(Key::Start));
        assert_eq!(g.page, Page::Duel);
    }
    assert_eq!(count, 4366);
    // The select models are unskinned. Exercise them in both player slots,
    // including the transition back to a skinned fighter.
    g.choose(2);
    assert_eq!(g.roster(), 8);
    assert_eq!(g.picks.map(|p| p.id), [0, 7]);
    for i in 0..STANDARD {
        assert_eq!(g.picks.map(|p| p.id), [i, 7 - i]);
        g.draw([640., 480.])?;
        g.tick(&Input { keys: vec![(0, Key::Right), (1, Key::Left)], ..Default::default() });
    }
    assert_eq!(g.picks.map(|p| p.id), [0, 7]);
    let wait = |g: &mut Divide, ticks: u32| (0..ticks).for_each(|_| g.tick(&Input::default()));
    g.clock = SELECT_TICKS - 1;
    wait(&mut g, 40);
    g.draw(size)?;
    wait(&mut g, CHOSEN);
    assert_eq!(g.page, Page::Battle);
    assert_eq!(g.arena, HOMES[7]);
    g.draw(size)?;
    g.choose(0);
    g.clock = SELECT_TICKS - 1;
    wait(&mut g, CHOSEN + 2);
    assert_eq!(g.page, Page::Briefing);
    g.options.bonus = true;
    g.choose(0);
    g.tick(&key(Key::Left));
    assert_eq!(g.picks[0].id, COUNT - 1);
    g.draw(size)?;
    g.options.bonus = false;
    g.go(Page::Title);
    g.opening = ui::OPENING;
    g.front = 0;
    g.tick(&key(Key::Up));
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Options);
    g.extra = EXTRAS.len() - 1;
    g.option = settings::RECORD;
    g.tick(&key(Key::Right));
    assert_eq!(g.shown, 1);
    g.tick(&key(Key::Down));
    g.tick(&key(Key::Right));
    g.draw(size)?;
    g.tick(&key(Key::Start));
    assert_eq!((g.page, g.cursor), (Page::Select(0), 1));
    assert_eq!(g.roster(), COUNT);
    // Both keyboard seats can change and lock on the same tick.
    g.go(Page::Title);
    g.opening = ui::OPENING;
    g.front = 0;
    g.tick(&key(Key::Down));
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Duel);
    g.tick(&Input { keys: vec![(0, Key::Right), (1, Key::Left)], ..Default::default() });
    assert_eq!(g.picks.map(|p| p.id), [1, 6]);
    g.draw(size)?;
    g.tick(&Input { keys: vec![(1, Key::Button(2)), (0, Key::Button(2))], ..Default::default() });
    wait(&mut g, CHOSEN + 1);
    assert_eq!(g.game.as_ref().unwrap().mode, Mode::Versus);
    g.tick(&key(Key::Back));
    g.opening = ui::OPENING;
    g.option = 0;
    g.front = FRONT.len() - 1;
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Options);
    for step in [Key::Right, Key::Down, Key::Right, Key::Down, Key::Right] {
        g.tick(&key(step));
    }
    g.choose(1);
    g.start(Mode::Solo);
    let f = g.game.as_ref().unwrap();
    assert_eq!((f.goal, f.limit, f.skill), (3, 75 * 60, 8));
    g.options = settings::Settings::default();
    // The arcade goes through the tower, a level at a time, and meets everyone but the secret one.
    // Only who never lost a round meets the last.
    for hero in 0..COUNT {
        g.choose(0);
        g.picks[0].id = hero;
        g.tick(&key(Key::Start));
        wait(&mut g, CHOSEN + 1);
        let mut seen = [false; COUNT];
        let lost = hero % 2;
        for n in 0..ROOMS - lost {
            assert_eq!(g.page, Page::Briefing);
            let (level, first, end) = floor(g.beaten);
            g.tick(&key(Key::Right));
            assert!((first..end).contains(&g.room) && g.beaten >> g.room & 1 == 0);
            assert_eq!(level, [0, 0, 0, 1, 1, 1, 1, 2, 3, 4][n]);
            g.draw(size)?;
            g.tick(&key(Key::Start));
            wait(&mut g, 17);
            assert_eq!(g.page, Page::Battle);
            let opponent = g.picks[1].id;
            assert!(!seen[opponent]);
            seen[opponent] = true;
            assert_eq!(g.arena, HOMES[opponent]);
            let fight = g.game.as_mut().unwrap();
            assert_eq!(fight.score[0], n as u32 * 1234);
            fight.score[0] += 1234;
            fight.wins = vec![2, 0];
            fight.phase = Phase::Result(fight.end());
            g.tally[1] = lost as u32;
            g.tick(&Input::default());
        }
        assert_eq!((g.page, g.ending()), (Page::Ending, 1 - lost));
        for at in [0, 200, 1700, 5000, 9990, 10100, 10300] {
            g.clock = at;
            g.draw(size)?;
        }
        g.clock = ending::span(g.ending())[2];
        g.tick(&Input::default());
        // The name goes into both rankings.
        assert_eq!(g.page, Page::Names);
        g.draw(size)?;
        for _ in 0..names::LONGEST {
            g.tick(&key(Key::Button(2)));
            g.draw(size)?;
        }
        let score = g.arcade_score;
        g.tick(&key(Key::Start));
        assert_eq!(g.page, Page::Title);
        assert!(g.saved.ranks.iter().all(|r| r.iter().any(|r| r.name == "AAAAAAAA" && r.unit == hero)), "{score}");
    }
    // The records' pages.
    for shown in 0..3 {
        g.go(Page::Options);
        (g.option, g.shown) = (settings::RECORD, shown);
        g.tick(&key(Key::Start));
        for page in [0, 1] {
            assert_eq!(g.page, Page::Record(page));
            g.draw(size)?;
            g.tick(&key(Key::Button(2)));
        }
        assert_eq!(g.page, Page::Record(0));
        g.tick(&key(Key::Back));
        assert_eq!(g.page, Page::Options);
    }
    // A lost one is asked, and can go on.
    g.choose(0);
    g.tower();
    g.start(Mode::Arcade);
    let fight = g.game.as_mut().unwrap();
    fight.wins = vec![0, 2];
    fight.phase = Phase::Result(fight::OVER);
    assert!(g.asks());
    g.draw(size)?;
    g.tick(&key(Key::Start));
    assert!(!g.asks() && g.page == Page::Battle && g.tally[2] == 1);
    Ok(())
}

/// How long a match among computers takes, two of the same running side by side.
fn brawl(ids: &[usize], teams: bool) -> Result<Fight> {
    let mut pair = [Fight::among(Mode::Party, ids, teams)?, Fight::among(Mode::Party, ids, teams)?];
    for f in &mut pair {
        (f.humans, f.skill, f.seed) = (0, 5, 77 + ids[0] as u32);
    }
    let (mut hits, mut throws, mut changes) = (0, 0, 0);
    let mut foes: Vec<_> = pair[0].players.iter().map(|p| p.foe).collect();
    for _ in 0..40000 {
        let [a, b] = &mut pair;
        let event = a.tick(&Input::default());
        assert_eq!(event, b.tick(&Input::default()));
        assert_eq!(a.hash(), b.hash());
        hits += u32::from(event == Event::Hit);
        throws += u32::from(matches!(a.feedback, Some((_, Response::Throw, _, 38))));
        for (i, p) in a.players.iter().enumerate() {
            assert!(p.pos.is_finite() && p.height.is_finite());
            assert!(p.foe != i && a.side(p.foe) != a.side(i));
            assert!(!p.alive() || p.pos.abs().max_element() < EDGE + 2.);
            changes += u32::from(p.foe != foes[i]);
            foes[i] = p.foe;
        }
        if a.finished() {
            break;
        }
    }
    let [f, _] = pair;
    println!(
        "{ids:?} teams {teams} {:?}: {hits} hits, {throws} throws, {changes} new foes, {} s",
        f.wins,
        f.ticks / 60
    );
    assert!(f.finished() && hits > 5 && changes > 0, "{ids:?}");
    Ok(f)
}

#[test]
fn three_and_four_fight_to_the_end() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (ids, teams) in
        [(&[0, 4, 1][..], false), (&[0, 4, 1, 6], false), (&[2, 2, 2, 2], false), (&[8, 3, 5, 10], true)]
    {
        let f = brawl(ids, teams)?;
        assert_eq!(f.wins.len(), if teams { 2 } else { ids.len() });
    }
    assert!(Fight::among(Mode::Party, &[0, 1, 2], true).is_err());
    Ok(())
}

#[test]
fn blows_reach_every_opponent_and_no_partner() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    // The second and the third stand in the way of the first one's punch.
    for teams in [false, true] {
        let mut f = Fight::among(Mode::Party, &[0, 0, 0, 0], teams)?;
        f.phase = Phase::Play;
        f.armor = false;
        for n in 0..40 {
            // Bodies push each other away: hold them there.
            for (p, at) in f.players.iter_mut().zip([[0., 0.], [1.7, 0.2], [1.7, -0.2], [-9., 9.]]) {
                p.pos = at.into();
            }
            f.tick(&pads(if n < 2 { PUNCH } else { 0 }, 0));
        }
        let hurt: Vec<_> = f.players.iter().map(|p| p.hp < FULL).collect();
        assert_eq!(hurt, [false, true, !teams, false]);
    }
    // One is out: the others go on, and the last side wins.
    let mut f = Fight::among(Mode::Party, &[0, 1, 2, 3], true)?;
    f.phase = Phase::Play;
    f.players[1].hp = -1;
    f.tick(&Input::default());
    assert_eq!(f.phase, Phase::Play);
    assert!(f.players.iter().all(|p| p.foe != 1 || p.fighter == 1 || !f.players[1].alive()));
    for _ in 0..4 {
        f.tick(&Input::default());
    }
    assert_eq!([f.players[0].foe, f.players[2].foe], [3, 3]);
    f.players[3].hp = -1;
    assert_eq!(f.tick(&Input::default()), Event::Finish(0));
    assert_eq!(f.wins, [1, 0]);
    Ok(())
}

#[test]
fn a_player_picks_another_opponent() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    // A second press in the same move, and a button held down, take one step.
    let press = |f: &mut Fight| {
        for n in 0..12 {
            f.tick(&pads(if n < 6 { TARGET } else { 0 }, 0));
        }
        f.players[0].foe
    };
    let begin = |teams| -> Result<Fight> {
        let mut f = Fight::among(Mode::Party, &[0, 1, 2, 3], teams)?;
        (f.phase, f.humans, f.dummy) = (Phase::Play, 1, Default::default());
        // The second is by far the nearest.
        for (p, at) in f.players.iter_mut().zip([[0., 0.], [3., 0.], [-9., 4.], [-9., -4.]]) {
            p.pos = at.into();
        }
        Ok(f)
    };
    let mut f = begin(false)?;
    f.players[0].foe = 1;
    assert_eq!([press(&mut f), press(&mut f), press(&mut f), press(&mut f)], [2, 3, 1, 2]);
    // The pick stays though another one is nearer, until it is out.
    f.players[2].pos = [-9., 4.].into();
    for _ in 0..20 {
        f.tick(&Input::default());
    }
    assert_eq!(f.players[0].foe, 2);
    f.players[2].hp = -1;
    for _ in 0..4 {
        f.tick(&Input::default());
    }
    assert!(f.players[0].foe != 2 && !f.players[0].picked);
    // Never a partner, and a room carries the button.
    let mut f = begin(true)?;
    f.players[0].foe = 1;
    assert_eq!([press(&mut f), press(&mut f)], [3, 1]);
    assert_eq!(party::carried(TARGET | GUARD), TARGET | 1);
    Ok(())
}

/// What the engine does for a room, without a network: a frame is played once all have sent theirs.
#[derive(Default)]
struct Hall {
    setup: String,
    sent: Vec<std::collections::VecDeque<(u16, u32)>>,
    frames: Vec<usize>,
    past: Vec<[u16; 4]>,
}
#[test]
fn a_room_plays_the_same_match_for_all() -> Result<()> {
    use std::{cell::RefCell, rc::Rc};
    let Some(path) = std::env::var_os("OK_ZD_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    let hall =
        Rc::new(RefCell::new(Hall { sent: vec![Default::default(); 3], frames: vec![0; 3], ..Default::default() }));
    let turn = Rc::new(std::cell::Cell::new(0usize));
    let (h, me) = (hall.clone(), turn.clone());
    let mut waiting = [false; 3];
    sdk::set_handler(move |call| {
        let mut h = h.borrow_mut();
        let i = me.get();
        match call {
            Call::FileSize(name) => postcard::to_allocvec(&pak.size(name)?).ok(),
            Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
            Call::RoomOpen { host, code, server, players, setup } => {
                assert_eq!((code, server, players), ("00000", Some("ws://127.0.0.1:3536"), 3));
                if host {
                    h.setup = setup.into();
                }
                Some(vec![])
            }
            Call::RoomState if h.setup.is_empty() => postcard::to_allocvec(&sdk::Room::Waiting { connected: 1 }).ok(),
            Call::RoomState => {
                postcard::to_allocvec(&sdk::Room::Playing { seat: i as u8, setup: h.setup.clone() }).ok()
            }
            Call::RoomAdvance { pad, hash } => {
                assert_eq!(pad & !0x1ff, 0);
                if !std::mem::replace(&mut waiting[i], true) {
                    h.sent[i].push_back((pad, hash));
                }
                let n = h.frames[i];
                if h.past.len() == n && h.sent.iter().all(|s| !s.is_empty()) {
                    let all: Vec<_> = h.sent.iter_mut().filter_map(|s| s.pop_front()).collect();
                    assert!(all.iter().all(|a| a.1 == all[0].1), "different states in frame {n}");
                    h.past.push([all[0].0, all[1].0, all[2].0, 0]);
                }
                let frame = h.past.get(n).copied();
                if frame.is_some() {
                    h.frames[i] += 1;
                    waiting[i] = false;
                }
                postcard::to_allocvec(&frame).ok()
            }
            Call::Exit(e) | Call::Log(e) => panic!("{e}"),
            _ => Some(vec![]),
        }
    });
    let mut games = [Divide::open()?, Divide::open()?, Divide::open()?];
    for (i, g) in games.iter_mut().enumerate() {
        turn.set(i);
        g.go(Page::Party);
        g.party.way = if i == 0 { party::Way::Host } else { party::Way::Join };
        g.party.setup.humans = 3;
        // Each has settings of its own; the host's count.
        g.options.goal = 1 + i as u8;
        g.party.row = g.party.rows().len() - 1;
        g.tick(&Input::default());
        g.tick(&pads(button::START, 0));
    }
    let mut seen = 0;
    for t in 0..9000u32 {
        for (i, g) in games.iter_mut().enumerate() {
            turn.set(i);
            let pad = match t {
                0..20 => 0,
                20..24 if i > 0 => RIGHT,
                40..44 => button::START,
                44..160 => 0,
                _ if (t / 40 + i as u32).is_multiple_of(3) => [RIGHT, LEFT, UP][i],
                _ => [PUNCH, KICK, GRAB, GUARD][(t as usize / 20 + i) % 4] * u16::from(t % 20 < 5),
            };
            g.tick(&pads(pad, 0));
            // Nobody can pause a room.
            if t == 300 {
                g.tick(&key(Key::Start));
            }
        }
        if games.iter().all(|g| g.game.is_some()) {
            seen += 1;
        }
        if t == 200 {
            for g in &games {
                let f = g.game.as_ref().context("No match")?;
                assert_eq!((f.goal, f.players.len(), f.humans), (1, 4, 3));
                assert_eq!(g.party.seat, games.iter().position(|o| std::ptr::eq(o, g)).unwrap_or(9));
            }
            for (i, g) in games.iter_mut().enumerate() {
                turn.set(i);
                g.draw([960., 540.])?;
            }
        }
    }
    println!("{seen} ticks, {:?}", games[0].game.as_ref().map(|f| (f.wins.clone(), f.ticks)));
    assert!(seen > 1000);
    Ok(())
}

#[test]
fn the_multiplayer_pages_work_with_a_pad_alone() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut g = Divide::open()?;
    g.opening = ui::OPENING;
    let size = [960., 540.];
    let press = |g: &mut Divide, bit: u16| {
        // As the engine sends it: the pad and, for the menus, a key.
        let key =
            [(UP, Key::Up), (DOWN, Key::Down), (LEFT, Key::Left), (RIGHT, Key::Right), (button::START, Key::Start)];
        let keys = key.iter().filter(|k| k.0 == bit).map(|k| (0, k.1)).collect();
        g.tick(&Input { pads: [bit, 0, 0, 0], keys, ..Default::default() });
        g.tick(&Input::default());
    };
    for b in [DOWN, DOWN, DOWN, button::START] {
        press(&mut g, b);
    }
    assert_eq!((g.page, g.party.way, g.party.row), (Page::Party, party::Way::Host, 0));
    assert_eq!(g.party.setup.humans, 2);
    g.tick(&key(Key::Back));
    for b in [UP, button::START] {
        press(&mut g, b);
    }
    assert_eq!((g.page, g.party.way, g.party.row), (Page::Party, party::Way::Here, 1));
    press(&mut g, UP);
    g.draw(size)?;
    assert_eq!((g.party.setup.fighters, g.party.setup.humans), (4, 1));
    // To the room code of a host, then its server.
    press(&mut g, RIGHT);
    for _ in 0..5 {
        press(&mut g, DOWN);
    }
    g.party.code = [0; 5];
    for b in [button::START, UP, UP, RIGHT, DOWN, button::START] {
        press(&mut g, b);
    }
    assert_eq!(g.party.code(), "29000");
    g.draw(size)?;
    for b in [DOWN, button::START, RIGHT, UP, button::START] {
        press(&mut g, b);
    }
    assert_eq!(g.party.server(), "137.000.000.001:03536");
    // A name typed on a keyboard takes its place.
    press(&mut g, button::START);
    g.tick(&Input { text: "wss://a.example".into(), ..Default::default() });
    g.draw(size)?;
    press(&mut g, button::START);
    assert_eq!(g.party.server(), "wss://a.example");
    // Every mode here, to the match and back.
    for (n, (count, teams)) in [(4, false), (4, true), (2, false)].into_iter().enumerate() {
        g.party.close("");
        g.party.way = party::Way::Here;
        g.party.setup.humans = 1;
        g.party.row = 1;
        g.tick(&Input::default());
        for _ in 0..usize::from(n > 0) {
            press(&mut g, RIGHT);
        }
        g.party.row = g.party.rows().len() - 1;
        press(&mut g, button::START);
        assert_eq!(g.party.phase, party::Phase::Select);
        g.draw(size)?;
        for b in [RIGHT, DOWN, GRAB, button::START] {
            press(&mut g, b);
        }
        assert_eq!(g.page, Page::Battle);
        let f = g.game.as_ref().context("No match")?;
        assert_eq!((f.mode, f.players.len(), f.teams), (Mode::Party, count, teams));
        // The engine sends the key of the START that began it a tick later.
        g.tick(&key(Key::Start));
        assert!(!g.game.as_ref().is_some_and(|f| f.paused));
        for t in 0..900 {
            g.tick(&Input::default());
            if t % 100 == 0 {
                g.draw(size)?;
            }
        }
        g.tick(&key(Key::Back));
        assert_eq!((g.page, g.party.phase), (Page::Party, party::Phase::Setup));
    }
    g.tick(&key(Key::Back));
    assert_eq!(g.page, Page::Title);
    Ok(())
}

#[test]
fn arenas_have_their_animals_and_fires() {
    let first = |ticks| crate::effects::scenery(5, ticks)[0].place;
    // Birds cross to the left, seen from the ring toward the jungle.
    assert!(first(300).z < 0. && first(360).x < first(300).x);
    for ticks in [0, 77, 100_000] {
        assert_eq!([5, 6, 8].map(|a| crate::effects::scenery(a, ticks).len()), [7, 4, 0]);
    }
    // A drop falls to the floor of the last one, splashes there, and the next one waits.
    let drop = |step: u32| crate::effects::scenery(7, step * 2).first().map(|s| s.place.y);
    assert!(drop(0) > drop(17) && drop(17) > drop(18) && drop(18) > Some(0.) && drop(27).is_none());
}

#[test]
fn dracos_breath_burns_a_little_at_a_time() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (id, zone) in [(0x81, "ahead"), (0x84, "up"), (0x87, "low")] {
        let mut f = fight(Mode::Versus, [6, 4], 2.4)?;
        play(&mut f, &[0; 8], 0, 0);
        f.players[0].id = id;
        f.players[0].tick = 0;
        let mut heard = vec![];
        for _ in 0..120 {
            f.tick(&Input::default());
            heard.extend(f.heard.iter().copied());
            assert!(f.players[0].combo < 2, "{zone}: a breath is no combo");
        }
        let lost = FULL - f.players[1].hp;
        assert!(lost % 3 == 0 && lost < FULL / 4, "{zone}: {lost}");
        let burns = heard.iter().filter(|&&s| s == crate::effects::BURN).count();
        // As recorded; a low one fells, so what follows may pass over.
        let wanted = match zone {
            "ahead" => 2..=2,
            "up" => 0..=0,
            _ => 1..=2,
        };
        assert!(wanted.contains(&burns), "{zone}: {burns} of {heard:?}");
        assert_eq!(lost == 0, zone == "up", "{zone}: {lost}");
    }
    Ok(())
}
#[test]
fn a_blocked_breath_costs_nothing_and_sounds_twice_at_most() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [6, 4], 2.4)?;
    play(&mut f, &[0; 8], GUARD, 0);
    f.players[0].id = 0x81;
    f.players[0].tick = 0;
    let mut heard = vec![];
    for _ in 0..120 {
        f.tick(&pads(0, GUARD));
        heard.extend(f.heard.iter().copied());
    }
    assert_eq!(f.players[1].hp, FULL);
    assert!(
        matches!(heard[..], [crate::effects::GUARDED] | [crate::effects::GUARDED, crate::effects::GUARDED]),
        "{heard:?}"
    );
    Ok(())
}
#[test]
fn the_first_flames_stop_sooner_than_the_later_ones() {
    let way = |stop| {
        let (mut speed, mut way) = (1., 0.);
        for age in 1..=31 {
            speed *= crate::effects::slowing(age, stop);
            way += speed;
        }
        (way, speed)
    };
    assert!(way(24).0 < way(48).0 && way(24).1 == 0. && way(48).1 > 0.3);
}
#[test]
fn it_lightens_for_two_steps_at_a_time() {
    use crate::view::lightning;
    assert_eq!([0, 2, 4, 106, 970].map(|t| lightning(t).map_or(0, |f| f.1)), [1, 2, 0, 1, 1]);
    assert_eq!((0..970).filter(|&t| lightning(t).is_some()).count(), 13 * 4);
}
#[test]
fn the_creature_goes_around_the_ring_and_the_flags_stay_on_their_poles() {
    use crate::view::{cloth, flight};
    let way: Vec<_> = (0..12000).map(|n| flight(n as f32 / 60.)).collect();
    assert!(way.windows(2).all(|w| w[0].distance(w[1]) < 0.6), "it jumps");
    assert!(way[600].distance(way[660]) < 0.1 && way[600].distance(way[780]) > 20.);
    let pole = Vec3::new(1., 7.8, -15.);
    for n in 0..600 {
        let cloth = cloth(pole, n as f32 / 60.);
        assert!((cloth[0].0 + cloth[1].0).distance(pole * 2.) < 0.001);
        assert!(cloth.iter().all(|(at, ..)| at.distance(pole) < 8.3));
    }
}
#[test]
fn puffs_end_with_their_last_picture() {
    let mut e = crate::effects::Effects::default();
    e.hit(glam::Vec3::Y, false);
    let puffs = |e: &crate::effects::Effects| {
        let shown = e.sparks.iter().filter(|s| s.kind == crate::effects::PUFF && s.wait == 0);
        shown.map(|s| s.age).collect::<Vec<_>>()
    };
    let seen: Vec<_> = (0..11).map(|_| (puffs(&e), e.step()).0).collect();
    assert_eq!(seen[..3], [vec![], vec![0, 0], vec![1, 1, 0, 0, 0]]);
    // The sheet has eight: a ninth would be the first again.
    assert_eq!(seen[8..], [vec![7, 7, 6, 6, 6], vec![7, 7, 7], vec![]]);
}
#[test]
fn two_draws_end_a_match_and_the_loser_on_time_goes_at_once() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [0, 1], 3.)?;
    for round in 1..=2 {
        f.time = 1;
        f.tick(&Input::default());
        assert_eq!((f.phase, f.wins.as_slice()), (Phase::Result(0), &[round, round][..]));
        let said: Vec<_> = (0..259)
            .filter_map(|n| {
                f.tick(&Input::default());
                f.said.map(|v| (n, v))
            })
            .collect();
        assert_eq!(said, [(6, 5), (136, 4)]);
        assert_eq!(f.finished(), round == 2);
        next_round(&mut f);
    }
    let mut f = fight(Mode::Versus, [0, 1], 3.)?;
    f.players[1].hp -= 1;
    f.time = 1;
    assert_eq!(f.tick(&Input::default()), Event::Finish(0));
    assert_eq!((f.gone(0, 6), f.gone(1, 6)), (None, Some(72)));
    Ok(())
}
#[test]
fn the_winner_poses_once_the_last_move_is_over() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = fight(Mode::Versus, [0, 0], 1.6)?;
    f.players[1].hp = 1;
    play(&mut f, &[PUNCH], 0, 20);
    assert_eq!(f.wins, [1, 0]);
    let posed = (0..600).position(|_| {
        f.tick(&Input::default());
        f.players[0].id == PROUD
    });
    // Not before its time, and before the next round.
    assert!(posed.is_some_and(|n| (100..290).contains(&n)) && f.round == 1, "{posed:?}");
    Ok(())
}
#[test]
fn one_hit_on_the_ground_still_gets_up() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (lying, hit) in [(0x42, 0x51), (0x43, 0x52)] {
        let mut f = fight(Mode::Versus, [0, 1], 4.)?;
        f.players[1].balance = -100;
        f.players[1].reaction = Some(Reaction { id: lying, damage: 0, launch: None });
        play(&mut f, &[], 0, 10);
        f.players[1].reaction = Some(Reaction { id: hit, damage: 5, launch: None });
        play(&mut f, &[], 0, 200);
        assert_eq!(f.players[1].id, 0, "stuck after {hit:#x}");
    }
    Ok(())
}

#[test]
fn points_are_those_of_the_disc() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let score = |presses: &[usize], button: u16, down: u16| -> Result<(u32, u8)> {
        let mut f = fight(Mode::Versus, [0, 7], 2.2)?;
        let mut told = 0;
        for t in 0..160 {
            let pressed = presses.iter().any(|&p| (p..p + 4).contains(&t));
            f.tick(&pads(if pressed { button } else { 0 } | down, 0));
            told = told.max(f.players[0].praise.0);
        }
        Ok((f.score[0], told))
    };
    assert_eq!(score(&[6], PUNCH, 0)?, (1100, 0));
    assert_eq!(score(&[6], KICK, 0)?, (2220, 0));
    assert_eq!(score(&[6], KICK, kumite_sdk::button::DOWN)?, (1280, 0));
    // The winner gets what it has left, once.
    let mut f = fight(Mode::Versus, [0, 1], 2.)?;
    f.players[0].hp = 88;
    f.players[1].hp = -1;
    for _ in 0..f.end() + 40 {
        f.tick(&Input::default());
    }
    assert_eq!(f.score[..2], [8800, 0]);
    Ok(())
}

#[test]
fn one_thrown_out_falls_to_the_ground_of_the_arena() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (arena, depth, hp) in [(3, -6000., FULL), (7, -3960., FULL), (7, -3960., 90), (7, -3960., -1)] {
        let mut f = fight(Mode::Versus, [0, 1], 2.)?;
        f.enter(arena);
        f.players[0].pos.x = EDGE + 0.1;
        (f.players[0].height, f.players[0].hp) = (600., hp);
        let mut fell = 0;
        while f.players[0].height > depth {
            f.tick(&Input::default());
            fell += 1;
            assert!(fell < 130);
        }
        // Who was not hit lies there whole; the others dissolve.
        assert_eq!((f.ring_out, f.gone(0, 100).is_some()), (hp >= 0, hp < FULL));
        assert!(fell > 70);
        // The picture stays for a while after the landing, and the round ends at its own time after that.
        let mut wait = 0;
        while !matches!(f.phase, Phase::Result(n) if n >= fight::CUT) {
            f.tick(&Input::default());
            wait += 1;
            assert!(wait < 130);
        }
        assert!(wait > 122, "{wait}");
        assert_eq!(f.end(), if hp < 0 { fight::OVER } else { fight::CUT + 226 });
    }
    Ok(())
}

#[test]
fn a_kept_round_plays_the_same_again() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut g = Divide::open()?;
    g.picks = [Pick { id: 2, costume: 1 }, Pick { id: 5, costume: 0 }];
    (g.arena, g.options.breaks, g.shelf.keep) = (3, true, true);
    g.start(Mode::Solo);
    // Two rounds, so that the second starts with what the first left.
    for round in [1, 2] {
        let mut n = 0u32;
        while g.saving.is_none() {
            n += 1;
            assert!(n < 9000, "the round does not end");
            let pad = [0, KICK, button::RIGHT, button::RIGHT | PUNCH, button::LEFT][(n / 7 * 31 % 5) as usize];
            g.battle(&Input { pads: [pad, 0, 0, 0], ..Input::default() });
            if n == 200 {
                // A pause is not in it.
                [1, 30].into_iter().for_each(|_| g.battle(&key(Key::Start)));
            }
        }
        let fight = g.game.as_ref().unwrap();
        assert_eq!(fight.round, round);
        let end = (fight.hash(), fight.wins.clone());
        let mut show = reel::Show::new(vec![(0, g.last.clone().unwrap())], 0, false);
        let mut again = show.fight()?;
        while let reel::Scene::Tick(pads) = show.tick(&Input::default(), true) {
            again.tick(&Input { pads: [pads[0], pads[1], 0, 0], ..Input::default() });
        }
        assert_eq!((again.hash(), again.wins), end);
        g.battle(&key(Key::Down));
        g.battle(&key(Key::Start));
        assert_eq!((g.saving, g.shelf.reels.len()), (None, usize::from(round)));
        g.battle(&Input::default());
    }
    // The original's secret: all shoulders and down held at the choice, and the computer plays both.
    let all = button::SHOULDERS.iter().fold(button::DOWN, |a, b| a | b);
    g.shelf.keep = false;
    for (held, watch) in [(button::DOWN, false), (all, true)] {
        g.go(Page::Title);
        (g.front, g.opening) = (1, ui::OPENING);
        g.tick(&Input { pads: [held, 0, 0, 0], ..key(Key::Start) });
        assert_eq!((g.page, g.watch), (Page::Duel, watch));
        g.start(Mode::Versus);
        // In the second round too.
        for _ in 0..9000 {
            g.battle(&Input::default());
            if g.game.as_ref().unwrap().round == 2 {
                break;
            }
        }
        for _ in 0..900 {
            g.battle(&Input::default());
        }
        assert_eq!(g.game.as_ref().unwrap().round, 2);
        let moved = g.game.as_ref().unwrap().players.iter().any(|p| p.hp < player::FULL);
        assert_eq!(moved, watch, "the computer fights only when asked");
    }
    // From the page to the round and back.
    g.go(Page::Reels);
    for k in [Key::Button(2), Key::Button(2), Key::Start] {
        g.tick(&key(k));
        g.draw([960., 720.])?;
    }
    assert_eq!(g.page, Page::Battle);
    for n in 0..900 {
        g.tick(&Input::default());
        if n % 60 == 0 {
            g.draw([960., 720.])?;
        }
    }
    g.tick(&key(Key::Button(3)));
    assert_eq!(g.page, Page::Reels);
    Ok(())
}

#[test]
fn a_challenger_takes_the_tower() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut g = Divide::open()?;
    g.choose(0);
    (g.beaten, g.arcade_score) = (1, 700);
    g.tower();
    g.start(Mode::Arcade);
    let press = |side, k| Input { keys: vec![(side, k)], ..Input::default() };
    let until_play = |g: &mut Divide| {
        for _ in 0..600 {
            if g.game.as_ref().unwrap().phase == Phase::Play {
                return;
            }
            g.battle(&Input::default());
        }
        panic!("the round does not start");
    };
    let win = |g: &mut Divide, who: usize| {
        for _ in 0..g.options.goal {
            until_play(g);
            let fight = g.game.as_mut().unwrap();
            (fight.players[1 - who].hp, fight.time) = (1, 1);
            for _ in 0..1500 {
                g.battle(&Input::default());
                if g.asks() || g.page != Page::Battle || matches!(g.game.as_ref().unwrap().phase, Phase::Ready(_)) {
                    break;
                }
            }
        }
    };
    until_play(&mut g);
    for k in [(1, Key::Start), (0, Key::Button(2))] {
        g.battle(&press(k.0, k.1));
    }
    (0..COMES).for_each(|_| g.battle(&Input::default()));
    g.draw([960., 720.])?;
    g.battle(&press(1, Key::Right));
    g.battle(&press(1, Key::Button(2)));
    let fight = g.game.as_ref().unwrap();
    assert_eq!((fight.mode, fight.players[1].fighter, fight.score[0]), (Mode::Versus, 1, 700));
    // The challenger wins; the other is asked, and may try again before giving up.
    win(&mut g, 1);
    assert!(g.asks());
    assert_eq!((g.seat, g.beats, g.beaten, g.saved.units[1].used), (1, 1, 0, 1));
    g.battle(&press(1, Key::Start));
    assert!(g.asks());
    g.battle(&press(0, Key::Start));
    win(&mut g, 1);
    assert_eq!(g.beats, 2);
    for k in [Key::Up, Key::Start] {
        g.battle(&press(0, k));
    }
    assert_eq!(g.page, Page::Briefing);
    g.draw([960., 720.])?;
    // They go on from their own side.
    g.start(Mode::Arcade);
    win(&mut g, 1);
    assert_eq!((g.page, g.beaten.count_ones(), g.tally), (Page::Briefing, 1, [2, 0, 0]));
    Ok(())
}

#[test]
fn a_lost_tower_ends_with_game_over() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut g = Divide::open()?;
    g.choose(0);
    g.tower();
    g.start(Mode::Arcade);
    let fight = g.game.as_mut().unwrap();
    (fight.wins, fight.phase) = (vec![0, fight.goal], Phase::Result(0));
    for _ in 0..1500 {
        g.battle(&Input::default());
    }
    assert!(g.asks());
    g.battle(&key(Key::Down));
    g.battle(&key(Key::Start));
    for _ in 0..GONE[1] {
        assert!(g.page == Page::Battle && !g.asks());
        g.battle(&Input::default());
    }
    g.draw([960., 720.])?;
    g.battle(&Input::default());
    assert_eq!(g.page, Page::Title);
    Ok(())
}

#[test]
fn a_tail_swings_in_one_piece_and_over_the_floor() {
    use glam::{Mat4, Vec3};
    let gear = crate::gear::of("assets/fighters/io_1.glb");
    let long: Vec<f32> = gear.iter().flat_map(|g| g.links.iter().map(|l| l.1)).collect();
    let mut tail = crate::gear::Worn::new(gear);
    for tick in 0..400u32 {
        // It stands, turns fast, falls to the floor; then the fight is somewhere else at once.
        let turn = if tick > 60 { tick as f32 * 0.3 } else { 0. };
        let place = Vec3::new(if tick > 300 { 8. } else { 0. }, if tick > 200 { 0.15 } else { 1.3 }, 0.);
        let body = Mat4::from_translation(place) * Mat4::from_rotation_y(turn);
        let links = tail.hang(&[body; 21], if tick > 300 { tick + 500 } else { tick });
        assert_eq!(links.len(), long.len());
        for (i, l) in links.iter().enumerate() {
            let end = l.transform_point3(Vec3::X * long[i]);
            assert!((l.determinant() - 1.).abs() < 1e-3 && end.y > -0.01, "{tick} {i} {end}");
            let next = links.get(i + 1).map_or(end, |n| n.w_axis.truncate());
            assert!(end.distance(next) < 1e-3, "{tick}: link {i} ends at {end}, the next starts at {next}");
        }
    }
    assert!(crate::gear::of("assets/fighters/io_1_shadow.glb").is_empty());
}

#[test]
fn winners_are_seen_from_all_over() {
    let all: Vec<_> = (0..600).map(crate::view::spot).collect();
    let range = |n: usize| (all.iter().map(|s| s[n]).fold(9., f32::min), all.iter().map(|s| s[n]).fold(-9., f32::max));
    for (n, (from, to)) in [(-1.571, 1.571), (2., 4.), (0.4, 1.2)].into_iter().enumerate() {
        let (low, high) = range(n);
        assert!(low >= from && high <= to && high - low > 0.95 * (to - from), "{n}: {low} {high}");
    }
}

#[test]
fn a_boss_lies_there_for_its_last_words() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    let mut f = Fight::new(Mode::Arcade, [0, 8])?;
    f.boss = Some(0);
    f.players[1].hp = -1;
    assert_eq!(f.gone(1, 100), Some(100));
    f.wins[f.seat] = f.goal;
    assert_eq!(f.gone(1, 100), None);
    Ok(())
}

#[test]
fn a_winner_past_the_edge_falls_too_and_still_wins() -> Result<()> {
    if !pak()? {
        return Ok(());
    }
    for (foe, past) in [(9, 0.5), (8, 0.5), (1, 0.5), (1, -0.5)] {
        let mut f = Fight::new(Mode::Arcade, [0, foe])?;
        f.phase = Phase::Result(1);
        f.players[0].out = true;
        f.players[1].pos.x = f.edge + past;
        for _ in 0..200 {
            f.tick(&Input::default());
        }
        assert_eq!((f.winner(), f.players[1].placed(1.).1 < -10.), (Some(1), past > 0.));
    }
    Ok(())
}

#[test]
fn the_ninth_arena_glows_red_and_goes_dark() {
    let all: Vec<_> = (0..54).map(crate::view::ember).collect();
    assert_eq!([0, 8, 16, 24].map(|v| all.iter().filter(|&&a| a == v).count()), [15, 16, 16, 7]);
    assert_eq!(crate::view::ember(54 + 27), 24);
}
