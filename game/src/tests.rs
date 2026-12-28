use super::*;
use crate::fight::{Action, CLOCK, Phase};
use crate::moves::Attack;
use sdk::Call;
use std::{fs::File, io::BufReader};

fn key(k: Key) -> Input {
    Input { keys: vec![(0, k)], ..Default::default() }
}
fn pads(a: u16, b: u16) -> Input {
    Input { pads: [a, b, 0, 0], ..Default::default() }
}
fn close(mode: Mode) -> Fight {
    let mut game = Fight::new(mode, [0, 0]);
    game.phase = Phase::Play;
    game.players[0].pos.x = -0.6;
    game.players[1].pos.x = 0.6;
    game
}
fn strike(a: u16, b: u16) -> [u8; 2] {
    let mut f = close(Mode::Versus);
    for _ in 0..70 {
        f.tick(&pads(a, b));
    }
    f.players.map(|p| p.hp)
}

#[test]
fn hits_trade_once_and_guard_has_two_heights() {
    assert_eq!(strike(1, 1), [91, 91]);
    assert_eq!(strike(8, 4), [100, 100]);
    assert_eq!(strike(button::DOWN | 2, 4), [100, 84]);
    assert_eq!(strike(button::DOWN | 2, button::DOWN | 4), [100, 100]);
    assert_eq!(strike(2, button::DOWN | 4), [100, 86]);
    assert_eq!(strike(8, button::UP), [100, 100]);
    assert_eq!(strike(0, 8), [76, 100]);
}

#[test]
fn practice_recovers_and_pause_stops_time() {
    let mut f = close(Mode::Practice);
    for _ in 0..32 {
        f.tick(&pads(2, 8));
    }
    assert_eq!(f.players.map(|p| p.hp), [100, 86]);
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
    assert_eq!(f.players[1].hp, 100);
    assert_eq!(f.time, CLOCK);
}

#[test]
fn knockout_and_time_are_first_to_two() {
    let mut f = close(Mode::Versus);
    f.players[1].hp = 1;
    for _ in 0..16 {
        f.tick(&pads(1, 0));
    }
    assert_eq!(f.wins, [1, 0]);
    assert_eq!(f.players[1].action, Action::Down);
    for _ in 0..250 {
        f.tick(&Input::default());
    }
    assert_eq!((f.round, f.phase), (2, Phase::Play));
    assert_eq!(f.players[1].hp, 100);
    f.time = 1;
    f.players[1].hp = 99;
    assert_eq!(f.tick(&Input::default()), Event::Finish(0));
    assert!(f.finished());
    for _ in 0..46 {
        f.tick(&Input::default());
    }
    assert_eq!(f.tick(&key(Key::Start)), Event::Continue);
}

#[test]
fn demo_finishes_and_accepts_takeover() {
    let mut f = Fight::new(Mode::Demo, [0, 4]);
    f.tick(&key(Key::Start));
    assert_eq!(f.mode, Mode::Solo);
    for id in 0..COUNT {
        let mut f = Fight::new(Mode::Demo, [id, (id + 1) % COUNT]);
        for _ in 0..18000 {
            if f.tick(&Input::default()) == Event::Leave {
                break;
            }
            assert!(f.players.iter().all(|p| p.pos.abs().max_element() <= 11.701));
            assert!(f.players[0].pos.distance(f.players[1].pos) > 0.7);
        }
        assert!(f.finished(), "stuck on {id}");
    }
}

#[test]
fn ring_out_requires_a_hit_and_practice_has_no_ring_out() {
    for mode in [Mode::Versus, Mode::Practice] {
        let mut f = close(mode);
        f.players[0].pos.x = 10.4;
        f.players[1].pos.x = 11.6;
        for _ in 0..160 {
            f.tick(&pads(8, 0));
        }
        assert_eq!(f.ring_out, mode == Mode::Versus);
        assert_eq!(f.wins[0], u8::from(mode == Mode::Versus));
    }
}

