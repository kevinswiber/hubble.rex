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

The measured rates come from the [seven-delay Hubble sweep](tablet-motion.md#seven-delays-on-the-ipad-1600--2160) using 333 × 450 images. The recording showed every intervening pose at both delays. Frame deletion, live uploads and sender stalls were absent. The timing clustered near multiples of 8⅓ ms. The recording alone cannot identify which component scheduled those updates.

## Mac measurement status

Rex for Mac 1.0.2-snapshot.2514 ran the original 52 × 36 counter through both passes and the process exited successfully. The [window reader](../tests/pose_watch.swift) timed out after 4.05 seconds with zero decoded poses in 314 samples. This run provides no playback rate. Only timestamps and decode results were retained.

The original marker used one source pixel per cell. It passed the initial nearest-neighbor check but failed when we simulated bilinear scaling. We now repeat each pixel four times in both directions before PNG encoding. Both versions used the same delay commands. The new frames fit in one packet each (at most 504 base64 bytes).

To repeat the offline check, decode each of the 45 PNGs to grayscale before scaling with bilinear interpolation. Place each resized picture at the bottom right of a black 384 × 240 canvas and pipe the concatenated grayscale bytes to `pose_watch --decode`. At 384 × 240, 380 × 210, 320 × 210, 300 × 190 and 285 × 215, the original decoded 0/225 and the larger version decoded 225/225. We did not observe the actual scaling filter used by Rex.

Measure the revised counter on both viewers before drawing a platform comparison. Include app and server versions, display settings and observed loop times before filing.
