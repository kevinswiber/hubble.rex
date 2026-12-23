# The original LuaJIT saver and the full Rust field in Rex

**Choose Rust for quicker startup, lower memory use and fewer long gaps between window changes.** It also removes the need for LuaJIT and FFI. The original LuaJIT saver used less CPU overall at 60 Hz on this Mac. The answer depends on whether you count the work in Rex.

![Mean CPU rose from 99.4% to 117.0% of a core with Rust. The saver’s peak memory fell from 381 to 88 MiB and first sustained motion came after 84 ms instead of 515 ms.](rex-engines.svg)

These are two complete savers at their usual quality. Both run at normal speed with seed 3. They generate different galaxies, move the camera differently and send images differently. The Rust field put [more than twice as many distant galaxy centers in view](field-density.md). This comparison can't isolate the cost of either language. The [earlier Rust comparison](rex-profile.md#original-luajit-and-rust-in-the-mac-app) used a fixed fly-through.

For a direct comparison that also includes `format=shm-zlib`, see the [six-flight follow-up](rex-complete.md). It uses a new LuaJIT baseline and repeats the raw Rust control.

## Where the CPU went

| Run | Saver | Hubble | Rex server | Mac app | Total |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | LuaJIT | 62.87% | 9.15% | 31.79% | 103.81% |
| 2 | Rust | 26.68% | 49.90% | 40.13% | 116.71% |
| 3 | Rust | 27.00% | 50.71% | 39.62% | 117.32% |
| 4 | LuaJIT | 53.09% | 9.75% | 32.18% | 95.01% |

**Rust saved 31.14 percentage points of one core in Hubble. Rex used an extra 48.74 points.** Most of that increase was in the server, up from 9.45% to 50.30%. App CPU rose from 31.98% to 39.87%. Combined CPU rose **17.7%** on average, 12.4% in the first pair and 23.5% in reverse order. The LuaJIT process varied by almost ten points between runs, so treat the size of the difference as an estimate.