#[test]
fn every_costume_motion_and_stage() -> Result<()> {
    let Some(path) = std::env::var_os("OK_ZD_PAK") else { return Ok(()) };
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
        Call::Exit(e) | Call::Log(e) => panic!("{e}"),
        _ => Some(vec![]),
    });
    let mut g = Divide::open()?;
    let size = [960., 540.];
    g.draw(size)?;
    for k in [Key::Button(0), Key::Up, Key::Start, Key::Start, Key::Button(0)] {
        g.tick(&key(k));
    }
    assert_eq!(g.page, Page::Gallery);
    // On a 4:3 screen the control bars must sit outside the centered 16:9 safe area.
    let bars: Vec<_> = ui::draw(&g, [640., 480.], 0, None)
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
            assert_eq!(m.clips.len(), def.clips);
            count += m.clips.len();
            for n in 0..m.clips.len() {
                m.pose(glam::Mat4::IDENTITY, Some(n), m.clips[n].seconds * 0.51)?;
            }
            for action in [
                Action::Idle,
                Action::Step(false),
                Action::Step(true),
                Action::Block(false),
                Action::Block(true),
                Action::Hit(moves::Level::High),
                Action::Down,
                Action::Guarded(true),
                Action::Guarded(false),
                Action::Dash(false),
                Action::Dash(true),
                Action::Hit(moves::Level::Low),
                Action::Hit(moves::Level::Mid),
                Action::Thrown,
                Action::Toss,
                Action::Rise,
                Action::Catch,
                Action::Hang,
                Action::Climb,
                Action::Fall,
            ]
            .into_iter()
            .chain(Attack::ALL.map(Action::Attack))
            {
                let clip = m
                    .clips
                    .iter()
                    .find(|c| c.slot == action.slot(id))
                    .unwrap_or_else(|| panic!("{} {action:?}", def.file));
                if let Action::Attack(kind) = action {
                    let frame = kind.motion(id).startup;
                    let peak = action.time(id, frame, clip.seconds);
                    assert!(peak > 0. && peak <= clip.seconds + 0.001, "{} {action:?}", def.file);
                    assert_eq!(action.time(id, frame + 1, clip.seconds), peak);
                    let mv = kind.motion(id);
                    if let Some((slot, t)) = kind.recovery(id, mv.startup + mv.active) {
                        assert_eq!(t, 0.);
                        assert!(m.clips.iter().any(|clip| clip.slot == slot), "Missing recovery {slot} for {id}");
                        assert_eq!(kind.recovery(id, mv.duration), Some((slot, 1.)));
                    }
                }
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
            Some(fight::Impact { point: glam::Vec2::new(-1., 2.), low: true, blocked: true, heavy: false, age: 1 });
        let scene = g.view.battle(&g.data, g.picks, g.arena, fight, 16. / 9.)?;
        let (color, at) = scene.flash.unwrap();
        assert_eq!(at, [-1., 0.42, 2.]);
        assert!(color[2] > color[0] && color[0] > 0.);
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
    g.clock = SELECT_TICKS - 1;
    g.tick(&Input::default());
    assert_eq!(g.page, Page::Battle);
    assert_eq!(g.arena, 1);
    g.draw(size)?;
    g.choose(0);
    g.clock = SELECT_TICKS - 1;
    g.tick(&Input::default());
    assert_eq!(g.page, Page::Briefing);
    g.options.bonus = true;
    g.choose(0);
    g.tick(&key(Key::Left));
    assert_eq!(g.picks[0].id, COUNT - 1);
    g.draw(size)?;
    g.options.bonus = false;
    g.go(Page::Title);
    g.front = 0;
    g.tick(&key(Key::Up));
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Options);
    for _ in 0..settings::EXTRAS {
        g.tick(&key(Key::Down));
    }
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Mode);
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Select(0));
    assert_eq!(g.roster(), COUNT);
    // Both keyboard seats can change and lock on the same tick.
    g.go(Page::Title);
    g.front = 0;
    g.tick(&key(Key::Down));
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Duel);
    g.tick(&Input { keys: vec![(0, Key::Right), (1, Key::Left)], ..Default::default() });
    assert_eq!(g.picks.map(|p| p.id), [1, 6]);
    g.draw(size)?;
    g.tick(&Input { keys: vec![(1, Key::Button(2)), (0, Key::Button(2))], ..Default::default() });
    assert_eq!(g.game.as_ref().unwrap().mode, Mode::Versus);
    g.tick(&key(Key::Back));
    g.tick(&key(Key::Down));
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Options);
    g.tick(&key(Key::Right));
    g.tick(&key(Key::Down));
    g.tick(&key(Key::Left));
    g.tick(&key(Key::Down));
    g.tick(&key(Key::Right));
    g.draw(size)?;
    g.tick(&key(Key::Back));
    g.tick(&key(Key::Button(3)));
    let f = g.game.as_ref().unwrap();
    assert_eq!((f.goal, f.limit, f.skill), (1, 75 * 60, 8));
    g.options = settings::Settings::default();
    g.go(Page::Title);
    g.front = 0;
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Select(0));
    g.tick(&key(Key::Start));
    assert_eq!(g.page, Page::Briefing);
    g.draw(size)?;
    for _ in 0..135 {
        g.tick(&Input::default());
    }
    assert_eq!(g.page, Page::Battle);
    // A completed arcade run visits every other fighter exactly once, even for a boss pick.
    for hero in 0..COUNT {
        g.bout = 0;
        g.picks[0].id = hero;
        g.start(Mode::Arcade);
        let mut seen = [false; COUNT];
        seen[hero] = true;
        for _ in 1..COUNT {
            assert_eq!(g.page, Page::Briefing);
            g.tick(&key(Key::Start));
            let opponent = g.picks[1].id;
            assert!(!seen[opponent]);
            seen[opponent] = true;
            let fight = g.game.as_mut().unwrap();
            assert_eq!(fight.score[0], g.bout as u32 * 1234);
            fight.score[0] += 1234;
            fight.wins = [2, 0];
            fight.phase = Phase::Result(60);
            g.tick(&key(Key::Start));
        }
        assert_eq!(g.page, Page::Clear);
    }
    Ok(())
}

