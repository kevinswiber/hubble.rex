# Which image followed a pause?

At 60 Hz the next image is due in about 16.7 ms. Suppose the window holds pose 80 for 42 ms. Seeing **81** next means we saw consecutive camera positions at uneven intervals. Seeing **82** next raises a different question. Did Hubble send 81?

`--trace --mark-poses` draws the scheduled camera number into the upper left of each new Filtered image. The [window reader](../tests/pose_watch.swift) measures the number on a Mac. The [comparison](../tests/pose_profile.py) matches the numbers to the sender's `pose_us` values. Neither needs synchronized clocks.

For a readable clock and a matching trace, [record one iPad flight](#record-one-ipad-flight). For a quick visual check, add `--overlay` alone to a Filtered flight with `mbps=0`. Both marks are optional.

The [smooth iPad run](#what-reached-the-ipad-recording) and the [iPhone run that fell behind](#what-reached-the-iphone-recording) give two examples. Both senders averaged about 30 Hz. The recordings show very different motion.

| Sender | Window observations | Result |
| --- | --- | --- |
| 80, 81 | 80, 80, 81 | `consecutive` with one repeat. Measure from the first observation of 80. |
| 80, 82 | 80, 82 | `sender-skip`. Check the [sender gap](rex-profile.md#split-a-sender-gap), including adaptive skips. |
| 80, 81, 82 | 80, 82 | `unsampled`. Hubble sent 81. The viewer or the observer could have missed it. |
| 80, 82, 83 | 80, 83 | `both`. One camera slot was skipped and one sent pose went unobserved. |
| 80, 81, 82 | 80, ?, 82 | `unknown`. A sample was unreadable. Keep that uncertainty even if other numbers match. |

Both marks are **diagnostic only**. They change pixels and compression. Leave them off for visual comparisons, uninstrumented motion checks, bandwidth tests and normal flights. Neither enables feedback or changes the target frame rate.

**Keep a log of periodic checks.** In the [stored block study](rex-stored.md#when-did-the-gaps-begin-relative-to-the-checks), 34 of 44 long intervals began within 100 ms of the CPU timestamp preceding a window and client check. The reader supplied no sample for over two periods in 33 of those 34. Compare the time between distinct poses with the largest gap between **any two samples**. Record both ends of each query on the reader's clock, keep the safeguards and vary the check schedule across trials.

## How long did one pose repeat?

**Check what the reader saw between two changes.** The first reading of one pose and the first reading of the next give `sample_ms`. The first and last readings of the earlier pose give `repeat_ms`. A single reading gives zero even if a long time passed before the next sample.

| Example | Poses | Sender | Between changes | Span of repeated readings |
| --- | --- | ---: | ---: | ---: |
| [Mac scale test, run 4](data/rex-scale-poses.csv) | 2454 → 2455 | 16.700 ms | 39.405 ms | 0 ms |
| [Mac scale test, run 2](data/rex-scale-poses.csv) | 2122 → 2123 | 16.686 ms | 27.985 ms | 18.942 ms |
| [iPad recording](data/ipad-poses.csv) | 680 → 682 | 68.971 ms | 183.334 ms | 166.667 ms |
| [iPhone recording](data/iphone-poses.csv) | 819 → 821 | 66.656 ms | 3,586.667 ms | 3,570.000 ms |

**Look inside the interval.** The report's `sample_gap_ms` is the largest gap between adjacent timestamps in the original sample stream, including repeated and unreadable markers. For example, a 60 ms transition could be two samples 60 ms apart or four samples 20 ms apart with the first pose repeated. Only the second has readings that show the earlier pose persisted. The compact CSV drops intermediate timestamps, so retain the original samples for this check.

The longest Mac interval in the [scale comparison](rex-profile.md#what-happened-to-the-frame-timing) had no intermediate reading. We can't tell when the image changed during those 39.405 ms. In the second example the reader still saw 2122 after 18.942 ms. The remaining 9.043 ms went by before it read 2123. The phone recording had 215 readings of 819, including the first.

**All twelve phone pauses over a second had repeated readings spanning more than a second.** Those spans ranged from 1.133 to 3.570 seconds. The time from the last repeat to the next readable pose was at most 16.667 ms in every case. No sample inside those twelve intervals was unreadable. This locates the repeats in the recording. A recorder can duplicate frames, so the measurement alone can't tell us what the viewer displayed.

To reproduce the table from an [export](#export-the-matched-poses), work within each run, skipping rows without readings. Subtract the earlier row's `first_us` from its own `last_us` and from the next readable row's `first_us`. Divide both results by 1,000. Check `unknown_before` in the **next** row for any unreadable samples. Exclude repeats after the final matched pose because there is no following change.

## Could sampling alone explain a stutter?

**A perfectly steady source can look uneven in the sample times.** Suppose new images appear at 33.333, 66.667 and 100.000 ms. A reader sees them for the first time at 33.434, 83.333 and 100.100 ms. Its last check before the second change was at 66.633 ms, just 0.034 ms too early. The apparent intervals are 49.899 and 16.767 ms even though the reader never went 16.8 ms without a sample. This is a [regression test](../tests/test_pose_profile.py).

Use `--summary` to check each apparent delay and catch-up against the actual sender times. At 30 Hz the first interval must be at least 41.667 ms and the next at most 25 ms. At other rates the [same test](../tests/flight_profile.py) uses 1¼ and ¾ of a period. The reader needs **four consecutive, readable poses**. The first gives the last reading before the three changes. A missed pose, skipped slot or unreadable sample between changes breaks the comparison.

For each change, take the last old reading and the first new reading. The change could have happened anywhere between them. Subtract the new image's sender time from both ends. If all three ranges overlap, one constant delay could explain that pair. The clocks can have different origins because that shifts all three ranges equally. Count touching ranges as inconclusive and include them among the fits. Check each pair separately.

| Matched observations | Eligible pairs | Apparent delays followed by catch-up | Fit one delay | Largest separation |
| --- | ---: | ---: | ---: | ---: |
| [Mac window](data/rex-poses.csv), 60 Hz sender | 1,452 | 75 | 70 | 1.237 ms at pose 784 |
| [iPad recording](data/ipad-poses.csv), 30 Hz sender | 843 | 101 | 72 | 14.104 ms at pose 43 |
| [Earlier iPhone recording](data/iphone-poses.csv), 30 Hz sender | 328 | 25 | 0 | 2,851.658 ms at pose 813 |

For the Mac, combine consecutive rows of each pose into first and last `window_us` readings. There were no unreadable samples inside that flight. Both mobile recordings already use the [export format](#export-the-matched-poses). The earlier Mac table [below](#what-reached-the-mac-window) counts long intervals above 1½ periods, a different threshold.

**Limits.** A fit leaves sampling as a possible explanation. A separation shows how much the relative timing had to vary, assuming faithful sample timestamps, ordered images and clocks running at the same rate. Delivery, drawing and the recorder itself can each contribute. The marked iPad flight was separate from the [unrecorded placement pairs](tablet-resolution.md#did-steadier-placement-help-on-the-ipad).

## What reached the iPad recording

**The viewer saw smooth motion throughout.** In the [marked run](#record-one-ipad-flight) on 22 December 2026, Hubble sent all 899 camera positions in order. From pose 12 through 898 the sender took 29.532770 seconds and the recording took 29.535000 seconds. The difference grew by just **2.23 ms** over that span. The recording briefly fell behind and caught up. We can't measure the initial delay.

![Hubble sent every pose from 680 to 687 in 234.994 ms. In 233.334 ms the iPad recording showed 680 five times, then 682, 685, 686 and 687.](ipad-poses.svg)

**The biggest repeat came during ordinary writes.** At 22.702 s on Hubble's clock, pose 680 started the stretch above. Hubble sent 681 and 682 after intervals of 35.372 and 33.599 ms. Those writes took 2.288 and 2.600 ms. In the movie, five readings of 680 spanned 166.667 ms. The next number was 682. By 687, the two elapsed times from 680 differed by just 1.660 ms. The chart starts each clock separately. It shows recovery without estimating network latency.

**The biggest sender gap had a different outcome.** Hubble finished placing 246 at 8.259 s after a 57.157 ms interval, then sent 247 just 10.052 ms later. The recording went from 245 straight to 247. Across those two steps Hubble took 67.209 ms and the movie took 66.667 ms. We can't tell whether the display showed 246 between samples.

### Check holds across missing positions

The [four-pose test](#could-sampling-alone-explain-a-stutter) misses the event at 680 because 681 has no reading. Use a second check. For each pair of successive **observed** positions, subtract the sender's time between those same positions from the span of repeat readings of the first one. Include every intervening send. Exclude unreadable intervals and the gap from the final repeat to the next new image. A gap with only one reading of the old image contributes no positive excess.

Three intervals exceeded one extra 30 Hz period (33⅓ ms) in the [iPad timing table](data/ipad-poses.csv).

| Poses | Between sends | Between first readings | Span of repeats | Extra time in repeats |
| --- | ---: | ---: | ---: | ---: |
| 680 → 682 | 68.971 ms | 183.334 ms | 166.667 ms | 97.696 ms |
| 697 → 698 | 35.627 ms | 133.333 ms | 100.000 ms | 64.373 ms |
| 869 → 871 | 66.128 ms | 133.333 ms | 116.666 ms | 50.538 ms |

Each included at least one 50 ms interval between movie samples. A recorder can repeat frames and change the workload. These observations don't tell us which changes were visible in person or where a delay arose.

| Observer | Extra time over one target period | Largest excess |
| --- | ---: | ---: |
| [Mac window](data/rex-poses.csv), 60 Hz | 0 of 1,454 | 2.050 ms |
| [iPad movie](data/ipad-poses.csv), 30 Hz | 3 of 873 | 97.696 ms |
| [Earlier iPhone movie](data/iphone-poses.csv), 30 Hz | 333 of 629 | 3,503.344 ms |

The flights used different settings and capture methods. Use these figures to distinguish an occasional repeat from sustained delay. The threshold is a reporting convention. The viewer's smooth rating is a reason to avoid reducing quality on the strength of an isolated repeat or late frame.

### Check the iPad measurements

The pane stayed at 1600 × 2160 with 390 × 527 images. The [command](../tests/placement.py) used the Filtered field, seed 3, 30 Hz, standard PNG8, scale 0.2925, `crowd=0.5`, immediate placement and no adaptation. The sender reported 30.001 Hz, 91,775,011 upload bytes, 40.3% Hubble CPU, eight long then short pairs and no expired ticks.

- We matched all 1,534 displayable HEVC samples against their presentation timestamps on a 1/600 s clock. Two additional packets carried the discard flag. We read 1,398 markers in order with no unreadable samples inside the match. The 135 samples before it and one after it had no readable marker.
- [The export](data/ipad-poses.csv) contains 887 sends from 12 through 898. The movie showed 874 distinct positions. Thirteen inside the range went unobserved. The first 12 sends lie outside the match. Missing observations cannot establish dropped frames.
- To reproduce the tables, use [`--summary`](#read-the-comparison) at the original rate. From an [export](#export-the-matched-poses), take adjacent rows with readings and skip pairs where the second has nonzero `unknown_before`. Subtract the difference in `sender_us` from the first row's `last_us - first_us`. Count differences strictly greater than one period. The Mac data require grouping window samples by pose first.
- For the chart, align the first readings of 680. The five readings in the movie fell at 0, 16.667, 66.667, 116.667 and 166.667 ms. The remaining dots use first readings through 687. Only the endpoints of a repeat survive in the CSV.

## What reached the iPhone recording

**The recording took 114.53 seconds to cover 29.87 seconds of the flight.** We started each clock on pose 1 and stopped on the first reading of pose 897. By 30 seconds the recording had reached pose 292, just 9.70 seconds into that stretch. The difference grew by **84.67 seconds** overall. This measures how much further the recording fell behind during the flight. We don't know how long the first pose took to arrive.

![The recording reached 9.70 seconds of the flight after 30 seconds, 20.43 after 60 and 26.03 after 90. Hubble and the recording reached pose 897 after 29.87 and 114.53 seconds respectively.](iphone-poses.svg)

**What a pause looked like.** The recording showed pose 819 in 215 consecutive frames spanning 3.570 seconds. The next readable pose, 821, arrived 3.587 seconds after the first 819. The largest gap between successive video timestamps was 18.33 ms. Hubble had sent 820 and 821 in a total of 66.656 ms. In the next 66.7 ms the recording raced through 824, 827, 831 and 833. Those steps covered another 399.8 ms of sender time.

**How far did the recording fall behind over the worst stretch?** From pose 4 to 890, Hubble took 29.534 seconds and the recording took 114.283. The difference of 84.749 seconds was the largest across any pair of matched positions. In [four Mac flights](rex-profile.md#did-detail-change-motion), the largest such difference stayed under 27 ms. The flights used different settings, clients and recording methods. This check distinguishes the timing patterns without assigning a cause.

The effect also occurred between consecutive poses. The recording took 2.902 seconds to move from 812 to 813. Hubble took 33.342 ms. Five of the twelve intervals over a second ended on the very next number. Nine were immediately followed by a step under 25 ms. Short bursts recovered some ground but the delay kept growing overall.

| Between poses 1 and 897 | Hubble, new image placed | iPhone, new number recorded |
| --- | ---: | ---: |
| Distinct poses | 894 | 631 |
| Intervals | 893 | 630 |
| Median | 33.327 ms | 100.000 ms |
| 95th percentile | 35.384 ms | 466.667 ms |
| Longest | 99.860 ms | 3,586.667 ms |
| Over 50 ms | 2 | 393 |
| Over 1 second | 0 | 12 |

**What the sender knew.** Hubble completed 900 ticks, 898 batches and 896 new images in the 30-second test. Both intervals over 50 ms between new images crossed a resize. The two resize batches reused a pose, so the longest interval between *batches* was only 66.111 ms. From pose 64 onward the longest interval between new images was 43.631 ms. Across the twelve pauses over a second the slowest individual send interval was 40.831 ms. Hubble skipped no whole ticks and spent at most 11.861 ms writing on a tick. A controller watching only that writer would have little warning.

**What remains open.** The recording shows older poses playing out long after their local writes. This is consistent with a backlog somewhere after the writer. The local Rex server log contained no new Tailscale `data.connect` requests during the recording window. That check used wall-clock times and cannot verify continuity of an existing stream. We didn't measure network traffic during this run. The 95.13 MB of local image commands and the [earlier network measurement](rex-traffic.md#one-minute-on-an-iphone) describe different things. We can't apportion the delay among the server, network, viewer and recorder. Regular video timestamps can also accompany repeated frames generated by the recording process.

**Decision.** Keep the current settings as a reference. The earlier [unmarked viewing test](rex-profile.md#iphone-follow-up-with-png8) had much milder symptoms. In the [ten-second control](rex-traffic.md#ten-seconds-on-the-iphone), the animation ended close to the timer and outbound traffic promptly subsided. That time the writer itself slowed down. Distinguish a blocked writer from a recording that falls further behind while writes stay fast.

### Check the numbers

On 21 December 2026 we matched a portrait iPhone screen recording to the single 30 Hz Hubble trace in the corresponding time window. The requested flight used the Rust field, seed 3, normal speed, Filtered 0.25 and PNG8. The trace records a 1219-pixel-wide pane with heights 2205, 1215 and 2070. The two size changes occurred at 0.100 and 2.103 s. The camera skipped slots 3, 62 and 63 around those changes. We checked the trace against the 30 Hz grid and every readable number against the trace. Numbers restart at zero, so keep each recording with its own trace.

- The [timing table](data/iphone-poses.csv) includes every new image sent from pose 1 through 897. Sender poses 0 and 898 fall outside the match. `sender_us` measures time since the first matched write. `first_us` and `last_us` measure time since the first matched video sample. To reproduce the chart, plot each readable row's `sender_us` against `first_us` and hold the value until the next row with a reading.
- `reads` includes the first reading. Blank times mean the pose had no readable sample. There are 263 such poses inside the match. A missing observation alone cannot prove a dropped frame. `unknown_before` counts unreadable samples before a new number. All ten were between 61 and 64. The 6,876 readable samples were in order.
- For each clock, subtract consecutive times. Use every sender time and only nonblank first readings from the recording. Use nearest-rank percentiles and exclude repeats of 897 after its first reading. To inspect a long recording interval, check **every** sender interval between the two numbers.
- The original HEVC stream used a 1/600 s clock. All 7,582 decoded video timestamps matched the presentation timestamps of the displayable packets. One final packet carried the discard flag. We retained the original timing, including repeats. Successive video timestamps were at most 25 ms apart inside the matched span. The recording cannot establish when the screen physically refreshed.

## What reached the Mac window

**Every pose from 0 through 1,454 appeared in order.** The observer recorded 66 intervals above 25 ms. Each ended with the very next pose. None exceeded two 60 Hz periods (33⅓ ms). In this flight a long window interval could look like a hitch even though Hubble kept sending regularly.

![The window first showed pose 690 after 28.039 ms. Hubble sent the same step in 16.670 ms. By pose 694 the two spans differed by 0.678 ms.](rex-poses.svg)

**Why the repeated readings matter.** In the longest interval the observer read 689 again 9.542 and 18.720 ms after the first reading. Hubble completed 690 just 16.670 ms after 689. Suppose every sample represented its timestamp exactly and the delay from Hubble to the window was constant. In that case 689 could have lasted only 16.670 ms, even if some samples went missing. Seeing 689 at two instants 18.720 ms apart rules out that simple model. The variability could be in delivery, drawing, capture or timestamping. We can't isolate one of them from these two clocks.

| Intervals between 1,455 matched poses | Hubble placement flush | First readable window sample |
| --- | ---: | ---: |
| Median | 16.666 ms | 16.659 ms |
| 95th percentile | 17.377 ms | 24.944 ms |
| Longest | 17.749 ms | 28.039 ms |
| Over 25 ms | 0 | 66 |
| Under 12.5 ms | 0 | 155 |
| Span from first to last | 24.234172 s | 24.231281 s |

Of those 66 long window intervals, 26 contained at least one extra reading of the previous pose. The other 40 had no intermediate sample. **42 of 66** were followed immediately by a step below 12.5 ms, compared with **113 of 1,387** other intervals with a successor. Both clocks covered almost the same total time. Averages hide this pattern.

**How to check it.** The [matched samples](data/rex-poses.csv) contain one row per readable observation. `sender_us` counts microseconds from the first placement and `window_us` from the first readable observation. Their origins differ. Take the first row of each pose before differencing either column. The 95th percentile uses the nearest rank. To count repeat readings, keep all 1,767 rows. `tick` joins to the original sender trace. No absolute timestamps, client identifiers or screen content are included.

**Conditions.** On 21 December 2026 we ran the renderer from `40326f8` and the reader from `4d7c9e7` on one Mac on AC power. Rex server `1.1.0-snapshot.3640` and Mac app `1.0.2-snapshot.2489` used a 120 Hz display. A temporary foreground pane measured 88 × 31 cells or 2376 × 1705 pixels. The Mac was the owner and sole size requester at both boundaries. We found no occlusion at those checks and made no window queries during the observation.

The 3.75-second warm-up observation matched 222 consecutive poses. The 24.3-second observation then covered the start of a 24.8-second field flight at seed 3, normal speed, Filtered 0.375, 60 Hz, detail 2, shared RGB (686 × 492), no throttling. The observer started first. Ten setup samples preceded the first readable pose. There were no unreadable samples inside the matched interval. The sender placed 1,485 fresh images in total. The final 30 fall outside the observation by design.

**Decision.** Keep the current rate and camera settings. This one marked Mac flight didn't reproduce the [longer pauses on the phone](rex-profile.md#an-iphone-viewing-the-full-field). For those, measure the affected viewer. A window sample cannot establish a physical refresh time or explain a burst of remote reconnects.

## Verify the reader offline

Run from the repository root on a Mac with Swift and the [Rust binary](rust-flight.md#try-it) built. The commands below need no screen access. The mock terminal checks each newly placed image against the trace, fitting its width to 384 samples and keeping the cell shape. It crops or pads below the mark. The last case delays a shared image and changes the pane size.

```fish
set lab (mktemp -d)
swiftc -O -parse-as-library tests/pose_watch.swift -o "$lab/pose_watch"
env POSE_WATCH="$lab/pose_watch" python3 tests/test_pose_profile.py
set check python3 tests/terminal.py --rust --check-trace --check-marks "$lab/pose_watch"
$check --seconds 1.15 --pane 108x31x27x55 scene=field seed=3 format=shm
$check --seconds 1.25 --pane 53x49x23x45 scene=field seed=3 fps=30 scale=0.25 format=png8
$check --seconds 1.45 --pane 128x36x8x16 --shm-reader delay --resize 96x27 scene=field seed=3 fps=37 speed=0.37 format=shm
```

On 21 December 2026 these checks matched 54 of 54, 30 of 30 and 41 of 41 placements. The last run included a 135.343 ms gap with three waits for shared memory. The PNG8 run used the iPhone pane dimensions on a simulated terminal. Neither test measures the phone's display.

The [painter](../rust/terminal/src/bin/hubble-hd/paint.rs) numbers the camera grid from zero using the rounded tick period and `speed`. Repainting at a new size preserves the number. Alternating Kitty image IDs cannot identify a pose. The trace stores the first 3,600 ticks. Use a short run with `mbps=0`. The painter omits marks beyond slot 65,535 or below a 56 × 12 raster.

Two white bars frame 16 number bits and an eight-bit check value. The second data row inverts the first. Low contrast, broken pairs, an invalid check or multiple candidates return `?`. A check byte cannot rule out every false match. In a separate synthetic sweep with fractional offsets and softened edges at 384 × 240, all 990 cases at the nine tested pitches from 2.5 to 5.25 pixels per cell decoded correctly. At two pixels per cell only 57 of 110 decoded. The other 53 returned `?`. Enlarge the pane if the reader loses the mark.

## Observe a dedicated Mac window

Use a single foreground Rex window, one visible test pane and an existing screen recording permission. The reader won't request permission. Give the temporary session a unique label beginning with `Hubble profile `, such as `Hubble profile pose-test`. Verify that the label appears in the window title. Keep private content, other viewers, idle savers and recurring [window checks](rex-traffic.md#what-follows-a-pause) out of the test window.

The reader expects the numeric macOS window ID, the test label and a duration in seconds. The ID differs from the Rex tab ID. Run this in the test pane with `lab` from the offline check.

```fish
set label 'Hubble profile pose-test'
set win (/usr/bin/osascript -l JavaScript -e '
ObjC.import("CoreGraphics")
function run(args) {
    const list = $.CGWindowListCopyWindowInfo(17, 0)
    const wins = ObjC.deepUnwrap(ObjC.castRefToObject(list)).filter(w =>
        w.kCGWindowLayer === 0 && w.kCGWindowOwnerName === "Rex" &&
        (w.kCGWindowName || "").includes(args[0]))
    if (wins.length !== 1) throw Error("Expected one matching Rex window")
    return String(wins[0].kCGWindowNumber)
}' "$label")
and "$lab/pose_watch" "$win" --check-window
```

Wait for `Rex window filter ready`. This check constructs the filter without starting a capture. On macOS 27.2.1 two early attempts aborted inside `SCContentFilter` with `CGS_REQUIRE_INIT` before the flight started. Reading the screen list and main display bounds first fixed it. Testing the decoder or supplying an invalid window ID never reached that call.

Start the observer first. Launch the flight when it reports `ready` and leave a short tail so the marked images outlast the observation. This example uses fresh output paths. Use a new `lab` for another run.

```fish
python3 -c '
import subprocess, sys
from pathlib import Path
lab, win, label = sys.argv[1:]
out = Path(lab)
with (out / "samples.csv").open("xb") as samples, (out / "flight.csv").open("xb") as trace:
    with subprocess.Popen([out / "pose_watch", win, label, "24.3"],
                          stdout=samples, stderr=subprocess.PIPE) as reader:
        if reader.stderr.readline().strip() != b"ready":
            raise SystemExit("Check the window, focus, title and permission")
        subprocess.run(["./rust/target/release/hubble-hd", "scene=field", "seed=3", "format=shm",
                        "seconds=24.8", "--trace", "--mark-poses"], stderr=trace, check=True)
        if reader.wait():
            raise SystemExit(reader.stderr.read().decode() or "Interrupted observation")
' "$lab" "$win" "$label"
and python3 tests/pose_profile.py "$lab/flight.csv" "$lab/samples.csv"
```

The reader processes complete ScreenCaptureKit frames from that window at 384 × 240 and requests up to 120 samples/s. It keeps only sample timestamps and numbers. It checks the window at both ends, listens for app deactivation and stops after losing the mark. Treat a nonzero exit as an interrupted observation, even if the CSV contains useful rows. Brief switches between Rex windows or an occlusion between checks can escape detection.

## Record one iPad flight

In a portrait Rex pane on the iPad, start screen recording just before this command. Keep the upper corners visible and avoid capturing other work or notifications. Use an unmetered link. Stop the recording after the marked picture disappears. Preserve the original MOV or MP4 and note whether motion looked smooth in person.

```fish
python3 tests/placement.py --mark-ipad
```

The [helper](../tests/placement.py) runs the [release build](rust-field.md#run-it) once for 30 seconds at the [preferred iPad settings](rust-field.md#viewing-from-an-ipad) with seed 3, immediate placement and no adaptation. It prints the name of a new private `rust/target/ipad-*.csv` on the sender after exit. It leaves screen recording to the viewer and keeps the trace local. Match that file to its own recording. Pose numbers restart on every flight.

- **Upper right.** The amber `P00812` means camera slot 812, counting from zero. The white `00:27.035` means the sender had spent 27.035 seconds since starting its first paint. The [renderer](../rust/terminal/src/bin/hubble-hd/paint.rs) samples a monotonic clock after painting the scene and before encoding it. A repaint can keep the same pose number. On a tiny raster the [readout](../rust/terminal/src/bin/hubble-hd/overlay.rs) disappears if it would cover the marker.
- **Upper left.** The two bars and binary rows encode the same pose number for the [movie importer](#match-a-phone-recording). The trace gives the later placement flush time. Use those two sources for analysis. The overlay is part of the image and freezes with it.
- **Recording timeline.** Its timestamps let us measure repeated images and changes in relative delay. We don't need the tablet and Mac to agree on the time of day. We still lack absolute one-way latency and the physical refresh time of the screen. A recorder can introduce repeats or change the workload.

For a local check, a simulated 1600 × 2160 terminal received 39 marked 390 × 527 PNG8 images. All 39 checksums and camera numbers matched the trace. In a second short run the helper saved its trace on key dismissal. We scaled those 39 images into a synthetic portrait H.264 clip with two samples per pose. The importer recovered all 78 readings in order. This checks the tools independently of Rex and the network.

## Match a phone recording

This is how we matched [the iPhone flight](#what-reached-the-iphone-recording). Allow time for playback to finish, even after the sender's timer expires. Stop recording when the last marked image disappears.

For a brief comparison, view a dedicated Rex pane from the phone and keep unrelated content and notifications out of the recording. Record only the test on the affected device. Run the marked flight in that pane. The sender trace stays on the server host.

```fish
set trace (mktemp)
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.25 format=png8 seconds=30 --trace --mark-poses 2>$trace
python3 tests/flight_profile.py "$trace" --check-poses 30 1 --gaps-above 50
```

To compare locally, preserve **each source frame's timestamp**. A video exported at a fixed frame rate can duplicate or drop images. Dividing a frame index by the advertised rate loses exactly the timing we need. Screen recording can also change performance.

On the Mac, use the [offline reader](#verify-the-reader-offline) and FFmpeg with `ffprobe` on the path. The [movie importer](../tests/pose_movie.py) accepts a local portrait MOV or MP4. Set `movie` to the original recording and keep the clip and trace outside the checkout.

```fish
set movie /path/to/recording.MP4
python3 tests/pose_movie.py "$movie" "$lab/pose_watch" > "$lab/samples.csv"
and python3 tests/pose_profile.py "$trace" "$lab/samples.csv" --fps 30 --summary
```

The importer fits the width to 384 samples and keeps the top 240 rows. Keep the mark and its dark margin visible near the upper left. The Swift reader decodes small batches of grayscale pixels in memory. FFmpeg passes through each frame. The importer checks the decoded timestamps against the displayable packets in presentation order and rejects a mismatch. The CSV contains only `sample_us,pose`, including repeats and `?` for unreadable samples. The movie import needs no live screen capture permission. Hubble itself has no FFmpeg dependency.

## Export the matched poses

To audit timing or compare repeated flights, save one row per sent image from the first readable camera position through the last, inclusive. This example uses the 60 Hz Mac trace. For the phone example, substitute `"$trace"` for `"$lab/flight.csv"` and add `--fps 30`.

```fish
python3 tests/pose_profile.py "$lab/flight.csv" "$lab/samples.csv" --csv > "$lab/poses.csv"
```

- `pose` is the camera position. A position skipped by the sender has no row. A sent position the reader missed has a row with zero `reads` and blank observation times.
- `sender_us` measures time since the first matched placement. `first_us` and `last_us` measure time since the first matched reading on the observer's own clock. Difference successive times **within** each clock. Subtracting one clock from the other can't give end-to-end latency.
- `reads` includes repeats. `unknown_before` counts unreadable samples since the first reading of the previous distinct position, including those between repeats. It excludes samples outside the matched range.

The [Mac detail comparison](rex-profile.md#did-detail-change-motion) adds a run number and restricts all four [exports](data/rex-detail-poses.csv) to the same camera range. Check both gaps in time and gaps in coverage. The one missing observation occurred during a short interval.

## Read the comparison

Use files from the **same run**. Numbers restart with every flight. Supply the actual `--fps` and `--speed` if you changed either. The default report shows every jump, unreadable interval and gap longer than 1½ periods on either clock. `--all` includes ordinary steps. A backwards number, a readable number absent from the trace or a non-increasing sample clock invalidates the comparison.

- `sent` counts newly placed composites. `observed` counts distinct readable poses. `before` and `after` in the summary count sent poses outside the observed range. Exclude those edges from any missing-pose calculation.
- `sender_span_ms` and `sample_span_ms` cover the same endpoint poses. `span_delta_ms` subtracts the sender span from the observed span. Use `--summary` to see these spans in place of the individual rows. A positive difference means the observer fell behind over that stretch.
- `max_span_delta_ms` in `--summary` finds a slowdown even if playback later catches up. For each readable row of the [export](#export-the-matched-poses), compute `first_us - sender_us` and subtract the lowest difference seen so far. The largest increase, divided by 1,000, is the extra time the observer took across `delta_poses`. The report gives zero and `-` if there was no increase. Run this calculation separately for each flight.
- `bracketed_pairs` counts [eligible pairs](#could-sampling-alone-explain-a-stutter). Of these, `sample_recoveries` counts long then short steps in the first readings. `constant_delay_fits` counts how many of those allow one offset. `max_separation_us` is the largest positive difference between the latest lower bound and earliest upper bound. `separation_pose` names the middle pose of that pair, or `-` if none had a positive separation.
- `repeat_checks` counts [readable steps including jumps](#check-holds-across-missing-positions). `repeat_excess_gt_period` counts steps where the repeat span exceeded the sender interval by more than one period at the target rate. `max_repeat_excess_us` and `repeat_excess_poses` give the largest positive excess and its endpoints, or zero and `-` if none.
- Each row names its two camera numbers. `sender_ms` spans their completed placements. `sample_ms` spans their first readable window observations. `next_ms` measures the following window step. A multi-pose interval can span several ordinary sender writes.
- `sample_gap_ms` uses the same endpoints as `sample_ms`. It can be large even when both endpoints have the same number of readings as usual. `sample_gap_max_ms` in `--summary` gives the largest such gap in the matched span. Both exclude samples before the first match and after the first reading of the final pose.
- [`repeat_ms`](#how-long-did-one-pose-repeat) spans the first and last observations of the earlier number. Check `unreadable` for holes between observations. In `--summary`, `repeat_max_ms` gives the longest such span and `repeat_gt_1s` counts spans strictly over a second. Compare with `sample_max_ms` and `sample_gt_1s` to see how much evidence of repetition the reader collected. The two maxima can come from different steps.
- `max_send_ms` is the longest interval between **new composites** inside that span. `max_tick` identifies its closing tick in the trace, taking the earliest in a tie. For instance, three regular 16 ms sends can span 48 ms at the window. Check `max_send_ms` before concluding that Hubble paused. A resize can place an old image again, so a gap between new images can span several batches in the [sender report](rex-profile.md#split-a-sender-gap).
- `repeats` counts extra reads of the earlier number. `unreadable` counts intervening unknown samples. `skipped` counts camera slots absent from the sender and `unseen` counts sent poses without a readable sample between the endpoints.

**Check the following row too.** The unpaced [painter works one image ahead](../rust/terminal/src/bin/hubble-hd/present.rs). In a simulated example, pose 1 is ready when the writer wakes two deadlines late. Hubble sends 1 after a 56 ms hold, then advances to 4 just 10 ms later. The long interval has consecutive poses. The short one contains the jump. Use `--all` to see both neighbors.

These intervals cannot measure absolute latency. A Mac window sample cannot establish what the physical panel showed or what a second viewer saw. [Automatic throttling across viewers](rendering-decisions.md#can-one-pane-adapt-to-three-viewers) still needs feedback from Rex.
