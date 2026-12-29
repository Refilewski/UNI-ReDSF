# Cars of Forza Horizon 2, Xbox One (2026-12-29)

Confirmed on one car, a mod (MAZ_RX7_85), and then on all 354 cars of the game, read by `src/forza.rs`: 34,771 to 307,238 triangles, half of them above 197,070. Layout of bundles, meshes and the scene: ForzaTech Studio (MIT). Found by ourselves: the morphs, the pictures, the colour of lamp glass.

- **Versions:** scene 5, shapes in it 14, bundle 1.0, `Modl` 1.1, `Mesh` 1.7. Points are three floats, normals four halves, uv two 16-bit numbers with offset and scale in the mesh (offset u, scale u, offset v, scale v).
- **Axes:** +x is the right side of the car, +z the front. Ours has +x on the left, so x is mirrored.
- **Points are given from a bone** of the shape's own skeleton (the bonnet from its hinge), then moved by the matrix in the scene.
- **Distances:** bit 0 of a mesh is the showroom, bit 1 the first shape on the road. Shapes named `Shadow` throw the shadow.
- **Wheels** are made for 10 inches and a width of 1 m. Morph 0 is the width, `(1 - width) / 0.9`, morph 1 the size, `(inches - 10) / 14`. For each point: way 0, way 1, normal 0, normal 1, four halves each.
- **Damage:** body shapes have one morph, `weight[0]`, way and normal (guess: fully dented, as in Driver).
- **Shadows in corners:** picture with one channel, uv channel 2.
- **Pictures** (`TXCB` 2.0): 8x8 elements in the order of a Z, 4 pipes, 8 banks, layout "2D thin" of AMD's GCN; bank height 4 and aspect 4 for elements of 1 byte, 1 and 2 for 4, 8 and 16 bytes. Kinds: 3 BC4, 5 BC5, 9 BC7, 13 RGBA8, 19 R8. Elements of 2 bytes are not known. Only the largest level is read.
- **Materials:** the number 0x1925D9BF is the colour of the glass of a lamp.
- **Tyres:** the sizes stand in `gamedb.slt` (SQLite), found in the folders above the car; `--tyres` goes before it.
- **Cars of the traffic** name their materials differently (`car_paint`, `dark_glass`, `clear_glass`, `detail_transparency`). The people in them are left out.
- **Not solved:** three cars give no paints of the maker ("the file ends too early"). The shadows in the corners of brakes and wheels lie in `_library/Textures.zip`, which could not be opened in the copy used here, so they are missing.

## The other Forzas on the same files

Forza Motorsport 5 to 8 and Horizon 3 to 6 use later or earlier versions of the same bundles. `src/forza.rs` reads them after ForzaTech Studio. **From someone else's documentation, not confirmed on real files:** there is no copy of these games here, the tests make their own small files. Pictures of the PC versions lie row by row, those of the Xbox One in the order above. The archives of the newest games are encrypted (zip method 22) and are refused: give the program a folder that is unpacked already.