#[test]
fn directions_are_relative_and_dash_needs_two_taps() {
    use button::*;
    for forward in [LEFT, RIGHT] {
        let back = forward ^ (LEFT | RIGHT);
        let commands =
            [1, 2, 8, DOWN | 2, DOWN | 1, forward | 1, forward | 2, back | 1, back | 2, forward | 8, UP | 2, 5];
        for (a, pad) in Attack::ALL.into_iter().zip(commands) {
            assert_eq!(Attack::command(pad, pad, forward), Some(a));
        }
    }
    let mut f = Fight::new(Mode::Versus, [1, 2]);
    f.phase = Phase::Play;
    for mask in [RIGHT, 0, RIGHT] {
        f.tick(&pads(mask, mask));
    }
    assert_eq!(f.players.map(|p| p.action), [Action::Dash(true), Action::Dash(false)]);
    for _ in 0..12 {
        f.tick(&Input::default());
    }
    assert!(f.players[0].pos.x > 0. && f.players[1].pos.x > 2.);
}

#[test]
fn throw_beats_standing_guard_but_can_be_broken_or_ducked() {
    assert_eq!(strike(5, 4), [100, 79]);
    assert_eq!(strike(5, button::DOWN | 4), [100, 100]);
    assert_eq!(strike(5, 5), [100, 100]);
    let mut f = close(Mode::Versus);
    for i in 0..20 {
        f.tick(&pads(5, if i == 7 { 5 } else { 0 }));
    }
    assert_eq!(f.players.map(|p| p.hp), [100; 2]);
    assert!(matches!(f.feedback, Some((0, fight::Response::Escape, 0, _))));
}

#[test]
fn followups_buffer_during_hit_stop_and_scale_damage() {
    for id in 0..COUNT {
        let mut f = close(Mode::Versus);
        f.players[0].fighter = id;
        for (n, input) in [1, 2, 8].into_iter().enumerate() {
            f.tick(&pads(input, 0));
            let mut hit = false;
            for _ in 0..50 {
                if f.tick(&Input::default()) == Event::Hit {
                    hit = true;
                    break;
                }
            }
            assert!(hit, "{id} hit {}", n + 1);
            assert_eq!(f.players[0].combo, n as u8 + 1, "{id}");
        }
        assert_eq!(f.players[1].action, Action::Down);
        if id == 0 {
            assert_eq!(f.players[1].hp, 100 - 9 - 12 - 19);
        }
    }
}

