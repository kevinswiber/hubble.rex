# Why does Rex use more CPU with the Rust field?

**Rex compresses the images on their way to the viewer.** With the Mac app watching, the Rex server spent about **41% of one core** in its zlib compressor alone. That accounts for 12,001 of 14,320 running samples over 29 seconds. The same function appeared in zero of 1,108 samples over 15 seconds of the original LuaJIT flight.

The [original saver](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L3295-L3336) usually moves a crop over layers already in the terminal. It sends replacement layers inline, normally compressed. The [Rust field](rust-field.md) samples the sky at fractional coordinates for smoother motion and hands Rex a new 759 × 444 RGB image almost 60 times a second. Shared memory keeps those 60.7 MB/s off the PTY. [Rex still compresses shared images for clients](https://www.superlogical.com/rex/changelog#server-1.0.0), even with the viewer on the same Mac.

**We tested a change based on this profile.** In [five matched Mac flights](rex-transfers.md), sending compressed RGB through shared memory brought server CPU down from 49.0% to 17.2% of a core. Hubble took on much of that work. The net saving across Hubble and Rex was 7.0% at the same scale and frame rate.

The [longer comparison with LuaJIT](rex-complete.md) reproduced the server saving. It also put the remaining Mac app difference at about ten points of a core. A [separate check of the LuaJIT uploads](lua-uploads.md) found short bursts of server activity near eleven seconds without any compressor samples in that interval.

## What the profiler saw

One server-only Xcode Time Profiler recording covered both programs in the same foreground pane. Each running sample had a weight of 1 ms. Server and app CPU below come from separate process counters. The last column divides the compressor's sample weight by the length of the interval. All percentages of CPU use one core as 100%.

| Flight and seconds since launch | Server CPU | App CPU | Compressor samples / server samples | Compressor CPU, estimated |
| --- | ---: | ---: | ---: | ---: |
| LuaJIT, 1–16 | 8.25% | 32.20% | 0 / 1,108 | 0% observed |
| Rust, 1–30 | 49.74% | 38.89% | 12,001 / 14,320 | 41.38% |
| Rust, opening, 1–10 | 45.65% | 39.61% | 3,393 / 4,108 | 37.70% |
| Rust, preparing galaxies, 18–19 | 43.53% | 40.75% | 357 / 435 | 35.70% |
| Rust, bright approach, 25–28 | 69.84% | 36.81% | 1,789 / 2,072 | 59.63% |

Every compressor sample included `finishCompressedRewriteLocked` above `parzlib.(*Encoder).compress` on the server stack. Of those 12,001 samples, 11,667 included Go's `compress/flate` and 334 included the Adler-32 checksum routine. The innermost frame alone was `compress/flate.(*fastEncL6).encode` in 7,984 samples. The function name doesn't establish a user-configurable compression level. Base64 appeared in 771 of the 14,320 samples. Counts at different depths can overlap.

**The Mac app decodes the images.** In the [four longer runs](rex-engines.md#where-the-cpu-went) the server accounted for 84% of the extra Rex CPU. The app added 7.9 percentage points. A [later app profile](rex-app-profile.md) found the biggest increase on the terminal thread in the zlib decoder. During the bright approach the decoder used more CPU while the main thread used less.

## Two checks on the explanation

**Without a viewer, the server difference nearly disappeared.** We repeated the [same four 45-second commands and warm-ups](rex-engines.md#reproduce-the-comparison) in one pane on a private server with empty configuration, a separate Unix socket, no app and the same Rex executable. Server idle CPU was 0.10% there and 2.8% in the foreground comparison. Neither set subtracts idle.

| Setup | LuaJIT server CPU | Rust server CPU | Difference in points |
| --- | ---: | ---: | ---: |
| [Private server, no viewer](data/rex-unattached.csv) | 7.40% | 10.32% | +2.92 |
| [Normal server, one Mac viewer](data/rex-engines.csv) | 9.45% | 50.30% | +40.85 |

At second 26 the server averaged [5.36% without a viewer](data/rex-unattached-cpu.csv) and [80.71% with one](data/rex-engines-cpu.csv). Both private Rust runs still sent at least 59.93 fresh frames/s. The Rust saver itself averaged 46.22% without the viewer and 26.84% with it. The setups also differ in configuration, scheduling and other background work. Subtracting two server readings would give a poor estimate of the cost of a specific function.

**Busier streams also used more CPU.** We matched [prior Mac socket samples](data/rex-stream-windows.csv) to [the closest process counters](data/rex-stream-cpu.csv) at both ends of each interval. The largest timing mismatch was 54 ms. Across 23 one-second intervals per fixed pass, Pearson correlations between MB/s and server CPU were 0.90, 0.92 and 0.92 for shared RGB, PNG and shared RGB. For app CPU they were 0.79, 0.78 and 0.71. These are descriptive. Scene content changes both variables, neighboring seconds are related, and [taking those readings sometimes disrupted playback](rex-traffic.md#a-measurement-that-can-introduce-jitter).

## Reproduce and interpret the profile

Use the [same Mac, builds, viewport and commands](rex-engines.md#reproduce-the-comparison). On 21 December 2026 we used Xcode 27.3 and Rex server `1.1.0-snapshot.3642`. We verified the PID, process start time and executable before and after. In a separate terminal, start the recorder against the intended server. Keep traces private. Instruments can include process paths, environment and unrelated server work.

```fish
set lab (mktemp -d)
set pid (rex --autostart=false api call server.status | python3 -c 'import json,sys; print(json.load(sys.stdin)["pid"])')
printf '%s\n' '{"Points of Interest":{"excludeOSLogs":true},"Time Profiler":{"recordWaitingThreads":false,"recordKernelStacks":false,"highFrequencySampling":false,"contextSwitchSampling":false}}' > "$lab/options.json"
xcrun xctrace record --no-prompt --template 'Time Profiler' --attach "$pid" --time-limit 57s --recording-options "$lab/options.json" --output "$lab/server.trace"
xcrun xctrace export --input "$lab/server.trace" --xpath '/trace-toc/run[@number="1"]/data/table[@schema="time-profile"]' --output "$lab/samples.xml"
```

Start LuaJIT about four seconds after invoking the recorder. Dismiss it after 17 seconds, then run Rust for 31 seconds. We recorded process CPU about every 100 ms and aligned the launches to the trace start time using the wall clock and `CLOCK_MONOTONIC_RAW`. Their offset changed by less than 0.05 ms. Rust reported 1,862 uploads, 60.00 fresh images/s and no resizes. Use the longer unprofiled runs to compare savers. This single recording used unequal durations and a fixed order.

The [profile CSV](data/rex-server-profile.csv) uses half-open intervals. `sampled` uses the actual first and last process readings. `interior` omits the first and last nominal seconds. Other rows show subsets, including individual seconds. Interpolate cumulative process CPU at each boundary. Count a stack only once per named function or package. Columns ending in `_self` count only the innermost frame. The Rust interval gave 15.152 s of sampled server time against 15.271 s on the process clock. LuaJIT gave 1.231 s against 1.372 s. Short events can be missed.

**Verify symbols before trusting the call tree.** The stripped universal executable gave misleading nearest-symbol names. We matched the arm64 image UUID, subtracted its load address and used the Go function table from that slice. On this externally linked build the Go text starts after the start of the Mach-O text section. Three exported functions (`_cgo_topofstack`, `_cgo_panic` and `crosscall2`) gave the same offset. With that adjustment `go tool addr2line` agreed on all 1,783 distinct Go addresses in the trace. We left native Rex frames outside the Go table unclassified.
