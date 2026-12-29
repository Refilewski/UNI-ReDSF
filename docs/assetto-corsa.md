# Assetto Corsa (2026-12-29)

Checked on two mods: Ford Gran Torino 1972 Tuned (KN5 version 5) and Nissan Skyline R31. Both files are read to the last byte.

- **KN5:** `sc6969`, version (above 5: one more number), pictures, materials, then a tree of nodes. Kind 1 has a matrix, 2 is a shape (44 bytes a point), 3 a shape moved by bones (76). Encrypted files are refused.
- **Axes** are ours, nothing is mirrored. Where a matrix mirrors a shape, its triangles are turned round.
- **Wheels** are what hangs under `WHEEL_LF`, `WHEEL_RF`, `WHEEL_LR`, `WHEEL_RR`; the radius is the farthest point from the hub.
- **Left out:** nodes that are switched off, and by name: blurred rims, the simple cockpit, broken glass, the fastened belt, colliders.
- **Paint:** the material with the largest mirroring area outside whose pictures the skins replace. Colour = picture x detail, detail only where alpha is 0. The picture is split into light and paint, so the menu can change the colour and white stripes stay white. Every skin gives one paint. A livery of several colours stays a picture and cannot be changed.
- **Surfaces:** what a material becomes is guessed from its shader, `fresnelMaxLevel`, `ksSpecular` and names. ReDSF has room for 64; with more, the cabin loses its small pictures and colours first.
- **Lamps:** the colour of the picture in the middle of each triangle decides: red behind is a tail lamp, amber an indicator. White ones do not shine yet.
- **A zip** of a mod is unpacked into a temporary folder of our own, which is removed afterwards.
- **Black gloss or chrome:** both mirror strongly; it is chrome only when the colour of its detail is brighter than 0.1 (found on the black trims of a Golf 7 R, 2026-12-29).
- **How it drives:** from the open folder `data`, else from the curves in `ui/ui_car.json`. A packed `data.acd` is not opened.
- **Not read:** sounds, animations, normal maps, the exhaust, which skin is the default one.