#[test]
fn active_window_hits_a_late_approach_only_once() {
    let mut f = close(Mode::Versus);
    f.players[1].pos.x = 1.11;
    for _ in 0..10 {
        f.tick(&pads(1, 0));
    }
    assert_eq!(f.players[1].hp, 100);
    assert_eq!(f.tick(&pads(0, button::LEFT)), Event::None);
    assert_eq!(f.tick(&pads(0, button::LEFT)), Event::Hit);
    for _ in 0..14 {
        f.tick(&Input::default());
    }
    assert_eq!(f.players[1].hp, 91);
}

#[test]
fn jumping_kick_clears_sweeps_and_guard_speeds_up_recovery() {
    assert_eq!(strike(button::UP | 2, button::DOWN | 2), [100, 82]);
    let mut f = close(Mode::Versus);
    for _ in 0..54 {
        f.tick(&pads(8, 0));
    }
    assert_eq!(f.players[1].action, Action::Down);
    for _ in 0..6 {
        f.tick(&pads(0, 4));
    }
    assert_eq!(f.players[1].action, Action::Rise);
    for _ in 0..23 {
        f.tick(&pads(0, 4));
    }
    assert_eq!(f.players[1].action, Action::Block(false));
}

#[test]
fn ledge_recovery_is_once_per_round_and_low_attacks_can_interrupt() {
    for save in [true, false] {
        let mut f = close(Mode::Versus);
        f.players[0].pos.x = 10.4;
        f.players[1].pos.x = 11.6;
        for _ in 0..60 {
            f.tick(&pads(8, 0));
        }
        assert_eq!(f.players[1].action, Action::Hang);
        assert!(!f.ring_out);
        if save {
            for _ in 0..46 {
                f.tick(&pads(0, 4));
            }
            assert_eq!(f.players[1].action, Action::Block(false));
            assert_eq!(f.players[1].hp, 76);
            f.players[0].pos.x = 10.4;
            f.players[1].pos.x = 11.6;
            for _ in 0..40 {
                f.tick(&pads(8, 0));
            }
        } else {
            for _ in 0..26 {
                f.tick(&pads(button::DOWN | 2, 0));
            }
        }
        assert!(f.ring_out);
        assert_eq!(f.wins, [1, 0]);
    }
}

#[test]
fn high_damage_and_repeated_demo_matches_are_deterministic() {
    let mut f = close(Mode::Versus);
    f.players[0].fighter = 6;
    for _ in 0..45 {
        f.tick(&pads(button::RIGHT | 8, 0));
    }
    assert_eq!(f.players[1].hp, 70);
    for id in 0..COUNT {
        let mut first = Fight::new(Mode::Demo, [id, (id + 5) % COUNT]);
        first.skill = (id % 10) as u8;
        let mut second = Fight::new(first.mode, first.players.map(|p| p.fighter));
        second.skill = first.skill;
        for _ in 0..7500 {
            let event = first.tick(&Input::default());
            assert_eq!(event, second.tick(&Input::default()));
            for (a, b) in first.players.iter().zip(second.players) {
                assert_eq!((a.action, a.hp, a.pos), (b.action, b.hp, b.pos));
            }
            if event == Event::Leave {
                break;
            }
        }
        assert!(first.finished());
    }
}

#[test]
fn armor_only_amplifies_followup_hits_on_the_broken_plate() {
    use moves::Level::*;
    let mut f = close(Mode::Practice);
    let p = &mut f.players[1];
    assert_eq!(p.absorb(Mid, 24), 24);
    assert_eq!(p.absorb(Mid, 9), 9);
    assert_eq!(p.armor, [30, 0, 30]);
    assert_eq!(p.absorb(Mid, 13), 16);
    assert_eq!(p.absorb(High, 11), 11);
    assert_eq!(p.absorb(Grab, 21), 21);
    assert_eq!(p.armor, [19, 0, 30]);
    for _ in 0..125 {
        f.tick(&Input::default());
    }
    assert_eq!(f.players[1].armor, [30; 3]);
}

