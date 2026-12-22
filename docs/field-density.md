# Does Rust draw a fuller sky?

**Yes. The Rust field averaged 6,171 distant galaxy centers in the frame, versus 2,731 for the original LuaJIT saver.** Rust had more at every one of 90 sampled positions on the seed 3 flight. The difference was still there when we counted only larger objects that had faded in at least halfway.

This changes how to read the [Mac CPU comparison](rex-complete.md). It measures the cost of two different pictures and two ways of moving them. Rust also sends a new composite to Rex at nearly every tick. LuaJIT usually asks Rex to change the crop on existing layers. Comparing the two Rust transfers holds the artwork and camera steady.

## What was in the frame?

The first two background layers contain the small, distant galaxies. Count the ones with a positive fade factor and a center inside the displayed rectangle. Use the same apparent size cutoff in each renderer by expressing radius in pixels on an image 444 pixels high.

| Mean count over 90 positions | LuaJIT | Rust | Rust / LuaJIT | Rust at `crowd=0.5` |
| --- | ---: | ---: | ---: | ---: |
| Centers inside the frame | 2,731 | 6,171 | 2.26× | 3,112 |
| Fade factor at least 0.5 | 1,748 | 3,621 | 2.07× | 1,838 |
| Radius at least 2 pixels | 224 | 656 | 2.93× | 336 |
| Both cutoffs | 145 | 512 | 3.54× | 262 |

These counts exclude the close encounters, their companions, foreground stars and glowing gas. Two sources may overlap, a dim one may disappear after rounding, and a galaxy centered outside the frame can still light it. The fade factor comes from each program's own model. It doesn't measure the brightness of a pixel.

### Similar birth rates, different positions

At this pane size, [LuaJIT](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L2459-L2473) targets about 5,751 sources on the deep layer and 326 on the middle one. It [adds more continuously](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L2437-L2444) as the view grows. For half a doubling of each layer that's about 3,987 and 226. [Rust](../rust/terminal/src/bin/hubble-hd/field/sky.rs) adds 3,993 and 226 in batches at half-doubling intervals.

The [LuaJIT placement rule](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L2146-L2150) samples a disk with radius half the sheet's diagonal. The full rectangle covers only about 55% of that disk. The crop can be smaller still. Rust starts centers in a normalized rectangle and [projects them](../rust/terminal/src/bin/hubble-hd/field/course.rs) from their birth positions as the camera moves. It also starts with several ages of galaxies present. These differences help explain why the same `crowd=1` gives such different results.

Lowering Rust to `crowd=0.5` brought the total within 14% of LuaJIT, but it still had 81% more centers meeting both cutoffs. There's no single multiplier here that matches the two images.

## What changed in the Mac window?

The [six unmarked flights](rex-complete.md) gave us a separate check on the whole scene, including the large galaxies. The observer sampled a central region of the window. The percentages below are fractions of that region, averaged across detected updates.

| Seconds 1–45 | LuaJIT | Rust, raw | Rust, compressed |
| --- | ---: | ---: | ---: |
| Green value at least 45 of 255 | 17.85% | 28.13% | 28.13% |
| Green value changed | 27.50% | 35.68% | 35.68% |
| Changed by one or two levels | 20.06% | 30.01% | 30.01% |
| Changed by three levels or more | 7.45% | 5.68% | 5.68% |

Rust had **58% more area over the brightness threshold** and **30% more area changing** on average. Much of the difference was in subtle changes. During seconds 25–28, raw Rust changed 75.24% of the sampled area per update and LuaJIT changed 41.86%. From second 30 to 45 the two were close, 36.48% and 36.93%. In the [earlier four flights](rex-engines.md), the whole-flight figures for change were 35.69% and 27.50%.

