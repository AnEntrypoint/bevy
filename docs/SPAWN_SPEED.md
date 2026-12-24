# What converted games cost

Written by `node scripts/spawn-room-runs.cjs`; do not edit it by hand. One page alone, its player walking. Before and after are shown as "before → after", only for runs on the same graphics card and a quiet host (load at most 8).

| Game | GPU | Host load | first picture ms | MB before it | wasm ready ms | warm ms | pictures a second | empty page a second | held back a second | p50 ms | p99 ms | worst ms | over 33 | over 50 | main ms/s | tick p50 ms | tick p99 ms | GPU ms | GPU busy % | GPU MHz | draws | triangles | garbage KB/s | JS heap MB | wasm MB | textures MB | buffers MB | GPU MB | Compared |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| game-25 | amd | 4.93 to 6.05 | 6645 | 28.35 | 696 | 5444 | 38.8 | 60 | not known | 25.7 | 51.5 | 56.9 | 93 | 11 | 560.1 | 1.87 | 3.11 | 13.56 | 0 | 533 | 456 | 4111589 | 14198.8 | 210.5 | 31.9 | 303.2 | 26.1 | 431 | no earlier run |
| game-28 | amd | 5.8 to 6.93 | 2972 | 7.24 | 643 | 2048 | 57.6 | 59.7 | not known | 17.1 | 35.1 | 46.3 | 24 | 0 | 252.9 | 0.31 | 0.64 | 6.26 | 99 | 2024 | 30 | 1253590 | 7995.3 | 36.9 | 19.6 | 233.2 | 5.8 | 295 | no earlier run |
| bush-doof | amd | 6.69 to 6.71 | 9365 | 17.41 | 742 | 6980 | 44.9 | 60 | not known | 22.1 | 44 | 53.4 | 62 | 2 | 316.3 | 0.93 | 4.82 | 10.06 | 31 | 533 | 127 | 2282319 | 13962.7 | 140.5 | 60.6 | 201.2 | 71 | 368 | no earlier run |
| wscheppity | amd | 6.13 to 7.51 | 9924 | 7.54 | 692 | 9914 | 38.7 | 60 | not known | 25.8 | 50.8 | 68.4 | 67 | 11 | 173.6 | 0.54 | 1.01 | 12.91 | 3 | 533 | 266 | 2440483 | 48216.6 | 156.5 | 58.7 | 264 | 101 | 549 | no earlier run |
| game-68 | amd | 6.99 to 4.61 | 1900 | 6.33 | 751 | 978 | 59.6 | 60 | 0 | 16.7 | 17.6 | 167.4 | 2 | 1 | 161.7 | 0.32 | 0.65 | 0.8 | 0 | 533 | 4 | 6275 | 2487.4 | 39.1 | 30.3 | 29.9 | 17.5 | 107 | no earlier run |
| game-70 | amd | 4.22 to 4.09 | 19155 | 67.44 | 1117 | 16526 | 32.9 | 60 | 19.3 | 29.3 | 64.6 | 84.8 | 174 | 40 | 566 | 1.58 | 2.87 | 15.77 | 0 | 400 | 1001 | 10413180 | 50314.6 | 439.1 | 67.6 | 847.9 | 449.6 | 1430 | no earlier run |
| game-71 | amd | 2.96 to 2.9 | 2636 | 34.23 | 606 | 1841 | 31.6 | 60 | 11.5 | 34.3 | 60.2 | 82.5 | 343 | 20 | 140.7 | 0.16 | 0.63 | 17.14 | 35 | 1757 | 9 | 263 | 4613.4 | 77.3 | 40.8 | 82.1 | 170 | 339 | no earlier run |
| wild-walkers | amd | 2.49 to 4.36 | 10770 | 11.22 | 990 | 9941 | 9.5 | 59.6 | 2 | 30.7 | 564 | 694.3 | 84 | 59 | 759.7 | 1.25 | 2.9 | 8.32 | 0 | 400 | 1080 | 3153010 | 98487.2 | 551.5 | 51.3 | 168.9 | 63.5 | 313 | no earlier run |

## Main thread, ms per second

| Game | draw js | draw wasm | other wasm | browser | core | library | game | unpack wasm | physics wasm | page | physics js | net | gc | builtin js | core wasm |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| game-25 | 346 | 50 | 3.2 | 36.8 | 20.2 | 0 | 3.3 | 45.1 | 33.8 | 3.5 | 10.5 | 3.3 | 2.3 | 2.3 | 0 |
| game-28 | 63.7 | 34.3 | 78.8 | 47.6 | 11.4 | 0 | 1.2 | 0 | 1.7 | 3.9 | 3 | 2.3 | 2.4 | 2.5 | 0 |
| bush-doof | 92.1 | 46.4 | 61.3 | 45.8 | 25.4 | 0 | 11.6 | 0.1 | 1.9 | 17.4 | 4 | 3 | 2 | 5.4 | 0 |
| wscheppity | 19.5 | 22.5 | 47.8 | 40.3 | 13.6 | 0 | 4.6 | 0 | 2.8 | 2.9 | 15.3 | 1.9 | 2.3 | 0.1 | 0 |
| game-68 | 16.7 | 12.1 | 67.2 | 37.5 | 10.4 | 10.8 | 2.8 | 0 | 0 | 1.6 | 0 | 1 | 1.3 | 0 | 0.3 |
| game-70 | 107.5 | 146.4 | 55.9 | 29.8 | 74.2 | 40.5 | 102.2 | 0 | 0 | 1.3 | 0 | 4.2 | 3.6 | 0 | 0.4 |
| game-71 | 25.7 | 20.3 | 49.8 | 26.5 | 8 | 5.5 | 1.6 | 0 | 0 | 0.8 | 0 | 1.3 | 0.9 | 0 | 0.2 |
| wild-walkers | 235.1 | 122.3 | 49.1 | 37.8 | 134.8 | 147.3 | 21.5 | 0 | 0 | 1.4 | 0 | 4.6 | 5.5 | 0 | 0.3 |

## Pictures later than 50 ms, by cause

| Game | While playing | While profiled |
|---|---|---|
| game-25 | 11 off the main thread | 2 main thread, 8 off the main thread |
| game-28 | none | none |
| bush-doof | 2 off the main thread | none |
| wscheppity | 11 off the main thread | 1 main thread |
| game-68 | 1 off the main thread | none |
| game-70 | 35 off the main thread, 5 main thread | 12 off the main thread, 4 main thread |
| game-71 | 20 off the main thread | 5 off the main thread |
| wild-walkers | 33 main thread, 1 off the main thread, 6 a program made | 11 main thread |
