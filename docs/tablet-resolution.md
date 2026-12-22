# Why can the same scale look softer on a tablet?

**One rendered pixel covered about 4.1 pane pixels on the phone and 4.8 on the tablet.** Hubble [caps the field grid](../rust/terminal/src/bin/hubble-hd/camera.rs) at 2.4 million pixels, rounds its dimensions down to even numbers, then applies `scale`. At 0.25, both of these panes get about 150,000 samples. The tablet spreads them over 37% more pane pixels.

| Earlier pane | Grid | Scale | PNG | Pane pixels per sample, horizontal × vertical |
| --- | --- | ---: | --- | --- |
| iPhone 1219 × 2070 | 1188 × 2018 | 0.25 | 297 × 505 | 4.10 × 4.10 |
| iPad 1600 × 2160 | 1332 × 1800 | 0.21875 | 291 × 394 | 5.50 × 5.48 |
| Same iPad pane | 1332 × 1800 | 0.25 | 333 × 450 | 4.80 × 4.80 |
| Same iPad pane | 1332 × 1800 | 0.2925 | 390 × 527 | 4.10 × 4.10 |

Use the actual `pane_px` from `--stats` when repeating this. For two panes above the cap, multiply the earlier scale by the square root of the ratio of pane areas. Then check both rounded dimensions. A 1219 × 2205 phone pane, for example, yields 288 × 521 at 0.25 and about 4.23 pane pixels per sample. Screen size, viewing distance and client scaling can all affect perceived detail. A browser also scales a fixed image to fit the page.

## What did the viewer see?

