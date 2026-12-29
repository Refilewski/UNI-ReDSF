# How a car drives (2026-12-29)

The importer writes `cars/<name>.specs` beside the car: what the car is like for real, as text that can be changed. ReDSF looks for the nearest car of Driver in the player's own copy of the game and changes its numbers to fit (`handling.rs` there). Nothing of Driver is kept in this repository or in a finished mod. A line that is taken away comes from the nearest car.

| Line | What |
|---|---|
| `mass` | kg; the only one that has to be there |
| `front`, `height` | share of the weight on the front wheels; centre of mass above the road, m |
| `box` | width, height, length of a block that is as hard to turn, m |
| `drive`, `front_share` | `front`, `rear` or `all`; how much goes to the front |
| `torque`, `redline` | turns a minute:Nm, and the limit |
| `gears`, `last`, `reverse`, `shift` | ratios, final drive, reverse, seconds for a change |
| `radius`, `lock`, `top` | driven wheels in m, steering in degrees, top speed in km/h |
| `to_60`, `to_100` | seconds to 60 and 100 mph |

`handling.txt` of the mod still works on top, in the numbers of Driver. A `.specs` that is there already is never written over.

**Measured** on 28 cars that both Driver and Forza Horizon 2 have. Each was made without its own car being known and then compared with the makers' car, middle error:

| | made | nearest car |
|---|---|---|
| 0 to 60 mph | 13.0 % | 13.1 % |
| 0 to 100 mph | 10.3 % | 9.4 % |
| top speed | 4.6 % (nine of ten: 13.3 %) | 3.9 % (23.2 %) |
| braking | 3.7 % | 4.9 % |
| turning | 6.5 % (nine of ten: 14.2 %) | 13.0 % (37.5 %) |

So it helps with turning and braking and keeps the odd cars from being far off; for getting away from a standstill it is no better than the nearest car.