LuaJIT usually moves crops over images the terminal already holds. Rust Filtered paints a new 759 × 444 composite for nearly every tick. Both Rust runs handed about 2.73 GB of raw RGB to the local server through shared memory. That says little about [how much the server sent to the viewer](rex-traffic.md#from-the-saver-to-the-mac-app). The exit summaries showed 60 fresh images per second and no late intervals above 25 ms. A controller watching Hubble's own timing has little reason to reduce the rate in this case.

The [server profile](rex-server-profile.md) found 84% of running server samples in the zlib compressor during the Rust flight. A [separate app profile](rex-app-profile.md) traced the biggest increase to decoding on the terminal thread. Rex also [accepted all 27 full-size inline PNG samples](rex-traffic.md#does-rex-refuse-these-pngs). In a separate [Rust transfer comparison](rex-transfers.md), compressing before publication reduced combined CPU by 7.0% over 29 seconds. The measurements here still use the default transfer.

### Ten seconds would have reversed the answer

| Time since sampling began | LuaJIT total | Rust total | Relative change with Rust |
| --- | ---: | ---: | ---: |
| First 10 s | 121.78% | 109.75% | −9.9% |
| Remaining 35 s | 93.02% | 119.09% | +28.0% |
| All 45 s | 99.41% | 117.02% | +17.7% |

Both pairs favored Rust in the first ten seconds. The LuaJIT saver alone averaged 85.02% then and 50.25% later. Rust's busiest second came at 26 in both runs, during the [bright approach](rex-profile.md#did-motion-suffer-when-the-server-was-busiest). The result also held after excluding only the first second of each run, with means of 99.06% and 116.57%.

## Startup and memory

| Run | Saver | First motion | Saver peak | Server sample max | App sample max | Dismissal |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | LuaJIT | 501 ms | 378.5 MiB | 296.9 MiB | 615.9 MiB | 43 ms |
| 2 | Rust | 88 ms | 88.6 MiB | 171.9 MiB | 212.8 MiB | 35 ms |
| 3 | Rust | 80 ms | 87.3 MiB | 173.4 MiB | 213.2 MiB | 41 ms |
| 4 | LuaJIT | 528 ms | 383.6 MiB | 304.5 MiB | 617.1 MiB | 49 ms |

**A blank screen can look like a fast start to a counter.** LuaJIT changed the entire sampled region at 36 and 47 ms. Neither reading had a single bright sample. Sustained bright motion started about 431 ms sooner on average with Rust. Timing starts at process launch, so it includes terminal negotiation. Dismissal includes issuing a targeted key through the Rex CLI and detecting child exit.

Mean peak resident memory for the saver fell **77%**. Each saver ran in a fresh process. Both Rex processes stayed open, so their samples can include memory held over from other work. The peaks occurred at different times. Adding them would give a misleading total.

## What the window reader saw

| Run | Saver | Changes/s | p95 gap | Longest | Over 25 ms | Over 33⅓ ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | LuaJIT | 59.82 | 25.039 ms | 49.161 ms | 136 | 15 |
| 2 | Rust | 60.00 | 24.262 ms | 28.542 ms | 63 | 0 |
| 3 | Rust | 60.02 | 24.851 ms | 33.214 ms | 110 | 0 |
| 4 | LuaJIT | 59.84 | 25.260 ms | 54.084 ms | 163 | 21 |

Gaps longer than two 60 Hz periods occurred **36 times in 5,263 intervals with LuaJIT and zero times in 5,279 with Rust**. The longest Rust interval came within 0.12 ms of that cutoff. Moving the threshold to 30 ms gives 50 versus two. Lowering the change detector from 20 sampled values to one leaves the two-period counts unchanged. Rust still had 173 gaps above 25 ms.

Of those 36 LuaJIT gaps, 25 included an intermediate reading with no detected change. In four, those repeated readings spanned more than two periods. Eleven gaps had no intermediate reading at all. A window change can include a partial redraw. This test can't identify individual poses, measure physical display timing or establish what a remote viewer saw.

### A recurring pause near eleven seconds

The [previous comparison](rex-profile.md#original-luajit-and-rust-in-the-mac-app) gave us a two-second stretch to check in advance. In each new LuaJIT run five gaps over 33⅓ ms started from 11 up to 13 seconds. Eight of the ten had an unchanged intermediate reading. The four early starts in each run fell roughly 200 ms apart.

| Run | Start times of the five long intervals, seconds since launch |
| --- | --- |
| 1 | 11.074, 11.290, 11.490, 11.694, 12.958 |
| 4 | 11.125, 11.340, 11.544, 11.744, 12.960 |

Those two seconds averaged just 77.28% combined CPU with LuaJIT. A long gap can happen outside the busiest part of the flight. A [follow-up with timed writes](lua-uploads.md) found that the original saver kept placing crops on schedule while the window paused near five large layer uploads.

## Reproduce the comparison

On 21 December 2026 we used an Apple M4 Max on AC power, macOS 27.2.1, a 120 Hz display, Rex server `1.1.0-snapshot.3642` and Mac app `1.0.2-snapshot.2489`. The Mac was the only connected app. One temporary foreground pane stayed at 108 × 31 cells, 2916 × 1705 pixels. Use the original script from `135144e` with LuaJIT 2.1.1795877850 and the [release build](rust-field.md#run-it) from `9011bd2`. The production Rust source stayed the same through `56936b2`.

From the performance checkout, extract the original script without replacing the working copy. The branch also contains changes to the Lua version.

```fish
set lab (mktemp -d)
git show 135144e:hubble-hd.lua > "$lab/hubble-hd.lua"
```

Use these commands separately. For each table row, run a three-second warm-up and dismiss it. Launch a fresh process for 45 seconds and dismiss it with a key. The Rust field chose Filtered, scale 0.375, detail 2, automatic transfer with shared RGB, 60 Hz and no adaptation. Neither program drew diagnostic marks.

```fish
luajit "$lab/hubble-hd.lua" seed=3
./rust/target/release/hubble-hd scene=field seed=3 --stats
```

### How to read the data

- [Run totals](data/rex-engines.csv) use process CPU from `proc_pid_rusage` about every 100 ms. Divide the change in cumulative user and kernel time by actual elapsed time. Sampling began 10–23 ms after launch. `steady_pct` omits the first second. The server and app used 2.8% and 3.5% at idle before the warm-ups. We report whole processes without subtracting idle. Totals exclude the observer (6.0–6.4%), compositor and GPU. Saver peak RSS comes from `wait4`. Empty Rust counter fields in LuaJIT rows mean unavailable.
- [CPU by second](data/rex-engines-cpu.csv) groups ten successive sample intervals. Within each run, weight the percentages by `span_us`, then average the two runs for each engine equally. Keep processor percentages relative to one core. `sum_pct` includes Hubble, the Rex server and app.
- [Window observations](data/rex-engines-window.csv) include every complete sample in the first 45 seconds. `display_us` is relative to launch. `changed` counts green values that differed from the previous sample in the [same central region](rex-profile.md#did-the-view-change). `bright` counts values at least 45 out of 255. For first motion require both counts to reach 20, with another qualifying reading within 50 ms. Requiring 1, 10, 40 or 60 bright samples gave the same starts.
- For motion, keep changes of at least 20 values from second 1 up to 45. Divide their count by 44 for changes per second. Difference consecutive timestamps within that interval and use nearest-rank percentiles. `cluster` counts gaps over two periods **starting** in seconds 11–13. `long_short` uses the [previous unmarked test](rex-profile.md#reading-the-ordered-trials) definition of over 20⅚ ms followed by under 12.5 ms. The marked field tests use a different long threshold.
- Verify the foreground client, session, pane geometry and absence of occlusion before and after each flight. Keep [window queries out of the timed interval](rex-traffic.md#a-measurement-that-can-introduce-jitter). The observer retained timestamps and counts only. We measured neither network traffic nor battery use.
