# Preloaded Kitty animations run slower than requested on an iPad

Draft for Rex feedback. No report submitted.

In a screen recording of Rex on an iPad connected to a Mac Rex server, preloaded animations with 32, 33⅓ and 34 ms frame delays all played at about 24 fps. A 25 ms request played at 30 fps. Is this expected timer behavior? Can the viewer preserve average playback time across refresh boundaries?

## Reproduce with a small counter

Save [kitty_cadence.py](../tests/kitty_cadence.py) and run it in a Rex terminal on macOS with Python 3. No packages or assets are needed. Record the viewer through both passes, about 19 seconds. A key or click stops the test.

```fish
python3 kitty_cadence.py
```

Each pass loads 45 indexed 208 × 144 PNGs with visible numbers 00–44. It waits for each image or frame acknowledgement, sets frame 1's gap explicitly, places the image, holds for one second and starts playback with `a=a,s=3,v=16`. There are no writes during the next eight seconds. Measure from the first visible 01 to later returns to 01 using recording timestamps. Exclude the initial hold and any partial loops.

| Requested frame delays | Expected seconds per 45 frames | Seconds if the original iPad timing repeats |
| --- | ---: | ---: |
| 33, 33, 34 ms repeating | 1.500 | 1.876 |
| 25 ms constant | 1.125 | 1.500 |

## Evidence and limits

The iPad rates come from the [seven-delay Hubble sweep](tablet-motion.md#seven-delays-on-the-ipad-1600--2160) using 333 × 450 images. The recording showed every intervening pose at both delays. Frame deletion, live uploads and sender stalls were absent. The timing clustered near multiples of 8⅓ ms. The recording alone cannot identify which component scheduled those updates.

## Mac counter results

Rex for Mac 1.0.2-snapshot.2514 played the revised counter from commit `f410ab0`. The local Rex CLI reported 1.1.0-preview.3. The probe and reader both exited successfully.

| Requested | Target fps | Fitted fps | Fitted ms | Complete returns from 01 to 01 in seconds |
| --- | ---: | ---: | ---: | --- |
| 33/33/34 ms | 30 | 28.84 | 34.67 | 1.565, 1.558, 1.558, 1.566, 1.552 |
| 25 ms | 40 | 39.25 | 25.48 | 1.161, 1.175, 1.123, 1.154, 1.121, 1.176 |

The [window reader](../tests/pose_watch.swift) decoded 1,355 of 1,371 ScreenCaptureKit samples. Fourteen unmatched samples preceded the first marker and two fell between passes. Starting at the first 01 after each one-second hold, all 230 and 300 observed transitions advanced one step, including wraparound. We fit the timestamp of each change against its unwrapped step number, including the final partial loop. Endpoint rates were 28.87 and 39.14 fps. The reader covered 7.97 and 7.66 seconds of motion respectively. These are window sample timings, with no physical display measurement.

A 25 ms request would consume a 45-frame reserve in about 4.9 seconds at the Mac counter rate with a 30 Hz producer, assuming rolling playback ran at that rate. Keep the live saver on sender-controlled placement. The next comparison needs the same 208 × 144 counter on the iPad. The earlier iPad sweep used larger images and a different recording method, so the difference cannot yet be attributed to the platform.

### Reader calibration

Rex for Mac 1.0.2-snapshot.2514 ran the original 52 × 36 counter through both passes and the process exited successfully. The [window reader](../tests/pose_watch.swift) timed out after 4.05 seconds with zero decoded poses in 314 samples. This run provides no playback rate. Only timestamps and decode results were retained.

The original marker used one source pixel per cell. It passed the initial nearest-neighbor check but failed when we simulated bilinear scaling. We now repeat each pixel four times in both directions before PNG encoding. Both versions used the same delay commands. The new frames fit in one packet each (at most 504 base64 bytes).

To repeat the offline check, decode each of the 45 PNGs to grayscale before scaling with bilinear interpolation. Place each resized picture at the bottom right of a black 384 × 240 canvas and pipe the concatenated grayscale bytes to `pose_watch --decode`. At 384 × 240, 380 × 210, 320 × 210, 300 × 190 and 285 × 215, the original decoded 0/225 and the larger version decoded 225/225. We did not observe the actual scaling filter used by Rex.

Include the iPad counter results, app and server versions, and display settings before filing.
