# Why does the Rex Mac app use more CPU with Rust?

**The Mac app spends about nine extra points of a core decompressing images.** With the original LuaJIT saver, the zlib decoder accounted for about 4.6% of one core. With Rust it took 13.3% for raw shared RGB and 13.8% for compressed shared RGB. The app's main thread did less work with Rust, offsetting some of that increase.

Moving compression into Hubble [saves CPU on the Rex server](rex-complete.md). Either way the viewer has a compressed stream to decode. “Raw” describes what Hubble puts in shared memory for the local server. The [server profile](rex-server-profile.md) shows where Rex compresses those raw images for a viewer.

## Where the app spent its time

We profiled just the Mac app. The table covers the same 29 seconds of each flight, from second 1 up to 30. Each running sample represents 1 ms. Divide its weight by elapsed time to estimate CPU, with 100% meaning one core.

| Mac app | Original LuaJIT | Rust, raw | Rust, compressed |
| --- | ---: | ---: | ---: |
| Running samples | 9,685 | 10,889 | 11,068 |
| Samples inside the zlib decoder | 1,335 | 3,856 | 4,012 |
| Decoder share of samples | 13.8% | 35.4% | 36.2% |
| **Decoder CPU** | **4.60%** | **13.30%** | **13.83%** |
| Entire terminal thread, including decoder | 6.31% | 15.98% | 16.69% |
| Main thread | 17.73% | 12.83% | 13.73% |
| All threads, sampled | 33.40% | 37.55% | 38.17% |
| All threads, process counter | 33.90% | 39.62% | 40.51% |
| All threads, earlier unprofiled runs | 30.31% | 38.43% | 39.93% |

Every decoder sample ran on the thread labeled `com.superlogical.rex.terminal-v1`. For compressed Rust, this thread added 3,010 samples over LuaJIT. **2,677 of those, or 89%, came from the decoder.** The main thread had 1,159 fewer samples. The net change across all threads was 1,383 samples. Comparing only the two Rust flights, the decoder difference was just 156 samples. These are single runs in one order.

**The profile locates work.** Use the [six unprofiled flights](rex-complete.md) to estimate costs. The app's process counter put compressed Rust 6.60 percentage points above LuaJIT during profiling and 9.62 points above in the corresponding unprofiled intervals. The app used 3.59 more points during the profiled LuaJIT trial than in the earlier pair. The sampled totals also fell short of the process counters by 0.51–2.34 points. The observations can't tell us exactly how much a change to the decoder would save.

### What about drawing and copying?

The visible system functions give us three checks. Count a sample at most once per row. Rows can overlap.

| App samples, seconds 1–30 | LuaJIT | Rust, raw | Rust, compressed |
| --- | ---: | ---: | ---: |
| Inside a Metal texture region replacement | 819 | 477 | 454 |
| Executing vImage code | 701 | 267 | 247 |
| Executing `_platform_memmove` | 287 | 238 | 255 |

With LuaJIT, 688 vImage samples were in an RGBA premultiplication routine. With compressed Rust, all 247 were in an RGB conversion routine. All three counts were lower with Rust. Other copies and rendering work may be inlined or lack symbols. This measures CPU in the app and says nothing about GPU time, the compositor or the physical display.

### Why app CPU can fall as the image gets larger

With compressed Rust, the zlib estimate rose from **13.21%** of a core during seconds 1–10 to **15.77%** at 25–28. Main-thread CPU fell from 15.47% to 9.33%. The app's process counter fell from 41.68% to 37.36%. The raw path showed the same directions. This helps explain a [separate pair of marked flights](rex-transfers.md#does-a-larger-payload-mean-more-work-in-the-mac-app) where the compressed payload more than doubled while app CPU fell.

## Why lower average CPU can still mean a pause

LuaJIT usually moves crops over images already in the terminal. Around second 11 it replaces several large layers. Rust sends a complete 759 × 444 image for nearly every camera position, even while a galaxy fills the screen.

During seconds 11–13, **five 50 ms intervals contained 66 of LuaJIT's 77 decoder samples.** In 27 of the 40 intervals we saw no decoder sample. Both Rust transfers had decoder samples in every interval. They did more total decoding in those two seconds, with smaller peaks.

| Decoder samples in [50 ms intervals](data/rex-app-bursts.csv) | LuaJIT | Rust, raw | Rust, compressed |
| --- | ---: | ---: | ---: |
| Total over two seconds | 77 | 277 | 265 |
| Most in one interval | 15 | 9 | 9 |
| Intervals with at least one sample | 13 | 40 | 40 |

