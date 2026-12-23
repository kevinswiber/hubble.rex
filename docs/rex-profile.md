# Where does the time go in Rex?

**[The full Rust field and the original LuaJIT saver](rex-engines.md)** both averaged about 60 changes per second in the Mac window. The Rust saver used 54% less CPU, but the Rex server and app more than offset that saving. Combined CPU rose 17.7%. Rust started moving sooner and had fewer long gaps.

**For the full field at 60 Hz, start at 0.375 and detail 2.** To reduce CPU, [try scale 0.333](#does-a-smaller-frame-help-in-the-full-field). To reduce memory, [try detail 0](#does-lower-detail-help-in-the-mac-app). Both comparisons used a dedicated Mac pane. Neither established a consistent improvement in visible motion.

The [server CPU profile](rex-server-profile.md) traces most of the extra work to compression for the viewer. It also compares the same two savers on an unattached server.

## Does a smaller frame help in the full field?

**Yes, particularly during a close approach.** At 0.333, Hubble and Rex used **4.3% less combined CPU** over 45 seconds and **13.9% less** during the three seconds we picked from the [previous comparison](#did-motion-suffer-when-the-server-was-busiest). Both scales delivered 60 fresh images per second. Small stars and narrow dust lanes looked a little softer in the [unmarked stills](#how-much-of-the-image-changed).

| Run | Scale | Hubble CPU | Server CPU | App CPU | Combined | Combined at 25–28 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.375 | 26.57% | 48.97% | 39.32% | 114.86% | 150.14% |
| 2 | 0.333 | 25.31% | 45.33% | 40.21% | 110.85% | 130.78% |
| 3 | 0.333 | 24.86% | 45.29% | 38.62% | 108.77% | 128.10% |
| 4 | 0.375 | 27.07% | 49.37% | 38.20% | 114.64% | 150.55% |

One core is 100%. In the [run totals](data/rex-scale.csv), combined CPU fell from 114.75% to 109.81% on average. The relative saving was 3.5% in the first pair and 5.1% in reverse order. Hubble saved 1.74 percentage points of a core and the Rex server saved 3.86. The app used 0.65 points more. Its CPU rose slightly in both pairs. Mean peak memory for the saver barely changed, from 89.29 to 86.88 MiB.

![The combined CPU peak fell from 163.9% at second 26 to 152.4% at second 18. The lines come closest around the texture preparation peak.](rex-scale.svg)

**The busiest second moved.** At 0.375, the combined peak coincided with the server peak in second 26. At 0.333, CPU in that second fell 15.1%. But the earlier burst in second 18, when Hubble prepares two galaxies, now cost more than the close approach. Comparing each run's own peak gives a **7.0% reduction**. The server alone still peaked in second 26 every time.

From 25 up to 28 seconds, server CPU went from 70.63% to 56.60% and Hubble went from 43.45% to 35.77%. Those three seconds accounted for 0.629 of the 2.228 CPU seconds saved on average. In the [one-second measurements](data/rex-scale-cpu.csv), sum `sum_pct × span_us / 100000000` for seconds 25, 26 and 27 in each run, then compare the means. Repeat for all 45 seconds. The first ten seconds alone showed just a 2.8% reduction in combined CPU.

### What happened to the frame timing?

The Mac reader identified all 10,800 camera positions in the measured ranges, with no unreadable samples between them. Hubble never went over 25 ms between placements. Each scale had four gaps above 30 ms in the window readings. At 0.333 the 95th percentile improved in both orders, while the count above 25 ms rose by three in the first pair and fell by 42 in the second.

| Run | Scale | Sender max | Window p95 | Window max | Over 25 ms | Under 12.5 ms | Long then short |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.375 | 20.110 ms | 24.405 ms | 33.774 ms | 66 | 188 | 11 |
| 2 | 0.333 | 22.256 ms | 23.699 ms | 34.583 ms | 69 | 166 | 24 |
| 3 | 0.333 | 18.916 ms | 23.868 ms | 33.301 ms | 72 | 183 | 17 |
| 4 | 0.375 | 20.673 ms | 24.923 ms | 39.405 ms | 114 | 291 | 36 |

Of the 360 intervals per scale ending on poses 1,500 through 1,679, 11 exceeded 25 ms at 0.375 and 10 at 0.333. None exceeded 30 ms there. Across the full flights, the [largest increase in observed time relative to the sender](pose-tracking.md#read-the-comparison) stayed below 26 ms. Window sampling can introduce variation and cannot establish physical display timing.

**Did the window show the same image for 25 ms?** Of the 321 intervals longer than 25 ms, 120 had no intermediate sample, 162 had one extra reading of the earlier pose and 39 had two. The [longest span between readings of the same pose](pose-tracking.md#how-long-did-one-pose-repeat) in those intervals was 18.942 ms. None establishes a 25 ms hold. In 42 intervals the earlier pose did span more time than Hubble took to send the next one. As in the [first Mac observation](pose-tracking.md#what-reached-the-mac-window), a fixed delivery delay alone can't explain those samples if their timestamps are exact.

**Would the rate controller have responded?** Keeping these timings, it would have stayed at 60 Hz. The [sender](../rust/terminal/src/bin/hubble-hd/present.rs) checks the longer of painting plus encoding and the overlapping transfer. After each first placement there were 2,699 consecutive updates with no skipped ticks or shared memory waits. Only one sample reached the 16.67 ms budget. Run 1, pose 1,580 took 20.011 ms to prepare. The image arrived during the short wait allowed for shared memory. The gap was 20.110 ms at the sender and 9.300 ms at the reader. The [controller](../rust/terminal/src/cadence.rs) needs sustained pressure over two windows. It can't see the extra CPU that Rex uses downstream. We ran with adaptation off.

### How much of the image changed?

The [nine unmarked pairs](data/field-desktop.csv) use the same fully prepared galaxies, with a second pair one 60 Hz step later at each position. Bilinear enlargement to the same pane models how the two sizes might look. The real viewer can scale differently. All nine reference images matched the earlier [detail 2 checksums](data/field-poses.csv) in the `final2` rows.

At 25 seconds, the largest difference among these samples, 2.74% of red, green and blue values differed by more than eight levels out of 255. The root mean square difference was 3.20 levels. At six seconds the corresponding values were 1.77% and 2.56 levels. Check the thin dust lanes and small points of light around the spiral before trading resolution for CPU.

The smaller raster also changed less between adjacent frames at all nine positions. At 25 seconds, root mean square change fell from 4.585 to 4.123 levels. Less fine detail can reduce this number. It doesn't establish less jitter. `rms_step_difference` compares the signed changes in corresponding channels, so two stars brightening and fading in opposite directions still register a difference.

### Repeat the desktop scale comparison

On 21 December 2026 we used the [Mac detail procedure](#reproduce-the-mac-detail-comparison) with the same host, Rex versions, release executable and 2916 × 1705 pane. We kept detail 2, seed 3, normal speed, Filtered, 60 Hz and shared RGB. The frames went from 759 × 444 to 674 × 394, reducing local shared memory from 1,010,988 to 796,668 bytes per image. That 21.2% reduction gives no measure of client or network traffic.

Run scales 0.375, 0.333, 0.333, 0.375 with the same warm-up before each. In these runs the CPU samples began 13–20 ms after launch. The observer used 4.1–4.2% of a core, excluded from the totals. The [matched data](data/rex-scale-poses.csv) cover poses 0 through 2,699. Each row adds the original trace tick and per-update differences of the cumulative paint, encode, write and paint wait counters to the [pose export](pose-tracking.md#export-the-matched-poses). For the pressure check, skip pose 0 and compare `max(paint_us + encode_us, write_us)` to the period.

For the [separate image check](../rust/terminal/src/bin/hubble-hd/field/tests.rs), run from the repository root. The optional directory receives 18 PNGs at the original resolutions. The numbers in their names are image width and camera time.

```fish
set frames (mktemp -d)
env HUBBLE_PROFILE_FRAMES="$frames" cargo test --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd field::tests::compare_desktop_scales -- --exact --ignored --nocapture
echo "$frames"
```

## Earlier fly-through measurements

Switching the Rust fly-through from PNG to shared RGB [saved 17% across Hubble and Rex](#same-pane-both-orders). Even with that saving, the Rust flight used **9.7% more total CPU** than the [original LuaJIT saver](#original-luajit-and-rust-in-the-mac-app). Most of the extra work showed up in the Rex server. In a separate foreground comparison [scale 0.333 saved 7.4%](#fewer-pixels-at-60-hz) over 0.375.

Those Mac app comparisons used the earlier Filtered renderer. The [updated flight](#checking-the-new-camera-clock) eliminated two sources of uneven motion in Hubble. In a [new Mac app comparison](rex-traffic.md), shared RGB used 17.8% less combined CPU while inline PNG saved 5.1% of the bytes Rex delivered to the app. Repeated window checks [coincided with most of the longest gaps](rex-traffic.md#a-measurement-that-can-introduce-jitter).

The controlled comparisons ran on an M4 Max, macOS 27.2.1, Rust 1.100.0, Rex server 1.1.0-snapshot.3518 and Mac app 1.0.2-snapshot.2468. Each trial ran once in the order shown within each group. We used release builds, normal speed, seed 3, a 24.3-second run and no upload limit unless otherwise noted. CPU includes user and kernel work, with 100% equal to one core. The figures exclude the window compositor and GPU. We did not measure power or network traffic.

## Does lower detail help in the Mac app?

**Yes for memory.** Lowering `detail` changes the textures Hubble prepares for approaching galaxies. Both settings still handed Rex a 759 × 444 RGB image every frame. In the same foreground pane, the mean of the two saver peaks fell from 87.27 to 49.68 MiB. That saved 37.59 MiB. Compare the small stars and dust in the [offline images](rust-field.md#how-much-memory-can-detail-save) before choosing a setting.

| Run | Detail | Hubble CPU | Server CPU | App CPU | Combined | Hubble peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2 | 26.60% | 48.43% | 38.76% | 113.79% | 87.83 MiB |
| 2 | 0 | 23.75% | 49.23% | 40.31% | 113.29% | 49.05 MiB |
| 3 | 0 | 24.22% | 49.94% | 39.29% | 113.45% | 50.31 MiB |
| 4 | 2 | 27.02% | 49.69% | 40.13% | 116.84% | 86.70 MiB |

**Less CPU in Hubble, a small change overall.** Hubble used 26.81% of one core at detail 2 and 23.99% at detail 0, a 10.5% reduction. The two Rex processes together accounted for 77% of the total at detail 2. The three-process sum went from 115.31% to 113.37%. Detail 0 saved 0.50 percentage points in the first pair and 3.39 in the second. Two pairs give a direction here, with considerable variation in the size of that saving.

![Per-second CPU curves for both detail levels. In second 18 Hubble uses 75.9% of a core at detail 2 and 42.3% at detail 0. In second 26 the Rex server uses about 76% at either setting.](rex-detail.svg)

**Where did the saving come from?** The [offline flights](data/field-poses.csv) labeled `final2` and `final0` each prepared eight large textures in six one-second intervals starting at 0, 8, 18, 29, 37 and 44 seconds. In the live comparison, those six intervals accounted for 1.117 of the 1.269 CPU seconds Hubble saved on average. To reproduce that 88% estimate, sum `saver_pct × span_us / 100000000` over the [one-second samples](data/rex-detail-cpu.csv) in each run, then take the difference between the two means. Repeat for just the six intervals. The offline times come from a separate quarter-second camera grid. This grouping can locate bursts but can't time individual background jobs.

The **Rex server peaked in second 26 in all four runs**, eight seconds after Hubble's own peak. Each image occupied 1,010,988 bytes in shared memory, including through that peak. Server CPU ranged from 75.4% to 78.0% of one core during that second. The [earlier fixed pass](rex-traffic.md#from-the-saver-to-the-mac-app) shows why server-to-app traffic is worth measuring separately. This comparison didn't measure that stream or establish the cause of the peak.

### Did detail change motion?

**No consistent improvement.** Hubble placed all 2,700 camera positions at both settings in both orders. The Mac window reader identified 10,799 of the 10,800 sent images within the common endpoints. The sender's longest gap was 22.122 ms. The observer saw 342 intervals above 25 ms. Every one ended on the next camera position.

| Run | Detail | Sender p95 | Window p95 | Window max | Over 25 ms | Under 12.5 ms | Long then short |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2 | 17.462 ms | 24.726 ms | 27.777 ms | 85 | 261 | 14 |
| 2 | 0 | 18.481 ms | 22.992 ms | 28.937 ms | 57 | 160 | 11 |
| 3 | 0 | 18.141 ms | 25.012 ms | 34.792 ms | 141 | 409 | 41 |
| 4 | 2 | 18.593 ms | 19.447 ms | 27.803 ms | 59 | 157 | 8 |

**The threshold matters.** Of the 342 long intervals, 278 lasted at most 26 ms. Only two exceeded 30 ms and one exceeded two 60 Hz periods. In run 3, the window went 34.792 ms between first readings of 157 and 158. Hubble sent them 17.138 ms apart. The only unobserved image, pose 1,523 in that same flight, fell between first readings just 20.047 ms apart. Counting only long gaps would have missed it.

**Did the window fall further behind over time?** The [largest increase over any stretch](pose-tracking.md#read-the-comparison) was 21.874, 25.139, 23.869 and 26.616 ms in run order. In the last flight, Hubble took 26.984 seconds from pose 10 to 1,629 and the observer took 27.011 seconds. That rules out a buildup like the one in the [slow phone recording](pose-tracking.md#what-reached-the-iphone-recording) between the measured endpoints. A constant delay would be invisible to this test.

Of 327 distinct poses ending a long interval, 312 did so once, 15 twice and none in all four runs. Even the two adjacent flights at detail 0 had 57 and 141 long intervals, with only three ending at the same position. This gives little reason to optimize a particular galaxy for jitter. Capture timing can contribute to this variation. The reader can't say which changes appeared on the physical display.

### Did motion suffer when the server was busiest?

**Long gaps didn't cluster at the server peak.** The [Rex server](data/rex-detail-cpu.csv) had the same three busiest seconds in each flight, in descending order 26, 27 and 25. The earlier [offline field measurements](data/field-poses.csv) ranked those seconds in the same order for drawing galaxies, passing stars and gas. The [phone PNG8 study](rex-traffic.md#where-the-phone-images-get-larger) also had its largest mean upload in second 26 at both scales. These tests used different image sizes and transfers. The common peak helps us pick a demanding scene but doesn't tell us which operations cost Rex CPU.

| Seed 3 camera time | Window intervals | Over 25 ms | Share | Longest |
| --- | ---: | ---: | ---: | ---: |
| 25 to just before 28 s | 719 | 15 | 2.09% | 27.458 ms |
| Rest of the four flights | 10,076 | 327 | 3.25% | 34.792 ms |

The one unobserved pose fell inside those three seconds. The counts describe the spacing of readable samples. Shifting both boundaries by six poses in either direction gives 15 or 16 long gaps. Use seconds 25–28 to test CPU and throughput under load. Check motion over the whole flight.

To reproduce the comparison, group the offline `final2` and `final0` rows by whole camera second. Average `galaxies_ns + passage_ns` over the four positions in each second, independently for each detail level. Use the same grouping for [upload bytes](data/phone-scale.csv). In each run of the [Mac data](data/rex-detail-poses.csv), exclude blank observations, then assign each interval to the camera time of its closing pose. Poses 1,500 through 1,679 make up the three-second window. CPU sampling began 6–22 ms after launch, so the alignment with camera time is approximate.

### Reproduce the Mac detail comparison

On 21 December 2026 a Mac with an M4 Max, macOS 27.2.1, AC power and a 120 Hz display ran Rex server `1.1.0-snapshot.3642` and Mac app `1.0.2-snapshot.2489`. We used the release renderer from `9011bd2` and the [window reader](pose-tracking.md#observe-a-dedicated-mac-window) at `80e3f78`. The pane stayed at 108 × 31 cells or 2916 × 1705 pixels.

1. Use one dedicated foreground pane. Check that the Mac owns it, is its only size requester and has no other window covering it before and after each flight. The reader watches for loss of focus during the run. Keep [window queries outside the timing interval](rex-traffic.md#a-measurement-that-can-introduce-jitter).
2. In order 2, 0, 0, 2, start a fresh warm-up at the same detail before every measurement. Launch Hubble after the observer signals readiness. Use 3.3 seconds of observation with a 3.9-second timer for each warm-up. Then observe a fresh process for 45.3 seconds with a 45.9-second timer. The extra time keeps the final observed images inside the flight. The marks change pixels, so use separate unmarked stills for judging quality.
3. Sample cumulative user plus kernel CPU with `proc_pid_rusage` for each process every 100 ms over 45 seconds, checking process start times. The first samples were 6–22 ms after launch. Divide the difference by actual elapsed time. One core is 100%. The [run totals](data/rex-detail.csv) cover whole processes, including unrelated work. The combined column excludes the observer (4.1–4.3%), WindowServer and GPU. We didn't subtract idle CPU. Saver peak RSS comes from `wait4` across the full timed child.
4. Match each [sender trace to its observations](pose-tracking.md#export-the-matched-poses). Use the same first 45 seconds of camera motion, poses 0 through 2,699, in each flight. Take successive differences of `sender_us` and separately of nonblank `first_us` in the [matched readings](data/rex-detail-poses.csv). Each clock starts at its own first match. Use nearest-rank p95. Count a long-then-short pair when a gap over 25 ms is followed immediately by one under 12.5 ms. No unreadable samples occurred between these endpoints.

Run each timed flight in the dedicated pane with a fresh output file. This example uses detail 2.

```fish
set trace (mktemp)
./rust/target/release/hubble-hd --trace scene=field mode=filtered format=shm fps=60 seed=3 scale=0.375 speed=1 mbps=0 adaptive=0 --mark-poses detail=2 seconds=45.9 2>$trace
```

## An iPhone viewing the full field

**Start this phone at 30 Hz and 0.25 scale.** On 21 December 2026 the viewer reported frequent pauses, a flash and a catch-up at the default rate. Lowering both the rate and the scale left a few short stalls. We initially recommended keeping 60 Hz because Hubble reported just one gap over 25 ms. The viewing report and the Rex log changed that recommendation.

In [two later one-minute observations](rex-traffic.md#one-minute-on-an-iphone), `format=png8` looked smoother and cut outbound traffic by 70.9% compared with automatic shared RGB. It also used more saver CPU and lost color in bright galaxies. After we [updated the palette](rex-traffic.md#keeping-color-in-bright-galaxies) and extended [early repaint](#can-we-avoid-a-held-pose-on-resize) to inline images, the [phone follow-up](#iphone-follow-up-with-png8) had a few small stutters.

| [Rust field](rust-field.md), seed 3 | 60 Hz · 0.375 | 30 Hz · 0.25 |
| --- | ---: | ---: |
| Initial pane, pixels | 1219 × 2385 | 1219 × 2205 |
| Duration | 124.146 s | 92.524 s |
| Size changes | 2 | 2 |
| Hubble CPU, one core | 48.05% | 19.64% |
| Shared RGB per second on the Mac | 59.86 MB | 13.42 MB |
| Completed updates per second | 59.97 | 30.00 |
| Longest gap between updates | 83.717 ms | 45.237 ms |
| Longest gap between new images | Unavailable | 66.088 ms |

These are the first two manual observations. The second used a newer binary with more counters. Duration, starting height and the part of the flight visited differed. Both used `format=shm`. The **77.6% drop in raw bytes per second** is `1 - (1241713920 / 92.524) / (7431176868 / 124.146)`. Rex still had to send images to the phone. Neither run measured network traffic or iOS presentation time.

**What the server saw.** In the time window matching the first run, Rex logged 14 successful `data.connect` requests from one Tailscale iPhone for the same block in 107 seconds. The 13 intervals were 8, 7, 7, 8, 7, 6, 9, 10, 9, 8, 11, 8 and 9 seconds. The median was 8 seconds. The same phone's `/api/data` streams ended shortly before the requests while its control connection stayed open. Those end records lack a block ID. The pattern fits repeated interruptions but cannot identify who closed a stream, why, or the exact time of any flash. We saw no similar burst around the second run. These are approximate matches by time, without a shared start marker.

```fish
./rust/target/release/hubble-hd scene=field seed=3 --stats
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.25 --stats
```

<details>
<summary>Sender reports in order, wrapped for readability</summary>

```text
ticks=7449 batches=7443 uploads=7441 upload_bytes=654593 edits=0 skies=7441 spirals=7441 shared_bytes=7431176868
paint_waits=2 paint_arrivals=2 rate_changes=0 skipped_ticks=0
paint_ms=54113.7 encode_ms=362.4 write_ms=864.9 max_write_ms=0.4
elapsed_ms=124146.0 saver_cpu_pct=48.05 first_batch_tick=3 first_batch_ms=36.3
sender_hz=59.97 sender_max_ms=83.717 sender_gt25=1
pane_px=1219x2385 resizes=2 limit_reached=0 seed=3 format=shm

ticks=2776 batches=2775 uploads=2773 upload_bytes=241251 edits=0 skies=2773 spirals=2773 shared_bytes=1241713920
paint_waits=0 paint_arrivals=0 rate_changes=0 skipped_ticks=0
paint_ms=14560.3 encode_ms=147.7 write_ms=357.0 max_write_ms=10.0
elapsed_ms=92524.0 saver_cpu_pct=19.64 first_batch_tick=2 first_batch_ms=33.7
sender_hz=30.00 sender_max_ms=45.237 sender_gt25=2773 gap_end_ms=57945.779
gap_empty_ticks=0 gap_expired=0 gap_resizes=0 gap_shm_waits=0 expired_ticks=0 shm_waits=0
fresh_hz=29.98 fresh_max_ms=66.088 fresh_gt25=2771 fresh_resize_gt25=2
pane_px=1219x2205 resizes=2 limit_reached=0 seed=3 format=shm
```

</details>

- **Count the images.** The first batch finished at 36.3 ms on tick 3. Of 7,449 ticks, two preceded the first batch and four more sent nothing. Of 7,443 completed batches, 7,441 placed a new composite and two repositioned the existing image. In Filtered mode only a change in cell dimensions can trigger that extra placement. New composites averaged 59.94/s over the entire 124.146 s including startup and cleanup.
- **Account for the clock.** The first tick is due immediately. At 60 Hz, even a run with no setup would need 124.150 s to reach slot 7,450. Only 7,449 slots fit and the program visited all of them. The four empty ticks fit the length of the pause. This report cannot locate them or either resize within the run. `skipped_ticks=0` refers to the optional rate controller.
- **Separate the work.** Mean elapsed paint time was 7.27 ms per composite. Both brief waits for the painter returned an image. The longest upload write took 0.4 ms. That excludes the wait for the previous shared image to be released and the final placement flush. The 7.43 GB of shared RGB went from Hubble to the local terminal reader. The [server-to-viewer connection](rex-traffic.md#measure-a-remote-flight) needs a separate measurement.

**What changed at 30 Hz.** From tick 2 through 2,776 every tick completed a batch. The clock missed no scheduled slots and the local shared reader held up no ticks. Two batches only resized the existing picture. The longest fresh gap (66.088 ms) exceeded every batch interval (maximum 45.237 ms), so it necessarily included a resize placement. This accounts for a hold at the sender. It cannot explain which pauses the viewer saw.

At 30 Hz a regular interval already takes 33.3 ms. The 2,773 intervals over 25 ms are a poor indicator of hitches. The updated [exit summary](rust-flight.md#read-the-exit-summary) counts gaps over 1.5 requested periods. None of the second run's batch intervals exceeded 50 ms. At least one interval between new images did.

### Did 0.1875 help the phone?

**Keep 0.25 for now.** The viewer described the third run as mostly smooth with sub-second stalls that sometimes became more frequent over time. The same 30 Hz target and initial pane at 0.1875 sent 7.54 MB/s of local shared RGB, another 43.8% reduction. Hubble used 26.10% of a core, up from 19.64%. This was a longer trip through the field. The difference does not isolate the cost of changing scale. The smaller image loses detail without a clear gain in playback.

Of 3,275 gaps between new images, three exceeded 50 ms. Two spanned resizes. The longest ended 169 ms into the flight and lasted 66.663 ms. The only batch gap above 50 ms ended at 7.92 seconds and lasted 50.369 ms. The log showed no repeat iPhone stream requests around this run. Neither the late sender intervals nor the earlier pattern of stream requests accounts for a growing series of visible pauses. A sender at 30 Hz can still feed a queue faster than a receiver drains it. Test that hypothesis with [traffic over time](rex-traffic.md#measure-a-remote-flight) and viewer observations.

<details>
<summary>Third phone run, 30 Hz at 0.1875</summary>

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.1875 --stats
```

```text
ticks=3279 batches=3278 uploads=3276 upload_bytes=285012 edits=0 skies=3276 spirals=3276 shared_bytes=823846464
paint_waits=0 paint_arrivals=0 rate_changes=0 skipped_ticks=0
paint_ms=25176.3 encode_ms=249.8 write_ms=913.0 max_write_ms=16.2 elapsed_ms=109285.2 saver_cpu_pct=26.10
first_batch_tick=2 first_batch_ms=35.8 sender_hz=30.00 sender_max_ms=50.369 sender_gt25=3271 target_fps=30 sender_late=1
gap_end_ms=7920.283 gap_empty_ticks=0 gap_expired=0 gap_resizes=0 gap_shm_waits=0 expired_ticks=0 shm_waits=0
fresh_hz=29.98 fresh_max_ms=66.663 fresh_gt25=3269 fresh_resize_gt25=2 fresh_late=3 fresh_resize_late=2
fresh_gap_end_ms=169.319 fresh_gap_resizes=1 pane_px=1219x2205 resizes=2 limit_reached=0 seed=3 format=shm
```

</details>

### Smaller images at the same rate

We held the pane at 1219 × 2385, ran the same seed for 20 seconds per setting and forced inline PNG to count actual encoded bytes at the terminal input. The installed Rex CLI advertises `block stream` but returned “not implemented” in a private test session. These measurements use a simulated terminal, without Rex compression or a network. They do not predict phone throughput.

| Target · scale | Raster | Batches | Hubble CPU | PNG commands | Average | Longest batch gap |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 60 Hz · 0.375 | 415 × 812 | 1,172 | 83.25% | 752.06 MB | 37.60 MB/s | 35.672 ms |
| 30 Hz · 0.25 | 277 × 542 | 598 | 48.18% | 197.20 MB | 9.86 MB/s | 46.347 ms |
| 30 Hz · 0.1875 | 207 × 406 | 598 | 45.23% | 123.13 MB | 6.16 MB/s | 50.330 ms |

The smaller 30 Hz raster carried **44.0% fewer RGB pixels** and saved **37.6% of encoded bytes** for the same number of poses. The change in CPU was smaller. One gap exceeded 50 ms at 0.1875 and none did at 0.25. These single trials support trying a smaller image when the connection struggles. They cannot establish smoother playback. Keep 0.25 as the phone reference and compare [what reaches the remote viewer](rex-traffic.md#measure-a-remote-flight).

```fish
set run python3 tests/terminal.py --rust --timing-only --expect-timer --seconds 23 --pane 53x53x23x45
set field scene=field seed=3 format=png seconds=20
$run $field fps=60 scale=0.375
$run $field fps=30 scale=0.25
$run $field fps=30 scale=0.1875
```

The first two trials used the release binary from `e6df858`. The third added the lower field scale and rate-relative counters. Painting and PNG encoding were unchanged. Before timing, check payloads with `--stats --check-motion` in place of `--timing-only` and a shorter timer.

### How to tell the pauses apart

The [updated summary](rust-flight.md#read-the-exit-summary) distinguishes completed batches from fresh images. We checked three cases in a simulated terminal with the release build from `e6df858`. The first two started at the original pixel size with synthetic cell dimensions. The numbers illustrate the counters and will vary with scheduling.

| What changed | Longest batch interval | Longest fresh interval | What the sender observed |
| --- | ---: | ---: | --- |
| Resize after the first frame | 18.378 ms | 31.629 ms | 73 batches placed 72 new images. The only long fresh interval spanned the resize. |
| Hold the second shared image for 90 ms | 131.825 ms | 131.825 ms | Seven empty ticks, six of them waiting for release. No resize or expired slots. |
| Read inline PNG at about 6 Mbit/s | 163.746 ms | 163.746 ms | A 163.7 ms maximum write. The clock reported eight expired slots in the longest interval and no shared image waits. |

```fish
set trial python3 tests/terminal.py --rust --stats --check-motion
set flight scene=field seed=3
$trial --seconds 1.6 --pane 53x53x23x45 --resize 47x47 $flight
$trial --seconds 1.45 --pane 53x53x23x45 --shm-reader delay $flight
$trial --seconds 1.7 --pane 128x36x8x16 --read-mbps 6 $flight format=png
```

These checks show distinct patterns. They cannot identify the cause of the earlier iPhone pause. A shared memory wait tells us only that the local reader had yet to release the image at a tick. It gives no information about when a remote app displayed it.

### Can we avoid a held pose on resize?

Yes, when the input event arrives early enough. A normal Filtered transfer has already sent the next pose to the painter. Previously Hubble waited for the next tick to discover that the resulting image had the old dimensions. It stretched the last visible image for that tick and started a replacement.

The clock now reports the resize while waiting for the next tick. For a fixed-rate Filtered transfer without a byte limit, Hubble can take the unpublished image, keep its requested pose and image ID, and ask the worker to paint for the new size. It waits for at most half the remaining interval or 5 ms, whichever is shorter. The old buffer never gets a shared memory name or goes to the terminal. Late changes and a busy painter still use the existing resize path. The clock handles input and time. The decision to repaint stays in Hubble.

| Synthetic 30 Hz pane change | New images / batches | Longest fresh gap | Late gaps spanning a resize |
| --- | ---: | ---: | ---: |
| 2385 → 2205 high at 0.1875, before | 34 / 35 | 66.658 ms | 1 |
| Same change, early repaint | 31 / 31 | 35.447 ms | 0 |
| 2205 → 2385 high at 0.25, early repaint | 38 / 38 | 34.956 ms | 0 |
| Same reverse change with a delayed reader | 35 / 35 | 133.334 ms | 0 |

Each short run used a 1219-pixel width and one resize after the first frame. Both heights came from phone reports. The order of changes on the actual phone is unknown. The reader checked the dimensions of a new image at the new size. A separate 40-tick trace passed the camera clock checks. The slow reader still produced a late gap. Early repaint can reduce resize holds without resolving other delivery delays. The counts depend on startup and the time of dismissal.

These tests used shared RGB. In the [first PNG8 phone run](rex-traffic.md#one-minute-on-an-iphone), both new-image intervals above 50 ms spanned a resize. We extended early repaint to inline images after that run. A simulated 2205 → 2385 change with PNG8 at 0.25 placed 31 new images in 31 batches with a longest interval of 36.038 ms. Another run checked 41 trace ticks against terminal output. A resize during the upload exercised cancellation separately. These short checks cover Hubble's response. Phone presentation timing remains unknown.

```fish
set test python3 tests/terminal.py --rust --check-motion
set flight scene=field seed=3 fps=30
$test --stats --seconds 1.45 --pane 53x53x23x45 --resize 53x49 $flight scale=0.1875
$test --stats --seconds 1.52 --pane 53x49x23x45 --resize 53x53 $flight scale=0.25
$test --check-trace --seconds 1.52 --pane 53x49x23x45 --resize 53x53 $flight scale=0.25
$test --stats --seconds 1.55 --pane 53x49x23x45 --resize 53x53 $flight scale=0.25 format=png8
```

### iPhone follow-up with PNG8

**Keep 30 Hz, 0.25 scale and PNG8 as the phone reference.** The viewer reported a few small stutters and was otherwise happy with the flight. They did not report separately on shading in the bright galaxies. The command used the same worktree path after the palette and resize changes. This version of `--stats` identified the transfer format but did not identify the palette.

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.25 format=png8 --stats
```

Over 106.704 seconds Hubble flushed 3,200 batches at 29.99 Hz. **Every batch placed a new composite.** Both resizes fell in intervals between 25 and 50 ms. In the [first PNG8 phone observation](rex-traffic.md#one-minute-on-an-iphone), two placements reused the previous image and both gaps above 50 ms spanned resizes. The timing of the resizes was uncontrolled. We cannot attribute the difference to early repaint alone.

- **Two of 3,199 intervals exceeded 50 ms** (0.063%). Neither included a resize. The longest went from 38.536 to 38.603 seconds after startup. Its 66.945 ms duration exceeded two frame periods. The endpoints were consecutive ticks with no expired slots, so the next update was already due when the flush finished.
- **One tick after startup had no batch.** Subtract the single startup tick and 3,200 batches from 3,202 ticks. The empty tick was outside the longest interval. It could have occurred during dismissal. The report cannot locate it or match either interval to a visible stutter.
- **The largest image write took 35.0 ms**, against a mean of 2.43 ms. The maximum could have fallen elsewhere. We added [timings for the closing tick, its upload and the next batch](rust-flight.md#read-the-exit-summary) after this run to distinguish those cases.
- **Hubble used 39.58% of one core** on the host. The 351,740,213 bytes of inline Kitty uploads averaged 26.37 Mbit/s to the local terminal. This run had no Tailscale counter or iOS presentation timestamps. Keep the earlier network result with its own palette, duration and scene coverage.

<details>
<summary>Sender report from the 106.7-second phone run</summary>

```text
ticks=3202 batches=3200 uploads=3200 upload_bytes=351740213 edits=0 skies=3200 spirals=3200 shared_bytes=0
paint_waits=1 paint_arrivals=1 rate_changes=0 skipped_ticks=0 paint_ms=34970.4 encode_ms=3524.8
write_ms=7766.3 max_write_ms=35.0 elapsed_ms=106704.3 saver_cpu_pct=39.58 first_batch_tick=2 first_batch_ms=35.2
sender_hz=29.99 sender_max_ms=66.945 sender_gt25=3166 target_fps=30 sender_late=2 gap_end_ms=38603.120
gap_empty_ticks=0 gap_expired=0 gap_resizes=0 gap_shm_waits=0 expired_ticks=0 shm_waits=0
fresh_hz=29.99 fresh_max_ms=66.945 fresh_gt25=3166 fresh_resize_gt25=2 fresh_late=2 fresh_resize_late=0
fresh_gap_end_ms=38603.120 fresh_gap_resizes=0 pane_px=1219x2205 resizes=2 limit_reached=0 seed=3 format=png8
```

</details>

### Ninety seconds at the phone settings

**The Mac sustained 29.94 fresh images per second with occasional gaps.** After [both scales looked smooth on the iPhone](rendering-decisions.md#which-scale-should-we-use-on-the-phone), we ran the sharper one for 90 seconds in the [test terminal](../tests/terminal.py). This isolates the sender and local reader. There was no Rex, network or phone in this run.

On 21 December 2026 an M4 Max on AC power running macOS 27.2.1 used the release binary from `9011bd2` and test terminal at `10d9af4`. A 1.6-second check came first. The 1219 × 2070 pane stayed fixed. Each new image was a 297 × 505 PNG8. The reader decoded all 2,693 placements and matched their checksums in order. The first 30 seconds also matched the [earlier 0.25 run](rex-traffic.md#what-does-the-sharper-scale-cost-in-motion) at all 895 shared camera positions.

| Sender time | Fresh images | Mean kB per image | p95 error | Gaps over 50 ms | Longest gap | Skipped positions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0–30 s | 898 | 109.96 | 6.870 ms | 1 | 52.732 ms | 0 |
| 30–60 s | 897 | 121.87 | 8.752 ms | 6 | 77.375 ms | 3 |
| 60–90 s | 898 | 100.81 | 11.869 ms | 6 | 78.291 ms | 2 |
| Whole flight | 2,693 | 110.87 | 9.400 ms | 13 | 78.291 ms | 5 |

The [window totals](data/phone-sustained.csv) assign each interval and camera step to the time the second image finished, including the two intervals crossing boundaries. This keeps all 2,692 intervals. The usual `--window` summary requires both ends inside. At 30 Hz, p95 error measures absolute deviation from 33⅓ ms. Hubble sent 298.58 MB of Kitty uploads with no expired deadlines. The first image arrived on tick 3. Five more ticks ran without a new image.

**Most of the CPU went to painting.** Hubble used 39.04% of one core. Painting took 28.48 percentage points, encoding 4.90 and writing 1.98. The remaining 3.68 points include other work such as scheduling and placements. The encoder timing includes checksum collection. Painting accounts for about 73% of saver CPU, so it merits attention when reducing compute cost. The longest interval shows why saving painter CPU alone may do little for a pause.

**The final third had the smallest uploads and the largest timing errors.** The [13 late intervals](data/phone-sustained-gaps.csv) illustrate why a change in byte rate alone is a poor guide to when the sender needs help.

- At 63.348 s, 31.265 ms passed before the closing tick. The tick took 47.026 ms, including a **46.999 ms write** with only 0.600 ms of thread CPU. Every tick in that interval placed an image.
- At 68.369 s, one intervening tick had no new image. Of 66.172 ms, 64.979 ms passed before the closing tick, which woke just 1.018 ms after its scheduled time. The write took **1.171 ms**. The painter reported 40.988 ms elapsed and 6.715 ms of CPU.

These counters show where elapsed time accumulated. They cannot identify what held up a thread or explain a different flight's pause. Check the [timing split](#split-a-sender-gap) before changing the painter or choosing a lower rate.

To repeat with the [release build](rust-field.md#run-it), use the following commands. The test reader buffers the stream to verify it after capture. Its peak resident size here was about 586 MiB. The summary's `updates_s` covers the whole trace, including startup. The 29.94 Hz above comes from `fresh_hz`, which covers the time between the first and last fresh images.

```fish
set dir (mktemp -d)
python3 tests/terminal.py --rust --check-trace --save-trace "$dir/field.csv" --check-motion --pane 53x46x23x45 --expect-timer --seconds 92 scene=field seed=3 mode=filtered format=png8 fps=30 speed=1 detail=2 adaptive=0 mbps=0 seconds=90 scale=0.25 place_ms=0
python3 tests/flight_profile.py "$dir/field.csv" --check-poses 30 1
python3 tests/flight_profile.py "$dir/field.csv" --check-poses 30 1 --gaps-above 50
```

### Would this trace trigger a slowdown?

**No.** Keeping the recorded timings, the [rate controller](rendering-decisions.md#when-should-the-rate-change) would stay at 30 Hz. A sender gap measures the time between placements. The controller looks for sustained pressure on the producer. These two counts differ.

Of 2,697 ticks after the first placement, [12 would count as late](data/phone-sustained-pressure.csv). Five ticks had no image ready. In five others, painting plus encoding took at least 33⅓ ms. Two transfers took that long. The worker and writer overlap, so compare the longer of their elapsed times to the period. A missing image and a subsequent slow worker result can count separately.

The [controller](../rust/terminal/src/cadence.rs) needs two consecutive half-second windows with at least 25% late samples in each. These windows start over with the next sample. On this trace, each complete window must contain 15 to 18 samples. Two windows would need at least eight late samples. **No 36 consecutive ticks contained more than four.**

To check that bound, allow each observation to fall anywhere between `wake_us` and `elapsed_us`. Even the largest span from the first wake to the last completion in 14 consecutive samples was under 485 ms. Every span from the first completion to the last wake in 18 samples exceeded 515 ms. That avoids guessing the precise instant the controller would sample a transfer. This was a fixed-rate run with a stable pane, no byte limit and no shared memory. An actual adaptive run could have different timings. The trace says nothing about a queue at the iPhone.

### Reading the gap timings

Two short tests with a simulated terminal checked that the new fields distinguish delay inside the transfer from time spent before the closing tick. Slowing the inline reader to about 9 Mbit/s produced an 80.179 ms interval. The closing tick took 80.163 ms including 80.132 ms in the transfer. The next interval was 52.095 ms. Delaying release of a shared image produced a 133.381 ms interval, yet the closing tick took just 0.161 ms including a 0.143 ms transfer. The interval included three empty ticks and two waits for release. The next interval was 33.395 ms.

These deliberately different stalls check the counters. Neither reproduces the phone's delivery path. For another run, check the relationships between the timings. The exact durations depend on the scheduler and reader.

```fish
set test python3 tests/terminal.py --rust --stats --seconds 1.52 --check-motion
$test --read-mbps 9 --resume-after 0.92 --pane 53x49x23x45 scene=field seed=3 fps=30 scale=0.25 format=png8
$test --shm-reader delay --pane 108x32x9x16 scene=pass mode=filtered fps=30 format=shm
```

## A remote iPad and a local viewer

**Keep Filtered at 0.375 and 60 Hz for this setup.** On 21 December 2026 the viewer reported good motion in a manual trial with Rex for iOS on a remote iPad followed by a local run. Both selected shared RGB. Hubble saw no sustained write pressure that would justify slowing down solely because the viewer was remote.

```fish
./rust/target/release/hubble-hd scene=pass mode=filtered format=auto scale=0.375 fps=60 --stats
```

| Hubble on the Mac | Remote iPad | Local |
| --- | ---: | ---: |
| Ticks | 7,911 | 2,640 |
| Completed composites | 7,906 | 2,635 |
| RGB bytes in local shared memory | 8,004,825,000 | 2,663,953,380 |
| RGB bytes per composite | 1,012,500 | 1,010,988 |
| Kitty upload command bytes | 695,728 | 231,880 |
| Paint per composite (total) | 3.110 ms (24,588.0 ms) | 2.723 ms (7,173.8 ms) |
| Prepare transfer per composite (total) | 0.040 ms (314.6 ms) | 0.053 ms (139.7 ms) |
| Write per composite (total) | 0.118 ms (931.2 ms) | 0.128 ms (337.4 ms) |
| Longest write | 3.8 ms | 1.7 ms |

Each batch placed a new image with both sky and spiral. Divide the totals by completed composites. The stages can overlap and measure elapsed time. Mean paint time was 14.2% higher in the iPad run. The runs covered different portions of the flight, lasted different lengths and had slightly different sample counts. We cannot attribute the difference to the viewer or infer CPU use from these totals.

The **8.00 GB** measures local pixel transfers from Hubble to the Rex server. In both runs each upload command averaged 88 bytes because it referred to a shared object. The iPad connected downstream of that handoff. For Rex's built-in Tailscale, [measure the network helper separately](rex-traffic.md#measure-a-remote-flight). An inline `mbps` limit only paces Hubble's uploads.

Both runs had five more ticks than batches. **Startup is the likely explanation.** All four [earlier isolated flights](#checking-the-new-camera-clock) showed the same difference and placed their first image on tick 6. These two manual runs predate the [new exit summary](rust-flight.md#read-the-exit-summary), so we cannot confirm their first tick. They recorded no paint waits, edits or rate changes. With adaptation off, `skipped_ticks=0` tells us nothing about missed deadlines. Neither version measures which updates the iPad displayed.

## Original LuaJIT and Rust in the Mac app

This comparison used a fixed Rust fly-through. See the [full-field comparison](rex-engines.md) for the complete screensaver.

**The Mac app used substantial CPU with both savers.** It averaged 31.0% of one core with LuaJIT and 36.8% with Rust. The server averaged 8.2% and 46.3% respectively. Together the two Rex processes used 39.2% with LuaJIT and 83.1% with Rust.

| Trial | Saver | Saver CPU | Server CPU | App CPU | Total CPU | Changes/s | Window p95 | Longest gap | Gaps >25 ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | LuaJIT | 58.1% | 8.1% | 30.4% | 96.5% | 59.83 | 24.67 ms | 43.29 ms | 53 |
| 2 | Rust | 23.4% | 46.0% | 36.6% | 106.0% | 59.87 | 25.05 ms | 42.45 ms | 73 |
| 3 | Rust | 23.5% | 46.6% | 37.0% | 107.1% | 59.96 | 25.10 ms | 38.05 ms | 74 |
| 4 | LuaJIT | 57.8% | 8.3% | 31.7% | 97.8% | 59.87 | 25.56 ms | 43.96 ms | 117 |

**Where the savings went.** The saver fell from 57.9% to 23.4%, saving 34.5 percentage points. The Rex processes added 43.9 points. The three-process total rose from 97.1% to 106.5%, a difference of 9.5 points in the first pair and 9.3 in reverse order. Dropping the first two seconds left the same direction, 94.9% versus 107.7%. Totals use unrounded rates.

**What changed.** LuaJIT moves crops over retained layers. Rust Filtered sends a fresh 759 × 444 composite almost every tick, even with [shared memory](#send-pixels-through-local-shared-memory). Each Rust run handed roughly 1.47 GB of local RGB pixels to the terminal. The two flights have different camera paths, scene content and sampling. This comparison measures the cost of running each saver as built. It cannot isolate the language, identify a Rex routine or tell us what the server forwarded.

**Memory.** Mean peak resident memory for the saver fell from 391 to 17 MiB. The Rex processes stayed open between trials. In trial 2 the app's highest reading came at the very first sample. Treat the Rex values as process observations that can include memory retained from earlier runs. Peaks can occur at different times, so we report them separately.

| Trial | Saver | Saver peak | Server sample max | App sample max |
| ---: | --- | ---: | ---: | ---: |
| 1 | LuaJIT | 402.4 MiB | 292.6 MiB | 683.1 MiB |
| 2 | Rust | 17.6 MiB | 203.2 MiB | 361.7 MiB |
| 3 | Rust | 16.6 MiB | 194.1 MiB | 285.9 MiB |
| 4 | LuaJIT | 379.3 MiB | 352.8 MiB | 656.4 MiB |

**Motion.** The [window observer](#did-the-view-change) saw 59.85 changes/s with LuaJIT and 59.91 with Rust. Both had uneven spacing. The count of gaps over 25 ms favored a different saver in each pair. Of 12 LuaJIT gaps over 33⅓ ms, four in trial 1 and five in trial 4 began between seconds 11 and 13. The ten Rust gaps over 33⅓ ms fell elsewhere. We spotted that interval after the runs. It gives us somewhere to look in the Lua flight, without explaining why the gaps occurred. Window changes alone cannot establish smooth movement of an individual star or physical display timing.

### Reproducing the viewer comparison

On 21 December 2026 we ran four trials in one foreground Mac pane at 108 × 31 cells of 27 × 55 pixels (2916 × 1705), on a 120 Hz display. Before each trial we ran the same command for two seconds, dismissed it, then launched a fresh process directly in the pane. The observer started before the first warm-up. We checked pane size throughout and focus and occlusion at the boundaries. The server and app also had other sessions attached.

- **LuaJIT 2.1.1795877850** ran `luajit hubble-hd.lua seed=3` using the original script at `135144e`, the same file as in the [isolated server check](#what-did-the-original-luajit-saver-cost-rex).
- **Rust** ran the release binary at `db695c7` with `--stats scene=pass seed=3 speed=1 mbps=0 mode=filtered scale=0.375 fps=60 adaptive=0 trust=0 format=shm`. We collected exit statistics on standard error. Both runs confirmed shared RGB, with 1,449 and 1,455 fresh composites. Neither saver emitted a per-frame trace.
- **[Trial data](data/rex-viewer-measurements.csv)** use cumulative CPU samples from all three processes taken together about every 100 ms. Divide the change in CPU time between the first and last samples by the elapsed time between them. We checked process identity throughout and compared saver CPU with its exit usage. Idle CPU before the warm-ups was 2.6% server and 5.4% app over three seconds. We report full process use without subtracting idle. Saver peak RSS comes from exit usage. Rex RSS uses sampled maxima. `wake_ms` runs from issuing the key command through exit detection. All eight launches exited normally.
- **Intervals** are relative to process launch and exclude the upper endpoint. CPU covers about 24.3 seconds, with additional columns for seconds 2–24 and 10–19. The scenes differ at the same elapsed time. Window counts and gaps use seconds 1–24 to exclude startup and dismissal, following [the same definitions as the transfer comparison](#reading-the-ordered-trials). Lowering the change threshold from 20 samples to one added one event in trial 1 and none elsewhere. The 11–13 column counts gaps over 33⅓ ms by their start time.

## Fewer pixels at 60 Hz

**Scale 0.333 saved 7.4% across the three processes.** We changed only the sampling resolution on the [Rust group fly-through](rust-flight.md#fly-through-a-group-of-galaxies). The smaller grid cut local RGB bytes by 21.2%. All four trials delivered 1,455 completed composites each. The CPU saving came mostly from Rex.

| Trial | Scale | Hubble CPU | Server CPU | App CPU | Total CPU | Changes/s | Window p95 | Longest gap | Gaps >25 ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.375 | 24.1% | 47.0% | 36.0% | 107.1% | 60.00 | 25.19 ms | 42.41 ms | 84 |
| 2 | 0.333 | 22.8% | 42.7% | 33.4% | 98.9% | 60.00 | 25.14 ms | 33.55 ms | 83 |
| 3 | 0.333 | 23.4% | 43.6% | 34.7% | 101.6% | 59.91 | 24.77 ms | 34.86 ms | 56 |
| 4 | 0.375 | 24.7% | 47.0% | 37.6% | 109.3% | 59.96 | 24.69 ms | 32.10 ms | 57 |

The mean fell from 108.2% to 100.2% of a core. Savings were 8.3 percentage points in the first pair and 7.7 in the second. During seconds 10–19 the mean fell from 125.5% to 116.9%. The full-run saving falls short of the earlier 9.4-point gap with LuaJIT. That earlier comparison ran separately and used a different scene.

Window gaps over 25 ms were nearly tied at 141 for 0.375 and 139 for 0.333. The share within half a display refresh of 16.67 ms averaged 72% and 65% respectively. The two smaller runs varied from 58% to 72%. We have evidence of lower CPU at 0.333, with no clear improvement in motion. Keep 0.375 for detail and try 0.333 when CPU matters.

### Reading the scale comparison

The `cached` rows of [the measurements](data/filtered-measurements.csv) use renderer `db695c7` at 759 × 444 and 674 × 394. We used the [viewer procedure](#reproducing-the-viewer-comparison) in a fresh Mac pane of the same size on 21 December 2026. We replaced `--stats` with `--trace` in both cases. Idle CPU was 2.5% server and 5.2% app. We used common process samples and kept the trace CPU as a cross-check. Local shared memory averaged 60.45 and 47.63 MB/s. The app view and server stayed open between runs.

The [timing definitions](#reading-the-ordered-trials) apply to both clocks. Over seconds 1–24 the sender had five gaps above 25 ms at 0.375 and three at 0.333. None exceeded two periods. The window had five and three gaps above two periods respectively. The two clocks describe different stages. Lowering the observer's change threshold to one left the counts unchanged.

## Checking the new camera clock

**All 5,827 camera steps were 16.666 or 16.667 ms.** Seven gaps between completed batches exceeded 25 ms. A regular camera solves one part of the problem. Scheduling and delivery can still make a frame arrive late.

We reversed the order of the scales using the [direct star renderer](rendering-decisions.md#why-the-sky-jumped-every-358-seconds) and the [scheduled clock](rendering-decisions.md#which-clock-should-drive-the-camera) at `6eb0cf9`. The Mac display was locked. We used an isolated Rex server **without a viewer** for these runs. Host CPU adds Hubble and the server. It cannot be compared directly with the three-process totals above.

| Trial | Server | Scale | Hubble CPU | Server CPU | Host CPU | Batches | Sender p95 | Longest gap | Gaps >25 ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 0.333 | 39.2% | 14.1% | 53.3% | 1,458 | 18.477 ms | 25.326 ms | 1 |
| 2 | 2 | 0.375 | 38.4% | 14.4% | 52.9% | 1,458 | 18.481 ms | 29.213 ms | 3 |
| 3 | 2 | 0.375 | 34.1% | 11.1% | 45.2% | 1,457 | 18.341 ms | 30.955 ms | 2 |
| 4 | 2 | 0.333 | 36.5% | 12.6% | 49.1% | 1,458 | 18.451 ms | 30.511 ms | 1 |

**Keep 0.375 as the reference.** On the second server, the 0.333 result fell between the two 0.375 results. We cannot establish a CPU advantage for the smaller scale here. It still moves 21.2% fewer local RGB bytes per frame. Keep the scale fixed through a flight.

The [host measurements](data/filtered-host-measurements.csv) use the same `--trace` command, geometry and two-second warm-ups as the foreground scale comparison. Both servers were idle at about 0.1% before warm-up. The controller ended the first server after trial 1 because its analysis assumed a period of exactly 1/60 second. We checked the saved trace against the [actual clock](#collect-another-trace) and retained the trial. Trials 2–4 used one new server and pane.

CPU samples cover 24.3 seconds from launch. The trace includes the extra time to check the alternate screen and dismiss the saver. The pose columns cover the whole trace. Sender intervals use seconds 1–24 on the saver clock. Each trial completed 1,380 batches inside that window. No gap exceeded two periods. Each test session was empty before removal.

**Why five extra ticks?** The four full traces contained 1,463, 1,463, 1,462 and 1,463 ticks in order. Each began with five rows at zero batches. The first batch finished on tick 6, between 83.639 and 85.506 ms after the animation clock started. Every later tick added one batch. The seven gaps over 25 ms still occurred, so counting batches alone would have missed them.

### Did the motion fixes cost more?

We compared the old and new binaries at **0.375** in one more isolated pane. The first 7.6 seconds cover two former sky refreshes. Each trial had its own two-second warm-up and used the same settings as above. The following CPU figures cover the whole sample. Paint CPU per pose divides the change in `paint_cpu_us` by the change in `skies` between the first and last trace rows in seconds 1–7.5. The final column counts fresh composites within that interval.

| Trial | Build | Hubble CPU | Server CPU | Host CPU | Paint CPU per pose | Poses |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Cached · `db695c7` | 45.6% | 18.3% | 63.9% | 7.28 ms | 390 |
| 2 | Direct · `6eb0cf9` | 42.6% | 20.4% | 63.0% | 6.95 ms | 390 |
| 3 | Direct · `6eb0cf9` | 42.8% | 20.8% | 63.6% | 6.93 ms | 390 |
| 4 | Cached · `db695c7` | 46.1% | 18.7% | 64.8% | 7.38 ms | 390 |

Mean paint CPU per pose fell from 7.33 to 6.94 ms. Hubble saved 3.2 points of one core while Rex used 2.2 more. The combined difference was small, 64.3% to 63.3%. This checks the updated renderer as a whole during the approach. The overlap with gas and stars comes later. Two pairs cannot price each fix or establish a saving across an entire flight.

## Same pane, both orders

We ran the [group fly-through](rust-flight.md#fly-through-a-group-of-galaxies) with Filtered, scale 0.375, 60 Hz and adaptation off. The four runs shared one foreground Mac pane at 2916 × 1705 on a 120 Hz display. We started the [window observer](#did-the-view-change) before the first warm-up. Each trial had its own two-second warm-up in the same format, then a fresh Hubble process. The server, app and pane stayed open. We checked focus, size and occlusion at the trial boundaries.

| Trial | Transfer | Hubble CPU | Server CPU | App CPU | Total CPU | Changes/s | Window p95 | Longest gap | Gaps >25 ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | PNG | 36.4% | 57.0% | 35.3% | 128.7% | 59.96 | 24.97 ms | 36.14 ms | 66 |
| 2 | Shared RGB | 24.0% | 46.3% | 37.0% | 107.3% | 60.00 | 24.87 ms | 34.32 ms | 56 |
| 3 | Shared RGB | 23.5% | 46.6% | 36.6% | 106.7% | 59.91 | 25.00 ms | 33.70 ms | 69 |
| 4 | PNG | 37.0% | 57.5% | 35.0% | 129.5% | 60.00 | 24.83 ms | 33.31 ms | 50 |

**Order and cost.** PNG used 0.8 percentage points more CPU last than first. Shared RGB saved 16.6% in the first pair and 17.6% in the reverse pair. The mean fell from 129.1% to 107.0% of one core. Hubble and the server both saved CPU while the app used slightly more. The first PNG trial had more long gaps than the last. Two samples per format cannot separate startup, cache state and ordinary variation. Both shared runs were in the middle.

**Timing.** Hubble sent 1,453–1,455 fresh poses per trial. Across seconds 1–24 of all four trials, only four intervals between completed batches exceeded 25 ms. At the window, 116 PNG intervals and 125 shared intervals exceeded 25 ms. Both formats had four window gaps longer than two target periods (33⅓ ms). During the overlap at seconds 15–18.79 the longest window gaps were 26.15, 26.29, 28.99 and 25.81 ms in order. The first completed batch took about 101 ms with PNG and 118 ms with shared RGB on the animation clock. All four runs exited within 59 ms of the dismissal command. Separate pseudo-terminal checks covered resize in both formats.

At 120 Hz, a 25 ms interval followed by an 8.3 ms interval averages 60 Hz but can look uneven. About 77% of the intervals for each format were within half a display refresh of the 16.67 ms target. Shared RGB stayed in that range for 86–87% of intervals during seconds 10–19 and 62–68% during 19–24. The sender trace alone misses much of that variation. The measurements cannot distinguish server buffering, app presentation, compositor scheduling or capture timing. **Prefer shared RGB here for CPU savings. Keep PNG as the visual reference.** Neither format eliminated uneven spacing.

### Reading the ordered trials

- The four `ordered` rows in [the process measurements](data/rex-measurements.csv) use renderer `95d5d2d`. CPU covers each full trial. Totals add the trace's saver CPU to sampled server and app CPU over slightly different boundaries. Using sampled CPU for all three also gives a 17.1% reduction. Other sessions were attached. Idle was 2.7% server and 8.7% app over three seconds, included in the reported process use. The observer ran throughout and its own CPU is excluded.
- [The timing measurements](data/rex-window-measurements.csv) use intervals including the start and excluding the end. The table above uses seconds 1–24 to exclude startup and dismissal. The sender clock starts after probes. Window times are relative to launching the process. Compare distributions by phase, without assigning a window event to an individual batch. The phase rows overlap. A change of one sample instead of 20 yielded the same counts.
- `window_hz` divides the change count by the interval length. Short windows can include one extra change at a boundary. For continuity the older `changes_s_14_24` column divides the number of gaps by the time between the first and last changes. Gaps use consecutive events inside each interval. Percentiles use nearest rank. `gt25` means strictly over 25 ms before rounding. `window_within_half_refresh_pct` uses 16.67 ± 4.17 ms and `window_long_short_pairs` counts an interval longer than 2½ display refreshes immediately followed by one shorter than 1½.

## Mac app in the foreground

The app selected a temporary one-pane session on a 120 Hz display. The pane reported 108 × 31 cells of 27 × 55 pixels, or 2916 × 1705. The server and app also had other sessions attached. During a three-second idle sample the server used 2.2% and the app 5.9%. The table shows total process use without subtracting idle. Each row uses the same pane.

We ran Filtered 60 for 1.6 seconds as a warm-up in that pane, then launched a fresh Hubble process for each measurement. The Rex server, app and pane survived all three runs. That matters for caches, memory and [run order](#does-running-first-matter).

| Setting | Saver CPU | Server CPU | App CPU | Updates/s sent | Image MB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Filtered 60 · 0.375 · PNG | 42.6% | 64.1% | 38.6% | 59.8 | 25.72 |
| Dense 60 · 0.5 · zlib | 22.1% | 14.1% | 29.9% | 59.5 | 11.24 |
| Filtered 30 · 0.375 · PNG | 29.8% | 41.0% | 31.8% | 29.9 | 12.86 |

At 60 Hz the two modes sent similar numbers of updates, yet the difference in server CPU alone was half a core. During seconds 10–19, Filtered 60 used 51.7% in the saver, 74.2% in the server and 41.9% in the app. Halving the requested rate reduced work in all three processes over the full flight.

### Did the view change?

A window observer started 11.43 seconds into the first run after an initialization failure. Compare only seconds 14–24, which include the end of the close approach and the fade. The observer ran alongside the three processes for that interval and can affect scheduling.

| Setting | Window changes | Changes/s | p95 gap | Longest gap |
| --- | ---: | ---: | ---: | ---: |
| Filtered 60 | 600 | 60.0 | 25.2 ms | 35.0 ms |
| Dense 60 | 569 | 56.9 | 43.6 ms | 53.5 ms |
| Filtered 30 | 300 | 30.0 | 42.3 ms | 50.6 ms |

We sampled only the named Rex window with ScreenCaptureKit, at up to 120 Hz, with the pointer excluded. We reduced each complete frame to 384 × 240 and compared the green channel across the middle 21,480 samples (columns 128–306 and rows 60–179). Count a change if at least 20 samples differ from the preceding complete frame. Use the [window server's display timestamp](https://developer.apple.com/documentation/screencapturekit/scstreamframeinfo/displaytime) to time those changes. We kept counts and timestamps only.

Counting every window update would overstate the motion. In this interval there were roughly 81 complete window events per second for Filtered 60. Only 60 per second changed the sampled image. Reducing the threshold to one sample left all three rates unchanged at the precision shown. A changed region cannot establish which pose was visible or when a physical display refreshed. Other UI changes inside that region could count too.

### What happens during a long gap?

A long gap followed by a short one can look like a pause and a jump even at a steady average rate. We rechecked the [individual trials](data/rex-window-gaps.csv) from three foreground groups, using seconds 1–24 in each. All twelve runs predate the new camera clock.

| Four trials per group | Gaps >25 ms | Followed by <12.5 ms | Included an unchanged sample | No sample in between |
| --- | ---: | ---: | ---: | ---: |
| PNG and shared RGB | 241 | 111 | 157 | 84 |
| LuaJIT and Rust | 317 | 168 | 247 | 70 |
| Scales 0.375 and 0.333 | 280 | 123 | 199 | 81 |

The second count asks about the next interval. The last two describe the inside of the long interval. For example, in 157 of 241 long gaps in the transfer comparison, ScreenCaptureKit delivered at least one complete intermediate sample with **zero** changes among the 21,480 green values we measured. In the other 84 there was no intermediate sample. A missing observation leaves the window contents unknown. An unchanged region can also miss activity outside it.

For each pair of changed samples, subtract display timestamps, check the next gap in the same trial and inspect all intervening samples. The CSV also counts the broader [long and short pairs](#reading-the-ordered-trials). Using one changed value as the threshold instead of 20 removed one gap over 25 ms in the first LuaJIT trial. All other counts over 25 ms held.

**The LuaJIT cluster repeats.** All nine gaps over 33⅓ ms starting in seconds 11–13 had an unchanged intermediate sample. Three starts lined up within 24 ms in both runs, near 11.32, 11.55 and 11.73 seconds. The original saver sent no per-frame trace. To test whether a layer replacement caused a hold, time the sender's image uploads and placements alongside client presentation. These observations alone cannot locate the delay.

## Isolate the host

A private server with an empty configuration, no attached viewers and a directly launched terminal program removes the app from the comparison. Its idle CPU was about 0.1%. The first group used the original 2560 × 1440 benchmark pane. The second matched the real Mac pane and changed only the lossless encoding.

| Pane | Setting | Saver CPU | Server CPU | Updates/s sent | Image MB/s |
| --- | --- | ---: | ---: | ---: | ---: |
| 2560 × 1440 | Filtered 60 · 0.375 · PNG | 41.6% | 59.1% | 59.8 | 25.45 |
| 2560 × 1440 | Dense 60 · 0.5 · zlib | 25.4% | 12.6% | 59.6 | 11.11 |
| 2560 × 1440 | Filtered 30 · 0.375 · PNG | 30.8% | 42.7% | 29.9 | 12.72 |
| 2916 × 1705 | Filtered 60 · 0.375 · zlib | 54.7% | 26.9% | 59.8 | 32.46 |
| 2916 × 1705 | Filtered 60 · 0.375 · PNG | 42.2% | 59.3% | 59.8 | 25.73 |

The last two runs cost about 82% and 101% of a core across the saver and server. A smaller upload can cost more to consume. This comparison does not identify the server routine responsible or measure the app's zlib cost. We kept the visual reference and launcher unchanged.

### What did the original LuaJIT saver cost Rex?

The [original 60-second benchmark](performance.md#by-the-size-of-the-pane) reported 55% of one core at 2916 × 1705 for LuaJIT alone. A Python pseudo-terminal played the terminal. We measured the server separately on 21 December 2026 using the same Mac and private Rex setup as above.

| Phase | Duration | LuaJIT CPU | Rex server CPU |
| --- | ---: | ---: | ---: |
| Idle before launch | 3 s | — | 0.1% |
| Original Hubble HD | 24.3 s | 59.7% | 6.2% |
| Idle after exit | 3 s | — | 0.1% |

We ran `luajit hubble-hd.lua seed=3` with LuaJIT 2.1.1795877850 and the script at `135144e`, identical to `1fa9f25`. The pane had 108 × 31 cells of 27 × 55 pixels. We sampled both processes about every 100 ms and checked LuaJIT's CPU against its exit usage. Server CPU ranged from 2.0% to 13.2% across the first 24 one-second intervals, using the sample nearest each boundary. The saver entered the alternate screen and returned on a key. This server had no viewer. The [foreground comparison](#original-luajit-and-rust-in-the-mac-app) measured the Mac app separately.

**A 60 Hz clock can produce very different workloads.** LuaJIT moves crops over retained images, replacing individual layers as needed. The [earlier 2560 × 1440 runs](performance.md#what-it-sends) sent about 22 images per second across all layers. Filtered sends a fresh composite nearly 60 times per second. The scenes also differ. To see the effect of encoding alone, compare the two 2916 × 1705 Rust rows above. The same Filtered flight used 26.9% server CPU with zlib and 59.3% with PNG.

## Does running first matter?

The first two seconds of Filtered 60 in the app were relatively cheap. The distant galaxy needed just 13.2 MB/s of image commands. During seconds 2–24 the rate rose to 27.1 MB/s. Dropping startup leaves the CPU gap intact.

| Mac pane, seconds 2–24 | Saver CPU | Server CPU | App CPU | Updates/s sent |
| --- | ---: | ---: | ---: | ---: |
| 1. Filtered 60 | 43.7% | 65.3% | 38.9% | 60.0 |
| 2. Dense 60 | 22.0% | 14.7% | 30.0% | 59.7 |
| 3. Filtered 30 | 30.1% | 41.5% | 31.8% | 30.0 |

This check removes the first two seconds from each flight. It leaves the app's cache state, scheduling and order effects unresolved. The window comparison above uses the same late interval for all three. A stronger app comparison would start observation before the warm-up and repeat in reverse order, with the same pane, focus and display settings. Compare like sections of the flight since the work varies with camera distance.

We also reversed the original 2560 × 1440 sequence on a fresh private Rex server, without an app. Each sequence reused its own pane for all three processes. The `reverse` rows in the [CSV](data/rex-measurements.csv) use the same binary, arguments, pane geometry and timing as the first three `isolated` rows.

| Full flight | Position | Saver CPU | Server CPU | Updates/s sent |
| --- | --- | ---: | ---: | ---: |
| Filtered 60 | first → last | 41.6 → 40.4% | 59.1 → 59.2% | 59.79 → 59.79 |
| Dense 60 | middle both times | 25.4 → 26.2% | 12.6 → 12.6% | 59.58 → 59.59 |
| Filtered 30 | last → first | 30.8 → 30.9% | 42.7 → 42.6% | 29.91 → 29.88 |

The largest shift for Filtered 60 was 1.2 percentage points in saver CPU. The much larger server difference between Filtered and Dense persisted. With one trial in each order we can check for a large startup penalty on the host, but small effects could be ordinary run-to-run variation. Dense stayed in the middle, so its own first-run behavior remains untested.

## Send pixels through local shared memory

The encoder comparison suggested removing compression and inline transfer together. The [Kitty local transfer](https://sw.kovidgoyal.net/kitty/graphics-protocol/#local-client) lets the terminal read a named shared object. A small command tells it where the pixels are. Rex replied positively to a one-pixel query, accepted RGB and RGBA images over 1 MB, unlinked the names and acknowledged the crop placements. These checks used an isolated server.

At 2916 × 1705, Filtered at 0.375 paints 759 × 444 pixels. The [fixed-pose test](../rust/terminal/src/bin/hubble-hd/cost.rs) decodes the PNG and opens the advertised object at 0, 3.6, 11.5, 17 and 23.95 seconds. All 1,010,988 RGB bytes matched at every pose. We then ran the two paths in one pane on a fresh private server, shared memory first. Both targeted 60 Hz. The [CSV](data/rex-measurements.csv) labels this build `shared`.

| Transfer | Saver CPU | Server CPU | Combined CPU | Fresh poses/s | p95 gap | Longest gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Shared RGB | 43.9% | 13.1% | 57.0% | 59.42 | 17.6 ms | 34.6 ms |
| Inline PNG | 41.6% | 60.8% | 102.4% | 59.79 | 17.2 ms | 19.3 ms |

The server saved almost half a core. The saver itself used a little more CPU. Preparing commands and writing the images together fell from 24.4% to 1.9%, but the same painting code rose from 16.7% to 41.4%. CPU time depends on scheduling and processor speed. We did not measure core selection, frequency or energy use.

Both paths sustained 60 fresh poses/s during seconds 10–19. Across the whole flight the shared version sent 1,445 poses and PNG sent 1,454. Nine ticks after startup had no replacement in the shared run. The next paint took 14.9–29.6 ms of elapsed time but only 3.4–9.5 ms of thread CPU. A quick check once per tick can turn a short wait into a full-frame hold. This matters even when the average looks good.

**Count the right bytes.** Inline PNG sent 25.73 MB/s of image commands. Shared memory sent 127,160 command bytes over the entire flight, plus 60.08 MB/s of raw local pixels. These rates describe the saver-to-server handoff. Rex can send a different representation onward. These trials had no viewer. The [attached comparison](#same-pane-both-orders) measures the Mac app with a busier scene. Neither experiment measures network traffic.

### A late paint can still make the tick

In `2a35e0c` the writer checked once for a replacement. In the `wait` build, if no replacement is ready after startup, the shared path waits on the worker's channel for up to 5 ms or the remaining tick budget, whichever is shorter. This covers a small scheduling delay without busy polling. Other formats keep their original behavior. The clock still skips expired ticks.

The new trace logged **four waits and four arrivals**. The writer sent 1,454 fresh poses in 24.33 seconds at 43.6% saver CPU and 13.1% server CPU. Every tick after the first image carried a replacement. A timeout keeps the job for the next tick. The tests also covered resize, a rejected query, a reader that replies OK without unlinking, a delayed reader, a reader that stops, a click and a hangup signal.

That leaves a second timing problem. The number of gaps above 25 ms fell from 12 to 5, yet the worst grew to 40.3 ms. That gap included a 10.5 ms paint, a 0.14 ms image write and no wait for paint. The p95 was 17.9 ms. Measure these gaps by subtracting consecutive `elapsed_us` values where `batches` increased. The wait counters show what the writer caught during this run. One pair of runs cannot attribute all of the difference to the change.

## Through the disk

The isolated `pass` row uses the [group fly-through](rust-flight.md#fly-through-a-group-of-galaxies), shared RGB and the bounded wait. All other settings match the 2916 × 1705 single-spiral trial. This changes the projected areas over time as well as the number of layers. The flight sent 1,454 poses over 24.335 seconds, or 59.75/s. The writer waited for six paints and received all six during the wait. Eleven gaps exceeded 25 ms, the p95 gap was 19.7 ms and the longest was 30.3 ms.

| Phase | Time in seconds | Paint CPU | Saver CPU | Server CPU | Updates/s |
| --- | --- | ---: | ---: | ---: | ---: |
| Approach | 1–10 | 32.0% | 34.3% | 13.2% | 60.01 |
| Entry | 11–15 | 38.3% | 39.9% | 9.5% | 59.99 |
| Disk, gas and stars | 15–18.79 | 43.7% | 44.8% | 6.2% | 60.06 |
| Next group | 19–24 | 29.0% | 32.0% | 18.5% | 60.00 |

Paint CPU rose during the overlap. The whole flight used 36.5% saver CPU and 12.6% server CPU. The aggregate was lower than the single spiral in this trial, but the two flights spend different amounts of time filling the viewport. The cost of the extra layers alone cannot be inferred by subtracting those totals. These are server-side observations. The shared and PNG payloads matched at the same five test times in both scenes.

## Collect another trace

Build the [standalone flight](rust-flight.md#try-it) and run it in a Kitty graphics terminal on macOS or Linux. Use a fresh filename. Wait for a full approach and press a key. Run the reader from the repo root.

```fish
set trace (mktemp)
rust/target/release/hubble-hd mode=filtered format=png scale=0.375 fps=60 seed=3 --trace 2>$trace
python3 tests/flight_profile.py $trace --window 10 19
```

The saver keeps the first 3,600 ticks in memory, then writes a CSV to standard error on exit. It rejects an interactive error stream and simultaneous `--stats`. The [reader](../tests/flight_profile.py) takes differences between the first and last samples in each interval. It uses the first tick as a baseline, ignores ticks without a new batch when computing gaps and reports the measured duration. A paste, key or click can end the run early. Check duration and dimensions before comparing runs.

New traces count observed changes to cell or pixel dimensions in `resizes`. The last row includes changes between the final tick and exit. Only a complete trace that ended on the requested timer has `limit_reached=1` on its last row. Dismissed, untimed and truncated traces keep zero. Older CSVs lack both fields. The [one-pane comparison](rust-field.md#compare-placement-times-in-one-pane) checks this marker before launching the second flight, since a dismissal just before the timer can look like a complete run.

With `--trace` and either `format=png8` or [`format=shm-png8`](rex-shared-png8.md), `png8_crc32` follows the latest newly placed image. It stays at −1 before the first placement and for other formats. Canceled uploads leave it unchanged, as does fitting the previous image to a new pane. Use increases in `skies` to identify fresh images. Two different camera positions can have the same checksum. For exact replay, use the [scheduled slot and period](rex-shared-png8.md#which-timestamp-recreates-the-image). Rounding camera time to microseconds can change a few pixels.

The [painter](../rust/terminal/src/bin/hubble-hd/paint.rs) computes CRC32 over the image width and height as two big-endian 32-bit integers, then the 768 RGB palette bytes and the pixel indices in row order. This excludes PNG filter bytes, compression, Kitty image IDs and framing. Encoding time includes this work only when tracing PNG8. A match is evidence about the source image. Checksums can collide and the trace cannot tell when a viewer saw a frame. The reader still accepts older CSVs without this field.

For an **unpaced Filtered** trace from `6eb0cf9` or later, supply the actual `fps` and `speed` to check the camera clock. The command below uses the trace collected above. Omit the window for a shorter run.

```fish
python3 tests/flight_profile.py $trace --check-poses 60 1 --window 1 24
```

The check requires the first pose at zero and each new one on a later scheduled tick. It allows whole skipped ticks. `pose_multi_tick_steps` counts transitions spanning two or more ticks, including intentional reductions with `adaptive=1`. Compare it with `pose_steps` and with `sender_gt25` and `sender_gt_two_periods`, which count gaps between **completed batches** longer than 25 ms and two requested periods. Both endpoints must be inside the interval. The sender can finish late even when the camera steps evenly. To identify individual poses at the window, [mark the images and compare the numbers](pose-tracking.md).

With `--check-poses`, the reader also measures gaps between **fresh composites**, excluding placements of an old image after a resize. `fresh_hz` divides the number of complete gaps by the time between the first and last fresh images. It is blank without a measurable interval. `fresh_p95_error_ms` and `fresh_p99_error_ms` are nearest-rank percentiles of absolute deviation from the requested period. `fresh_short` counts gaps below half a period and `fresh_late` counts gaps above one and a half periods. These include the effect of any intentional skips. The [placement comparison](rendering-decisions.md#repeat-the-placement-comparison) shows how to save traces from the test terminal.

The [PNG8 handoff comparison](rex-shared-png8.md#where-the-sender-lost-its-rhythm) uses three more fields when the unpaced trace includes `wake_us`. All use the same pairs of fresh images as `fresh_p95_error_ms` and the nearest rank.

- `fresh_wake_p95_error_ms` measures interval error at the start of the ticks that placed the two images. It includes intervening missed ticks.
- `fresh_write_change_p95_ms` measures the absolute difference between the two ticks' write durations. Take a difference of the cumulative `write_us` counters against the **immediately preceding tick** for each duration. This excludes an intervening canceled upload.
- `fresh_residual_p95_error_ms` measures interval error after removing the signed change in write duration from each interval. All other work and waits remain, including any placement delay. This calculation describes the recorded run. Predicting how the clock would behave with a different writer requires another run.

Match the renderer's clock resolution when checking a long run. At 60 Hz it schedules a period of 16,666,667 ns and rounds each scaled pose to microseconds. Multiplying the tick number by exactly 1/60 second can flag correct timestamps as early as tick 500. Older traces and other modes can still be summarized without this check. For a positive `mbps` budget use the [pacing check](#checking-a-capped-flight).

For reproducibility, the CSV's `build` values identify the renderer sources. Use `1ad116d` for `profile`, `2a35e0c` for `shared`, `8fde446` for `wait`, `c87e2f9` for `pass` and `95d5d2d` for `ordered`. Every row has fixed cadence. The `ordered` build accepts [adaptive mode](rendering-decisions.md#when-should-the-rate-change), with cumulative `rate_changes` and `skipped_ticks` in the trace. The reader accepts earlier traces lacking these columns.

- **Time.** `elapsed_us` starts at the animation clock after the probes. On a completed batch it samples the clock just after the placement flush. The [additional timing fields](#split-a-sender-gap) use the same clock. The `_cpu_us` fields use thread clocks for painting, encoding and sending image data. `process_cpu_us` covers the saver process. Stage counters are cumulative. Elapsed times include waits and can overlap.
- **Camera.** `pose_us` records the simulation time of the latest Filtered composite. It stays constant until the next image is placed and is zero for other modes. The reader reports the first, smallest and largest steps in simulation milliseconds for new composites within the selected interval. Empty step fields mean fewer than two such images. Older traces lack this column. Compare these steps with the elapsed intervals between completed batches and, separately, with changes at the window.
- **Attribution.** Painting and encoding are counted when the transfer starts. A delayed image can move one job across a time boundary. A discarded job may never reach these counters. Writing includes transfer flushes and input checks, excluding crop placement. Process CPU also includes initialization, scheduling, placements and any other work outside the three stages.
- **Delivery.** `batches` counts completed updates. `skies` and `spirals` count newly placed samples of each layer. `upload_bytes` counts image commands including framing, even for partial transfers. This differs from the earlier [whole PTY byte rate](rendering-decisions.md#read-the-measurements). Newer traces record `shared_bytes` separately. Shared image preparation includes choosing a name, and writing includes publishing the raster. The reader reports decimal MB/s.
- **Other processes.** On this Mac we took cumulative CPU and resident memory samples about every 100 ms via `proc_pid_rusage`, checking process identities throughout. We converted CPU with the Mach timebase and checked against a process clock. For the published CSV, `server_pct` and `app_pct` are sampled rates. Their RSS columns are sampled maxima, and `peak_mib` uses the saver's exit usage. A server can retain memory between trials. Blank cells mean unmeasured. `wake_ms` includes the controller's key command, trace output and exit detection.

To validate the counters against an independent reader, use a short pseudo-terminal check. It compares trace totals with received transfers and placements. The slow case also exercises dismissal during an upload. For PNG8 it [recomputes each checksum](../tests/png8_reader.py) from the decoded upload and checks the order of fresh placements. Motion requires two different placed images at the same raster size.

```fish
python3 tests/terminal.py --rust --check-trace --check-motion --seconds 2 --pane 128x36x8x16 mode=filtered scale=0.375 format=png
python3 tests/terminal.py --rust --check-trace --seconds 2 --pane 320x80x8x18 --read-mbps 16 mode=filtered scale=0.375 format=png
python3 tests/terminal.py --rust --check-trace --check-motion --pane 53x46x23x45 --expect-timer --seconds 2.45 scene=field seed=3 mode=filtered fps=30 scale=0.21875 format=png8 place_ms=0 seconds=1.5
```

### Checking a capped flight

For a Filtered trace with a positive upload limit, supply the actual `fps`, `speed` and `mbps` in that order. A [paced camera](rendering-decisions.md#pacing-between-ticks) can sample between ticks, so the fixed-tick check would reject valid positions.

```fish
set trace (mktemp)
./rust/target/release/hubble-hd scene=field seed=3 fps=30 speed=1 scale=0.21875 format=png8 mbps=20 seconds=30 --trace 2>$trace
python3 tests/flight_profile.py $trace --check-pacing 30 1 20 --window 20 30
```

The reader checks the nominal tick schedule, advancing camera times and every gap between upload starts. It counts bytes even when a resize cancels the image. `min_budget_slack_us` gives the smallest margin after charging those bytes at the requested rate. A negative margin beyond 1.001 µs fails the check. That allowance covers rounding. The trace has no setting for the original speed or budget. Using too generous a budget can hide a violation.

- `fresh_hz`, `fresh_short` and `fresh_late` use the same definitions as the fixed-tick check. A long interval can be intentional under a cap.
- `fresh_p95_ms` and `fresh_worst_ms` report actual time between completed new images. `fresh_p95_error_ms` still compares against the requested period.
- `motion_error_p95_ms` compares the camera step divided by speed with the elapsed time between those same completions. A 40 ms step over a 40 ms interval at speed 1 has zero motion error, even at 30 Hz.

Window summaries include pairs only when both ticks finished inside the window. A missing interval gives a blank rate, margin or percentile. The checks cover the whole trace. Use [the gap report](#split-a-sender-gap) to inspect individual delays.

### Split a sender gap

Use a build at `31dcaf2` or later. On the phone profile, a normal 30 Hz interval already takes 33⅓ ms. List gaps longer than 50 ms there. Use 25 ms for a fixed 60 Hz run. The columns describe the sender, so a viewer can still pause when there are no rows.

```fish
set trace (mktemp)
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.25 format=png8 seconds=60 --trace 2>$trace
python3 tests/flight_profile.py $trace --gaps-above 50
```

`--gaps-above` selects consecutive completed batches strictly over the threshold in milliseconds. With `--window START END`, both completions must fall within the same selected window in seconds, including the start and excluding the end. `next_ms` can extend beyond that window. It is blank at the end of the trace. The ordinary summary still works on older CSVs.

| Read in this order | Interpretation |
| --- | --- |
| `tick`, `end_ms`, `gap_ms` | The tick that completed the second batch, time since the animation clock started and interval between the two completions. |
| `to_wake_ms` + `work_ms` | These add up to `gap_ms`. The first includes normal pacing, any intervening ticks and time before the closing tick started. The second runs from that wake through the batch flush. |
| `expired_ticks`, `wake_offset_ms` | Whole deadlines the clock passed over between sends, then the closing wake's offset from its most recent nominal deadline. A tiny offset can follow several missed deadlines. |
| `empty_ticks`, `skipped_ticks`, `shm_waits` | Ticks that ran without a batch. The latter two count intentional adaptive skips and waits for release of a shared image within those ticks. |
| `write_ms`, `place_wait_ms` | Separate parts of `work_ms` on the closing tick. The first covers transfer. The second measures the [optional wait](rust-field.md#timing-png8-placements) before placement, including any late wake. It is blank on traces without `place_wait_us`. |
| `write_cpu_ms` | Thread CPU spent on the closing tick's transfer. Compare it with `write_ms`, which includes time waiting. |
| `paint_ms`, `paint_cpu_ms`, `encode_ms`, `encode_cpu_ms` | Elapsed and thread CPU times credited to the worker between the two completions. Jobs count when their uploads start, including uploads later canceled. Work can begin before the gap. Never add it to the elapsed split. |
| `worker_misses`, `encoded_after_miss_ms` | How many due checks found no new image and, for an isolated miss, [how soon encoding finished](#when-did-encoding-finish-relative-to-the-missed-tick). Older traces leave both blank. |

The [one-pane comparison](rust-field.md#compare-placement-times-in-one-pane) applies this split to the longest gap over 50 ms between **fresh images**. A resize that reuses an image counts as a batch for `--gaps-above`, but still leaves the comparison waiting for the next fresh image. The two reports agree when every batch places a new image, as in the [90-second example](#ninety-seconds-at-the-phone-settings).

The raw CSV appends `scheduled_us`, `wake_us`, `expired_ticks` and `shm_waits`. The first two are timestamps. The counters are cumulative. For [capped Filtered uploads](rendering-decisions.md#pacing-between-ticks), `wake_us` includes the deliberate wait for the byte budget, so a large offset can be intentional. A late wake can follow input handling, resizing, previous work or scheduling delay. The split alone cannot pick a cause.

**Check with a known hold.** In the simulated terminal below, the reader waited 90 ms before releasing the second image. The longest gap lasted 116.638 ms. Five ticks waited for release and zero deadlines expired. The closing tick took 0.078 ms. By contrast, the [45-second field trial](rust-field.md#same-flight-with-smaller-maps) recorded two expired deadlines and no shared-image waits in its longest gap. Both had short closing ticks.

```fish
python3 tests/terminal.py --rust --check-trace --check-motion --pane 128x36x8x16 --seconds 1.55 --shm-reader delay scene=field seed=3 mode=filtered format=auto scale=0.375 fps=60
```

### When did encoding finish relative to the missed tick?

**Check the time of the event as well as the amount of work.** A worker can start late or lose time while the OS runs another thread. In the [earlier tablet traces](tablet-resolution.md#did-the-sender-hold-the-rate), the duration alone left us guessing whether a short wait would help.

The [sender](../rust/terminal/src/bin/hubble-hd/present.rs) records `worker_miss_us` just after it checks for a due replacement and gets none, including any wait already allowed. `worker_misses` is cumulative. The [paint thread](../rust/terminal/src/bin/hubble-hd/paint.rs) timestamps the end of encoding. The trace records that instant as `encoded_us` when the composite is placed. Both timestamps use the same animation clock, start at zero and keep their previous value until the corresponding event.

The [gap report](../tests/flight_profile.py) subtracts the missed check time from the next image's encoding time. It requires one intervening tick, one worker miss on that tick, no resize and one fresh composite. A negative result is possible because the worker still has to pass the result to the writer after encoding. A blank means there is no unambiguous pair. The [phone comparison](../tests/phone_handoff.py) counts results from zero through 5 ms for unpaced inline PNG8. The worker can finish inside that window and still deliver too late.

**Private terminal, 22 December 2026.** A short check of the 30 Hz standard tablet setting placed 39 images. A four-second check at 0.5625 and 60 Hz placed 236. Neither had a miss. We then deliberately raised the scale to 1 at 60 Hz on the same 1600 × 2160 pane. The two-second run placed 108 images in 120 ticks, starting at tick 6. All 383 decoded images across the three runs matched their trace checksums. No Rex client participated.

There were seven missed checks at full scale. The final one came on the last tick. Of the [six completed gaps](data/worker-gaps.csv), four images finished encoding 0.150–1.287 ms after the check. Two took 5.428 and 6.595 ms. The six writes took 3.26–3.53 ms each. A 2 ms wait and a 5 ms wait would cover the same four encoding timestamps. We did not wait in either case. Keep immediate polling until ordinary pane sizes show enough close misses to justify testing a wait. Check the following interval and dismissal latency too.

```fish
set work (mktemp -d)
python3 tests/terminal.py --rust --expect-timer --check-motion --check-trace --save-trace "$work/load.csv" --pane 80x54x20x40 --seconds 5 scene=field seed=3 fps=60 scale=1 format=png8 palette=standard crowd=0.5 seconds=2
python3 tests/flight_profile.py "$work/load.csv" --check-poses 60 1 --gaps-above 25
```

Scheduling varies by run. Use `--gaps-above 0` to include shorter intervals. Check the last raw row's cumulative count for misses after the final placement.
