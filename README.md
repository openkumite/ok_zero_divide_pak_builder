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

## Start a game

Use Up / Down on the title screen and press **Enter** or **J** to select. Esc goes back.
The three entries are **1 Player**, **VS Play** and **Option**. **U** opens Extras,
**K** starts a quick fight and **I** runs a demo. Enter during a demo takes over the first fighter.

- **1 Player** starts Arcade. Choose a fighter with Left / Right, change costume with
  Up / Down and confirm with Enter. Enter also skips the match preview. Fight all ten
  opponents and press Enter after each match to advance or retry. Your score carries
  forward after wins.
- **VS Play** lets both players pick at once. On a shared keyboard P1 uses A / D and
  V to lock in. P2 uses Left / Right and the period key to lock in. Esc unlocks the
  picks. The match starts once both players confirm. The first player’s pick sets
  the arena. Zero and Nereid start on the green second stage.
- **Option** sets CPU level, rounds to win (1–5), time limit, camera, controls,
  armor damage and music. Use Left / Right to change a setting. Settings last
  for the session. Each VS handicap sets that player’s starting health to 100,
  75, 50 or 25 percent each round. The defaults are normal difficulty, first to
  two rounds, 60 seconds, normal camera, three-button controls, armor damage
  off and music on.
- **Option → Extras** includes VS CPU, Practice and Motion Gallery. VS CPU and Practice let you
  select both fighters and the arena. Practice shows startup frames and damage. Pause
  and press I to change the dummy's guard. The dummy recovers health and armor after
  two seconds without a hit. Practice has no timer or ring outs. In Motion Gallery
  use the arrows to orbit or zoom, U / I to change motion, J to pause and K to change arena.

1 Player and VS Play show eight rotating portraits and a 99-second selection timer.
At zero the game accepts the current picks. Turn on **Option → Bonus Fighters**
to add Zulu, Xtal and Neco to these modes. Extras always offers all eleven.

**View Mode** starts on Normal. Switch alternates the camera angle each round.
Rolling moves around the action. Player looks over the first fighter’s shoulder.
Wide shows more of the arena.

## Controls

OpenKumite pad buttons 1 through 4 correspond to U, I, J and K on a solo keyboard.
In Versus, P1 uses WASD with F, G, V and B. P2 uses the arrows with semicolon, quote,
period and slash. The three-button layout has two punch buttons. The four-button
layout keeps the previous separate heavy attack.

| Action | Three-button keyboard | Four-button keyboard |
| --- | --- | --- |
| Approach or retreat | Left / Right | Left / Right |
| Jump or crouch | Up / Down | Up / Down |
| Dash or backdash | Double-tap Left / Right | Double-tap Left / Right |
| Punch | J or I | U |
| Kick | K | I |
| Heavy | J + K | K |
| Low strike / sweep | Down + J / K | Down + U / I |
| Lunge / drive | Forward + J / K | Forward + U / I |
| Hook / roundhouse | Back + J / K | Back + U / I |
| Finisher | Forward + J + K | Forward + K |
| Jump kick | Up + K | Up + I |
| Throw or break a throw | U + J | J + U |
| Guard / guard low | U / Down + U | J / Down + J |
| Quick rise | Tap U on landing | Tap J on landing |
| Climb from the edge | Hold U | Hold J |

**Forward** means toward the opponent. Jump diagonally with Up and a direction.
Tap Up for a short hop. Hold Up through takeoff for a high jump and
keep holding to repeat after landing. Time an air attack for the descent to hit
a grounded opponent. On a pad, use L1 / R1 to circle when those buttons are available.

Press Enter to pause. U opens the move list, J restarts and Enter confirms a menu choice.
At the end of a match, I replays the finish at half speed. Enter returns to the result.

Tap punch three times for a jab, hook and advancing punch. This string can
continue through a miss or block. Other chains require a hit. In close range try
punch, kick, heavy. Press the next button when a hit lands.

A standing guard covers high and mid strikes. A crouch avoids highs and throws.
A low guard stops lows and loses to mids. Jump kicks clear sweeps. A counter hit
adds three damage. With armor damage enabled, H, M and L each start with 30 points.
Breaking a plate darkens it and adds three damage to later hits at that height.
Throws bypass armor.

A fighter knocked over the edge can catch it once per round. Hold guard to climb
before the opponent lands a low attack. A knockout, a ring out, or more health at
time up wins a round. Hits score points based on damage and combo length. Winning a
round adds a bonus based on the time left.

## What the alpha covers

The USA disc provides 11 fighters in two costumes, 4,366 clips across those costumes, ten
arenas, 15 additional models, 216 pictures with palette variants, 65 sounds and 26 music
tracks. The pak retains the converter's supplementary models, pictures and audio, including
resources the game does not display or play.

The simulation runs at 60 Hz and interpolates the disc's 30 Hz motion. Each fighter has
12 commands with poses chosen from the converted clips. Where the strike ends
at full extension the renderer plays a matching recovery clip. The combat system uses its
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
