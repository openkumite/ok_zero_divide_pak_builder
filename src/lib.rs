//! The native CLI and OpenKumite's WASI builder share one conversion.
mod rules;
mod screens;

use anyhow::{Result, ensure};
use ok_converter_common::{disc::Disc, io::DiscFile};
use ok_pak_common::builder::{Game, Input, InputKind, Job, NOTE, Out, Pak, PakBuilder, Part, Sources, Vfs};
use ok_zero_divide_converter::{arena, fighter, pack};

const LOGIC: &[u8] = include_bytes!("../logic/zd.wasm");
const MUSIC: &str = "music";

pub const GAME: Game = Game {
    id: pack::KIND,
    name: "Zero Divide",
    version: env!("CARGO_PKG_VERSION"),
    data: 2,
    stage: Some("ALPHA"),
    inputs: &[Input {
        id: pack::KIND,
        name: "Zero Divide",
        about: "PlayStation, USA (SLUS-00183). Arcade, versus CPU, local versus, practice and motion gallery.",
        choose: "Choose a CUE with its BIN, a CHD, or a ZIP or 7z of the disc. ISO images omit music.",
        required: true,
        kind: InputKind::Image,
        types: &[],
        bytes: 814_000_000,
        optional: &[Part { id: MUSIC, name: "XA music", bytes: 680_000_000 }],
    }],
};

pub struct ZeroDivide;

impl PakBuilder for ZeroDivide {
    fn games(&self) -> &'static [Game] {
        &[GAME]
    }
    fn logic(&self) -> &'static [u8] {
        LOGIC
    }
    fn build(&self, game: &str, from: &Sources, job: &Job, out: &mut dyn Out) -> Result<()> {
        ensure!(game == GAME.id, "no game {game}");
        job.go()?;
        let disc = job.disc(from, game)?;
        let music = !from.get(game).is_some_and(|s| s.skip.iter().any(|p| p == MUSIC));
        // The converter clears its destination and writes concurrently. Give it its own
        // work folder, then let Pak::take add the assets/ prefix in deterministic order.
        let files = job.folder(game);
        convert(&disc, job, &files, music)?;
        (job.log)("[zd] Writing the OpenKumite pak");
        let pak = Pak::new(&GAME, LOGIC, job, out)?;
        pak.take(&files)?;
        pak.finish()
    }
}

/// The disc's files and rules, into an empty folder: its pak's `assets/`, or a part of another pak.
pub fn convert(disc: &Disc, job: &Job, files: &dyn Vfs, music: bool) -> Result<()> {
    let data = disc.data()?;
    if music && !data.whole_sectors() {
        (job.log)(&format!("{NOTE}This image has no XA sectors. Building without music."));
    }
    let parts: Vec<_> = pack::PARTS.into_iter().filter(|&p| p != MUSIC || music && data.whole_sectors()).collect();
    let index = pack::convert(&job.ctx(files), data, &parts)?;
    ensure!(index["source"] == "SLUS-00183" && index["format"] == 1, "Unsupported converter format");
    ensure!(index["arenas"].as_array().is_some_and(|a| a.len() == arena::COUNT), "Incomplete arenas");
    for (i, name) in fighter::NAMES.iter().enumerate() {
        for suit in 0..2 {
            let f = &index["fighters"][2 * i + suit];
            ensure!(
                f["name"] == *name
                    && f["costume"] == suit + 1
                    && f["models"][0]["clips"].as_u64().is_some_and(|n| n > 0),
                "Incomplete fighter {name}"
            );
        }
    }
    (job.log)("[zd] Reading the fighting rules");
    rules::write(data, files)?;
    screens::write(data, files)
}
