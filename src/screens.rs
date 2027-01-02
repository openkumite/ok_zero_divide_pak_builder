//! What the converter leaves out: the tower's map, the damage diagrams, the effects' sprites and how each sound is
//! played. `game/src/effects.rs` and `game/src/ui.rs` read it back.
use crate::rules::{Out, i16_at, u16_at, u32_at};
use anyhow::{Context, Result, ensure};
use ok_converter_common::io::{DiscFile, Vfs};
use ok_zero_divide_converter::{
    archive::{Table, lz},
    disc::Game,
    texture::{Tim, Vram, png},
    tmd::{Part, Scene, parse},
};

/// Where ZERO.EXE keeps the map's frames, its sky and the face of XTAL.
const MAP: [usize; 3] = [0xa89b0, 0xa9458, 0xac318];
/// The shapes its face takes when it speaks: how far to move each corner.
const SHAPES: [usize; 6] = [0xae28c, 0xae3a8, 0xae564, 0xae6f8, 0xae880, 0xae900];
/// A page of the effects' picture is one sheet in one palette.
const PAGE: usize = 256;
const ACROSS: usize = 4;
/// How wide the cloth of a flag is on its sheet.
const FLAG: usize = 61;

/// A 4-bit sheet, 256 pixels wide, as the numbers of its colours.
fn indices(t: &Tim) -> Vec<u8> {
    t.data.iter().flat_map(|w| [0, 4, 8, 12].map(|s| (w >> s & 15) as u8)).collect()
}
fn colour(c: u16) -> [u8; 4] {
    let wide = |v: u16| ((v & 31) << 3 | (v & 31) >> 2) as u8;
    [wide(c), wide(c >> 5), wide(c >> 10), if c == 0 { 0 } else { 255 }]
}

/// `more` are animations of arenas, each with its own sheet. The picture's left half has the colours that are solid
/// in every sprite, its right half those that a see-through sprite blends.
fn effects(sheets: &[Tim], data: &[u8], more: &[(Vec<u8>, Tim)], to: &dyn Vfs) -> Result<()> {
    // The sheet of each animation.
    const SHEET: [usize; 14] = [1, 1, 1, 1, 1, 1, 1, 3, 3, 3, 3, 4, 4, 3];
    let all = Table::parse(data)?;
    let mut out = Out(vec![]);
    let mut pages: Vec<(usize, usize)> = vec![];
    let own = SHEET.into_iter().enumerate().map(|(n, sheet)| anyhow::Ok((all.get(n)?, sheet)));
    let added = more.iter().enumerate().map(|(n, m)| anyhow::Ok((&m.0[..], sheets.len() + n)));
    for animation in own.chain(added) {
        let (frames, sheet) = animation?;
        let frames: Vec<_> = Table::parse(frames)?.iter().collect();
        out.put(frames.len())?;
        for f in frames {
            ensure!(f.len() >= 20, "an effect is cut short");
            let page = (sheet, u16_at(f, 6)?);
            let at = pages.iter().position(|p| *p == page).unwrap_or_else(|| {
                pages.push(page);
                pages.len() - 1
            });
            out.put(at)?;
            out.put(u16_at(f, 4)?)?;
            for k in 0..4 {
                out.put(i16_at(f, 8 + k * 2)?)?;
            }
            out.0.extend(f[16..20].iter().map(|&b| i16::from(b)));
        }
    }
    ensure!(pages.len() <= ACROSS * ACROSS, "too many effects");
    let side = PAGE * ACROSS;
    let mut picture = vec![0; side * side * 8];
    for (n, &(sheet, palette)) in pages.iter().enumerate() {
        let sheet = sheets.iter().chain(more.iter().map(|m| &m.1)).nth(sheet).context("a sheet is missing")?;
        let colours = &sheet.clut.as_ref().context("a sheet without colours")?.colours;
        let colours = colours.get(palette * 16..palette * 16 + 16).context("a palette is missing")?;
        for (i, k) in indices(sheet).into_iter().enumerate().take(PAGE * PAGE) {
            let (x, y) = (n % ACROSS * PAGE + i % PAGE, n / ACROSS * PAGE + i / PAGE);
            let c = colours[usize::from(k)];
            picture[((y * 2 + usize::from(c >> 15)) * side + x) * 4..][..4].copy_from_slice(&colour(c));
        }
    }
    to.write("rules/effects.bin", &out.bytes())?;
    to.write("images/effects.png", &png(side * 2, side, &picture)?)
}

