# What `hubble-hd` costs

A baseline, taken before any work to make the saver cheaper. It covers the saver's own process: how much processor and memory it uses, how well it holds 60 frames a second, and how much it sends to the terminal. It doesn't cover what the terminal spends on showing that. See [Not measured](#not-measured).

## How it was measured

| | |
| --- | --- |
| Saver | `hubble-hd.lua` at commit `1fa9f25`, with `seed=3` and otherwise the settings it starts with |
| Machine | Apple M4 Max, 10 fast cores and 4 slow, 36 GB, macOS 27.2.1 |
| LuaJIT | 2.1.1795877850 from Homebrew |
| Date | 20 December 2026 |

Each run is 60 seconds of `tests/terminal.py`, which plays the terminal in a pty and reads everything the saver sends:

```sh
python3 tests/terminal.py --seconds 60 --stats --pane 320x80x8x18 seed=3
```

`--pane` is the pane in columns, rows, and the pixels of one cell across and down. The saver is one thread, so a share of a core is a share of one core.

The first 60 seconds of `seed=3` go through big galaxies four times, which is busier than most minutes. A run plays in real time, so no two runs draw quite the same images. The three runs of the same pane below show how far apart they land.

The machine wasn't idle. Two runs went at a time, and a virtual machine was using about three more cores. That leaves the processor times alone, but a few of the late frames may be the machine's and not the saver's.

## By the size of the pane

At `detail=2`, which is what the saver starts with.

| Pane | Cells | Frames a second | Waits over 25 ms | Processor | Share of a core | Most memory | Sent |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1920x1080 | 240x60 of 8x18 | 60.0 | 1 | 39.1 s | 65% | 341 MB | 8.3 MB/s |
| 2560x1440 | 320x80 of 8x18 | 59.9 | 11 | 36.9 s | 62% | 487 MB | 7.6 MB/s |
| 2560x1440 | the same again | 59.9 | 3 | 34.6 s | 58% | 477 MB | 7.3 MB/s |
| 2560x1440 | the same again | 59.9 | 14 | 39.5 s | 66% | 424 MB | 7.8 MB/s |
| 2916x1705 | 108x31 of 27x55 | 59.6 | 29 | 33.1 s | 55% | 437 MB | 9.5 MB/s |
| 3840x2160 | 240x60 of 16x36 | 59.8 | 13 | 47.2 s | 79% | 457 MB | 8.4 MB/s |

A wait is the time from one frame to the next, which is 16.7 ms when nothing is late. There are about 3,550 of them in a run. The longest was 28 to 34 ms up to 2560x1440, 43 ms at 2916x1705, and 55 ms at 3840x2160.

The first frame came 0.43 to 0.52 s after the saver started.

## By `detail`

At 2560x1440.

| `detail` | Frames a second | Waits over 25 ms | Processor | Share of a core | Most memory | Sent |
| --- | --- | --- | --- | --- | --- | --- |
| `0` | 60.0 | 0 | 25.1 s | 42% | 242 MB | 6.8 MB/s |
| `1` | 59.9 | 11 | 27.0 s | 45% | 350 MB | 7.1 MB/s |
| `2` | 59.9 | 3 to 14 | 34.6 to 39.5 s | 58 to 66% | 424 to 487 MB | 7.3 to 7.8 MB/s |

## What it sends

The three runs at 2560x1440 sent 1,284 to 1,366 images, about 22 a second. This is what each sheet got in 60 seconds, as compressed images in base64. The sheets are named in [How it draws](../README.md#how-it-draws), from the farthest to the nearest.

| Sheet | Images | Sent |
| --- | --- | --- |
| deep | 17 | 5.5 to 5.7 MB |
| middle | 44 to 78 | 7 to 20 MB |
| near | 429 to 442 | 195 to 219 MB |
| pass, the galaxy the view goes through | 395 to 404 | 184 to 196 MB |
| veil, its gas | 160 to 253 | 8 to 40 MB |
| through, its stars | 150 to 159 | 7.5 to 8.3 MB |
| stars | 20 to 23 | Under 0.1 MB |

The near sheet and the one for the galaxy ahead are nearly nine tenths of it.

## Where the time goes

From LuaJIT's own profiler over one run at 2560x1440. It looks at the program every 10 ms and counts which function it finds.

| What | Functions | Of the samples | Leaving out the waiting |
| --- | --- | --- | --- |
| Painting each big galaxy's picture when it comes | `picture`, `paint`, `clouds`, `smooth_noise`, `halve`, `spread`, `dab`, `sprinkle` | 41% | 46% |
| Compressing images for the terminal | `pack`, nearly all of it in zlib's `deflate` | 26% | 29% |
| Drawing the galaxies onto the sheets | `draw`, `shine`, `smooth` | 13% | 15% |
| Writing to the terminal | `write` | 4% | 4% |
| The frame loop | `play` | 1% | 1% |
| Waiting for the next frame | `input` | 11% | |

The rest is functions with under 1% each. On macOS the profiler also counts some of the time the saver is asleep, so the 11% for `input` isn't processor time. A program that slept for 4.8 s and worked for 0.27 s showed 48% asleep.

By what the machine was doing, from a second run: 72% in compiled code, 15% in C, 10% in the interpreter, and 3% in the JIT compiler. Some of the C is the same sleep.

To take a profile, run the saver through a LuaJIT that has the profiler on:

```sh
printf '#!/bin/sh\nexec luajit -jp=fm1,profile.txt "$@"\n' > profiled-luajit
chmod +x profiled-luajit
python3 tests/terminal.py --seconds 60 --pane 320x80x8x18 --luajit ./profiled-luajit seed=3
```

`-jp=v` gives the split by what the machine was doing, and `-jp=lm1` gives it by line.

## What the smooth fades cost

Commit `1fa9f25` redraws whatever is coming up or fading in steps too small to see. The commit before it, `1a58403`, measured the same way at 2560x1440:

| | Images | Processor | Share of a core | Sent |
| --- | --- | --- | --- | --- |
| Before, `1a58403` | 900 | 31.5 s | 53% | 5.9 MB/s |
| After, `1fa9f25` | 1,284 to 1,366 | 34.6 to 39.5 s | 58 to 66% | 7.3 to 7.8 MB/s |

Most of the new images are on the sheet for the galaxy ahead, which went from 187 to about 400, and the near sheet, which went from 312 to about 435.

## The busiest second

This one can't be measured from the repo as it stands. A copy of the saver with a timer around each drawing of a sheet played the first 65 seconds of `seed=3` at 2560x1440 on a clock of its own. Drawing and compressing the sheets took 16.7 s in all. A second of flight took between 34 and 668 ms of it, and the five busiest seconds were all while going through a galaxy. Painting the galaxies' pictures comes on top of that and wasn't timed.

## Not measured

The figures above cover the saver alone. Later tests measured the same LuaJIT script on an [isolated Rex server](rex-profile.md#what-did-the-original-luajit-saver-cost-rex) and [with the Mac app in front](rex-profile.md#original-luajit-and-rust-in-the-mac-app).

- What the terminal spends on decoding and showing the images. For Rex that is a different program, and it may well be the larger cost. One look at a Windows virtual machine that was showing the saver in Rex found it using about three of the Mac's cores, while the saver in it used 40% of one. That is a single reading with other things running, not a measurement.
- Windows and Linux.
- `hubble`, the saver in characters, which runs in Rex's own Lua.
- Slower machines. On one where a core is half as fast, the busiest seconds would have more than a second of drawing to do.
