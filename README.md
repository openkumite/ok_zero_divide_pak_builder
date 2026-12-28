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
Press Enter during the demo to take over. Each new demo changes opponents and arena.
Use arrows to select, U or I to switch costumes,
Enter to confirm and Esc to go back. Identical picks use different costumes in a match.

| Action | Solo keyboard | Pad |
| --- | --- | --- |
| Approach or retreat | Left / Right | Left / Right |
| Circle | Up / Down | Up / Down |
| Dash or backdash | Double-tap Left / Right | Double-tap Left / Right |
| Jab | U | 1 |
| Kick | I | 2 |
| Heavy | K | 4 |
| Low strike / sweep | Down + U / I | Down + 1 / 2 |
| Lunge / drive | Forward + U / I | Forward + 1 / 2 |
| Hook / roundhouse | Back + U / I | Back + 1 / 2 |
| Finisher | Forward + K | Forward + 4 |
| Jump kick | Up + I | Up + 2 |
| Throw or break a throw | J + U | 3 + 1 |
| Guard / guard low | J / Down + J | 3 / Down + 3 |
| Quick rise | Tap J on landing | Tap 3 on landing |
| Climb from the edge | Hold J | Hold 3 |
| Pause or confirm | Enter | Start |
| Move list while paused | U | 1 |
| Change dummy guard while paused in Practice | I | 2 |
| Restart while paused | J | 3 |
| Replay after a match | I | 2 |
| Return to title during a fight | Esc | Back |

For two players on one keyboard, player one uses WASD and F, G, V, B. Player two uses the
arrows and the semicolon, quote, period and slash keys. Both players can use gamepads.

**Forward** means toward the opponent. In close range, try U, I, K in sequence,
pressing the next button when a hit lands. You can queue it during the impact pause.
A blocked or missed strike cannot chain. A second jab after a hit becomes a hook.

Standing guard covers high and mid strikes. Low guard ducks highs and throws, stops lows
and loses to mids. A jump kick clears sweeps. A strike during an opponent's windup
adds three damage. The H, M and L meters show armor at each height. Each starts with
30 points. Breaking a plate darkens that part of the model and adds three damage to
later hits at that height. Throws bypass armor.

A fighter knocked over the edge can catch it once each round. Hold guard to climb
before the opponent can land a low attack. At the match result, press I to replay
the finish at half speed. Enter returns to the result without changing the score.

- **Arcade** pits you against the ten other fighters. CPU reaction and defense improve
  as you advance. Win two rounds to take a match.
  Press Enter after a match to advance or retry.
- **VS CPU** and **VS Player** let you pick both fighters and the arena. A knockout,
  a hit that sends the opponent out of the ring, or more health after 30 seconds wins
  a round. Draws score no point.
- **Practice** shows startup frames and base damage as you attack. Pause and press I to
  switch between standing still, standing guard and low guard. The dummy recovers
  health and armor after two seconds without a hit. There is no timer or ring out.
- **Motion Gallery** plays all converted clips. Use Left / Right to orbit, Up / Down
  to zoom, U / I to change motion, J to pause and K to change arena.

## What the alpha covers

The USA disc provides 11 fighters in two costumes, 4,366 clips across those costumes, ten
arenas, 15 additional models, 216 pictures with palette variants, 65 sounds and 26 music
tracks. The pak retains the converter's supplementary models, pictures and audio, including
resources the game does not display or play.

The simulation runs at 60 Hz and interpolates the disc's 30 Hz motion. Each fighter has
12 commands with poses chosen from the converted clips. The combat system uses its
own timing, reach, damage, guard, throw, armor and recovery rules. The CPU, camera,
menus, progression, HUD and audio cues are also specific to this pak. The original
move tables, hit volumes and AI remain undecoded. Story endings, online matches and
saves are not implemented.
Some stage effects are missing, including palette cycling and the tile shuffle in arena 10.

## Development

- `src/` implements the shared `PakBuilder`, CLI and WASI module. The builder stages the
  converter's writes and adds the files in stable order under `assets/`. The converter
  index is `assets/manifest.json`. The engine reads `manifest.json` and `logic.wasm` at the root.
- `game/src/moves.rs` assigns motion slots and attack timings. `player.rs` handles
  movement, buffering and action transitions. `fight.rs` resolves contacts and rounds
  and keeps a rolling replay buffer. `cpu.rs` generates pad inputs.
- `game/` also contains the menus and GLB renderer. Run `sh build_logic.sh`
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
