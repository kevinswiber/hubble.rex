# Can Hubble fade distant galaxies before slowing down?

**Yes, when the pressure reaches the sender.** Try `adaptive=crowd` in the [Rust field](rust-field.md#run-it). It leaves the camera, resolution, foreground stars, large galaxies and palette alone. It fades out a repeatable half of the distant galaxies, then halves the target update rate if work still falls behind. Recovery restores motion first.

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.21875 format=png8 adaptive=crowd --stats
```

The [Rex launcher](rust-field.md#in-rex) accepts `settings = { fps = 30, scale = 0.21875, format = "png8", adaptive = "crowd" }`. Use the module and binary from the same checkout. Omit the seed for a different course on each launch. Keep `adaptive=0` for fixed comparisons or `adaptive=1` if you prefer to lower the rate first. All three options affect everyone viewing the pane.

## What can the saver actually detect?

| Signal in `--stats` | What happened on the rendering host | What to try |
| --- | --- | --- |
| `worker_misses` | A frame was due and the painting thread still had no result after any grace period. | Check the host load and the time spent drawing and encoding. |
| `worker_over` | Painting plus encoding one image took at least a full target period. | Try fewer distant galaxies. During close encounters the large foreground can still dominate. |
| `write_over` | Sending one image took at least a full period. This includes time blocked on a terminal write. | Smaller compressed images or fewer writes may help. A busy host can also stretch elapsed write times. |
| `shm_waits` | A shared image was still held when the next check ran. | Check the local terminal reader. With raw shared pixels, fewer objects don't reduce the size of that buffer. |
| `budget_over` | At the requested `mbps`, this upload costs more than one target period. | Smaller frames can help even if writes return immediately. The budget is a user estimate. |

These are counts. At 30 Hz the target period is 33⅓ ms, even while half rate is active. The two worker counters, `write_over` and `budget_over` start after the first batch and apply to Filtered composites. They work even with adaptation off. Multiple counters can describe the same image. A missed job can also arrive later and contribute its full cost. Keep deliberate pacing waits separate.

**A fast write doesn't certify a smooth client.** Rex's [October preview notes](https://www.superlogical.com/rex/changelog#mac-0.1.0-preview.11) described applying terminal backpressure when **all** connected clients had queued output. Under that policy, a fast Mac can hide a struggling phone. We haven't verified that rule on the current server. The [server API](https://www.superlogical.com/rex/docs/reference/api#clientlist) and [events](https://www.superlogical.com/rex/docs/reference/events#session-events) expose attachments and ownership. We found no per-viewer queue age or presentation feedback there. A Kitty upload reply says the terminal accepted an image.

The [live iPad comparison](tablet-motion.md#what-changed-on-the-ipad) illustrates the blind spot. There was jitter in the middle of the larger flight without a single sender interval over 50 ms in that stretch. The smaller flight looked smoother with worse sender timing. Hubble can't infer a remote viewer's capacity from its own timing, the app name, pane dimensions or the whole Tailscale helper's traffic.

For a known constraint, add `mbps=15` to the command above to try a 15 Mb/s **terminal upload** budget. Replace 15 with the limit you want to test. This spaces inline Kitty transfers and can trigger a density change before the terminal blocks. Rex may compress, transform or duplicate data on the way to viewers. This setting cannot guarantee a network rate. Leave it at zero without a reason to cap uploads.

## How the transition works

1. The [controller](../rust/terminal/src/cadence.rs) samples the longer of paint plus encode and transfer because those stages overlap. A missing required frame or held shared image counts as late. A cap that would stretch an upload beyond one period also qualifies for the first reduction.
2. Two consecutive windows with at least 25% late samples trigger a reduction. Each window spans at least 500 ms and contains at least three samples. A one-off spike or resize alone doesn't trigger a change. Resizes clear the evidence without discarding the current reduction.
3. Over one second of wall time, fade the extra galaxies to zero and stop drawing them. Keep the same seeded positions in each [population](../rust/terminal/src/bin/hubble-hd/field/sky.rs). Each group keeps the same first members as a fixed flight with half the requested `crowd`. Even during a resize the held image keeps its fade until a replacement is placed.
4. Collect fresh evidence after the fade. Two more bad windows of actual work or waits permit half rate. The byte limiter already handles large uploads, so a charge alone cannot also cut the rate in half. With `crowd=0` there is nothing to fade and the rate policy runs directly.
5. To restore full rate, eight consecutive windows need at least 90% of samples at or below 75% of the original period. To restore the full background, eight windows at full target rate need at least 90% of samples within 60% of the period for both work and any byte charge. The extra margin leaves room for the returning galaxies. Fade them back over one second.

`crowd_changes` counts requested transitions in either direction. `crowd_fade` describes the last placed image. Zero means full density, 1000 means the optional half has vanished, and intermediate values are thousandths of that fade. A decision can precede its first visible effect by a frame or two. `rate_changes` counts switches into or out of the half-rate target. `skipped_ticks` counts deliberate rate skips. Use `fresh_hz` for actual sender cadence.

## What we measured

On 22 December 2026, a private pseudo-terminal on an M4 Max Mac on AC power ran the release build with macOS 27.2.1 and Rust 1.100.0. Each flight used a 1600 × 2160 pane, a 291 × 394 raster, Filtered PNG8, 30 Hz, scale 0.21875, seed 3, speed 1, detail 2 and immediate placement. The reader decoded PNGs and checked each placed image against the renderer's checksum. These are single runs. **No Rex server, network or iPad took part.**

### Fewer stars or fewer galaxies?

| Fixed setting | 898 uploads | Saving | Hubble CPU |
| --- | ---: | ---: | ---: |
| Original `crowd=1 stars=5` | 74.18 MB | — | 42.23% |
| `crowd=0.5` | 58.84 MB | 20.67% | 39.90% |
| `stars=0` | 74.09 MB | 0.12% | 41.61% |

The [898 positions](field-pressure-poses.csv) matched across all three runs. The sparser background took fewer bytes at every one. It saved 26.5% over the opening ten camera seconds, 22.8% over the next ten and 14.6% over the last ten. During seconds 23–27 it saved just 10.8%. The five foreground stars had little impact on size. `through` controls a different population during close passages and stayed fixed.

### Does a slow reader trigger the right change?

We limited a test terminal to about 14 Mb/s for five seconds and let it read freely for seven. Hubble had no configured upload cap. Compare seconds 2.5–5, after the first transition, while the reader was still slow.

| In order | Fresh images | Sender rate | Mean upload | Hubble CPU | Longest gap |
| --- | ---: | ---: | ---: | ---: | ---: |
| `adaptive=1` | 38 | 15.06 Hz | 70.41 kB | 24.28% | 73.20 ms |
| `adaptive=crowd` | 75 | 30.00 Hz | 51.89 kB | 34.35% | 36.14 ms |

The rate-only controller stepped down at 1.22 s and stayed there through the 12-second timer. The second run began thinning at 1.22 s, stayed at full target rate and began restoring density at 11.00 s. The timer caught the last bit of the fade. Keeping motion cost more CPU and **more total traffic** in this window, 3.89 versus 2.68 MB. Smaller frames made room for more updates.

At **6 Mb/s**, Hubble started fading at 1.33 s and halved the rate at 3.47 s. The reader limit lifted at 5 s. Hubble restored the rate at 10.14 s and started restoring density at 14.54 s. The final frame was back at full density. The earlier diagnostic rounded one nearly complete fade to zero one frame early. The current counter reserves endpoints for exact values.

### Can a budget help before the reader blocks?

With the reader unrestricted and `mbps=15` set on Hubble, the new policy started fading at 1.15 s. Neither policy selected half rate. Both allowed the upload budget to stretch the spacing.

| 30-second run | Fresh images | Sender rate | Uploads | Hubble CPU | Sender rate in seconds 23–27 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rate only | 674 | 22.49 Hz | 54.59 MB | 29.72% | 17.52 Hz |
| Fade first | 804 | 26.85 Hz | 52.09 MB | 36.09% | 19.63 Hz |

That is 130 more updates for 2.50 MB fewer terminal bytes. The busiest stretch still missed the target. The two runs sampled different camera positions, so compare the whole flights here. In a separate 2.25-second exit check the new mode registered 44 over-budget uploads and zero over-period writes. In a resize and click test with a slow reader, it registered 29 over-period writes and zero over-budget uploads. The terminal closed 16 ms after dismissal.

At 15 Mb/s and 30 Hz, each image has an allowance of 62,500 bytes. **All 674 rate-only uploads exceeded it**, yet the longest write took only 6.30 ms. With fading, 410 of 804 exceeded it and the longest write took 8.55 ms. This explains how the budget can make a useful decision even when the terminal accepts every upload quickly. These trace counts include the first upload, which `--stats` excludes from the controller's pressure counters.

### What changes during the fade?

We captured two four-second runs with `adaptive=crowd`. One reader ran freely. The other read at 14 Mb/s for the first three seconds. Of 118 and 113 placed images, 113 had matching camera times. The transition included 29 intermediate images. At the first step, 0.1% of the optional brightness was gone and the PNG8 bytes were still identical. Rounding can hide a small change. To compare images, align `pose_us` and inspect the same location in the frame. Comparing by arrival order would move the camera when a position was skipped.

## Did the controller overcorrect?

**Neither order showed repeated switching.** In each [live pair](rex-field-pressure.csv) the fade happened once, near the start. All four flights kept the 30 Hz target. The byte budget could still stretch the time between updates as each image changed size.

In the first pair the viewer saw one stall in the middle with rate control alone. They noticed the fade on the second flight and found it natural. Motion felt steadier overall despite about eight mild stutters with no apparent skips. In reverse, **both looked pretty smooth**. The first flight, this time with fading, might have looked a little cleaner. The viewer was unsure.

Both pairs on 22 December 2026 used `--adaptive --visual` and the settings from the 15 Mb/s comparison above. The 1600 × 2160 pane matched the earlier iPad setup and never resized. Visual mode measures the sender only. It doesn't identify the device, measure network traffic or record presentation times.

| In order | Fresh images | Sender rate | Rate at 23–27 s | Terminal uploads | Hubble CPU | Gaps over 50 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Forward 1 · Rate only | 672 | 22.41 Hz | 17.51 Hz | 54.44 MB | 32.7% | 132 |
| Forward 2 · Fade first | 803 | 26.83 Hz | 19.58 Hz | 52.01 MB | 34.1% | 58 |
| Reverse 1 · Fade first | 804 | 26.81 Hz | 19.57 Hz | 52.09 MB | 33.5% | 64 |
| Reverse 2 · Rate only | 673 | 22.46 Hz | 17.53 Hz | 54.52 MB | 32.2% | 127 |

**Fading sent 131 more images in each pair** for 4.45% fewer terminal bytes and 1.3–1.4 percentage points more CPU on one core. The benefit shrank to about two more images per second during the busy passage. The p95 difference between sender intervals and camera steps fell from 4.08 to 3.71 ms in the first pair and rose from 3.51 to 4.63 ms in reverse. More updates didn't consistently mean more even timing.

Hubble requested the reduction at 1.16 s in the first pair and 1.13 s in reverse. In reverse, the optional half was gone by 2.17 s and stayed gone. The strongest delay followed by a catch-up came much later. Rate control alone produced an even larger swing.

| Reverse pair | Middle image at | Camera steps | Sender intervals | Gaps over 50 ms required by budget |
| --- | ---: | ---: | ---: | ---: |
| Fade first | 29.969 s | 38.01 / 39.27 ms | 63.00 / 17.87 ms | At least 14 of 64 |
| Rate only | 13.332 s | 48.01 / 46.51 ms | 78.32 / 11.39 ms | At least 74 of 127 |

These extra diagnostics arrived after the first pair. Blank fields in the CSV indicate unavailable or inapplicable measurements. The remaining long gaps can have several causes. Zero `skipped_ticks` means the half-rate policy omitted no updates. Expired ticks count deadlines that passed. Neither counter tells us how many pictures a screen displayed. The earlier stutters didn't recur reliably enough to tie them to the fade or the order.

**Could we have faded fewer galaxies?** In [fixed renders at three densities](field-density.md#how-does-density-change-the-tablet-image), 125 of the first 300 images fit the allowance at three-quarter density, versus all 300 at half density. No setting fit during seconds 23–27. The smallest half-density upload was 45,330 bytes, above the 37,500-byte threshold for restoring the rest. Neither pair tested recovery.

**Would restoring detail immediately trigger another cut?** Divide `half_bytes` by `full_bytes` at each of the [898 matching positions](field-pressure-poses.csv). That ratio ranged from 70.0% to 91.0%. If a higher cap let the half-density charge meet the 60% recovery threshold at any of those positions, the full charge there would use at most about 86% of the allowance (60% divided by 70%). The next part of the course, a different seed or a slow write could still change the answer.

Prefer fading first when starting at full density and deliberately limiting terminal uploads to 15 Mb/s on this course. Keep the regular iPad profile uncapped. The viewer later preferred [fixed half density](field-density.md#how-does-density-change-the-tablet-image) in a still comparison. To keep that look, use `crowd=0.5` with adaptation off or rate control alone.

### Why a brief stutter can miss the gap count

In the **separate Mac test terminal run with fading**, the largest delay immediately followed by a catch-up occurred well after the fade. Three consecutive images were 51,863, 51,935 and 52,015 bytes, all below the 62,500-byte allowance. The middle write took 8.55 ms. The camera moved in even steps but the sender finished the images at uneven intervals.

| Test terminal | Middle image at | Camera steps | Sender intervals |
| --- | ---: | ---: | ---: |
| Rate only, 15 Mb/s | 28.753 s | 43.77 / 45.69 ms | 49.37 / 40.06 ms |
| Fade first, 15 Mb/s | 16.337 s | 33.33 / 33.33 ms | 42.65 / 23.59 ms |
| Fixed `crowd=0.5`, adaptation off, no cap | 18.115 s | 33.33 / 33.33 ms | 44.65 / 20.49 ms |

The second run reached half density at 2.20 s. All six intervals in the table fell below 50 ms. This pattern can occur with both controllers off. Conversely, the byte limit alone required at least 83 of 126 gaps over 50 ms in the rate-only test and 15 of 57 with fading. Neither observation identifies the cause of the live stutters.

### Can the camera jump when the sender looks steady?

**Yes.** In the first 2.5 seconds with the Mac test reader limited to 14 Mb/s and `adaptive=crowd`, none of 67 sender intervals exceeded 50 ms. Five times, though, the camera advanced by more than half a period beyond the time between completions. This happened in both the 12-second slowdown and the separate four-second capture. The rate-only control also showed three such steps in the opening 2.5 seconds.

| Test terminal, first 2.5 s | Gaps over 50 ms | Camera ahead by over 16⅔ ms | Largest mismatch at | Camera step | Sender interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| 14 Mb/s reader, fade first | 0 | 5 | 1.743 s | 66.67 ms | 36.26 ms |
| 14 Mb/s reader, fade first, short capture | 0 | 5 | 1.741 s | 66.67 ms | 36.02 ms |
| 14 Mb/s reader, rate only | 18 | 3 | 0.542 s | 66.67 ms | 37.44 ms |
| 15 Mb/s upload budget, fade first | 0 | 0 | 2.398 s | 33.33 ms | 35.17 ms |

The [unpaced camera](rendering-decisions.md#which-clock-should-drive-the-camera) prepares a pose one tick ahead. Several 37 ms writes at 30 Hz gradually use up the head start. When a tick expires, the next request can advance two ticks, even while the reader is accepting pictures at a steady rate. With an explicit upload limit the camera can sample between ticks. The capped test shows why we should keep these cases separate. It can't explain what a live viewer saw.

We tried one correction **on saved timings only**. After two consecutive writes taking at least a period, offset the next requested pose by the current wake delay within its tick. Once writes fit again, remove up to one eighth of a period per image until the offset is zero. This eliminated all five large opening discrepancies in each 14 Mb/s fade trace. But when the 6 Mb/s reader recovered at 5 s, the worst difference grew from 60.97 to 66.66 ms. The sender finished two pictures just 5.70 ms apart. This calculation held the original writes and completions fixed. Real changes to the poses could also change the image sizes and timings. **Keep the existing clock.**

The [trace report](../tests/flight_profile.py) now shows this comparison with both `--check-poses` and `--check-pacing`. For each pair of fresh images in the window, divide the change in camera time by `speed` and subtract the elapsed time between sender completions. `motion_ahead` and `motion_behind` count differences strictly above half a target period in each direction. `motion_error_p95_ms` uses absolute values. `motion_peak_*` shows the end time, speed-adjusted camera step and sender interval of the largest absolute difference. These calculations include resizes. A placement of an existing image doesn't start a new interval.

## Compare the policies in one Rex pane

For a viewer check, run this inside the pane on a Mac with the [release binary](rust-field.md#run-it). Use an unmetered link. This deliberately sets a 15 Mb/s **terminal** budget so you can see how both policies handle the same limit. This is a stress test. The everyday iPad profile has no explicit limit.

```fish
python3 tests/phone_handoff.py --adaptive --visual
```

The first 30 seconds use `adaptive=1`. The next 30 use `adaptive=crowd`. Both use seed 3, 30 Hz, PNG8, scale 0.21875 and immediate placement. A key or click during a flight stops the pair. Add `--reverse` to swap the order. Watch the background during the opening and the motion around seconds 23–27. Check whether the viewer keeps playing after Hubble exits.

`--visual` skips all server and network queries. Omit it with [one Rex app on built-in Tailscale](rex-shared-png8.md#next-viewer-check) to sample the whole Mac helper. Other traffic can contribute. The report separates slow writes from large uploads. A 100% fade means the optional half disappeared. If no placed image recorded a fade, the pair didn't test the visual change.

The camera can move between ticks when the budget sets the next deadline. The report compares the camera step with the actual sender interval and shows rates in elapsed-time windows. The two policies can visit different camera positions, so the report skips the matched-image comparison.

The [report](../tests/phone_handoff.py) now shows when the last fade value appeared and the strongest delay followed by a catch-up. At normal speed, subtract the camera step from each interval between fresh images. If a positive difference is immediately followed by a negative one, the smaller magnitude is how much of the delay the next step made up. Keep the largest such pair without a resize. Its timestamp is the middle image. For the lower bound on long intervals, take the previous upload's byte cost at the chosen rate and subtract the time from its wake through its placement. Count only waits still over 50 ms after allowing for timestamp precision. We checked these additions in both orders against the saved Mac traces.

## Reproduce the measurements

[Build the release binary](rust-field.md#run-it) first. Run these from the checkout. The tests create private terminals, write new CSV traces into a temporary directory and run for about three minutes in total. `--read-mbps` slows the test reader. `mbps` sets Hubble's own budget. Vary them separately.

```fish
set scratch (mktemp -d)
set runner python3 tests/terminal.py --rust --expect-timer --check-trace --check-motion --pane 80x54x20x40
set field scene=field mode=filtered fps=30 speed=1 seed=3 detail=2 scale=0.21875 format=png8
for variation in crowd=1 crowd=0.5 stars=0
    $runner --seconds 31 --save-trace "$scratch/$variation.csv" $field $variation adaptive=0 seconds=30
end
for policy in 1 crowd
    $runner --seconds 13 --read-mbps 14 --resume-after 5 --save-trace "$scratch/reader-$policy.csv" $field adaptive=$policy seconds=12
    python3 tests/flight_profile.py "$scratch/reader-$policy.csv" --check-poses 30 1 --window 0 2.5 --window 2.5 5
end
$runner --seconds 17 --read-mbps 6 --resume-after 5 --save-trace "$scratch/stress.csv" $field adaptive=crowd seconds=16
for policy in 1 crowd
    $runner --seconds 31 --save-trace "$scratch/cap-$policy.csv" $field adaptive=$policy mbps=15 seconds=30
    python3 tests/flight_profile.py "$scratch/cap-$policy.csv" --check-pacing 30 1 15 --window 23 27
end
```

The [run and window table](field-pressure.csv) uses decimal bytes for the Kitty uploads associated with fresh images. `fresh_hz` divides the number of intervals by the time between first and last fresh placement. CPU is the change in CPU time divided by elapsed time between the first and last trace ticks, as a percentage of one core. Full runs include the final timer tick. Subsets use elapsed seconds including the start and excluding the end. Both ends of each gap must fall inside. `gt50ms` includes intentional half-rate intervals. Transition times, skipped ticks and expired ticks are reported only for whole runs. `--trace` records the density transitions and fade. Use `--stats` separately for pressure counts.

The fixed trials used the renderer at `871a6c6` and reused the full-density [tablet baseline](tablet-scale.csv) for scale 0.21875. Join its bytes and checksums with the [density comparison](field-pressure-poses.csv) by `pose_us`. The slow-reader runs used the development build before the counter and rounding changes. The budget comparison and four-second captures used the release build of `783b33a`. Scheduling on another host can change which frames make it through.
