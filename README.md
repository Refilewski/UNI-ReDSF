<p align="center">
  <img src="docs/readme/header.svg" alt="uni-ReDSF, the ReDSF unified importer: the first mod for ReDSF. One program that turns cars of other games into cars for ReDSF" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/Refilewski/ReDSF"><img src="https://img.shields.io/badge/ReDSF-F08A1D?style=for-the-badge&logo=github&logoColor=white" alt="ReDSF" /></a>
  <a href="https://discord.gg/GfZVqTF85T"><img src="https://img.shields.io/badge/Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord" /></a>
</p>

<br />

**uni-ReDSF** is **the first mod for [ReDSF](https://github.com/Refilewski/ReDSF)**, the fan-made engine for Driver: San Francisco. It takes a car out of another game and makes a ReDSF mod of it: shape, pictures, paints, lamps, and the way it drives.

- 🚗 &nbsp;**One program for all games.** Every game has a module of its own, all of them write the same car format
- ⚖️ &nbsp;**Real numbers.** Weight, engine and gears come along where the other game has them, and ReDSF makes the handling from them
- 📦 &nbsp;**Zips as they are.** Mods for Assetto Corsa, BeamNG.drive and GTA V are read without unpacking
- 🔒 &nbsp;**No lock is opened.** Encrypted files are refused with a message
- 🚧 &nbsp;**Early.** A command line program without a window; the next ReDSF release is the first one that can read its cars
- 🤖 &nbsp;Most of the code and of this page was written by an AI (Claude) that I direct

![Six converted cars standing in San Francisco in ReDSF](docs/readme/cars.jpg)

<sub>Taken in ReDSF, look Modern, quality Max, not retouched. The Audi, the BMW (converted for GTA V by Dy) and the Gran Torino are mods made by other people; the two from BeamNG.drive and the Camaro come with their games. The pictures show what the importer makes; the cars themselves are not in this repository.</sub>

<img src="docs/readme/how.svg" alt="Assetto Corsa, BeamNG.drive, GTA V, Forza or your own .obj go into uni-ReDSF, a mod comes out, ReDSF drives it" width="100%" />

## ✦ How to use it

```
uni-redsf "my_car.zip" --to path/to/ReDSF/mods --view car.png
```

1. Give it the zip or the folder of a car. Several at once: name several.
2. `--view` also draws a picture, to see at once what came out.
3. In ReDSF switch the car on under Mods and start again. It stands in the list of cars under "Other".

`uni-redsf --help` lists all options.

## ✦ Which games

| Game | State |
|---|---|
| Assetto Corsa (folder or zip) | works: shape, pictures, skins as paints, lamps. Tested on 4 cars, seen in ReDSF. [More](docs/assetto-corsa.md) |
| BeamNG.drive (zip or folder of a car or a mod) | works: all 52 cars of the game with wheels and one mod; shape, colours, weight, engine, gears. Two were seen in ReDSF. [More](docs/beamng.md) |
| Grand Theft Auto V, cars of mods: Legacy, Enhanced, FiveM (`.yft`, open `.rpf`, zip) | works: tested on 2 cars, each for Legacy and Enhanced, both seen in ReDSF. [More](docs/gta-5.md) |
| Forza Horizon 2, Xbox One (`.zip` of a car) | works: shape, pictures, paints, lamps, weight, engine, gears, tyre sizes. All 354 cars of the game are read. [More](docs/forza-horizon-2.md) |
| Forza Horizon 3 to 6, Forza Motorsport 5 to 8 | written, **not tried on a real car**: only on files made for the tests |
| Forza Horizon 1, Forza Motorsport 4, Xbox 360 | written, **not tried on a real car**. No brakes, no paints of the maker. [More](docs/forza-xbox-360.md) |
| A model of your own (`.obj`) | works in the tests: [how to name things](docs/own-car.md) |
| Need for Speed, other games | planned, one by one: the files differ from game to game |

"Written, not tried" means just that: if you have such a game, a report is welcome.

The files of a console game have to be unpacked from the disc first; this program does not do that. For Forza give it `media/cars/<car>.zip` where it lies: the database and the wheels are looked for in the folders above.

## ✦ How it drives

What the other game says about a car is written beside it as text you can change, in kg, Nm and gear ratios. ReDSF looks for the nearest car of Driver and changes only what these numbers ask for. On 28 cars that both Driver and Forza Horizon 2 have, the middle error is 4.6 % for top speed, 3.7 % for braking, 6.5 % for turning and 13.0 % for 0 to 60 mph. All numbers, also where it does not help: [handling](docs/handling.md).

## ✦ What is missing

- Dents and loose panels, a driver, tuning parts, front lamps that glow
- Sounds: the car sounds like the nearest one of Driver
- What is encrypted: the game's own archives of GTA V, FiveM cars with escrow, encrypted cars of Assetto Corsa, the packed archives of the newest Forzas

## ✦ Rules

- You need your own copy of the game. No model, texture or sound of a game belongs in this repository; screenshots are fine.
- Do not pass on a finished car without a yes of its author.
- No code under the GPL is taken over.

## ✦ Building it

Rust and a C compiler (for SQLite), then `cargo build --release`. The program is `target/release/uni-redsf`.

## ✦ Adding a game

1. A module with `is(path)` (does this belong to the game) and `read(path, ask)`, which gives a `car::Car` and a list of what was left out.
2. One line in `GAMES` in `src/main.rs`.
3. A page in `docs/` that says what is known about the files, and a test that reads a real car when an environment variable names one.

`src/car.rs` checks, joins surfaces and makes the shadow; `src/pic.rs` reads PNG, JPG, TGA, BMP and DDS; `src/view.rs` draws the picture.

## ✦ Tests

```
cargo test --release
REDSF_AC_CAR=folder REDSF_FORZA_CAR=car.zip REDSF_FORZA360_CAR=car.zip cargo test --release
```

## ✦ Licence

[MIT](LICENSE), (c) 2026 Refilewski. Take the code, change it, use it in your own project, also a paid one. The one condition: keep the author's name and the licence text with it. This is about the code only, not about cars you convert: those belong to whoever made them. ReDSF itself has [a licence of its own](https://github.com/Refilewski/ReDSF/blob/main/rebase/LICENSE.md).

## ✦ Work of others

Without the people who worked out these files before, this would not exist: [THIRD-PARTY.md](THIRD-PARTY.md). uni-ReDSF is a fan project and has nothing to do with Ubisoft or the makers of the other games.
