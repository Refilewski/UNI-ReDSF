# BeamNG.drive (2026-12-29)

Read by `src/beam.rs`, shapes by `src/dae.rs`. Confirmed on the game: 125 archives in `content/vehicles`, 52 of them have wheels and all 52 come out (36 s); the rest are props. And on one mod (Ford Focus 3).

- **A car is a tree of parts.** A configuration (`.pc`) names the part in each slot; `--skin NAME` picks one, else the default of `info.json`. Old `.pc` files hold only the list of parts.
- **`.jbeam`** is JSON written by hand, with comments, forgotten commas, sums (`"$=$width/2"`) and tables in `.csv` files.
- **Axes:** +x left, -y front, +z up.
- **Shapes** (`flexbodies`, `props`) are named in `.dae` files. Where the node of a body shape stands there does not count, only its points do. A prop stands at `baseTranslationGlobal`; one whose place is not known is left out.
- **Materials:** `*.materials.json`, and `materials.cs` of older mods. `baseColor` is a colour of the screen, not linear.
- **Weight** is the sum of all points of the frame, wheels and fuel. Engine, gears and drive come from `powertrain`.

**Measured against the cards the makers of the game wrote** (`info_*.json`), middle error and that of nine cars in ten: weight 1.7 % and 2.8 % (46 cars), torque 1.0 % and 2.3 % (36), power 0.4 % and 1.2 % (36); front, rear or all wheels right for 43 of 46.

**Missing:** two-tone paint (the Roamer comes out in one colour), soft bodies and their damage, `.cdae` shapes that have no `.dae` beside them, sounds.