**On 22 December 2026 the viewer chose 0.2925 with standard on the iPad.** That settles the [everyday choice](rust-field.md#viewing-from-an-ipad) for this viewer. The two devices gave different answers to the palette question.

- **iPad detail and color.** In the three-size comparison the viewer preferred 0.2925. They checked gradient and compact at that same scale and still preferred standard. At the earlier 1600 × 2160 pane size this gives 390 × 527 samples. Matching the phone's sampling density gave us a useful size to try.
- **iPad motion.** The viewer reported smooth playback in Rex with 0.2925 and standard through the busy approach around 25 seconds. The [4 minute 19 second flight](tablet-focus.md#the-ipad-run) used 0.21875 and standard. It remains the longer observation and the fallback for a slower connection. We have no exit report or display timestamps for the 0.2925 check.
- **iPhone glow.** In the live test of rings around the bright galaxy, gradient was the clear favorite for a smoother glow. That test preceded the size comparison. The [phone scale choice](rendering-decisions.md#which-scale-should-we-use-on-the-phone) comes from separate flights.

## How much would the extra detail cost?

These are **terminal upload bytes** for the same 898 camera positions on seed 3. Each replay uses Filtered PNG8 at half density. The peak covers 30 consecutive images, one second at 30 Hz. It excludes placement commands. Rex can send a different amount over the network.

| Pane and source | Scale | Palette | Total MB | Peak Mb | MB during seconds 23–27 |
| --- | ---: | --- | ---: | ---: | ---: |
| [Phone](phone-tones.csv) | 0.25 | Standard | 78.69 | 30.10 | 14.55 |
| Phone | 0.25 | Gradient | 62.72 | 23.88 | 11.51 |
| [Tablet](tablet-resolution.csv) | 0.21875 | Standard | 58.84 | 23.56 | 11.22 |
| Tablet | 0.25 | Standard | 72.61 | 29.55 | 14.15 |
| [Tablet](tablet-tones.csv) | 0.25 | Gradient | 58.15 | 23.38 | 11.15 |
| Tablet | 0.2925 | Standard | 93.26 | 38.88 | 18.65 |
| [Tablet](tablet-large-tones.csv) | 0.2925 | Gradient | 74.89 | 30.82 | 14.77 |

**Phone.** At the earlier 1219 × 2070 size, gradient saved 20.3% over standard and cost 2.4% more than compact. It used less than standard at every position. In 180 sampled images we counted 386,482 [abrupt brightness steps](tablet-focus.md#how-we-counted-steps-and-changes), down 17% from compact. Standard had only 81,502. That score alone would have missed the viewer's preference. This is a fixed-size replay of the comparison recipe. The live phone settings could differ.

**Tablet.** Increasing standard from 0.25 to 0.2925 cost 28.4% more bytes overall and 31.6% more at the peak. Switching the larger image to gradient brought those increases down to 3.1% and 4.3%. There are still 37.2% more pixels to decode. The viewer preferred standard despite the savings available with gradient.

**If motion suffers**, leave standard and 30 Hz in place and lower just the scale. Starting from 0.2925, dropping to 0.25 saved 22.1% of upload bytes overall and 24.0% at the peak. Dropping to 0.21875 saved 36.9% overall and 39.4% at the peak. These savings come from the replay above. The peak for 0.2925 starts at tick 758, about 25.3 seconds into this course.

## Did the sender hold the rate?

The [private terminal](tablet-focus-terminal.csv) tested **standard** at 0.25 (`large`) and then 0.2925 (`fit`) on the 1600 × 2160 pane. Each ran once for 30 seconds on the same Mac with the [same release executable](https://github.com/kevinswiber/hubble.rex/commit/295f33d5d032cdc8f99eaa570ea4d4ef537a4843). Each made 897 placements at 29.97 Hz. Every decoded image matched its offline checksum and upload length. Neither run resized or expired a tick. Each missed one camera position. Compare the full 898-position replay above for byte costs.

| Sender measurement | 0.25 | 0.2925 |
| --- | ---: | ---: |
| Hubble CPU, percent of one core | 39.26 | 43.08 |
| Longest gap, seconds 23–27 | 36.46 ms | 35.90 ms |
| Longest gap overall | 64.84 ms at 7.27 s | 64.12 ms at 29.10 s |
| Paint + encode elapsed for the late image | 36.79 ms | 50.91 ms |
| Paint + encode thread CPU | 10.26 ms | 14.48 ms |
| Time writing that image | 1.41 ms | 0.75 ms |
| Missing camera tick, zero-based | 216 | 871 |

In each case the sender woke once without a fresh image. The camera advanced by 33.33 ms across the long gap and then by 66.67 ms over the next 33.43 or 36.36 ms. Check both the time between placements and how far the camera moved. Nothing here establishes when a viewer displayed either image.

The [shared path](rex-profile.md#a-late-paint-can-still-make-the-tick) can wait up to 5 ms for a late image. The two workers took 0.46 and 7.28 ms longer than the time between the preceding wake and the empty tick's wake. Those differences omit queueing and the instant of the channel check. The first may have been close enough to catch. The second gives little reason to count on that wait. Measure the actual delay before applying a new wait to inline PNG8.

## Can different PNG filters preserve standard for fewer bytes?

**Keep the encoder unchanged.** On [eight 333 × 450 views](tablet-filters.csv) standard cost 648,614 bytes. The best fixed alternative saved 172 bytes. Even choosing the best of 12 combinations separately for each picture saved only 1,033 bytes (0.16%). Matching the smaller standard image over the full route would require about 19% savings.

For each image, keep the original order or [sort the palette by brightness](rex-traffic.md#can-compression-keep-the-sharper-image) and remap the indices. Use PNG filter None, Sub, Up, Average or Paeth on every row. The sixth choice picks the lowest sum of absolute signed residuals for each row, preferring the earlier filter on ties. Count complete inline Kitty commands. Local libdeflate 1.26 at level 1 reproduced all eight original compressed streams byte for byte. Inflating and reversing the filters and permutations recovered the original indices in all 96 cases.

## Reproduce the comparison

The [Rust test](../rust/terminal/src/bin/hubble-hd/field/tests/focus.rs) paints the same positions at three sizes. The [page generator](../tests/tablet_resolution.py) checks every exported image's dimensions, palette and pixel checksum against the report. The page contains all 24 PNGs and works offline. The [palette replays](../rust/terminal/src/bin/hubble-hd/field/tests/tones.rs) also include 11 pairs from seed 391. Compare the full route using seed 3.

```fish
set work (mktemp -d)
mkdir "$work/frames"
set args --locked --release --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd
set flags -- --exact --ignored --nocapture --test-threads=1
env HUBBLE_PROFILE_FRAMES="$work/frames" cargo test $args field::tests::focus::compare_tablet_resolution $flags > "$work/size.log"
python3 tests/tablet_resolution.py "$work/frames" "$work/size.log" "$work/site"
open "$work/site/resolution.html"
for case in phone larger_tablet
    cargo test $args "field::tests::tones::compare_"$case"_tones" $flags > "$work/$case.log"
    env PYTHONPATH=tests python3 -c 'import sys, tablet_tones as t; t.summarize(t.read_report(sys.stdin), sys.stdout)' < "$work/$case.log" > "$work/$case.csv"
end
```

For the [sender check](tablet-focus.md#repeat-the-comparisons), use the same private terminal commands with `palette=standard` at scales 0.25 and 0.2925. For the gap analysis, find the empty tick between fresh images. Subtract the cumulative work and CPU counters at the preceding placement from those at the next placement. Compare that work with the difference in `wake_us` between the preceding and empty ticks.
