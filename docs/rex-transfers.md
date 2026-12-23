# Can Hubble do the compression more cheaply?

**On this Mac, yes.** With `format=shm-zlib` the Rust field used **7.0% less CPU across Hubble, the Rex server and the Mac app** than raw shared RGB. Savings reached **13.9% during the bright approach**. We kept the same colors, 0.375 scale and 60 Hz. The window reader saw every one of 1,740 camera positions in each of the four shared-memory runs.

Try the two paths in the same pane. The first command uses the path normally selected by `auto` on this Mac. The second moves compression into Hubble.

```fish
set flight ./rust/target/release/hubble-hd scene=field seed=3 scale=0.375 fps=60 seconds=30 --stats
$flight format=shm
$flight format=shm-zlib
```

Keep `auto` for general use. The new [shared memory option](rust-flight.md#local-shared-memory-experiment) almost doubled Hubble's own CPU time. A machine with a slow painter or a server without a viewer may be better off with raw RGB. We haven't measured the compressed handoff with a remote app, multiple viewers or battery power.

## Where the work went

The [server profile](rex-server-profile.md) put 84% of running server samples in compression when the Mac app watched raw shared images. Hubble can do this job with its existing libdeflate encoder. Set Kitty's [compression flag](https://sw.kovidgoyal.net/kitty/graphics-protocol/#compression) and store the result in a [shared object](https://sw.kovidgoyal.net/kitty/graphics-protocol/#the-transmission-medium). The terminal receives the name of that object through the PTY. Inline zlib puts the compressed data itself through the PTY in Base64 chunks.

| Trial in order | Hubble | Rex server | Mac app | Combined | Combined, seconds 25–28 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 · `shm` | 26.94% | 48.54% | 39.61% | 115.09% | 145.44% |
| 2 · `shm-zlib` | 51.22% | 17.21% | 39.16% | 107.59% | 127.66% |
| 3 · `zlib` | 59.51% | 28.84% | 40.08% | 128.43% | 155.03% |
| 4 · `shm-zlib` | 51.23% | 17.26% | 38.87% | 107.36% | 126.77% |
| 5 · `shm` | 27.63% | 49.47% | 38.84% | 115.93% | 149.97% |

100% means one CPU core. We measured the three processes together without a profiler attached. From raw to compressed shared images, server CPU fell from 49.00% to 17.24%. Hubble rose from 27.28% to 51.22%. The Mac app barely moved, from 39.23% to 39.02%. The combined average fell from 115.51% to 107.47%. Both orders favored compressed shared images, by 7.51 and 8.57 percentage points. The lower server cost is consistent with avoiding much of the work in the earlier profile. We didn't sample stacks in these five trials.

**The hard part of the scene matters.** From second 1 up to 10, combined CPU fell just 2.7%. From 25 up to 28 it fell from 147.70% to 127.21%. Averaging each pair by second, the highest total moved from second 26 (160.48%) to second 18 (147.34%), when Hubble prepares two galaxies. Comparing those peaks gives an 8.2% reduction. The server's own peak stayed at second 26 and fell from 75.53% to 22.55%.

**Some work moved back to Hubble.** The worker spent about 3.26 ms of CPU per upload encoding compressed shared images, up from 0.043 ms for raw. Paint CPU also rose, by about 1.36 seconds over 29 seconds. The same drawing code ran in both settings. These measurements don't explain the change in paint cost. The inline control spent 2.34 CPU seconds writing, compared with 0.14 for compressed shared images.

**A viewer changes the result.** In a separate nine-second opening on a private Rex server without an app, each mode sent 541 frames. Server CPU was 11.9% raw, 14.8% compressed shared and 24.7% inline. That test would have picked raw. The CLI's `rex block stream` command still reported “not implemented” on the measured build. We used the Mac app for the comparison above.

## Does a larger payload mean more work in the Mac app?

**The compressed images more than doubled in size during the approach, yet the app used less CPU in both flights.** The server used more. Hubble sent 60 images a second in each interval, always 759 × 444 RGB pixels.

| Interval | Compressed data per flight | MB/s | Server CPU, runs 2 / 4 | Mac app CPU, runs 2 / 4 |
| --- | ---: | ---: | ---: | ---: |
| Opening, 1–10 s | 151,157,593 bytes in 540 images | 16.80 | 17.32% / 17.38% | 39.57% / 39.60% |
| Bright approach, 25–28 s | 110,111,234 bytes in 180 images | 36.70 | 21.17% / 21.20% | 37.53% / 35.62% |

Both `shm-zlib` runs produced the same byte counts. These are the bytes Hubble put in shared memory. The scene changes too, so this comparison can't tell us what would happen if we compressed a particular image more tightly. It does show why we need to measure the viewer before treating [a less crowded sky](field-density.md#what-does-the-extra-density-cost) as a way to reduce its CPU.

To check the table, take the last `shared_bytes` and `uploads` readings strictly before each endpoint in the [sender trace](#reproduce-and-read-the-numbers) and subtract the earlier reading. Divide by the interval in seconds for throughput. Average the corresponding [one-second CPU readings](data/rex-transfers-cpu.csv), weighted by `span_us`. The CPU clock started 5 and 14 ms after launch respectively. Each interval uses its own clock and excludes the endpoint.

**What if Hubble wraps the raw bytes in zlib?** In a [separate check](stored-blocks.md), Rex accepted stored blocks at the same resolution. They cut codec time in isolation at the cost of much larger transfers. A [later Mac test](rex-stored.md) put combined CPU 7.3% higher with stored blocks. The trials on this page all use level 1 for compressed Rust frames.

## Did the pictures arrive?

| Trial | Camera positions sent / read | Longest sender gap | Longest window gap | Window gaps over 25 ms |
| --- | ---: | ---: | ---: | ---: |
| 1 · `shm` | 1,740 / 1,740 | 18.88 ms | 27.14 ms | 64 |
| 2 · `shm-zlib` | 1,740 / 1,740 | 17.92 ms | 28.07 ms | 55 |
| 3 · `zlib` | 1,739 / 1,739 | 30.68 ms | 26.27 ms | 41 |
| 4 · `shm-zlib` | 1,740 / 1,740 | 20.65 ms | 29.63 ms | 60 |
| 5 · `shm` | 1,740 / 1,740 | 18.63 ms | 28.73 ms | 45 |

Inline zlib skipped camera position 202 at the sender. The reader picked up every position that Hubble sent in all five runs. No window gap exceeded 30 ms. The order of the two shared methods reversed on gaps over 25 ms. Both had 16 long gaps immediately followed by a gap under 12.5 ms across their two runs. These numbers support a CPU saving with similar delivery. They give no reason to promise smoother motion or perfect physical display timing.

We checked color separately. A [Rust test](../rust/terminal/src/bin/hubble-hd/cost.rs) decodes both shared formats and full-color PNG at identical camera times and compares RGB bytes. The [test terminal](../tests/shm_reader.py) also checks the compressed length, complete zlib stream, dimensions, permissions and cleanup. Rex acknowledged a compressed query and accepted, released and placed two full-size examples. The [window reader](pose-tracking.md) checks the marker, so its results alone cannot establish pixel equality.

## Reproduce and read the numbers

On 21 December 2026, we used the release build of [`18fcc0c`](https://github.com/kevinswiber/hubble.rex/commit/18fcc0c210291dd2c92f4a0799b82d569a611dc3) on an M4 Max on AC, macOS 27.2.1, Rex server `1.1.0-snapshot.3642`, one foreground Mac app `1.0.2-snapshot.2489` and a 120 Hz display. The same 108 × 31 pane measured 2916 × 1705 pixels throughout. The field sent 759 × 444 images. No run resized, adapted or stalled for a shared lease.

Use the [dedicated window procedure](pose-tracking.md#observe-a-dedicated-mac-window) with a new observer for each launch. Keep the marker in every measured run and warm-up. Here are the exact saver settings for the compressed shared trial.

```fish
set opts scene=field mode=filtered scale=0.375 fps=60 seed=3 detail=2 speed=1 mbps=0 adaptive=0
set lab (mktemp -d)
./rust/target/release/hubble-hd --trace $opts --mark-poses format=shm-zlib seconds=2.4 2>"$lab/warm.csv"
./rust/target/release/hubble-hd --trace $opts --mark-poses format=shm-zlib seconds=29.9 2>"$lab/flight.csv"
```

- [Run totals](data/rex-transfers.csv) and [CPU by second](data/rex-transfers-cpu.csv) use cumulative user and kernel time from `proc_pid_rusage` every 100 ms for 29 seconds starting 5–24 ms after launch. Divide each change by actual elapsed time. Take the arithmetic mean of the two runs for each shared method. Idle was 2.83% server and 4.03% app. Totals include idle and exclude the observer, compositor and GPU.
- [Camera positions](data/rex-transfers-poses.csv) match [first window readings to sends](pose-tracking.md#export-the-matched-poses) over slots 0–1,739. The observer ran for 29.3 seconds so the final slot could reach the window. Clocks start at each stream's own first pose. Differences measure intervals within each stream. The observer's times can't measure end-to-end latency.
- **The counters have different cutoffs.** Sender byte and work totals use completed ticks before 29 seconds on Hubble's own clock, including startup. That covers 1,735–1,737 uploads. The pose comparison includes the next few images to reach the same camera endpoint. `shared_bytes` counts stored payload and `upload_bytes` counts terminal commands. The marker changes compression. Neither counter measures bytes reaching the app.

The two shared formats ran twice each. Inline zlib ran once. This series used a shorter marked scene than the [original LuaJIT comparison](rex-engines.md). The [45-second follow-up](rex-complete.md) tested both savers and both shared formats together without marks. Compression saved 5.5% overall against raw Rust in that test. Compressed Rust still used 16.7% more than LuaJIT.
