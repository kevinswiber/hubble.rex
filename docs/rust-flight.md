# A standalone Hubble flight in Rust

Try **dense** first for half-scale motion. At normal speed it cut the number of repeated sky crops from 88 to 13 in 214 ticks. Over the opening ten seconds of the flight, its output cost about the same as ordinary crops, with 47 MiB more peak process memory. **Filtered** removes the whole-pixel crop step. It sent almost five times as many bytes.

This experiment paints a star field and one approaching, rotating spiral. It repeats the approach every 24 seconds at normal speed. The [full LuaJIT saver](../README.md) still has the other galaxies, fly-throughs, gas and supernovae. The Rust command is separate and has its own options.

## Try it

Build from the repository root with Rust, Cargo and a C compiler. Run one command at a time in a terminal with Kitty graphics. Press a key or click after the first half second to exit.

```fish
cargo build --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd
set flight "$PWD/rust/target/release/hubble-hd"
$flight
$flight mode=retained
$flight mode=filtered --stats
$flight mode=dense fps=24 mbps=8
```

To see the difference in the sky, follow one bright star near an edge. Try the same settings for each mode. At normal speed the sky is repainted about every 3.58 seconds. At quarter speed it takes about 14.3 seconds. Watch for a jump at that point, then bring back the spiral with `scene=flight` and watch how evenly its arms turn.

```fish
$flight scene=stars mode=retained speed=0.25
$flight scene=stars mode=dense speed=0.25
$flight scene=stars mode=filtered speed=0.25
$flight --help
```

Defaults are `mode=dense scene=flight scale=0.5 speed=1 fps=60 seed=3 mbps=0 trust=0`. The seed varies the scene. All three modes use the first heading of Hubble's seed 3 camera throughout. `scale` sets the sampling resolution. `fps` caps ticks and `mbps` paces uploads, with zero disabling pacing. The clock uses elapsed time and skips missed deadlines.

### In Rex

