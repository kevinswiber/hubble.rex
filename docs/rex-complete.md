# How close did compressed Rust get to LuaJIT?

**Rust started moving about 404 ms sooner and used 82% less peak saver memory with `format=shm-zlib`.** It still took **16.7% more CPU** than the original LuaJIT saver when we counted Hubble, the Rex server and the Mac app. All six flights ran for 45 seconds in the same pane, with one Mac viewer.

**Rust also drew a fuller sky.** In a [separate count at 90 positions](field-density.md) its frame contained 2.26 times as many distant galaxy centers. In these six flights 28% of the sampled window cleared the brightness threshold with Rust, against 18% with LuaJIT. Read the CPU figures as the cost of each visual experience.

| Two flights each | Hubble | Rex server | Mac app | Combined | First motion | Peak saver memory |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original LuaJIT | 54.43% | 8.57% | 30.05% | 93.06% | 489 ms | 490 MiB |
| Rust, raw shared RGB | 26.49% | 49.91% | 38.55% | 114.95% | 88 ms | 88 MiB |
| Rust, compressed shared RGB | 50.93% | 17.61% | 40.08% | 108.62% | 85 ms | 87 MiB |

100% means one core. **Moving compression to Hubble cut server CPU by 64.7% and total CPU by 5.5%** compared with raw Rust. Hubble used an extra 24.44 percentage points of a core and the app used 1.53 more. The server saved 32.29. Both orders favored the compressed option over raw by a similar amount, 5.2% and 5.8%.

**If the Rex server is busy on a Mac like this one**, try `format=shm-zlib` at the same scale and frame rate. Keep `auto` as the general default. A slower painter might need that CPU time to finish frames. We haven't measured battery cost, remote playback or multiple viewers with this transfer.

## Why the gap remains

The [server profile](rex-server-profile.md) found the compressor in 83.8% of running samples during raw Rust playback. Precompressing changes where that work happens. It still leaves Rex with a new 759 × 444 image for almost every camera position. LuaJIT usually places a crop over a layer Rex already has. The programs also differ in their artwork and camera motion. Only the two Rust rows isolate the transfer change.

Against LuaJIT, compressed Rust saved 3.50 points in the saver and added 9.04 in the server and **10.02 in the Mac app**. A [separate profile of the app](rex-app-profile.md) found that decoding zlib took about nine extra points of a core with either Rust transfer. Its main thread used less CPU with Rust. The [earlier marked test](rex-transfers.md) saw almost identical app CPU for the two Rust paths, so don't assume the small app difference between them will repeat.

## When compression helped

| Time since sampling began | LuaJIT | Rust, raw | Rust, compressed | Saving vs raw |
| --- | ---: | ---: | ---: | ---: |
| First 10 s | 113.10% | 108.29% | 106.35% | 1.8% |
| Remaining 35 s | 87.33% | 116.85% | 109.28% | 6.5% |
| Second 18 | 69.25% | 157.79% | 148.22% | 6.1% |
| Seconds 25–28 | 112.84% | 151.21% | 130.71% | 13.6% |
| Second 26 | 119.22% | 164.36% | 141.00% | 14.2% |

Both Rust versions beat LuaJIT over the first ten seconds. The order reversed over the remaining 35. Raw Rust peaked in second 26 during the approach. Compressed Rust peaked in second 18 while Hubble was preparing galaxies. The highest one-second mean fell **9.8%**. These windows start at the first CPU reading and exclude the endpoint, so seconds 25–28 cover three seconds.

## Individual runs

| Run | Saver | Hubble | Rex server | Mac app | Total | First motion | Saver peak |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | LuaJIT | 52.10% | 8.75% | 30.62% | 91.47% | 474 ms | 516.1 MiB |
| 2 | Rust, raw | 26.42% | 49.56% | 37.99% | 113.97% | 87 ms | 89.0 MiB |
| 3 | Rust, compressed | 50.81% | 17.63% | 39.60% | 108.04% | 73 ms | 88.3 MiB |
| 4 | Rust, compressed | 51.06% | 17.60% | 40.56% | 109.21% | 97 ms | 85.2 MiB |
| 5 | Rust, raw | 26.57% | 50.25% | 39.11% | 115.93% | 88 ms | 87.6 MiB |
| 6 | LuaJIT | 56.77% | 8.40% | 29.49% | 94.65% | 505 ms | 463.5 MiB |

The original script's peak resident size varied. It reached 379 and 384 MiB in the [previous series](rex-engines.md#startup-and-memory). Here the exit counters reported 516 and 464 MiB. Independent samples every 100 ms reached 489 and 421 MiB, respectively. Rust stayed close to 88 MiB in both studies. Use the difference in direction with more confidence than the exact ratio.

