# Does the motion look uneven without live delivery?

In the [second iPad pair](rex-shared-png8.md#shared-first-on-the-ipad), both 30 Hz flights looked jittery, possibly more at the beginning or in the middle. The shared flight still had substantially steadier sender intervals. To isolate the size of each step in the animation, we made two six-second clips that play entirely from memory.

## What the viewer saw

**On the iPad, the viewer reported no jitter in either stretch at either rate.** On 22 December 2026 the opening (seconds 2–8) and middle (12–18) looked smooth at both 30 and 60 Hz. We have a visual report only. The viewer didn't send the browser's rate or gap counters. The last ten seconds of the field flight weren't in these clips.

The 30 Hz sequence can look smooth at this scale. Doubling the rate would double the image traffic for little demonstrated benefit here. Keep 30 Hz for the next remote test and vary how the same images get to the screen. The browser downloaded the whole clip before playing it. That changes the timing, image handling and scaling as well as the network load. It doesn't tell us which part of the live path made the difference.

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

The [table](tablet-motion.csv) groups images by nominal frame number divided by 60, including the start and excluding the end. Each clip includes both the 30 Hz subset and the denser sequence as separate rows. Within each row, compare consecutive pairs whose two images are inside the window. This leaves out the boundary pair. The [sender report](rex-shared-png8.md#was-the-beginning-less-regular) keeps boundary gaps because those can contain a stall.

Decode each indexed image with the [PNG reader](../tests/png8_reader.py). Map each index through the fixed palette. Take absolute differences for all red, green and blue channels on the 0–255 scale, then average over all channels and pixels in the image. Average the resulting numbers across steps. For the changed-pixel fraction, compare the palette indices at the same pixel in successive images. The peak timestamp refers to the second image in the pair.

## Can Rex play the same frames from memory?

We can ask it to. [Kitty animation frames](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-animation-frame-data) can travel in advance. [Animation controls](https://sw.kovidgoyal.net/kitty/graphics-protocol/#controlling-animations) can then select a frame or start a sequence with a delay on each frame. [Rex for Mac preview.19](https://www.superlogical.com/rex/changelog#mac-0.1.0-preview.19) mentions animation support. Whether the iOS app actually plays the sequence at the requested rate is a separate question.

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

### What we verified on the Mac

On 22 December Rex server `1.1.0-snapshot.3642` in a private session acknowledged the base image and every appended frame up to 90. It returned the frame numbers. A smaller test returned an error for a missing image. Selecting frame three in a two-frame image was just as silent as a valid selection. Even an error-free exchange can't establish that a viewer displayed the frames.

At 1600 × 2160 with no graphical app attached the private server accepted the complete test. Loading took about 0.19 s before the two-second pause. A separate key test restored the terminal. The first Python timer had 8.15 ms p95 interval error sending live images and 8.32 ms selecting frames. The latter should have been cheap. On an empty pseudo-terminal, 36 intervals at 30 Hz produced 9.38 ms p95 error with `select` and 2.07 ms with `poll`. Switching to `poll` gave 1.98 ms across 179 intervals between frame selections in a separate test terminal. Its longest interval was 36.08 ms. Those are command timings. The initial private Rex run used the old timer, and we verified the replacement separately without Rex.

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