#[test]
fn replay_keeps_result_and_does_not_run_the_simulation() {
    let mut f = close(Mode::Versus);
    f.wins = [1, 0];
    f.players[1].hp = 1;
    for _ in 0..150 {
        f.tick(&Input::default());
    }
    for _ in 0..80 {
        f.tick(&pads(1, 0));
    }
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
        assert_eq!((f.ticks, f.phase, f.wins), (end, phase, [2, 0]));
    }
    assert_eq!(f.tick(&key(Key::Start)), Event::Continue);
}

#[test]
fn dummy_can_guard_at_either_height_and_keeps_setting_on_restart() {
    for (dummy, pad, damage) in [(1, 8, 0), (2, button::DOWN | 2, 0), (2, 2, 14)] {
        let mut f = close(Mode::Practice);
        f.dummy = dummy;
        for _ in 0..65 {
            f.tick(&pads(pad, 0));
        }
        assert_eq!(f.players[1].hp, 100 - damage);
        f.tick(&key(Key::Start));
        f.tick(&key(Key::Button(2)));
        assert_eq!(f.dummy, dummy);
        assert_eq!(f.players[1].hp, 100);
    }
}

#[test]
fn three_button_controls_and_four_button_alternative() {
    use button::*;
    let mut s = settings::Settings::default();
    assert_eq!(s.buttons(1), 4);
    assert_eq!(s.buttons(2), 1);
    assert_eq!(s.buttons(4), 1);
    assert_eq!(s.buttons(8), 2);
    for (press, kind) in [
        (5, Attack::Throw),
        (12, Attack::Power),
        (RIGHT | 10, Attack::Special),
        (UP | 8, Attack::Leap),
        (DOWN | 8, Attack::Sweep),
    ] {
        let mask = s.buttons(press);
        assert_eq!(Attack::command(mask, mask, RIGHT), Some(kind));
    }
    s.change(7, 1);
    for p in [1, 2, 4, 8, RIGHT | 8, DOWN | 4] {
        assert_eq!(s.buttons(p), p);
    }
}

#[test]
fn jump_height_is_decided_at_takeoff_and_holding_repeats() {
    use button::*;
    for (held, landing, apex) in [(1, 53, 1.9), (12, 53, 1.9), (13, 74, 4.45), (25, 74, 4.45)] {
        let mut f = close(Mode::Versus);
        let mut peak = 0f32;
        for t in 1..=landing + 15 {
            f.tick(&pads(if t <= held { UP } else { 0 }, 0));
            let p = f.players[0];
            assert_eq!(p.pos.y, 0.);
            assert_eq!(p.height() > 0., t > 13 && t < landing);
            peak = peak.max(p.height());
            assert_eq!(p.action, if t < landing + 15 { Action::Jump } else { Action::Idle });
        }
        assert!((peak - apex).abs() < 0.01);
    }
    let mut f = close(Mode::Versus);
    let start = f.players[1].pos.x;
    for _ in 0..89 {
        f.tick(&pads(0, UP | RIGHT));
    }
    assert_eq!(f.players[1].air, 1);
    assert!(f.players[1].pos.x > start + 2.);
    assert_eq!(f.players[1].height(), 0.);
}

#[test]
fn air_kick_only_contacts_when_the_target_is_in_reach() {
    use button::*;
    for (press, expected_hp) in [(25, 100), (55, 82)] {
        let mut f = close(Mode::Versus);
        for t in 1..=90 {
            f.tick(&pads(
                if t == press {
                    2
                } else if t < 20 {
                    UP
                } else {
                    0
                },
                0,
            ));
            if t == press {
                assert_eq!(f.players[0].action, Action::Attack(Attack::Leap));
            }
        }
        assert_eq!(f.players[1].hp, expected_hp);
    }
}

#[test]
fn zero_can_kick_but_cannot_jab_from_the_opening_distance() {
    for (pad, expected_hp) in [(1, 100), (2, 86)] {
        let mut f = Fight::new(Mode::Versus, [0, 7]);
        f.phase = Phase::Play;
        // Include the five ticks of hit stop before testing recovery.
        for t in 0..=49 {
            f.tick(&pads(if t == 0 { pad } else { 0 }, 0));
            if t < 20 {
                assert_eq!(f.players[1].hp, 100);
            }
        }
        assert_eq!(f.players[1].hp, expected_hp);
        assert_eq!(f.players[0].action, Action::Idle);
    }
}

