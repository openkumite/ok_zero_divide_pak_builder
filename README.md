# Zero Divide for OpenKumite (alpha)

Build a standalone [OpenKumite](https://github.com/openkumite/openkumite) game pak from your own
**Zero Divide disc for PlayStation, USA (SLUS-00183)**. The builder runs on your device. It contains
no game data. Keep the resulting pak for your own use.

The [converter](https://github.com/openkumite/ok_zero_divide_converter) supplies the models,
animations, pictures and audio. The game runs as a Rust WebAssembly module inside OpenKumite.
The fights follow the disc's own rules: its commands, moves, hit volumes, damage and throws.
It requires no PlayStation BIOS or emulator.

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

The CLI also accepts a directory containing the CUE and BIN. The full pak is about 814 MB.
Add `--without zd/music` to make a 132 MB pak that retains sound effects and voices.
Allow extra space beside the destination for work files and archive extraction. A failed
conversion leaves the previous finished pak intact.

## Start a game

Use Up / Down on the title screen and press **Enter** or **J** to select. Esc goes back.
The title opens as the disc's does, and any button skips that. Its entries are **1 Player**, **VS Play**
and **Option**. **I** runs a demo, which also starts by itself after 15 seconds. Enter during a demo takes
over the first fighter.

- **1 Player** is the disc's tower. Choose a fighter with Left / Right, change costume with Up / Down and
  confirm with Enter. On the map Left / Right picks the next room of the level: three, then four, then the
  two bosses. After a win the map comes back, after a loss the game asks whether to continue. Score and
  time carry forward. A second player with a gamepad can press Start in a fight: both then play a match for the
  tower, and the winner goes on in it. Who took it from the other starts at the bottom.
- **VS Play** lets both players pick at once. On a shared keyboard P1 uses A / D and V to lock in. P2 uses
  Left / Right and the period key to lock in. Esc unlocks the picks. The match starts once both players
  confirm, in the second player's home arena.
- **Option** sets CPU level, rounds to win (2–5), time limit, view mode, VS handicap, music (D.J.), UNIT
  BREAK, and the controls. Use Left / Right to change a setting; for the handicap each pad sets its
  own player, 100, 75, 50 or 25 percent of the health, and confirm sets the other's. Settings last for the session, best time
  and score are kept.
- **Option → Extra** is this pak's own: **CPU** and **TRAIN**
  let you select both fighters and the arena against the computer or a dummy, **MOTION** shows every
  motion. Training shows startup frames and damage. Pause and press I to change the dummy's guard. The
  dummy recovers health and armor after two seconds without a hit, and there is no timer or ring out. In
  the motion gallery use the arrows to orbit or zoom, U / I to change motion, J to pause and K to change
  arena.

1 Player and VS Play show the rotating portraits and a 99-second selection timer.
At zero the game accepts the current picks. Turn on **Option → Extra → ALL**
to add Zulu, Xtal and Neco to these modes. Extra always offers all eleven.

**View Mode** starts on Normal. Switch alternates the camera angle each round.
Rolling moves around the action. Player looks over the first fighter’s shoulder.

## Controls

OpenKumite pad buttons 1 through 4 correspond to U, I, J and K on a solo keyboard.
In Versus, P1 uses WASD with F, G, V and B. P2 uses the arrows with semicolon, quote,
period and slash. Hold all four shoulder buttons and down while choosing Versus, as in the
original, to watch the computer play both. The buttons are those of the PlayStation pad: 1 is square, 2 triangle, 3 cross
and 4 circle. The disc leaves triangle free; here it throws. **Option → Key Setting → 3 Button**
turns that off.

| Action | Button | Solo key |
| --- | --- | --- |
| Guard | 1 (square) | U |
| Throw | 2 (triangle), or 1 + 4 | I, or U + K |
| Kick | 3 (cross) | J |
| Punch | 4 (circle) | K |
| Jump or crouch | Up / Down | Up / Down |
| Dash or backdash | Forward or back twice | |
| Sidestep | Down, Down, 1 or Up, Up, 1 | |
| Get up or climb back sooner | Tap the buttons | |
| Switch the opponent (three or four fighters) | R3 | O or Tab; P2: comma |

**Forward** means toward the opponent. Every fighter has its own commands and strings: pause and
press 1 for the list, with the height and the damage of each. A command written `F F P` is
forward, forward, punch. Release Up early for a short hop.

On a touch screen the on-screen pad works in the menus and in fights. Its face buttons are
numbered 1 through 4, START confirms and SELECT goes back.

Press Enter to pause. U opens the move list and Enter confirms a choice. A pause that lasts is seen from
all around.
After the tower's ending, a time or a score among the best sixteen asks for your name: left and right turn
the letters, a button takes one, END finishes. This needs MATCH POINT 2, like on the disc. RECORD in the options
shows both rankings, and how each unit did in versus matches.

REPLAY in the options keeps up to 15 rounds. With REPLAY SAVE ON every round asks whether to keep it. Mark rounds with
DATA SELECT and press START to watch them, from the AUTO, PLAYER, FREE (turn it with the directions) or NORMAL camera.
A release that changes the rules of a fight can play an older round differently.

At the end of a match, I replays the finish at half speed. Enter returns to the result.

A standing guard stops high and mid attacks, a low guard stops low ones and ducks high ones, and
throws go through a guard. Hits from behind, in the air or during the opponent's own attack hurt
more. Each hit also costs balance. A fighter without balance falls, and gets up once it is back.
Every part of the body wears on its own, as the small figures beside the health bars show, and a worn part
lets more damage through. With **Unit Break** on, a part that is worn out flies off.

A fighter who steps over the edge hangs on until the balance is back. One knocked over it in the
air is out. A knockout, a ring out, or more health at time up wins a round. Hits score points based
on damage and combo length. Winning a round adds a bonus based on the life left.

## Multiplayer

**4PLAYER** in the title menu is for one device, **ONLINE** for a room. Both have free-for-all for three
or four, 2 vs 2 (players 1 and 3 against 2 and 4) and 1 vs 1. The computer plays the empty places. On one device each player needs
a gamepad; two can share a keyboard.

Each fighter faces the nearest opponent and changes to another one between moves. The target button takes
the next one instead and keeps it until it is out or throws you; TARGET over a head shows whom you face. Blows hit every
opponent they reach, not a partner. The last side standing wins the round. The disc has only
matches of two, so these rules, the camera and the display are this pak's own.

Up to four devices can play in a room. They meet through a
[matchbox](https://github.com/johanhelsing/matchbox) server, which one of you has to run:

```sh
cargo install matchbox_server
matchbox_server 0.0.0.0:3536
```

One player chooses **Host a room** and tells the others the code. They choose **Join a room**, the
same number of players and the same code. All enter the address of the computer with the server
under **Server**: confirm the row, then Left and Right pick a digit and Up and Down change it. With a
keyboard you can type a name such as `wss://example.org` instead. Everybody needs the same version
of OpenKumite and the same pak.

Without a relay server, this works in a local network and may fail between two homes. The pads
arrive five ticks late, about 0.08 s, and a slow connection makes the match wait. Nobody can pause a
room: press SELECT twice to leave it, which ends the match for all.

## What the alpha covers

The USA disc provides 11 fighters in two costumes, 4,366 clips across those costumes, ten
arenas, 15 additional models, 216 pictures with palette variants, 65 sounds and 26 music
tracks. The pak retains the converter's supplementary models, pictures and audio, including
resources the game does not display or play.

Fights run at the disc's 30 steps a second and are drawn at 60. For each fighter the builder reads
the commands, the move table with its timing, damage, launch and cancels, the volumes that hit and
get hit at every step, the paired motions of throws and the tables of `ZERO.EXE` that say how a
hit is taken. The steps of a fight are rewritten from the program, not emulated, so small
differences are possible.

Specific to this pak are the CPU opponent (it enters the disc's commands, but how it chooses them
is not the disc's), the multiplayer pages and display, and the speed of WILD3's shots. The menus, the
camera, the effects and the light of the arenas are written after what the disc's game shows, with its
own pictures and sounds. The disc's CARD SAVE LOAD is not needed: the
rankings, the units' records and the kept rounds save themselves. Where the birds, the long neck and the candles' fire of arenas
6 and 7 are is set by eye.

## Development

- `src/` implements the shared `PakBuilder`, CLI and WASI module. The builder stages the
  converter's writes and adds the files in stable order under `assets/`. The converter
  index is `assets/manifest.json`. The engine reads `manifest.json` and `logic.wasm` at the root.
- `src/rules.rs` writes each fighter's rules to `assets/rules/`, and `game/src/rules.rs` reads them.
  `player.rs` plays one fighter's moves. `fight.rs` resolves contacts, throws and rounds
  and keeps a rolling replay buffer. `cpu.rs` generates pad inputs.
  `party.rs` holds the multiplayer pages and the room.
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