Add a name to the existing [screensaver.rex command table](https://github.com/kevinswiber/screensaver.rex#any-terminal-program) before setup. Use an absolute path on the machine running the saver. Pick **Hubble flight** with **Choose Screensaver…** to try it without changing the configured default.

```lua
opts.savers = opts.savers or {}
opts.savers["hubble-flight"] = {
  title = "Hubble flight",
  command = { "/path/to/hubble-hd", "mode=dense", "scale=0.5" },
}
```

Lua passes arguments once. The executable owns the terminal, input, animation and graphics. It needs no LuaJIT, FFI or separate encoder library. The [terminal loop and graphics encoder](../rust/README.md) are shared with Dusk. A future block could change a running saver's limits. [Automatic load and battery adjustments](rendering.md#can-a-saver-adjust-while-it-runs) remain proposals.

On Unix the command checks Kitty graphics support. Use `trust=1` only in a known compatible terminal. It skips both probes and disables row edits. Other platforms currently require this setting. The Rust command has been tested on macOS only.

## Which motion changes?

At 2560 × 1440 and half scale, all modes paint 1032 × 580 sky samples. **Retained** repeats each in a 2 × 2 block and moves a crop over that image. **Dense** repeats it in a 4 × 4 block so a crop can move half as far. This costs an extra 21.5 MB per uncompressed RGB sky. The spiral keeps its usual grid and repaints up to ten times per second of flight. **Filtered** samples the sky at fractional positions, rotates the spiral at the requested time and sends a complete RGB view for each update.

The [camera test](../rust/terminal/src/bin/hubble-hd/camera.rs) replays the first interval at an ideal 60 ticks/s. The two grids matched all 2,148 rectangles from the Lua camera across both speeds, including the initial positions. A hold means that the entire crop repeated. Step error measures how much the projected motion of 25 points differs from continuous zoom, in root mean square display pixels per tick.

| Speed | Ticks | Retained holds | Dense holds | Retained error | Dense error |
| --- | ---: | ---: | ---: | ---: | ---: |
| Normal | 214 | 88 | 13 | 0.50 px | 0.26 px |
| Quarter | 858 | 712 | 579 | 0.29 px | 0.20 px |

Filtered avoids this rounding, but a repaint can still change a star's brightness or shape. A late upload, terminal redraw or network stall can still hold the view. A count of output batches can hide a stationary sky when the spiral keeps moving.

## What the terminal received

Local diagnostics on 20 December 2026 with an Apple M4 Max, macOS 27.2.1 and a release build. One short run per row at 2560 × 1440, scale 0.5, speed 1 and seed 3. A pseudo-terminal counted completed synchronized updates between the first and last batch, including replacements. Gaps exclude startup. MB/s includes all bytes from the process. CPU is a percentage of one core, RSS is the process peak and wake is time from sending a key to process exit. These measurements exclude the cost of drawing in a client.

| Run | Updates/s | p95 gap | Worst gap | MB/s | CPU | RSS | Wake |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Stars · retained | 35.6 | 50 ms | 51 ms | 0.10 | 1% | 18 MiB | 6 ms |
| Stars · dense | 56.4 | 33 ms | 35 ms | 0.21 | 2% | 59 MiB | 4 ms |
| Stars · filtered | 60.0 | 19 ms | 22 ms | 6.92 | 41% | 15 MiB | 3 ms |
| Flight · retained | 57.9 | 26 ms | 31 ms | 8.91 | 31% | 31 MiB | 22 ms |
| Flight · dense | 58.4 | 27 ms | 33 ms | 8.98 | 31% | 78 MiB | 30 ms |
| Flight · filtered, serial | 40.5 | 35 ms | 37 ms | 27.73 | 61% | 18 MiB | 3 ms |
| Flight · filtered, overlapped | 57.6 | 20 ms | 36 ms | 43.31 | 77% | 23 MiB | 18 ms |

The sky runs lasted 4.4 seconds. The flight runs cover the opening 10 seconds, before the closest pass. All targeted 60 ticks/s. After the initial runs, the unpaced filtered path started painting the next frame while writing the current one. The last row measures that change. There is one painter and one terminal writer, with at most one job in progress.

### A slower reader

The reader drained about 16 megabits/s. The saver targeted 24 ticks/s with `mbps=8` for seven seconds. This models backpressure on a local pipe. Real network latency, Rex forwarding and client presentation can change the result.

| Run | Updates/s | p95 gap | Worst gap | MB/s | CPU | RSS | Wake |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Dense · whole images | 13.6 | 300 ms | 553 ms | 0.95 | 8% | 73 MiB | 8 ms |
| Dense · row edits | 24.0 | 48 ms | 60 ms | 0.68 | 9% | 108 MiB | 23 ms |
| Filtered · whole images | 1.8 | 882 ms | 882 ms | 0.98 | 7% | 17 MiB | 8 ms |

The row-edit run followed the whole-image runs. Both dense runs took about 306 ms to show the first sky. With edits the saver sent 138 bands. It could move the visible crops between bands while a replacement filled in off screen. The spiral still had to wait for fresh pixels to turn. Use `mode=dense fps=24 mbps=8` as a starting point on a limited connection.

With pacing on, the retained modes check for a separate acknowledgement of a [Kitty frame edit](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-animation-frame-data). If supported, they split large replacements into independent row edits. The first sky always arrives whole. Without a reply all images arrive whole. Pacing delays the next transfer based on bytes already sent. It allows a burst of one transfer and excludes placement commands. Resize or wake can [cancel an upload](https://sw.kovidgoyal.net/kitty/graphics-protocol/#deleting-images) between protocol chunks. A blocked system write must return first.

## Check the output

After building, run these checks from the repository root on macOS or Linux. The [test terminal](../tests/terminal.py) retains the stream in memory and validates the images, crops, edits and cleanup.

```fish
python3 tests/terminal.py --rust --stats --check-motion --seconds 2 --pane 128x36x8x16
python3 tests/terminal.py --rust --check-motion --click --seconds 2 --pane 128x36x8x16 mode=filtered
python3 tests/terminal.py --rust --check-motion --stats --frame-edits --seconds 3 --pane 320x80x8x18 --read-mbps 16 mode=dense fps=24 mbps=8
python3 tests/terminal.py --rust --no-graphics
```

For longer comparisons, `--timing-only` counts bytes and update boundaries, then checks the number of batches against the program's counters. It discards the image data. The original measurements used a separate reader with this approach. The commands below exercise the current paths, including the overlap and row-edit changes. Omit `--frame-edits` from the last command to simulate a terminal that only accepts whole images.

```fish
set reader python3 tests/terminal.py --rust --timing-only --pane 320x80x8x18
for mode in retained dense filtered
    $reader --seconds 4.4 scene=stars mode=$mode
    $reader --seconds 10 scene=flight mode=$mode
end
$reader --seconds 7 --frame-edits --read-mbps 16 mode=dense fps=24 mbps=8
```

`--stats` on the binary reports ticks, changed batches, base uploads, image-transfer bytes and edits. It also totals paint, encode and transfer time and gives the longest transfer in milliseconds. Those times can overlap. Transfer time includes input checks and flushing. It excludes deliberate delays between transfers.

On an isolated Rex 1.1.0-snapshot.3518 server with screensaver.rex `333dc45`, all three modes opened a focused floating pane, entered the alternate screen, accepted a resize and returned focus on a key. The idle watcher was off, LuaJIT was absent from the path and Rex Lua reported no FFI. Dusk passed the same lifecycle check. A separate Kitty 0.45.0 run checked graphics negotiation and key dismissal. No graphical Rex client or remote viewer was measured. Compare the slow sky, sheet change and closest pass in an attached client before choosing a production default.
