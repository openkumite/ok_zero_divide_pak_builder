//! The CLI calls the same builder as the installable module.
use anyhow::Result;
use kumite_pak::Pak;
use ok_pak_common::{
    builder::{Files, InputKind, PakBuilder, Source, Sources},
    cli::build_file,
};
use ok_zero_divide_pak_builder::{GAME, ZeroDivide};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::BufReader,
    path::Path,
    sync::atomic::AtomicU64,
};

fn build(game: &str, disc: Option<&Path>, out: &Path, stop: bool, music: bool) -> Result<()> {
    let mut from = Sources::new();
    if let Some(image) = disc {
        let skip = if music { vec![] } else { vec!["music".into()] };
        from.insert("zd".into(), Source { files: Files::at(image, InputKind::Image)?, skip });
    }
    build_file(&ZeroDivide, game, &from, out, &|_| {}, &|| stop, &AtomicU64::default())
}

#[test]
fn one_disc_and_a_playable_module() {
    let [game] = ZeroDivide.games() else { panic!("one game") };
    let [disc] = game.inputs else { panic!("one input") };
    assert_eq!((game.id, disc.id, disc.required, disc.kind), ("zd", "zd", true, InputKind::Image));
    assert_eq!(game.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(game.data, 2);
    assert_eq!(disc.optional.iter().map(|p| p.id).collect::<Vec<_>>(), ["music"]);
    let wasm = ZeroDivide.logic();
    assert!(wasm.starts_with(b"\0asm"));
    for name in ["kumite_api", "kumite_start", "kumite_tick", "kumite_draw"] {
        assert!(wasm.windows(name.len()).any(|w| w == name.as_bytes()));
    }
}

#[test]
fn failed_build_preserves_the_old_pak() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("game.pak");
    let image = dir.path().join("one.cue");
    fs::write(&out, b"previous pak")?;
    fs::write(dir.path().join("disk.bin"), [0; 2352 * 20])?;
    fs::write(&image, "FILE \"disk.bin\" BINARY\n TRACK 01 MODE2/2352\n INDEX 01 00:00:00\n")?;
    for (id, disc, stop, why) in [
        ("other", None, false, "no game"),
        (GAME.id, None, false, "disc is missing"),
        (GAME.id, Some(image.as_path()), true, "cancelled"),
        (GAME.id, Some(image.as_path()), false, "SLUS-00183"),
    ] {
        let err = build(id, disc, &out, stop, true).unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
        assert_eq!(fs::read(&out)?, b"previous pak");
        assert!(!out.with_extension("part").exists() && !out.with_extension("work").exists());
    }
    Ok(())
}

fn verify(file: &Path, music: bool) -> Result<()> {
    let mut pak = Pak::open(BufReader::new(File::open(file)?))?;
    pak.verify()?;
    let m = pak.manifest();
    assert_eq!(m.id, GAME.id);
    assert_eq!(m.version, GAME.version);
    assert_eq!(m.data, GAME.data);
    assert_eq!(pak.logic()?, ZeroDivide.logic());
    let index: Value = serde_json::from_slice(&pak.read("assets/manifest.json")?)?;
    assert_eq!(index["source"], "SLUS-00183");
    assert_eq!(index["pack"], GAME.id);
    let rows = |name: &str| index[name].as_array().unwrap();
    for (k, n) in [
        ("fighters", 22),
        ("arenas", 10),
        ("models", 15),
        ("images", 216),
        ("sounds", 65),
        ("music", if music { 26 } else { 0 }),
    ] {
        assert_eq!(rows(k).len(), n, "{k}");
    }
    let mut expected = vec!["logic.wasm".to_owned(), "manifest.json".into(), "assets/manifest.json".into()];
    let mut check = |path: &Value, magic: &[u8]| -> Result<()> {
        let file = format!("assets/{}", path.as_str().unwrap());
        assert_eq!(pak.read_part(&file, 0, 4)?, magic, "{file}");
        expected.push(file);
        Ok(())
    };
    let fighters = rows("fighters").iter().flat_map(|f| f["models"].as_array().unwrap());
    for model in fighters.chain(rows("arenas")).chain(rows("models")) {
        check(&model["file"], b"glTF")?;
    }
    for img in rows("images").iter().flat_map(|i| i["files"].as_array().unwrap()) {
        check(img, b"\x89PNG")?;
    }
    for track in rows("sounds").iter().chain(rows("music")) {
        check(&track["file"], b"fLaC")?;
    }
    for fighter in rows("fighters").iter().step_by(2) {
        let name = fighter["name"].as_str().unwrap().to_ascii_lowercase();
        for file in [format!("assets/rules/{name}.bin"), format!("assets/rules/{name}_throws.bin")] {
            // The version the game expects.
            assert_eq!(pak.read_part(&file, 0, 2)?, [2, 0], "{file}");
            expected.push(file);
        }
    }
    // What the builder adds to the converter's files.
    for file in [
        "images/bolts.png",
        "images/effects.png",
        "images/flag.png",
        "images/map_frames.png",
        "images/map_sky.png",
        "images/march.png",
        "images/units.png",
        "models/map_face.glb",
        "models/map_face_0.glb",
        "models/map_face_1.glb",
        "models/map_face_2.glb",
        "models/map_face_3.glb",
        "models/map_face_4.glb",
        "models/map_face_5.glb",
        "models/shell.glb",
        "rules/effects.bin",
        "rules/skies.bin",
        "rules/sounds.bin",
    ] {
        expected.push(format!("assets/{file}"));
    }
    expected.sort();
    let mut names = pak.names()?;
    names.sort();
    assert_eq!(names, expected);
    Ok(())
}

#[test]
fn full_disc_and_without_music() -> Result<()> {
    let Some(disc) = std::env::var_os("ZD_DISC") else { return Ok(()) };
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("game.pak");
    for music in [true, false] {
        build(GAME.id, Some(Path::new(&disc)), &out, false, music)?;
        verify(&out, music)?;
    }
    Ok(())
}

#[test]
fn openkumite_can_draw_the_game() -> Result<()> {
    let (Some(engine), Some(pak)) = (std::env::var_os("OPENKUMITE"), std::env::var_os("OK_ZD_PAK")) else {
        return Ok(());
    };
    let dir = tempfile::tempdir()?;
    let render = |ticks: &str, pads: &str| -> Result<Vec<u8>> {
        let path = dir.path().join(format!("{ticks}.png"));
        let result = std::process::Command::new(&engine)
            .arg(&pak)
            .args(["--size", "960x540", "--frames", ticks, "--pads", pads, "--shot"])
            .arg(&path)
            .env("OPENKUMITE_SAVE_DIR", dir.path())
            .output()?;
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let bytes = fs::read(path)?;
        assert!(bytes.starts_with(b"\x89PNG") && bytes.len() > 10000);
        Ok(bytes)
    };
    let title = render("16", "0")?;
    // The first button skips the title's opening, the demo is taken over and then paused.
    let battle = render("420", "8,0,2,0,0,0,0,0")?;
    let pause = render("590", "8,0,2,0,0,0,256,0,256,0")?;
    assert!(title != battle && battle != pause);
    Ok(())
}