These readings include scaling, exposure, camera motion and the scene itself. They give no count of drawing operations. Both Rust formats still upload an entire 759 × 444 image. The [pixel comparison](rendering-decisions.md#can-exact-rectangle-edits-reduce-the-work) explains why changing fewer pixels doesn't necessarily make small updates practical.

## What does the extra density cost?

**Keep the richer background as the default.** With compressed shared images, halving `crowd` reduced the mean payload by 17.3% at matching camera positions. Hubble's CPU fell just 2.8% relative to the default. We can measure what the saver hands to Rex locally. A separate viewer test is needed to see how much that saves inside Rex or on a remote connection.

| In order | `crowd` | Hubble CPU | Painting | Encoding | Images sent | Longest sender gap |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 52.76% | 25.29% | 22.30% | 2,696 | 19.648 ms |
| 2 | 0.5 | 51.75% | 25.85% | 20.60% | 2,696 | 21.492 ms |
| 3 | 0.5 | 51.06% | 26.92% | 18.90% | 2,694 | 45.103 ms |
| 4 | 1 | 53.04% | 27.07% | 20.79% | 2,696 | 33.832 ms |

The [four sender trials](field-crowd.csv) used the unmodified release build, a simulated terminal and no Rex process in the measurement. Each trial started fresh. The reader opened and decompressed the shared objects. The two densities used the same camera, large galaxies, 759 × 444 output and 60 Hz target. Only the background population setting changed. Hubble's process CPU includes workers and startup. The painting and encoding columns measure only those stages on the painting thread.

Halving `crowd` saved 1.9% of process CPU in the first pair and 3.7% in reverse. Encoding used less CPU both times. Painting went up in one pair and down in the other. Run 3 skipped camera positions 119 and 516, with one expired tick and one shared memory wait. Run 4 skipped position 2,264. Lower density didn't guarantee smoother delivery.

At all **2,693 camera times present in all four runs**, the less crowded image compressed to fewer bytes in both orders. The mean fell from 378.9 kB to 313.4 kB. Savings were largest in the opening ten camera seconds (27.4%) and smaller during seconds 25–28 (7.2%) as the approaching galaxy filled the frame.

To repeat the sender test, use the [release binary](rust-field.md#run-it) from `18fcc0c` on AC power. We used the same M4 Max as the [Mac comparison](rex-complete.md). Run a 1.35-second check at each density first. The harness defaults to the same 2916 × 1705 pane.

```fish
set lab (mktemp -d)
set flight scene=field seed=3 format=shm-zlib fps=60 scale=0.375 detail=2 speed=1
for c in 1 0.5
    python3 tests/terminal.py --rust --expect-timer --check-motion --check-trace --seconds 4 $flight crowd=$c seconds=1.35
end
set run 0
for c in 1 0.5 0.5 1
    set run (math $run + 1)
    python3 tests/terminal.py --rust --expect-timer --check-motion --check-trace --seconds 49 --save-trace "$lab/$run.csv" $flight crowd=$c seconds=45
    python3 tests/flight_profile.py "$lab/$run.csv" --check-poses 60 1
end
```

Use CPU counter differences from the first to the last trace row divided by elapsed time. For image size, difference successive `shared_bytes` whenever `uploads` advances. Match by `pose_us` across the four files and weight each shared position equally.

## How to check the counts

The [center counts](field-centers.csv) use 0.25, 0.75, …, 44.75 seconds of camera time. Add the `deep_` and `middle_` columns for each criterion before averaging. `rust-half` changes only `crowd`. Rust sampled the exact positions. LuaJIT sampled the first placement at or after each target, at most 17.022 ms later. We kept the coordinates from the layer being shown, even when a replacement was already being prepared.

The [window data by second](field-coverage.csv) use the original, uninstrumented flights. Keep readings from second 1 up to 45 with at least 20 changed green values. For each run sum `bright`, `changed` or `large` and divide by the sum of `changes` times 21,480. Average the two run fractions equally. `large` counts absolute changes greater than two levels. Match `series` and `run` to the [six-run](rex-complete.csv) or [four-run](rex-engines.csv) table. ScreenCaptureKit supplied the timestamps. The observer reduced the window to 384 × 240 before counting. No screenshots were retained.

### Reproduce the object counts

We used disposable copies with [LuaJIT counters](field-centers-lua.diff) and [Rust counters](field-centers-rust.diff). These patches target the measured revisions. The Rust test runs the two background layers with their normal camera. It skips unrelated layers and presentation. The LuaJIT counter follows each sheet through to the crop command. These runs contribute no CPU or timing results to the comparison above.

From the performance checkout, put the two versions in separate temporary directories.

```fish
set lab (mktemp -d)
mkdir "$lab/lua" "$lab/rs"
git show 135144e:hubble-hd.lua > "$lab/lua/hubble-hd.lua"
git archive 18fcc0c rust hubble-hd.lua | tar -xf - -C "$lab/rs"
git -C "$lab/lua" apply "$PWD/docs/field-centers-lua.diff"
git -C "$lab/rs" apply "$PWD/docs/field-centers-rust.diff"
cargo test --manifest-path "$lab/rs/rust/Cargo.toml" --release --locked -p saver-terminal --bin hubble-hd -- --exact field::sky::tests::count_background_in_view --nocapture
```

Rust prints `row,crowd,time,deep,centers,half,radius2,both`. A true value for `deep` indicates the deep layer. LuaJIT writes `row,target,time,layer,centers,half,radius2,both` to standard error. In a 2916 × 1705 Kitty graphics pane, let it run for at least 46 seconds, then dismiss it with a key. We used a simulated terminal at that size with the usual Kitty query response. Timing and drawing order can affect LuaJIT's exact counts.

```fish
luajit "$lab/lua/hubble-hd.lua" seed=3 2>"$lab/centers.csv"
```
