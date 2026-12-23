# Does the motion look uneven without live delivery?

In the [second iPad pair](rex-shared-png8.md#shared-first-on-the-ipad), both 30 Hz flights looked jittery, possibly more at the beginning or in the middle. The shared flight still had substantially steadier sender intervals. To isolate the size of each step in the animation, we made two six-second clips that play entirely from memory.

## What the viewer saw

**On the iPad, the viewer reported no jitter in either stretch at either rate.** On 22 December 2026 the opening (seconds 2–8) and middle (12–18) looked smooth at both 30 and 60 Hz. We have a visual report only. The viewer didn't send the browser's rate or gap counters. The last ten seconds of the field flight weren't in these clips.

The 30 Hz sequence can look smooth at this scale. Doubling the rate would double the image traffic for little demonstrated benefit here. The browser downloaded the whole clip before playing it. That changes the timing, image handling and scaling as well as the network load. We then tried [three ways to play the same pictures in Rex](#what-the-ipad-viewer-saw-in-rex) at 30 Hz.

## What to watch

Start with **Opening** at 30 Hz and track a small galaxy as it approaches. Play the same stretch at 60 Hz, then try **Middle**. Switching stretches clears the table and releases the previous clip. The player makes one download per selection, about 15 MB for the opening and 18.6 MB for the middle. It never needs a Rex session. Tap the picture or press Escape to stop.

Check the reported rate and longest gap before judging either clip. The page counts canvas updates. A browser callback can run on time even if a display misses an image.

| Observation with steady browser timing | What it would suggest |
| --- | --- |
| Both rates look smooth | Investigate live delivery, client decoding and presentation. The browser also scales and displays the image differently from Rex. |
| Only 60 Hz looks smooth | The spacing between camera positions at 30 Hz may be visible. Check a higher cadence with a measured traffic budget. |
| Both rates show a jump at the same camera time | Inspect that part of the source animation, in particular small bright objects, fades and overlapping layers. |
| The result varies between repeats | Look for timing changes before attributing a difference to the picture. |

If the page reports late updates, the browser itself is a possible source of uneven motion.

## What the images show

We painted a complete sequence of 898 camera positions with seed 3, Filtered, normal speed, detail 2, 30 Hz and scale 0.25. The 1600 × 2160 pane produces a 333 × 450 raster after the field’s pixel limit. The resulting PNGs totaled **68,574,773 bytes**, and the Kitty inline uploads totaled **91,746,277 bytes**. Each total matches both corresponding iPad runs. This is an offline reconstruction with all due portraits prepared before painting. The original reports give only aggregate counts and agreement within each pair. They cannot verify individual images against this replay.

| Camera seconds | PNGs | Mean absolute channel change per step | Pixels changing per step |
| --- | ---: | ---: | ---: |
| 0–10 | 300 | 1.69 | 21.0% |
| 10–20 | 300 | 2.24 | 28.7% |
| 20–30 | 298 | 4.15 | 44.2% |

**The largest whole-image change occurred at 25.7 seconds.** Every step changed the image. For each step with five neighbors on either side, the mean absolute change was at most 1.021 times the median of those eleven steps. There was no large, isolated jump in this measure. A small object can still flicker or move unevenly without changing the average much.

The clips sample seconds 2–8 and 12–18. The 60 Hz version adds a separately rendered image between each pair of 30 Hz poses. At 30 Hz we show every other image, starting with the same one. This holds the camera speed, palette and scale fixed.

| Clip | Mean change at 30 Hz | At 60 Hz | PNG bytes at 30 Hz | At 60 Hz |
| --- | ---: | ---: | ---: | ---: |
| Opening | 1.70 | 0.92 | 11,714,100 | 23,430,026 |
| Middle | 2.31 | 1.32 | 13,063,365 | 26,123,609 |

Smaller changes at 60 Hz cost about twice as many PNG bytes if sent as individual images. The browser can reuse a preloaded sequence. An endless live saver still needs to send new images.

### How we counted

The [table](data/tablet-motion.csv) groups images by nominal frame number divided by 60, including the start and excluding the end. Each clip includes both the 30 Hz subset and the denser sequence as separate rows. Within each row, compare consecutive pairs whose two images are inside the window. This leaves out the boundary pair. The [sender report](rex-shared-png8.md#was-the-beginning-less-regular) keeps boundary gaps because those can contain a stall.

Decode each indexed image with the [PNG reader](../tests/png8_reader.py). Map each index through the fixed palette. Take absolute differences for all red, green and blue channels on the 0–255 scale, then average over all channels and pixels in the image. Average the resulting numbers across steps. For the changed-pixel fraction, compare the palette indices at the same pixel in successive images. The peak timestamp refers to the second image in the pair.

## Can Rex play the same frames from memory?

[Kitty animation frames](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-animation-frame-data) can travel in advance. [Animation controls](https://sw.kovidgoyal.net/kitty/graphics-protocol/#controlling-animations) can then select a frame or start a sequence with a delay on each frame. [Rex for Mac preview.19](https://www.superlogical.com/rex/changelog#mac-0.1.0-preview.19) mentions animation support. The iPad viewer saw motion with both methods. We don't know the actual display rate.

Use [the clip builder below](#build-a-local-copy) first. From the worktree in the Rex pane being watched, point [the test](../tests/rex_motion.py) at the local clip. The file stays on the computer hosting Rex. Allow about 26 seconds. Use an unmetered link. A key, click or resize stops the test.

```fish
python3 tests/rex_motion.py --observe "$scratch/site/middle.bin"
```

**Look for two three-second passes per label.** A return to the start halfway through each six-second stretch is intentional. Each uses camera positions from seconds 12–15 twice at 30 Hz, a 333 × 450 image and one row for the label. `opening.bin` uses seconds 2–5. Use `--reverse` to reverse the order. Leave off `--observe` for a visual check without reading the Mac's network counters or logs.

| Label | What Hubble sends during playback | PTY bytes for Middle |
| --- | --- | ---: |
| Live PNG | One full PNG, placement and image swap per update | 18,961,575 |
| Frame numbers | One selection per update using the 90 loaded frames | 4,662 |
| Rex clock | One request for two loops with 33, 34, 33 ms gaps | 29 |

**The two cached passes share a 9,482,163-byte preload.** That includes the commands to transmit 90 PNGs and set the first gap. Each full pass through the 90 unique images uses 7,079,856 bytes of PNG before Base64. At four bytes per pixel they would take 53,946,000 bytes in memory if stored together. Actual client storage is unknown. The sender reconstructs the palette indices before the timer starts and uses Python zlib to make identical PNGs for all three passes. This isolates the timing of transfers from the Rust painter. All 90 source checksums for each clip matched the Rust replay. The encoded lengths can differ from Rust's. The table uses 80 columns, 54 rows and six-digit image IDs. Titles, setup of the cached placement and cleanup are outside the playback byte counts.

**Look for a still frame before judging smoothness.** If selection works but the clock stays still, assume terminal playback is unavailable for this test. If only Live PNG stutters, investigate per-frame uploads, decoding and their timing. If both sender-driven modes stutter and Rex clock moves smoothly, the timing of small commands could matter too. Watch for a missed restart, late stop or motion slower than six seconds. An endless flight will still need to load new pictures. A short loop cannot establish that it can do so without interrupting playback.

`--observe` reports [the whole Mac Rex Tailscale helper](rex-traffic.md#does-ssh-change-the-path) once for the run, including setup. Playback rows use only complete sample intervals within each pass. The load row includes two seconds for settling and extends to the samples on either side. Bytes can still arrive late. Don't add these rows to the total. It checks the server, process and app set at both ends. A new stream request, background activity or multiple viewers make attribution uncertain. The display clock is never inferred from the byte counts.

### Can a rolling buffer hide a sender pause?

```fish
python3 tests/rex_motion.py --buffered "$scratch/site/middle.bin"
```

Compare Live PNG with Buffered PNG on the same unmetered connection. Both deliberately pause the sender for 200 ms at seconds 1, 2, 3 and 4 and catch up. Expect one restart at 3 seconds. Watch for freezes at 1, 2 and 4 seconds, a missing restart, a blank frame or a late finish. Use `--reverse` if the result looks order dependent.

Buffered PNG loads 45 acknowledged frames before starting the viewer clock in loading mode (`a=a,s=2`). It appends full PNG8 frames with 33/33/34 ms gaps, omitting the frame number, and deletes the oldest frame (`d=f,r=1`) once the sender estimates it has been gone for half a second. Deletion renumbers the remaining frames. We have no viewer cursor. A slow viewer could lose a frame it still needs. With successful retirement, at most 61 frames occupy about 34.9 MiB of decoded RGBA before overhead. [Rex for iOS build 1942](https://www.superlogical.com/rex/changelog#ios-0.1.0-1942) describes a fix for a historical 64 MiB snapshot failure when opening a terminal with large images. That does not establish a current animation memory limit.

In a private Mac Rex pane the longest sender gaps were 247 ms live and 251 ms buffered. All 45 preload replies arrived. The two passes still sent about 19 MB each including preload. This tests timing, not compression. On the iPad at 1600 × 2160, Buffered PNG looked less choppy but sped up slightly after an initial pause. Both passes had four late writes, with longest gaps of 234.60 ms live and 234.47 ms buffered. The buffered total was 18,969,182 PTY bytes including load, compared with 18,961,755 live. The 2.11 s load included a deliberate two-second settling pause. We have no measured viewer clock.

### Does a refill burst cause the speedup?

```fish
python3 tests/rex_motion.py --refill "$scratch/site/middle.bin"
```

Both passes now load their own 45-frame prefix. Both hold the first picture for a second before starting the same 30 Hz viewer clock. Burst refill sends up to seven scheduled updates together after each injected pause. Paced refill spaces write starts at least 25 ms apart so the sender recovers over about 0.6 s. Both use the same append and delete commands. Changes in viewer speed could reflect how Rex processes those commands. The first artificial stall happens one second into motion, so a speedup before then needs another explanation.

A private Mac Rex run sent 14,128,319 playback bytes per pass, with four late writes each. Sender p95 interval error fell from 29.99 to 8.42 ms while the longest gaps stayed similar (236.10 and 233.86 ms). Watch for a speedup after motion begins, especially at seconds 1, 2 and 4. The restart at 3 seconds is intentional. Keep this out of the saver unless the viewer benefit is clear. A longer trial would need to check drift, dismissal and clearing and refilling on resize.

#### Recorded refill comparison

In one iPad recording the viewer leaned toward Paced refill. We matched the grayscale pane below the label to each of the 90 Middle source images by normalized correlation at decoded video timestamps. Minimum winning correlation was 0.986. We counted each pose once per loop, unwrapped the intentional restart, and excluded the initial still and final hold from timing.

| Recorded motion | Burst | Paced |
| --- | ---: | ---: |
| First change to final pose | 5.518–10.463 s | 15.182–20.050 s |
| Distinct poses seen in loops 1 + 2 | 74 + 48 | 67 + 69 |
| Longest interval between changes | 92 ms | 50 ms |
| Advances of at least three poses | 16 | 12 |
| Largest advance | 5 poses | 7 poses |

Paced showed more of the second loop, but at 17.315–17.365 s it went from pose 63 to 70. Both advanced from pose 1 to 179 in under five seconds instead of the intended 5.93 s. The sender requested 30 Hz, yet both recordings show acceleration. The two moving spans had 207 and 210 capture intervals respectively. Variable capture timing can hide displayed images. These counts cannot isolate Rex from the recorder or locate dropped frames.

Keep this experimental. Before adding more buffering, compare the same clip fully preloaded with no append or delete commands. Check whether it also reaches the end early. That would help separate playback clock behavior from the effects of changing the queue.

### Record a longer clock comparison

```fish
python3 tests/rex_motion.py --clock "$scratch/site/middle.bin"
```

Record from before launch until the report appears. Allow about 45–50 seconds on an unmetered connection. The label appears over a one-second still before each pass. Each pass requests six three-second loops at 30 Hz. The top-left number is baked into each PNG and runs from 00 to 89. It resets at each intentional restart. Check how long each loop takes in the recording, especially the first and last. Use `--reverse` to swap order.

**Preloaded** loads 90 images (about 51.4 MiB decoded RGBA) and sends one playback command. **Paced refill** starts with 45 images, then appends and deletes with the same 33/33/34 ms gaps as the control. The four 200 ms sender pauses repeat every six seconds during refill. The control sends nothing during those pauses. Both rely on viewer timing, but the fixed loop uses Kitty running mode and the rolling queue uses loading mode. A difference could reflect the mode, queue changes or transfer load. The sender's 18-second interval alone cannot establish six completed loops.

#### Longer iPad recording, 1600 × 2160

We compared decoded presentation timestamps with the 90 marked Middle images. Normalized grayscale matching of the scene and independent matching of the top-left digits agreed on all 1,542 samples with a visible image. Count repeated poses once per loop. Exclude the deliberate opening still and final hold when measuring moving intervals.

| Observation | Preloaded | Paced refill |
| --- | ---: | ---: |
| First change to last change in recording | 7.812–26.227 s | 29.953–46.402 s |
| Distinct poses recorded per loop | 90, 90, 90, 90, 84 | 82, 76, 66, 80, 86, 81 |
| Advances larger than one pose | 0 | 55 |
| Longest hold during motion | 50 ms | 233 ms |

**Preloaded ran steadily at 24 poses/s.** Complete restart intervals were 3.743, 3.752 and 3.752 seconds. It ended at pose 83 of loop five. This is slower than the requested 30 Hz. It does not establish an iPad-wide limit.

**Paced refill varied in speed.** Successive restart intervals were 2.968, 2.475, 2.152 and 3.110 seconds. At 38.407–38.890 s the scene advanced 34 steps in 483 ms across a restart. It reached the last pose about 1.9 seconds before the image disappeared.

At 44.902–45.135 s, seven samples in a row showed 44 in loop six. That is zero-based pose 494, the last one scheduled before the artificial pause at sender tick 450 (15 seconds plus a 45-frame lead). The next scheduled append is pose 495. This fits a viewer that caught up to the end of the buffer. The sender report gives no timestamp for its 389 ms maximum gap, so we cannot tie that particular gap to the hold. The recording can also miss images.

Keep rolling playback out of the saver for now. The two passes differ in playback mode, traffic and queue changes. To isolate the effect of deleting frames, compare short loading-mode runs with identical appends and either retain or retire old frames, staying within the preloaded memory budget. For steady preloaded playback, test sampling the camera at 24 Hz before assuming a particular device clock.

### Isolate deletion first

Use the same Middle clip on an unmetered link. Record from before launch through the sender report, including the pass labels. Allow about 40 seconds.

```fish
python3 tests/rex_motion.py --deletion "$scratch/site/middle.bin"
```

**Keep → Delete → Delete → Keep.** Each trial starts fresh in Kitty loading mode with 45 acknowledged frames. Both conditions append the same 45 PNGs on the same 30 Hz schedule with no injected stalls. Only Delete sends `d=f,r=1` starting at tick 16 and continuing through tick 89. Each trial plays 00–89 once. The first still and a hold on 89 are intentional. A 4.5-second window allows time for a 24 Hz viewer to finish. The order balances first and last position. Use `--reverse` to swap the two conditions.

Check the interval from 01 to 89, jumps in the counter and holds before 89. Compare the last append times and longest append intervals in the report. The overall write statistics include 45 extra deletion-only ticks in Delete. If speedups appear only with deletion, investigate the viewer cursor during renumbering. If both accelerate, removing frames is unnecessary to reproduce it. Short trials cannot rule out drift over a longer flight. Keep caps retained data at 90 frames (51.4 MiB of RGBA before overhead).

#### Deletion result on iPad, 1600 × 2160

**Playback jumped with or without deletions.** All four trials showed every preloaded pose (00–44) in order. The first missing poses were all in the appended half (45–89). Independent matches of the counter and the galaxy scene, excluding the counter strip, agreed on all 738 recorded samples with the image visible. Sender logs showed no late writes. The final append finished at 1.469–1.471 seconds in every trial. The longest append interval across trials was 39.85 ms.

| Trial | Recorded poses out of 90 | First missing | Largest step | Time 01→44 | Time 44→79 | Last pose |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 Keep | 72 | 46 | 59→65 | 1.668 s | 0.883 s | 89 |
| 2 Delete | 82 | 46 | 74→78 | 1.610 s | 1.133 s | 89 |
| 3 Delete | 66 | 48 | 59→67 | 1.618 s | 0.867 s | 79 |
| 4 Keep | 80 | 45 | 52→56 | 1.702 s | 1.083 s | 89 |

The two segments cover different numbers of camera steps. Normalized to steps per second, the first ran at 25.3–26.7 and the second at 30.9–40.4. These rates describe camera progress, not the number of images displayed per second. At 23.843 s in the recording, trial 3 reached 79 and held it for 63 samples spanning 3.002 seconds. The other three trials held 89 as intended. One early stop cannot establish a deletion bug.

Keep the rolling queue experimental. Capture can omit images, and the sender lacks per-append presentation feedback. The boundary suggests testing when frames become available during loading. Vary the prefix length while holding the clip and deletion policy fixed and see whether the first jump moves with it. The preloaded cadence comparison below is independent.

### Test 24 Hz separately

```fish
python3 tests/rex_motion.py --cadence "$scratch/site/middle.bin"
```

Allow about 50 seconds for two fully preloaded passes. Both request six loops in 18 seconds. The 30 Hz control uses 90 poses (00–89) with gaps of 33/33/34 ms. The 24 Hz pass uses 72 poses (00–71) with gaps of 42/41/42 ms. Sample each from the same 60 Hz source at the nearest available position, rounding ties forward. Both cover three seconds per loop by design. One start command runs each pass with no live updates or deletions during playback. Compare actual time between counter resets and the number of loops completed. A steady rate below 24 Hz is possible if the viewer rounds the requested intervals up.

#### Recorded cadence on iPad, 1600 × 2160

**Requesting 24 Hz did not restore camera speed.** Both preloaded passes advanced one pose at a time. The higher request delivered more poses per second. The lower request came a little closer to the intended flight speed. Neither result justifies changing the live saver.

| Requested | Recorded rate | Mean step | Time for three camera seconds | Poses seen by loop |
| --- | ---: | ---: | ---: | --- |
| 30 Hz | 23.99 fps | 41.69 ms | 3.75 s | 90, 90, 90, 90, 84 |
| 24 Hz | 20.00 fps | 50.00 ms | 3.60 s | 72, 72, 72, 72, 72, 13 |

The galaxy image and counter matched independently on all 1,786 visible recording samples (940 and 846). We excluded the counter strip when matching the scene. From the first change to the last, 442 steps took 18.425 seconds (5.393–23.818 in the recording) and 371 took 18.548 seconds (27.062–45.610). Every observed transition advanced exactly one, including loop resets. Repeated samples are holds. The initial still is excluded. The harness waits another half second after the 18-second sender window before stopping playback. Measured spans therefore need not equal 18 seconds.

Using frame 01 as a common start, the first 18 seconds advanced 432 steps at 30 requested and 360 at 24 requested. That covers 14.4 and 15.0 seconds of intended camera motion. The interval between successive appearances of 01 ranged from 3.743 to 3.760 seconds and from 3.593 to 3.602 seconds respectively. This is steady slowdown rather than the variable progress seen during rolling refill. The earlier preloaded 30 Hz recording also ran at 24 fps.

**Hypothesis to test.** Both mean steps exceeded their requested average by about 8.3 ms. That is consistent with an extra scheduling interval, but two rates cannot identify a timer or display refresh policy. Both passes used one 29-byte playback command after acknowledged preload. This test measures the recording of Rex's animation clock, not the throughput of live PNG updates. To test for timing thresholds, keep the same preloaded images and vary only the requested frame gaps around 33 ms. Measure actual intervals before considering compensation.

#### Repeat with longer preload times

The same 1600 × 2160 iPad comparison reproduced the slowdown. After subtracting the deliberate two-second wait, the two loads took 1.65 and 1.34 seconds, up from 0.18 and 0.14. The upload byte counts were identical across runs. Each playback still used just one 29-byte start command.

| Requested | Recorded changes from 01 to last pose | Recorded rate | Mean step | Excess over request |
| --- | --- | ---: | ---: | ---: |
| 30 Hz | 441 steps in 18.373 s (6.562–24.935 s) | 24.00 fps | 41.663 ms | 8.330 ms |
| 24 Hz | 357 steps in 17.848 s (29.262–47.110 s) | 20.00 fps | 49.995 ms | 8.329 ms |

The two independent matches agreed on all 1,539 image samples. Neither sequence skipped a counter value. Intervals from 01 to the next 01 were 3.743–3.752 s and 3.593–3.610 s. The last visible poses were 82 and 70 in the fifth loop. Preload time alone does not explain the steady slowdown. These measurements reproduce two timing points on one setup. They do not establish a fixed overhead at other requested rates.

### Sweep frame delays with fixed images

```fish
python3 tests/rex_motion.py --sweep "$scratch/site/middle.bin"
```

Record the labels and sender report on an unmetered connection. Allow about 80 seconds. Each six-second pass preloads the same numbered 00–44 sequence, requests more loops than can fit and sends no further commands during the timed window. The labels are mean requested delays in milliseconds. The triples 17/16/17, 33/33/34 and 42/41/42 implement fractional averages. The other requests are constant 25, 32, 34 and 50 ms. This varies the speed of the same images intentionally.

Compare measured intervals with request plus 8.33 ms. The 25 ms request would play at 30 fps under that hypothesis. If 32 and 34 ms both produce the same interval, or there is a large jump between them, investigate scheduling thresholds. Check the fixed integer cases separately from mixed delays. Keep compensation out of the live saver until the mechanism and applicability to that path are known.

#### Seven delays on the iPad, 1600 × 2160

**25 ms produced 29.99 fps. A fixed extra 8.33 ms does not explain the sweep.** Increasing the request from 32 to 34 ms barely changed the measured period. Both constant requests and the mixed 33⅓ ms request produced about 24 fps. The corresponding fixed-delay predictions are 24.79, 23.62 and 24.00 fps respectively.

Each pass loaded the same 4,837,363 PTY bytes in 2.09–2.12 seconds including the two-second pause. Rex acknowledged all 45 frames before a single 30-byte start command. Independent scene and counter matches agreed on all 2,043 visible samples. Each transition advanced by one, including 44→00. We timed the first visible 01 through the final change. The harness allows half a second after the six-second window before stopping the animation.

| Requested ms | Recording seconds | Steps | Mean ms | Mean fps | Fitted ms | Fitted fps |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 16.67 | 4.910–11.213 | 252 | 25.01 | 39.98 | 24.99 | 40.02 |
| 25.00 | 14.415–20.850 | 193 | 33.34 | 29.99 | 33.34 | 29.99 |
| 32.00 | 24.010–30.462 | 155 | 41.62 | 24.02 | 41.68 | 23.99 |
| 33.33 | 33.622–40.083 | 155 | 41.69 | 23.99 | 41.69 | 23.99 |
| 34.00 | 43.335–49.712 | 153 | 41.68 | 23.99 | 41.68 | 23.99 |
| 41.67 | 53.080–59.332 | 125 | 50.01 | 19.99 | 50.02 | 19.99 |
| 50.00 | 62.508–68.970 | 111 | 58.21 | 17.18 | 58.35 | 17.14 |

Mean fps divides steps by elapsed time. Fitted fps uses the reciprocal of the least-squares slope of the first recorded timestamp of each successive pose against its step number. This limits the influence of where the recorder sampled the first and last changes. For 25 ms, four complete returns to 01 took 1.500, 1.500, 1.502 and 1.500 seconds. The individual recorded intervals ranged from 25 to 43 ms. An accurate average does not establish perfectly uniform presentation.

The fitted periods are close to 3, 4, 5, 5, 5, 6 and 7 multiples of 8⅓ ms. This suggests discrete timing steps. It does not identify a display refresh rate, a particular scheduler or a bug in Rex. This was one ascending sweep on a single setup. A useful follow-up is to bracket 25 ms with adjacent integer requests in reverse order and compare another viewer. Keep 25 ms as a candidate for this preloaded iPad path only. The live Rust saver controls its own placement timing.

#### Does 25 ms also work while adding and deleting frames?

The preloaded sweep identified a candidate delay. Rolling playback has a different failure mode. A viewer that honors 25 ms exactly consumes 40 poses per second while we add only 30. Even without stalls, a 45-frame head start would disappear in about 4.5 seconds. Conversely, at 24 poses per second the sender can start deleting unseen frames once the viewer falls more than 15 poses behind. We have no viewer cursor.

Record the whole pane from before launch through the report on an unmetered connection. Allow about 45 seconds and 114 MB of terminal output. Use the same clip as the sweep.

```fish
python3 tests/rex_motion.py --rolling "$scratch/site/middle.bin"
```

The first pass requests 33/33/34 ms, the second 25/25/25 ms. Add `--reverse` to swap them. Each starts with 45 acknowledged frames and plays in loading mode (`s=2`). Both send the same six repetitions of 00–89, append 495 frames and retire the oldest frame 524 times. The sender schedules 30 updates/s and delays ticks at 1, 2, 3 and 4 seconds of each six-second segment by 200 ms. Recovery spaces writes at least 25 ms apart, independently of the viewer delay.

Measure successive returns to the same pose (target 3 seconds), missing poses, long holds and catch-up after pauses. Compare the opening to the last two loops. A matching average can hide waits at the tail. Treat the recording as sampled presentation and keep the live saver unchanged.

The private Mac Rex pane acknowledged both prefixes and completed 540 writes per pass in 18.00 seconds each. Both sent 52,025,545 bytes after preload and had 12 late intervals, longest 233.75 and 233.88 ms respectively. The offline test checks both orders and compares the commands after removing the animation delays. These checks establish sender behavior only.

#### Rolling playback on the iPad, 1600 × 2160

**Keep 25 ms out of the saver.** It produced 29.99 fps in the preloaded sweep. With rolling refill it ran ahead and then paused repeatedly. The 33⅓ ms pass also advanced unevenly, but had much shorter holds.

Both passes sent 52,025,545 bytes after preload in 540 writes over 18 seconds. Sender p95 interval error was 9.15 / 10.65 ms, longest interval 235.35 / 234.81 ms, with 14 / 17 late intervals including the 12 deliberate pauses. The largest recorded hold exceeded either sender gap.

| Viewer request | Visible poses of 540 | First 01 to final 89 in recording | Consecutive returns to 01, seconds | Longest interval between changes |
| --- | ---: | --- | --- | ---: |
| 33⅓ ms | 505 | 5.085–22.317 s | 3.160, 2.552, 2.983, 2.843, 3.035 | 51.7 ms |
| 25 ms | 474 | 26.868–43.333 s | 2.360, 2.618, 2.950, 3.027, 2.718 | 458.3 ms |

Independent counter and scene matches agreed on all 846 and 806 visible samples. We unwrapped 89→00 to count poses from zero across six loops. Both reached pose 539. The totals include the initial 00. Interval measurements exclude the opening and final holds. A pose absent from the recording may have been missed by the recorder or the viewer.

At sender tick *t* we append pose *t* + 45. If the viewer catches up while that append is delayed, it can wait on *t* + 44. All four recorded holds over 250 ms occurred at exactly those boundaries in the 25 ms pass.

| Delayed tick | Last available pose | Counter | Recording interval, seconds | 25 ms hold | 33⅓ ms interval across same boundary |
| ---: | ---: | ---: | --- | ---: | ---: |
| 210 | 254 | 74 | 33.755–34.097 | 342 ms | 42 ms |
| 300 | 344 | 74 | 36.748–37.207 | 458 ms | 17 ms |
| 390 | 434 | 74 | 39.767–40.025 | 258 ms | 42 ms |
| 450 | 494 | 44 | 41.750–42.100 | 350 ms | 33 ms |

The recording continued to sample the same pose through each hold, with no sample gap above 50 ms there. This is consistent with exhausting the buffer. We cannot see the actual playback cursor, the arrival time of each append or how much of the wait came from the client, transport or scheduling. A larger preload could postpone exhaustion while increasing memory and startup costs. Keep live placement as the default. Use the standalone probe below to compare viewer clocks before spending more on rolling playback.

#### Separate viewer check

The [standalone probe](../tests/kitty_cadence.py) replaces the galaxy clip with 45 tiny indexed PNG counters and removes all refill traffic. The [Mac counter results](rex-cadence.md#mac-counter-results) were 28.84 fps at 33⅓ ms and 39.25 fps at 25 ms. The [matching iPad counter](rex-cadence.md#ipad-counter-results) measured 23.95 and 29.99 fps. The [iPhone counter](rex-cadence.md#iphone-counter-results) measured 19.99 and 29.98 fps with every intermediate number present. The smaller iPad frames reproduced the earlier galaxy rates without refill traffic. Keep the 25 ms compensation out of the saver.

### Live PNG versus explicit selection on two mobile viewers

On 23 December 2026, both recordings showed fewer long gaps when the Mac selected preloaded frames. This is a useful control for separating the cost of delivering images from the cost of advancing the display.

```fish
python3 tests/rex_motion.py --selection ~/.local/share/caddy-sites/hubble.zoinks.dev/field/motion/middle.bin
```

Each viewer used built-in Tailscale to the Mac. Each pass requested four loops of the same 90 marked 333 × 450 PNGs at 30 Hz, with no injected stalls. Live went first. The second pass preloaded the images, stopped automatic animation and sent one `a=a,c=N` command per tick. The Mac controlled both timelines. Use `--reverse` to check for order effects.

| Viewer and pane | Mode | Recorded poses of 360 | Recorded gaps over 50 ms | Longest recorded gap | Sender p95 interval error |
| --- | --- | ---: | ---: | ---: | ---: |
| iPhone 1.0.3, 1219 × 2070 | Live | 353 | 25 | 100 ms | 14.31 ms |
| iPhone | Select | 359 | 1 | 76.7 ms | 1.08 ms |
| iPad 1.0.4, 1600 × 2160 | Live | 356 | 8 | 75 ms | 10.35 ms |
| iPad | Select | 360 | 0 | 50 ms | 1.26 ms |

The [counter trace](data/rex-selection.csv) records the first video timestamp of each distinct pose. Read the two decimal digits at the top left of the image using the 3 × 5 templates in `mark_pose`. Sampling one pixel either side on the diagonal gave the same results. Collapse consecutive repeats and unwrap 89 → 00. No undecodable samples intervened. Subtract consecutive timestamps within a pass and divide by 600 for seconds. Exclude the first 00 → 01 interval for selection because 00 was already visible during setup. Count strictly over 30 timestamp units. Restricting both modes to poses 30–329 still gives 22 versus zero long gaps on iPhone and seven versus zero on iPad.

Xcode recorded one pair per viewer. A notification appeared above the iPhone counter. Missing poses could reflect capture sampling. These observations cannot separate network, decoding, display scheduling or recording effects. Both devices had different app versions. No network throughput was measured here.

**The loop saves bytes by reusing pictures.** Live wrote 37.89 MB to the PTY per pass. Selection wrote 9,474,552 bytes to preload, then 9,324 bytes during playback. The Mac received all acknowledgements in about half a second, followed by a two-second settling pause. A continuous flight needs a new image every tick. Next, compare live delivery with explicit selection while replacing already displayed frames in a bounded set. Keep the camera and total unique images identical. Check for visible changes during replacement and account for every refill byte before changing the saver.

### Explicit selection while replacing frames

On 23 December 2026, a 45-slot ring delivered all 360 requested poses in order in both recordings. The iPad had fewer long holds. The iPhone had more. Keep this experimental.

```fish
python3 tests/rex_motion.py --ring ~/.local/share/caddy-sites/hubble.zoinks.dev/field/motion/middle.bin
```

The same two viewers, versions, panes and 30 Hz clip as above ran live first. The Mac preloaded 45 frames (25.7 MiB decoded RGBA), waited two seconds after acknowledgements and displayed frame 00 for one second. Each tick selects slot 1–45 in order. Ticks 1–315 also overwrite the slot just left with a full PNG needed 44 ticks later. The selector and replacement share one outgoing batch. The last 44 ticks only select. No automatic animation or frame deletion is needed during playback.

| Device | Mode | Observed poses | Gaps >50 ms | Longest | Sender p95 interval error |
| --- | --- | ---: | ---: | ---: | ---: |
| iPhone | Live | 358 | 17 | 83.3 ms | 14.95 ms |
| iPhone | Ring | 360 | 30 | 68.3 ms | 15.46 ms |
| iPad | Live | 356 | 8 | 258.3 ms | 16.18 ms |
| iPad | Ring | 360 | 1 | 58.3 ms | 10.00 ms |

Use the [ring counter trace](data/rex-ring.csv) with the same 600 Hz procedure as above. Exclude the opening hold for ring mode. The iPad live recording showed pose 85 in 14 consecutive samples from 5.010 to 5.227 s before pose 86 at 5.268 s. The corresponding Mac writes completed 31 ms apart. This rules out a sender pause of that length. The recording cannot locate the delay downstream.

For intervals within poses 1–315, mean absolute error from 33⅓ ms went from 11.99 to 13.08 ms on iPhone and 5.65 to 3.23 ms on iPad. During the final selection-only stretch (316–359), all 43 recorded iPhone intervals were exactly 20 video time units. The iPad had 40 of 43 within one unit of target. The tail is short and always comes last. It suggests refill work matters, without isolating the cause.

Ring mode used 4,837,363 preload bytes and 33,071,870 playback bytes at the PTY, essentially the same total as 37.89 MB live. No wire traffic was measured. The fixture repeats but sends a full image for every pose. It excludes rendering cost. A 90-pose repeat cannot detect substitution of an identical image from a previous loop.

Next isolate the timing of replacement. Keep all 315 uploads and the same slots, send the selection on the deadline, and start the replacement halfway to the next deadline. Record missed deadlines separately and reverse the order before recommending a change. One pair per device is insufficient to set a default.

### Does waiting half a tick before uploading help?

On 23 December 2026 the delay reduced long holds in both recordings, but it also cost sender headroom and made typical iPad timing less accurate. Keep the current saver defaults.

```fish
python3 tests/rex_motion.py --phase ~/.local/share/caddy-sites/hubble.zoinks.dev/field/motion/middle.bin
```

Both passes preload 45 frames, then issue 360 selections and 315 separate replacement writes. The immediate control now uses separate writes too, unlike the earlier combined ring batch. Each pass used 4,837,363 preload and 33,071,870 playback PTY bytes. Both deadlines use the same 30 Hz timeline. The delayed upload targets 1/60 s after the scheduled selection. A late write does not move future deadlines. Run with `--reverse` for delayed first, as on iPad. The iPhone ran immediate first.

| Viewer | Refill | Observed poses | Holds >50 ms | Longest | Mean absolute timing error during refill | Uploads past next deadline |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| iPhone | Immediate | 335 | 35 | 200 ms | 15.07 ms | 0 |
| iPhone | Delayed | 355 | 24 | 68.3 ms | 13.21 ms | 10 |
| iPad | Immediate | 358 | 8 | 66.7 ms | 4.34 ms | 0 |
| iPad | Delayed | 357 | 5 | 75 ms | 6.74 ms | 8 |

[Recorded changes](data/rex-phase.csv) use the same 600 Hz timebase. Skip the initial 00 → 01 setup interval on both passes. For mean error take each observed interval wholly within unwrapped poses 1–315 and measure its absolute distance from 33⅓ ms. Missing values may reflect recording. No long holds occurred in the selection-only tail. Median time from selection write completion to upload start was 0.002 ms for both controls, 16.97 ms for delayed iPhone and 16.67 ms for delayed iPad. The worst delayed upload ended 13.37 and 30.95 ms past the next deadline respectively.

One pair per device leaves substantial run-to-run uncertainty. The immediate iPhone control was much worse than the prior combined ring run. The iPad had fewer large holds with delay but less regular motion overall. If pursuing this design, compare an earlier upload offset with immediate writes in both orders on the same viewer. Retain the deadline counts alongside the recording. There is no evidence yet for a universal 16.7 ms setting.

### Eight milliseconds versus immediate refill

On 23 December 2026 all four passes completed every upload before the next scheduled selection. Both controls were also more consistent than the preceding immediate runs. Use the paired comparisons below. Comparing the two delayed runs across recordings would confound offset with changing conditions.

```fish
python3 tests/rex_motion.py --phase8 ~/.local/share/caddy-sites/hubble.zoinks.dev/field/motion/middle.bin
```

As in the half-tick experiment, the Mac sent 360 selections and 315 uploads as separate writes, 33,071,870 playback bytes plus 4,837,363 preload bytes each time. This time the iPhone ran delayed first (`--reverse`) and the iPad ran immediate first. The delay targets 8 ms after each scheduled selection. Median measured separation from selection completion to upload start was 8.014 ms on iPhone and 8.002 ms on iPad, versus 0.002 ms for both controls.

| Viewer | Offset | Recorded poses | Holds >50 ms | Longest | Mean absolute error during refill | Least time left before next deadline |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| iPhone | Immediate | 359 | 16 | 68.3 ms | 10.30 ms | 3.00 ms |
| iPhone | 8 ms | 358 | 10 | 83.3 ms | 12.40 ms | 7.48 ms |
| iPad | Immediate | 360 | 1 | 58.3 ms | 3.63 ms | 4.80 ms |
| iPad | 8 ms | 358 | 1 | 66.7 ms | 1.88 ms | 8.90 ms |

[Counter trace](data/rex-phase8.csv) uses the same recording and interval rules as the half-tick trial. During refill, the iPad recorded 250 of 312 intervals within one 600 Hz recording unit of target with delay, versus 199 of 314 immediately. The iPhone moved the other way, 90 of 312 versus 135 of 313. No pass had a long hold in the selection-only tail.

The delayed iPhone pass had fewer long holds but worse average error and a longer maximum. Both devices showed fewer distinct poses with delay. With only one pair per device, retain immediate writes as the control and avoid changing the saver. Test repeated orders on the same viewer before tuning to a single threshold.

### What the iPad viewer saw in Rex

**Live PNG and Frame numbers both looked smooth. The viewer noticed a possible stall in Rex clock and otherwise described smooth motion.** This was one run in that order on 22 December 2026, using Middle in a 1600 × 2160 pane. The report doesn't locate the hesitation or confirm the restart count or exact speed. The test requests a jump back to the beginning at three seconds.

| Six-second pass | Sender p95 interval error | Longest sender gap | PTY bytes | Mac helper out during playback |
| --- | ---: | ---: | ---: | ---: |
| Live PNG | 7.64 ms | 51.24 ms | 18,961,755 | 27.636 Mb/s |
| Frame numbers | 1.89 ms | 36.26 ms | 4,662 | 0.037 Mb/s |
| Rex clock | One command | — | 29 | 0.001 Mb/s |

The [recorded counters](data/rex-ipad-playback.csv) cover one app on [built-in Tailscale](rex-traffic.md#does-ssh-change-the-path) at both checks, with no new data connections logged. The helper sent 30,871,631 bytes in 26.008 s overall. The playback rates above use 4.993, 5.000 and 5.000 seconds of complete samples respectively. The last window had just 468 outbound bytes. A possible pause in the final pass is worth investigating even with very little traffic. We can't line it up with a window or say whether Rex missed a frame.

**Count the initial transfer.** Rex acknowledged the 90 frames in about 0.68 s. The test waited two more seconds before continuing. The helper sent 10,291,892 bytes in the 4.003 s around that step. Acknowledgements tell us what the server accepted. They don't tell us when the tablet was ready.

| PTY bytes for the same pictures | First 90 | 90 more, repeating the first 90 |
| --- | ---: | ---: |
| Live PNG | 9,480,865 | 9,480,890 |
| Load once, then send frame numbers | 9,482,163 + 2,331 | 2,331 |

The first pass through the pictures cost **3,629 more bytes** using frame numbers. The savings came on the repeat. The live total is 180 bytes larger than the example above, consistent with one more digit per placement for the cell dimensions. Only the first live update omits a 25-byte delete. Both methods exclude titles, setup of the cached placement and cleanup. Network sample windows have different boundaries, so the table compares terminal bytes only.

**Use preloading for repeatable clips.** The endless field needs another picture at each step. A short loop makes a good playback check, but its steady traffic after loading says little about the cost of that next picture. The [longer live trials](rex-shared-png8.md#what-the-ipad-viewer-saw) also varied between runs. This six-second sample can't settle the choice of delivery method.

### What we verified on the Mac

On 22 December Rex server `1.1.0-snapshot.3642` in a private session acknowledged the base image and every appended frame up to 90. It returned the frame numbers. A smaller test returned an error for a missing image. Selecting frame three in a two-frame image was just as silent as a valid selection. Even an error-free exchange can't establish that a viewer displayed the frames.

At 1600 × 2160 with no graphical app attached the private server accepted the complete test. Loading took about 0.19 s before the two-second pause. A separate key test restored the terminal. The first Python timer had 8.15 ms p95 interval error sending live images and 8.32 ms selecting frames. The latter should have been cheap. On an empty pseudo-terminal, 36 intervals at 30 Hz produced 9.38 ms p95 error with `select` and 2.07 ms with `poll`. Switching to `poll` gave 1.98 ms across 179 intervals between frame selections in a separate test terminal. Its longest interval was 36.08 ms. Those are command timings. The initial private Rex run used the old timer, and we verified the replacement separately without Rex.

## Can the next image arrive before placement?

**Keep immediate placement.** In a local test terminal, giving each transfer up to 16 ms improved typical timing a little in both orders. It added about 14 ms between a scheduled tick and placement. All four flights already kept every interval under 50 ms. The [8 ms iPhone comparison](rendering-decisions.md#did-the-iphone-viewer-see-a-difference) hadn't shown a visible advantage either.

The Rust saver [uploads a hidden image](../rust/terminal/src/bin/hubble-hd/present.rs) while the last image stays visible. With `place_ms=16` it waits until at least 16 ms after the scheduled tick to send the small placement command. A long write can use the entire allowance. The next image can be painted during the wait.

| In order | Reader p95 error | Reader p99 error | Longest reader gap | Mean tick to placement at sender |
| --- | ---: | ---: | ---: | ---: |
| Immediate | 2.29 ms | 5.19 ms | 47.94 ms | 3.37 ms |
| 16 ms | 1.74 ms | 2.00 ms | 36.26 ms | 17.45 ms |
| 16 ms | 1.94 ms | 2.04 ms | 45.27 ms | 17.47 ms |
| Immediate | 2.41 ms | 5.07 ms | 48.50 ms | 3.32 ms |

In the [four 30-second flights](data/tablet-placements.csv), every run sent the same 91,746,277 upload bytes. The test decoded each PNG8 and checked the palette and indices against the trace. All four matched the 898 offline checksums at their scheduled camera positions. No skipped positions, resizes, late intervals or intervals shorter than half a period. Hubble used 42.3–43.7% of one CPU core.

The reader records the time of the read containing the end of each synchronized update. Multiple updates in a read get the same timestamp. We use the nearest rank of absolute differences from 33⅓ ms. The offset uses the sender's clock throughout. The Mac ran an ordinary pseudo-terminal, with no Rex server, app or network in this path. [The in-pane timings](rex-shared-png8.md#shared-first-on-the-ipad) can be quite different.

## How much room does a smaller image buy?

**At the iPad pane size, scale 0.21875 saved 19.1% in terminal upload bytes.** A separate immediate run sent 74,178,123 bytes at the same 898 camera positions. The raster changed from 333 × 450 to 291 × 394. The iPhone viewer found [0.25 a little sharper](rust-field.md#viewing-from-a-phone). On the [iPad](#what-changed-on-the-ipad), the viewer found the detail similar.

| Camera seconds | Images | Mean kB at 0.25 | Mean kB at 0.21875 | Reduction |
| --- | ---: | ---: | ---: | ---: |
| 0–10 | 300 | 86.86 | 71.21 | 18.0% |
| 10–20 | 300 | 98.96 | 80.26 | 18.9% |
| 20–30 | 298 | 120.81 | 96.43 | 20.2% |
| 23–27 within the approach | 120 | 132.24 | 104.73 | 20.8% |

**The busiest second matters.** At a steady 30 Hz, the larger sequence averages 24.52 Mb/s but its largest 30 consecutive uploads need 32.70 Mb/s. The smaller one averages 19.82 Mb/s and peaks at 25.99 Mb/s over 30 uploads. This counts inline Kitty image bytes. Placement, server processing, transport framing and client work are separate.

### A queue that empties before the end

Imagine releasing one whole upload every 33⅓ ms into a queue that drains at a fixed rate. At 30 Mb/s, the larger sequence first has to wait at camera time 23.30 s, peaks at **240 ms waiting** at 27.33 s, then clears before the end. The smaller sequence never waits at that rate. A quiet end to a flight can hide a temporary backlog.

| Assumed capacity | Peak wait at 0.25 | Peak wait at 0.21875 |
| --- | ---: | ---: |
| 25 Mb/s | 1,622.3 ms | 63.5 ms |
| 30 Mb/s | 240.2 ms | 0 ms |
| 35 Mb/s | 0 ms | 0 ms |

The delay setting above can't shrink the queue. Even at 35 Mb/s the smallest 0.25 upload takes 17.9 ms to transmit. On one ordered stream a placement command scheduled 16 ms after the tick would still be behind those bytes. This model assumes an empty queue initially, unlimited buffering, no drops and no feedback. The actual [upload cap](rendering-decisions.md#pacing-between-ticks) changes the sender schedule. Rex can also transform or forward the image separately. The helper counts bytes without measuring spare capacity. This calculation cannot attribute an iPad stall to a particular link, especially one reported earlier in the flight.

To explore the [interactive comparison](tablet-budget.html) locally, run the following from the repository root, then open [the chart](http://127.0.0.1:8765/tablet-budget.html). Stop the server with Ctrl-C. The slider changes only the model.

```fish
python3 -m http.server --bind 127.0.0.1 --directory docs 8765
```

### Repeat the timing and size checks

On 22 December 2026 we used the [release binary](rust-field.md#run-it) from the tablet export on an M4 Max on AC, macOS 27.2.1. The two one-second setup checks preceded the four timed runs. The smaller scale had its own one-second check. Use a new output directory. The [reader](../tests/terminal.py) reports its interval errors after it checks the stream.

```fish
set scratch (mktemp -d)
for trial in A1 B1 B2 A2 small
    set delay 0
    set scale 0.25
    if string match -q 'B*' $trial
        set delay 16
    end
    if test $trial = small
        set scale 0.21875
    end
    python3 tests/terminal.py --rust --expect-timer --check-trace --check-motion \
        --pane 80x54x20x40 --seconds 31 --save-trace "$scratch/$trial.csv" \
        scene=field seed=3 mode=filtered fps=30 scale=$scale format=png8 \
        detail=2 speed=1 adaptive=0 mbps=0 seconds=30 place_ms=$delay
end
```

For the [per-image table](data/tablet-scale.csv), check that each fresh placement adds one upload. Take the increase in `upload_bytes` and align rows on camera tick. Verify `pose_us` against the [rounded clock](rex-shared-png8.md#which-timestamp-recreates-the-image) within half a microsecond. All four larger runs agreed on every upload length and checksum. The smaller run has its own checksums. To model waiting, begin with zero milliseconds. After each image of `n` bytes, the next waits `max(0, wait + 8 × n / (1000 × capacity_Mbps) − 1000 / 30)` ms before it can start. Take the largest wait across the 898 starts.

### What changed on the iPad?

**Start at 0.21875, 30 Hz, inline PNG8 with immediate placement.** In [one pair](data/rex-ipad-scales.csv) on 22 December 2026, the viewer saw jitter at the beginning and in the middle at 0.25. At 0.21875 it was barely noticeable. The viewer found the stars and bright galaxies about as detailed. The smaller flight ran second. [Earlier pairs](rex-shared-png8.md#what-the-ipad-viewer-saw) varied with order, so this is a starting point for this setup.

| Scale in order | Fresh images | Mean upload at 895 common positions | Whole helper out | Helper peak | Hubble CPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0.25 | 897 | 102.14 kB | 99.64 MB at 25.712 Mb/s | 35.485 Mb/s | 39.8% |
| 0.21875 | 896 | 82.59 kB | 80.31 MB at 20.730 Mb/s | 27.870 Mb/s | 38.2% |

**Compare the same camera positions.** The larger flight missed tick 182. The smaller missed 747 and 883. Dropping those rows from their respective columns of the [898-position replay](data/tablet-scale.csv) reproduces the two reported upload totals exactly. Drop all three from both columns and the totals are 91,417,854 and 73,914,364 bytes, a **19.1%** saving. This checks sizes. We don't have per-image checksums from this device run.

Both flights used one app on built-in Tailscale, a fixed 1600 × 2160 pane and no new logged Tailscale data connections. Each helper interval included about 0.98 s past exit. Both three-second tails sent only 234 bytes. The helper sent 111.1 and 89.6 kB per fresh image across the respective **whole flights**. Its counters include other activity and can't be split by camera position. The script correctly withheld a paired network percentage.

**The smoother flight had worse sender timing in all three windows.** The [intervals](data/rex-ipad-windows.csv) are grouped by when the sender finished the second placement. Error is the absolute difference from 33⅓ ms. The traffic columns in the full report use ten samples each, with different boundaries.

| Seconds | 0.25 p95 error | 0.21875 p95 error | Gaps over 50 ms at 0.25 / 0.21875 |
| --- | ---: | ---: | ---: |
| 0–10 | 7.05 ms | 8.50 ms | 5 / 1 |
| 10–20 | 4.73 ms | 6.71 ms | 0 / 0 |
| 20–end | 5.78 ms | 12.68 ms | 0 / 5 |

Neither sender had a gap under half a period or over 50 ms in the middle, where the viewer saw some of the first flight's jitter. Total write time rose from 2.35 to 2.95 seconds at the smaller size. This is a reason to treat sender stalls as evidence of local pressure only. Even perfectly regular writes can't tell us when the iPad showed a frame.

### Compare the two scales in Rex

To check how much of the local saving reaches a viewer, use the [paired test](../tests/phone_handoff.py) in the pane you're watching on the iPad. Use an unmetered link. The earlier 0.25 pairs sent about 200 MB each. Keep one app connected to the Mac's [built-in Tailscale listener](rex-traffic.md#does-ssh-change-the-path) and leave the pane size unchanged for about 75 seconds.

```fish
python3 tests/phone_handoff.py --scales --reverse
```

This runs 0.25 first, then 0.21875. Omit `--reverse` for the smaller image first. Both use inline PNG8 at 30 Hz with immediate placement, detail 2 and seed 3. Watch the opening, middle and approach separately. Did any pause line up with the bright part at 23–27 seconds? Did the smaller stars or bright galaxies lose detail? A key or click during a flight ends the pair. Use Ctrl-C during the pause.

The upload means follow flight order. The whole-helper percentage always compares 0.21875 to 0.25. Both runs must cover the same camera times in the same pane, one upload per fresh image, with a stable app and stream. Different raster sizes should produce different checksums. An identical sequence suppresses the percentage. Keep the idle and after samples alongside the result because other panes can use the same helper.

For a visual check over SSH or with several clients, add `--visual`. It skips the network counters and Rex logs. The [ordinary handoff test](rex-shared-png8.md#next-viewer-check) without `--scales` still varies the transfer at one size and requires matching image checksums.

We checked both orders with the saved 898-position traces and simulated network counters. The report recovered 102.17 and 82.60 kB per upload at matching positions. The [live pair](#what-changed-on-the-ipad) covered 895 common positions.

## Build a local copy

From the worktree root, use a new output directory. The manual test writes 1,258 PNGs, including 360 extra intermediate images, and reports camera times, checksums and inline upload sizes. Allow about 130 MB for the images and the static page, plus the normal Rust build directory.

```fish
set scratch (mktemp -d)
mkdir "$scratch/frames"
env HUBBLE_PROFILE_FRAMES="$scratch/frames" cargo test --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd field::tests::replay_tablet_motion -- --ignored --exact --nocapture --test-threads=1 > "$scratch/export.log"
python3 tests/tablet_motion.py "$scratch/frames" "$scratch/site"
python3 -m http.server --bind 127.0.0.1 --directory "$scratch/site" 8765
```

Open `http://127.0.0.1:8765/` on that computer. Stop the server with Ctrl-C. The page needs a browser with streaming gzip and dialog support.

The [Rust test](../rust/terminal/src/bin/hubble-hd/field/tests.rs) uses the original 33,333,333 ns period. For image number `i`, the camera time is `floor(i × 33,333,333 / 2)` ns. Rounding a 60 Hz period independently would shift every second image by one more nanosecond per 30 Hz step. That matters for [exact pixel checks](rex-shared-png8.md#which-timestamp-recreates-the-image).

The [packer](../tests/tablet_motion.py) writes one 768-byte RGB palette followed by 360 planes of palette indices. Each plane stores the bitwise difference (XOR) from the previous plane, beginning with zeros. The whole file is gzip compressed. The [player](../tests/tablet_motion.html) reverses this before playback and keeps about 54 MB of indices per active clip. It makes no image requests during playback.

The player estimates the browser callback rate from 24 intervals. It uses a whole number of callbacks per image and declines a rate if the estimate falls more than 5% away from a suitable multiple. It never skips images to catch up. Slower callbacks can stretch a clip. The report measures time between completed canvas calls. Late means over 50 ms for 30 Hz or over 25 ms for 60 Hz.

On the development Mac, all 720 unpacked clip images matched the source indices. A headless Chromium check at tablet dimensions drew 180 then 360 images in each stretch. Samples of 64 pixels from all 1,080 canvas updates matched the Rust output, including agreement between every 30 Hz image and its 60 Hz counterpart. This verifies the comparison mechanism on that host. It leaves the viewer’s judgment and actual display timing open.
