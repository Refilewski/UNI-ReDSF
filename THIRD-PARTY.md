# Work of others

The layout of the files of Forza Horizon 2 is from **ForzaTech Studio** (https://github.com/D3FEKT/ForzaTechStudio), under the licence below, (c) 2023 Nenkai.

The layout of the cars of Forza Horizon 1 and Forza Motorsport 4 (`src/forza360.rs`, `src/db.rs`) is from **driversf-forza**, under the same licence, (c) 2026 xob0t.

What the columns of Forza's database mean (`src/specs.rs`), and the way ReDSF turns such numbers into the handling of Driver, are from **driversf-forza** too.

**Read as documentation, no code taken:**

- Grand Theft Auto V: **rage-formats** by VIRUXE (https://github.com/VIRUXE/rage-formats, Unlicense, public domain) and **Torqsmith** by Justyyin (MIT; its parts under other licences were not used).
- BeamNG.drive: the readable scripts in the player's own copy of the game (`lua/common/jbeam`, `lua/vehicle/powertrain`), which are under the bCDDL. The rules were learnt from them, no line was copied.

MIT License

Copyright (c) 2023 Nenkai

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

Libraries (see `Cargo.toml`): bcdec_rs, flate2, image, rusqlite, texpresso, each under MIT, Apache 2.0 or a licence as free as these. SQLite, which rusqlite brings along, is in the public domain.
