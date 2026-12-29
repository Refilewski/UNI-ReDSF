# Cars of Forza Horizon 1 and Forza Motorsport 4, Xbox 360 (2026-12-29)

Read by `src/forza360.rs`. **From someone else's documentation, not confirmed on real files:** the layout is from driversf-forza (MIT), and there was no copy of either game here. The tests make their own small files.

- Everything has the highest byte first. +x is the right side of the car, the front is at -z; both are turned.
- **Zip files** use method 21, which is LZX. `src/lzx.rs` unpacks it, written after the published format and tested against what Windows' own `makecab` packs. The checksum of every file is compared.
- **Shape** (`.carbin`): sections with points and parts, triangles as strips. Motorsport 4 has a variant of its own, and points with extra data at the end. Level 1 is read, because the finest one (0) is not done.
- **Pictures** (`.xds`): in tiles of the Xbox 360. The order of the tiles was compared with driversf-forza at 160,000 places: the same.
- **Parts:** only the stock ones. Wheels come from the car or from `media/wheels/<car>.zip`, their places from `MAXData.xml` or `gamedb.slt`.
- **Missing:** brakes, paints of the maker, the finest shape, reading a disc image. Unpack the disc first and give the program the zip or a folder.

With a real car: `REDSF_FORZA360_CAR=car.zip cargo test --release`, then `--view car.png` and look at it.
