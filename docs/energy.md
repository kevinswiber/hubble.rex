# Energy use in Rex

**First question.** Can a lower frame rate save energy across Hubble, Rex Server and the Mac app without reducing the resolution or removing galaxies? The [automatic cap](rust-field.md#automatic-battery-cap) is opt-in. Viewer attachment and host power are separate signals. A disconnected flight should stay paused regardless of the power source.

## Starting point

The [GPU study](gpu-pipeline.md#power) measured the three processes together. In its desktop comparison, switching to GPU painting reduced their combined CPU power from 3.9 W to 2.9 W. The [memory cost](gpu-pipeline.md#memory) matters when several Hubble processes share a machine. The [viewer checker](native-release.md#live-checker-qualification) measures CPU activity during a pause. It does not measure the energy used by an attached flight.

On 23 December 2026 the Apple silicon Mac had two attached sessions running managed v0.2.0 with `scene=field gpu=1`. The Mac was on AC and the Windows VM was running. We read the two existing processes over 10.04 seconds without changing the viewer or restarting either flight.

| Hubble process | CPU, one core = 100% | CPU power | Final physical footprint |
| --- | ---: | ---: | ---: |
| A | 8.62% | 0.349 W | 490 MiB |
| B | 7.75% | 0.331 W | 480 MiB |

The chip’s GPU counter averaged 1.224 W for **all** GPU users. The CPU columns exclude Rex Server and the viewer. The footprint columns are per process and may include shared resources. Neither the sum of these columns nor the difference between the flights estimates battery savings. This observation suggests testing how cost grows with attached sessions before adopting a separate GPU renderer for every pane.

## First AC comparison in a private terminal

**Try reducing frame rate before reducing resolution.** In this single pair, moving from 60 to 30 Hz cut Hubble’s CPU time per second by 41% and its CPU power by 16%. The peak footprint changed by less than 1%. The frame-rate cap helped even in the busy approach at 23–27 seconds. It did not halve CPU work. Halving the requested rate also doubles the intended time between images, so keep 60 Hz as the desktop reference pending a visible comparison.

| Target | Hubble CPU, 1–29 s | Hubble CPU power | Peak footprint | Hubble CPU, 23–27 s | Fresh images/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| 60 Hz | 17.05% | 0.197 W | 509 MiB | 14.76% | 60.00 |
| 30 Hz | 10.02% | 0.166 W | 506 MiB | 7.80% | 30.00 |

The private terminal ran the installed v0.2.0 Apple silicon executable at 60 then 30 Hz for 30 seconds each on AC. We used [terminal.py](../tests/terminal.py) with `--rust --stats --seconds 30 --pane 108x31x27x55 scene=field seed=3 mode=filtered format=shm gpu=1 scale=0.375` and the corresponding `fps`. Both reported 2916 × 1705 pane pixels, no resizes and no GPU failures. A test reader consumed the shared images. The two existing Rex flights and VM remained in the background.

We sampled the verified child’s [process counters](../tests/rex_pipeline.py) about every 100 ms. For each [measurement window](data/energy-pty.csv), divide the CPU nanoseconds or energy nanojoules by the elapsed nanoseconds for a core fraction or watts, respectively. The first second is excluded to avoid GPU startup. Fresh rates, late intervals and GPU frame counts are whole-flight sender figures. The test covers neither display timing nor the cost of Rex, the GPU or the whole system. Small power differences can depend on scheduling and run order. Do not use the 16% as a battery-life estimate.

## Checking that Rex actually drew the test

We excluded the first AC pair. Rex was frontmost before and after both flights, and Hubble sent 59.88 and 29.82 fresh images per second. Both panes stayed at the initial 640 × 384 and the Mac viewer’s GPU counter stayed at exactly 1,254,924,707 ns across both runs. Two Rex windows overlapped when checked afterward. We could verify the sender, but could not establish which pane was visible.

For this Mac, check during warm-up that the pane has left the startup size and the viewer’s GPU counter advances. Recheck the counter over the measured interval. These checks can reject an inactive viewer but cannot measure displayed frame cadence.

## Foreground AC baseline on 24 December 2026

The [AC measurements](data/energy-ac.csv) cover one 60 Hz flight followed by one 30 Hz flight with managed v0.2.0. Both used the settings below in a 2916 × 1705 pane. Rex was frontmost at both ends of each flight. Its GPU counter advanced during both warm-ups and by another 412 and 234 ms during the respective measurement intervals. All power samples showed AC. Neither flight resized, reported a GPU failure or sent a late fresh frame.

| Fresh images/s | Combined CPU, one core = 100% | Combined CPU power | Chip GPU power | Idle chip GPU power |
| ---: | ---: | ---: | ---: | ---: |
| 60.01 | 97.8% | 2.40 W | 2.29 W | 1.68 W |
| 30.00 | 75.8% | 0.77 W | 2.05 W | 1.60 W |

The CPU columns sum Hubble, Rex Server and the Mac viewer over about 15.6 seconds within each 17-second flight. Rex Server accounted for 1.31 W of the 1.63 W CPU difference. The GPU column includes other applications. This single ordered pair supports testing a frame cap on battery. It cannot establish whole-machine savings or viewer smoothness.

## Matched battery run on 24 December 2026

The [battery measurements](data/energy-battery.csv) used the same executable, settings, pane dimensions, timing and order as the AC baseline. Every power sample showed battery operation. The viewer GPU counter advanced in both warm-ups and by 553 and 241 ms during the measured intervals. Neither flight resized, reported a GPU failure or sent a late fresh frame.

| Fresh images/s | Combined CPU, one core = 100% | Combined CPU power | Chip GPU power | Idle chip GPU power |
| ---: | ---: | ---: | ---: | ---: |
| 60.00 | 97.8% | 2.40 W | 1.93 W | 0.76 W |
| 30.00 | 75.3% | 0.77 W | 1.42 W | 0.66 W |

At 30 Hz the three processes used 68% less CPU power on battery, closely matching the AC result. Rex Server accounted for 1.32 W of the 1.63 W difference. Chip GPU power fell by 0.51 W, with a 0.10 W difference between idle samples. GPU load includes other applications, and the idle readings also varied substantially between AC and battery.

Both comparisons ran 60 Hz first. Neither reached the busy section around 25 seconds or measured a full minute of system load. Keep the current default while testing the reverse order and visible motion before choosing a battery cap.

## Reverse order and whole-machine power on 24 December 2026

We ran 30 Hz first and 60 Hz second for 70 seconds each on AC. The [long AC results](data/energy-ac-long.csv) use the same binary, settings and 2916 × 1705 pane as the short pair. Each flight enclosed one complete macOS telemetry minute. We divided the change in accumulated system load by the change in sample count and converted milliwatts to watts. This includes other work on the Mac. The CPU columns cover Hubble, Rex Server and Rex for about 68.6 seconds. Do not add process or GPU estimates to the system reading.

| Target | System | Combined CPU power | Chip GPU power | Longest sender gap |
| --- | ---: | ---: | ---: | ---: |
| 30 Hz | 25.00 W | 0.99 W | 1.63 W | 43.47 ms |
| 60 Hz | 28.83 W | 2.79 W | 2.07 W | 20.21 ms |

30 Hz used 3.83 W less system power (13.3%) in this pair. Combined CPU power fell 64% with the order reversed. Both flights met their target sender rates with no late frames. Idle GPU power also varied from 1.03 to 1.79 W, so other work could explain part of the system difference. One minute per setting cannot establish a battery-life improvement.

### Motion during the busy section

We ran separate marked flights to keep screen capture out of the power readings. The [window reader](pose-tracking.md) matched numbered poses to sender traces. The [AC intervals](data/energy-ac-busy.csv) group steps by the closing pose, with the end time excluded. The Mac locked before the first 60 Hz observation reached 23 seconds. We discarded that observation and repeated only 60 Hz.

| Seconds 23–27 | Observed poses | Longest sender gap | Longest gap between observed changes | Gaps over 50 ms |
| --- | ---: | ---: | ---: | ---: |
| 30 Hz | 120 of 120 | 35.28 ms | 51.02 ms | 2 |
| 60 Hz | 239 of 240 | 17.70 ms | 28.05 ms | 0 |

Neither sender skipped a pose. At 30 Hz both longer gaps appeared in the window samples despite regular sends. At 60 Hz one pose went unobserved. The reader can miss a displayed pose, and the timestamps cannot establish what a person perceived. The 60 Hz run had tighter spacing. Keep the choice of motion quality separate from the power measurement.

## Reverse order on battery, 24 December 2026

The [battery measurements](data/energy-battery-long.csv) used the same managed executable, image settings and 2916 × 1705 pane as the AC comparison. We used a temporary display sleep assertion during testing because the Mac normally turns the screen off after two minutes on battery. No power settings changed.

| Target | Flight | System interval | System mean | Combined CPU power | Chip GPU power |
| --- | ---: | ---: | ---: | ---: | ---: |
| 30 Hz | 70 s | 60 s | 20.62 W | 0.98 W | 1.46 W |
| 60 Hz | 80 s | 39 s | 25.78 W | 2.79 W | 1.84 W |

**Only 30 Hz has a full battery minute.** In the initial 60 Hz run the telemetry minute opened six seconds later than expected and ended about 0.8 seconds after exit. We excluded it. During the retry, two consecutive telemetry updates inside the flight were 39 seconds apart. The CSV reports the change in accumulated system load divided by 39 samples and 1,000. The full-minute summary correctly rejects this interval. The observed 5.15 W difference is directional because the intervals differ in duration and scene coverage.

The separate process counters cover 68.6 and 78.6 seconds respectively. Combined CPU power fell 65% at 30 Hz, with Rex Server contributing 1.36 W of the 1.81 W reduction. Both rates held their targets without late sender frames. No flight resized or reported GPU failure.

### Battery motion check

The [marked runs](data/energy-battery-busy.csv) used the same method as on AC. No poses were skipped by the sender or missed by the reader during seconds 23–27. Both rates had zero gaps over 50 ms in this section.

| Target | Observed poses | Longest sender gap | 95th percentile window gap | Longest window gap |
| --- | ---: | ---: | ---: | ---: |
| 30 Hz | 120 of 120 | 35.25 ms | 42.69 ms | 49.61 ms |
| 60 Hz | 240 of 240 | 18.63 ms | 24.76 ms | 34.19 ms |

30 Hz preserved the sequence through this busy section. The 60 Hz viewer showed smaller time steps. These samples support trying an opt-in 30 Hz battery cap while keeping resolution and scene detail fixed. They do not establish that the two rates look equally smooth.

## Live charger transitions on 24 December 2026

A local Mac GPU build ran one 50-second flight in a 2916 × 1705 Rex pane with `scene=field seed=3 format=shm gpu=1 scale=0.375 fps=60 battery=1 seconds=50 --trace`. We unplugged once, then reconnected. The [interval summary](data/energy-transition.csv) compares consecutive fresh images in that one process. Times below use the sender clock.

| Change | First interval at the new rate | Camera step | Longest sender gap in this segment |
| --- | ---: | ---: | ---: |
| Started on AC | 0.050 s | 16.67 ms | 19.50 ms |
| Unplugged | 8.050 s | 33.33 ms | 56.12 ms |
| Reconnected | 20.183 s | 16.67 ms | 20.56 ms |

The independent power probe sampled roughly every 450 ms, so these timestamps do not measure exact switch latency. Across 2,632 intervals the camera step matched the scheduled step within 1 µs. No deadlines expired, the worker missed no frames and there were no resizes or shared-memory waits. The 56.12 ms gap ended near 8.27 s. Wake-ups were 49.58 ms apart and the closing write took 6.64 ms. Camera continuity does not guarantee perfectly even presentation. We measured sender timing and confirmed viewer GPU activity without capturing the display.

The Windows implementation uses GetSystemPowerStatus. After the Mac cross-check stopped in libdeflate’s ARM64 C headers, [both builds passed in a Windows VM](native-release.md#v030-candidate-verification). A VM reporting AC cannot verify a physical charger transition.

## Next comparison in Rex

Use the [pipeline harness](gpu-pipeline.md#reproduce) with the same executable, foreground pane, brightness, scene and host load. Keep `scene=field seed=3 format=shm gpu=1 scale=0.375` fixed. Vary only `fps=60` and `fps=30`. Record the actual pane size and power source and reject a resize, a power-source transition, a failed GPU path or a change of foreground viewer.

The [summary script](../tests/rex_pipeline_summary.py) separates means by power source and target FPS as well as renderer, settings group and series. Give each distinct resolution, crowd setting or hardware configuration its own series. It reports `transition` if sampled power readings include both AC and battery, and `unknown` if the source cannot be established. Neither contributes a whole-machine wattage. A short unplug between samples can go undetected. Only compare rows with matching image settings and a stable source.

For another whole-machine comparison, use observed telemetry boundaries inside the flight. The update interval can change on battery. Collect comparable durations and scene coverage in both orders with other loads quiet before estimating a typical saving.

Keep the cap optional. Before considering a default, check physical transitions on a Windows laptop and repeat the Mac comparison across several full power intervals.
