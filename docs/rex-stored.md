# Did skipping compression help with a Mac viewer?

**Keep level 1 for `format=shm-zlib`.** Sending the same RGB images in stored zlib blocks saved Hubble 5.42 percentage points of one CPU core. The Rex server and Mac app together used 13.25 more. Across all three processes, **CPU rose 7.3%**. Both run orders agreed. The local handoff grew from 22.08 to 60.56 MB/s.

| Two 45-second runs each | Hubble | Rex server | Mac app | Total | Shared MB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Level 1 | 50.15% | 17.16% | 39.83% | **107.13%** | 22.08 |
| Stored | 44.72% | 20.76% | 49.48% | **114.96%** | 60.56 |

100% means one core. The [standalone decoder](stored-blocks.md) got much faster with stored blocks. Here we measured whole processes. We didn't profile the stored path inside Rex, so we can't say how much of the extra work came from copying, decoding, compressing again or other causes. The bytes measure Hubble's contribution to local shared memory. We didn't measure traffic to a remote client.

## Would switching during a flight help?

**Stored blocks won during the brightest approach. Switching would have saved little over the whole flight.** The table shows combined CPU. Intervals exclude the end time.

| Seconds | Level 1 | Stored | Stored vs level 1 |
| --- | ---: | ---: | ---: |
| 1–10, opening | 102.27% | 114.84% | +12.3% |
| 18–19, highest combined CPU | 146.98% | 143.31% | −2.5% |
| 25–28, bright approach | 127.51% | 111.40% | −12.6% |
| 26–27, inside the approach | 137.44% | 112.13% | −18.4% |

During seconds 25–28 the level 1 stream grew to 36.70 MB/s from 16.80 in the opening. Stored blocks needed 60.66 MB/s in both intervals. During the approach, storing the pixels saved Hubble 21.56 points of a core and the server 8.40. The app used 13.85 more. With either transfer the highest one-second total still came **seven seconds before** the approach, while Hubble was preparing galaxies.

Try a deliberately optimistic replay. For each second, average the two `sum_pct` readings per method from the [one-second data](rex-stored-cpu.csv). Pick the smaller in hindsight. Stored wins only in seconds **18, 25, 26 and 27**. Sum the 45 chosen values and divide by the sum for level 1. That would save **1.08%** and add **114.27 MB** in one flight. Switching for just the three approach seconds gives 1.00% and adds 71.88 MB. This assumes instant switches and no effect on later work. We didn't run a mixed stream, and other seeds can put galaxies elsewhere. Keep adaptive control focused on sustained pressure.

## What happened in each run?

| Run | Method | Total CPU | Positions sent / read | Longest sender gap | Longest reading gap | Reading gaps > 33⅓ ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Level 1 | 106.73% | 2,700 / 2,700 | 26.21 ms | 49.87 ms | 10 |
| 2 | Stored | 115.46% | 2,700 / 2,697 | 27.55 ms | 54.92 ms | 11 |
| 3 | Stored | 114.46% | 2,698 / 2,697 | 34.43 ms | 74.53 ms | 14 |
| 4 | Level 1 | 107.54% | 2,700 / 2,700 | 25.89 ms | 49.74 ms | 9 |

