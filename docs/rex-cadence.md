# Preloaded Kitty animations run slower than requested on iPhone and iPad

Draft for Rex feedback. No report submitted.

The same preloaded 45-frame animation played at 19.99 fps on an iPhone, 23.95 fps on an iPad and 28.84 fps on a Mac when requesting 30 fps. At a requested 40 fps we measured 29.98, 29.99 and 39.25 fps respectively. All three viewers showed every intermediate counter value. Is this expected timer behavior? Can the viewer preserve average playback time across refresh boundaries?

## Reproduce with a small counter

Save [kitty_cadence.py](../tests/kitty_cadence.py) and run it in a Rex terminal on macOS with Python 3. No packages or assets are needed. Record the viewer through both passes, about 19 seconds. A key or click stops the test.

```fish
python3 kitty_cadence.py
```

Each pass loads 45 indexed 208 × 144 PNGs with visible numbers 00–44. It waits for each image or frame acknowledgement, sets frame 1's gap explicitly, places the image, holds for one second and starts playback with `a=a,s=3,v=16`. There are no writes during the next eight seconds. Measure from the first visible 01 to later returns to 01 using recording timestamps. Exclude the initial hold and any partial loops.

| Requested frame delays | Target loop | iPhone mean loop | iPad mean loop | Mac mean loop |
| --- | ---: | ---: | ---: | ---: |
| 33, 33, 34 ms repeating | 1.500 s | 2.246 s | 1.880 s | 1.560 s |
| 25 ms constant | 1.125 s | 1.501 s | 1.499 s | 1.152 s |

## iPhone counter results

The same probe ran in the same order. The recording yielded 1,468 decoded samples with timestamps in 1/600 s units. We fit the first appearance of each successive counter value against its unwrapped step number from the first 01, excluding the opening hold and change of pass.

| Request | Recording interval | Steps | Fitted fps | Fitted ms | Complete returns from 01 to 01 in seconds |
| --- | --- | ---: | ---: | ---: | --- |
| 33⅓ ms | 2.502–10.642 s | 163 | 19.99 | 50.04 | 2.235, 2.252, 2.252 |
| 25 ms | 11.710–19.548 s | 235 | 29.98 | 33.36 | 1.500, 1.502, 1.502, 1.500, 1.502 |

The checked bit strip decoded in 550 and 532 samples. The decimal digits independently matched in 1,051 samples, including every measured change. The remaining 31 were during the first 00 hold. Every one of the 398 measured transitions advanced by one modulo 45. In the first pass 158/163 intervals lasted exactly 50 ms and in the second 230/235 lasted 33⅓ ms. The phone played the sequence steadily at a slower rate. A fixed extra delay cannot account for both passes. The steps are consistent with multiples of 16⅔ ms, but recording timestamps cannot establish the viewer's refresh rate or timer implementation.

## iPad counter results

The screen recording showed 33.33 ms first and 25 ms second. We used decoded presentation timestamps at 1/600 s resolution. As on the Mac, the fitted rate includes partial loops from the first 01 onward. The table above averages complete 01-to-01 loops only.

| Request | Recording interval | Steps | Fitted fps | Fitted ms | Complete returns from 01 to 01 in seconds |
| --- | --- | ---: | ---: | ---: | --- |
| 33⅓ ms | 2.818–10.755 s | 190 | 23.95 | 41.75 | 1.892, 1.877, 1.875, 1.875 |
| 25 ms | 11.855–19.992 s | 244 | 29.99 | 33.35 | 1.492, 1.502, 1.500, 1.500, 1.502 |

The check byte and opposing bit rows decoded in 391 and 429 samples, including the initial holds. All 434 measured transitions advanced by one modulo 45. The full decimal digits agreed in 705 samples. The keyboard obscured part of the digits in 115 early samples. The top three digit rows agreed throughout. Endpoint rates were 23.94 and 29.99 fps.

## Evidence and limits

