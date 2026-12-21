# Where does the time go in Rex?

**Measure the server as well as the saver.** With the preferred Filtered settings, switching from PNG to zlib made the Rust program more expensive but cut the combined CPU used by Hubble and a local Rex server. The PNG path still sent fewer bytes. This finding changed [where we chose to optimize](rendering-plan.md).

These [measurements](rex-measurements.csv) are local diagnostics on an M4 Max, macOS 27.2.1, Rust 1.100.0, Rex server 1.1.0-snapshot.3518 and Mac app 1.0.2-snapshot.2468. Each trial ran once in the order shown within each group. We used a release build, normal speed, seed 3, a 24.3-second run and no upload limit. CPU includes user and kernel work, with 100% equal to one core. The figures exclude the window compositor and GPU. We did not measure power or network traffic.

## Mac app in the foreground

The app selected a temporary one-pane session on a 120 Hz display. The pane reported 108 × 31 cells of 27 × 55 pixels, or 2916 × 1705. The server and app also had other sessions attached. During a three-second idle sample the server used 2.2% and the app 5.9%. The table shows total process use without subtracting idle. Each row uses the same pane.

| Setting | Saver CPU | Server CPU | App CPU | Updates/s sent | Image MB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Filtered 60 · 0.375 · PNG | 42.6% | 64.1% | 38.6% | 59.8 | 25.72 |
| Dense 60 · 0.5 · zlib | 22.1% | 14.1% | 29.9% | 59.5 | 11.24 |
| Filtered 30 · 0.375 · PNG | 29.8% | 41.0% | 31.8% | 29.9 | 12.86 |

At 60 Hz the two modes sent similar numbers of updates, yet the difference in server CPU alone was half a core. During seconds 10–19, Filtered 60 used 51.7% in the saver, 74.2% in the server and 41.9% in the app. Halving the requested rate reduced work in all three processes over the full flight.

### Did the view change?

A window observer started 11.43 seconds into the first run after an initialization failure. Compare only seconds 14–24, which include the end of the close approach and the fade. The observer ran alongside the three processes for that interval and can affect scheduling.

| Setting | Window changes | Changes/s | p95 gap | Longest gap |
| --- | ---: | ---: | ---: | ---: |
| Filtered 60 | 600 | 60.0 | 25.2 ms | 35.0 ms |
| Dense 60 | 569 | 56.9 | 43.6 ms | 53.5 ms |
| Filtered 30 | 300 | 30.0 | 42.3 ms | 50.6 ms |

We sampled only the named Rex window with ScreenCaptureKit, at up to 120 Hz, with the pointer excluded. We reduced each complete frame to 384 × 240 and compared the green channel across the middle 21,480 samples (columns 128–306 and rows 60–179). Count a change if at least 20 samples differ from the preceding complete frame. Use the [window server's display timestamp](https://developer.apple.com/documentation/screencapturekit/scstreamframeinfo/displaytime) to time those changes. We kept counts and timestamps only.

Counting every window update would overstate the motion. In this interval there were roughly 81 complete window events per second for Filtered 60. Only 60 per second changed the sampled image. Reducing the threshold to one sample left all three rates unchanged at the precision shown. A changed region cannot establish which pose was visible or when a physical display refreshed. Other UI changes inside that region could count too.

## Isolate the host

A private server with an empty configuration, no attached viewers and a directly launched terminal program removes the app from the comparison. Its idle CPU was about 0.1%. The first group used the original 2560 × 1440 benchmark pane. The second matched the real Mac pane and changed only the lossless encoding.

| Pane | Setting | Saver CPU | Server CPU | Updates/s sent | Image MB/s |
| --- | --- | ---: | ---: | ---: | ---: |
| 2560 × 1440 | Filtered 60 · 0.375 · PNG | 41.6% | 59.1% | 59.8 | 25.45 |
| 2560 × 1440 | Dense 60 · 0.5 · zlib | 25.4% | 12.6% | 59.6 | 11.11 |
| 2560 × 1440 | Filtered 30 · 0.375 · PNG | 30.8% | 42.7% | 29.9 | 12.72 |
| 2916 × 1705 | Filtered 60 · 0.375 · zlib | 54.7% | 26.9% | 59.8 | 32.46 |
| 2916 × 1705 | Filtered 60 · 0.375 · PNG | 42.2% | 59.3% | 59.8 | 25.73 |

The last two runs cost about 82% and 101% of a core across the saver and server. A smaller upload can cost more to consume. This comparison does not identify the server routine responsible or measure the app's zlib cost. We kept the visual reference and launcher unchanged.

## Collect another trace

Build the [standalone flight](rust-flight.md#try-it) and run it in a Kitty graphics terminal on macOS or Linux. Use a fresh filename. Wait for a full approach and press a key. Run the reader from the repo root.

```fish
set trace (mktemp)
rust/target/release/hubble-hd mode=filtered format=png scale=0.375 fps=60 seed=3 --trace 2>$trace
python3 tests/flight_profile.py $trace --window 10 19
```

The saver keeps the first 3,600 ticks in memory, then writes a CSV to standard error on exit. It rejects an interactive error stream and simultaneous `--stats`. The [reader](../tests/flight_profile.py) takes differences between the first and last samples in each interval. It uses the first tick as a baseline, ignores ticks without a new batch when computing gaps and reports the measured duration. A paste, key or click can end the run early. Check duration and dimensions before comparing runs.

- **Time.** `elapsed_us` starts at the animation clock after the probes. Each row ends after presentation or an interrupted transfer. All other time columns are cumulative. The `_cpu_us` fields use thread clocks for painting, encoding and sending image data. `process_cpu_us` covers the saver process. Elapsed times include waits and can overlap.
- **Attribution.** Painting and encoding are counted when the transfer starts. A delayed image can move one job across a time boundary. A discarded job may never reach these counters. Writing includes transfer flushes and input checks, excluding crop placement. Process CPU also includes initialization, scheduling, placements and any other work outside the three stages.
- **Delivery.** `batches` counts completed updates. `skies` and `spirals` count newly placed samples of each layer. `upload_bytes` counts image commands including framing, even for partial transfers. This differs from the earlier [whole PTY byte rate](rendering-decisions.md#read-the-measurements). The reader reports decimal MB/s.
- **Other processes.** On this Mac we took cumulative CPU and resident memory samples about every 100 ms via `proc_pid_rusage`, checking process identities throughout. We converted CPU with the Mach timebase and checked against a process clock. For the published CSV, `server_pct` and `app_pct` are sampled rates. Their RSS columns are sampled maxima, and `peak_mib` uses the saver's exit usage. A server can retain memory between trials. Blank cells mean unmeasured. `wake_ms` includes the controller's key command, trace output and exit detection.

To validate the counters against an independent reader, use a short pseudo-terminal check. It compares trace totals with received transfers and placements. The slow case also exercises dismissal during an upload.

```fish
python3 tests/terminal.py --rust --check-trace --check-motion --seconds 2 --pane 128x36x8x16 mode=filtered scale=0.375 format=png
python3 tests/terminal.py --rust --check-trace --seconds 2 --pane 320x80x8x18 --read-mbps 16 mode=filtered scale=0.375 format=png
```
