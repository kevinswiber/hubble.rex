# Hubble Cadence

Can a native iOS view keep the requested counter rate on the same devices as the [Rex test](../../docs/rex-cadence.md)? This diagnostic bundles the exact 45 PNGs from that test. It uses UIKit, a display link and in-memory images. There is no terminal, Kitty parser, network client or Rex dependency.

## Record a comparison

1. Keep the same display and power settings as the Rex recording. Use a full-screen portrait window. Start screen recording, open Hubble Cadence and tap **Start** once.
2. Leave it in front for 36 seconds. Each pass holds 00 for a second, then plays for eight seconds. The counter wraps from 44 to 00. A size change or loss of focus interrupts the run.
3. Wait for **Updates / callbacks** and record the four rows. Stop recording, then tap **Share CSV** to save the trace before restarting or closing the app. The trace stays on the device unless you share it.

| Pass | Delays in ms | Clock |
| --- | --- | --- |
| 1 | 33, 33, 34 | Fixed timeline |
| 2 | 25 | Fixed timeline |
| 3 | 33, 33, 34 | Reset delay |
| 4 | 25 | Reset delay |

Fixed timeline adds each delay to the scheduled deadline. Late callbacks can skip poses to catch up. Reset delay adds each delay to the callback's target timestamp and advances at most one pose per callback. It discards excess time on every change. Both use the default [CADisplayLink](https://developer.apple.com/documentation/quartzcore/cadisplaylink) policy. The probe does not request a specific refresh rate or opt into high frame rates on iPhone.

The summary shows changes submitted per second and callbacks per second during the sampled span. Neither number proves a frame reached the screen. The CSV records callback time and target time in local monotonic seconds, elapsed target time since the end of the opening hold, absolute step, visible counter requested and Low Power Mode. Fit the recording separately from the first visible 01 as in the Rex test. Compare changes, missed numbers, holds and loop periods. Compare a CSV-only run if recording may alter callback timing.

If the fixed clock reaches 30/40 fps and the reset clock slows down, native scheduling alone can produce drift. A similar rate does not identify Rex's implementation. If both are accurate, investigate the viewer path. If both are slow, check the callback trace against the recorded images before blaming the terminal or link.

## Run on a paired device from Xcode tools

Build 2 also supports a hands-free run. Only use this with an unlocked, available device and permission to record the whole screen. Quit the probe before starting so the new process receives its launch environment. Keep the recording and CSV private.

```fish
set device "iPad"
set run_id (uuidgen)
set output (mktemp -d)
set bundle dev.swiber.hubble.cadence
xcrun devicectl device process launch --device "$device" -e (printf '{"CADENCE_RUN_ID":"%s"}' "$run_id") "$bundle"
and sleep 1
and xcrun devicectl device capture screenrecording --device "$device" --duration 48 --destination "$output/recording.mp4"
and xcrun devicectl device copy from --device "$device" --domain-type appDataContainer --domain-identifier "$bundle" --source "Documents/cadence-$run_id.csv" --destination "$output/native.csv"
```

Use the paired device name from `xcrun devicectl list devices`. A valid UUID schedules a single start ten seconds after the view appears. A manual start or interruption cancels the pending start. Only a completed automatic run writes the named file. The app does not record the screen itself. The display-link trace and video have independent time origins. Compare the counter sequence and transition intervals before drawing conclusions about playback.

## Check a trace offline

From the worktree root, point the standard-library Python analyzer at the exported CSV.

```fish
python3 tests/ios/analyze.py ~/Downloads/cadence.csv
```

The analyzer checks all four passes, verifies the pose and step sequence against the app scheduler, then reports the app summary and a separate fit to target timestamps. The fit starts at the first change and omits repeated samples. Skipped steps can make step rate exceed visible updates. A trace missing more than 100 ms at either end of a pass is rejected for comparison. Inspect such a trace separately for interruption or startup delay.

The extra 0.5 ms is an offline sensitivity check on the recorded callback grid. It does not estimate Rex overhead. The original iPhone trace reproduced all 1,920 scheduled samples and the four on-screen summaries. The replay also agreed with the Swift check at ideal 60 and 120 Hz.

## Rebuild

Use XcodeGen and Xcode with an iOS 18 or newer destination. From this directory:

```fish
python3 -B prepare.py
xcodegen generate
swiftc App/Schedule.swift check.swift -o (pwd)/check-clock
./check-clock
```

Select your local development team and a unique bundle identifier in Xcode before running on devices. The generated project and PNGs are ignored. Do not commit signing configuration. The deterministic check covers ideal 60 and 120 Hz callbacks, mixed delays, exact deadlines and catch-up after a stall. For example, at an exact 60 Hz the reset policy needs 2, 2 and 3 ticks for 33/33/34 ms, about 25.71 fps. That alone does not explain the iPhone's observed 19.99 fps.

The initial development build used Xcode 27.3 and XcodeGen 2.49.1. One unsigned build caught a selector conflict, corrected before Swift 6 type-checking and one signed Release build. Signature and bundle contents passed verification. Xcode warned about iPad multitasking orientations. Use portrait full screen for this experiment. Installation was verified on both devices. The [iPhone recording and CSV](../../docs/rex-cadence.md#native-iphone-control) confirm all four passes. The [iPad recording and CSV](../../docs/rex-cadence.md#native-ipad-control) cover an automated build 2 run in landscape.