#[test]
fn crouch_ducks_a_punch_but_needs_a_low_guard_to_stop_a_sweep() {
    use button::*;
    let mut f = close(Mode::Versus);
    for _ in 0..90 {
        f.tick(&pads(DOWN, 0));
    }
    assert_eq!(f.players[0].action, Action::Crouch);
    assert_eq!(f.players[0].pos.y, 0.);
    assert_eq!(strike(1, DOWN), [100, 100]);
    assert_eq!(strike(DOWN | 2, DOWN), [100, 84]);
    assert_eq!(strike(DOWN | 2, DOWN | 4), [100, 100]);
}

#[test]
fn round_settings_survive_restarts_and_untimed_play() {
    let mut f = close(Mode::Versus);
    assert_eq!(f.time, 60 * 60);
    f.limit = 0;
    f.time = 0;
    f.goal = 3;
    f.armor = true;
    f.camera = settings::Camera::Wide;
    for _ in 0..3700 {
        f.tick(&Input::default());
    }
    assert_eq!(f.phase, Phase::Play);
    for round in 1..=3 {
        f.players[1].hp = 0;
        assert_eq!(f.tick(&Input::default()), Event::Finish(0));
        assert_eq!(f.finished(), round == 3);
        for _ in 0..250 {
            f.tick(&Input::default());
        }
        assert_eq!(f.wins, [round, 0]);
        assert!(f.armor && f.camera == settings::Camera::Wide);
        assert_eq!(f.time, 0);
    }
}

#[test]
fn three_punches_can_chain_on_a_miss_or_a_block() {
    for (gap, guard) in [(2.46, 0), (1.2, 4), (1.2, 0)] {
        let mut f = close(Mode::Versus);
        f.players[1].pos.x = f.players[0].pos.x + gap;
        let mut sequence = Vec::new();
        for t in 0..80 {
            let p = if [0, 10, 22].contains(&t) { 1 } else { 0 };
            f.tick(&pads(p, guard));
            if let Action::Attack(a) = f.players[0].action
                && sequence.last() != Some(&a)
            {
                sequence.push(a);
            }
        }
        assert_eq!(sequence, [Attack::Strike, Attack::Hook, Attack::Lunge]);
        if guard == 4 {
            assert_eq!(f.players[1].hp, 100);
        } else {
            assert!(f.players[1].hp < 100);
        }
    }
}

#[test]
fn versus_handicap_is_per_player_and_applies_on_every_round() {
    let mut settings = settings::Settings::default();
    settings.change(4, 1);
    settings.change(5, -1);
    assert_eq!(settings.health, [75, 25]);
    for mode in [Mode::Arcade, Mode::Practice, Mode::Solo, Mode::Versus] {
        let mut game = close(mode);
        game.set_handicap(settings.health);
        let expected = if mode == Mode::Versus { settings.health } else { [100, 100] };
        assert_eq!(game.players.map(|p| p.hp), expected);
        if mode == Mode::Versus {
            game.time = 1;
            assert_eq!(game.tick(&Input::default()), Event::Finish(0));
            for _ in 0..150 {
                game.tick(&Input::default());
            }
            assert_eq!(game.round, 2);
            assert_eq!(game.players.map(|p| p.trailing_hp), expected);
        }
    }
}

#[test]
fn early_arcade_opponent_spaces_then_engages_and_reacts_to_pressure() {
    let mut f = Fight::new(Mode::Arcade, [0, 1]);
    f.skill = 0;
    f.phase = Phase::Play;
    for _ in 0..130 {
        f.tick(&Input::default());
    }
    assert!(f.players[1].pos.x > 1.5);
    assert_eq!(f.players[0].hp, 100);
    let mut press = fight::Fight::new(Mode::Arcade, [0, 1]);
    press.skill = 0;
    press.phase = Phase::Play;
    for _ in 0..35 {
        press.tick(&pads(button::RIGHT, 0));
    }
    assert_ne!(press.players[1].action, Action::Idle);
    for _ in 0..600 {
        f.tick(&Input::default());
    }
    assert!(f.players[0].hp < 100);
}
