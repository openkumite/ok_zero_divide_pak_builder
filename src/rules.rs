//! The fighting rules of the disc: each fighter's commands, moves, hit volumes and throws, from sections 0, 1, 2, 3, 9,
//! 12, 13 and 14 of `UNIT/<NAME>1.DAT` (a fighter's two costumes share them). Both files are streams of little-endian
//! i16 that `game/src/rules.rs` reads back. Lengths stay in the console's units, 256 a metre, in glTF's axes.
use anyhow::{Context, Result, ensure};
use ok_converter_common::io::{DiscFile, Vfs};
use ok_zero_divide_converter::{
    archive::{Table, lz},
    disc::Game,
    fighter::NAMES,
    motion::{Curves, Rig},
    skeleton::{Pose, Quat, Skeleton, Vec3, rotation, same_side},
};
use std::collections::HashMap;

pub const VERSION: i16 = 2;
/// The part of the body that each bone belongs to, by the bones' numbers and the shapes of the damage diagrams; 0: that
/// of the bone it hangs from. No data on the disc names them: they are read off the diagrams.
#[rustfmt::skip]
fn parts(id: usize) -> &'static [u8] {
    match id {
        1 => &[4, 2, 3, 5, 6, 0, 7, 8, 0, 9, 0, 0, 10, 0, 0, 11, 0, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 14, 15, 13],
        6 => &[4, 2, 2, 3, 5, 6, 0, 0, 0, 0, 7, 8, 0, 0, 0, 0, 9, 10, 0, 11, 12, 0, 13, 14, 15],
        7 => &[4, 2, 2, 3, 5, 6, 0, 0, 0, 0, 7, 8, 0, 0, 0, 0, 9, 10, 0, 11, 12, 0, 13, 0, 0, 14],
        9 => &[2, 7, 7, 9, 10, 8, 11, 11, 13, 14, 12, 5, 6, 3, 4],
        10 => &[3, 5, 5, 6, 6, 0, 0, 0, 7, 7, 8, 8, 0, 0, 0, 9, 10, 0, 11, 12, 0, 4, 13],
        _ => &[4, 2, 3, 5, 6, 0, 0, 7, 8, 0, 0, 9, 10, 13, 11, 12, 14],
    }
}
/// The clips a fighter's moves play.
const CLIPS: usize = 256;

pub fn i16_at(b: &[u8], at: usize) -> Result<i16> {
    let v = b.get(at..at + 2).with_context(|| format!("a rule at {at:#x} is outside its section"))?;
    Ok(i16::from_le_bytes([v[0], v[1]]))
}
pub fn u16_at(b: &[u8], at: usize) -> Result<usize> {
    Ok(usize::from(i16_at(b, at)? as u16))
}
pub fn u32_at(b: &[u8], at: usize) -> Result<usize> {
    Ok(u16_at(b, at)? | u16_at(b, at + 2)? << 16)
}

fn mul([ax, ay, az, aw]: Quat, [bx, by, bz, bw]: Quat) -> Quat {
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}
/// The point `at` of a joint, in the space the joint is in.
fn place((q, t): (Quat, Vec3), [x, y, z]: Vec3) -> Vec3 {
    let [a, b, c, _] = mul(mul(q, [x, y, z, 0.]), [-q[0], -q[1], -q[2], q[3]]);
    [t[0] + a, t[1] + b, t[2] + c]
}

fn world(s: &Skeleton, pose: &Pose) -> Result<HashMap<usize, (Quat, Vec3)>> {
    let bones = s.bones();
    let mut out: HashMap<_, _> = bones.iter().map(|b| b.id).zip(pose.iter().copied()).take(1).collect();
    while out.len() < bones.len() {
        let before = out.len();
        for (b, &(q, t)) in bones.iter().zip(pose) {
            if let (false, Some(&parent)) = (out.contains_key(&b.id), out.get(&b.parent)) {
                out.insert(b.id, (mul(parent.0, q), place(parent, t)));
            }
        }
        ensure!(out.len() > before, "a bone does not hang from the skeleton's root");
    }
    Ok(out)
}

