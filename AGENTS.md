# uni-ReDSF: cars of other games for ReDSF

These are the rules for every AI that works here (Claude Code, Codex, ChatGPT, local models). Answer the user in Polish; everything in the repository is in English.

## What this is

A command line program (Rust, MIT) that takes a car out of another game and makes a mod for [ReDSF](https://github.com/Refilewski/ReDSF) of it: shape, pictures, paints, lamps, and real numbers for the handling. The repository is public.

- **Works, tested on real cars:** Assetto Corsa, BeamNG.drive, GTA V (cars of mods: Legacy, Enhanced, FiveM), Forza Horizon 2 (Xbox One).
- **Works in the tests:** a model of one's own (`.obj`).
- **Written, not tried on a real car:** Forza Horizon 3 to 6, Forza Motorsport 5 to 8; Forza Horizon 1 and Forza Motorsport 4 (Xbox 360). Say so wherever they are named, until a real car was read.
- Details and numbers: `README.md` and the game's page in `docs/`. **The plan is `docs/TODO.md` of the ReDSF repository** (2.4), not here.

## Building and testing

- `cargo build --release` (Rust and a C compiler, for SQLite) gives `target/release/uni-redsf`.
- `cargo test --release`. Tests on real cars run only when a variable names one: `REDSF_AC_CAR` (folder), `REDSF_FORZA_CAR` and `REDSF_FORZA360_CAR` (zip). Without them write "not tested on a real car".
- `--view car.png` draws what came out: look at it.

## Adding a game

1. A module in `src/` with `is(path)` (does this belong to the game) and `read(path, ask)`, which gives a `car::Car` and what was left out.
2. One line in `GAMES` in `src/main.rs`.
3. A page in `docs/` with what is known about the files, and a line in the table of `README.md`.
4. A test that reads a real car when an environment variable `REDSF_<GAME>_CAR` names one.

## Rules

1. No models, textures or sounds of games in the repository, nor cars converted from them. Screenshots are fine.
2. No GPL code. Before using anyone's code check its licence and write the source into `THIRD-PARTY.md`.
3. Encrypted files are not opened: they are refused with a message.
4. **The format `RDSFCAR2`:** a change in `docs/FORMAT.md` needs the same change in `docs/FORMATS.md` of ReDSF and a new last digit of the magic (`MAGIC` in `src/car.rs`, and the reader in ReDSF).
5. Mark every finding about a file format: **confirmed on files**, **from someone else's documentation** or **guess**.
6. The code here is MIT. Code of the ReDSF engine has another licence and must not be copied here without the user's consent.
7. Commits, pushes and downloads only with the user's consent. Say what was not tested.

## Working within limits

- Correct comes first: a wrong fix done twice costs more than a careful one.
- One task per session. For an unrelated task suggest a new chat.
- Search first, then read only the matching lines. No whole files over about 400 lines unless needed, no re-reading of unchanged files, no scan of the whole repository.
- Never load into context: build output, binaries, game data, full decompiler dumps. Query them with a script and print only the answer.
- Limit command output. While working run only the test you need (`cargo test --release NAME`); run `cargo test --release` once, at the end.
- More than about 10 similar items: write a script.
- Small edits. No unrequested refactors. Do not paste code that is already saved in a file.
- Two failed attempts at the same fix: stop, write down what they showed, change the approach or ask.
- Subagents only when the user asks.
- Do not guess the remaining limit. Split large jobs into stages that are useful alone, most important first, and save the state in `docs/TODO.md` of ReDSF after each.
- Suggest a model that fits: small or local for renames and bulk naming, mid-tier for normal features, the strongest for hard reverse engineering and engine bugs. Names from small models are guesses until checked (2026-12-27: one in five was wrong).