The five busiest LuaJIT intervals started at 11.10, 11.30, 11.50, 11.70 and 12.95 seconds. That pattern matches the [five large uploads and window holds](lua-uploads.md#the-sender-kept-moving) in a different run. A burst of decoding is a plausible contributor. We can't time a particular pause from these separate recordings. The profile collected no window observations.

## How we identified the decoder

The installed app had no useful function names for the busiest code. We used the arm64 function boundaries in `LC_FUNCTION_STARTS` and checked the results two ways.

1. Group samples by instruction address relative to the app's load address. The busiest routine ran inside the same two callers for every matching innermost sample. The anonymous function identifiers in the Xcode export gave the same counts as the address ranges.
2. Check what **those routines** refer to. The innermost routine directly referenced six distinct DEFLATE diagnostics, including ones for Huffman state, code validity and distance. Its caller referenced DEFLATE block and code-length diagnostics. The outer routine referenced six zlib diagnostics covering the header, dictionary, checksum and input. The references and call order agree with the published Wuffs [Huffman decoder](https://github.com/google/wuffs/blob/a14745aa458fd2b2785034efa04eab3c7b5b91e0/std/deflate/decode_huffman_fast64.wuffs), [DEFLATE decoder](https://github.com/google/wuffs/blob/a14745aa458fd2b2785034efa04eab3c7b5b91e0/std/deflate/decode_deflate.wuffs) and [zlib wrapper](https://github.com/google/wuffs/blob/a14745aa458fd2b2785034efa04eab3c7b5b91e0/std/zlib/decode_zlib.wuffs). This identifies the work with high confidence. It doesn't identify the exact library revision Rex shipped. The strings identify code paths. They don't indicate that decoding failed.

The outer routine is the boundary for `zlib`. Of the 4,012 compressed Rust samples there, 3,927 included the DEFLATE routine and 3,735 ended in the Huffman routine. The 4,012 samples are 36.2% of sampled app CPU, or 13.83% of one core. We counted all work under this decoder. The trace has no per-image label.

## Can we avoid the busiest routine?

A [standalone test with stored blocks](stored-blocks.md) cut decoding from 1.513 ms to 0.033 ms per frame with identical output. In [four further flights](rex-stored.md) with one viewer, the Mac app used 49.48% of a core with stored blocks and 39.83% at level 1. Total CPU rose 7.3%. Those process counters don't show which routines handled the larger transfers.

## How to repeat the profile

Use the [three field commands](rex-complete.md#repeat-the-comparison), in the order `shm`, original LuaJIT, `shm-zlib`. Keep one visible Mac client on AC power and one 108 × 31 pane at 2916 × 1705. Check the actual pane size after any sidebar change. On 22 December 2026 we used the same Apple M4 Max, 120 Hz display, macOS 27.2.1, Rex Mac app `1.0.2-snapshot.2489`, server `1.1.0-snapshot.3642` and Hubble builds as the six flights.

Start Xcode Time Profiler from a separate terminal. Verify that the PID belongs to the intended app. Keep the trace private. It can contain process paths, unrelated work and other local details.

```fish
set lab (mktemp -d)
set app (pgrep -x Rex)
if test (count $app) = 1; and test (ps -p "$app" -o comm= | string trim) = /Applications/Rex.app/Contents/MacOS/Rex
    printf '%s\n' '{"Points of Interest":{"excludeOSLogs":true},"Time Profiler":{"recordWaitingThreads":false,"recordKernelStacks":false,"highFrequencySampling":false,"contextSwitchSampling":false}}' > "$lab/options.json"
    xcrun xctrace record --no-prompt --template 'Time Profiler' --attach "$app" --time-limit 107s --recording-options "$lab/options.json" --output "$lab/app.trace"
    and xcrun xctrace export --input "$lab/app.trace" --xpath '/trace-toc/run[@number="1"]/data/table[@schema="time-profile"]' --output "$lab/samples.xml"
end
```

We started the first warm-up about four seconds after invoking the recorder. Give each program a three-second warm-up and start a fresh process for 30.3 seconds. Use a key to dismiss each one. We timed each launch from immediately before spawning the child. Each input used `seed=3`, no pose marker and the same settings as the [unprofiled flights](rex-complete.md). Only the two Rust modes hold the [scene and camera](field-density.md) fixed.

We used Xcode 27.3, checked the loaded arm64 image UUID against the installed app and verified the PID and process start time throughout. We bracketed wall clock readings with `CLOCK_MONOTONIC_RAW` before and after each run. The wall-to-monotonic offset changed by less than 0.014 ms. Subtract its median from the trace's start date, then add each sample time in seconds to put it on the same clock as the launches. Use only rows for that app in the Running state. Each carried 1 ms of weight.

The [data](data/rex-app-profile.csv) use half-open intervals. `sampled` covers the actual first and last process readings. `interior` covers second 1 up to 30. Other rows are subsets. For each process, interpolate cumulative user plus kernel time between 100 ms readings at each boundary. `prior_app_pct` averages the same launch-relative interval in the two earlier unprofiled runs. Those had a window observer. This profile had none. The [published CPU intervals](data/rex-complete-cpu.csv) start 7–20 ms after launch, so they give a close approximation.

- `terminal`, `main`, `data_producer`, `nio` and `other_thread` partition the samples by Xcode thread label. `nio` combines labels starting with `NIO-ELT-`.
- `zlib` and `deflate` include any stack with that routine. `zlib_terminal` and `zlib_main` restrict the first count to a single thread. `texture_replace` includes stacks passing through `IOGPUMetalTexture`'s `replaceRegion:mipmapLevel:withBytes:bytesPerRow:`.
- Columns ending in `_self` use the innermost frame only. `rex_self` includes all code in the app image, including the decoder. `unknown_self` covers missing stacks or image information. Keep these samples in the denominator.
- [Decoder bursts](data/rex-app-bursts.csv) use 40 successive 50 ms intervals from 11,000 ms since launch, one count per stack containing the outer zlib routine. The columns sum to the three `uploads` rows' `zlib` counts.

One setup check found an 88-column pane and stopped before playback. An earlier recording stopped after raw Rust when we required every upload to be placed on dismissal. [Hubble checks for input between these steps](https://github.com/kevinswiber/hubble.rex/blob/18fcc0c210291dd2c92f4a0799b82d569a611dc3/rust/terminal/src/bin/hubble-hd/present.rs#L244-L255). The partial recording did not finish saving. We excluded it, checked the corrected rule against its counters and ran one complete series. Both Rust trials in that series sent 60.00 fresh images/s with no late sender intervals, unplaced uploads or resizes.
