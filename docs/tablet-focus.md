# Can small stars look sharper without losing smooth motion?

**Keep the iPad at 30 Hz, scale 0.21875, PNG8 and `crowd=0.5` for now.** The viewer liked the motion on a long flight. The most promising alternative draws more pixels and spends fewer colors on the dimmer parts of the scene. Its busiest second took 1.7% fewer terminal bytes. We still need to see it moving on the iPad.

To try the larger image, use the [Rust build](rust-field.md#run-it) with `palette=compact`. Keep the camera, population and rate fixed.

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.25 format=png8 palette=compact crowd=0.5 --stats
```

## The iPad run

On 22 December 2026 the viewer reported smooth motion for **4 minutes 19 seconds**. Small stars and edges looked soft, almost blurred, especially at small sizes. The viewer would rather keep the motion steady. This was a single flight with the [preferred density](field-density.md#how-does-density-change-the-tablet-image).

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.21875 format=png8 crowd=0.5 --stats
```

The [exit report](rex-ipad-fixed.csv) gives 7,772 fresh images in 259.231 s, 29.99 Hz from the first placement through the last, and 33.77% of a CPU core for Hubble. The 1600 × 2160 pane never resized. The [grid limit and rounding](../rust/terminal/src/bin/hubble-hd/camera.rs) give a 291 × 394 image. One sample covers about 5.5 pane pixels per axis. The viewer report identifies the visible problem. The stats don't tell us which scaling filter the client used.

**Eight of 7,771 intervals exceeded 50 ms** (0.10%). At 30 Hz, even a perfect interval exceeds 25 ms. The longest was 71.885 ms at 134.874 s. The closing tick spent 38.448 of its 39.138 ms writing. Just 1.068 ms separated that placement from the next one. No scheduled ticks expired or were deliberately skipped. The first image appeared in the sender log on tick three. The worker missed three more ticks. We don't have presentation timestamps or a frame trace for this run.

The 457,410,052 bytes of inline Kitty uploads average 58.85 kB per image and **14.12 Mb/s** across the run. Leave the upload cap off. On the same settings, the first 898 fixed positions in the replay peaked at 23.56 Mb per 30 images. A 15 Mb/s cap would already slow the [busy passage](field-pressure.md#can-a-budget-help-before-the-reader-blocks). We didn't measure network traffic, the connection path or time to clear on exit.

## What happened when we sharpened the image?

We tried adding a quarter of the difference between each channel and the average of its four neighbors before indexing. We limited the adjustment to 12 levels and one quarter of the headroom to black or white. A second version only dimmed the glow around bright points. Both left the border alone.

| Same camera times | Image | Colors | Total MB | Peak 30 images, Mb | Edge contrast | Still error | Change error |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Smooth setting (`base`) | 291 × 394 | 256 | 58.84 | 23.56 | 4.49 | 3.57 | 3.04 |
| Dim the glow (`narrow`) | 291 × 394 | 256 | 58.94 | 23.79 | 4.58 | 3.56 | 3.07 |
| Also lift the centers (`lift`) | 291 × 394 | 256 | 59.46 | 24.08 | 4.93 | 3.77 | 3.13 |
| Protect highlights (`compact`) | 333 × 450 | 120 | 56.73 | 23.16 | 4.89 | 2.26 | 1.94 |
| Larger reference (`large`) | 333 × 450 | 256 | 72.61 | 29.55 | 4.80 | 0 | 0 |

**Leave both filters out.** Brightening centers raised edge contrast beyond the larger reference. It made the changes between frames less like the reference on all 90 pairs. Dimming only the glow improved the still error slightly, but increased change error on 89 pairs. Both filters raised the peak load. The [measurements](tablet-focus.csv) describe the encoded pictures. A change in them can be a clue to shimmer, but it can't tell us whether a viewer saw a stutter.

### How we compared motion

The [offline renderer](../rust/terminal/src/bin/hubble-hd/field/tests/focus.rs) completes portraits synchronously. It measures every upload from camera tick 0 through 897 on seed 3 with a fixed half-density background. The 291 × 394 images matched all 898 [smaller control](field-pressure-poses.csv) checksums and lengths. The larger reference matched all 896 available [larger control](field-density-large.csv) entries. Here we can include the two missing positions, ticks 200 and 323.

Take every tenth tick and its immediate successor. Enlarge both decoded pictures to the same 800 × 1080 grid with [bilinear sampling](../rust/terminal/src/bin/hubble-hd/quality.rs). Use the 333 × 450, 256-color PNG8 as a comparison target. It's another rendering of the scene, with its own sampling errors. The three scores are root mean squares in 0–255 channel levels.

* **Edge contrast** uses differences between horizontal and vertical neighbors of the first picture. More contrast can also mean extra noise.
* **Still error** compares corresponding channels to the reference at the first position.
* **Change error** takes the signed change in each channel over one tick, then subtracts the reference change. A star brightening when the reference dims counts as a larger error.

In the CSV, divide each sum of squares by the pair count, three channels and the number of comparisons per channel. Use 800 × 1080 for either error, or 799 × 1080 + 800 × 1079 for edges. Then take the square root. Windows include the start tick and exclude the end. The final 690–810 window covers seconds 23–27 and overlaps the last third. Bytes include Base64 and Kitty upload framing. MB and Mb use decimal units.

## Can we spend fewer colors on the larger image?

**Yes, if we choose which colors to keep.** We started with the larger PNG8 images and looked for one palette that fit the smaller image's byte count at each position. The [phone comparison](rex-traffic.md#keeping-color-in-bright-galaxies) exposed lost detail in bright galaxies. Keeping the bright entries exact turned out to be a useful constraint.

| Colors | Preserve highlights | Fits out of 8 | Added error | Bright channels off by more than 8 |
| ---: | --- | ---: | ---: | ---: |
| 256 | Original | 0 | 0 | 0% |
| 96 | No | 4 | 2.82 | 16.5% |
| 64 | No | 8 | 3.60 | 28.5% |
| 128 | Yes | 5 | 2.72 | 0% |
| **120** | **Yes** | **8** | **2.91** | **0%** |

We [fit the map](../tests/tablet_palette.py) on ticks 74, 390, 630 and 771. Each original entry starts with its observed count, at least one. Merge the pair with the smallest increase in squared RGB error, using its weighted mean. Hold black at zero. For the protected trials, exclude all 53 entries with R + G + B ≥ 576 from merging. The reported errors use only ticks 180, 490, 705 and 840. These four pictures were held out of fitting. Their file sizes helped us choose the palette size, so the choice still needs an independent check.

The [palette trials](tablet-palette.csv) compare with the original 333 × 450 PNG8 **before enlargement**. Divide `held_out_rgb_sq` by 4 × 333 × 450 × 3 and take the square root. We counted all 56,475 channels of bright pixels. Exact preservation here means the bright colors already present in PNG8 stay the same. The initial conversion from full RGB can still lose color. Dimmer gradients may show bands.

The first nine CSV rows were exploratory. To repeat that part, start with all 256 groups eligible for merging. Keep the black and white centers at their original values and never merge those two groups with each other. For a merge into either endpoint, multiply the squared distance by the other group's count. For ordinary groups of sizes `m` and `n`, use `m × n / (m + n)`. Keep fractional centers until the final rounding and order the output by the lowest original index in each group.

We used [unfiltered rows and libdeflate 1.26 at level 1](rex-traffic.md#can-smaller-png8-files-keep-exactly-the-same-colors) for the eight-position screen. This reproduced all 16 original compressed streams. Count 69 fixed PNG bytes plus three per palette entry and the zlib stream. Add [Kitty framing](../rust/src/lib.rs) with a single-digit image ID, including Base64 for each chunk of up to 3,072 bytes. The commands below reproduce the selected protected map and measure the actual uploads from the Rust encoder.

We chose the largest protected palette tested that fit all eight positions. The [616-byte table](../rust/terminal/src/bin/hubble-hd/palette-compact.bin) contains 256 index translations followed by 120 RGB triples. At runtime [the painter](../rust/terminal/src/bin/hubble-hd/palette.rs) looks up each newly encountered color bin in the standard palette, then caches its compact index. The table stays fixed, even in a completely different scene.

Across 898 positions, `compact` cut the two errors after enlargement by 36.6% and 36.3% compared with `base`. Every sampled pair moved closer to the larger reference on both measures. The compact option used 3.6% fewer terminal bytes overall and 1.6% fewer in seconds 23–27. It cost less in all 869 overlapping 30-image windows. Two individual images grew by 77 and 112 bytes, at ticks 745 and 746. These comparisons are specific to this seed and pane.

## Did painting more pixels upset the clock?

**Both sent every camera position at 30 Hz in a private test terminal.** The larger image used another 1.64 percentage points of a CPU core on the host. It has 30.7% more pixels to paint and decode. This pair didn't measure Rex server CPU, network traffic, iPad decode time or visible playback.

| [Sender trial](tablet-focus-terminal.csv) | Smooth setting | Larger compact |
| --- | ---: | ---: |
| Fresh images verified | 898 | 898 |
| Fresh Hz | 29.998 | 30.001 |
| Hubble CPU | 39.96% | 41.60% |
| Painting CPU | 28.19% | 29.99% |
| Encoding CPU | 5.02% | 5.07% |
| p95 absolute interval error | 2.56 ms | 2.15 ms |
| Same error during seconds 23–27 | 2.25 ms | 2.91 ms |
| Longest interval | 48.59 ms | 40.98 ms |
| Intervals under half a period | 3 | 0 |
| Intervals over 50 ms | 0 | 0 |

One short check per setting preceded the pair on an M4 Max on AC power, macOS 27.2.1, Rust 1.100.0. We ran `base` first. The [test terminal](../tests/terminal.py) checked the protocol, palette and decoded image against each placement. All 1,796 image checksums and upload lengths also matched the offline renderer at their respective camera positions. The trace covers 900 ticks per run, with no resizes, skipped positions or expired ticks. CPU percentages use counter differences from the first trace row to the last divided by elapsed time. For the busy interval take the first and last placements of ticks 690–809. The two runs differed in both size and palette. One order gives no reliable timing advantage to either setting.

## Repeat the comparisons

Run these from the checkout. The first test exports the original sizes and both sharpening attempts. The second uses the fitted map. The comparison page includes both originals and the compact image. Tap a star to keep the same spot enlarged when changing pictures. Reveal the settings to identify your choice because letters shuffle on reload.

```fish
set work (mktemp -d)
mkdir "$work/original" "$work/trial"
set test_args --release --locked --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd
set flags -- --exact --ignored --nocapture --test-threads=1
env HUBBLE_PROFILE_FRAMES="$work/original" cargo test $test_args field::tests::focus::compare_tablet_focus $flags > "$work/original.log"
python3 tests/tablet_palette.py "$work/original" "$work/map.bin"
cmp "$work/map.bin" rust/terminal/src/bin/hubble-hd/palette-compact.bin
env HUBBLE_PROFILE_FRAMES="$work/trial" HUBBLE_PROFILE_PALETTE="$work/map.bin" cargo test $test_args field::tests::focus::compare_tablet_palette $flags > "$work/trial.log"
python3 tests/tablet_focus.py "$work/original" "$work/original.log" "$work/trial" "$work/trial.log" "$work/map.bin" "$work/site"
open "$work/site/focus.html"
```

For the timed pair, build the [release executable](rust-field.md#run-it) first. Use a fresh work directory. Run the checks on one idle host.

```fish
set work (mktemp -d)
set test_args --rust --expect-timer --check-motion --pane 80x54x20x40
set flight scene=field seed=3 fps=30 format=png8 crowd=0.5
python3 tests/terminal.py $test_args --seconds 4 --stats $flight scale=0.25 palette=compact seconds=1.35
python3 tests/terminal.py $test_args --seconds 4 --check-trace $flight scale=0.21875 seconds=1.35
for name in base compact
    set image scale=0.21875
    if test "$name" = compact
        set image scale=0.25 palette=compact
    end
    python3 tests/terminal.py $test_args --seconds 31 --check-trace --save-trace "$work/$name.csv" $flight $image seconds=30
    python3 tests/flight_profile.py "$work/$name.csv" --check-poses 30 1
end
```
