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
        for _ in 0..30 {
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
    for k in [Key::Up, Key::Start, Key::Start, Key::Button(0)] {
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
                Action::Hit,
                Action::Down,
                Action::Attack(Attack::Strike),
                Action::Attack(Attack::Kick),
                Action::Attack(Attack::Power),
                Action::Attack(Attack::Sweep),
            ] {
                let clip = m
                    .clips
                    .iter()
                    .find(|c| c.slot == action.slot(id))
                    .unwrap_or_else(|| panic!("{} {action:?}", def.file));
                if let Action::Attack(kind) = action {
                    assert!(action.time(id, kind.motion(id).startup, clip.seconds) <= clip.seconds + 0.001);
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
        g.tick(&key(Key::Start));
        g.draw(size)?;
        g.tick(&key(Key::Down));
        g.tick(&key(Key::Start));
        assert_eq!(g.page, Page::Select(0));
    }
    assert_eq!(count, 4366);
    // A completed arcade run visits every other fighter exactly once, even for a boss pick.
    for hero in 0..COUNT {
        g.bout = 0;
        g.picks[0].id = hero;
        g.start(Mode::Arcade);
        let mut seen = [false; COUNT];
        seen[hero] = true;
        for _ in 1..COUNT {
            let opponent = g.picks[1].id;
            assert!(!seen[opponent]);
            seen[opponent] = true;
            let fight = g.game.as_mut().unwrap();
            fight.wins = [2, 0];
            fight.phase = Phase::Result(60);
            g.tick(&key(Key::Start));
        }
        assert_eq!(g.page, Page::Clear);
    }
    Ok(())
}