pub struct Out(pub Vec<i16>);
impl Out {
    pub fn put(&mut self, v: impl TryInto<i16>) -> Result<()> {
        self.0.push(v.try_into().ok().context("a rule is too large")?);
        Ok(())
    }
    /// A place, in glTF's axes.
    fn point(&mut self, [x, y, z]: Vec3) {
        self.0.extend([x, -y, -z].map(|c| c.round() as i16));
    }
    pub fn bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|v| v.to_le_bytes()).collect()
    }
}

/// The key frame each tick of a motion belongs to.
fn keys(motion: &[u8]) -> Result<Vec<usize>> {
    let count = u16_at(motion, 0)? / 2;
    let mut out = Vec::new();
    for i in 0..count.saturating_sub(1).max(1) {
        let ticks = u16_at(motion, u16_at(motion, i * 2)? + 2)?.max(1);
        out.extend(std::iter::repeat_n(i, if count == 1 { 1 } else { ticks }));
    }
    Ok(out)
}

/// The same motion with a rotation for each of `bones`. Some throws hold fewer of WILD3's.
fn fit(motion: &[u8], bones: usize) -> Result<Vec<u8>> {
    let count = u16_at(motion, 0)? / 2;
    let starts = (0..count).map(|i| u16_at(motion, i * 2)).chain([Ok(motion.len())]).collect::<Result<Vec<_>>>()?;
    let (mut table, mut frames) = (Vec::new(), Vec::new());
    for pair in starts.windows(2) {
        let short = u16_at(motion, pair[0])? & 0x8000 != 0;
        let size = 4 + if short { 6 + bones * 6 } else { bones * 12 };
        let mut frame = motion.get(pair[0]..pair[1]).context("the frames are out of order")?.to_vec();
        frame.resize(size, 0);
        table.extend(i16::try_from(count * 2 + frames.len())?.to_le_bytes());
        frames.extend(frame);
    }
    table.extend(frames);
    Ok(table)
}

fn commands(b: &[u8], out: &mut Out) -> Result<()> {
    let count = u32_at(b, 0)? / 4;
    out.put(count)?;
    for i in 0..count {
        let base = u32_at(b, i * 4)?;
        let mut at = base + u16_at(b, base)?;
        let steps = u16_at(b, at)?;
        out.put(steps)?;
        at += 2;
        for _ in 0..steps {
            // Ticks allowed, how it must be held, and the buttons or the direction.
            let masks = u16_at(b, at + 4)?;
            out.put(u16_at(b, at)?)?;
            out.0.push(i16_at(b, at + 2)?);
            out.put(masks)?;
            for k in 0..masks {
                out.0.push(i16_at(b, at + 6 + k * 2)?);
            }
            at += 6 + masks * 2;
        }
        let pairs = base + u16_at(b, base + 2)?;
        let count = u16_at(b, pairs)?;
        out.put(count)?;
        for k in 0..count * 2 {
            out.0.push(i16_at(b, pairs + 2 + k * 2)?);
        }
    }
    Ok(())
}

fn moves(b: &[u8], out: &mut Out) -> Result<()> {
    // The first record follows the table. Its length differs: IO, CYGNUS and ZULU have their own.
    let mut count = b.len() / 4;
    let mut i = 0;
    while i < count {
        if let at @ 1.. = u32_at(b, i * 4)? {
            count = count.min(at / 4);
        }
        i += 1;
    }
    out.put(count)?;
    for i in 0..count {
        let at = u32_at(b, i * 4)?;
        out.put(i32::from(at != 0))?;
        if at == 0 {
            continue;
        }
        let (next, cancel, main) = (u16_at(b, at)?, i16_at(b, at + 2)?, u16_at(b, at + 4)?);
        for k in 0..22 {
            out.0.push(i16_at(b, at + main + 2 + k * 2)?);
        }
        for k in 0..9 {
            out.0.push(i16_at(b, at + next + k * 2)?);
        }
        let list = usize::try_from(cancel).ok().map(|c| at + c);
        let count = list.map_or(Ok(0), |l| u16_at(b, l))?;
        out.put(count)?;
        for k in 0..count {
            out.0.push(i16_at(b, list.unwrap_or(0) + 2 + k * 2)?);
        }
    }
    Ok(())
}

