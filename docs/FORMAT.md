# The car format of ReDSF, `RDSFCAR2`

Written by `src/car.rs`. ReDSF describes the same file in its `docs/FORMATS.md`. Whoever changes one changes both, and the last digit of the magic.

Whole numbers are 32 bits, little-endian, unless something else is said. "Text" is its length and UTF-8. Axes: +x left side of the car, +y up, +z front, metres. The outside of a triangle is the side its corners run counter-clockwise on.

| What | How |
|---|---|
| magic | `RDSFCAR2` |
| name, game it comes from | text, text |
| like | number of the car of Driver that gives handling and sound; 0: ReDSF looks for the nearest one, after the `.specs` beside the car (`handling.md`) |
| paints | count; each: colour (3 floats, linear), metal in it (1 byte) |
| wheels | count (always 4); each: hub (3 floats), radius. Left front, right front, left rear, right rear |
| exhausts | count; each: 3 floats |
| shadow | count of floats; nine for a triangle: a simple body that only throws the shadow |
| pictures | count; each: length, a DDS file (DXT1 or DXT5, with all smaller versions) |
| surfaces | count (at most 64); each: name (text), kind (1 byte), inside (1 byte), picture (number, 0xFFFFFFFF: none), colour (3 floats), highlight, its power, reflection, reflection seen from the front |
| parts | count; each: surface, wheel (1 byte, 255: the body), points, triangles |
| point | place (3 floats), direction (3 x 16 bits, 32767 is 1), uv (2 floats), light (1 byte, 0: a dark corner), lamp (1 byte) |
| triangles | count of corners, then the numbers of the points |

- **Kinds:** 0 paint, 1 glass, 2 trim, 3 tyre, 4 chrome, 5 lamps, 6 glossy, 7 plain, 8 sticker (its picture has alpha).
- **Paint:** red is how much light, green how glossy, blue how much of it takes the colour of the paint; from the picture, else from the colour.
- **Glass:** light, reflection, how dark.
- **Lamp:** the kind in the lower 5 bits (24 tail and brake, 4 and 5 indicators left and right, 8 reverse), the colour in the upper 3 (0 red, 1 and 2 amber, 3 white, 4 xenon).
