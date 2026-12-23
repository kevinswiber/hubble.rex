# Can we skip compression without changing a pixel?

**Yes in the codec. The saving was much smaller in the running saver.** On nine images the reference decoder took 0.033 ms per frame with stored blocks, down from 1.513 ms. Every pixel matched. At the same 60 Hz, the [full flights](data/rex-complete.csv) imply **2.67 times as much data** going into Rex. We added a [trace-only comparison](#try-the-rust-comparison) and kept level 1 for ordinary `format=shm-zlib` use. In [four flights with a Mac viewer](rex-stored.md), stored blocks raised combined CPU by 7.3%.

## Why wrap uncompressed pixels in zlib?

When Hubble shares plain RGB, the [Rex server spends time compressing it](rex-server-profile.md). When Hubble compresses it first, [the Mac viewer still spends about 14% of a CPU core decoding it](rex-app-profile.md). Of 4,012 running samples under the decoder, 3,735 ended in its Huffman routine.

A zlib stream can contain [stored DEFLATE blocks](https://github.com/google/wuffs/blob/a14745aa458fd2b2785034efa04eab3c7b5b91e0/std/deflate/decode_deflate.wuffs). They carry the bytes directly and skip Huffman coding. Use the same [Kitty compression flag](https://sw.kovidgoyal.net/kitty/graphics-protocol/#compression) as `shm-zlib`. If the server forwards that stream intact, both ends can skip most of the codec work. If it compresses the pixels again or spends the savings on extra copies, the advantage could disappear.

## Same image in, same image out

These are **thread CPU times from a standalone program** on an M4 Max on AC power. Each entry is the mean of nine [per-image medians](data/stored-blocks.csv). The decoder here is a public Wuffs build. We don't know the exact version or build settings inside Rex.

| 759 × 444 RGB | Level 1 | Level 0, stored |
| --- | ---: | ---: |
| Encode with libdeflate | 3.194 ms | 0.026 ms |
| Decode with Wuffs | 1.513 ms | 0.033 ms |
| Mean bytes, nine positions | 474,165 | 1,011,074 |
| Bytes at 6 s | 284,432 | 1,011,074 |
| Bytes at 26 s | 697,638 | 1,011,074 |

**Use the full flight for the byte estimate.** The nine positions include several close-ups. They overstate the mean level 1 size by 25%. The two unmarked 45-second `shm-zlib` runs put 2,045,278,590 bytes in shared memory over 5,398 uploads, or 378,896 bytes each. Level 0 took exactly 1,010,988 RGB bytes plus 86 bytes of framing on every image. At 60 uploads/s that works out to **22.73 vs 60.66 MB/s**. Both rates describe the handoff to the local server. They exclude page rounding and terminal commands and say nothing about actual network traffic.

**Rex accepted both stored images.** A private Rex server (`1.1.0-snapshot.3642`) answered a compressed one-pixel query. We sent a raw control, a level 1 control and the stored images at 6 and 26 seconds. For each, we used shared memory, set `S` to the payload length, checked the upload reply and release of the shared object, then checked the placement reply. All returned `OK`. No viewer was attached. This verifies acceptance through placement only.

## How much did Hubble save?

With the **same binary at the same 180 camera positions**, encoding fell from 3.68 to 0.25 ms of CPU per frame. Painting rose from 4.01 to 6.70 ms. Across the whole process, Hubble averaged **46.82% of one core at level 1 and 44.07% with stored blocks**. From the unrounded counters, the saving was 5.25 percentage points in the first pair and just 0.24 in the second.

We ran the opening 4.5 seconds of the seed 3 field four times in a simulated terminal. Each row shows camera slots 60–239 inclusive. The client here was the [test reader](../tests/shm_reader.py), which opens the named object, decodes with Python zlib and releases the object. The CPU figures cover Hubble alone.

| Run | Level | Paint CPU/frame | Encode CPU/frame | Write CPU/frame | Hubble CPU | Longest gap |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 4.035 ms | 3.633 ms | 0.090 ms | 46.78% | 21.12 ms |
| 2 | 0 | 6.306 ms | 0.241 ms | 0.315 ms | 41.53% | 26.37 ms |
| 3 | 0 | 7.093 ms | 0.251 ms | 0.350 ms | 46.61% | 28.41 ms |
| 4 | 1 | 3.979 ms | 3.720 ms | 0.078 ms | 46.86% | 17.77 ms |

**The shift started after the first half second.** Median paint CPU was 1.36–1.46 ms across all four runs at slots 1–29. At slots 30–59 the two stored runs took 6.31–6.49 ms and the controls 1.87–2.77 ms. The [painter](../rust/terminal/src/bin/hubble-hd/paint.rs) samples its thread CPU before it starts encoding. It ran the same drawing code in both modes. The trace has no clock frequency, core assignment or cache counters to tell us why the timing changed.

**Watch the slow writes.** In the two stored runs, the longest gaps ended with 9.16 and 12.79 ms inside the [write timer](../rust/terminal/src/bin/hubble-hd/present.rs). That includes publishing the shared object and sending its command. The thread used just 0.505 and 0.479 ms of CPU during those writes. The next gaps were 7.43 and 4.10 ms. Both stored runs had one gap over 25 ms each. The controls had none. All four sent 59.99–60.00 fresh images/s over the entire opening with no expired ticks. These observations describe the sender. They can't establish a visible pause.

During this relatively dark part of the flight, the same 180 images took 45,319,029 bytes at level 1 and 181,993,320 bytes stored. The ratio here is 4.02×. Use the longer **2.67×** estimate above for the complete flight. Counting the last trace reading before seconds 1 and 4 instead of aligning poses gave 46.57% and 44.06% Hubble CPU. Including startup from the first to the last reading gave 52.51% and 50.10%.

## Try the Rust comparison

Build the [standalone flight](rust-flight.md#try-it). On a local Mac with one viewer, use the same pane for both and keep stderr out of the pane. There is no stored-block setting in the plugin or in automatic selection. A Mac server can forward to a phone, so check for other viewers first.

```fish
set lab (mktemp -d)
set flight ./rust/target/release/hubble-hd scene=field seed=3 format=shm-zlib --trace
$flight seconds=45 2>"$lab/level1.csv"
$flight seconds=45 --stored-blocks 2>"$lab/level0.csv"
```

To repeat the **sender** test from the root, use the same release build. The `--` passes Hubble's tracing modifier through the Python argument parser. We used the default test pane of 108 × 31 cells, 2916 × 1705 pixels, on AC power. We ran the level 1 command first, then stored twice, then level 1 again.

```fish
set lab (mktemp -d)
set check python3 tests/terminal.py --rust --check-trace --check-motion --expect-timer --seconds 5.7
set field scene=field seed=3 format=shm-zlib seconds=4.5
for run in c1 s1 s2 c2
    set extra
    if string match -q 's*' "$run"
        set extra --stored-blocks
    end
    $check --save-trace "$lab/$run.trace" --sample-areas "$lab/$run.csv" -- $field $extra
    or break
end
```

The reader checked 1,065 shared uploads. Ten sampled image checksums and five pairs of change counts agreed in every run, at slots 0 and 1, 60 and 61, through 240 and 241. In separate checks, all 52 marked placements matched the trace. A delayed reader and resize still produced an updated image. A click while the reader held the first object ended the run in 7 ms and the name was gone. Automatic transfer still sent raw RGB here.

Read the [sender CSV](data/stored-sender.csv) using the following conventions.

- `flight` spans the first and last trace readings. `steady` subtracts the last readings strictly before seconds 1 and 4. `poses` subtracts the readings for slots 59 and 239. Each placement in these runs advanced the camera by one slot.
- The counters cover `(from_us, to_us]` in elapsed microseconds. Slot numbers include both endpoints. Divide CPU microseconds by the elapsed difference for a fraction of a core, or by uploads for per-image costs. Average the two runs at each level equally.
- Gaps use consecutive completed placements. The first placement starts the clock. `gt25` counts gaps strictly above 25 ms. `gap_write_us` and `gap_write_cpu_us` describe the tick ending the largest gap. `next_gap_us` is the following interval. Paint medians use the per-upload CPU deltas and skip slot zero. The two startup columns use inclusive slot ranges.

## Repeat the codec check

1. Run the [desktop stills test](rex-profile.md#repeat-the-desktop-scale-comparison) from the repository root. Keep its `$frames` directory. Use the nine 759-wide files in [camera order](data/field-desktop.csv). They use the seed 3 field with detail 2, no marker and fully prepared textures.
2. Use the [standalone C probe](../tests/stored_blocks.c) with the release build's libdeflate 1.27 and the [Wuffs single-file library](https://github.com/google/wuffs/tree/main/release/c). Set `$wuffs` to the directory containing `wuffs-v0.4.c`. We used `0.4.0-alpha.9+3837.20240914`, SHA-256 `51d2f73b757adfab105386fd3641aebd69dabc3a19126d5e060b6996ede94714`. This is an optional measurement tool. Hubble does not need Wuffs.
3. On macOS with Xcode and FFmpeg, select the matching Cargo output directory if there is more than one. We used Xcode 27.3 on macOS 27.2.1. The linker warned that the existing static library targeted 27.3 while the probe targeted 27.2. The binary ran on this Mac.

```fish
set lab (mktemp -d)
set lib rust/target/release/build/libdeflate-sys/*/out/lib/libdeflate.a
if test (count $lib) = 1
    set inc (dirname "$lib")/../include
    xcrun clang -std=c11 -O3 -I"$wuffs" -I"$inc" tests/stored_blocks.c "$lib" -o "$lab/blocks"
    and for t in 6.00 10.75 18.00 23.50 25.00 26.00 27.00 34.00 42.00
        ffmpeg -nostdin -loglevel error -threads 1 -i "$frames/759-$t.png" -pix_fmt rgb24 -f rawvideo pipe:1
        or break
    end | "$lab/blocks" > "$lab/timings.csv"
end
```

The probe reuses buffers and compressors, warms each pair once, then rotates the images for 16 rounds. Each level goes first eight times per image. The encode timer covers compression. The decode timer covers initialization and transform, including checksum verification. After each pair of timers the probe checks full consumption and byte equality. It reports nanoseconds and the input CRC32. Group by zero-based frame and level, take medians, then divide by 1,000 for the microseconds in the CSV. Columns ending in `_1` and `_0` denote levels. As a separate check, piping one raster into `blocks --check` writes **binary** level 0 then level 1 streams. We decoded both independently with Python zlib at 6 and 26 seconds.

**Keep exact input checks separate from playback.** All nine input CRCs matched both the desktop stills and the [earlier detail 2 renders](data/field-poses.csv) marked `final2`. An initial check against the live sender found a two-byte size difference at 6 s. The still uses exactly 6 s. A 60 Hz clock stepping by 16,666,667 ns reaches 6 s plus 120 ns at step 360. Matching a rounded time doesn't establish identical pixels. We kept the two [unmarked full-density traces](field-density.md) as a size check only. Both agreed at each nominal slot (`nearby_live_bytes`), within 1–20 bytes of the still.

## Decision after the Mac comparison

Keep `--stored-blocks` for diagnostics. The [Mac comparison](rex-stored.md) found a saving at the bright approach and a larger penalty during the rest of the flight. The extra work in Rex outweighed the saving in Hubble. Both tests used timers, so we have a [simulated click](#try-the-rust-comparison) for the stored transfer and no live key-to-dismissal time.
