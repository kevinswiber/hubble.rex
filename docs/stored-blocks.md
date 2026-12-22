# Can we skip compression without changing a pixel?

**Yes in the codec. We still need to measure delivery.** On nine images the reference decoder took 0.033 ms per frame with stored blocks, down from 1.513 ms. Every pixel matched. At the same 60 Hz, the [full flights](rex-complete.csv) imply **2.67 times as much data** going into Rex. Keep this as a local experiment. Hubble still uses level 1 for `format=shm-zlib`.

## Why wrap uncompressed pixels in zlib?

When Hubble shares plain RGB, the [Rex server spends time compressing it](rex-server-profile.md). When Hubble compresses it first, [the Mac viewer still spends about 14% of a CPU core decoding it](rex-app-profile.md). Of 4,012 running samples under the decoder, 3,735 ended in its Huffman routine.

A zlib stream can contain [stored DEFLATE blocks](https://github.com/google/wuffs/blob/a14745aa458fd2b2785034efa04eab3c7b5b91e0/std/deflate/decode_deflate.wuffs). They carry the bytes directly and skip Huffman coding. Use the same [Kitty compression flag](https://sw.kovidgoyal.net/kitty/graphics-protocol/#compression) as `shm-zlib`. If the server forwards that stream intact, both ends can skip most of the codec work. If it compresses the pixels again or spends the savings on extra copies, the advantage could disappear.

## Same image in, same image out

These are **thread CPU times from a standalone program** on an M4 Max on AC power. Each entry is the mean of nine [per-image medians](stored-blocks.csv). The decoder here is a public Wuffs build. We don't know the exact version or build settings inside Rex.

| 759 × 444 RGB | Level 1 | Level 0, stored |
| --- | ---: | ---: |
| Encode with libdeflate | 3.194 ms | 0.026 ms |
| Decode with Wuffs | 1.513 ms | 0.033 ms |
| Mean bytes, nine positions | 474,165 | 1,011,074 |
| Bytes at 6 s | 284,432 | 1,011,074 |
| Bytes at 26 s | 697,638 | 1,011,074 |

**Use the full flight for the byte estimate.** The nine positions include several close-ups. They overstate the mean level 1 size by 25%. The two unmarked 45-second `shm-zlib` runs put 2,045,278,590 bytes in shared memory over 5,398 uploads, or 378,896 bytes each. Level 0 took exactly 1,010,988 RGB bytes plus 86 bytes of framing on every image. At 60 uploads/s that works out to **22.73 vs 60.66 MB/s**. Both rates describe the handoff to the local server. They exclude page rounding and terminal commands and say nothing about actual network traffic.

**Rex accepted both stored images.** A private Rex server (`1.1.0-snapshot.3642`) answered a compressed one-pixel query. We sent a raw control, a level 1 control and the stored images at 6 and 26 seconds. For each, we used shared memory, set `S` to the payload length, checked the upload reply and release of the shared object, then checked the placement reply. All returned `OK`. No viewer was attached. This verifies acceptance through placement only.

## Repeat the codec check

1. Run the [desktop stills test](rex-profile.md#repeat-the-desktop-scale-comparison) from the repository root. Keep its `$frames` directory. Use the nine 759-wide files in [camera order](field-desktop.csv). They use the seed 3 field with detail 2, no marker and fully prepared textures.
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

**Keep exact input checks separate from playback.** All nine input CRCs matched both the desktop stills and the [earlier detail 2 renders](field-poses.csv) marked `final2`. An initial check against the live sender found a two-byte size difference at 6 s. The still uses exactly 6 s. A 60 Hz clock stepping by 16,666,667 ns reaches 6 s plus 120 ns at step 360. Matching a rounded time doesn't establish identical pixels. We kept the two [unmarked full-density traces](field-density.md) as a size check only. Both agreed at each nominal slot (`nearby_live_bytes`), within 1–20 bytes of the still.

## Decision for the next Mac comparison

Keep one viewer, the same 60 Hz field and the same image dimensions. Vary only the compression level for shared RGB. Check decoded pixels first. Then compare total CPU across all three processes, peak CPU during the approach, fresh images, window gaps and time to dismiss. Keep level 1 if extra delivery work erases the saving or hurts motion. Even a local win needs a separate remote test before considering automatic selection.
