# Does passing the same PNG8 through shared memory help?

**Shared PNG8 cut time in writes by about 90% in both orders. The iPad playback improvement did not repeat.** In the [first pair](#what-the-ipad-viewer-saw), the shared flight looked much smoother. In the [reverse pair](#shared-first-on-the-ipad), both looked jittery. Keep it available as a local optimization.

In a separate [private server test](#one-pane-in-both-orders) at the iPhone pane size, Rex server CPU fell from 13.21% to 10.69% of one core. Hubble and Rex together went from 52.93% to 49.66%, a **6.2%** saving. Both paths sustained 30 images/s with no gaps over 50 ms.

Keep [inline PNG8 on the phone](rust-field.md#viewing-from-a-phone). The standalone Rust command has an experimental `format=shm-png8` for comparing the handoff to the terminal. Automatic selection and the Lua launcher leave it out. We wanted either 10% combined CPU savings in both orders or a 95% cut in write time where writes limited the frame rate. Neither happened here.

## What the iPad viewer saw

On 22 December 2026 the viewer ran [two pairs](data/rex-ipad-handoff.csv) on an **iPad**. Each flight used 30 seconds of Filtered, seed 3, 30 Hz, scale 0.25, immediate placement and no pacing or adaptation. The pane stayed at 1600 × 2160, giving 333 × 450 images after the field’s grid limit. **Within each pair, all 898 camera positions and PNG8 source checksums matched**, with no extra images on either side. The reports contain no individual checksums to match across pairs.

### Inline first on the iPad

| In order | Inline PNG8 first | Shared PNG8 second |
| --- | ---: | ---: |
| Viewer report | Very choppy | Much smoother |
| Fresh images per second at sender | 30.00 | 30.00 |
| Gaps over 50 ms at sender | 0 | 3 |
| p95 interval error at sender | 5.88 ms | 1.01 ms |
| Hubble CPU, one core | 38.7% | 38.4% |
| Total time in writes | 2,315.2 ms | 150.5 ms |
| PTY upload bytes | 91,746,277 | 67,402 |
| Local shared bytes | 0 | 68,574,773 |
| Whole helper bytes out | 102,526,088 | 99,712,017 |
| Mean / peak Mb/s out | 26.46 / 43.05 | 25.74 / 35.56 |

**The local handoff changed much more than the traffic.** Elapsed write time per image fell from 2.58 to 0.17 ms, a 93.5% reduction. The 95th percentile of the absolute interval error against 33⅓ ms fell by 82.8%. Shared had the only three gaps over 50 ms. Counting late images alone would have favored the flight the viewer found choppy. A [60 Hz example](#can-a-viewer-see-uneven-motion-with-zero-late-frames) shows how smaller gaps could matter.

The Mac's Rex Tailscale helper sent 114.2 versus 111.0 kB per fresh image. The first two groups of ten network samples averaged 22.4 and 25.8 Mb/s in both flights. The third averaged 33.8 inline and 31.5 shared. There were no new successful data stream requests in the log window. The flight samples included 0.973 and 0.976 seconds past exit. Each following three-second interval had just 442 bytes out. The CSV keeps the printed precision and uses bytes for all `_in` and `_out` columns.

The first pair left the order in doubt. A [same-settings phone test](rendering-decisions.md#did-the-phone-control-change-color) had also found a perceived difference on the second flight.

A subsequent iPhone attempt stopped at the connected-app check before the first flight. The original message omitted the count. A later check saw two connected iOS apps and another saw one. There is no iPhone playback result from that attempt.

### Shared first on the iPad

**Both flights looked jittery.** The viewer thought it might be more noticeable near the beginning or middle of the flight. The report measures the sender over the whole flight. It cannot place those stutters in time.

| In order | Shared PNG8 first | Inline PNG8 second |
| --- | ---: | ---: |
| Fresh images per second at sender | 30.00 | 30.00 |
| Gaps below 16⅔ ms / over 50 ms | 2 / 2 | 1 / 1 |
| p95 / p99 interval error at sender | 3.01 / 6.11 ms | 6.55 / 11.02 ms |
| p95 wake interval error | 1.87 ms | 1.95 ms |
| p95 change in write time | 2.44 ms | 6.23 ms |
| p95 remaining interval error | 1.86 ms | 1.96 ms |
| Hubble CPU, one core | 38.2% | 39.5% |
| Total time in writes | 334.8 ms | 3,164.3 ms |
| Whole helper bytes out | 99,710,778 | 101,182,965 |
| Mean / peak Mb/s out | 25.73 / 35.45 | 26.11 / 36.49 |
| Mb/s out per ten samples | 22.4, 25.8, 31.5 | 22.4, 27.0, 31.4 |

Relative to inline, shared cut write time by **89.4%**, p95 interval error by **54.0%** and outbound bytes by **1.5%**. The timer woke with similar regularity. [Accounting for the change in write duration](#where-the-sender-lost-its-rhythm) brings the two p95 errors within 0.10 ms. The first pair predates this breakdown. Empty cells in the [run table](data/rex-ipad-handoff.csv) mean the counter was unavailable.

**Compare shared with itself.** The smoother and jitterier shared flights differed by only 1,239 bytes out of about 99.7 MB. All three ten-sample averages agreed to the printed precision. Yet total time in writes more than doubled and p95 sender error almost tripled, from 1.01 to 3.01 ms. Neither run waited for a shared object. The local upload and shared byte totals repeated exactly for each medium.

The highest outbound rates came in the last group of ten samples. That makes peak throughput alone a poor explanation for possible earlier jitter. Averages can hide bursts. The second pair had no new successful stream requests in the observed log window. Traffic accounting included about 0.98 seconds past each exit, followed by only 1,785 and 799 outbound bytes over three seconds. We have no iPad presentation or dismissal timestamps. The experiment cannot distinguish link variability, client buffering, display timing or the way the scene moves at 30 Hz.

**[The opening and middle looked smooth from memory](tablet-motion.md#what-the-viewer-saw).** The iPad viewer saw no jitter in either stretch at 30 or 60 Hz. This makes the scene's 30 Hz steps a less likely explanation. The browser also changed the presentation path. Keep 30 Hz and test the timing of live transfers separately.

## What moved

One 26-second flight sent **62,786,984 bytes of PNGs**. For `format=png8` Hubble writes them as Base64 in Kitty commands. The pseudo-terminal (PTY) carries 84,001,726 bytes of image uploads. For `format=shm-png8` the same PNGs go into local shared memory. Only 58,491 bytes of upload commands pass through the PTY. Each command has a name and a length. Placement, cleanup and probe commands are separate.

The 99.93% reduction applies to PTY upload bytes alone. Rex can forward the image to several viewers. The name works only on the same host in the same memory namespace. The server must still deliver image data to the phone. A quicker handoff could even let more images queue downstream.

## One pane in both orders

On 22 December 2026, a Mac with an M4 Max on AC power ran macOS 27.2.1 and Rex server `1.1.0-snapshot.3642`. A private server had no apps attached. The idle sample was 0.1% of a core. We ran the same release binary four times in one pane with unchanged dimensions. We checked the server identity, client list and pane around each run. We fixed the field to seed 3, Filtered, 30 Hz, scale 0.25, detail 2, normal speed and immediate placement. Adaptive timing and the byte cap were off. The animation clock started fresh each time.

| Order | Format | Hubble CPU | Rex CPU | Combined | Write time | p95 timing error | Longest gap |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | Inline | 39.56% | 13.28% | 52.84% | 1,352 ms | 6.14 ms | 46.90 ms |
| 2 | Shared | 39.20% | 10.97% | 50.18% | 414 ms | 3.12 ms | 43.51 ms |
| 3 | Shared | 38.73% | 10.42% | 49.14% | 248 ms | 2.77 ms | 46.48 ms |
| 4 | Inline | 39.88% | 13.14% | 53.02% | 1,430 ms | 5.53 ms | 46.96 ms |

Combined CPU fell **5.0%** in the first pair and **7.3%** in the reverse pair. The corresponding reductions in write time were **69.4%** and **82.6%**. Pooled, Rex alone saved 19.0% and Hubble saved 1.9%. Hubble spent about 9.6–9.7 ms of CPU per image painting and another 1.5 ms encoding on either path. Write CPU went from 0.536 to 0.105 ms per image. Only part of a long write consumes CPU.

All four flights placed 779 fresh images. All 779 source checksums agreed at matching camera times, with no jumps, resizes, expired ticks or waits for shared memory. These are sender timings. An unlink frees a slot for the next image. It cannot tell us when anyone saw the last one.

### Check the numbers

- In the [run table](data/rex-shared-png8.csv), divide the sum of `hubble_cpu_us` or `rex_cpu_us` by the sum of `window_us` and multiply by 100. The interval starts just before signaling the waiting runner and ends when it reports the child's exit. Hubble CPU comes from child resource usage. Rex CPU comes from the same server process at both ends. These totals include startup and cleanup. We kept the idle cost. `process_cpu_us` is Hubble's shorter in-flight trace counter.
- `write_us` includes publishing a shared object when applicable and sending the image commands. It measures elapsed time and can overlap work on the next image. The stage CPU counters measure thread time. Sum write times for each format to get 2.782 and 0.662 seconds across the two runs.
- The [image table](data/rex-shared-png8-poses.csv) uses A for inline and B for shared. Each time column records microseconds from that run's clock to a completed fresh batch. Blank means that run never sent the pose. Take successive differences within a column, skipping blanks. Timing error is the absolute difference from 1/30 second. Use the nearest rank for p95. Short gaps are below half a period and late gaps exceed 1.5 periods.
- We kept one [source CRC32](rex-profile.md#collect-another-trace) per pose after verifying agreement wherever the pose occurred. The PNG length comes from the shared object's unpadded byte count. For a one-digit image ID and a PNG of length N, the inline command uses `4 × ceil(N / 3)` Base64 bytes plus 31 bytes for the first command and 13 bytes for each additional chunk of up to 3,072 input bytes. We checked those lengths against the inline trace. Checksums and lengths alone cannot prove every viewer decoded the image.

## Where the sender lost its rhythm

**The timer woke regularly in both orders. The time spent writing varied more inline.** In the fourth run, the ticks for camera times 8.600, 8.633 and 8.667 seconds woke **33.346 and 33.317 ms** apart. The three writes took 1.101, 14.107 and 1.008 ms. Hubble finished the intervals **46.351 and 20.214 ms** apart. Neither crossed the 16⅔ or 50 ms thresholds, yet the first interval lasted more than twice as long as the second.

Each row uses the same 778 intervals from one of the four private Mac flights. Values are 95th percentiles in milliseconds. Error means absolute distance from 33⅓ ms. The write column measures the absolute change in duration between successive writes.

| Run | Wake error | Completion error | Write change | Remaining error |
| --- | ---: | ---: | ---: | ---: |
| 1 · Inline A1 | 1.767 | 6.141 | 5.992 | 1.762 |
| 2 · Shared B1 | 1.745 | 3.116 | 2.964 | 1.800 |
| 3 · Shared B2 | 1.785 | 2.769 | 1.900 | 1.779 |
| 4 · Inline A2 | 1.720 | 5.533 | 5.266 | 1.714 |

Join the [wake and write times](data/rex-shared-png8-writes.csv) to the [completion times](data/rex-shared-png8-poses.csv) by `pose_us`. Each `_write_us` here is the time for one tick. For remaining error, subtract each tick's write duration from its completion time, then take successive differences, subtract the target period and rank the absolute errors. **The percentiles cannot be subtracted from one another.** A slow write can compensate for a short wake interval. Earlier writes may already have affected later wakes.

This explains where much of the variation entered those four Mac sender traces. The [reverse iPad report](#shared-first-on-the-ipad) shows the same pattern of similar wake times and more variable inline writes. Which intervals reached the viewer remains unknown.

### Was the beginning less regular?

**In all four saved Mac server runs, p95 sender error was highest in the opening ten seconds.** We chose these windows after hearing about the iPad jitter. The Mac runs had no viewers, used a different pane and ended at 26 seconds. The two iPad reports cannot tell us when their long or short sender intervals occurred.

| Mac sender p95 error | 0–10 s | 10–20 s | 20–26 s |
| --- | ---: | ---: | ---: |
| Inline A1 | 6.82 ms | 5.35 ms | 6.69 ms |
| Shared B1 | 4.47 ms | 2.93 ms | 2.60 ms |
| Shared B2 | 3.23 ms | 2.14 ms | 2.86 ms |
| Inline A2 | 6.43 ms | 5.28 ms | 4.21 ms |

Take differences between consecutive [completion times](data/rex-shared-png8-poses.csv) in each `rex_*_us` column first, then group by the later time. That gives 298, 300 and 180 gaps. Use the same nearest-rank p95 error as above. Wake error stayed between 1.64 and 1.85 ms across the twelve windows. In both shared runs the average PNG grew from 71 to 97 kB while sender timing improved from the opening to the last window. Neither the viewer nor the network participated in these runs.

The [comparison script](../tests/phone_handoff.py) now prints the first image time and three windows for each flight, in both modes. Each line gives the number of fresh intervals, p95 error, counts below half a period and above 50 ms, the longest gap and when it ended. A gap ending exactly at ten seconds belongs to the middle window. The final window includes any overrun. These times start with Hubble’s clock. The network samples start before launch and follow their own clock.

### Can a viewer see uneven motion with zero late frames?

**Yes, even in a simple model.** Take those three images from Mac run A2. Relative to the first completion, they finished at 0, 46.351 and 66.565 ms. Imagine a display that refreshes exactly 60 times a second and shows the newest available image. Give every image the same travel time. At 30 images a second each image should last two refreshes.

| First refresh after image A arrives | Refresh 1 | 2 | 3 | 4 | 5 | Time on screen for A, then B |
| --- | --- | --- | --- | --- | --- | --- |
| 1 ms | A | A | A | B | C | 50.0 ms, 16.7 ms |
| 15 ms | A | A | B | B | C | 33.3 ms, 33.3 ms |

Both cases have identical images and sender intervals. Only the alignment of arrivals with the display clock changes. Neither sender interval exceeded 50 ms.

We checked all 778 intervals in each [Mac trace](data/rex-shared-png8-poses.csv). For each run, slide the first refresh over one full refresh period, keeping that offset fixed for the whole flight. Count the intervals that take one or three refreshes instead of two. The table shows the average over uniformly distributed start offsets and the range across offsets.

| Run | Mean share of uneven intervals | Fewest to most out of 778 |
| --- | ---: | ---: |
| Inline A1 | 9.49% | 0–355 |
| Shared B1 | 7.02% | 0–402 |
| Shared B2 | 6.21% | 0–407 |
| Inline A2 | 10.16% | 0–347 |

To reproduce the mean, take consecutive nonempty timestamps from a single `rex_*_us` column. For each gap of `d` microseconds, compute `min(1, abs(60 * d / 1_000_000 - 2))`. Average those values. The count can change only when a refresh crosses an arrival. For the range, try the distinct offsets `p = (60 * timestamp) % 1_000_000` and zero. At each fixed offset, assign each timestamp to `ceil((60 * timestamp - p) / 1_000_000)` and count successive differences other than two.

**Shared had the better average in both orders. Either transfer could look steadier in a single run.** This model has no network variation, decoding, queues or variable refresh. We chose 60 Hz to illustrate the timing. We have no iPad display timestamps. To test a difference that follows the order, repeat the same transfer twice before changing the renderer.

## Did the reader get what we sent?

A [Rust test](../rust/terminal/src/bin/hubble-hd/cost.rs) compared complete PNG files byte for byte across repeated uploads and two resizes. An independent [test terminal](../tests/terminal.py) read the PTY and opened the shared objects. It decoded all 896 inline and 898 shared PNGs in two 30-second runs. Every decoded image matched its sender checksum. All 896 common positions matched across the two runs. Inline skipped camera times 2.233 and 17.633 seconds. There were five sender gaps over 50 ms inline and one with shared memory. This reader does its own decoding and checking, so use the separate Rex measurements above for CPU.

A second check asked Rex itself for replies. The [Rex release notes](https://www.superlogical.com/rex/changelog#server-1.0.0) describe PNG size and file restrictions. [Kitty separates the image format from its transmission medium](https://sw.kovidgoyal.net/kitty/graphics-protocol/#the-transmission-medium). We tried `f=100` on the [largest saved image of each size](data/rex-png-acks.csv) with `t=d` and `t=s`. Each test used a fresh two-digit ID and `q=0`. Rex acknowledged all six uploads and placements with the expected IDs and unlinked every shared object. The full-color sample only tested protocol support.

| Saved image | Camera time | PNG bytes | Inline command bytes | Shared command bytes |
| --- | ---: | ---: | ---: | ---: |
| 260 × 441 indexed | 23.50 s | 78,295 | 104,753 | 76 |
| 297 × 505 indexed | 23.50 s | 99,187 | 132,700 | 76 |
| 759 × 444 full color | 26.00 s | 569,830 | 762,213 | 77 |

**The saved images and the timed flights are separate controls.** At 23.5 seconds, the saved 297 × 505 PNG had 99,187 bytes and the timed PNG had 99,188. At 12.5 seconds both used 85,600 bytes, yet the saved source checksum was `868368955` and all four timed runs gave `1620884830`. A [clock replay](#which-timestamp-recreates-the-image) explains how both can be correct.

A VT capture of the pane contained the text marker and no image commands for either path. That capture cannot establish what a graphical client received. The timed flights use quiet uploads (`q=2`). They require a successful indexed shared-memory query and its release before the first transfer. We also exercised refusal, a positive reply without release, a stalled reader, resize, input and hangup with the test terminal.

## Which timestamp recreates the image?

**Use the scheduled slot and the renderer’s period for exact image comparisons.** The [clock replay](../rust/terminal/src/bin/hubble-hd/field/tests.rs) reproduced all **779** timed source checksums. Repainting at the microsecond printed in the trace reproduced only **106**, even though just **0.0044%** of the pixels changed. A checksum can detect a one-pixel difference without saying how it looked.

The animation clock stores one 30 Hz period as 33,333,333 nanoseconds. At normal speed the camera starts at slot zero and advances by this period on each scheduled step. The CSV trace rounds the resulting camera time to the nearest microsecond. It remains useful for matching runs on the same grid. For an exact replay, recover the slot first and multiply it by the integer period. Preserve skipped slots. This recipe applies to these uncapped, fixed-rate flights.

| Time supplied to the painter | Frames matching all four timed runs | Pixels changed out of 116,838,315 | Most changed in one frame |
| --- | ---: | ---: | ---: |
| Slot × 33,333,333 ns | 779 | 0 | 0 |
| Printed `pose_us` | 106 | 5,150 | 32 |
| Slot ÷ 30 seconds | 223 | 3,050 | 28 |

At slot 375, sampling exactly at 12.5 seconds moves the camera clock forward by 125 ns. **One pixel** changed. At slot 705, advancing by 235 ns to 23.5 seconds changed **five pixels**. Both exact-quarter-second checksums matched the earlier exports. Changing only the sampling time was enough to reproduce the discrepancy. These differences provide no evidence for a visible pause or a sustained color shift.

We prepared the field synchronously once per slot, held its scene state fixed, and painted all three times using the same 256 distinct palette colors. We counted differing indices directly. Check `scheduled_crc32` in the [replay rows](data/rex-png8-clock.csv) against `png8_crc32` at each `pose_us` in the [timed images](data/rex-shared-png8-poses.csv) where `rex_a1_us` is populated. The other CRC columns give the results of repainting at the printed and ideal times. The two pixel columns compare those frames with the scheduled one.

To repeat on the same release profile without a terminal or viewer, run this from the project root.

```fish
cargo test --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd field::tests::compare_phone_clocks -- --ignored --exact --nocapture --test-threads=1
```

## Repeat the comparison

From the repository root, [build the release binary](rust-flight.md#try-it). The pane was 53 columns by 46 rows with 23 × 45 pixel cells, giving 1219 × 2070 pixels and a 297 × 505 image. To repeat just the decoding check without using a viewer, run the following.

```fish
set field scene=field mode=filtered seed=3 fps=30 scale=0.25 speed=1 detail=2 adaptive=0 mbps=0
set traces (mktemp -d)
for medium in png8 shm-png8
    python3 tests/terminal.py --rust --pane 53x46x23x45 --seconds 31.4 --check-trace --check-motion --expect-timer --save-trace "$traces/$medium.csv" -- $field format=$medium seconds=30
    python3 tests/flight_profile.py "$traces/$medium.csv" --check-poses 30 1 --gaps-above 50
end
```

For the server test, run `hubble-hd $field format=$medium seconds=26 --trace` with a separate stderr file for each run. Use the same private pane in the order `png8 shm-png8 shm-png8 png8`. Collect CPU counters outside the timed command as described above. Use a dedicated server without viewers for comparison with this table. A visible pane answers a different question.

### Next viewer check

To repeat the iPad measurement, keep the same orientation, pane and connected viewers if possible. Run this in the pane you are watching over the Mac's [Rex Tailscale connection](rex-traffic.md#measure-a-remote-flight). **Use an unmetered link in either mode.** Each iPad pair sent about 200 MB. Allow about 75 seconds.

```fish
python3 tests/phone_handoff.py --check
python3 tests/phone_handoff.py --reverse
```

The [comparison](../tests/phone_handoff.py) normally runs inline then shared for 30 seconds each. `--reverse` sends shared first. Both use the field, Filtered, 30 Hz, seed 3, scale 0.25, immediate placement and no cap. A key or click during a flight cancels the comparison. Use Ctrl-C during the pause. It saves no logs or traces.

`--check` counts apps using the Mac Rex server's [built-in Tailscale connection](rex-traffic.md#does-ssh-change-the-path) without starting a flight. One app is required for this traffic comparison. An app can count while showing a different pane. The local Mac app over a Unix socket is excluded. This check can't distinguish a peer connection from a relay.

**With several apps connected**, use the command below. It keeps the same flights, timing checks and image comparison. It skips the app count, network sampling and log reads. There is a three-second pause between flights. Keep track of which device you watched and whether other viewers joined or left.

```fish
python3 tests/phone_handoff.py --reverse --visual
```

**Note when any jitter begins, when it clears and how promptly the animation stops.** In traffic mode there are three extra network samples after each flight, even when the picture disappears immediately. Time the disappearance of the image separately from the report. Use [one flight with a longer tail](rex-traffic.md#does-traffic-continue-after-exit) if the animation continues into the second flight.

For a control, check whether two flights with identical settings look different. On an unmetered link, run the command below twice with the same pane and viewers. Let the first flight finish and wait three seconds after it clears before repeating it. This uses the iPad comparison's scale of 0.25. The earlier `placement.py --control` uses 0.21875.

```fish
./rust/target/release/hubble-hd scene=field seed=3 mode=filtered fps=30 scale=0.25 format=png8 seconds=30 --stats
```

This gives separate sender summaries. It does not compare source checksums or measure traffic.

**Read the two byte counts separately.** PTY upload bytes and shared bytes cover the local handoff. Helper bytes out per fresh image divide the whole helper's outgoing bytes by Hubble's fresh placements, including images a viewer might skip. The flight ends at the first sample after Hubble exits. The report shows the extra fraction of a second counted there and lists the following three samples separately. Compare idle and after traffic before attributing a difference to the flight.

The percentage compares shared to inline in either order. It requires the same helper and connected Tailscale app at the boundaries, no new successful stream request in the log window, stable pane dimensions with no resizes, one upload per fresh image and identical sequences of camera times and source checksums. Missing evidence, unequal sequences or a silent helper prevent a percentage. Other panes and traffic can still affect the result.

We checked the report offline using the six recorded traces above and synthetic network counters. Both pairs of 779 images recovered the programmed difference. The 896 and 898 image runs produced separate results. Replaying the shared-first 779-image pair and the unequal pair with `--visual` recovered the same image counts without checking Rex or reporting traffic.

We also ran `--reverse --visual` through a private test terminal at 1600 × 2160 with the release binary and no Rex connection. The reader decoded 899 shared and 898 inline images at 333 × 450. All 898 common camera positions matched and the report identified the extra shared image at 29.933 seconds. Both flights restored the terminal. A key after 21 images stopped the pair in separate short checks with each transfer first. These checks exercise the runner and image delivery to a simulated reader.