/// Each clip: the converter's number for it, its length, the ticks a turn takes, the ground it covers and, at each tick,
/// the state and the place of every volume of the body.
fn clips(s: &Table, rig: &Rig, id: usize, out: &mut Out) -> Result<()> {
    let (bank, states, turns, roots, body) = (s.get(3)?, s.get(2)?, s.get(13)?, s.get(14)?, s.get(9)?);
    let [main, ..] = &rig.skeletons;
    let mut volumes = Vec::new();
    for bone in 0..main.bones().len() {
        let at = u16_at(body, bone * 2)?;
        for k in 0..u16_at(body, at)? {
            let at = at + 2 + k * 8;
            let spot = [i16_at(body, at + 2)?, i16_at(body, at + 4)?, i16_at(body, at + 6)?];
            volumes.push((bone, i16_at(body, at)?, spot.map(f64::from)));
        }
    }
    out.put(volumes.len())?;
    out.0.extend(volumes.iter().map(|v| v.1));
    let part = |bone: usize| {
        let parent = |b: &usize| main.bones().iter().find(|o| o.id == *b && o.parent != *b).map(|o| o.parent);
        let mut chain = std::iter::successors(Some(bone), parent).take(main.bones().len());
        chain.find_map(|b| parts(id).get(b).copied().filter(|&p| p > 0)).unwrap_or(4)
    };
    out.0.extend(volumes.iter().map(|v| i16::from(part(v.0))));
    // (in the order of the model's joints)
    out.put(main.bones().len())?;
    out.0.extend(main.bones().iter().map(|b| i16::from(part(b.id))));
    let mut first = HashMap::new();
    for i in 0..CLIPS {
        let at = u32_at(bank, 8 + i * 4).unwrap_or(0);
        // The table may be shorter than 256 entries: the first stream follows it.
        if at == 0 || i * 4 + 8 >= u32_at(bank, 8)? {
            out.0.push(-1);
            continue;
        }
        out.put(*first.entry(at).or_insert(i))?;
        let motion = lz(bank.get(at..).context("a motion outside its bank")?)?;
        let (keys, poses) = (keys(&motion)?, rig.poses(&motion)?);
        out.put(keys.len())?;
        out.put(u16_at(turns, i * 2)?)?;
        let root = u32_at(roots, i * 4)?;
        for k in 0..keys.len() {
            for axis in [0, 2] {
                let v = if root == 0 { 0 } else { i16_at(roots, root + k * 4 + axis).unwrap_or(0) };
                out.0.push(v);
            }
        }
        out.0.push(i16::from(root != 0));
        let states_at = u16_at(states, i * 2)?;
        for (k, &key) in keys.iter().enumerate() {
            let joints = world(main, poses.get(k).context("a motion is cut short")?)?;
            let list = u16_at(states, states_at + key * 2)?;
            for (n, &(bone, _, spot)) in volumes.iter().enumerate() {
                let state = states.get(list + n).context("a state outside its section")?;
                out.0.push(i8::from_le_bytes([*state]).into());
                out.point(place(*joints.get(&bone).context("a volume on no bone")?, spot));
            }
        }
    }
    Ok(())
}

fn track(s: &Skeleton, poses: &[Pose], out: &mut Out) -> Result<()> {
    out.put(poses.len())?;
    out.put(s.bones().len())?;
    let mut last: Vec<[f32; 4]> = vec![[0.; 4]; s.bones().len()];
    for pose in poses {
        for ((q, t), last) in pose.iter().zip(&mut last) {
            let mut turn = [*last, rotation(*q)];
            same_side(&mut turn);
            *last = turn[1];
            out.0.extend(turn[1].map(|c| (c * 32767.).round() as i16));
            out.point(*t);
        }
    }
    Ok(())
}

/// The step at which each throw hurts, from the event scripts of ZERO.EXE; -1 when only its end does.
fn hurts(exe: &[u8], moves: &[u8], throws: usize) -> Result<Vec<i16>> {
    const SCRIPTS: usize = 0x800b_3864;
    let word = |address: usize| -> Result<usize> {
        let at = (address + 0x800).checked_sub(u32_at(exe, 0x18)?).context("a script outside the program")?;
        u32_at(exe, at)
    };
    let mut out = vec![-1; throws];
    let count = (0..moves.len() / 4).map_while(|i| u32_at(moves, i * 4).ok()).find(|&at| at != 0).unwrap_or(0) / 4;
    for i in 0..count {
        let at = u32_at(moves, i * 4)?;
        if at == 0 {
            continue;
        }
        let (next, main) = (at + u16_at(moves, at)?, at + u16_at(moves, at + 4)? + 2);
        if u16_at(moves, main + 14)? & 0x8000 == 0 || u16_at(moves, next + 4)? & 0x80 == 0 {
            continue;
        }
        let mut script = word(SCRIPTS + u16_at(moves, next + 8)? * 4)?;
        while let event @ 0..0xffff = word(script)? & 0xffff {
            if word(script)? >> 16 == 0xfffe
                && let Some(hurt) = out.get_mut(u16_at(moves, main + 18)?)
            {
                *hurt = i16::try_from(event)?;
            }
            script += 4;
        }
    }
    Ok(out)
}