/// The blows' and the moves' sounds in the order the moves name them: the sample, its volume of 0x3fff and its pitch,
/// 0x1000 for 44100 a second. -1: as the sample has it.
fn sounds(bank: &[u8]) -> Result<Vec<i16>> {
    let scripts = bank.get(u32_at(bank, 4)?..).context("no sound scripts")?;
    let mut out = vec![];
    for group in 1..4 {
        let b = scripts.get(u32_at(scripts, group * 4)?..).context("a group of sounds is missing")?;
        let b = b.get(u32_at(b, 4)?..).context("a group of sounds is empty")?;
        for i in 0..u32_at(b, 0)? / 4 {
            // (four bytes of a header, then events: a delay, a code and what it takes)
            let mut s = b.get(u32_at(b, i * 4)? + 5..).context("a sound is missing")?.iter().copied();
            let mut next = || s.next().context("a sound does not end");
            let pair = |high: u8, low: u8| i16::from_be_bytes([high & 127, low]);
            let mut sound = [-1; 3];
            loop {
                match next()? {
                    0x96 => break,
                    0x9e => {
                        sound[1] = pair(next()?, next()?);
                        next()?;
                        next()?;
                    }
                    0xa1 => sound[2] = pair(next()?, next()?),
                    0x80 => sound[0] = i16::from(next()? & 127),
                    0x81 | 0x9f | 0xa0 | 0xa5 => {
                        next()?;
                    }
                    _ => {}
                }
            }
            ensure!(sound[0] >= 0, "a sound without a sample");
            out.extend(sound);
        }
    }
    Ok(out)
}

