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

Try a deliberately optimistic replay. For each second, average the two `sum_pct` readings per method from the [one-second data](data/rex-stored-cpu.csv). Pick the smaller in hindsight. Stored wins only in seconds **18, 25, 26 and 27**. Sum the 45 chosen values and divide by the sum for level 1. That would save **1.08%** and add **114.27 MB** in one flight. Switching for just the three approach seconds gives 1.00% and adds 71.88 MB. This assumes instant switches and no effect on later work. We didn't run a mixed stream, and other seeds can put galaxies elsewhere. Keep adaptive control focused on sustained pressure.

## What happened in each run?

| Run | Method | Total CPU | Positions sent / read | Longest sender gap | Longest reading gap | Reading gaps > 33⅓ ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Level 1 | 106.73% | 2,700 / 2,700 | 26.21 ms | 49.87 ms | 10 |
| 2 | Stored | 115.46% | 2,700 / 2,697 | 27.55 ms | 54.92 ms | 11 |
| 3 | Stored | 114.46% | 2,698 / 2,697 | 34.43 ms | 74.53 ms | 14 |
| 4 | Level 1 | 107.54% | 2,700 / 2,700 | 25.89 ms | 49.74 ms | 9 |

The [matched poses](data/rex-stored-poses.csv) cover positions 0–2,699 in each flight. Run 3 skipped 1,151 and 1,850 at the sender. The reader missed three sent positions in run 2 and one in run 3. All four flights stayed close to 60 Hz. None resized, changed rate or waited on a shared object. The window reader reads a marker. The [pixel comparison](stored-blocks.md#same-image-in-same-image-out) was separate.

**A long reading gap needn't be a long hold.** The longest one, 74.532 ms, separated the only reading of 1,609 from the first reading of 1,610. The sender placed them 16.687 ms apart. No intervening sample tells us what the window showed. The longest span that actually had repeated readings of one position was 25 ms.

### Did the measurement affect the gaps?

The harness checked the foreground window and connected clients 2.5 seconds into each CPU recording and every five seconds thereafter. We spotted a similar pattern in the long gaps **after** the run. To check it, take the earlier position of each consecutive pair of distinct readable positions. Count it as near a check if it falls within six camera steps of 150, 450, …, 2,550. That covers about 4% of the positions.

- **35 of 44** reading gaps over two frame periods began in these bands. Narrow them to three steps and 34 still qualify. The positions are an approximate alignment, with separate clocks for the sender, reader and CPU recorder.
- Outside the six-step bands the counts were 2, 2, 5 and 0. Keep the full results above. We can't attribute these gaps to a particular call or infer a physical display stall.
- Drop the nine entire CPU seconds containing checks (2, 7, …, 42). Weight each run's remaining readings by `span_us`, then average the two runs per method. Totals were 107.16% and 115.35%, a **7.6% increase**. Those seconds include part of the approach. Use this only to test sensitivity.

### Were the missing readings specific to these checks?

**The long intervals cluster much more tightly than the six-step band suggests.** Of the 35 in these bands, 23 started on position 147 modulo 300, 11 on 148 and one on 145. They covered 34 of 36 scheduled checks. Hubble sent 34 consecutive pairs and one pair with an intervening send the reader missed. The largest individual sender gap across all 35 was 18.298 ms.

The reader recorded the earlier marker just once in 30 cases and twice in five. The longest repeat span was 9.531 ms. In **34 of 35** intervals the reader produced no sample for over 33⅓ ms. We measured this by [checking all sample timestamps](pose-tracking.md#how-long-did-one-pose-repeat), including unreadable ones. The same 34 can be checked here by subtracting the earlier `last_us` from the next readable `first_us`. None had an unreadable marker, and the repeated readings were close together.

| 60 Hz series | Flights | Long intervals inside bands | Long intervals outside bands |
| --- | ---: | ---: | ---: |
| [Detail](data/rex-detail-poses.csv) | 4 | 0 / 468 | 1 / 10,327 |
| [Scale](data/rex-scale-poses.csv) | 4 | 0 / 468 | 5 / 10,328 |
| [Transfer](data/rex-transfers-poses.csv) | 5 | 0 / 390 | 0 / 8,304 |
| [Level 1 and stored](data/rex-stored-poses.csv) | 4 | 35 / 465 | 9 / 10,325 |

Within each run keep rows with `reads > 0`. For consecutive retained rows, count differences in `first_us` greater than two periods (multiply microseconds by 60 and compare with 2,000,000). Classify by the earlier pose. The inside band covers remainders 144 through 156 inclusive after division by 300. Denominators count **all** retained intervals in each region.

The earlier series monitored input but didn't run the same periodic window and client queries during measurement. Those runs also differed in settings and timing. This is a retrospective check for a measurement artifact. We still need to vary the timing of the queries while keeping the flight fixed to distinguish that effect from a viewer pause.

### When did the gaps begin relative to the checks?

**At 34 of 36 checks, a long gap began 23–54 ms after the CPU recorder's timestamp.** We recovered the timing from the [CPU readings around each check](data/rex-stored-checks.csv). The recorder took that timestamp just before reading the process counters and then checking the window and clients. It didn't record when either query started or finished.

We divided the time around each timestamp into three equal intervals and counted a gap only if every clock offset allowed by that flight put its start in the same interval.

| Start of a gap over 33⅓ ms | Run 1 | Run 2 | Run 3 | Run 4 | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100 ms before the timestamp | 0 | 0 | 0 | 0 | 0 |
| First 100 ms after | 8 | 9 | 8 | 9 | **34** |
| From 100 to 200 ms after | 0 | 0 | 0 | 0 | 0 |

Of those 34 gaps, 33 included over two periods with no sample. All 34 ended before the next CPU reading. One more gap, at pose 445 in run 3, could have started 10.4 ms before the timestamp or up to 1.1 ms after it. The remaining nine fell outside all three intervals, including the 74.532 ms gap. Keep those nine in the results too. We can't tell whether the checks affected playback, the reader or both.

**The CPU decision holds.** The 36 intervals from each timestamp to the next CPU reading lasted 115–147 ms each, including the checks and any waiting. Excluding just those intervals leaves 107.20% of a core for level 1 and 115.21% for stored, a **7.5% increase**.

<details>
<summary>Reproduce the timing bounds and CPU comparison</summary>

1. In the [pose table](data/rex-stored-poses.csv), find the 44 long intervals as above. In the same run, subtract `latest_us` and `earliest_us` from the earlier pose's `first_us` to get the lower and upper bounds on its start relative to each check timestamp. Count a match if the lower bound is at least the interval start and the upper bound is strictly less than its end. In run 1 at pose 147 the result is 29,703–36,946 µs. Use the next readable pose's `first_us` to check the end against `until_next_us`.
2. To recover the bounds, we used the child's [process start time](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_resource.c#L3222) and the window reader's [display timestamps](https://developer.apple.com/documentation/screencapturekit/scstreamframeinfo/displaytime). Both use Mach ticks, 24 per µs on this Mac. The harness read `CLOCK_MONOTONIC_RAW` just before starting the child and again at its first CPU reading. Those two readings bracket the child's [creation](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_fork.c#L1066) within 7.24–13.63 ms. We assume a constant clock offset within each uninterrupted flight.
3. For each zero-based `cpu_sample` (25, 75, …, 425), subtract each end of the launch bracket from the recorded timestamp. Add both elapsed times to the child's Mach start time and subtract the reader's first timestamp for pose 0. Round the resulting range outward to whole µs and pad each end by 2 µs for rounding. The published bounds use the same origin as `first_us`. The CPU readings themselves can run late, so use the actual intervals.
4. From the [run table](data/rex-stored.csv), multiply `cpu_seconds` by 1,000,000 to get elapsed µs and multiply that by `sum_pct / 100` to get CPU µs. Subtract each run's nine `until_next_us` values from elapsed time and the three CPU columns for those rows from CPU time. Divide the remaining CPU time by remaining elapsed time, then average both runs for each method.

</details>

Record actual start and end times for each check in the next trial. Offset the checks across runs, keep the safeguards active and report the full results alongside the intervals near each check.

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

Read the [run totals](data/rex-stored.csv) with three separate time origins.

- **CPU.** Read cumulative user plus system time on a 100 ms schedule, starting 7–14 ms after the launcher began spawning the child. Divide differences by elapsed time. The 451 readings cover 45 seconds per run. Sum Hubble, server and app before rounding. Observer CPU averaged 3.62% and 4.36% respectively and is excluded, as are the compositor and GPU. Peak MiB is Hubble's maximum resident size at exit.
- **Sender.** For each second use the last trace row strictly before its end, subtracting the previous counter or zero. Across all uploads, encode CPU fell from 3.30 to 0.14 ms per image, paint rose from 4.19 to 6.30 ms and write rose from 0.07 to 0.19 ms. The extra 0.9 s lets the reader finish. `overrun_ms` includes startup and polling for exit, 17–22 ms beyond the timer. We didn't time a dismissal key here.
- **Motion.** The reader ran for 45.3 seconds from readiness. Match the first 2,700 scheduled positions across all four runs, including placements past the sender's 45 s cutoff. This is why upload counts can be lower than position counts. Use [relative readings](pose-tracking.md#export-the-matched-poses) and leave unsampled times blank. `span_delta_ms` is the **largest increase** in reader time relative to sender time between two matched positions. Gap percentiles use nearest rank. `gt2T` means more than two periods at 60 Hz and `long_short` means above 25 ms followed by below 12.5 ms.
