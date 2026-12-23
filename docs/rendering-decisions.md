# What makes a terminal zoom feel smooth?

This is the experiment log for the [standalone Rust flight](rust-flight.md). It records what we tried, why we tried it and what the measurements can support. The [rendering plan](rendering-plan.md) tracks what comes next. The [earlier work on the Lua saver](rendering.md) explains integer crops, paced uploads, the Rex block preview and adaptive quality.

**For local viewing, start with `mode=filtered format=auto scale=0.375 fps=60`.** Use `format=png` for the visual reference. The PNG trial delivered nearly twice the updates at about the cost of the original half-scale Filtered 30 run. It sacrifices fine detail. See the [full-flight measurements](data/flight-measurements.csv), [settings for different constraints](#which-would-we-choose) and [commands to repeat the comparison](#repeat-the-comparison).

## Start with the visible problem

The half-scale sky sometimes stops and jumps. A rotating spiral can hide the problem from a frame counter because the terminal still gets a new placement on nearly every tick.

- **Check motion on each layer.** On the seed 3 camera path at 60 Hz, doubling the sky crop grid cut repeated positions from 88 to 13 out of 214 ticks. The [camera test](../rust/terminal/src/bin/hubble-hd/camera.rs) also checks projected step error. At quarter speed 579 of 858 ticks still repeated. Bigger textures have diminishing returns.
- **Keep a visual reference.** Filtered was preferred in the first viewing. It samples the sky between whole pixels and rotates the spiral with every new view. Dense repaints the spiral ten times per simulation second. That comparison changes two things at once. It cannot tell us how much of the preference came from rotation.
- **Keep the clocks separate.** A fixed camera clock tests geometry. A pseudo-terminal tests how fast the producer can deliver updates. An attached client is needed to judge display smoothness. A slow local reader can reproduce blocked writes without reproducing a network.

## Include the expensive part of the flight

**Question.** Is Filtered at 30 ticks/s a credible alternative to Dense at 60? The first study covered ten seconds. The approaching galaxy fills far more of the screen later, changing both the number of pixels painted and the cost of compression.

On 20 December 2026, the baseline was `972c395` on an Apple M4 Max with macOS 27.2.1 and Rust 1.100.0. Each row is one local release run, 24.2 seconds from the graphics probe, with a 2560 × 1440 pseudo-terminal, half scale, seed 3 and speed 1. The extra fraction covers startup. Updates count completed presentation batches. Gaps exclude startup. CPU is a percentage of one core for the saver. MB/s includes all bytes read from it. Client decoding, presentation and power consumption are unmeasured.

| Baseline | Updates/s | p95 gap | Worst gap | CPU | MB/s | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Dense 60 | 55.5 | 28.8 ms | 44.6 ms | 28% | 11.16 | 75 MiB |
| Filtered 30 | 30.0 | 35.0 ms | 44.0 ms | 52% | 26.40 | 21 MiB |
| Filtered 60 | 49.9 | 34.2 ms | 45.6 ms | 71% | 38.38 | 20 MiB |

**What changed our interpretation.** From seconds 10 to 19, Filtered 60 fell to 35.0 updates/s after averaging 58.2 in the opening ten seconds. Filtered 30 kept delivering 30. Missing frames lowered the 60 Hz run's byte rate. Halving the target did not halve the traffic. Keep the full pass in the benchmark and check bytes per delivered image before crediting an optimization.

## Change one encoder variable at a time

We rendered the same 48 RGB frames at `0.25 + 0.5 × n` seconds for `n = 0…47`. Each frame is 1032 × 580. We rotated the order of the encoding trials, reused libdeflate workspaces and recorded the cost of transforming, compressing and base64-encoding separately. The MB/s column assumes **all 30 frames arrive each second**. It excludes Kitty commands and PNG container overhead. Timings are means on this Mac, independent of terminal writes.

| Input | Transform + compression | Base64 | Estimated MB/s at 30 |
| --- | ---: | ---: | ---: |
| Uncompressed RGB | 0 ms | 0.37 ms | 71.83 |
| RGB, level 1 | 5.22 ms | 0.13 ms | 26.50 |
| RGB, level 2 | 7.24 ms | 0.13 ms | 25.84 |
| RGB, level 3 | 7.64 ms | 0.13 ms | 25.68 |
| RGB, level 5 | 9.72 ms | 0.13 ms | 25.25 |
| Sub, level 1 | 4.41 ms | 0.10 ms | 20.29 |
| Up, level 1 | 4.40 ms | 0.10 ms | 20.54 |
| Two-level spacing, level 1 | 4.51 ms | 0.10 ms | 19.99 |
| Four-level spacing, level 1 | 3.71 ms | 0.07 ms | 14.26 |

**Keep level 1.** Level 5 bought less than 5% fewer bytes for almost twice the compression time. The cost of base64 was small here. Revisit either choice if the image statistics or CPU change.

**Try a reversible predictor.** Nearby pixels have similar colors. The [PNG Sub filter](https://www.w3.org/TR/png-3/#9Filters) stores each channel's difference from the pixel on its left, wrapping at 256. Up uses the pixel above. These differences compress well on the close spiral. [Kitty can carry PNG directly](https://sw.kovidgoyal.net/kitty/graphics-protocol/#png-data) with `f=100`. Compressing the PNG a second time adds work. Sub is a simple choice given the small difference between the two. It can lose to plain RGB on sparse stars.

**Set aside lossy color rounding.** The last two rows round channel values to multiples of two or four. They change faint light levels and could introduce visible steps in gradients. The two-level result is close to lossless Sub, so test the lossless option first. The four-level option would require visual evaluation of dim stars and dust lanes.

## Separate painting from delivery

The sky is an axis-aligned zoom. Every pixel in a column uses the same two horizontal neighbors and interpolation weight, and the corresponding property holds for rows. The spiral rotates, so the same shortcut does not apply there.

We compared the original and revised painters on the same 48 timestamps, alternating which ran first. Caching the sky weights and tabulating the spiral's alpha conversion reduced mean combined paint time from 6.77 to 4.44 ms. Sky-only time fell from 2.75 to 1.30 ms. The isolated foreground took 2.48 ms both ways. All three pixel buffers matched exactly at every sampled time. The combined timing alone cannot establish the benefit of the color table.

**Follow-up.** We isolated the changes on 96 more frames at `0.125 + 0.25 × n` seconds, rotating the order of the four painters. The original took 7.11 ms per frame. Cached axes alone took 5.61 ms. Skipping interpolation on four black neighbors as well took 5.43 ms. Cached axes plus a 64 KiB lookup table for color conversion took 4.46 ms. Each variant produced identical RGB bytes. Keep the [axis weights](../rust/terminal/src/bin/hubble-hd/raster.rs) and the [lookup table](../rust/terminal/src/bin/hubble-hd/scene.rs). The small gain from checking black neighbors does not establish a benefit on top of the other two changes.

## Can we keep the sky and send only the spiral?

Retaining the background lets the terminal keep moving it while a new foreground arrives. The separate foreground needs transparency. On the same samples, a 30 Hz full-size RGBA spiral alone would cost about 25.64 MB/s with Sub, more than the 20.29 MB/s combined RGB view. Even the smaller 952 × 535 foreground would take 22.25 MB/s. The gap grows on the close pass.

**Test different update rates.** A retained sky could still earn its keep if it moves frequently while the spiral updates less often. Check both the extra memory for the sky and the rotation steps. A high batch rate can hide a low foreground update rate.

## Verify the less common terminal path

On Rex 1.1.0-snapshot.3518, an isolated server acknowledged a one-pixel PNG query, then RGB and RGBA PNG transfers of 13 and 17 chunks and their crop placements. An independent FFmpeg decoder recovered the original 40,740 RGB and 54,320 RGBA bytes. A hidden Kitty 0.45.0 session completed the PNG probes and exited on a key. Neither test measures visible cadence.

Three details are worth reusing in another saver.

1. Probe `f=100` independently. A raw RGB reply cannot tell us whether a given implementation decodes PNG. Keep an explicit plain RGB path available.
2. Keep the old image visible until the replacement is complete. With pacing, a large replacement may use a blank zlib base and zlib row edits even when complete images use PNG. Label that run as mixed. Verify the row coverage before first placement and keep testing later crops of the same image.
3. Count fresh poses separately from completed updates. In a filtered view a new RGB frame contains both layers. In a retained view a placement can move a crop without refreshing either layer. Verify that the foreground changes and contains visible pixels before trusting its count.

## Results after the changes

Same Mac, camera and 24.2-second procedure as above. All rows use the revised painters. These are single observations. The second column shows how many synchronized batches arrived each second. The third counts new spiral images over the whole run. Repositioning an existing spiral changes the zoom but leaves its rotation unchanged.

| Mode · target · scale · encoding | Updates/s | Spiral images | p95 gap | Worst gap | CPU | MB/s | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Dense · 60 · 0.5 · zlib | 55.6 | 242 | 29.0 ms | 51.6 ms | 29% | 11.16 | 84 MiB |
| Hybrid · 60 · 0.5 · PNG | 51.1 | 480 | 28.2 ms | 120.4 ms | 31% | 17.12 | 94 MiB |
| Filtered · 30 · 0.5 · zlib | 30.0 | 724 | 35.7 ms | 43.5 ms | 49% | 26.39 | 22 MiB |
| Filtered · 30 · 0.5 · PNG | 30.0 | 723 | 35.7 ms | 45.5 ms | 45% | 20.19 | 20 MiB |
| Filtered · 60 · 0.5 · PNG | 60.0 | 1448 | 17.9 ms | 20.5 ms | 71% | 40.43 | 21 MiB |
| Filtered · 30 · 0.375 · PNG | 30.0 | 724 | 37.0 ms | 52.9 ms | 43% | 12.75 | 14 MiB |
| Filtered · 60 · 0.375 · PNG | 59.8 | 1444 | 18.0 ms | 33.2 ms | 54% | 25.47 | 15 MiB |

**Compare at equal delivery first.** Filtered 30 at half scale sent 26.40 MB/s before the changes and 26.39 MB/s with the revised painters and the same encoding. Switching the revised painter to PNG brought it to 20.19 MB/s. The mean transfer shrank from 883 kB to 676 kB. During seconds 10 through 19 the rate fell from 40.58 to 28.23 MB/s. During seconds 19 through 24, when more of the sky is visible, it rose from 7.99 to 8.38 MB/s. The scene determines which representation wins.

**A faster renderer can send more data.** Half-scale Filtered 60 delivered 60.0 updates/s during seconds 10 to 19, up from 35.0. That raised traffic over the full run from 38.38 to 40.43 MB/s despite the smaller images. CPU stayed near 71% of a core. One run cannot establish sustained client playback at that rate.

**The cheaper 60 Hz trial.** At scale 0.375, Filtered paints 774 × 435 samples. Compared to the original half-scale Filtered 30 run, it delivered nearly twice the updates at similar CPU and traffic. It gives up fine detail. Check the faint stars and dust lanes at the intended pane size before accepting that trade. At 30 Hz the smaller grid saved bytes but used almost as much CPU as half scale in this run. CPU varied between runs, so a pixel-count ratio is a poor substitute for measuring it.

**Keep Hybrid experimental.** Its 480 spiral images nearly doubled Dense's rotation updates. It used about 31% of a core and kept a large sky in memory. Its worst gap ended 22.205 seconds into the run, after the close pass. The reader saw only a small placement there and the longest measured transfer was 20.6 ms. The trace does not establish the cause of that gap. Switching modes automatically on one late frame would be premature.

## What the extra CPU buys

In the follow-up viewing, **Filtered at 0.375 and 60 Hz was clearly preferred to Dense**. Use that setting as the visual reference for future optimizations. This is a viewing preference. The [measurements from `4306f9d`](data/flight-measurements.csv) give us two possible explanations.

- **Smaller rotation steps.** Dense delivered about 56 updates a second, mostly by moving a crop, and drew about 10 fresh spiral poses per second. Filtered sampled the sky at fractional positions and drew nearly 60 fresh poses per second at the same rotation speed.
- **More even delivery.** At a 60 Hz target, a 25 ms gap spans one and a half ticks. Dense had 172 gaps longer than that out of 1,341. Filtered had 4 out of 1,443. These gaps were measured at the terminal input. The comparison changed the sampling grid, rotation cadence and encoding together, so it cannot isolate any one cause.

With Filtered painting and encoding a complete view on each update, the saver used an extra quarter of a CPU core and sent 2.3 times as much data to the terminal. Filtered avoids retaining the large sky, and peak saver memory fell from 84 to 15 MiB. For the 1,444 Filtered uploads, mean elapsed times were 3.87 ms painting, 3.79 ms encoding and 3.67 ms writing. These operations overlap and writes can wait on the reader. Profile CPU use before choosing a stage to optimize.

At the same 0.375 scale, capping Filtered at 30 Hz roughly halved traffic but only brought the saver from 54% to 43% of a core in this trial. This makes the cap worth testing for a constrained link. Whether it saves enough energy to justify the change in motion on battery is still open.

## How much detail survives at 0.333?

At seven fixed camera times in the group fly-through, the smaller image kept the main spiral, companions and dust lanes. Faint stars and fine structure changed. At 15 seconds, the largest difference of the seven, 1.19% of RGB channel values differed by more than eight on a 0–255 scale. The root mean square difference was 2.14 per channel. Most of the view is dark. These figures flag gross changes and can miss differences in individual stars.

The [diagnostic](../rust/terminal/src/bin/hubble-hd/quality.rs) compares corresponding pixel centers after bilinear enlargement to 2916 × 1705. It models a common view without assuming the terminal uses that filter. These results used the cached sky at `db695c7`. The [Mac comparison](rex-profile.md#fewer-pixels-at-60-hz) then held scale fixed for a full flight at a time. It saved 7.4% CPU at the smaller size. A resolution change during motion could make individual stars shift.

Repeating the seven poses with the direct sky at `6eb0cf9` again found the largest difference at 15 seconds. The root mean square difference was 2.03 and 1.08% of channel values differed by more than eight. The smaller grid still saved 214,320 bytes per shared RGB image. [Without a viewer](rex-profile.md#checking-the-new-camera-clock) CPU varied more between two identical 0.375 runs than between either of them and 0.333.

## Why the sky jumped every 3.58 seconds

The old Filtered renderer painted a sky, enlarged it fractionally and replaced it when the scene had grown by 10%. Stars softened as the grid shifted. The fresh sky put them all back on a sharp grid together. Their radii, light and fades also advanced in steps. This produced a visible change in the pixels even with a perfectly regular clock.

For the first six replacements, measure the root mean square change in the native RGB values over a 60 Hz step centered on the replacement. Compare with the mean of the immediately preceding and following steps. A second pair just 0.2 microseconds apart isolates the boundary itself. Use `scene=stars`, seed 3 and the 2916 × 1705 pane. Run the [diagnostics](../rust/terminal/src/bin/hubble-hd/quality.rs) at `899a038` for the original behavior.

| Sky | Scale | Neighboring steps | Across boundary | Nearly simultaneous |
| --- | ---: | ---: | ---: | ---: |
| Cached | 0.375 | 0.737 | 2.475 | 2.647 |
| Cached | 0.333 | 0.714 | 2.799 | 2.985 |
| Direct, pixel filtered | 0.375 | 0.768 | 0.767 | 0.000 |
| Direct, pixel filtered | 0.333 | 0.746 | 0.746 | 0.000 |

**Draw the stars at their current positions.** Filtered now projects the same seeded stars at every requested camera time. The change at the former replacement fell from 3.36 and 3.92 times a regular step to about one at both scales. This removes a periodic raster jump. It leaves late frames, uneven presentation and integer crops in other modes as separate issues.

**Account for small stars.** Sampling the center of a narrow Gaussian directly can make a star pulse as it crosses pixels. We approximate a square pixel with a Gaussian of equal per-axis variance. For the [star core](../rust/terminal/src/bin/hubble-hd/scene.rs) this adds 1/6 to squared radius. Reduce the peak in proportion to preserve integrated light before 8-bit quantization. Moving a star of radius 0.53 and peak 64 diagonally across a pixel in 64 steps reduced the standard deviation of summed light from 18.1% of its mean to 3.3%. The root mean square error in the horizontal center of light fell from 0.085 to 0.022 pixel. This is one controlled example. Very dim stars can still vary with rounding.

The retained modes still use their original star profile. A separate comparison of Dense, Retained and Hybrid with the original painter at four scales and eight times matched all 96 star fields byte for byte.

**Check the edges as well as the center.** The old visibility test discarded a star once its center was 16 pixels outside the image. A wider halo could still contribute light. One edge pixel's red value went from five to zero at the cutoff. Filtered now includes the largest possible halo of the stars in each group when deciding which stars to skip. The [regression check](../rust/terminal/src/bin/hubble-hd/scene.rs) follows the same edge across that cutoff.

```fish
cargo test --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd quality:: -- --ignored --nocapture --test-threads=1
```

## Which clock should drive the camera?

Two Hubble frames can reach the terminal 16.7 ms apart yet represent 102 ms of motion. In a short pseudo-terminal run at `bd9bf46`, the painter spent about 100 ms preparing its first frame. The clock kept running. The first two completed updates sampled camera times 0.098 and 102.010 ms. Even after that jump the camera steps varied from 8.545 to 23.700 ms. Wake-up delays changed how far the stars traveled on each tick.

**Use the scheduled tick for an unpaced Filtered pose.** The [terminal clock](../rust/terminal/src/lib.rs) exposes the last tick's nominal time. The [presenter](../rust/terminal/src/bin/hubble-hd/present.rs) starts at pose zero, anchors motion at the first completed composite and prepares the next pose one period ahead. Missing a whole tick still advances the camera. A key, a slow reader or an upload deadline uses actual elapsed time. A positive `mbps` setting follows the [upload budget](#pacing-between-ticks). A resize that aborts the first upload must discard the following speculative frame even if the original pane dimensions return immediately.

The same 4.3-second check on the updated build sent 240 frames, with all 239 steps between 16.666 and 16.667 ms. The original run sent 241. The harness counts startup and dismissal in its time limit. These are timestamps of the poses Hubble sampled. They do not establish when the client showed them.

```fish
python3 tests/terminal.py --rust --check-trace --check-motion --seconds 4.3 --pane 108x31x27x55 scene=pass mode=filtered format=shm scale=0.333 fps=60 seed=3
```

The check verifies that every new composite starts on a distinct tick and the flight starts at zero. To see the measured intervals, [save a trace](rex-profile.md#collect-another-trace) and use `--check-poses 60 1`. The `pose_first_ms`, `pose_min_ms` and `pose_max_ms` columns are simulation time. At quarter speed the intended step is one quarter as large.

On [four full flights in isolated Rex sessions](rex-profile.md#checking-the-new-camera-clock), every camera step took one tick. The longest gap between completed updates was still 30.955 ms. [Separate foreground observations](rex-profile.md#what-happens-during-a-long-gap) show why an average near 60 updates/s can conceal pauses followed by jumps. A smoother clock cannot guarantee smooth delivery to the screen.

## Which would we choose?

- **Local viewing.** Try Filtered, 60 ticks/s and scale 0.375. Prefer [shared RGB](rust-flight.md#local-shared-memory-experiment) on the measured Mac. Use PNG as the visual reference. Try 0.333 for fewer pixels at the same cadence or 0.5 for more detail. If a steady 30 looks good, half-scale Filtered 30 with PNG keeps the detail and cuts the traffic.
- **Low CPU or a constrained connection.** Keep Dense available. For a narrow link try a lower placement rate and [paced edits](rust-flight.md#a-slower-reader). Even the smallest unpaced trial here sent over 11 MB/s into the terminal. Actual network traffic depends on what the terminal server forwards.
- **Adaptation.** The [opt-in controller](#when-should-the-rate-change) keeps the preferred Filtered motion and varies cadence. Lower sampling resolution and retained layers are separate experiments. [Battery caps](rendering.md#can-a-saver-adjust-while-it-runs) remain a proposal. Actual energy savings remain unmeasured.

With no arguments the binary still runs the Dense single spiral with zlib. The [Mac fly-through](rex-profile.md#same-pane-both-orders) compared two transfers for Filtered. A general default also needs evidence from slower machines and remote viewers. The [Rust field](rust-field.md#in-rex) is opt-in. The LuaJIT launcher and character saver remain available.

## Repeat the comparison

### Compare identical inputs first

From the repository root, run the [fixed-pose diagnostic](../rust/terminal/src/bin/hubble-hd/cost.rs). It uses the 48 timestamps above and needs no terminal graphics support.

```fish
cargo test --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd compare_frame_costs -- --ignored --nocapture
```

Each pose produces one combined view and one transparent spiral. The encoders take turns going first. Here are the means from one run. This time encoding includes the complete Kitty upload in memory, including chunk framing and any PNG headers. There is no placement, terminal I/O, decoding or display. The spiral rows also exclude the retained sky. The test has no timing threshold.

| Input | Format | Paint | Encode | Bytes per upload | Estimated MB/s at 30 |
| --- | --- | ---: | ---: | ---: | ---: |
| Combined RGB | zlib | 4.30 ms | 5.27 ms | 886,179 | 26.59 |
| Combined RGB | PNG | 4.30 ms | 4.44 ms | 678,459 | 20.35 |
| Spiral RGBA | zlib | 2.36 ms | 6.37 ms | 988,251 | 29.65 |
| Spiral RGBA | PNG | 2.36 ms | 5.76 ms | 857,411 | 25.72 |

### Then run the camera in real time

Build the release binary and [check the images and motion](rust-flight.md#check-the-output) before timing. The timing reader discards pixels. Use the same pane size, flight, seed, speed and upload budget for every row. The following Fish commands run the seven revised cases in their original order on macOS or Linux in about three minutes.

```fish
cargo build --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd
set reader python3 tests/terminal.py --rust --timing-only --pane 320x80x8x18 --seconds 24.2
set -a reader --window 0 10 --window 10 19 --window 19 24
set -a reader scene=flight seed=3 speed=1 mbps=0
$reader mode=filtered scale=0.5 format=png fps=30
$reader mode=hybrid scale=0.5 format=png fps=60
$reader mode=filtered scale=0.5 format=zlib fps=30
$reader mode=filtered scale=0.5 format=png fps=60
$reader mode=dense scale=0.5 format=zlib fps=60
$reader mode=filtered scale=0.375 format=png fps=30
$reader mode=filtered scale=0.375 format=png fps=60
```

The study used a separate reader that recorded the time and cumulative byte count at each synchronized update. Replaying those traces through the [test terminal's](../tests/terminal.py) `--window` calculation reproduced all 30 interval results. Fresh runs will vary with load. Record the revision, host, exact command and run order. If the difference is small, repeat with the order reversed before attributing it to an optimization.

### Read the measurements

In the [CSV](data/flight-measurements.csv), `972c395` is the original three-mode binary. Its runs were half-scale Filtered 30, Dense 60 and Filtered 60, in that order. It had no `format` option and did not count new skies or spirals, so those counts are blank. `study` is the renderer introduced alongside this file. Both used the same 320 × 80 cells of 8 × 18 pixels.

- **Delivery.** `elapsed_s` runs from answering the first graphics query to process exit. `first_ms` ends at the first completed batch. `updates_s` divides the number of gaps by the time from the first completion to the last. `p95_ms` uses nearest rank. `gaps_over_1_5_ticks` counts gaps strictly longer than 1.5 target periods. `wake_ms` measures key to exit.
- **Traffic and cost.** `MB_s` uses all bytes read divided by elapsed seconds and one million. `cpu_pct_one_core` uses the saver's user and system CPU time. `rss_mib` is peak resident memory in units of 1,048,576 bytes. The [saver counters](rust-flight.md#check-the-output) separate uploads, edits, new poses and work times. Paint, encode and write times can overlap.
- **Intervals.** Suffixes such as `_10_19` select completions from second 10 up to but excluding second 19. Divide the change in batch count or cumulative bytes between the first and last such completions by their time difference. This excludes startup and avoids counting the first image against a partial interval. With fewer than two distinct completion times the reader reports insufficient data.

## Can we skip compression locally?

The [first Rex measurements](rex-profile.md#send-pixels-through-local-shared-memory) found the biggest opportunity in the server. Passing the same RGB pixels through a local shared object cut combined saver and server CPU from 102% to 57% of a core on an unattached server. It also missed nine more updates. A bounded wait helped the writer catch late paints.

With the [Mac app showing the fly-through](rex-profile.md#same-pane-both-orders), shared RGB saved 17% across Hubble, Rex server and viewer in a comparison with matched warm-ups and reversed order. Both transfers averaged about 60 changes per second. Each had four gaps longer than two target periods across two runs. Choose shared RGB locally for the lower cost. Keep recording window changes alongside sender timings, since the producer can finish on time while the window updates unevenly. Measure network traffic at the link. The name of a shared object costs very little to send, even when its contents are large.

The visible runs forced each format. We then added [automatic selection](rust-flight.md#choose-a-transfer-at-startup) as an opt-in. A short check on an isolated Rex server selected shared RGB and sent 77 full images of 1,010,988 bytes each. In a pseudo-terminal, an OK reply without unlinking the probe fell back to PNG. Refusing both formats selected zlib. A reader that stopped releasing full images after a successful probe still triggered the timeout. Switching mid-transfer would complicate ownership of the last image, so automatic selection ends before the first paint.

## What changes on a fly-through?

We kept the single spiral as a control. After sharing its projection code with the [new scene](rust-flight.md#fly-through-a-group-of-galaxies), we compared twelve seed 3 poses with `8fde446`. The RGB composites and transparent RGBA foregrounds matched exactly at 759 × 444, including both sides of the first sky change and the fade.

**Motion through the disk.** The Lua saver's `Field:rate` and `Field:carry` describe how the three layers accelerate. With normal speed and the rush starting at second 11, the disk grows by a factor of `1 / (1 - t × ln(2) / 6)` at time `t` after entry. The gas and stars start at their own doubling rates and pick up speed as the disk accelerates. The [Rust pass](../rust/terminal/src/bin/hubble-hd/pass.rs) integrates these rates directly. We compared seven points, from six seconds before entry to the tenfold zoom at exit. The largest relative difference from Lua's 50 ms integration steps was under 0.02%. The camera path and artwork remain specific to the Rust experiment.

**Distant detail.** A single sample of a 1,024-pixel disk projected just 80 pixels wide can miss a star cluster and find it again on the next frame. For the new scene we precompute progressively smaller images by averaging groups of four pixels. At each projected radius we blend two adjacent resolutions, keeping the same pixel centers. The single-spiral control keeps its original sampler.

We translated the disk one twelfth of a pixel per frame over 25 frames. For each color channel we compared the change in brightness between frames with the change in an 8 × 8 subpixel average. The root mean square error on a 0–255 scale fell from **6.244 with bilinear sampling to 0.879 with mipmaps**. This measures one source of shimmer in a controlled translation. Camera timing, terminal scaling and display cadence can still cause uneven motion. Check the [actual flight profile](rex-profile.md#through-the-disk) separately.

```fish
cargo test --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd compare_minification -- --ignored --nocapture
```

## When should the rate change?

The view looked better with Filtered, so the [first controller](../rust/terminal/src/cadence.rs) leaves the mode and scale alone. The display can change from one fresh pose every tick to one every other tick. With a 60 Hz ceiling those targets are 60 and 30 updates per second. The animation clock never slows. A lower rate can still make motion look less smooth. This is why [adaptation](rust-flight.md#adapt-to-a-slow-machine-or-reader) is optional.

After the first placement, compare the longer of worker time (paint plus encode) and image write time to the requested period. Those stages can overlap. A missing paint or a shared memory reader still holding its image also counts as late. Deliberate waits for the byte budget contribute no late samples.

- **Slow down** after two consecutive windows in which at least one quarter of samples were late or took a full period. Each window spans at least half a second and includes at least three observations.
- **Recover** after eight consecutive windows in which at least 90% of observations took at most three quarters of the original period. Requiring spare time at the higher rate avoids immediately slowing down again.
- **Resize** clears the evidence and admits the next update. It preserves a reduced rate until the new dimensions prove affordable.

The thresholds are starting values. In a controlled clock test, persistent pressure halved the rate, isolated delays left it alone and recovery took at least four seconds. We also replayed the first 12 Filtered traces in the [measurement table](data/rex-measurements.csv). For each tick after the first image, we took the larger of the two elapsed work deltas or counted a missing batch as late. No replay asked for a rate change. This is a check against false triggers on recorded inputs. The original runs all used fixed settings.

In a local PTY we limited the reader to 24 Mb/s for the first two seconds of an eight-second run. The binary dropped to half rate at 1.23 seconds on its clock, returned to full rate at 6.70 seconds, omitted 165 ticks and sent 273 images. Dismissal took 15 ms. A separate run with a 4 Mb/s producer budget and a fast reader had zero transitions. The reader simulation exercises local write pressure. A terminal server can buffer images while the client falls behind, so the producer alone cannot detect every slow link.

**Measure the cost of waiting to recover.** We repeated the slowdown with the new scheduled clock during development, before the final resize and halo fixes. The two commands differed only in `adaptive`. Both ran the seed 3 pass at 0.375, 60 Hz and normal speed, using inline PNG at 1024 × 576. The reader ran freely again by seconds 2–6 on the saver clock. This is where the adaptive policy spends time checking for headroom.

| Setting | Total images | Total upload | Hubble CPU | Updates/s, 2–6 s | Camera step, 2–6 s | CPU, 2–6 s | Upload, 2–6 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fixed | 429 | 40.18 MB | 35.15% | 59.94 | 16.67 ms | 36.85% | 5.53 MB/s |
| Adaptive | 276 | 25.79 MB | 28.80% | 29.91 | 33.33 ms | 26.33% | 2.76 MB/s |

The controller stepped down at 1.17 seconds and returned at 6.68, skipping 164 ticks. During seconds 2–6 the camera advanced within 0.2% of real time in both runs. The adaptive flight took twice as large a step half as often. After second seven both took single steps again. The lower rate saves work even after pressure clears, at the cost of several seconds of less fluid motion. These are two short sender traces. Keep adaptation opt-in until we can judge a transition on an attached client.

**Allow time for recovery.** With the same limit and `format=auto` falling back to PNG, one run slowed at 1.18 seconds and stayed at half rate through dismissal. A repeat slowed at 1.21 seconds and recovered at 6.72 seconds. Only the repeat retained per-tick data, so the first run's exact cause is unknown. At 30 Hz a half-second window can have 16 observations. Two above 12.5 ms leave only 14 of 16 with headroom. That restarts the eight-window streak even when both finish inside 16.67 ms. A [controlled clock test](../rust/terminal/src/cadence.rs) checks that boundary. Use the live timings as observations, since other work can delay recovery beyond a fixed cutoff.

```fish
set test_pass python3 tests/terminal.py --rust --check-trace --check-motion --pane 128x36x8x16
set scene mode=filtered format=png scale=0.375 adaptive=1 scene=pass
$test_pass --seconds 8 --read-mbps 24 --resume-after 2 mode=filtered format=png scale=0.375 adaptive=0 scene=pass
$test_pass --seconds 8 --read-mbps 24 --resume-after 2 $scene
$test_pass --seconds 8 --read-mbps 24 --resume-after 2 --shm-reader reject mode=filtered format=auto scale=0.375 adaptive=1 scene=pass
$test_pass --seconds 2.1 --expect-rate-changes 0 $scene mbps=4
```

Results depend on the machine. Omit `--expect-rate-changes` to inspect transitions on a different host. Keep a separate cap for known link limits or battery policy. Neither automatic power detection nor a change to Dense is part of this experiment.

## Should a remote viewer trigger a lower rate?

**Offer a lower rate when playback suffers.** In the [iPad trial](rex-profile.md#a-remote-ipad-and-a-local-viewer), the viewer liked the motion and Hubble spent an average of 0.118 ms writing each image on the Mac. A local viewer gave 0.128 ms. In both cases Rex read shared images locally. The viewer's location alone tells us little about the link or its ability to keep up.

The [iPhone field comparison](rex-profile.md#an-iphone-viewing-the-full-field) changed our advice for a viewer seeing frequent pauses and flashes. Start at 30 Hz and 0.25 scale there. Rex logged repeated data requests while the sender was close to 60 Hz. A controller using only Hubble write times would have little evidence to change rates. Keep the action explicit until we have a reliable viewer signal. A diagnostic can consult a server log without making the portable renderer depend on Rex.

**Try fewer colors before reducing resolution further.** At 30 Hz, shrinking the field to 0.1875 left short stalls on the phone. At 0.25 the [first indexed PNG trial](rex-traffic.md#one-minute-on-an-iphone) used 70.9% fewer outbound bytes at the Rex Tailscale helper than the shared RGB trial. The viewer reported smoother motion, though bright galaxies lost detail. Hubble spent 19.26 more percentage points of a core. The revised [fixed palette](rex-traffic.md#keeping-color-in-bright-galaxies) improves the bright areas offline while keeping the same sampling grid, camera speed and rate. Keep `format=png8` an explicit choice. A remote viewer can have a fast link, and every viewer of a pane sees the same image.

Both original iPad and local exit reports showed five ticks without an update. That number combines startup with any later holds and misses deadlines the clock skipped entirely. The [exit summary](rust-flight.md#read-the-exit-summary) now records when the first batch finished and times the gaps between batches for the whole flight. Compare those gaps with viewer timestamps. If the sender is regular while the viewer stalls, look downstream before changing the painter.

**A short write can hide a long wait.** In a separate [simulated terminal](../tests/shm_reader.py), we held the second shared image for 90 ms. Hubble's longest write was 1.1 ms and `skipped_ticks` stayed at zero. Waiting for the reader to release the image happened between writes. Both Hubble and the test reader measured one gap over 25 ms, about 116 ms. This checks the diagnostic without attributing a delay to the iPad.

```fish
python3 tests/terminal.py --rust --pane 128x36x8x16 --stats --seconds 1.55 --check-motion --shm-reader delay scene=pass mode=filtered format=auto scale=0.375 fps=60
```

**Where to count bytes.** With the [Mac app attached](rex-traffic.md), Hubble handed off 1.47 GB of shared RGB and Rex sent 400 MB down the pane's stream. PNG reduced that stream to 380 MB at higher CPU cost. The winner on bytes changed twice within one flight. Measure both the close pass and the sparse sky. Count traffic independently at the sender, terminal server and network connection before using it to set a limit.

**Inspect the observer.** Repeated visibility checks [overlapped 52 of 53 long gaps](rex-traffic.md#a-measurement-that-can-introduce-jitter) in the Mac window data. A second [counter experiment](rex-traffic.md#why-follow-one-counter-continuously) showed how closing a socket can make a fresh process total smaller and how the monitor itself can burn a core on closed input. Check a known transfer, close the socket and measure the monitor's CPU before trusting either timing or traffic results.

**End a timed run inside the saver.** On Unix, Hubble HD handles HUP, INT and TERM in every Rust format, but a wrapper must still find and signal the right process. The [optional timer](rust-flight.md#fly-through-a-group-of-galaxies) uses the same cleanup path as a key. In a simulated terminal, expiry released an outstanding shared object, and a timed PNG run reported the test resize. A click could still dismiss a longer run. The timer uses the renderer's clock after probes. An actual viewer can lag it.

## Can one pane adapt to three viewers?

**We can detect changes in attached apps. We can't tell which screen is falling behind.** A MacBook, iPad and iPhone can share one session. If the Mac owns the pane, Rex can use its dimensions while the phone is struggling or even looking at another window. Hubble paints once into a single terminal. A lower rate, a smaller image or a coarser palette changes the flight for all three.

We checked the public API and local method schemas on Rex `1.1.0-snapshot.3518`, API revision 57, on 21 December 2026. We also tried competing size requests on a private server with CLI clients. We didn't measure three screens at once.

We rechecked the [server methods](https://www.superlogical.com/rex/docs/reference/api#clientlist), [events](https://www.superlogical.com/rex/docs/reference/events#session-events) and installed `client.list`, `client.inspect` and `com.superlogical.terminal.size` schemas on `1.1.0-snapshot.3640`, revision 64. We still found no per-viewer presentation times or queue depth. The session filter also leaves out connections that used only `session.attach_all`. A list of attached clients cannot certify which screens are showing this pane.

**On iOS**, Settings → Developer Mode → [Network Diagnostics](https://www.superlogical.com/rex/docs/reference/ios-settings#setting-developer-mode-network-diagnostics) shows the network path and host connections and logs built-in Tailscale activity. It can help correlate a path change or reconnect with a pause. Neither that description nor the [client inspection API](https://www.superlogical.com/rex/docs/reference/api#clientinspect) documents when a particular image reached the screen. The [iPad placement pairs](tablet-resolution.md#did-steadier-placement-help-on-the-ipad) had no such network observations.

| Question | What a Rex adapter can learn | Limit |
| --- | --- | --- |
| Which apps are attached? | [`client.list`](https://www.superlogical.com/rex/docs/reference/api#clientlist) with an explicit `session_id` and `kinds = { "app" }` returns app connections. [Session events](https://www.superlogical.com/rex/docs/reference/events#session-events) include `client_connected`, `client_disconnected` and `client_connection_changed` on loss or recovery. | An attachment doesn't prove the app is watching the block. A lost client can stay listed for 60 seconds. Both phones and tablets can report `ios`. A name, label or transport can't predict available bandwidth. |
| Whose size won? | [Block ownership](https://www.superlogical.com/rex/docs/reference/api#sessionownblock) settles competing requests. `block_owner_changed` reports handoffs. [`terminal.size_changed`](https://www.superlogical.com/rex/docs/reference/events#terminal-events) gives the applied grid, cell dimensions and the client whose size was used. | A resize can come from the same viewer. An additional viewer may cause no resize at all. The saver sees one terminal size. |
| What did the other clients request? | The installed `com.superlogical.terminal.size` method returns `desired` entries with client ID, columns, rows and request time, newest first. Join these to the app list by ID. | Only the applied grid includes cell pixel dimensions. Requested grids can be stale. They say nothing about display cadence or how quickly a device can decode a frame. |
| Who is keeping up? | [`data.connect`](https://www.superlogical.com/rex/docs/reference/api#dataconnect) issues a ticket to open a block stream. Hubble times its own work, writes and shared-image waits. | None of those observations give per-viewer visibility, queue delay, dropped or presented frames, battery state or spare capacity. Even a successful stream request doesn't confirm a displayed frame. |

The [screensaver manager](https://github.com/kevinswiber/screensaver.rex/blob/333dc456b2934e1b7d1c92de7ca3756861c901a9/lua/screensaver/pane.lua#L171-L203) already uses `client.list` to select sessions at idle time. It skips lost connections and deduplicates sessions. A [Lua listener](https://www.superlogical.com/rex/docs/automate/lua-events) can refresh that information while the saver runs. Keep this in the Rex adapter and avoid querying the server every frame. The [block experiment](rendering.md#keeping-the-renderer-portable) showed that a live rate setting can reach a process.

**Why the writer can miss a struggling viewer.** [Rex Server 1.1.0-preview.1](https://www.superlogical.com/rex/changelog#server-1.1.0-preview.1) stopped waiting for clients that cease reading. The older all-clients queue rule from October cannot tell us how a slow but still reading iPad affects the sender today. A [sender trace](rex-profile.md#split-a-sender-gap) can separate a late wake from a slow local transfer, but neither identifies a particular viewer.

**Can we wait for a reply after each image?** We [tried KittyBrowser's status request](remote-checklist.md#who-answers-kittybrowsers-status-request) in an isolated Rex terminal. Even with no viewer attached, Rex answered after both a regular upload and a quiet replacement. This can tell us about local progress. It gives us no guarantee that a viewer has caught up.

**What to do now.** Choose the [phone profile](rust-field.md#keep-both-choices-in-rex) for a shared flight when the phone needs it. Leave the Mac setting alone when someone merely attaches. `adaptive=1` can respond to sustained trouble producing frames. In one [iPhone recording](pose-tracking.md#what-reached-the-iphone-recording) the same poses spanned 114.53 seconds on video and 29.87 seconds at the sender. No individual write took more than 11.861 ms of the 33.33 ms frame budget. The writer alone cannot tell us which viewer needs help. Separate panes running separate savers can use different settings today.

**What would change the decision.** Ask for a per-block signal from each visible viewer, such as a recent sustainable rate at the current image size or a sequence of presentation times and queue ages. A stable 30 Hz display and an ever-growing backlog at 30 Hz need different treatment. If the goal is to keep every visible screen current, cap the shared rate at the lowest sustained viewer budget, the user's cap or the host limit, whichever is lower. Drop only after sustained pressure, recover more slowly, age out stale hints and ignore background viewers. Missing feedback means unknown. Keep the camera on elapsed time. Independent rates or colors from one saver would need Rex to adapt delivery separately for each viewer while preserving the terminal's image and placement state.

**Test before enabling it.** Keep the Mac as owner, join from a phone and a tablet, slow just one link and compare each screen's presented frame numbers with the sender. Background the slow viewer, reconnect it, then switch owners without changing link speed. Check that membership and size changes alone never cause a downgrade and that old limits expire. A sum of Tailscale traffic across clients can't answer this question.

### When nobody is watching

On 23 December 2026 the [v0.1.0 no-app trial](unseen.md) still delivered 898 images to Rex in 15 seconds. A minimized Rex layer continued to run. Investigate the last app leaving in the screensaver manager. Keep immediate placement and the standalone clock unchanged. An attached app, pane owner or fast write does not establish that anyone saw a frame.

### Inspect one shared pane

Run the [read-only diagnostic](../tests/rex_viewers.lua) from another terminal on the server host. Substitute the target session and block IDs. The first invocation takes one snapshot. The second watches for changes for a minute. Neither starts a saver, takes ownership or requests a resize.

```fish
set session_id 'SESSION_ID'
set block_id 'BLOCK_ID'
rex --autostart=false do -s "$session_id" -b "$block_id" tests/rex_viewers.lua
rex --autostart=false do -s "$session_id" -b "$block_id" tests/rex_viewers.lua watch=1 --for 60s
```

Example with [simulated app records](../tests/viewers_spec.lua) for two iOS devices and a Mac.

```text
applied=144x42 owner=app requests=3 apps=3 lost=0 *macos=144x42 ios=48x36 ios=96x40
```

`*` marks the owner. `?` means no matching request. `requests` counts all clients with a stored size. `apps` counts attached apps excluding `lost`. `owner=other` means the owner didn't match a current app. Add `layout=1` to also read [tab and layer state](unseen.md#observe-a-pane) and watch view changes. A client can change between API calls. The script omits IDs and labels, combines events for 200 ms and prints only changes to the summary. It can miss brief changes and identical-looking replacements. Run a new snapshot for the latest requests. Keep this observer out of timing trials.

**What the private server actually did.** Three CLI clients attached to one terminal, requested ownership in turn with `mode=request` and asked for 144 × 42, 96 × 40 and 48 × 36. The terminal kept the first size while reporting all three requests. When the owner left, the most recent waiting client got its 48 × 36. After all three left, the terminal still had that size and the request list was empty.

In a second test, the owner requested 128 × 43. A non-owner asked for 64 × 30, then 52 × 38. A fresh query showed 52 × 38 while the applied size remained 128 × 43. There were only two `terminal.size_changed` events in the whole sequence, one for the initial owner and one when the new owner took over at 52 × 38. The listener saw the handoff. Both CLI clients were correctly excluded from `apps`. This is why an event-driven list needs an occasional fresh query when exact sizes matter.

## Which star samples can we skip?

In the [two shared RGB trials](rex-traffic.md), Hubble spent about 3.6 ms of worker CPU painting each frame and less than 0.1 ms preparing the shared transfer. We looked at star painting because the new sky redraws every frame.

Each [glow](../rust/terminal/src/bin/hubble-hd/galaxy.rs) adds a Gaussian spot to the view. It truncates each channel to a byte **before** adding it to the background. If the brightest channel peaks at `p`, no channel can contribute beyond `radius × sqrt(ln(p))`. Skip the whole spot if `p < 1`. We add 0.01 inside the square root to leave about a 1% margin below the first byte threshold. Keep the old bounds when they are tighter. The calculation inside the smaller rectangle is unchanged. This argument depends on where the rounding happens. It would lose light in a renderer that accumulated fractional contributions.

| Filtered scene | Samples | Original CPU per image | Bounded glow | Reduction |
| --- | ---: | ---: | ---: | ---: |
| Stars | 759 × 444 | 0.574 ms | 0.441 ms | 23.2% |
| Pass | 759 × 444 | 2.406 ms | 2.264 ms | 5.9% |
| Stars | 1012 × 592 | 0.652 ms | 0.487 ms | 25.3% |
| Pass | 1012 × 592 | 3.819 ms | 3.598 ms | 5.8% |

**Keep the tighter bounds.** Every one of the 539,193,600 RGB bytes in the [384 image pairs](data/filtered-glow.csv) matched. Both render orders favored the change. Time fell in 87 of 96 pass samples at 0.375 and 93 at 0.5. The unit test compares another 1,600 spots with the original footprint, including clipped halos and bright peaks. During seconds 14–18 at 0.375 the pass improved just 1.4%. The disk and foreground still dominate there.

**Method.** Compare the renderer at `a54eb7b` with the bounded version in the same release process on the test Mac. Construct each scene once, warm at 7 s and render seed 3 at `0.125 + 0.25 × i` seconds for `i = 0…95`. Use a 2916 × 1705 pane and scales 0.375 and 0.5. Alternate which version runs first in an ABBA sequence. Time [`Scene::filtered`](../rust/terminal/src/bin/hubble-hd/scene.rs) with the thread CPU clock, then compare both rasters outside that interval. The table shows arithmetic means. The CSV also records elapsed time. This excludes scene setup, encoding, terminal writes and Rex. The rate and power savings in a running viewer remain unmeasured.

## Two shortcuts we left out

The close pass still spends most of its time painting the spiral and foreground layers. We tested two shortcuts on the [same seed, sizes and times](#which-star-samples-can-we-skip). All images matched the baseline at `0c9317d`.

| Variant | Pass at 0.375 | 14–18 s at 0.375 | Pass at 0.5 | 14–18 s at 0.5 |
| --- | ---: | ---: | ---: | ---: |
| A · Current painter | 2.305 ms | 6.204 ms | 3.750 ms | 10.062 ms |
| B · Skip empty gas after sampling | 2.397 ms | 6.572 ms | 3.852 ms | 10.550 ms |
| C · Share four interpolation weights | 2.339 ms | 6.337 ms | 3.721 ms | 9.943 ms |
| D · Both changes | 2.365 ms | 6.478 ms | 3.836 ms | 10.467 ms |

The [per-frame data](data/filtered-layers.csv) give painting CPU for all four versions in nanoseconds. We rotated order so each version ran first, second, third and fourth equally often. Each close interval contains 16 of the 96 samples.

- **B** checked for four zero channels before blending the foreground gas. Both the color it emits and the light it absorbs must be zero. The extra branch still paid for interpolation and the close section cost 5.9% more at 0.375. The other scale also got slower.
- **C** multiplied horizontal and vertical weights together once, then used the resulting four integers for all channels, retaining the same final rounding. It saved 0.8% over the half-scale pass but cost 1.5% at 0.375. The sign varied with order. Combining both changes cost more at both scales.

**Repeat the painter profile.** On macOS or Linux, this [manual test](../rust/terminal/src/bin/hubble-hd/cost.rs) emits CSV rows for the current checkout, using the same 384 star and pass samples. It builds the scenes before timing, checksums each completed raster after timing and prints only after the last sample. It takes no control of a terminal.

```fish
cargo test --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd cost::profile_filtered_paint -- --ignored --exact --nocapture --test-threads=1
```

Compare the same scene, dimensions, seed and camera time across revisions on the same host. A change in `rgb_crc32` is a reason to inspect the pixels. When claiming byte equality, compare the complete buffers as we did above. Compare full-pass and close-approach CPU separately. For a small difference, vary run order and keep each revision's result separate. Avoid a fixed timing threshold in the test suite.

## Why port the field first

The repeating pass prepares the same two spirals once. The [endless field](rust-field.md) prepared eight large galaxies in the first 45 seconds of seed 3. It also has to turn, fade between groups, light supernovae and draw two moving populations of small galaxies. Reducing a fixed spiral's cost could miss most of that work.

That mattered in the [first timed comparison](rust-field.md#what-the-port-costs). Both scenes sent 60 updates/s to a test terminal after startup at 0.375 scale. Moving from the pass to the field raised saver CPU from 39.80% to 50.48% of one core and peak resident memory from 15 to 119 MiB. Each frame still used 1,010,988 shared RGB bytes. Detail and transfer are separate choices. The same dimensions also say little about a compressed stream, where the contents matter.

### Keep a new galaxy from popping into view

Plan encounters 30 camera seconds ahead. Paint the initial previews together and make at most one new preview on subsequent ticks, while the group is still invisible. A skipped interval can bring a group straight into view. Without a fallback, a sparse flight with no sky or foreground stars could go black. Keep a small picture of each kind ready for that case. Avoid changing a visible fallback to another preview.

Only one background worker prepares a large texture and its smaller filtered versions at a time. Keep up to five detailed portraits. Begin the 1.2 camera second blend when the texture is ready and entry is at most six camera seconds away. An early result waits, a late result can fade in and an obsolete result is discarded. A resize reprojects the same scene. Input and terminal cleanup do not wait for the worker.

The camera follows elapsed travel time. Rotation, flares and the birth and fade of nearby stars and gas have their own timing. Slowing the zoom used to prolong a supernova and suppress further events. The field now allows a second flare on a long approach after the first one's 14 wall seconds have elapsed. Tests cover slow and skipped approaches, a resize during a turn, a passage exit and the former 24-second loop boundary.

For a motion check, render 2,700 poses at 60 Hz, finish each portrait synchronously and measure the root mean square change in RGB values between successive frames before video encoding. Divide each step by the median of up to three neighboring steps on each side, excluding the step itself. On seed 3 at detail 2 the ratios ranged from **0.978 to 1.032**, with the largest at 14.75 seconds. All 180 quarter-second checksums matched the [fixed-time profile](data/field-poses.csv). That rules out a large whole-frame step of the kind we saw at the old sky refreshes on this path. A small local jump, the timing of a background worker or a hold in the viewer could escape this check.

### Reuse the description of the sky

The first profile spent 1.60 ms per pose on the sky and 1.81 ms on the large galaxies. We tested three independent changes against the same starting code (`3634f55`). Each row covers 180 poses, spaced 250 ms apart, at 759 × 444, seed 3 and detail 2. CPU times exclude portrait generation. All four layers include the passage and foreground stars.

| [Run](data/field-poses.csv) | Change | Sky | Galaxies | All four layers |
| --- | --- | ---: | ---: | ---: |
| `initial` | Generate the distant galaxies from their seeds every frame | 1.600 ms | 1.813 ms | 4.025 ms |
| `colors` | Tabulate the three channel gains for radii of at least 32 pixels | 1.711 ms | 2.017 ms | 4.337 ms |
| `interpolation` | Interpolate with a shift and one multiply per channel | 1.600 ms | 1.821 ms | 4.039 ms |
| `cached` | Remember birth positions, shapes and colors at each depth | 1.396 ms | 1.808 ms | 3.817 ms |

All 180 RGB checksums agreed across the four runs. The table and interpolation changes showed no saving, so we left both out. Caching birth traits saved **12.8% of sky CPU** and **5.2% across the four layers** in this sample. These are single runs. Separate byte comparisons against the original sky matched all 183,147,060 RGB bytes over 191 poses, including another seed, a density change, two aspect ratios and a one-day jump.

Keep eight batches of births at each depth and reuse their slots. At `crowd=1` that stores up to 33,752 descriptions, about 1.42 MiB on this build. Reproject, filter and fade at each pose. Caching a projected sky would bring back the [periodic sampling change](#why-the-sky-jumped-every-358-seconds).

[Reducing texture detail](rust-field.md#how-much-memory-can-detail-save) saved much more memory than frame CPU. Keep detail 2 as the reference and offer 0 for a smaller working set. Switching detail during the approach could move individual stars. When sustained load is the problem, adjust cadence first.

### How long do we need the textures?

Two changes reduced the offline peak without lowering detail. Each [resource trial](data/field-resources.csv) ran in a fresh process with the [same release profile](rust-field.md#reproduce-the-checks). Compare the detail 2 rows in order.

| Run | What changed | Peak resident memory | CPU for eight portraits |
| --- | --- | ---: | ---: |
| `detail2` | Full dust map and a 16 camera second lead | 109.69 MiB | 2.086 s |
| `dust` | Keep only adjacent rows of dust | 106.11 MiB | 2.082 s |
| `final2` | Also start the next portraits closer to their first use | 94.00 MiB | 2.063 s |

**Look at allocation lifetime.** A 1536 × 1536 spiral used 9 MiB of dust samples. To light one row, the steepest slope needs only six rows on either side, including the extra sample for interpolation. Recycle 13 rows, or 78 KiB of samples. Keep absolute coordinates for the interpolation weights. All three floating-point channels matched bit for bit on 5,125,633 test pixels across six sizes. The whole process peak fell by only 3.58 MiB. Adding up buffer sizes can overstate the effect on resident memory.

**Use wall time for preparation.** A detailed portrait can start to appear six camera seconds before entry. The original worker could start ten camera seconds before that. At speed 0.05 the portrait could sit unused for nearly 200 real seconds. The revised schedule allows six real seconds for preparation, one per slot and a spare tick at 1 Hz. Cap the total lead at the original 16 camera seconds for fast flights. At normal speed two requests that used to start at 14.25 seconds now start at 18.25, after the first group has left. The visible blend still follows the camera. A busy worker can miss the preferred start and leave the preview visible longer.

The two changes together cut this peak by **14.3%** at detail 2. All three tiers prepared the same eight portraits before and after. All 540 RGB checksums matched at corresponding detail and time. All 15 saved stills also matched byte for byte. The small CPU differences are inconclusive. This experiment covers a seeded offline flight. The [terminal follow-up](rust-field.md#same-flight-with-smaller-maps) measures peak memory while the worker runs concurrently.

## Smaller maps with the same stars

**Keep the reference picture and spend less memory deciding where stars go.** At detail 2 a portrait starts with 27 MiB of linear RGB. The [painter](../rust/terminal/src/bin/hubble-hd/catalog/light.rs) also used two 1536 × 1536 maps of 32-bit densities to decide whether to place a star or a bright cloud at a random point. Rounding a single acceptance decision differently consumes a different sequence of random numbers. All later stars could move.

Keep the means at their original precision. For each pixel, store only the upper 16 bits of the nonnegative density. If the high bits differ from those of the random threshold, their order gives the exact comparison. If they match, evaluate the same pixel again at full precision with no random draws. This halves the map payload from 18 to 9 MiB. The technique depends on a deterministic painter and a nonnegative threshold. The two maps are freed before the diffusion pass, so the process peak can change by less than 9 MiB.

Separately, the [sampler](../rust/terminal/src/bin/hubble-hd/raster.rs) uses a single conversion to split a coordinate into a pixel index and an eight-bit weight. Scaling by 256 moves the binary point without changing which side of a weight boundary a sample falls on. The edge tests include adjacent representable floats around every weight.

### What changed in the profile?

We ran the [fixed poses](rust-field.md#reproduce-the-checks) in fresh release processes on an M4 Max on battery with macOS 27.2.1 and Rust 1.100.0. Each [row](data/field-efficiency.csv) includes 180 poses at 759 × 444, seed 3, detail 2 and eight portraits. The last two runs repeat the combined changes and the control in reverse order. The executable hashes matched the corresponding first runs.

| Run in order | Difference | Peak RSS | Portrait CPU | Four layers per pose |
| --- | --- | ---: | ---: | ---: |
| `control` | `8c7efc3` | 90.03 MiB | 2.132 s | 3.860 ms |
| `axes` | Sampler alone | 89.42 MiB | 2.124 s | 3.697 ms |
| `halves` | Sampler and smaller maps, `322a6a4` | 82.39 MiB | 2.155 s | 3.729 ms |
| `inline` | Force the bilinear sample inline | 85.25 MiB | 2.143 s | 4.247 ms |
| `four` | Also inline the level blend and load four pixels directly | 83.23 MiB | 2.155 s | 3.740 ms |
| `rows` | Sort distant galaxies and skip offscreen rows | 77.66 MiB | 2.143 s | 3.695 ms |
| `final` | Repeat `halves` | 83.59 MiB | 2.195 s | 3.829 ms |
| `control2` | Repeat `control` | 88.84 MiB | 2.153 s | 3.854 ms |

The two control peaks averaged **89.44 MiB**. The two combined peaks averaged **82.99 MiB**, down 7.2%. Mean drawing CPU fell 2.0%, from 3.857 to 3.779 ms. The reduction ranged from 0.7% to 3.4% across the two pairs. Preparing all eight portraits cost an extra 33 ms on average. In the [concurrent terminal runs](rust-field.md#same-flight-with-smaller-maps) the peak fell 4 MiB and CPU barely changed. Treat this as a memory saving.

All eight runs matched the `final2` [camera times, job counts and RGB checksums](data/field-poses.csv). A separate byte comparison of the original and compact painters covered all 17 kinds at size 96 with seed 3 and relief 1, and at size 320 with seed 391 and relief 0.7. All 5,692,416 RGB bytes matched.

**Three variants left out.** Rows marked with `+` in the data are experiments on top of `322a6a4`. Forcing inlining in just the sampler slowed the four layers by 13.9% relative to `halves`. The compiler moved the call boundary into the level blend. Forcing both and writing out the channel loops removed the calls but gave no saving. Sorting each population by height at birth and searching the visible range saved just 0.034 ms per pose. Its low peak in one process doesn't establish a saving in portrait storage. We kept the simpler traversal.

## Sampling the same pixels for less CPU

After the [smooth iPhone flight](rex-traffic.md#thirty-seconds-on-the-iphone), we wanted to keep the picture, speed and requested rate. A short macOS sample of the [paired phone render](../rust/terminal/src/bin/hubble-hd/field/tests.rs) pointed to two costs. Hubble generates clouds when it prepares a galaxy. It interpolates colors every time the camera sees one. The offline render prepares whole galaxies between sparse frames, so its sample counts overstate the relative cost of preparation during playback.

The [fixed pose runs](data/field-sampling.csv) measured the two costs separately on an M4 Max on AC power, macOS 27.2.1, Rust 1.100.0. Each fresh release process used seed 3, detail 2 and 180 quarter-second poses at 759 × 444 (scale 0.375). These are means of the three `base` runs at `538fccb` and the two `candidate` runs of the final code. The last three ran candidate, base, candidate.

| Thread CPU | Original | Updated | Saving |
| --- | ---: | ---: | ---: |
| Sky per pose | 1.319 ms | 1.224 ms | 7.2% |
| Large galaxies per pose | 1.692 ms | 1.405 ms | 17.0% |
| Gas and passing stars per pose | 0.534 ms | 0.463 ms | 13.3% |
| All four layers including foreground stars per pose | 3.566 ms | 3.114 ms | **12.7%** |
| Prepare eight large galaxies in total | 2.056 s | 1.950 s | **5.1%** |

**Check the four neighbors together.** Inside a [texture](../rust/terminal/src/bin/hubble-hd/raster.rs) the lower right neighbor is one row and one pixel past the upper left. Check that span once and blend the four colors with the same integer weights and rounding. Only the last row or column needs separate clamping. This also covers images one pixel wide or tall.

The first attempt (`interior1`) took **4.178 ms**. The release code called an array construction helper at each sample. Passing four references to a small inline channel loop brought that to **3.116 and 3.133 ms** (`cells`). Those runs and the two `border` controls (3.553 and 3.529 ms) used the same cloud generator. The earlier [inlining experiment](#what-changed-in-the-profile) alone had been slower. Check generated code and time the whole draw before keeping a hint.

**Store the change to the next cloud value.** The [noise table](../rust/terminal/src/bin/hubble-hd/catalog/light.rs) now pairs each random value with its difference to the next column, wrapping within the row. This preserves the random stream and interpolation order. It costs 512 KiB instead of 256 KiB while painting a galaxy. The finished portrait retains only the mipmaps.

Copying just the edges into a 257 × 257 table (`border`) took 1.983 and 1.991 seconds for eight portraits. Storing both rows of each cell (`slopes1`) took 1.909 seconds and a 1 MiB table plus a temporary grid. The smaller pair table (`pairs1`) took 1.952 seconds. We kept the pairs. The extra 512 KiB bought only 43 ms over eight portraits in this single comparison. Process peaks varied across repeats, so we don't infer a memory saving from them.

All 12 runs matched the camera times, portrait counts and RGB checksums of all 180 [reference poses](data/field-poses.csv) in `final2`. At 0.25 and 0.21875 the candidate matched all 480 [PNG8 upload lengths](data/phone-scale.csv). We compared the actual PNG bytes at nine poses per scale. All 18 files matched. Equal lengths alone would leave the image unverified. See the [terminal comparison](rust-field.md#cpu-at-the-phone-settings) for the cost of running the complete sender.

## Does a placement delay smooth the sender?

**Usually, in a simulated terminal. Keep it optional.** At 30 Hz the camera advances every 33⅓ ms. If two consecutive uploads finish 15 ms and 2 ms into their ticks, the sender places those images just 20⅓ ms apart. A late image followed by a quick catch-up can look uneven even at 30 updates per second.

The [PNG8 experiment](rust-field.md#timing-png8-placements) gives the transfer the first 8 ms of each tick. The old image stays visible until both the upload and that part of the tick are complete. The same two placements would now be 26⅓ ms apart. A transfer that finishes late gets no extra wait. The camera, worker and next deadline keep their original schedules. There is no additional frame queue.

We tested **one release binary** (`609bf97`) in four fresh processes on an M4 Max on AC power (macOS 27.2.1, Rust 1.100.0). Each ran the full field at seed 3, Filtered, detail 2, PNG8, scale 0.21875, 1219 × 2070 pane, 30 Hz, normal speed and no rate or bandwidth adjustment. After short checks of both settings, we reversed their order in the second pair. Each trace has 900 ticks. The test terminal checked transfers, placements and camera progression. These are times at Hubble's placement flush. Rex, the network and the phone display were outside this test.

| Run in order | Earliest placement | Fresh Hz | p95 error | p99 error | Short | Late | Longest |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A1 | Immediate | 29.966 | 11.467 ms | 18.542 ms | 10 | 10 | 60.532 ms |
| B1 | 8 ms | 29.900 | 5.905 ms | 13.516 ms | 1 | 4 | **78.902 ms** |
| B2 | 8 ms | 30.000 | 3.954 ms | 9.993 ms | 0 | 0 | 47.035 ms |
| A2 | Immediate | 29.998 | 9.014 ms | 18.290 ms | 6 | 6 | 57.982 ms |

Of the [3,584 intervals between fresh images](data/placement.csv), 466 missed the target by more than 2 ms with immediate placement and 177 with the delay. Short gaps (under half a period) fell from 16 to 1. Late gaps (over 50 ms) fell from 16 to 4. The mean time from scheduled tick to placement rose from 3.66 to 8.97 ms. Mean saver CPU was close at 39.76% and 39.30% of one core. B2 and A2 each sent 79,524,401 image command bytes across 898 uploads.

**The worst pause got longer.** At 6.020 s in B1, 25.411 ms had passed since the previous placement when the tick woke. The transfer took 2.493 ms, the placement wait took **50.929 ms** and other work took 0.069 ms. The next interval was 21.903 ms. A timer specifies when the program wants to wake up. It can't guarantee when it will run again. The trace doesn't identify the cause of that delay. Across B1, one deadline expired and the camera advanced by multiple steps three times. Keep the worst case and the step counts alongside the percentiles.

We also deliberately slowed the reader. None of 38 closing writes over 8.01 ms had any placement wait. Waiting resumed when the reader caught up. In separate 4 Hz tests with a 100 ms offset, a click and a resize each canceled an uploaded image before placement. After the resize, the first visible pose was still zero at the new size. A 1.05 s timer skipped an upload whose earliest placement was 1.10 s. A write already in progress can still overrun a deadline.

### Repeat the placement comparison

Use the [release build](rust-field.md) from the repository root. Each trace needs a new path. The harness includes about 0.2 s of startup before the 30-second sample. Check the actual tick counts, pane and elapsed times before comparing.

```fish
set logs (mktemp -d)
set trial python3 tests/terminal.py --rust --check-trace --check-motion --pane 53x46x23x45
set phone scene=field seed=3 fps=30 scale=0.21875 format=png8
for run in A1 B1 B2 A2
    set delay 0
    if string match -q 'B*' $run
        set delay 8
    end
    $trial --seconds 30.2 --save-trace "$logs/$run.csv" $phone place_ms=$delay
    python3 tests/flight_profile.py "$logs/$run.csv" --check-poses 30 1
end
python3 tests/flight_profile.py "$logs/B1.csv" --gaps-above 50
```

For the table, select rows where `skies` increases. Compute fresh Hz as the number of gaps divided by the time from first to last selected row. For each gap, take the absolute difference from 1000/30 ms. Sort those errors and take the nearest-rank percentiles. The [trace reader](rex-profile.md#split-a-sender-gap) reports them with `--check-poses`. In the CSV, `mean_offset_ms` averages `(elapsed_us - scheduled_us) / 1000` over the selected rows. `wait_ms` is cumulative time inside the placement wait. A resize can place an old image again, so count those placements separately when using a real pane.

### Did the iPhone viewer see a difference?

**Both settings looked smooth in three iPhone comparisons.** The second flight looked softer in two pairs, even when we reversed the order. On 21 December 2026, each [same-pane test](rust-field.md#compare-placement-times-in-one-pane) used two 30-second field flights, seed 3, PNG8, 30 Hz, detail 2 and scale 0.21875. The [test program at the time](https://github.com/kevinswiber/hubble.rex/blob/f601298/tests/placement.py) changed only the earliest placement time between flights.

| Run in order | Offset setting | Fresh Hz | p95 error | Mean offset | Short | Late | Longest | Saver CPU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0 ms | 29.998 | 8.084 ms | 4.252 ms | 2 | 2 | 60.454 ms | 40.3% |
| 2 | 8 ms | 30.001 | 5.461 ms | 9.170 ms | 0 | 0 | 49.479 ms | 39.9% |
| 3 | 0 ms | 29.998 | 7.640 ms | 3.917 ms | 2 | 0 | 49.744 ms | 37.1% |
| 4 | 8 ms | 30.001 | 3.974 ms | 9.165 ms | 0 | 0 | 47.433 ms | 37.2% |
| 5 | 8 ms | 30.001 | 4.065 ms | 9.138 ms | 0 | 0 | 45.769 ms | 37.3% |
| 6 | 0 ms | 30.000 | 8.517 ms | 4.069 ms | 1 | 1 | 51.396 ms | 37.5% |

**Runs 1 and 2 stayed at 1219 × 2070.** Both looked equally smooth. The [sender report](data/iphone-placement.csv) shows 32.4% lower p95 interval error and an extra 4.918 ms from scheduled tick to placement on average. The longest gaps ended at 4.062 and 15.892 seconds. Their final writes took 26.962 and 23.047 ms, already past either target, so the placement wait was zero in both. The longest gap in the second run was only 0.521 ms below the late threshold.

**Runs 3 and 4 included two resizes and two pixel sizes.** Both looked smooth, but the viewer found run 4 a little blurrier and the highlights more blown out. In its longest interval the closing write took 1.464 ms and the wait took 20.351 ms, longer than the requested offset. The original report combined size changes across the pair. We can't recover which flight resized or the dimensions from it. The CSV leaves those pane sizes blank and repeats the pair totals for context. Don't add those totals across the two rows.

**Runs 5 and 6 reversed the order in a stable pane.** The reported summary ended at “Stable pane” before the dimensions. The delay still reduced the sender's p95 interval error, by 52.3%, at a cost of 5.069 ms in average offset. The second flight again looked blurrier with brighter highlights. This time it used immediate placement. A resize during the pair cannot explain both observations.

**Keep immediate placement.** No deadlines expired, and the viewer saw no motion benefit from the extra delay. The delay starts after image encoding and upload. It doesn't adjust resolution, color or exposure. A resize can change the [sample grid](../rust/terminal/src/bin/hubble-hd/camera.rs). The availability of detailed portraits and which frames a viewer sees can also vary. We have no display timestamps or traffic samples for these pairs. Sender offset alone can't measure end-to-end delay.

**Investigate the order effect separately.** In the four earlier [simulated runs](#does-a-placement-delay-smooth-the-sender), all 894 camera positions present in every run had identical upload lengths. We joined fresh rows by camera tick and compared the increment in `upload_bytes` on each closing tick. Equal lengths leave the actual image contents unknown. The six phone runs above predate the image checksums.

### Do repeated flights send the same images?

**The two 30-second runs matched at all 898 camera positions.** On 21 December 2026 we ran `9011bd2` twice in a simulated 1219 × 2070 terminal on the Mac. Each process started fresh with the same field, seed 3, Filtered, detail 2, normal speed, 30 Hz, PNG8, scale 0.21875 and immediate placement. We used the [terminal check](rex-profile.md#collect-another-trace) twice with `--seconds 31` and `seconds=30`, saving each trace with `--save-trace`. There was no Rex viewer or network connection in this test.

The [independent decoder](../tests/png8_reader.py) matched all 1,796 fresh placements to the sender checksums. Both flights used 260 × 441 images and sent 79,524,401 bytes of image commands. Each placed camera ticks 0 through 897 in order. Every checksum in one flight was distinct. The two flights agreed on every checksum and command length, with no unpaired images, resizes or expired ticks.

| Camera time | Shared positions | Matching PNG8 checksums |
| --- | ---: | ---: |
| Before the first blend | 55 | 55 |
| First blend, 1.829 to 3.029 s | 36 | 36 |
| After the first blend through just before 20 s | 509 | 509 |
| 20 to 30 s | 298 | 298 |

These are the scheduled blend times. At normal speed the first group [enters](../rust/terminal/src/bin/hubble-hd/field/journey.rs) at `6 × log2(0.42 / 0.17)`, about 7.829 camera seconds. Its [detailed portraits](../rust/terminal/src/bin/hubble-hd/field.rs) can start to replace the previews six seconds earlier. The fade takes 1.2 seconds. A late portrait can shift that transition. All 120 positions from 23 seconds up to 27 seconds matched during the bright approach.

The images agreed even though the timestamps in `elapsed_us` differed on 897 of the 898 placements. The longest interval grew from 46.812 ms to 51.066 ms on the repeat. This shows how a repeated image sequence can have different timing at the sender. We then tried the [same control on the phone](#did-the-phone-control-change-color).

**Why compare checksums?** The older [offline scale test](rex-traffic.md#where-the-phone-images-get-larger) and both new flights each used 92,529 bytes at the nominal 12.5-second position. Yet the saved 260 × 441 PNG had checksum `4029217277`, while both timed runs gave `1508599613`. All three used the same palette. The offline test used an earlier build, finished portraits synchronously and sampled exact quarter seconds. The live clock rounds a period to 33,333,333 nanoseconds, so tick 375 falls 125 nanoseconds before 12.5 seconds. These comparisons illustrate the limits of equal lengths. They don't isolate the cause or magnitude of that pixel difference.

**Checks on the method.** Before the full pair, two 1.5-second runs placed images immediately and a third used an 8 ms offset. All 43 shared camera positions matched across the three runs. They ended before the first scheduled blend, which is why we ran the longer control.

Three checks covered other cases. At 0.25 the decoder matched all 43 images at 297 × 505. Resizing before a delayed placement at 4 Hz and `place_ms=100` left six uploads but only five new images. All five matched, and the discarded upload contributed no checksum. A full-color PNG run correctly reported no indexed checksums.

### Did the phone control change color?

**The viewer thought the second flight still looked a little softer and possibly warmer.** The sender's [PNG8 checksums](rex-profile.md#collect-another-trace) matched at **898 of 898 shared camera positions**, including the palette and pixel indices. The first flight had one extra image. The second had none that were unique to it.

For [runs 7 and 8](data/iphone-placement.csv) on 21 December 2026, the viewer ran [`--control`](rust-field.md#compare-placement-times-in-one-pane) from the same iPhone pane. Both 30-second flights used immediate placement, seed 3, Filtered, PNG8, 30 Hz, scale 0.21875 and detail 2. The pane stayed at 1219 × 2070 and Hubble drew 260 × 441 images throughout.

| Flight | Fresh images | Fresh Hz | Uploads | Saver CPU | p95 error | Short / late | Longest gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| First | 899 | 30.000 | 79.62 MB | 40.2% | 7.871 ms | 0 / 0 | 48.029 ms |
| Second | 898 | 29.997 | 79.52 MB | 39.8% | 8.389 ms | 2 / 1 | 56.959 ms |

The longest second-flight gap ended at 17.660 seconds. The closing tick spent 25.073 ms writing. Neither flight missed a scheduled tick. A change in the time between placements can affect motion. These measurements give no evidence of a systematic change to the source colors or sharpness. The phone's display timing, scaling and color remain unmeasured. [Apple describes](https://support.apple.com/en-us/109351) how True Tone responds to ambient light and Night Shift can warm the display. We don't know whether either setting was active or changed.

**Why one extra image?** All four phone pairs sent 899 fresh images first and 898 second, including the reversed and identical pairs. The [camera](../rust/terminal/src/bin/hubble-hd/present.rs) starts moving when its first image is ready. At a fixed stop time, starting one tick later can leave off the final image while preserving smooth motion. A missed position during playback can also reduce the count. The original summary didn't identify the unpaired position, so we can't tell which happened here. The CSV records rounded upload MB per flight. The shared and matching counts apply to a pair, and blanks mean unmeasured.

**Decision.** Keep the palette, scale options and immediate placement. Judge color and fine detail with both scales visible on the same still. Use the timed flights to check motion and cost. A checksum mismatch on a shared pose would be a reason to investigate the painter again.

### Which scale should we use on the phone?

**Both looked smooth. Use 0.25 for the sharper picture and 0.21875 when the connection struggles.** In [runs 9 and 10](data/iphone-placement.csv) on 21 December 2026, the viewer ran [`--scales --reverse`](rust-field.md#compare-placement-times-in-one-pane) on the iPhone. The pane stayed at 1219 × 2070. Each 30-second flight used the Rust field, seed 3, Filtered, detail 2, 30 Hz, PNG8 and immediate placement. The preference for 0.25's detail comes from the [earlier comparison](rex-traffic.md#thirty-seconds-on-the-iphone). This pair checked motion.

| Sender measurement | 0.25 first | 0.21875 second |
| --- | ---: | ---: |
| Image size | 297 × 505 | 260 × 441 |
| Fresh images | 893 | 898 |
| Fresh images per second | 29.799 | 29.998 |
| Mean upload at 892 shared positions | 110.02 kB | 88.60 kB |
| Total upload | 98.26 MB | 79.52 MB |
| Saver CPU, one core | 38.6% | 38.4% |
| p95 interval error | 8.418 ms | 9.138 ms |
| Short / late intervals | 3 / 7 | 1 / 1 |
| Expired deadlines | 3 | 0 |
| Longest interval | 98.907 ms | 50.794 ms |

**The price was mostly in bytes.** The larger image used 24.2% more bytes per matched position, almost exactly the [local estimate](rex-traffic.md#what-does-the-sharper-scale-cost-in-motion). Going the other direction saves 19.5% relative to 0.25. These totals include Kitty command framing. We didn't measure network traffic, Rex CPU or display timestamps in this pair. The difference in saver CPU was 0.2 percentage points in a single pair.

**Five fewer images, six missing positions.** The first flight placed its first image at 35.9 ms on tick 2 and reached 29.933 camera seconds. The second started at 69.1 ms on tick 3 and reached 29.900 seconds without jumping. Starting earlier let the first flight reach one extra position at the end. It skipped six along the way in five jumps, leaving 892 positions in common. The CSV leaves the checksum match count blank because the two image sizes differ.

**A better p95 can hide a longer pause.** The longest gap at 0.25 ran from about 4.636 to 4.735 seconds on the sender clock. Its closing write took 0.655 ms. The first three missing camera positions were 4.600, 4.667 and 4.700 seconds. The last two form the only consecutive pair. The camera and sender clocks have different origins, and the worker paints ahead. The summary can't assign those skips to a particular write or tell us what the viewer saw during that interval. At 0.21875 the longest gap ended at 6.755 seconds and included a 19.360 ms write. Both maxima occurred well before the bright approach.

The [90-second local check](rex-profile.md#ninety-seconds-at-the-phone-settings) sustained 29.94 fresh images per second at 0.25. Its longest gap included a slow write. Another spanned a tick with no new image. Neither example tells us what happened in the phone pair. The [pressure check](rex-profile.md#would-this-trace-trigger-a-slowdown) found too few late samples across two adjacent windows to justify dropping to 15 Hz. Leave adaptation opt-in.

## Does texture detail reduce desktop CPU?

**Keep detail 2 for quality. Choose 0 when memory matters.** In [four foreground flights](rex-profile.md#does-lower-detail-help-in-the-mac-app), detail 0 cut Hubble's peak memory by 43% and its own CPU by 10.5%. About 88% of that CPU saving came in the six seconds when the [offline renderer](data/field-poses.csv) prepared large textures. Both settings sent all 2,700 images per flight at the same dimensions. Neither consistently improved the [spacing of window observations](rex-profile.md#did-detail-change-motion).

The Rex server and app used about three quarters of the measured CPU. The server peaked eight seconds after Hubble in every flight. Lowering detail left that peak nearly unchanged and saved just 1.7% across the three processes. Changing the number of pixels per frame is a better next test for reducing the work Rex does. Keep detail fixed during a flight so small stars stay in place.

## Should the desktop field use a smaller frame?

**Offer 0.333 for lower CPU at 60 Hz. Keep 0.375 as the quality reference.** In [four foreground flights](rex-profile.md#does-a-smaller-frame-help-in-the-full-field), the smaller frame saved 4.3% across Hubble and Rex, less than the 7.4% in the earlier fixed pass. The server accounted for 78% of the net saving. App CPU actually rose slightly in both orders. Both scales reached every measured camera position. The smaller image softened fine features in the [unmarked comparison](rex-profile.md#how-much-of-the-image-changed).

**Check the whole flight before choosing a peak.** In second 26, the busiest second at 0.375, combined CPU fell 15.1%. The smaller frame shifted the peak to second 18, when Hubble prepares two galaxies. Comparing each setting's highest second gives a 7.0% saving. Even the busiest stretch produced little [sender pressure](rex-profile.md#what-happened-to-the-frame-timing). A lower fixed scale can save CPU while the adaptive controller sees no reason to slow down.

## What did replacing LuaJIT buy?

**Choose Rust for the standalone executable, memory, startup and motion.** In the [same Mac pane](rex-engines.md), mean peak saver memory fell from 381 to 88 MiB and the first sustained window changes came about 431 ms sooner. Across the two runs per saver the window reader found 36 gaps over two 60 Hz periods with the original LuaJIT saver and none with Rust. This measures one Mac window. The [phone recording](pose-tracking.md#what-reached-the-iphone-recording) shows why a different viewer needs a separate check.

**Count the server and app.** At 60 Hz Rust saved 31.14 percentage points of a core in the saver and cost 48.74 more in Rex. Combined CPU rose in both orders. [Timing just the first ten seconds](rex-engines.md#ten-seconds-would-have-reversed-the-answer) would have favored Rust in both orders. Hubble paints every camera position at fractional coordinates and hands Rex a complete image. The original usually places a new crop of an existing layer. Compare how much image data really changes before building a more complicated update path.

## Can exact rectangle edits reduce the work?

**Keep sending a complete Filtered image.** In the [iPad PNG8 replay](remote-checklist.md#would-a-row-cache-help), even matching rows anywhere in the previous image gave zero hits. For the 60 Hz RGB test below, just 19.28% of pixels changed in the first pair, scattered across every 32 × 32 tile. During the approach the fraction reached 90.83%. A single rectangle enclosing the changes covered the entire image in every sampled pair.

| Replacement unit | Mean area replaced | Mean separate rectangles per pair | Range of area replaced |
| --- | ---: | ---: | ---: |
| Only the individual pixels that changed | 39.16% | — | 19.28–90.83% |
| 4 × 4 | 67.15% | 14,157 | 47.27–98.87% |
| 8 × 8 | 88.59% | 4,703 | 77.16–99.80% |
| 16 × 16 | 99.57% | 1,337 | 98.64–100% |
| 32 × 32 | 100% | 336 | 100% |
| 64 × 64 | 100% | 84 | 100% |
| Bounding box | 100% | 1 | 100% |

This is a [pixel count](data/field-areas.csv) for one particular grid. Count a pixel once if any RGB channel changes. Align the grid to the upper left, clip edge tiles to the image, then count one rectangle per affected tile before merging. Even in the sparsest pair, using 8 × 8 tiles would take 4,089 edits. Merging can reduce the command count. The area estimate excludes framing, encoding, the work to find changes and the cost of updating a hidden copy safely. Compressed bytes need their own measurement.

The [PTY test](../tests/terminal.py) saw 1,675 placements in 1,680 ticks over 28 seconds. It held the first two raw images of each group of 60 uploads in memory and [compared them](../tests/frame_areas.py) after exit. All 28 sampled pairs were consecutive camera positions. One missed position outside those pairs, slot 1,131, shifted the final nine pairs forward by one tick. `upload_index` starts at zero. Use `slot` and `next_slot` for the camera times, not upload order. The two CRCs cover the actual RGB in each pair. The [offline texture study](data/field-poses.csv) advances in exact quarter seconds and installs textures synchronously. Only two of the 19 overlapping nominal whole seconds matched its detail 2 checksums, so don't substitute those stills for these frames.

To repeat with the [release binary](rust-field.md#run-it), use an unmarked field, seed 3, default detail 2, 0.375, 60 Hz and shared RGB. The default test pane is 2916 × 1705 with a 759 × 444 raster. The example retains about 54 MiB of sample pixels until it writes the counts. A skipped position inside a selected pair fails the comparison. Keep the trace to see other gaps.

```fish
set samples (mktemp -d)
python3 tests/terminal.py --rust --check-trace --check-motion --expect-timer --seconds 30 --sample-areas "$samples/areas.csv" --save-trace "$samples/trace.csv" scene=field seed=3 format=shm seconds=28
```

## Where should compression happen?

**Compare the same pixels with compression on either side of the PTY.** The [server profile](rex-server-profile.md) found a 41-point cost in the compressor alone while the Mac app watched the full field. Without an app the server gap between the two savers was only 2.92 points. [PNG refusals](rex-traffic.md#does-rex-refuse-these-pngs) don't explain these results. The original LuaJIT saver already compresses its replacement layers before handing them to Rex.

**Keep compressed shared memory available as an option.** [Two pairs in opposite orders](rex-transfers.md) saved 7.0% of combined CPU with the same colors, resolution and camera positions. Hubble's own CPU rose by 23.94 points while the Rex server saved 31.77 points. The Mac app barely changed. An inline zlib control also lowered server CPU, but the extra encoding and writes through the PTY made it the most expensive overall. A private server with no viewer favored raw RGB.

**Check the new peak.** The server was busiest in second 26 with both shared formats. After moving compression into Hubble, combined CPU peaked in second 18, when Hubble was already preparing two galaxies. The saving over the bright approach was 13.9%. The reduction in peak CPU was 8.2%. Neither result tells us how much energy the machine saved.

## What did moving compression actually save?

**Most of the server saving moved to the saver.** In [six comparable flights](rex-complete.md) Rex saved 32.29 points of a core on the server, Hubble used 24.44 more and the Mac app used 1.53 more. The total saving was 6.32 points of a core, or 5.5% relative to raw Rust. Both orders favored compressed shared memory over raw. The peak moved from second 26 to 18 again.

**Repeat the baseline whenever you change the experiment.** In this series raw Rust used 23.5% more CPU than LuaJIT. In the [earlier comparison](rex-engines.md) the difference was 17.7%. The two series had different LuaJIT memory peaks and process CPU. Subtracting the [shorter marked trial](rex-transfers.md)'s 7% saving from the earlier premium would give the wrong answer. The direct measurement put compressed Rust 16.7% above LuaJIT. Its own process used 3.5 points less. The server and app used about nine and ten points more, respectively.

## Can the sender tell when the window has paused?

**It can miss a whole series of holds.** Around second 11 the [original LuaJIT saver](lua-uploads.md) sent five replacements of 2.84–3.60 MB. During each long interval between observed changes the saver finished two or three placement writes. The simulated terminal took long enough to read the uploads that it looked like a sender scheduling problem. A private Rex server accepted the same kind of uploads quickly. Measuring writes and window changes in the same flight showed that the sender kept up even with the Mac app watching.

Use sender timing to detect work that runs late or writes that block. Inferring a viewer's ability to keep up requires an independent signal. An interval between changes in a captured window can also include missed observations, so keep the [marked pose check](pose-tracking.md) when individual positions matter.

## Is it the same amount of work on screen?

**A common seed and `crowd=1` don't give us matching pictures.** The [field census](field-density.md) found 6,171 distant galaxy centers per Rust frame against 2,731 for LuaJIT on average. In the actual Mac window a larger fraction of the sampled region changed with Rust. Most of the extra changes were only one or two green levels. The comparison with LuaJIT measures what a user gets from switching savers. Use the two Rust transfers to isolate the cost of where we compress.

**Halving the background population helped image size more than CPU.** At 2,693 common camera times it reduced compressed shared bytes by 17.3%. Hubble's CPU fell from 52.9% of a core to 51.4% in a simulated terminal. Painting showed no consistent improvement between orders. During the bright approach the byte saving fell to 7.2%. Keep the fuller picture and offer `crowd` for people who prefer a sparser background. Don't assume changing this setting will cure remote stalls.

## What does the viewer do with a full frame?

**Compressing before the handoff helps the server. It leaves the viewer decoding nearly 60 new images every second.** The [Mac app profile](rex-app-profile.md) found about nine more points of a core inside zlib for either Rust option than for LuaJIT. The main thread spent less time working with Rust. The full app can use less CPU at the same time that the decoder uses more.

**Check the distribution over time.** The [five busiest intervals](rex-app-profile.md#why-lower-average-cpu-can-still-mean-a-pause) for LuaJIT's decoder near second 11 followed the same pattern as its large layer replacements. Rust did more decoding per second with a lower peak per 50 ms. These runs used different clocks for the two observations and can't measure the delay between a particular write and a window change.

**Count uploads and placements separately.** A run that ends on a key can have an extra upload. We saw 1,820 uploads and 1,819 placed images in an interrupted recording. [Hubble checks for dismissal](../rust/terminal/src/bin/hubble-hd/present.rs) after flushing the upload. Keep the run boundary outside the interval being compared, check the actual pane dimensions before profiling and let the recorder finish saving before evaluating counters.

## Can we skip most of the codec work?

**Measure bytes over a whole flight.** A [stored zlib stream](stored-blocks.md) preserved every pixel on nine reference images and reduced time in a standalone decoder by 98%. The bright scenes made the existing compression look less effective than it usually is. At 60 Hz, the nine samples suggest a 2.13× increase in bytes. The complete runs suggest 2.67×. An isolated Rex server accepted the larger payloads. The [viewer test](rex-stored.md) tracked the bytes directly.

**Time the rest of the program again after changing the encoder.** Replacing compression with stored blocks [saved 3.43 ms of encoding CPU per image](stored-blocks.md#how-much-did-hubble-save), yet Hubble's own CPU fell only 2.75 percentage points. The same drawing code ran more slowly after the first half second. The two longest gaps in the stored runs ended with slow writes, each followed by a short gap. Keep this test separate from a viewer trial. `--stored-blocks` requires both `--trace` and `format=shm-zlib`.

**A faster codec can cost more across all three processes.** With [one Mac viewer](rex-stored.md), stored blocks saved Hubble 5.42 percentage points of one CPU core while the server and app added 13.25. Even choosing the cheaper alternative every second in hindsight would save just 1.08% over level 1 in exchange for 114 MB more per 45 seconds. Keep level 1 for compressed shared RGB and leave automatic transfer alone.

**Check the observer's own schedule.** In those same runs, 35 of 44 reading gaps over two periods began within six camera steps of a [periodic foreground and client check](rex-stored.md#did-the-measurement-affect-the-gaps). Excluding the nine CPU seconds containing checks didn't reverse the CPU result. Preserve the raw intervals, distinguish gaps between samples from repeated readings and offset the checks across future trials.

## Can we prepare galaxies more cheaply?

**Reuse work along each row of a galaxy.** The [Mac runs](rex-stored.md) had a CPU peak in second 18. Two large galaxies need textures around then. In the [fixed camera test](rust-field.md#reproduce-the-checks), preparing that pair took 615 ms of one thread. The new code took 546 ms. Across eight textures it saved **295 ms of CPU, or 14.9%**. Spread over 45 seconds at normal speed, that's about **0.66 percentage points of one core**.

The [cloud generator](../rust/terminal/src/bin/hubble-hd/catalog/light/grid.rs) blends four corners for each level of detail. Nearby image rows often lie between the same two rows of corners. Save the horizontal blends for both rows and interpolate vertically until the next boundary. Then reuse the previous bottom row as the new top. This works for regular grids. Distorted coordinates and individual density checks still use the point sampler. Keep the order of floating-point operations, including any offsets. Tiny changes can affect which stars get drawn.

| Fixed camera test | Direct | Reused rows |
| --- | ---: | ---: |
| CPU for eight portraits | 1.989 s | 1.693 s |
| Irregular galaxy at 8.75 s | 237 ms | 119 ms |
| Pair at 18.25 s | 615 ms | 546 ms |
| Dwarf at 44.25 s | 68 ms | 53 ms |
| Drawing per sampled frame | 3.136 ms | 3.123 ms |
| Peak resident memory | 79.56 MiB | 80.41 MiB |

**Test the whole set.** Caching just the coordinates gave essentially the same result as the first control (1.837 vs 1.836 s). An intermediate build saved time on spirals and irregulars but the dwarf took 80–82 ms instead of 64–68. Applying row reuse to the dwarf too brought every measured group below its control in both orders.

**How we checked.** On 22 December 2026, M4 Max on AC, macOS 27.2.1, Rust 1.100.0, we ran [the control](https://github.com/kevinswiber/hubble.rex/commit/99d97e86ab36c0dfa32318ee7364d207b2a7f344), rows, rows, control. Use [the four runs](data/field-clouds.csv) in that order. Each `s…_ns` column gives thread CPU at the quarter-second sample where the test prepared one or two textures. Sum only those six columns for preparation. Divide the four drawing layers' combined time by 180 for frame cost. Each run matched all 180 [reference RGB checksums](data/field-poses.csv) from `final2` and the same job counts. Five full RGB stills from runs 3 and 4 matched byte for byte. These samples finish preparation synchronously. A real flight runs that work in the background.

**One timed check, without Rex.** In the [test terminal](../tests/terminal.py), run the release binaries in the same size pane, control first.

```fish
python3 tests/terminal.py --rust --check-trace --check-motion --expect-timer --seconds 29.5 --pane 108x31x27x55 -- scene=field seed=3 mode=filtered scale=0.375 fps=60 detail=2 speed=1 mbps=0 adaptive=0 format=shm-zlib seconds=28
```

We saved each trace and the [reader's](../tests/shm_reader.py) existing decoded RGB checksums in upload order after exit. All uploads were placed once. Both image checksums and compressed lengths matched at all 1,676 shared camera positions. The control skipped one position near 9.5 s. Its longest sender interval was 33.410 ms against 22.355 ms with reuse. The p95 absolute interval error went from 1.903 to 1.981 ms. Hubble used 53.88% then 52.89% of one core between first and last trace rows. A single pair gives little evidence about rare stalls. Neither the Rex server nor a viewer ran in that test.

## Four sampling changes we left out

**Keep the existing texture sampler.** In the [fixed camera test](rust-field.md#reproduce-the-checks) at `8e11b23`, the two controls cost 3.012 and 3.038 ms of drawing CPU per pose. We wanted at least a 3% reduction before repeating a candidate in both orders. Even the fastest option saved at most 1.25% against these two controls. We stopped before the longer timing test.

| Trial in run order | Drawing CPU per pose |
| --- | ---: |
| Current sampler | 3.012 ms |
| Move the clamped edge path into a separate function | 3.145 ms |
| Always sample a full cell when possible, selecting the last pixel with weight 256 | 3.297 ms |
| Derive the coarser texture coordinates from the finer ones in fixed point | 3.040 ms |
| Current sampler again | 3.038 ms |
| Add the original bytes directly when the tint and intensity are exactly one | 3.000 ms |

On the same M4 Max on AC, all six release test processes matched [all 180 reference checksums](data/field-poses.csv) and prepared the same eight galaxies. The table averages the four drawing layers together over the 180 poses. The first alternative let the compiler inline more of the sampler. That alone didn't make the draw cheaper. The third passed an additional check of both sides of the 1/256-pixel boundaries, but removed very little work on this machine.

## Pacing between ticks

**Let Filtered send when its byte budget opens.** At 30 Hz an image has 33⅓ ms. Sending 90,000 bytes at 20 Mb/s costs 36 ms. Checking only on ticks made the sender wait about 66⅔ ms for the next upload. This case is common. At that budget, 192 of the 240 [smaller phone images](data/phone-scale.csv) cost between one and two ticks.

The [presenter](../rust/terminal/src/bin/hubble-hd/present.rs) takes the later of the next frame target and the previous upload's actual wake time plus its byte cost. It prepares one image for the expected camera time and can wake between ticks. Input, resize and the flight timer still interrupt the wait. The normal `mbps=0` path stays on the original clock. Dense and Hybrid still check their budget on ticks.

### What the extra updates cost

We ran the control at `53489a1`, the revised build twice, then the control again on a plugged-in M4 Max with macOS 27.2.1. Each fresh process had 30 seconds in a simulated 1219×2070 pane. It sent a 260×441 PNG8 image at each update with a 30 Hz ceiling and a 20 Mb/s budget. Both orders improved by over 31% in updates per second.

| Sender measurement | Check on ticks | Wake when due |
| --- | ---: | ---: |
| New images/s | 20.74 | 27.40 |
| Mean of the two p95 completion intervals | 67.74 ms | 44.63 ms |
| Intervals over 50 ms | 554 of 1,240 | 5 of 1,639 |
| Longest interval | 80.13 ms | 63.06 ms |
| Mean of the two p95 errors in camera step | 22.65 ms | 2.82 ms |
| Hubble CPU, percent of one core | 31.89 | 35.08 |
| Kitty image uploads, Mb/s | 14.15 | 19.14 |

The difference grew as the images got larger. In the final ten seconds the control completed 150 images in each run. The revised build completed 242 in each. The extra images cost 3.2 percentage points of one core and about 5 Mb/s of the unused allowance. No interval was shorter than half a period. The revised runs reported 12 and 18 expired ticks. A wait near a tick boundary can end in the next slot. None of those 30 crossings coincided with a completion gap over 50 ms.

**This measures Hubble writing to a local terminal.** Rex can send different bytes to each viewer. The phone comparisons above used no cap, so this change cannot explain those pauses. Check playback and [measure the link](rex-traffic.md#measure-a-remote-flight) before recommending a limit.

### Repeat the sender check

Use a release build of each version and the current [reader](../tests/terminal.py). Use a fresh directory for each leg. The check decodes each PNG8 image and compares its checksum to that sender's trace. All 2,883 matched. Different camera times across builds give different images.

```fish
set dir (mktemp -d)
python3 tests/terminal.py --rust --check-trace --save-trace "$dir/flight.csv" \
    --pane 53x46x23x45 --check-motion --expect-timer --seconds 31.5 -- \
    scene=field format=png8 seed=3 mode=filtered speed=1 detail=2 \
    fps=30 scale=0.21875 mbps=20 adaptive=0 seconds=30
python3 tests/flight_profile.py "$dir/flight.csv" --check-pacing 30 1 20 --window 20 30
```

Use [the pacing check](rex-profile.md#checking-a-capped-flight) to read the result. The [four runs](data/field-pacing.csv) use the first and last trace readings for process CPU and the full 30 seconds for upload volume. In the [image rows](data/field-pacing-poses.csv), divide the number of intervals by the time between the first and last completions (`elapsed_us`). Camera step error is the absolute difference between each step in `pose_us` and that completion interval at speed 1. Use nearest-rank percentiles. Subtract the earlier image's `bytes × 8 / 20` from the interval between each pair of `wake_us` values. The smallest margin was 15.2 µs across all four runs. The trace check also charges bytes sent before a resize cancels an upload.

## When the rate and byte limits overlap

**Use a single deadline for the two limits.** With `adaptive=1`, sustained pressure can cut a 30 Hz target to 15 Hz. That permits the next image after 66.7 ms. At `mbps=8`, a 76,000-byte upload needs 76 ms. The next image can go out after 76 ms if it is ready.

The old presenter skipped the tick at 33.3 ms, when it needed to start painting. It started at 66.7 ms, skipped the next tick too, then sent at 133.3 ms. Now the [presenter](../rust/terminal/src/bin/hubble-hd/present.rs) uses the later of the rate target and the upload deadline for both planning and delivery. It can paint during a skipped tick. A resize clears the old frame deadline and keeps the charge for any bytes sent.

### After the reader recovered

We slowed the simulated terminal reader to about 4 Mb/s for the first two seconds of a nine-second flight. Hubble's upload budget stayed at 8 Mb/s. We chose seconds 3–6 in advance, after the reader recovered and while the controller was still at half rate.

| Sender in seconds 3–6 | Before | After |
| --- | ---: | ---: |
| Images completed | 22 | 38 |
| Images/s | 7.49 | **12.68** |
| p95 gap between images | 135.10 ms | **80.40 ms** |
| Median wait beyond the byte charge | 56.13 ms | **1.51 ms** |
| Uploads to the terminal | 4.55 Mb/s | 7.86 Mb/s |
| Hubble CPU, percent of one core | 8.12 | 14.31 |

Before the fix all 21 intervals took four input ticks. Afterwards 23 took two and 14 took three. Camera speed stayed within 0.1% of real time in both windows. Rendering the extra frames used 6.2 more points of one core. Over the full nine seconds the sender rose from 7.90 to 11.36 images/s and CPU rose from 15.80% to 20.38%. The final second was close to 12.3 images/s in both runs, once the controller returned to full rate.

With a looser 20 Mb/s upload budget and an 8 Mb/s reader for the first two seconds, the new sender held **15.02 images/s** during seconds 3–6. Here half rate set the pace. Every upload across the three flights respected the byte budget and the terminal verified all 317 fresh PNG8 checksums against their own traces. The camera times differed between flights.

These are single runs on one M4 Max on AC. They isolate a scheduling problem when both limits are active. The [iPhone comparisons](#which-scale-should-we-use-on-the-phone) had both limits off. These tests give us no new evidence of phone playback.

### What if painting takes longer than one tick?

The slow-reader flights above used `2d6e6d9`. In the revised runs, the slowest frame sent while half rate was active took 19.24 ms to paint and encode, within one 33⅓ ms tick. This left a different case untested.

Consider a 40 ms tick, a 50 ms paint and a transfer that finishes at 2 ms. At half rate the next image is due at 80 ms. Starting at the 40 ms tick leaves the image ready at 90 ms, so the first chance to send it is 120 ms. Starting after the transfer leaves it ready at 52 ms.

The [presenter](../rust/terminal/src/bin/hubble-hd/present.rs) now allows the worker one **active frame interval** ahead of the target. That gives it two input ticks at half rate. It still queues at most one frame and honors the same upload deadline. The `a_slow_painter_can_use_both_ticks_at_half_rate` test exercises this on a controlled clock, including a longer byte charge. The flight numbers above predate this change. We haven't timed a slower painter on hardware.

### Repeat the combined limits test

Run from the checkout with a [release build](rust-flight.md#try-it). The control used `0640855` and the revised sender used `2d6e6d9`. Use a fresh output directory per build.

```fish
set dir (mktemp -d)
python3 tests/terminal.py --rust --check-trace --check-motion --pane 53x46x23x45 \
    --read-mbps 4 --resume-after 2 --expect-timer --seconds 10.6 \
    --save-trace "$dir/field.csv" -- scene=field seed=3 format=png8 mode=filtered \
    scale=0.21875 fps=30 detail=2 speed=1 adaptive=1 mbps=8 seconds=9
python3 tests/flight_profile.py "$dir/field.csv" --check-pacing 30 1 8 --window 3 6
```

The [tick table](data/field-adaptive-pacing.csv) contains `original`, `revised` and `loose`. The last used `--read-mbps 8`, `mbps=20`, `seconds=8.7`, a 10.4-second timeout and `--check-pacing 30 1 20`. Use the half-open interval from 3,000,000 to 6,000,000 µs on `elapsed_us` and confirm that `rate_changes` is 1 throughout it.

- For CPU, divide the change in `process_cpu_us` by elapsed time between the first and last ticks in the window. For traffic, difference `upload_bytes` across the full run first. Sum the increases in the window, multiply by eight and divide by three million.
- Keep the rows where `images` increased. Count the intervals between them and divide by their span in seconds. Take the nearest-rank p95 of the completion gaps. Compare the change in `pose_us` with that span in µs to check camera speed.
- Subtract the earlier image's byte charge in µs (`bytes × 8 / mbps`) from each difference in `wake_us`. The smallest margins over the full runs were 452, 106 and 248 µs. A large margin can be intentional while half rate is in effect.

## Does PNG8 need to pass through the terminal as text?

**Hubble can send the shared object’s name and metadata through the PTY.** In [four flights at the phone pane size](rex-shared-png8.md), sending a PNG through shared memory cut the time in uploads from 1,786 to 425 µs per image, including publication. Total CPU fell 6.2%. Painting alone still took about 9.7 ms of CPU per image. The sender cannot infer the downstream picture rate from the size of its commands.

Keep inline PNG8 as the phone recommendation. In the [two iPad pairs](rex-shared-png8.md#what-the-ipad-viewer-saw), shared memory reduced Hubble’s write time by 93.5% and 89.4%. Shared looked much smoother once. In the reverse pair both flights looked jittery, possibly more toward the beginning or middle. The two shared flights differed by only 1,239 outbound bytes across the entire Mac helper. Neither total traffic nor the count of sender gaps over 50 ms separated steady playback from jitter. A local reader that unlinks promptly can leave the sender unaware of a queue downstream.

**Track changes in write time as well as late frames.** [Replaying the four Mac traces](rex-shared-png8.md#where-the-sender-lost-its-rhythm) showed nearly equal timing error at wake. In one inline sequence, writes stretched a 33 ms step to 46 ms and shortened the next to 20 ms. Neither triggered the late counter. Keep measuring the sender and viewer separately.

**Keep level 1 and skip PNG filters for indexed color.** [Testing the same 18 phone rasters](rex-traffic.md#can-smaller-png8-files-keep-exactly-the-same-colors) at level 8 saved 5.4% of PNG bytes for 4.8 times the compression CPU. Even a free per-image choice between the six tested predictor variants and today's encoder would save less than 1% at level 1. The full-color PNG path still benefits from Sub.

## Can a color table speed up large galaxies?

**Keep the direct calculation.** A trial computed the tinted value of each possible input byte once per RGB channel for projected disks with a radius of at least 48 pixels. The next step looked up each channel after interpolation and added it to the background as before. The intent was to replace thousands of multiplies and conversions with three 256-byte tables.

In the [fixed camera profile](rust-field.md#reproduce-the-checks) on the same M4 Max on AC, mean CPU for all four drawing layers rose from 3.268 to 3.525 ms per pose. The large galaxy layer alone went from 1.471 to 1.631 ms. All [180 reference checksums](data/field-poses.csv) and the eight portrait preparations matched at detail 2 with seed 3. This was a single control followed by one candidate. It missed the 3% improvement required to try the reverse order, so we removed the table and draw no conclusion about other machines.

## Can the painter skip offscreen galaxies?

**Keep the current per-galaxy check.** The [distant sky](field-density.md) holds about 34,000 objects at default density. We tried excluding whole groups before projecting each center. At the [iPad handoff size](rex-shared-png8.md#what-the-ipad-viewer-saw), an index helped the sky layer a little. Neither trial saved the 3% in **total drawing CPU** we wanted before testing both orders.

| Trial in order | First sky | Mean sky | Mean drawing | Drawing saved |
| --- | ---: | ---: | ---: | ---: |
| Test each center | 1.682 ms | 1.225 ms | 2.611 ms | — |
| Sort by height | 2.337 ms | 1.195 ms | 2.597 ms | 0.53% |
| Group into a 16 × 16 grid | 2.250 ms | 1.161 ms | 2.552 ms | 2.25% |

We sorted each population once, after generating all random traits. Every member shares the same zoom and translation. One trial used two binary searches to omit rows above and below the pane. The other sorted by cell and kept only the columns and rows that could overlap the view. Both used the largest radius in the population plus the original five-pixel margin before applying the original per-object test. The sky adds light using saturated byte sums, so changing addition order preserved the image. All [180 RGB checksums](data/field-tablet.csv) matched across the three runs. The table includes the cost of sorting in the first sky and at each subsequent birth.

**The busiest part of this flight had a different cost.** Mean drawing CPU was 1.891 ms over the first ten camera seconds and 3.234 ms in seconds 20–30. Sky CPU barely changed, from 1.260 to 1.265 ms. Drawing the approaching galaxies, gas and passing stars accounted for almost all the increase. The heaviest sampled pose was 26.75 seconds at 5.089 ms. This is a reason to include the approach in playback checks. It cannot tell us when an iPad paused.

These are single runs of the [offline profile](rust-field.md#reproduce-the-checks) on 22 December 2026 with the M4 Max on AC, Rust 1.100.0 and the renderer from `79281ba`. The test samples seed 3, detail 2, every quarter second for 45 seconds. Each trial prepared the same eight large textures synchronously outside the drawing timer. Average the `_draw_ns` columns for all four layers, including the foreground stars. The baseline also gives each layer separately. Exclude the upper endpoint when selecting a time range. The test measures the Mac painter. Encoding, terminal writes, Rex and client playback are outside this measurement.

## Does the iPad need 60 Hz?

**Keep 30 Hz as the remote reference.** The viewer saw no jitter in [either preloaded stretch](tablet-motion.md#what-the-viewer-saw) at either rate. At 60 Hz, sending the additional images individually would double the PNG bytes.

**Keep the three-second loop as a playback test.** The [iPad Rex comparison](tablet-motion.md#what-the-ipad-viewer-saw-in-rex) cut the helper's playback traffic from 27.636 to 0.037 Mb/s by selecting images already sent. Both passes looked smooth. The viewer reported a possible stall in the final pass using the Rex clock, even with only 468 bytes sent by the helper in the middle five seconds. Nothing here identifies the cause of a stall. A new flight still needs new pictures, and sending the first 90 cost about the same either way.

**Keep the connection and route distinct.** The [iOS release notes and server measurements](rex-traffic.md#does-ssh-change-the-path) give us no reason to recommend switching to SSH for smoother playback. Both paths support compression. A Rex app counted on built-in Tailscale may be using a relay, and a connected device can be looking at a different pane.

**Try a smaller image before adding placement delay.** In [both orders in a local terminal](tablet-motion.md#can-the-next-image-arrive-before-placement), waiting up to 16 ms at the iPad size improved p95 interval error by about half a millisecond and added about 14 ms to mean placement time. The same upload still has to arrive. At the smaller scale the cost of the [busiest second](tablet-motion.md#how-much-room-does-a-smaller-image-buy) fell from 32.70 to 25.99 megabits. A queue can empty by the end of a flight even if it built up earlier. Check the busiest stretch and the actual viewer before drawing conclusions from a quiet terminal after exit.

## Can we keep motion by drawing fewer things?

**Keep the five bright stars.** Removing them saved 0.12% of the PNG8 upload bytes. Halving the distant galaxies [saved 20.7% at the same 898 camera positions](field-pressure.md#fewer-stars-or-fewer-galaxies). The saving fell to 10.8% in the busy passage. Avoid relying on one fixed estimate.

**Offer `adaptive=crowd` in the Rust field.** The [slow reader and upload cap tests](field-pressure.md#what-we-measured) support a gradual change to density before dropping the rate. Keep the rate-only option when saving CPU matters more. Track actual work and the requested byte budget separately so a slow connection estimate alone can't trigger a second rate cut.

**Judge the interruptions as well as their count.** In the [first live pair at 15 Mb/s](field-pressure.md#did-the-controller-overcorrect), the viewer found the fade natural and the second flight steadier despite more brief stutters. Both looked smooth in reverse. The sender made just one density change per fading flight and never changed the target rate. The local recordings also contain [unevenly timed steps](field-pressure.md#why-a-brief-stutter-can-miss-the-gap-count) with adaptation off. Changing thresholds to treat repeated switching would address a problem we didn't observe.

**Separate the look of the sky from timing.** The first flight in reverse might have looked cleaner. In the [three-way comparison](field-density.md#how-does-density-change-the-tablet-image) with labels hidden, the viewer chose `crowd=0.5`. Use that as a fixed population for this viewer. Keep the existing option to start full and fade to half. Combining the two would drop the population to a quarter under pressure.

**Check peak demand when spending the savings on detail.** At scale 0.25, half density [saved 2.1% across the course](field-density.md#can-the-lighter-sky-pay-for-more-pixels) over the smaller full sky. It used 12.6% more during the busy stretch. A mean alone would have missed the increase.

**Favor steady motion on the iPad.** The [long run](tablet-focus.md) looked smooth despite eight sender intervals over 50 ms. The viewer preferred steady motion even though fine features looked blurred. Two forms of sharpening increased edge contrast but moved the changes between frames further from the larger reference. Keep this smaller image as a fallback.

**Protect the brightest colors before reducing the palette.** At 0.25 the [120-color trial](tablet-focus.md#can-we-spend-fewer-colors-on-the-larger-image) kept the bright PNG8 entries exact and used 3.6% fewer terminal bytes than the smaller 256-color sky. The sender maintained 30 Hz in a test terminal. Choose it explicitly with `format=png8 palette=compact`. More decoded pixels and coarser shading remain concerns on the tablet.

**Look at smooth regions as well as highlights.** The viewer [liked the larger image](tablet-focus.md#which-image-did-the-viewer-prefer) but noticed bands in the dimmer glow. A fixed pair of shades around each eligible color reduces the jumps without adding random noise. A permissive check spent too much on textured areas. The [wider neighborhood check](tablet-focus.md#can-we-reduce-banding) limited the increase over compact to 2.5% overall and 1.0% at the peak. The 252-color gradient option is cheaper to send than the 256-color standard because it uses those extra shades selectively. The standard image still has fewer abrupt steps. Keep both the viewer's still preference and the sender measurements when weighing a change.

**Check how far the camera moved during a sender interval.** With a slow test reader, the unpaced clock sometimes advanced two poses in a 36 ms gap at 30 Hz. A [timing replay](field-pressure.md#can-the-camera-jump-when-the-sender-looks-steady) reduced the problem under steady pressure but made a rapid catch-up worse. Keep checking recovery separately. The capped viewer comparison already used a different clock.

**Keep the palette fixed when comparing sizes.** On the [phone and tablet panes](tablet-resolution.md), the same 0.25 scale produced about 150,000 pixels for each. One stretched by 4.1 times per axis and the other by 4.8. The phone viewer preferred gradient for smoother glow even though standard had fewer large brightness steps in the offline comparison. Record the device, actual pane dimensions, visible detail and motion separately.

**Separate image preference from repeatability.** Matching the phone's 4.1 pane pixels per sample led to 0.2925 on the tablet. The [iPad viewer](tablet-resolution.md#what-did-the-viewer-see) preferred standard after checking gradient and compact at that size. Motion stayed smooth through the first busy approach. Keep this as an explicit [menu choice](rust-field.md#keep-both-choices-in-rex).

**Look below the late threshold.** The [next two iPad flights](tablet-resolution.md#did-a-larger-picture-cause-the-jitter) both showed frequent short jitters. Reducing scale from 0.375 to 0.2925 cut upload bytes by 32.6%. The smaller flight still had a 44.7 ms interval followed by 21.9 ms, with zero intervals over 50 ms. Both flights had zero worker misses, worker overruns and write overruns. Existing pressure signals gave no reason to thin the sky.

**Check the trigger against smooth playback too.** In [two iPad comparisons](tablet-resolution.md#did-steadier-placement-help-on-the-ipad) one jittery flight had zero delay and catch-up pairs and one smooth flight had two. Waiting for a 16 ms offset made placements more regular in both comparisons. Neither showed a visible advantage. Leave placement immediate and keep this counter out of automatic density and rate decisions.

**Keep viewer feedback separate.** On the [iPad](tablet-motion.md#what-changed-on-the-ipad), the smoother flight had worse sender timing. A renderer that always meets deadlines can still overload a viewer. Use a deliberate upload budget when the local signals are quiet and a viewer needs help. There's no per-viewer control inside a shared pane.

## What to record next

For each follow-up, name the visible problem and the result that would change the decision. Record the control, the one thing varied and what stayed identical. Include disappointing runs and any change in image quality. Say whether the observation came from fixed pixels, a terminal stream, a server acknowledgement or a displayed frame.

Keep the original LuaJIT script pinned to `135144e`. This branch also changes the Lua saver. A remote connection needs its own link measurements.