The [earlier four flights](rex-engines.md) put raw Rust 17.7% above LuaJIT. In these six it was 23.5% above. The LuaJIT baseline changed more than Rust did. We compared compressed Rust and LuaJIT within this series to get the 16.7% estimate. It ranged from 15.4% to 18.1% across the two orders.

## How steady was the window?

| Run | Saver | Changes/s | p95 gap | Longest | Over 25 ms | Over 30 ms | Over 33⅓ ms | Over 33⅓ ms in seconds 11–13 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | LuaJIT | 59.80 | 24.947 ms | 51.291 ms | 129 | 27 | 21 | 3 |
| 2 | Rust, raw | 60.02 | 24.834 ms | 28.583 ms | 111 | 0 | 0 | 0 |
| 3 | Rust, compressed | 60.02 | 18.182 ms | 26.874 ms | 47 | 0 | 0 | 0 |
| 4 | Rust, compressed | 60.00 | 17.415 ms | 28.781 ms | 31 | 0 | 0 | 0 |
| 5 | Rust, raw | 60.00 | 24.821 ms | 42.353 ms | 104 | 1 | 1 | 0 |
| 6 | LuaJIT | 59.66 | 24.957 ms | 68.232 ms | 128 | 23 | 18 | 5 |

The window reader saw **39 gaps over two 60 Hz periods in 5,254 intervals for LuaJIT, one in 5,279 for raw Rust and zero in 5,279 for compressed Rust**. Requiring one or 40 changed samples instead of 20 gave the same counts. The lone long Rust gap had no intervening reading. Of the 39 LuaJIT gaps, 17 included at least one intervening reading below the change threshold.

Compressed Rust still had 78 intervals over 25 ms and 148 under 12.5 ms. Its two runs occupied the middle slots. A short sample from one machine can't establish perfectly even motion. Both Rust transfers reported 60.00 fresh images per second, no expired ticks and no resizes. Their shared objects held 2.73 GB raw or 1.02 GB compressed per flight on average. Those byte counts end at Rex's local reader.

Eight of the LuaJIT gaps over two periods began between seconds 11 and 13. The [separate timing check](lua-uploads.md) found the saver still placing crops on time while the window paused around large image uploads.

## Repeat the comparison

We used the same Apple M4 Max, display at 120 Hz, power adapter, macOS 27.2.1, Rex server `1.1.0-snapshot.3642` and Mac app `1.0.2-snapshot.2489` as the [earlier comparison](rex-engines.md#reproduce-the-comparison). The Mac was the only connected app. The pane stayed at 108 × 31 cells and 2916 × 1705 pixels. The commands use the original script at `135144e`, LuaJIT 2.1.1795877850 and the [release build](rust-field.md#run-it) at `18fcc0c`. Both Rust commands use Filtered, scale 0.375, detail 2 and 60 Hz with adaptation off. Neither draws a frame number. All six runs use seed 3 and normal speed.

From the performance checkout, prepare the original script once. Run the three commands separately in the order shown, then in reverse. For each of the six trials, warm up for three seconds, dismiss with a key, start a fresh process and dismiss after 45 seconds.

```fish
set lab (mktemp -d)
git show 135144e:hubble-hd.lua > "$lab/hubble-hd.lua"

luajit "$lab/hubble-hd.lua" seed=3
./rust/target/release/hubble-hd scene=field seed=3 format=shm --stats
./rust/target/release/hubble-hd scene=field seed=3 format=shm-zlib --stats
```

[Run totals](data/rex-complete.csv), [one-second CPU intervals](data/rex-complete-cpu.csv) and [window observations](data/rex-complete-window.csv) use the [same definitions](rex-engines.md#how-to-read-the-data) as the earlier test. Weight CPU by each interval's actual duration, then average the two runs per condition equally. Gaps use the first differences of launch-relative timestamps with at least 20 green samples changed, from second 1 up to 45. We kept counts and times only. A window change can be a partial redraw. The reader can also miss changes.

We measured on 21 December 2026. Process sampling began 7–20 ms after launch. Idle CPU before the first warm-up was 2.87% for the server and 3.82% for the app. Totals include idle and exclude the observer (5.55–6.30%), compositor and GPU. First motion requires at least 20 bright and 20 changed values followed by another qualifying reading within 50 ms. Varying the brightness count from one to 60 left the start times unchanged.

The tables use the published microsecond timestamps. Checking all 18,186 observations against the original timestamps found one boundary case. In run 2 a 25.000333 ms interval rounded to exactly 25 ms. Using full precision would give 112 gaps over 25 ms in that row. The counts above 30 ms and above two periods were unchanged.