/// The throws: for each and for each opponent, both fighters' motions in the thrower's space.
fn throws(s: &Table, exe: &[u8], rigs: &[Rig], id: usize, out: &mut Out) -> Result<()> {
    let b = s.get(12)?;
    let count = u32_at(b, 0)? / 256;
    out.put(count)?;
    for (i, hurt) in hurts(exe, s.get(1)?, count)?.into_iter().enumerate() {
        out.0.push(hurt);
        for (victim, rig) in rigs.iter().enumerate() {
            let at = i * 256 + victim * 16;
            let stream = |k: usize| lz(b.get(u32_at(b, at + k)?..).context("a throw outside its section")?);
            let (own, theirs) = (stream(0)?, stream(4)?);
            let flags = u16_at(b, at + 14)?;
            for k in [10, 12] {
                out.0.push(i16_at(b, at + k)?);
            }
            let [main, ..] = &rigs[id].skeletons;
            let thrower = rigs[id].poses(&own)?;
            let theirs = fit(&theirs, rig.skeletons[0].bones().len())?;
            let mut thrown = rig.poses(&theirs)?;
            if flags & 1 == 0 {
                // The opponent hangs from a joint of the thrower.
                let joint = u16_at(&theirs, u16_at(&theirs, 0)?)? >> 8 & 0x3f;
                for (k, pose) in thrown.iter_mut().enumerate() {
                    let own = thrower.get(k).or(thrower.last()).context("an empty throw")?;
                    let hold = *world(main, own)?.get(&joint).context("a throw by no bone")?;
                    if let Some(root) = pose.first_mut() {
                        *root = (mul(hold.0, root.0), place(hold, root.1));
                    }
                }
            }
            track(main, &thrower, out)?;
            track(&rig.skeletons[0], &thrown, out)?;
        }
    }
    Ok(())
}

/// Writes `rules/<name>.bin` and `rules/<name>_throws.bin` for every fighter.
pub fn write(disc: &dyn DiscFile, to: &dyn Vfs) -> Result<()> {
    let mut game = Game::open(disc)?;
    let exe = game.read("ZERO.EXE")?;
    let curves = Curves::parse(&exe)?;
    let files = NAMES.iter().map(|n| game.read(&format!("UNIT/{n}1.DAT"))).collect::<Result<Vec<_>>>()?;
    let tables = files.iter().map(|f| Table::parse(f)).collect::<Result<Vec<_>>>()?;
    let rig = |s: &Table| -> Result<Rig> {
        let skeleton = |i: usize| Skeleton::parse(s.get(i)?);
        Ok(Rig { skeletons: [skeleton(4)?, skeleton(5)?, skeleton(6)?], curves: &curves })
    };
    let rigs = tables.iter().map(rig).collect::<Result<Vec<_>>>()?;
    for (id, (name, s)) in NAMES.iter().zip(&tables).enumerate() {
        let name = name.to_lowercase();
        let mut out = Out(vec![VERSION]);
        commands(s.get(0)?, &mut out).with_context(|| format!("{name}'s commands"))?;
        moves(s.get(1)?, &mut out).with_context(|| format!("{name}'s moves"))?;
        clips(s, &rigs[id], id, &mut out).with_context(|| format!("{name}'s volumes"))?;
        to.write(&format!("rules/{name}.bin"), &out.bytes())?;
        let mut out = Out(vec![VERSION]);
        throws(s, &exe, &rigs, id, &mut out).with_context(|| format!("{name}'s throws"))?;
        to.write(&format!("rules/{name}_throws.bin"), &out.bytes())?;
    }
    Ok(())
}
