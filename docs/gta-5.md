# Grand Theft Auto V, cars of mods (2026-12-29)

Read by `src/gta.rs`. The layout is from rage-formats and Torqsmith, read as documentation, and **confirmed on two mods** (Audi RS6, BMW i8). Each is there for Legacy and for Enhanced: the Audi comes out the same to the last byte, the BMW with the same shape and the same numbers but other pictures, because its author packed others.

- **What to give it:** a zip, a folder, an open `.rpf` (also inside a zip or another `.rpf`), or the `.yft` itself with the `.ytd` and `handling.meta` beside it. With several cars in one mod: `--skin NAME`. Legacy is taken when both are there.
- **Locked files stay closed:** the game's own archives and FiveM cars with escrow (`FXAP`). A message says so.
- **`RSC7`:** packed memory of the game. Pointers begin with 5 (first part) or 6 (second part). Versions: `.yft` 162 Legacy, 171 Enhanced; `.ytd` 13 and 5.
- **Enhanced** differs in the points (52 kinds of numbers, each with place, step and kind), the lists of triangles, the materials (`DiffuseTex` and `DiffuseColor` with other names) and the pictures. Skeleton, shapes and wheels are the same.
- **Axes:** +x right, +y front, +z up.
- **Wheels** are children of the physics, one shape for several places; the bones `wheel_lf` and so on say where.
- **Paint:** a material colour (2, n, n) means "colour n of the car". The colours themselves stand in a table of the game, so the six paints in the menu are ours.
- **How it drives:** `handling.meta` gives weight, drive, steering lock and top speed (`fInitialDriveMaxFlatVel` x 1.32 km/h, from the documentation of modders). Engine and gears are not in real units there, so they come from the nearest car of Driver.

**Missing:** pictures that lie in the game's own archives (the program names them), tuning parts, liveries, sounds.
