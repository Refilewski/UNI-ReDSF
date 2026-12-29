# A car of your own (2026-12-29)

Make it in Blender or any other program and write it as `.obj` with its `.mtl`. Then `uni-redsf my_car.obj --to path/to/ReDSF/mods --view car.png`.

- **Metres, up is +y, the front at +z, the left side at +x.** Blender writes it that way with its usual settings when the car looks at you in the front view.
- **Four objects for the wheels**, each around its hub: `wheel_lf`, `wheel_rf`, `wheel_lr`, `wheel_rr` (left front, right front, left rear, right rear). Their size gives the radius. All other objects are the body.
- **Objects called `exhaust…`** also say where the smoke comes from.
- **The beginning of a material's name** says what it is:

| Name | What | Picture |
|---|---|---|
| `paint` | paint; its colour is the first one in the menu, `metal` in the name makes it metallic | no |
| `glass` | windows | no |
| `chrome`, `gloss`, `tyre` | what they say | yes |
| `light_tail`, `light_left`, `light_right`, `light_reverse` | lamps that shine: tail and brake, indicators, reverse | yes |
| `light` | a lamp that does not shine by itself, such as the front ones | yes |
| `decal` | a sticker, needs a picture with alpha | yes |
| anything else | plain, takes the light only | yes |

`inside` in the name: a thing of the cabin. Pictures (`map_Kd`) are PNG, JPG, TGA, BMP or DDS beside the `.obj`; larger than 2048 they are made smaller. ReDSF has room for 64 materials.

Tested on a car of boxes in the unit test, not on a real model yet. Handling and sound come from a car of Driver: `--like` and its number.
