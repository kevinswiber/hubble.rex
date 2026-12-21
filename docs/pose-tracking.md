# Which image followed a pause?

At 60 Hz the next image is due in about 16.7 ms. Suppose the window holds pose 80 for 42 ms. Seeing **81** next means we saw consecutive camera positions at uneven intervals. Seeing **82** next raises a different question. Did Hubble send 81?

`--trace --mark-poses` draws the scheduled camera number into the upper left of each new Filtered image. The [window reader](../tests/pose_watch.swift) measures the number on a Mac. The [comparison](../tests/pose_profile.py) matches the numbers to the sender's `pose_us` values. Neither needs synchronized clocks.

| Sender | Window observations | Result |
| --- | --- | --- |
| 80, 81 | 80, 80, 81 | `consecutive` with one repeat. Measure from the first observation of 80. |
| 80, 82 | 80, 82 | `sender-skip`. Check the [sender gap](rex-profile.md#split-a-sender-gap), including adaptive skips. |
| 80, 81, 82 | 80, 82 | `unsampled`. Hubble sent 81. The viewer or the observer could have missed it. |
| 80, 82, 83 | 80, 83 | `both`. One camera slot was skipped and one sent pose went unobserved. |
| 80, 81, 82 | 80, ?, 82 | `unknown`. A sample was unreadable. Keep that uncertainty even if other numbers match. |

The mark is **diagnostic only**. It changes pixels and compression. Leave it off for visual comparisons, motion checks, bandwidth tests and normal flights. It does not enable feedback or change the frame rate.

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

## Read the comparison

Use files from the **same run**. Numbers restart with every flight. Supply the actual `--fps` and `--speed` if you changed either. The default report shows every jump, unreadable interval and gap longer than 1½ periods on either clock. `--all` includes ordinary steps. A backwards number, a readable number absent from the trace or a non-increasing sample clock invalidates the comparison.

- `sent` counts newly placed composites. `observed` counts distinct readable poses. `before` and `after` in the summary count sent poses outside the observed range. Exclude those edges from any missing-pose calculation.
- Each row names its two camera numbers. `sender_ms` spans their completed placements. `sample_ms` spans their first readable window observations. `next_ms` measures the following window step. A multi-pose interval can span several ordinary sender writes.
- `max_send_ms` is the longest interval between **new composites** inside that span. `max_tick` identifies its closing tick in the trace, taking the earliest in a tie. For instance, three regular 16 ms sends can span 48 ms at the window. Check `max_send_ms` before concluding that Hubble paused. A resize can place an old image again, so a gap between new images can span several batches in the [sender report](rex-profile.md#split-a-sender-gap).
- `repeats` counts extra reads of the earlier number. `unreadable` counts intervening unknown samples. `skipped` counts camera slots absent from the sender and `unseen` counts sent poses without a readable sample between the endpoints.

**Check the following row too.** The unpaced [painter works one image ahead](../rust/terminal/src/bin/hubble-hd/present.rs). In a simulated example, pose 1 is ready when the writer wakes two deadlines late. Hubble sends 1 after a 56 ms hold, then advances to 4 just 10 ms later. The long interval has consecutive poses. The short one contains the jump. Use `--all` to see both neighbors.

These intervals cannot measure absolute latency. A Mac window sample cannot establish what the physical panel showed or what a second viewer saw. [Automatic throttling across viewers](rendering-decisions.md#can-one-pane-adapt-to-three-viewers) still needs feedback from Rex.