pub fn write(disc: &dyn DiscFile, to: &dyn Vfs) -> Result<()> {
    let mut game = Game::open(disc)?;
    let sheets = lz(&game.read("SYS/SYSTIM.DAT")?)?;
    let sheets = Table::parse(&sheets)?.iter().map(Tim::parse).collect::<Result<Vec<_>>>()?;
    // The birds and the long neck in the jungle, and the fire of the candles.
    let more = [(6, 15, 24), (6, 16, 24), (7, 15, 22)].map(|(arena, frames, sheet)| -> Result<_> {
        let file = game.read(&format!("STAGE/STAGE{arena:02}.DAT"))?;
        let file = Table::parse(&file)?;
        Ok((file.get(frames)?.to_vec(), Tim::packed(file.get(sheet)?)?))
    });
    let more = more.into_iter().collect::<Result<Vec<_>>>().context("the arenas' sprites")?;
    let all = game.read("SYS/SYSALL.DAT")?;
    let all = Table::parse(&all)?;
    effects(&sheets, all.get(0)?, &more, to).context("the effects")?;
    solid("shell", Table::parse(all.get(1)?)?.get(0)?, to)?;
    skies(&mut game, to).context("the skies")?;
    let sounds = sounds(&game.read("SYS/SYS_SE.DAT")?).context("the sounds")?;
    to.write("rules/sounds.bin", &Out(sounds).bytes())?;

    // The diagrams as they are stored: a pixel is the number of the part of the body.
    let units = indices(sheets.first().context("no diagrams")?);
    let units: Vec<u8> = units.iter().skip(64 * PAGE).take(64 * PAGE).flat_map(|&k| [k, 0, 0, 255]).collect();
    to.write("images/units.png", &png(PAGE, 64, &units)?)?;

    march(&game.read("SYS/XTALED.DAT")?, to).context("the last picture")?;
    let exe = game.read("ZERO.EXE")?;
    let at = |i: usize| exe.get(MAP[i]..).context("the map is missing");
    for (i, name) in ["map_frames", "map_sky"].into_iter().enumerate() {
        let mut t = Tim::packed(at(i)?).context(name)?;
        t.clut.as_mut().context("the map has no colours")?.colours.truncate(16);
        to.write(&format!("images/{name}.png"), &png(t.width(), t.height, &t.pictures()[0])?)?;
    }
    let face = lz(at(2)?)?;
    solid("map_face", &face, to)?;
    for (i, start) in SHAPES.into_iter().enumerate() {
        let shape = reshape(&face, &lz(exe.get(start..).context("a shape is missing")?)?).context("a shape")?;
        solid(&format!("map_face_{i}"), &shape, to)?;
    }
    Ok(())
}
/// Moves the corners of a model, 8 bytes each: `by` starts with a count of 1, a zero, the first corner and how many.
fn reshape(tmd: &[u8], by: &[u8]) -> Result<Vec<u8>> {
    let word = |b: &[u8], at: usize| -> Result<usize> {
        Ok(u32::from_le_bytes(*b.get(at..).and_then(|b| b.first_chunk()).context("cut short")?) as usize)
    };
    let mut out = tmd.to_vec();
    let (first, count) = (word(by, 8)?, word(by, 12)?);
    ensure!(first + count <= word(tmd, 16)?, "more corners than the model has");
    let corners = out.get_mut(12 + word(tmd, 12)? + first * 8..).context("no corners")?;
    for (to, by) in corners
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip(by.get(16..16 + count * 8).context("cut short")?.as_chunks::<8>().0)
    {
        for (to, by) in to.as_chunks_mut::<2>().0.iter_mut().zip(by.as_chunks::<2>().0) {
            *to = i16::from_le_bytes(*to).wrapping_add(i16::from_le_bytes(*by)).to_le_bytes();
        }
    }
    Ok(out)
}
/// The fighters behind the credits of the last ending: 16 strips, 32 wide, in the colours of the flash beside them.
fn march(file: &[u8], to: &dyn Vfs) -> Result<()> {
    let file = Table::parse(Table::parse(file)?.get(4)?)?;
    let colours = Tim::packed(file.get(0)?)?.clut.context("no colours")?.colours;
    let strips = (2..18).map(|n| lz(file.get(n)?)).collect::<Result<Vec<_>>>()?;
    let mut out = Vec::with_capacity(512 * 256 * 4);
    for y in 0..256 {
        for strip in &strips {
            for &i in strip.get(y * 32..y * 32 + 32).context("a strip is cut short")? {
                out.extend(colour(*colours.get(usize::from(i)).context("a colour is missing")?));
            }
        }
    }
    to.write("images/march.png", &png(512, 256, &out)?)
}
/// A model without textures.
fn solid(name: &str, tmd: &[u8], to: &dyn Vfs) -> Result<()> {
    let objects = parse(tmd).context(name.to_string())?;
    let vram = Vram::default();
    let mut scene = Scene::new(&vram);
    let parts: Vec<Part> = objects.iter().map(Part::from).collect();
    let mesh = scene.mesh(name, &parts, &[])?;
    scene.glb.root(serde_json::json!({"name": name, "mesh": mesh}));
    to.write(&format!("models/{name}.glb"), &scene.glb.finish()?)
}
/// The other colours of two backdrops, 256 each: the sunset and the night of arena 1, then arena 3's sky and its
/// lightning. And the bolts, which lie on a sheet of arena 3, and the cloth of arena 5's flags.
fn skies(game: &mut Game, to: &dyn Vfs) -> Result<()> {
    let mut out = vec![];
    let file = game.read("STAGE/STAGE05.DAT")?;
    let cloth = Tim::packed(Table::parse(&file)?.get(24)?)?;
    let rows = cloth.pictures()[0].chunks(PAGE * 4).flat_map(|row| row[..FLAG * 4].to_vec()).collect::<Vec<_>>();
    to.write("images/flag.png", &png(FLAG, cloth.height, &rows)?)?;
    for (arena, n) in [(1, 2), (3, 4)] {
        let file = game.read(&format!("STAGE/STAGE{arena:02}.DAT"))?;
        let file = Table::parse(&file)?;
        for palette in Table::parse(file.get(3)?)?.iter().take(n) {
            ensure!(palette.len() == 512, "a palette is cut short");
            out.extend(palette.as_chunks().0.iter().flat_map(|c| colour(u16::from_le_bytes(*c))));
        }
        if arena == 3 {
            let bolts = Tim::packed(file.get(22)?)?;
            let rows = bolts.pictures()[0].get(..PAGE * 48 * 4).context("no bolts")?.to_vec();
            to.write("images/bolts.png", &png(PAGE, 48, &rows)?)?;
        }
    }
    ensure!(out.len() == 6 * 1024, "a palette is missing");
    to.write("rules/skies.bin", &out)
}
