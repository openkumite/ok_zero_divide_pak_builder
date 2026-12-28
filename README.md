# Zero Divide for OpenKumite (alpha)

Build a standalone [OpenKumite](https://github.com/openkumite/openkumite) game pak from your own
**Zero Divide disc for PlayStation, USA (SLUS-00183)**. The builder runs on your device. It contains
no game data. Keep the resulting pak for your own use.

The [converter](https://github.com/openkumite/ok_zero_divide_converter) supplies the models,
animations, pictures and audio. The game runs as a Rust WebAssembly module inside OpenKumite.
It uses original combat rules and requires no PlayStation BIOS or emulator.

## Build and play

For a prebuilt module, download the **builder** artifact from a successful
[GitHub Actions run on main](https://github.com/openkumite/ok_zero_divide_pak_builder/actions/workflows/ci.yml?query=branch%3Amain)
and extract the ZIP. In OpenKumite, open **Game data → Pak builders**, add
`zero_divide.builder` from a file and choose the disc. Select a CUE with its BIN beside it, a CHD, or a ZIP or 7z archive containing
the image. A data-only ISO works without music.

To build from source, use stable Rust and a shell with `sh`. Cargo builds the embedded game
automatically. Run the following commands from this repository.

```sh
rustup target add wasm32-wasip1
mkdir -p out
cargo run --locked --release -- zd out/zd.pak --zd "/path/to/Zero Divide (USA).zip"
openkumite out/zd.pak
```

The CLI also accepts a directory containing the CUE and BIN. The full pak is about 785 MB.
Add `--without zd/music` to make a 104 MB pak that retains sound effects and voices.
Allow extra space beside the destination for work files and archive extraction. A failed
conversion leaves the previous finished pak intact.

## Controls

Press **Enter** at the title for the mode menu, **K** for a quick CPU fight or **J** for a demo.
Press Enter during the demo to take over. Use arrows to select, U or I to switch costumes,
Enter to confirm and Esc to go back. Identical picks use different costumes in a match.

| Action | Solo keyboard | Pad |
| --- | --- | --- |
| Approach or retreat | Left / Right | Left / Right |
| Circle | Up / Down | Up / Down |
| Light attack | U | 1 |
| Mid attack | I | 2 |
| Guard | J | 3 |
| Heavy attack | K | 4 |
| Sweep | Down + I | Down + 2 |
| Low guard | Down + J | Down + 3 |
| Pause or confirm | Enter | Start |
| Restart while paused | J | 3 |
| Return to title during a fight | Esc | Back |

For two players on one keyboard, player one uses WASD and F, G, V, B. Player two uses the
arrows and the semicolon, quote, period and slash keys. Both players can use gamepads.

- **Arcade** pits you against the ten other fighters. Win two rounds to take a match.
  Press Enter after a match to advance or retry.
- **VS CPU** and **VS Player** let you pick both fighters and the arena. A knockout,
  a hit that sends the opponent out of the ring, or more health after 30 seconds wins
  a round. Draws score no point.
- **Practice** has a stationary opponent, no timer and no ring outs. The opponent
  recovers after two seconds without a hit.
- **Motion Gallery** plays all converted clips. Use Left / Right to orbit, Up / Down
  to zoom, U / I to change motion, J to pause and K to change arena.

## What the alpha covers

The USA disc provides 11 fighters in two costumes, 4,366 clips across those costumes, ten
arenas, 15 additional models, 216 pictures with palette variants, 65 sounds and 26 music
tracks. The pak retains the converter's supplementary models, pictures and audio, including
resources the game does not display or play.

The simulation runs at 60 Hz and interpolates the disc's 30 Hz motion. Each fighter has
four attack assignments chosen by inspecting the animation poses. Hit frames, damage,
movement, guard rules, CPU, camera and audio cues are approximations. The original move
tables, hit volumes and AI remain undecoded. The menus, progression and HUD are specific
to this pak. Throws, story endings, online matches and saves are not implemented.
Some stage effects are missing, including palette cycling and the tile shuffle in arena 10.

## Development

- `src/` implements the shared `PakBuilder`, CLI and WASI module. The builder stages the
  converter's writes and adds the files in stable order under `assets/`. The converter
  index is `assets/manifest.json`. The engine reads `manifest.json` and `logic.wasm` at the root.
- `game/` contains the simulation, controls, menus and GLB renderer. Run `sh build_logic.sh`
  to rebuild just the embedded module.
- To create `out/zero_divide.builder`, keep the checkout named `ok_zero_divide_pak_builder`
  beside [ok_pak_common](https://github.com/openkumite/ok_pak_common) and run
  `CARGO_ARGS=--locked sh ../ok_pak_common/build_module.sh . out`.
- On macOS, place the OpenKumite executable at `out/openkumite` next to `out/zd.pak`
  and run `sh macos/bundle.sh` with a sibling OpenKumite checkout. The local app
  includes your game data.

Run `sh check.sh` for formatting, Clippy and tests. The optional variables below also
test conversion with and without music, verify pak checksums and asset paths, sample
every costume and clip, load every arena, and render the title, fight and pause screens.

```sh
ZD_DISC="/path/to/Zero Divide (USA).zip" \
OK_ZD_PAK="$PWD/out/zd.pak" \
OPENKUMITE="/path/to/openkumite" sh check.sh
```

[MIT](LICENSE). Based on the [Last Bronx builder](https://github.com/openkumite/ok_lastbronx_pak_builder).
Unofficial project, unaffiliated with ZOOM Inc. or the game's publishers.
Zero Divide belongs to its respective owners.
