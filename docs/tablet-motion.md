# Does the motion look uneven without live delivery?

In the [second iPad pair](rex-shared-png8.md#shared-first-on-the-ipad), both 30 Hz flights looked jittery, possibly more at the beginning or in the middle. The shared flight still had substantially steadier sender intervals. To isolate the size of each step in the animation, we made two six-second clips that play entirely from memory.

## What to watch

Start with **Opening** at 30 Hz and track a small galaxy as it approaches. Play the same stretch at 60 Hz, then try **Middle**. Switching stretches clears the table and releases the previous clip. The player makes one download per selection, about 15 MB for the opening and 18.6 MB for the middle. It never needs a Rex session. Tap the picture or press Escape to stop.

Check the reported rate and longest gap before judging either clip. The page counts canvas updates. A browser callback can run on time even if a display misses an image.

| Observation with steady browser timing | What it would suggest |
| --- | --- |
| Both rates look smooth | Investigate live delivery, client decoding and presentation. The browser also scales and displays the image differently from Rex. |
| Only 60 Hz looks smooth | The spacing between camera positions at 30 Hz may be visible. Check a higher cadence with a measured traffic budget. |
| Both rates show a jump at the same camera time | Inspect that part of the source animation, in particular small bright objects, fades and overlapping layers. |
| The result varies between repeats | Look for timing changes before attributing a difference to the picture. |

If the page reports late updates, the browser itself is a possible source of uneven motion. No iPad browser playback result has been recorded yet.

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

The [table](tablet-motion.csv) groups images by nominal frame number divided by 60, including the start and excluding the end. Each clip includes both the 30 Hz subset and the denser sequence as separate rows. Within each row, compare consecutive pairs whose two images are inside the window. This leaves out the boundary pair. The [sender report](rex-shared-png8.md#was-the-beginning-less-regular) keeps boundary gaps because those can contain a stall.

Decode each indexed image with the [PNG reader](../tests/png8_reader.py). Map each index through the fixed palette. Take absolute differences for all red, green and blue channels on the 0–255 scale, then average over all channels and pixels in the image. Average the resulting numbers across steps. For the changed-pixel fraction, compare the palette indices at the same pixel in successive images. The peak timestamp refers to the second image in the pair.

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