The [matched poses](rex-stored-poses.csv) cover positions 0–2,699 in each flight. Run 3 skipped 1,151 and 1,850 at the sender. The reader missed three sent positions in run 2 and one in run 3. All four flights stayed close to 60 Hz. None resized, changed rate or waited on a shared object. The window reader reads a marker. The [pixel comparison](stored-blocks.md#same-image-in-same-image-out) was separate.

**A long reading gap needn't be a long hold.** The longest one, 74.532 ms, separated the only reading of 1,609 from the first reading of 1,610. The sender placed them 16.687 ms apart. No intervening sample tells us what the window showed. The longest span that actually had repeated readings of one position was 25 ms.

### Did the measurement affect the gaps?

The harness checked the foreground window and connected clients 2.5 seconds into each CPU recording and every five seconds thereafter. We spotted a similar pattern in the long gaps **after** the run. To check it, take the earlier position of each consecutive pair of distinct readable positions. Count it as near a check if it falls within six camera steps of 150, 450, …, 2,550. That covers about 4% of the positions.

- **35 of 44** reading gaps over two frame periods began in these bands. Narrow them to three steps and 34 still qualify. The positions are an approximate alignment, with separate clocks for the sender, reader and CPU recorder.
- Outside the six-step bands the counts were 2, 2, 5 and 0. Keep the full results above. We can't attribute these gaps to a particular call or infer a physical display stall.
- Drop the nine entire CPU seconds containing checks (2, 7, …, 42). Weight each run's remaining readings by `span_us`, then average the two runs per method. Totals were 107.16% and 115.35%, a **7.6% increase**. Those seconds include part of the approach. Use this only to test sensitivity.

For a future timing test, record check times and vary their phase across runs. Keep the input, focus and ownership safeguards. The [earlier marked comparison](rex-transfers.md#did-the-pictures-arrive) checked the window and client list at the boundaries and had no gaps above 30 ms. It used shorter runs, so it can't establish a cause here.

## Repeat the comparison

We ran on 22 December 2026 with the [release binary](https://github.com/kevinswiber/hubble.rex/commit/5da799b8f92732e9d0ca30b2815c9c3cf2d62966), Apple M4 Max on AC, macOS 27.2.1, 120 Hz display, Rex server `1.1.0-snapshot.3642` and one local Mac app `1.0.2-snapshot.2489`. The same foreground pane held 108 × 31 cells at 2916 × 1705 pixels. Both methods produced a 759 × 444 raster. The short idle sample before the first warm-up measured 4.16% app and 2.68% server CPU. We didn't subtract it.

Build the [Rust flight](rust-flight.md#try-it). These are the sender commands. For the full comparison, coordinate the [window reader](pose-tracking.md#observe-a-dedicated-mac-window) and [process counters](rex-transfers.md#reproduce-and-read-the-numbers) separately for each launch. Keep the marker and redirect stderr in warm-ups too. The stored flag requires explicit `format=shm-zlib` and tracing.

```fish
set lab (mktemp -d)
set flight ./rust/target/release/hubble-hd --trace --mark-poses scene=field seed=3 mode=filtered scale=0.375 fps=60 detail=2 speed=1 mbps=0 adaptive=0 format=shm-zlib
for run in c1 s1 s2 c2
    set extra
    if string match -q 's*' "$run"
        set extra --stored-blocks
    end
    $flight $extra seconds=3 2>"$lab/$run-warm.csv"
    and $flight $extra seconds=45.9 2>"$lab/$run.csv"
    or break
end
```

Read the [run totals](rex-stored.csv) with three separate time origins.

- **CPU.** Read cumulative user plus system time every 100 ms, starting 7–14 ms after launch. Divide differences by elapsed time. The 451 readings cover 45 seconds per run. Sum Hubble, server and app before rounding. Observer CPU averaged 3.62% and 4.36% respectively and is excluded, as are the compositor and GPU. Peak MiB is Hubble's maximum resident size at exit.
- **Sender.** For each second use the last trace row strictly before its end, subtracting the previous counter or zero. Across all uploads, encode CPU fell from 3.30 to 0.14 ms per image, paint rose from 4.19 to 6.30 ms and write rose from 0.07 to 0.19 ms. The extra 0.9 s lets the reader finish. `overrun_ms` includes startup and polling for exit, 17–22 ms beyond the timer. We didn't time a dismissal key here.
- **Motion.** The reader ran for 45.3 seconds from readiness. Match the first 2,700 scheduled positions across all four runs, including placements past the sender's 45 s cutoff. This is why upload counts can be lower than position counts. Use [relative readings](pose-tracking.md#export-the-matched-poses) and leave unsampled times blank. `span_delta_ms` is the **largest increase** in reader time relative to sender time between two matched positions. Gap percentiles use nearest rank. `gt2T` means more than two periods at 60 Hz and `long_short` means above 25 ms followed by below 12.5 ms.
