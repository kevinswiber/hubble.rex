# What reaches the Rex viewer?

**For the fixed pass on the Mac, keep Filtered, 0.375 scale, 60 Hz and `format=auto`.** Hubble sent the same 1,454 poses in each trial with the Mac app attached. We measured 17.8% less combined Hubble and Rex CPU with shared RGB than with inline PNG. Full-color PNG reduced the bytes reaching the app by 5.1% overall and 21.3% in the busiest second.

**For a phone that stalls, try the full field at 30 Hz with `format=png8`.** The viewer found [0.25 scale](#one-minute-on-an-iphone) a little sharper. At [0.21875](#thirty-seconds-on-the-iphone) motion stayed smooth through the busiest part of a 30-second iPhone flight. Keep the [revised palette](#keeping-color-in-bright-galaxies) for more shading in bright galaxies.

## From the saver to the Mac app

| Trial | Hubble to Rex | Hubble CPU | Server CPU | App CPU | Total CPU | Rex to app | Busiest second |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | Shared RGB | 23.3% | 47.2% | 37.3% | 107.7% | 400.37 MB | 43.26 MB/s |
| 2 | Inline PNG | 37.5% | 57.3% | 36.0% | 130.8% | 379.93 MB | 34.26 MB/s |
| 3 | Shared RGB | 23.3% | 47.2% | 36.9% | 107.4% | 400.37 MB | 43.82 MB/s |

**The byte counts cover the test pane. CPU covers whole processes.** Rex's idle watcher had started savers in other sessions before this pane existed. We cannot tell how many were still active. Server and app CPU include any work for them. The Mac app owned the test pane, and the window was visible at every check. Rex logged no Tailscale requests during these trials. The macOS screensaver started after the comparison ended. Keep the separate manual iPad observation out of this sample.

Each shared run handed **1,469,976,552 bytes** of raw pixels to the server. Hubble wrote just 127,952 bytes of Kitty image commands. The [Rex server compresses shared images for clients](https://www.superlogical.com/rex/changelog#server-1.0.0). Its stream to the local Mac app contained 400,369,380 bytes in trial 1 and 400,369,403 in trial 3. With inline PNG the two counters were much closer, 379,755,278 bytes of image commands and 379,931,597 bytes on the client stream. These are separate measurements. Adding them together would double count the same flight.

![Traffic to the Mac app peaks between seconds 16 and 17 at 43.54 MB/s for shared RGB and 34.26 MB/s for PNG. Shared RGB sends less during the sparse sections.](rex-stream.svg)

The scene changes the trade-off. Between seconds 10 and 19 the stream averaged 28.80 MB/s with shared RGB and 25.01 MB/s with PNG. At seconds 19–20, after the disk faded, shared RGB used **5.83 MB/s** and PNG **7.37 MB/s**. A single average hides both the peak and the reversal. The 43.54 MB/s peak is the mean of two one-second samples on a Unix socket. It cannot establish a bandwidth requirement for an iPad.

## Does Rex refuse these PNGs?

**Rex acknowledged all 27 uploads and all 27 placements.** We replayed the [saved field images](data/rex-png-acks.csv) with replies enabled on a private Rex server `1.1.0-snapshot.3642`. Each row below covers nine different camera positions. Sizes exclude Base64 and Kitty framing.

| Image | Raster | PNG bytes, smallest to largest |
| --- | ---: | ---: |
| Phone, PNG8 at 0.21875 | 260 × 441 | 52,876–78,295 |
| Phone, PNG8 at 0.25 | 297 × 505 | 64,479–99,187 |
| Mac, full color at 0.375 | 759 × 444 | 272,346–569,830 |

The [Rex release notes](https://www.superlogical.com/rex/changelog#server-1.0.0) mention oversized PNGs and restrictions on opening files. [Kitty distinguishes image format from transmission medium](https://sw.kovidgoyal.net/kitty/graphics-protocol/#the-transmission-medium). The [inline `png` and `png8` options](../rust/src/png.rs) send the image directly in terminal commands (`t=d,f=100`). There is no file for Rex to open. In the [Mac CPU profile](rex-server-profile.md) Hubble instead sent raw RGB in shared memory (`t=s,f=24`). No PNG went through that path.

We later [passed the same PNGs through shared memory](rex-shared-png8.md#did-the-reader-get-what-we-sent) with `t=s,f=100`. Rex accepted both indexed sizes and the full-color sample. Those replies apply to this server and these sizes. They establish no general upper bound.

To repeat, use the [phone exports](#where-the-phone-images-get-larger) and [desktop exports](rex-profile.md#repeat-the-desktop-scale-comparison). Send one PNG at a time using `a=t,t=d,f=100`, a fresh image ID, chunks of at most 3,072 bytes before Base64 and `q=0` throughout. Require `OK` for that ID, then place the entire image with `a=p,p=1,q=0`, require `OK` for that image and placement, and delete it. The saver normally checks a one-pixel query and suppresses per-frame replies. The test checks the server at these sizes. It doesn't establish a size limit or confirm display on a phone.

## Would switching during the flight help?

**Keep the startup choice for now.** In the [one-second samples](data/rex-stream-windows.csv), PNG used fewer bytes from second 9 up to second 18. Shared RGB used fewer in every other interval. Both shared trials agree on the crossover. The opportunity is concentrated in the four seconds around closest approach.

| Replay of seconds 1–24 | Estimated volume | Peak rate |
| --- | ---: | ---: |
| Always shared RGB | 392.62 MB | 43.54 MB/s |
| Always PNG | 371.11 MB | 34.26 MB/s |
| PNG only from 14 s up to 18 s | 364.47 MB | 34.26 MB/s |
| Choose the smaller transfer every second | 357.70 MB | 34.26 MB/s |

This is a calculation using separate flights. For each `start_s`, average the two shared `client_MB_s` readings, keep the single PNG reading and choose a rate according to the row. Multiply each rate by one nominal second and sum. The replay excludes startup and dismissal and normalizes the slight variations in read times. The full-flight counts above use the actual byte deltas.

With advance knowledge of every interval and free switches, the smallest volume in this replay was **8.9% below fixed shared RGB** and **3.6% below fixed PNG**. Restricting PNG to four seconds matched the lower peak. But CPU was already higher with PNG in the busy section, 153.4% versus 125.6% across all three processes in seconds 10–19. A live switch could cost more or disrupt a frame. If remote measurements show a bandwidth problem at closest approach, test a paced transfer or a lower update rate before adding another controller. Avoid hard-coding timing for one seed and pane.

## One minute on an iPhone

**The viewer reported smoother motion with indexed PNG.** The Mac's Rex Tailscale helper sent **70.9% fewer bytes** with PNG8. Hubble used another 19.26 percentage points of one CPU core, and the viewer noticed coarser shading in bright galaxies. Both observations used the Rust field, seed 3, Filtered at 30 Hz and 0.25 scale. Both started at 1219 × 2205 with one app on built-in Tailscale. Run the [phone commands](rust-field.md#viewing-from-a-phone) with `--stats` to see sender timing.

| Measurement | Automatic, shared RGB | First PNG8 palette |
| --- | ---: | ---: |
| Hubble timer / measured window | 60.003 / 60.998 s | 60.003 / 61.006 s |
| Hubble CPU | 17.98% | 37.24% |
| Batches / new images | 1,799 / 1,799 | 1,799 / 1,797 |
| Size changes | 0 | 2 |
| Longest new-image interval | 44.400 ms | 68.328 ms |
| New-image intervals over 50 ms | 0 | 2, both spanning a resize |
| Local handoff | 809,809,056 raw bytes | 205,889,809 inline bytes |
| Whole helper, outbound bytes | 768,942,307 | 224,075,865 |
| Average / peak outbound Mbit/s | 100.848 / 167.202 | 29.384 / 33.929 |
| Before / after Mbit/s | 0.098 / 0.111 | 0.149 / 0.129 |

The shared run sent 79.9, 96.2, 111.7, 105.6, 112.5 and 109.1 Mbit/s in successive groups of ten samples. PNG8 sent 26.0, 28.6, 30.9, 30.6 and 31.1 Mbit/s in the first five groups. The sixth reading was truncated. Neither run had a late batch or a missed clock slot. The PNG8 run's longest fresh interval ended just 303 ms after startup.

These were single observations in this order. The helper counts include other traffic. The second pane resized twice. Both scripts reported `data_connects=unknown`. A separate check of the Mac log between the matching client-list records found zero successful Tailscale `data.connect` requests in either window. The earlier [burst of requests](rex-profile.md#an-iphone-viewing-the-full-field) was absent here. An open stream can still stall. We cannot separate network delay, buffering, decoding and display time with these counters.

### Same pixels, two PNG encodings

The phone comparison changed both the handoff and the number of colors. To isolate the encoding, we used the same 288 × 521 rasters for full-color PNG and both versions of PNG8. The counts include Base64, Kitty commands and, for PNG8, a palette in each image. Hubble keeps the same colors throughout a flight so that a new galaxy cannot change the palette under a distant star.

| Nine camera times, seed 3 | Kitty upload bytes | Reduction from full color | RMS error per channel | Channels off by more than 8 | RMS error in change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full-color PNG | 3,214,503 | — | 0 | 0% | 0 |
| [First PNG8 palette](data/phone-palette.csv) | 1,023,396 | 68.2% | 4.434 | 6.71% | 4.409 |
| [Updated PNG8 palette](data/phone-palette-refined.csv) | 1,045,776 | 67.5% | 3.384 | 2.98% | 3.643 |

### Keeping color in bright galaxies

**The updated palette reduced color error in bright areas by 46% on five views held back from fitting.** The first palette divided 12 tints into 21 brightness steps and reserved four colors for black and dark grays. At 23.5 seconds some pink clouds turned gray. We kept the 256-color limit and let the actual colors in the field determine how to spend it.

The [offline fit](../rust/terminal/src/bin/hubble-hd/palette.rs) used the first image of each pair at 0, 12.5, 23.5 and 42 seconds. It groups colors by the top six bits of each channel and uses weighted k-means with fixed black and white. The resulting [768 bytes](../rust/terminal/src/bin/hubble-hd/palette.rgb) ship inside the executable. Only PNG8 uses the 512 KiB cache that maps those groups to indices. Fitting never runs during playback.

| Five other views at 6, 10.75, 34, 55 and 59.75 s | First | Updated |
| --- | ---: | ---: |
| Kitty upload bytes | 582,446 | 583,201 |
| RMS error per channel | 4.442 | 3.542 |
| RMS error in change over 1/30 s | 4.378 | 3.702 |
| [Bright pixels](data/phone-highlights.csv) only, RMS error per channel | 10.335 | 5.571 |
| Bright channels off by more than 8 | 36.37% | 11.75% |

The updated palette reduced overall error on each of the five views. Together their uploads grew **0.13%**. Across all nine they grew **2.19%**. The cost varies by scene. At 23.5 s it rose from 115,739 to 133,583 bytes. At 34 s, a view outside the fit, the share of bright channels off by more than eight fell from 36.72% to 12.59%. At 59.75 s it still reached 19.36%. Use full color if the remaining bands are distracting.

To reproduce the scores, subtract the original RGB value from the indexed result in each channel on a 0–255 scale. Take the square root of the mean squared error across channels and pixels. For `rms_change_error` subtract the errors of corresponding channels 1/30 s apart before taking the RMS. For highlights, include all three channels of each pixel with `R + G + B >= 576` in the original. We checked this subset after seeing the whole-frame results. There were 34,381 such pixels across the five views. Pool sums and counts before taking the square root, especially when the bright areas differ in size.

These views share one seed and camera path. They cannot predict every galaxy, perceived smoothness or network throughput. The [iPhone traffic numbers](#one-minute-on-an-iphone) belong to the first palette at `3839961`. Use that revision to regenerate the old comparison.

```fish
cargo test --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd fit_phone_palette -- --ignored
cargo test --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd compare_phone_palette -- --ignored --nocapture
```

The first command checks that the fit reproduces the embedded table. Set `HUBBLE_PALETTE_FILE` to a new file path to save a candidate instead. The second prints the per-frame results. Set `HUBBLE_PROFILE_FRAMES` to an existing empty directory to save the PNGs from the upload commands. The test completes portrait preparation synchronously so both encoders see the same pixels.

## Does SSH change the path?

**Keep built-in Tailscale as a remote test case.** We have no matched result showing that switching to SSH helps. [Rex for iOS 0.1.1](https://www.superlogical.com/rex/changelog#ios-0.1.1) documents compression of terminal output and images on **both** paths. That doesn't guarantee identical handling or latency. [An SSH connection can itself use Tailscale](https://www.superlogical.com/rex/changelog#ios-0.1.0-1971).

| How the viewer reaches Rex | What a measurement on the host tells us |
| --- | --- |
| Rex's built-in Tailscale endpoint | The [Mac helper counter](../tests/rex_traffic.py) covers the entire server's Tailscale process. One or several apps can share it. |
| `ssh://` to the same Mac, including SSH to a tailnet address | The server-side SSH connection can bypass that helper. A quiet helper says little about this flight. Use a separate counter for the actual SSH path. |
| The preloaded browser page on the tailnet | The browser downloads a clip before playback and issues no image requests during it. Its [smooth playback](tablet-motion.md#what-the-viewer-saw) tells us about the pictures and player. It doesn't test Rex's stream. |

**Connection type and network route are separate.** [Rex can join the tailnet as its own device](https://www.superlogical.com/rex/docs/linux/remote-access#built-in-tailscale). Its app list reports `principal.transport=tailscale` for a connection to that listener. Older reports called these “direct Tailscale apps.” We have no evidence that their packets went peer to peer. [Tailscale can connect directly, through a peer relay or through DERP](https://tailscale.com/docs/reference/connection-types). A route seen by the system's Tailscale client can differ from the route taken by Rex's node.

### Check the mobile route during playback

On the test Mac, Rex reported the built-in listener as running. The CLI exposed listener state and client transport but no per-peer path in the server status. Only the local Mac app was attached at this check. The historical mobile routes remain unknown.

1. Identify the exact Rex server in use. For a mobile client using built-in Tailscale, open [Rex Settings → Tailscale → Connection](https://www.superlogical.com/rex/docs/reference/ios-settings) and check that peer. Record the route category only. If the app uses the system VPN instead, the built-in peer list may not describe that path.
2. Check before and after one flight in the same location. A direct route at both endpoints cannot rule out changes during playback. For intermittent symptoms, [Rex Network Diagnostics](https://www.superlogical.com/rex/docs/reference/ios-settings#setting-developer-mode-network-diagnostics) can show path and connection events during a separate repeat. Keep diagnostic logs, addresses and peer identities private. The overlay can perturb timing.
3. Compare like with like. Use the same client, Mac server, pane, seed, scale and recording settings. Prefer an existing local route if available. Changing to SSH also changes the transport and may still use Tailscale. Do not attribute that difference solely to routing. Avoid opening another listener just for this comparison.
4. Separate the [native counter](../tests/ios/README.md), preloaded Rex counter and live image stream. A path change near a live hold is a lead. It cannot explain preloaded counter drift on its own.

**One iPad and one iPhone can watch the same pane.** Hubble draws once. The server can have a different amount of work for each stream. The [app and size records](rendering-decisions.md#inspect-one-shared-pane) can't establish that both devices are watching or which one is behind. Never divide total bytes by connected apps to estimate a per-viewer rate. On 22 December the viewer confirmed the iPad alone was connected at one check. Rex reported one active iOS app using built-in Tailscale and a local Mac app. That identifies the viewer for that check only.

To compare connections, hold the receiving device, orientation, pane pixels, seed, rate and image format fixed. Swap the order on a second pair. Record motion, any restart or freeze, and how long the picture keeps moving after the sender stops. Check other viewers before and after. If [iOS Network Diagnostics](https://www.superlogical.com/rex/docs/reference/ios-settings#setting-developer-mode-network-diagnostics) is already on, record any path change separately. Leave missing route and display observations unknown. Keep device names, addresses and logs private.

The [three-pass comparison](tablet-motion.md#can-rex-play-the-same-frames-from-memory) works with several viewers. Use its aggregate `--observe` mode only on the Mac's built-in Tailscale path. For SSH, omit that flag and compare the same pictures visually.

## Measure a remote flight

To [compare the two PNG8 handoffs](rex-shared-png8.md#next-viewer-check) in one pane, use `python3 tests/phone_handoff.py`. This pairs sender checksums with whole-helper traffic. The [two iPad pairs](rex-shared-png8.md#what-the-ipad-viewer-saw) sent 101.2–102.5 MB inline and 99.7 MB shared per flight. The same ten-sample traffic averages accompanied both smooth and jittery shared playback. Add `--check` to count apps connected over built-in Tailscale without flying. Use `--visual` to compare playback with any number of apps and skip traffic measurement. The single-flight commands below cover other formats, longer observations after exit and aggregate traffic with several connected apps.

To [measure the effect of scale](tablet-motion.md#compare-the-two-scales-in-rex), run `python3 tests/phone_handoff.py --scales --reverse`. This holds the transfer at inline PNG8, runs 0.25 before 0.21875 and checks that both flights sent the same sequence of camera positions before comparing whole-helper bytes. The picture dimensions change, so matching pixels would be unexpected.

The viewer liked the motion in the [iPad viewing test](rex-profile.md#a-remote-ipad-and-a-local-viewer) with a shared handoff on the Mac. To measure traffic when using the Mac server's **built-in Tailscale**, run the optional [diagnostic](../tests/rex_traffic.py) from the repository root in the pane the remote app is showing. Use a [release build](rust-flight.md#try-it) with the `seconds` option, Python 3, the Rex CLI and macOS `nettop`. Keep other remote panes quiet.

```fish
python3 tests/rex_traffic.py --check
python3 tests/rex_traffic.py
python3 tests/rex_traffic.py format=png
python3 tests/rex_traffic.py
```

Run the commands one at a time. The first only checks the counters. Look for one app on built-in Tailscale and little idle traffic. The next three use `scene=pass mode=filtered scale=0.375 fps=60 seconds=24.3 --stats`, with PNG between two automatic trials. Hubble runs directly on the terminal and stops on its own. A key can still end it early. Allow up to two more seconds for the last traffic samples.

For a [phone viewing the full field](rex-profile.md#an-iphone-viewing-the-full-field), start at 30 Hz. Use an unmetered link. Keep the phone in the same orientation and leave the pane visible. Keep these results separate from the shorter pass above.

```fish
python3 tests/rex_traffic.py --observe --check
python3 tests/rex_traffic.py --observe scene=field seed=3 fps=30 scale=0.25 seconds=60
python3 tests/rex_traffic.py --observe scene=field seed=3 fps=30 scale=0.25 format=png8 seconds=60
```

`--observe` adds two checks for the pauses reported on the phone. Both run on the Mac and produce their output after the last sample.

- **Did Rex see a new stream request?** `data_connects` counts successful Tailscale `data.connect` requests across the server. `max_per_node_block` gives the largest count from one device name for one block. Normal pane changes can request streams too. Neither value proves a stream failure or confirms a presented frame. A viewer can pause with both values at zero.
- **Did traffic change over time?** `out_mbps_per_10_samples` reports the outbound rate over each full group of ten intervals, in order. Each uses the actual elapsed time. The flight total includes the final partial group. Look for changes near a reported stall and traffic that continues after the flight. The scene itself changes how well the images compress.

The optional check records the local wall-clock seconds around the two client-list calls that bracket the network samples. After the last sample, it can wait up to one more second before querying the same local server's status. That gives an idle server a log entry in a later second. The script then reads up to 4,096 lines in 4 MiB from the regular file at the server's `log_path`. If the file is unavailable, it tries `rex server logs` with the same line count at the explicit Unix endpoint. The script saves no logs or identifiers. Hubble never reads server logs.

**Why the log could disappear inside a pane.** The CLI respects `XDG_STATE_HOME` when it looks for a detached log. On this Mac zsh and Fish set the variable. The running server had neither that variable nor an explicit state directory and wrote its log under `~/Library/Application Support/rex`. Changing just the variable while querying the same Unix endpoint and server instance emptied `log_path` and made `rex server logs` exit with status 1. Passing the server's directory to `rex server logs --state-dir` recovered the same records. A missing start record can also have other causes.

If the path is empty, the script now omits `XDG_STATE_HOME` only from that last status query. It pins the Unix endpoint and verifies the instance ID before using a recovered path. An existing custom path takes priority. The shell, Rex configuration and Hubble process keep their environment. Two unselected Mac Rex panes running `--observe --check` on server `1.1.0-snapshot.3640` reproduced the failure before the fix and returned a complete idle window afterward. Neither test displayed a flight.

`data_connects=unknown` distinguishes an unavailable log from an incomplete or ambiguous interval. Each call must match exactly one successful local `client.list`. The log must extend past both ends of the corresponding whole seconds. If a rotation or a delayed entry cuts a second short, another caller's record could otherwise stand in for ours. The script counts successful Tailscale requests in **record order** between the two matches, including those in the same second. A zero covers only that interval. Applying the parser to the earlier phone interval with synthetic boundaries returned 14 requests and 14 for the busiest pair. Elapsed time and transfer rates use the monotonic clock.

- **Compare like runs.** Check the same `pane_px`, similar `batches` and the actual `format` on each [exit report](rust-flight.md#read-the-exit-summary). The script keeps Hubble's stats but withholds network results if the flight sends no updates or ends early. The default also rejects resizes. `--observe` retains traffic after a resize and labels any run with resizes or new stream requests as unsuitable for a stable comparison.
- **Read the intervals.** By default `before` and `after` each cover about one second. `flight` runs from the sample just before launch through the first sample after exit, normally about 25 seconds for the pass. It includes probes and cleanup. The final partial second can lower the average. Compare `bytes_out` at the same duration. `out_mbps` uses the actual interval, and `peak_out_mbps` is the highest rate between consecutive readings during the flight. A busy baseline, a long tail or a reconnect makes attribution unreliable. No baseline is subtracted.
- **Scope.** These are OS totals for the server's entire `rex-net-tailscale` process. They include protocol traffic and other users of the helper. They exclude an SSH tunnel or system Tailscale path that bypasses this helper. An app connection alone cannot establish that it is displaying this pane.
- **Checks.** The diagnostic compares server identity, helper PID and start time, and the set of apps using built-in Tailscale at the endpoints. Each sample uses its receipt time on a monotonic clock. The script rejects decreasing counters and gaps outside 0.5–1.5 seconds. Changes between snapshots can still escape detection. It never reads packet contents. For presentation timing, collect viewer-side timestamps independently.

### Does traffic continue after exit?

The [iPhone recording](pose-tracking.md#what-reached-the-iphone-recording) took about 30 seconds to show the first ten seconds of the flight. The ordinary one-second check after exit could miss most of a backlog. To test that explanation, use the same phone and connection, **turn off screen recording**, keep other traffic quiet and run one short, unmarked flight.

```fish
python3 tests/rex_traffic.py --observe --after 30 scene=field seed=3 fps=30 scale=0.25 format=png8 seconds=10
```

Time the visible animation from its first image until the shell screen returns. Leave the pane alone until the report appears. The script deliberately waits about 30 seconds after the ten-second animation. It withholds the report so its own output won't count as ongoing transfer.

`--after N` measures 1–120 additional one-second intervals starting at the first reading after exit. The `after` line gives the total for these intervals. With multiple intervals, `after_out_mbps_per_sample` lists their outbound rates in order. Each uses the actual elapsed time. Check the idle rate, app count and stream report before drawing conclusions.

| Observation in a quiet test | Next check |
| --- | --- |
| Animation runs long and traffic stays well above idle for several seconds after exit | Data is still leaving the host. Compare a smaller upload at the same cadence before changing camera timing. |
| Animation runs long but traffic promptly returns to idle | Investigate delivery past the measured helper and how the viewer decodes and displays updates. A quiet counter cannot locate a queue. |
| Animation ends on time and traffic subsides | The severe slowdown didn't recur. Test recording separately before changing the phone preset. |

These totals cover the entire helper. A busy second can include background traffic or retransmissions. The first fraction of a second after exit belongs to `flight`. If `after` is still busy at the end, the report covers only part of the transfer.

**Counter check.** In a local loopback test with a simulated exit on 21 December 2026, a Python process sent 128 KiB before the boundary, 384 KiB in the first interval after it and nothing in the second. The live macOS counter and the diagnostic reported exactly 131,072, 393,216 and 0 bytes.

### Ten seconds on the iPhone

**The long playback delay did not recur.** On 21 December 2026 the viewer estimated eight or nine seconds of visible animation for the ten-second control above. Hubble's timer ended at 10.0046 seconds. The estimate is too coarse to measure presentation latency. The test called for screen recording to be off. The server reported one app on built-in Tailscale. The terminal started at 1219 × 2070 and resized twice. The exit report records only the initial size.

| Whole Rex Tailscale helper | Seconds | Bytes out | Mean Mbit/s |
| --- | ---: | ---: | ---: |
| Before launch | 0.990 | 124 | 0.001 |
| Flight through the first reading after exit | 10.999 | 26,794,727 | 19.489 |
| Next 30 intervals | 30.001 | 17,331 | 0.005 |

The busiest flight interval was 25.748 Mbit/s. No subsequent interval exceeded 0.061 Mbit/s. **There was no sustained outbound traffic after exit in this run.** The first fraction of a second after exit belongs to the flight. We have no network counters from the earlier recorded flight.

**This time the writer slowed down.** Of 270 intervals between new images, 28 exceeded 50 ms, including two across resizes. The longest ended at 2.473 seconds without a resize. Hubble spent 165.229 ms of that 165.292 ms interval transferring the image. The next batch followed 19.355 ms later. Hubble processed 281 ticks and missed 19 whole deadlines. Adaptation was off. Hubble used 27.27% of a core. Write time includes waiting and can overlap painting on another thread.

| Sender measurement | First 300 ticks of [marked recording](pose-tracking.md#what-reached-the-iphone-recording) | Unmarked control |
| --- | ---: | ---: |
| Time covered | 9.969 s | 10.005 s |
| New images / batches | 296 / 298 | 271 / 273 |
| Local uploads | 25.64 MB | 24.49 MB |
| Total time writing images | 0.385 s | 7.293 s |
| Longest image write | 11.861 ms | 165.2 ms |
| New image intervals over 50 ms | 2 | 28 |
| Expired clock ticks | 0 | 19 |

In the earlier test, the recording took 30 seconds to show about 9.7 seconds of motion, yet the writer spent under 4% of the first ten seconds transferring images. Here that fraction was **73%**, and the visible animation finished close to the timer. This is consistent with backpressure reaching Hubble in the second test. We don't know what changed. The trials differed in duration, recording, diagnostic marks and instrumentation. They didn't control the connection, other viewers or exact resize times. We can't blame recording alone or conclude that the earlier backlog has gone away.

The original diagnostic reported an unavailable start record. A separate local log check found exactly two successful local client lists 42 seconds apart, matching the 41.990 seconds sampled. There were zero successful Tailscale `data.connect` requests between those records. We verified that count with the revised parser and checked a fresh idle interval on the Mac with Rex server `1.1.0-snapshot.3640`. A log check cannot establish uninterrupted playback.

### Can we keep 30 Hz under write pressure?

**Try 0.21875 at the same 30 Hz before halving the rate.** The current [adaptive controller](rendering-decisions.md#when-should-the-rate-change) drops to 15 Hz under sustained pressure at this ceiling. The phone's totals don't tell us how many individual transfers exceeded the 33.33 ms period in consecutive half-second windows. We tested the policy separately with a steady, deliberately limited terminal reader.

| Setting | Fresh images/s | Longest sender interval | Expired ticks | Upload MB | Saver CPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fixed 30 Hz, 0.25 | 26.34 | 50.143 ms | 35 | 24.90 | 33.47% |
| Adaptive 30 Hz, 0.25 | 16.54 | 81.359 ms | 1 | 15.54 | 27.21% |
| Fixed 20 Hz, 0.25 | 19.97 | 61.512 ms | 0 | 18.78 | 32.51% |
| Fixed 30 Hz, 0.21875 | 29.94 | 39.707 ms | 0 | 23.04 | 34.77% |

The adaptive run changed rate once, deliberately skipped 132 ticks and delivered 14.98 updates/s to the reader during seconds 2–10. It used the least CPU and sent the fewest bytes. Its `fresh_late` count includes deliberate half-rate intervals because the threshold stays at 50 ms.

At fixed 30 Hz, going from 297 × 505 to 260 × 441 cut bytes per upload by 18.3% on average. Hubble sent 298 images instead of 263 and used 1.30 percentage points more of a core. The two runs sampled different poses. We chose 0.21875 halfway between the reference and the [0.1875 phone test](rex-profile.md#did-01875-help-the-phone). That earlier test used shared RGB. We still need to judge the effect on fine stars and galaxy detail with PNG8.

**Method.** One ten-second run per setting in table order on a Mac on AC using renderer source `40326f8`. We held the phone's initial 1219 × 2070 pane size throughout. The [terminal harness](../tests/terminal.py) read at a nominal 20 Mbit/s to put pressure on the writer. This test measures a local pipe. We chose the limit for the experiment. The phone's available bandwidth remains unknown. The local reader produced only one sender interval over 50 ms at the reference setting, compared with 28 in the phone run. The [numbers](data/phone-reader.csv) distinguish Hubble's fresh image rate from the harness's observed rate. No Rex app, network or screen recorder participated.

```fish
set reader python3 tests/terminal.py --rust --timing-only --expect-timer --seconds 11 --pane 53x46x23x45 --read-mbps 20 --window 0 2 --window 2 10
set flight scene=field seed=3 format=png8 seconds=10
$reader $flight fps=30 scale=0.25 adaptive=0
$reader $flight fps=30 scale=0.25 adaptive=1
$reader $flight fps=20 scale=0.25 adaptive=0
$reader $flight fps=30 scale=0.21875 adaptive=0
```

### A smaller image on the iPhone

**The viewer noticed no stalls or jitter at 0.21875.** All 299 completed updates carried a fresh image. The longest interval between them was 36.447 ms against a 33.333 ms target. At 30 Hz, `fresh_gt25=298` is expected. Look at `fresh_late`, which counts gaps longer than 50 ms at this rate.

These [two iPhone runs](data/iphone-scale.csv) used Filtered, field seed 3, PNG8, 30 Hz, a ten-second timer and 30 extra traffic samples on 21 December 2026. Both reported one app on built-in Tailscale and started at 1219 × 2070. The [earlier control](#ten-seconds-on-the-iphone) resized twice. The smaller flight kept the same pane size throughout.

| Measurement in run order | 0.25 | 0.21875 |
| --- | ---: | ---: |
| Fresh images / completed updates | 271 / 273 | 299 / 299 |
| Fresh images/s | 27.24 | 30.00 |
| Longest fresh interval | 165.292 ms | 36.447 ms |
| Fresh intervals over 50 ms / expired ticks | 28 / 19 | 0 / 0 |
| Total time writing / longest write | 7,292.6 / 165.2 ms | 172.8 / 3.7 ms |
| Hubble CPU, one core | 27.27% | 17.19% |
| Mean bytes per upload to Rex | 90,369 | 77,356 |
| Helper outbound through first reading after exit | 26,794,727 bytes | 25,114,030 bytes |
| Helper mean / peak over those ~11 seconds | 19.489 / 25.748 Mbit/s | 18.265 / 22.008 Mbit/s |
| Helper outbound in the following 30 intervals | 17,331 bytes | 12,312 bytes |

Each upload averaged **14.4% fewer bytes**. Hubble sent 28 more images, so its total upload volume fell only 5.6%. The whole helper sent 6.3% fewer bytes. Neither run showed sustained outbound traffic after exit. Both scripts reported an unknown log result. A separate check found two matching local client lists 42 seconds apart in each case and zero successful Tailscale `data.connect` requests between each pair.

The large drop in write time could reflect a change in how quickly Rex accepted images. The pane also stopped resizing, and we didn't control other load or link conditions. We have no client presentation timestamps. The viewer found 0.25 a little sharper and considered the smaller image a reasonable trade-off. Keep 0.21875 as a motion option and 0.25 as the reference.

### Where the phone images get larger

**Test at least 30 seconds of seed 3.** The opening ten seconds were the lightest of six ten-second windows. At 0.21875, the next close approach in seconds 20–30 cost **31.6% more bytes per image** than the opening. Even the smaller images in that stretch averaged 7.2% more bytes than the opening at 0.25.

![PNG8 upload size at two scales. Both curves peak at 26 seconds. The smaller image saves bytes throughout the minute.](phone-scale.svg)

| Mean bytes per PNG8 upload | 0.25 | 0.21875 | Reduction |
| --- | ---: | ---: | ---: |
| 0–10 s | 94,768 | 77,196 | 18.5% |
| 10–20 s | 107,459 | 86,644 | 19.4% |
| 20–30 s | 127,343 | 101,615 | 20.2% |
| 30–40 s | 118,901 | 95,603 | 19.6% |
| 40–50 s | 125,290 | 100,699 | 19.6% |
| 50–60 s | 121,327 | 97,864 | 19.3% |
| All 240 positions | 115,848 | 93,270 | 19.5% |

We rendered [each camera position](data/phone-scale.csv) at both scales every 0.25 seconds from 0 through 59.75. Each pair shared the same prepared galaxies, 1219 × 2070 pane and current PNG8 palette. The [offline test](../rust/terminal/src/bin/hubble-hd/field/tests.rs) finishes pending portraits before painting both sizes. It counts the actual upload commands, including Kitty headers and Base64. At 26 seconds they measured 140,069 and 111,446 bytes. The smaller version took fewer bytes at every sampled position.

These samples isolate the size of a single upload. The live flights differed in pane resizes, missed ticks and which poses reached the terminal. A real flight also prepares portraits in the background. That explains why a direct comparison needs separate figures for matched uploads, actual sender volume and whole-helper traffic. The chart cannot predict which images a viewer will see or how fast the network must be.

To reproduce the table, average the 40 rows in each ten-second window and divide the reduction by the 0.25 mean. The optional output directory receives nine pairs of PNGs decoded from the same uploads. Use a new directory each time. The exporter refuses to overwrite files.

```fish
set frames (mktemp -d)
env HUBBLE_PROFILE_FRAMES="$frames" cargo test --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd field::tests::compare_phone_scales -- --exact --ignored --nocapture
echo "$frames"
```

### Can smaller PNG8 files keep exactly the same colors?

**Keep the current level 1 encoder and unfiltered palette indices.** We tried stronger compression on the [18 saved phone frames](data/rex-png8-coding.csv) from the scale test. Level 8 saved 5.4% of the file bytes at 4.8 times the compression CPU. At 297 × 505 it cost an extra 2.43 ms per image, about 7.3 percentage points of a core at 30 Hz. This measures the codec alone. It gives no traffic or playback result for the iPad.

| libdeflate level | PNG bytes across 18 images | Saving | Compression CPU per image |
| ---: | ---: | ---: | ---: |
| 1 | 1,389,376 | — | 0.561 ms |
| 2 | 1,352,208 | 2.68% | 0.771 ms |
| 3 | 1,346,609 | 3.08% | 0.824 ms |
| 5 | 1,323,367 | 4.75% | 1.047 ms |
| 8 | 1,313,894 | 5.43% | 2.705 ms |

**A filter that helps RGB can hurt indexed color.** Subtracting the index on the left (PNG Sub) grew total bytes by 12.3%. Subtracting the index above (Up) grew them by 18.2%. The current palette puts very different colors next to one another. We tried two reversible orderings to keep adjacent indices closer in color. The best fixed combination, sorting by channel sum and using Sub, still cost 0.37% more overall. Even taking the smallest of all seven level 1 choices per image for free would save only 9,920 bytes (0.71%).

To reproduce with the [export above](#where-the-phone-images-get-larger), use [the PNG8 reader](../tests/png8_reader.py) to recover indices. Prefix each row with a zero for the reference. For each alternate ordering, remap indices and palette together. For `by_sum`, sort by R + G + B. For `nearest`, start at index zero and repeatedly take the closest unused color by squared RGB distance. Break ties by original index. Apply either Sub or Up to every row, wrapping differences modulo 256 with a zero neighbor at the edge. Prefix rows with 1 for Sub or 2 for Up. Include the original ordering with both filters. Compress the scanlines as one zlib stream and add 837 bytes for the fixed PNG chunks and palette. We decompressed all 198 streams and reversed each filter and permutation to check the indices.

The check used libdeflate 1.26 on the Mac. All 18 level 1 streams matched the original PNG payloads byte for byte. For the five unfiltered levels, warm one compressor per level and rotate the starting level by one for each image and each of five passes. Time only the call to `libdeflate_zlib_compress` with Python's process CPU clock and a reusable output buffer. The table averages the per-image medians. It excludes preparing rows, assembling PNGs, encoding Base64 and writing to Rex. The [separate comparison with a smaller raster](#can-compression-keep-the-sharper-image) tested levels up to 12 and included Kitty command bytes.

### What does the sharper scale cost in motion?

**At the same camera positions, 0.25 used 24.2% more bytes than 0.21875.** It cost more in every one of the 895 pairs. The difference grew as the bright galaxies filled the pane. From 23 seconds up to 27 seconds the increase was 26.2%.

| Camera time | Shared positions | 0.21875 mean bytes | 0.25 mean bytes | Increase |
| --- | ---: | ---: | ---: | ---: |
| 0–10 s | 299 | 77,397 | 94,985 | 22.7% |
| 10–20 s | 300 | 86,727 | 107,591 | 24.1% |
| 20–30 s | 296 | 101,658 | 127,440 | 25.4% |
| All 30 s | 895 | 88,548 | 109,944 | 24.2% |

We compared a new 0.25 run with the first [0.21875 control](rendering-decisions.md#do-repeated-flights-send-the-same-images). Both ran the same `9011bd2` release binary in a simulated 1219 × 2070 terminal on one Mac with seed 3, Filtered, immediate placement, fixed 30 Hz, detail 2 and PNG8. The painter prepared the large galaxies in the background. The two runs took place at different times. We compared **Kitty image command bytes**. Rex, network traffic and the phone display were outside this test.

The [per-position data](data/phone-scale-timed.csv) includes camera ticks 0 through 897. The smaller scale sent all 898. The larger one missed 73, 664 and 665. Those three cells are blank. Exclude them from both columns before comparing. Each complete placement had one upload, so its size was the increase in `upload_bytes` over the previous trace row. The paired totals were 79,250,582 and 98,399,841 bytes. Substituting the second 0.21875 control gave the same sizes at every position.

**A long interval can have several causes.** At 0.25 the longest sender gap was 93.478 ms, ending at 22.236 s. One deadline expired and another tick had no fresh image. Of the gap, 92.072 ms passed before the closing tick woke. Its write took 1.385 ms. The image took 70.725 ms to paint but used only 7.269 ms of painter CPU. Those times overlap. We can't tell what delayed the worker or attribute the pause to resolution from this pair. In contrast, the 55.660 ms interval ending at 22.791 s included a 23.392 ms write.

To repeat in a simulated terminal, use a fresh directory and the [release build](rust-field.md#run-it). The terminal checks every placed image against its decoded PNG8 bytes. Compare fresh rows by `pose_us`, `width` and `height`. In the [live comparison](rust-field.md#compare-placement-times-in-one-pane), `--scales` reports both means in flight order.

```fish
set traces (mktemp -d)
for scale in 0.21875 0.25
    python3 tests/terminal.py --rust --check-trace --check-motion --pane 53x46x23x45 --expect-timer --seconds 31 --save-trace "$traces/$scale.csv" scene=field seed=3 mode=filtered format=png8 fps=30 speed=1 detail=2 adaptive=0 mbps=0 seconds=30 scale=$scale place_ms=0
end
python3 tests/flight_profile.py "$traces/0.25.csv" --gaps-above 50
```

### Thirty seconds on the iPhone

**The viewer reported smooth motion through the end, including seconds 20–30.** On 21 December 2026, the [third scale trial](data/iphone-scale.csv) used Filtered, seed 3, PNG8, 30 Hz and 0.21875 scale. The pane stayed at 1219 × 2070 with one app on built-in Tailscale. The repaired diagnostic counted zero successful Tailscale `data.connect` requests. That count covers the server and cannot establish when the phone presented each image.

Hubble completed 900 ticks and sent 899 fresh images in 30.0015 seconds. The first update finished at 35.2 ms. Just **one of 898 intervals** exceeded 50 ms. It ended 1.989 seconds into the flight, well before the largest images. The 52.870 ms interval included 21.341 ms writing the closing image. The next interval was 13.330 ms. Together they spanned 66.200 ms, close to two periods at 30 Hz. No whole ticks expired and the rate never changed.

| Ten-second window | Offline mean bytes per image | Mac helper Mbit/s per ten samples |
| --- | ---: | ---: |
| Opening | 77,196 | 20.1 |
| Middle | 86,644 | 22.6 |
| Final | 101,615 | 26.5 |

The [offline series](data/phone-scale.csv) predicted 88,485 bytes per upload over the first 120 camera positions. The actual mean was **88,564** (79,618,951 bytes over 899 uploads), within 0.1%. The helper's last ten samples averaged 31.8% more traffic than its first ten, close to the 31.6% rise in offline image size. The network intervals follow the sampling clock, so these are approximate window comparisons. The offline results can help pick a demanding scene. They can't predict smooth playback.

Hubble used 36.89% of one core and spent 2.318 seconds writing. The entire helper sent 86,448,828 bytes in 30.009 seconds, averaging 23.046 Mbit/s with a peak of 28.868 Mbit/s. It sent zero bytes in the preceding interval and 902 in the three following intervals. There was little immediate traffic after exit. These three samples cannot rule out later traffic or a queue on the phone.

**Measuring the network separately.** The [paired iPhone flights](rendering-decisions.md#which-scale-should-we-use-on-the-phone) looked smooth at both scales. They measured Kitty uploads on the sender. To compare network traffic, use the following commands in the same settled pane. Keep recording off and leave orientation and keyboard unchanged. Compare throughput only if both finish without resizes or new stream requests. Use the longer [30-sample tail](#does-traffic-continue-after-exit) if the animation continues well past the timer.

```fish
python3 tests/rex_traffic.py --observe --after 3 scene=field seed=3 fps=30 scale=0.21875 format=png8 seconds=30
python3 tests/rex_traffic.py --observe --after 3 scene=field seed=3 fps=30 scale=0.25 format=png8 seconds=30
```

### Can compression keep the sharper image?

**Keep the current PNG8 encoder.** We tried 21 lossless combinations on [nine matched views](data/phone-compression.csv). Even the smallest 0.25 encoding used 11.9% more bytes in total than 0.21875 and missed its size at all nine positions. No compression time or playback comparison was needed to answer that size question.

| Scale and encoding | Bytes for nine uploads | Change from 0.25 at level 1 |
| --- | ---: | ---: |
| 0.25, current order, no filter, level 1 | 1,029,936 | — |
| 0.25, current order, Sub, level 1 | 1,158,145 | +12.4% |
| 0.25, current order, Up, level 1 | 1,220,919 | +18.5% |
| 0.25, current order, no filter, level 6 | 977,785 | −5.1% |
| 0.25, current order, no filter, level 12 | 933,190 | −9.4% |
| 0.25, sorted palette, no filter, level 12 | 927,839 | −9.9% |
| 0.21875, current order, no filter, level 1 | 828,905 | −19.5% |

**Method.** Use the [nine exported PNG pairs](#where-the-phone-images-get-larger) from the 1219 × 2070 field. The CSV column `smaller` gives 0.21875. For 0.25, columns give palette order, filter number (0 none, 1 Sub, 2 Up) and libdeflate level. For `luma`, stably sort the 256 RGB entries by increasing `2126R + 7152G + 722B` and remap the indices to preserve colors. Apply the filter to each row of indices with the corresponding filter byte. Test levels 1, 6 and 12 in each case, plus 2, 3 and 9 for the current unfiltered palette.

The offline probe used the same libdeflate 1.27 archive as the Rust build. It matched all 18 original compressed streams byte for byte at level 1, inflated every candidate and checked that undoing the filter and permutation recovered the original indices. Keep the same PNG framing and count the [Kitty chunks](../rust/src/lib.rs) including Base64 and command delimiters. Sub helped [full-color RGB](rendering-decisions.md#change-one-encoder-variable-at-a-time), but subtracting neighboring palette indices increased the level 1 payload here.

**What if detail matters more?** The first 120 positions suggest a near match in sender volume. Multiply the mean upload bytes by the requested rate and eight. At 0.25 and 24 Hz that gives 21.09 Mbit/s, compared with 21.24 Mbit/s at 0.21875 and 30 Hz. Over seconds 20–30 the same estimates are 24.45 and 24.39 Mbit/s. This exchanges six camera updates per second for the sharper image. The larger individual writes could still stall. We haven't tested that 24 Hz setting on the phone. Keep the observed smooth 30 Hz option for motion.

### Can we simplify only the dark colors?

**Keep the existing palette.** The nine [matched 0.25 views](#where-the-phone-images-get-larger) contain 1,349,865 pixels. About 25% are already black. We tried reusing fewer of the remaining dark colors to keep the sharper grid and protect the bright galaxies. The goal was to fit the same uploads as 0.21875 at the same rate. The most aggressive merge missed all nine targets with the current level 1 encoder.

| Mapping on the 0.25 grid | Level 1 bytes | Level 6 bytes | Pixels changed | Local peaks lost |
| --- | ---: | ---: | ---: | ---: |
| Current | 1,029,936 | 977,785 | 0% | 0 |
| Merge within 4 levels | 1,000,570 | 945,413 | 8.55% | 544 |
| Merge within 8 | 940,493 | 886,590 | 22.79% | 1,663 |
| Merge within 12 | 908,476 | 852,685 | 28.23% | 2,397 |
| Merge within 16 | 882,086 | 826,046 | 30.59% | 2,990 |
| Set colors through 32 to black | 833,185 | — | 21.59% | 3,582 |
| Set colors through 64 to black | 645,960 | — | 37.01% | 9,603 |

With level 6, merging within 16 beat the **828,905 byte** total at 0.21875 by just 0.34%. Three individual frames still cost more. At 23.5 seconds the upload took 112,366 bytes against 104,752. It also took 412,898 changed pixels across the nine views to get there. Only the most destructive black cutoff reached all nine targets at level 1.

**Method.** The [per-view results](data/phone-shadows.csv) use the decoded indices of the original 297 × 505 PNG8 uploads. Keep black and every color whose largest channel exceeds 64. Visit the other palette entries by increasing RGB sum, breaking ties by original index. Reuse the closest already retained nonblack shadow entry within the named limit on every channel. Minimize squared RGB distance, breaking ties by lower index. Retain the original if none qualify. For the separate black cutoff, map a color to black if its largest channel is at or below the cutoff. Use the same remapping on every image. Keep all 256 colors in the PNG header and the original row order with filter zero. Count the [complete Kitty commands](#can-compression-keep-the-sharper-image). The original nine level 1 streams matched byte for byte before remapping.

An interior pixel counts as a peak when its RGB sum exceeds all eight neighbors. Of 37,654 such pixels, `lost_peaks` counts those no longer strictly brighter after remapping. This measures local contrast. Some peaks are texture and some stars cover many pixels. `squared_change` sums squared channel differences from the original indexed image. This was a size and pixel comparison only. It didn't measure encoding CPU or phone playback.

### Why follow one counter continuously?

**First establish the path.** A same-Mac check through Rex's own Tailscale address transferred a 1,048,576-byte test file with `rex cp` and verified the bytes. Snapshots of the helper counted 1,155,728 bytes out and 55,440 in. Both adjacent idle checks saw zero bytes. This checks the counter path only. No app on built-in Tailscale was reported at the check.

**Then close a socket.** A later terminal test rejected an interval because the counters fell. On this Mac we opened a UDP socket and sent 128 bytes to itself. We added another socket with 8,192 bytes in each direction, took a reading and closed just that socket. New invocations of `nettop` reported 128 → 8,320 → 128 bytes. A single running instance reported 128 → 8,320 → 8,320, then 8,384 after 64 more bytes. A smaller drop hidden inside a busy interval would silently undercount traffic. Keep one reader alive throughout the flight. This loopback check cannot establish how the OS counts every short-lived connection.

**Measure the meter too.** We compared two identical requests for one-second process totals, changing only the reader's standard input. With `/dev/null`, `nettop` used 146% of one core over about a second. With an open, unused pipe it used 2.7%. Both returned two samples. These are short diagnostics. The script keeps the pipe open so only Hubble reads terminal input. It sets `STDBUF1=L` on the monitor so each CSV line reaches the timestamping thread promptly.

## A measurement that can introduce jitter

Hubble recorded **1,380 completed batches** in seconds 1–24 of each sender trace. All three flights followed the same camera timeline and every step advanced one tick. Between seconds 1 and 24 after process launch the Mac [window observer](rex-profile.md#did-the-view-change) counted 59.83, 59.91 and 60.04 changes/s. The clocks have different origins and the observer samples a region, so these counts cannot identify individual displayed poses.

**Do not use these three runs to rank smoothness.** To detect a switch away from the test, we rechecked window identity and visibility after each socket sample. Of 53 gaps over 33⅓ ms between window changes, 52 overlapped a check. One overlapped the socket read and 51 overlapped the following window check. The sender had zero gaps that long in the comparison intervals.

We noticed the pattern after collection. In these runs, 51 of 53 gaps started within the first 200 ms of a second relative to launch. In [twelve earlier trials](rex-profile.md#what-happens-during-a-long-gap) without the once-a-second checks, 8 of 38 did. The earlier builds and scenes differed. This points to interference from the measurement without proving whether rendering, observation or both stalled. For the next timing comparison keep window checks outside the interval and use a passive switch notification to stop sampling. Measure the traffic curve separately.

### What follows a pause?

The longest gap started 17.073 seconds into the first shared RGB flight. The sampled region went **63.6 ms between changes**. The next three gaps measured **11.3, 9.5 and 12.4 ms**. The same sequence of pixel counts appeared around a 14.1 ms gap with PNG and an 8.9 ms gap on the second shared flight. An average near 60 changes/s can hide uneven timing.

We checked the [saved window timings](data/rex-window-recovery.csv) for seconds 1–24 of the three traffic trials and the ten earlier Filtered trials. At 60 Hz, updates are due every 16⅔ ms. We counted gaps over 33⅓ ms as long and those below 12.5 ms as short. For each gap we checked the next three, excluding the last three starting positions in each trial.

| Filtered trials | Long gaps | Next gap short | Short gap within next three | Same test after other gaps |
|---|---:|---:|---:|---:|
| Three with visibility checks | 53 | 27 | 52 of 53 (98%) | 2,307 of 4,070 (57%) |
| Ten earlier, without those checks | 26 | 20 | 24 of 26 (92%) | 5,425 of 13,724 (40%) |

**Short gaps were more common after long ones in both groups.** The three-gap windows overlap, and the earlier [transfer, flight and scale trials](data/rex-window-gaps.csv) used different builds and settings. The counts describe these recordings. They cannot tell us how many poses a viewer missed.

**How we matched the scene.** For each [window change](rex-profile.md#did-the-view-change), the observer counted green samples that changed, changed by more than two levels, or were at least 45 in the current image. Take those three counts at four consecutive changes, with the gap in the middle. A match requires the same twelve integers in order exactly once in each of the two trials being compared.

The [53 long gaps](data/rex-stream-matches.csv) covered 38 distinct sequences. For 50 gaps we found a match in another trial. For 35, at least one matching gap took less than 25 ms. In the CSV, blank trial times mean no unique match. Sequence 38 is the example above. Lowering the change threshold from 20 samples to one preserved every match.

The counts are only a clue. Different images can give the same counts, and the observer can miss a change. In 28 of the 53 gaps we had no intermediate sample. The other 25 included at least one completely unchanged sampled region. A [later flight with numbered poses](pose-tracking.md#what-reached-the-mac-window) saw 66 intervals above 25 ms and no missing numbers. None exceeded 33⅓ ms, so the longer pauses in these earlier runs remain unexplained.

## How to reproduce the local comparison

On 21 December 2026 the [test Mac](rex-profile.md) ran the release binary from `b9d1f03` in one 2916 × 1705 pane with a 120 Hz display. We used `--trace` instead of `--stats`, seed 3, speed 1, adaptation off and no upload limit. Each 24.3-second trial followed its own 1.6-second warm-up with the same options. Only the requested format changed. `auto` selected shared RGB both times. This checks the transfer choice within the updated renderer. It does not isolate the camera and star changes from the previous version.

1. Record the server and Mac app PIDs and start times. Before creating a new test pane, list their connected Unix streams with `/usr/sbin/netstat -anv -f unix`. Match reciprocal `Address` and `Conn` values, the two `process:pid` owners and both socket generations. Retain counts only.
2. Require one new high-volume pair after selecting the test pane. Check for competing traffic and require the same pair throughout. Take deltas for server `txbytes` and app `rxbytes` around each process, with a second reading after exit to check for late bytes. Both endpoints agreed exactly, both idle windows were flat and the pair disappeared after cleanup. Totals include the stream's framing, startup and dismissal.
3. For the [one-second samples](data/rex-stream-windows.csv), schedule reads at integer seconds 1 through 24 after launch. Divide each byte difference by the time between the midpoints of those reads. The chart marks each sample at the middle of its nominal second. Window changes use the nominal bounds. MB is one million bytes.
4. The [trial data](data/rex-stream-measurements.csv) use the [same process CPU method](rex-profile.md#reproducing-the-viewer-comparison) as the earlier runs. 100% means one core. Totals use unrounded samples and exclude measurement helpers, compositor and GPU. The table uses full runs. Compare the mean of the outer trials with the middle one. The three observations give no estimate of day-to-day variation.