The earlier [seven-delay Hubble sweep](tablet-motion.md#seven-delays-on-the-ipad-1600--2160) used 333 × 450 images and yielded 23.99 and 29.99 fps at these delays. The smaller counter reproduces the difference without a continuous stream of image data. The first pass continued at the slower rate after the keyboard disappeared. This implicates playback timing on this setup. The two capture methods, display settings, app versions and connection paths may differ. We cannot identify the scheduler or generalize to every iPad from a single run per device.

## Mac counter results

Rex for Mac 1.0.2-snapshot.2514 played the revised counter from commit `f410ab0`. The local Rex CLI reported 1.1.0-preview.3. The probe and reader both exited successfully.

| Requested | Target fps | Fitted fps | Fitted ms | Complete returns from 01 to 01 in seconds |
| --- | ---: | ---: | ---: | --- |
| 33/33/34 ms | 30 | 28.84 | 34.67 | 1.565, 1.558, 1.558, 1.566, 1.552 |
| 25 ms | 40 | 39.25 | 25.48 | 1.161, 1.175, 1.123, 1.154, 1.121, 1.176 |

The [window reader](../tests/pose_watch.swift) decoded 1,355 of 1,371 ScreenCaptureKit samples. Fourteen unmatched samples preceded the first marker and two fell between passes. Starting at the first 01 after each one-second hold, all 230 and 300 observed transitions advanced one step, including wraparound. We fit the timestamp of each change against its unwrapped step number, including the final partial loop. Endpoint rates were 28.87 and 39.14 fps. The reader covered 7.97 and 7.66 seconds of motion respectively. These are window sample timings, with no physical display measurement.

A 25 ms request would consume a 45-frame reserve in about 4.9 seconds at the Mac counter rate with a 30 Hz producer, assuming rolling playback ran at that rate. Keep the live saver on sender-controlled placement. The counter reproduces the slowdown on the iPad, but changing the delay globally would speed up the Mac.

### Reader calibration

Rex for Mac 1.0.2-snapshot.2514 ran the original 52 × 36 counter through both passes and the process exited successfully. The [window reader](../tests/pose_watch.swift) timed out after 4.05 seconds with zero decoded poses in 314 samples. This run provides no playback rate. Only timestamps and decode results were retained.

The original marker used one source pixel per cell. It passed the initial nearest-neighbor check but failed when we simulated bilinear scaling. We now repeat each pixel four times in both directions before PNG encoding. Both versions used the same delay commands. The new frames fit in one packet each (at most 504 base64 bytes).

To repeat the offline check, decode each of the 45 PNGs to grayscale before scaling with bilinear interpolation. Place each resized picture at the bottom right of a black 384 × 240 canvas and pipe the concatenated grayscale bytes to `pose_watch --decode`. At 384 × 240, 380 × 210, 320 × 210, 300 × 190 and 285 × 215, the original decoded 0/225 and the larger version decoded 225/225. We did not observe the actual scaling filter used by Rex.

Confirm the mobile app and server versions and display settings before filing.

## Native iPhone control

[Hubble Cadence](../tests/ios/README.md) 0.1 build 1 used the same PNGs without Rex, a terminal or a network connection. The iPhone 14 Pro Max supplied 480 display-link callbacks per pass at 59.95 Hz with Low Power Mode off. The bit strip and visible digits agreed in all 2,299 decoded counter samples. All 1,002 changes from the CSV appeared in order, excluding the resets between passes.

| Policy | Target fps | Recording seconds | Changes | App summary fps | Fitted video fps | Earlier Rex fps |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fixed | 30 | 5.755–13.695 | 239 | 29.91 | 29.98 | 19.99 |
| Fixed | 40 | 14.778–22.735 | 319 | 39.93 | 39.97 | 29.98 |
| Reset | 30 | 23.802–31.742 | 205 | 25.66 | 25.69 | 19.99 |
| Reset | 40 | 32.827–40.767 | 239 | 29.91 | 29.98 | 29.98 |

Summary rates count changes over the full callback span. Video rates fit the first recorded appearance of each change starting with 01, using timestamps at 1/600 s resolution. Fitting the corresponding CSV target timestamps instead gave rates within 0.002 fps. The two clocks need no common origin for that comparison.

At 30 fps the fixed timeline advanced every two callbacks. At 40 fps it alternated one and two, so correct average speed still has uneven frame durations. Resetting from each update target turned the 33/33/34 ms pattern into two, two and three callbacks. At 25 ms it always waited two. The phone could sustain both requested averages during recording. Resetting reproduced the 40 fps slowdown without networking, but did not fully reproduce the 30 fps result.

### How small a timing change could explain the remaining gap?

In an offline sensitivity check we replayed the target timestamps of passes 3 and 4. Starting at the first target, advance on the first callback at or beyond the deadline, then schedule from that callback's target. Zero added delay reproduced every CSV update index. Adding a hypothetical 0.5 ms to each new deadline made all 159 intervals in the first replay take three callbacks (19.98 fps), while all 239 in the second still took two (29.98 fps). Two callbacks span about 33.36 ms, so 33 ms fits and 33.5 ms misses. This is a possible mechanism, not a measured Rex overhead or evidence of a particular timer implementation.

### Test the predicted iPhone threshold

Run the same counter in the Mac-hosted Rex pane shown on the iPhone. Record both passes, including the labels.

```fish
python3 tests/kitty_cadence.py --threshold
```

Only the delays change. Each of the 45 frames, including the first, gets 32 ms in pass one and 34 ms in pass two. Nominal rates are 31.25 and 29.41 fps. The reset model with a hypothetical 0.5 ms delay and the measured native iPhone callback spacing of 16.68 ms predicts 29.98 and 19.98 fps. Look for 45-step loops of 1.50 and 2.25 seconds versus the requested 1.44 and 1.53 seconds. Equal rates would challenge this particular threshold prediction. Even a match would not identify the actual overhead, since both delays already straddle two callback intervals without adding 0.5 ms.

#### iPhone result

Rex 1.0.3 (2427) on the iPhone 14 Pro Max connected to the Mac over built-in Tailscale. Xcode recorded the `398e373` probe. The checked bit strip and decimal digits agreed on all 544 samples showing the counter. Every change advanced by one modulo 45 within each pass. The fits exclude the opening hold and pass reset, starting at the first 01.

| Delay | Recording seconds | Steps | Fitted fps | Mean loop | Intervals near 33 ms | Intervals near 50 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 32 ms | 2.168–10.175 | 239 | 29.84 | 1.508 s | 237 | 2 |
| 34 ms | 11.258–19.148 | 161 | 20.38 | 2.208 s | 10 | 151 |

Near 33 ms means 20 or 21 units of the 600 Hz recording timebase. Near 50 ms means 30 or 31 units. From the first to last measured change the endpoint rates were 29.85 and 20.41 fps. The observed shift is close to the prediction made before this run, with a few intervals in the other group. A two-millisecond change in the request moved the typical recorded interval by about 16.7 ms. This supports a timing threshold but cannot locate it within Rex or the OS. The iPad sweep previously put both delays near 24 fps.

#### Constant 33 ms on iPhone

```fish
python3 tests/kitty_cadence.py --constant33
```

Both passes use a fresh preload of the same 45 images with every delay set to 33 ms (nominal 30.30 fps). With a uniform 16.68 ms callback interval, resetting with zero added delay predicts 29.98 fps. Adding 0.5 ms predicts 19.98 fps. Neither prediction held.

| Pass | Recording seconds | Steps | Fitted fps | Mean loop | 33–35 ms | 50–52 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 2.185–10.175 | 193 | 24.05 | 1.868 s | 100 | 93 |
| 2 | 11.242–19.148 | 191 | 23.95 | 1.872 s | 96 | 95 |

Xcode recorded Rex 1.0.3 on the iPhone over the same built-in Tailscale connection type as the 32/34 pair. Both labels showed 33.00 ms. The checked strip and digits agreed in all 550 counter samples. All 384 measured steps advanced by one. The intervals switched groups 131 times in each pass, with runs of up to three in one group. The average near 24 fps hides that variation.

This falsifies both simple reset predictions at 33 ms. Variable scheduling near a deadline and the sampling of a different viewer clock could each produce a mixture. The recording alone cannot distinguish them. The earlier mixed 33/33/34 ms run reached 19.99 fps with a different capture method. Keep the 0.5 ms example as a sensitivity check only.

#### Constant and mixed delays in one iPhone recording

```fish
python3 tests/kitty_cadence.py --mixed
```

Xcode recorded both passes on the same iPhone running Rex 1.0.3 over built-in Tailscale. The labels read 33.00 and 33.33 ms. The two counter readers agreed on all 539 samples. Every transition within each pass advanced by one modulo 45. As above, count from the first 01 and exclude the reset between passes.

| Requested ms | Recording seconds | Steps | Fitted fps | Mean loop | 33–35 ms | 50–52 ms | 66.7 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 33 | 2.152–10.192 | 191 | 23.68 | 1.893 s | 92 | 98 | 1 |
| 33/33/34 | 11.275–19.132 | 177 | 22.53 | 1.996 s | 60 | 117 | 0 |

For each recorded hold, group by the displayed counter modulo three. In the mixed pass, 50 of 59 first 33 ms frames, 10 of 59 second 33 ms frames and 57 of 59 third (34 ms) frames lasted about 50 ms. The constant control had 32/63, 34/64 and 33/64 holds over 41.67 ms in those positions. Even the two identical requests behaved differently in the mixed sequence. A model that rounds each requested delay independently misses that pattern.

The requested rates differ by only 0.30 fps. The recorded difference was 1.15 fps in this pair. The earlier 19.99 fps mixed result did not repeat. Capture method, run conditions and order remain possible influences. Keep the mixed schedule in the repro and avoid treating a fixed offset as a portable fix. A reverse-order repeat with a rotated delay sequence could test whether the pattern follows the 34 ms frame.

## Native iPad control

Hubble Cadence 0.1 build 2 on the 11-inch iPad Pro (3rd generation) used the same scheduler and PNGs as build 1. The update automated launch and CSV export. Xcode recorded the device in landscape, whereas the earlier Rex test used the iPad's own recorder. Low Power Mode stayed off. Each eight-second pass logged 960 callbacks at 119.95 Hz, about twice the iPhone rate.

| Policy | Target fps | Recording seconds | Changes | App summary fps | Fitted video fps | Earlier Rex fps |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| Fixed | 30 | 10.505–18.440 | 239 | 29.89 | 29.99 | 23.95 |
| Fixed | 40 | 19.508–27.462 | 319 | 39.90 | 39.98 | 29.99 |
| Reset | 30 | 28.528–36.473 | 221 | 27.64 | 27.68 | 23.95 |
| Reset | 40 | 37.532–45.485 | 319 | 39.90 | 39.98 | 29.99 |

The decimal digits and checked bit strip agreed on 1,770 samples. All 1,098 changes in the CSV appeared in order. The fits start at the first 01 and exclude the change of pass. Target timestamp fits differed from video fits by less than 0.005 fps. The fixed passes used four and three callbacks per step respectively. Resetting at 30 fps gave 147 four-callback intervals and 73 five-callback intervals after 01. At 40 fps every measured step still took three callbacks.

### Test the iPhone hypothesis on a second device

Before the iPad run, the [trace analyzer](../tests/ios/analyze.py) already modeled an extra 0.5 ms on each reset. Replaying the iPad timestamps with that same value predicts 23.99 and 29.99 fps. Four callbacks span about 33.35 ms, so a 33.5 ms deadline waits for a fifth. Three span about 25.01 ms, so 25.5 ms waits for a fourth. The iPhone and iPad together give four predictions within 0.05 fps of the corresponding Rex rates.

This illustrates a threshold effect. Many small delays would yield the same whole callback counts. We did not measure an extra 0.5 ms in Rex or observe its internal callbacks. A fixed timeline met both targets without networking, and the model can reproduce the original slower averages without a network bottleneck. It misses the constant 33 ms result above. Live streaming stalls remain a separate question.

## Follow-up controls

The native comparison bypasses both terminal processing and transport. It cannot separate a client timer from a transport effect inside Rex.

For a transport control, keep the Rex client, server, test and recording method fixed. Compare a local route with the remote route where available. Record helper bytes in both directions and connection changes for load and playback separately. In an [earlier preloaded test](tablet-motion.md#what-the-ipad-viewer-saw-in-rex) the whole Mac Tailscale helper sent just 468 bytes during five interior seconds. That was a different clip. It does not establish silence on a particular WebSocket. The rollover test continuously appends and retires frames and is more sensitive to delivery timing.

Only investigate a proxy if gaps track traffic or route changes. First identify which connection actually carries terminal updates. Prefer timestamped byte counts and direction on the relevant connection, with an unproxied baseline. A proxy can itself add buffering. No proxy, certificate changes, message body capture or credential collection are needed for the native control.

### Windows 11 VM comparison plan

Use Rex for Windows to view the same Mac-hosted probe. Keep the Python process on macOS and run the preloaded counter before any live flight. Record in the guest if possible, with the Rex frame cap, virtual display rate, capture rate and remote desktop state noted. Measure complete 45-step loop durations as well as recorded changes. If only the Mac RDP window is captured, label the result end-to-end. A capture rate below playback can hide counter values while the loop still runs on time. Keep the VM result separate from native device measurements. Shared host load and virtual display timing limit attribution.

### Windows 11 guest observations

Rex for Windows 0.1.1-snapshot.970 viewed the same Mac-hosted `--mixed` probe in a Parallels VM. Windows reported a 120 Hz virtual display and an active console session. A temporary reader sampled the foreground Rex window inside the guest using CopyFromScreen and Stopwatch. No Mac screen recording or RDP playback was involved in the measurement. The Rex frame cap was unknown.

The checked counter strip read 00 in all 434 matching samples of the constant pass and 442 of the mixed pass. The strip disappeared at 9.159 s, returned at 9.179 s and disappeared again at 18.189 s. This separates the passes and shows that the reader noticed the screen changing. There were no observed loops to fit. Do not report this as a Windows frame rate.

#### Windows selection control

```fish
python3 tests/kitty_cadence.py --select
```

The control explicitly selects a preloaded frame every 100 ms with `a=a,c=N` for eight seconds. Expect 00–44 then 00–34. The second pass requests automatic playback with `a=a,s=3,v=16` and 33/33/34 ms delays. Both use the same 45 PNGs, separately preloaded. The committed option labels the manual pass explicitly.

In the guest, independent reads of the decimal digits and checked strip agreed in all 330 valid samples. All 80 selected values appeared in order, ending at 34. The second pass stayed at 00 for 166 samples from 9.205 through 18.134 s. Sampling was too slow to certify every 30 Hz transition, but the eight-second absence of any movement is a different outcome from occasional missing frames.

Explicit selection works in this configuration. Automatic playback is unconfirmed on this Windows build. Keep live image replacement as the saver path. Check another Windows build or physical machine before generalizing. The test cannot identify whether the client, server negotiation or VM environment explains the difference.

#### Windows follow-up

The guest still reported a 120 Hz Parallels display, console session and Parallels power plan during the mobile refill work. No VM settings were changed. The Windows Rex Max FPS value remains unknown. Keep the VM configuration fixed for the next comparison. First check 30 Hz explicit selection in the guest and record the app cap. A low cap could limit throughput, but the earlier successful 10 Hz selection and stationary automatic control give little reason to change host resources to diagnose that difference.

#### Windows settings for the next control

The user reported Max FPS 0, VSync newly enabled, Reduce Effects Without a GPU initially enabled, and all three tiled rendering switches off. The effect of 0 and the active renderer have not been verified. For the next control keep Max FPS 0, VSync on, driver Auto, the software-rendering limit enabled and tiled options off. Confirm those settings first. The reported 60 fps limit exceeds the probe’s 30 Hz target. Check the profiler for renderer identity and presentation timings if available. Test VSync alone first. Reserve Use Tiled Rendering for a separate comparison if rendering time warrants it. Leave Show Tiled Redraw Regions and Verify Tiled Rendering off for timing measurements. These are recommendations, not a measured Windows result.

#### Windows profiler during explicit selection and automatic playback

Rex for Windows 0.1.1-snapshot.970 (7012887), connected to the Mac. After the user reported enabling VSync, we ran `kitty_cadence.py --select` once in a temporary tab. No rendering settings were changed by the harness. The profiler started off, was enabled for this measurement, and was verified off afterwards. The CLI actions were `client.setting.dev.enable_profiler` with explicit boolean values and `client.debug.profile` with `reset=false`.

| Snapshot relative to gate | app_draw frames | d3d11_draw frames | Present frames | Present (skipped) frames |
| --- | ---: | ---: | ---: | ---: |
| Before start | 32 | 15 | 15 | 16 |
| 8.7 s, near end of explicit selection | 126 | 105 | 105 | 20 |
| 17.7 s, near end of automatic playback | 134 | 110 | 110 | 23 |
| 19.5 s, after exit | 139 | 113 | 113 | 25 |

The marker counts rose by 90 presentations during the first interval and five in the second. Only eight additional app draws occurred in the second interval, including the transition. These approximate windows include setup and UI work. The explicit pass requested 10 Hz, the automatic pass about 30 Hz. The profiler counts cannot establish which image was visible. No desktop pixels were captured during this check.

The earlier stationary counter and scarcity of draw calls point toward animation scheduling or redraw requests. The D3D11 markers do not establish which adapter rendered the window. Leave the driver and tiling settings alone. Next check whether a harmless periodic redraw while the automatic clock is running advances the counter without selecting frames. This would help distinguish a missing redraw trigger from a clock that never advances.

#### Windows redraw control

On 23 December 2026, changing text above the image caused Windows Rex to present frames, but the automatic image counter stayed at 00. The next two explicit selections displayed 44 and 22 as requested. Do not add a redraw timer to Hubble.

```fish
python3 tests/kitty_cadence.py --redraw
python3 tests/kitty_cadence.py --redraw --reverse
```

The Mac preloads 45 images separately for each pass, sends the same 33/33/34 ms delays and starts automatic looping with `a=a,s=3,v=16`. One eight-second pass sends no further output until stop. The other changes the reserved text row 80 times at 10 Hz. The small header counts updates. Watch the **large** image digits. Only after the second pass stops does the probe select two frames directly, for half a second each.

Windows 11 in Parallels, console session, 120 Hz virtual display, Rex 0.1.1-snapshot.970 (7012887). The profiler stayed enabled during each pair. We subtracted cumulative snapshots without resetting, approximately 1.5–8.5 s and 10.5–17.5 s after releasing the start gate. Those seven-second intervals exclude the explicit checks.

| Order | Pass | app_draw | d3d11_draw | Present | Present (skipped) |
| --- | --- | ---: | ---: | ---: | ---: |
| Quiet first | Quiet | 2 | 0 | 0 | 2 |
| Quiet first | Text | 181 | 146 | 146 | 35 |
| Text first | Text | 72 | 70 | 70 | 2 |
| Text first | Quiet | 2 | 0 | 0 | 2 |

**Use the second run for visual evidence.** A guest reader sampled the foreground Rex window using CopyFromScreen. The checked strip and decimal digits agreed on all 348 valid samples. From 0.204 to 18.216 seconds on the reader clock, all 331 samples showed 00, spanning setup and both passes. Then eight showed 44 and nine showed 22. The first run only acquired the strip at 13.972 s. Its 77 automatic readings showed 00, five without readable decimal digits, followed by nine readings of each explicit selection. The excess presentations in that run are unexplained. The guest and Mac clocks were not synchronized.

This rejects the narrow hypothesis that ordinary text redraws alone will advance the image in this setup. A presentation can reuse an unchanged image. The measurements cannot distinguish a missing animation clock, image invalidation, protocol handling or a platform-specific implementation gap. They do not establish behavior on physical Windows hardware. Both temporary tasks and tabs were removed and the profiler returned to off.
