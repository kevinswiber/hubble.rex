# Does the GPU painter hold up in the saver?

**Yes, for the saver on its own.** With `gpu=1` the saver used 18 to 22% of one core at the desktop settings, where it used 33 to 35% without it. At the phone settings it used 16 to 19%, where it used 24 to 30%. That is 13 points saved on average at the desktop settings and 9 to 13 at the phone settings.

**With Rex it saved more than these runs led us to expect.** The saver ran hotter here than it does with Rex, so [we predicted about 10 points](#what-to-do-next) there. [The pipeline flights](gpu-pipeline.md) then measured 17 points at the desktop settings and 9 at the phone settings.

**The prototype's two slow spots are gone.** The first GPU frame took 2.4 to 7.9 ms, where it took 12 to 90 ms. No portrait's texture is made inside a frame. In the paced flights no frame's job took longer than a frame period with `gpu=1`.

**It hands over and back.** The CPU paints until the device is ready, which took 36 to 172 ms in the timed runs. A device that fails hands the same frame back to the CPU. A frame that runs out of time goes back without waiting for the GPU.

**These runs don't measure what decides it.** [The stop rule](gpu-painter.md#what-to-do-next) is about the whole pipeline and power. These runs had no Rex server and no viewer, and nothing read power. A virtual machine also ran on the test machine throughout. [The pipeline flights](gpu-pipeline.md) measured both afterwards, and the stop rule didn't trigger.

It has costs. The saver's peak resident memory rose by 33 to 41 MiB, and [its footprint by about 450 MiB](gpu-pipeline.md#memory). The stages after painting used more CPU for the same work. A few more frames sat idle for a while.

## What the trial is

`gpu=1` is a field setting, off by default. It needs a build with the `gpu` feature. Without the feature the saver links no GPU code and rejects `gpu=1`. [The comparison](gpu-painter.md) explains what the GPU draws and how close its pixels are.

```fish
cargo build --release --locked --features gpu --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd
set hd "$PWD/rust/target/release/hubble-hd"
$hd scene=field seed=3 gpu=1 --stats
```

With `gpu=1` the saver does five things.

1. **It starts on the CPU.** A thread of its own asks for the adapter and the device, builds the four pipelines and draws one small frame through each. The frame thread never waits for that. It looks once per frame and paints on the CPU until the device is there.
2. **It keeps each texture with the image it mirrors.** A galaxy's portrait holds its own texture, and so does each gas sheet. When the journey drops a portrait, its texture goes too. The prototype kept every texture for the whole run.
3. **The portrait worker makes a portrait's texture.** It converts the portrait to RGBA, hands it to the GPU and submits it before the frame thread sees the portrait. If the device is still on its way, the worker waits up to two seconds for it. After that the portrait goes on without one, and the frame that first draws it makes its texture.
4. **Small textures are made in the frame that first draws them.** These are the sky's fixed images and each galaxy's 96-pixel preview. The saver counts them and the time they take.
5. **A failed frame goes back to the CPU.** There is no usable device when the system offers no adapter, when the adapter renders on the CPU, or when the device thread fails. A frame fails when the device reports an error, is lost, panics inside wgpu, or keeps the painter waiting more than 500 ms. In each case the CPU paints that frame and every later one. The saver doesn't try the GPU again. It doesn't wait for the GPU to finish either.

The CPU painter stays the reference. GPU frames differ from CPU frames by a few levels, so the fixed profiles and their checksums still run on the CPU.

`--stats` adds six fields when `gpu=1`.

| Field | Meaning |
| --- | --- |
| `gpu_frames` | Images painted on the GPU, including any the saver then discarded. The CPU painted the rest. |
| `gpu_ready_ms` | From the painter's start until the device could paint. |
| `gpu_wait_ms` | How long the painter waited for the GPU to finish those frames, in total. A waiting thread uses no CPU, so no CPU figure shows this. |
| `gpu_loads`, `gpu_load_ms` | Textures made inside a frame, and the time that took. |
| `gpu_failed` | 0 while the GPU paints or is on its way. 1 for no usable device. 2 for a device that failed. |

`--trace` gains `gpu_frames`, `gpu_loads`, `gpu_load_us` and `gpu_wait_us` as running totals. They are in every build and read zero without `gpu=1`.

## Does it hand over and back?

**Yes.** [One test](../rust/terminal/src/bin/hubble-hd/field/tests/gpu.rs) flies a field with the trial on beside a field without it, through 104 poses a quarter of a second apart.

- **Before the device is ready** the trial's frame has the same checksum as the CPU-only field's.
- **On the GPU** its frames stay within 5 levels of the CPU's at all 100 poses. At most 0.013% of a frame's channels differ by more than 2 levels. The test allows 8 levels and 1%.
- **Every portrait reached its first frame with its texture made.**
- **After a failure** the test destroys the device. The frame that meets the failure has already walked the field once for the GPU. The CPU walks it again and paints the same frame as the CPU-only field, and so do the next three. `gpu_failed` reads 2 and the portrait worker stops making textures.

The test finishes each portrait before the pose that needs it, so it doesn't exercise the worker's timing. The flights below do.

**A late frame doesn't wait for the GPU.** [A second test](../rust/terminal/src/bin/hubble-hd/gpu.rs) queues about a quarter of a second of GPU work and then gives the next frame no time. The frame went back to the CPU after 0.1 ms, while the GPU needed another 229 to 245 ms. The portrait worker wasn't held up either.

**Review found this one.** As first built, a frame that ran out of time let go of the device, and wgpu waits for the GPU to finish when the last queue goes. The reviewer measured a third of a second and a full second of that wait with work queued. The saver now keeps a failed device until it exits. The test fails without that.

A third test covers a host with no device. It needs no GPU.

**One failure isn't caught.** On Metal, wgpu doesn't report a command buffer that fails to run. Such a frame would be shown with whatever the readback buffer held. We read this in wgpu's source and didn't trigger it.

## The saver's frame job, paced

**The GPU path saved 17.5 and 16.9 points of a core at the desktop settings and 11.7 and 13.2 at the phone settings.** That is 2.9 and 2.8 ms per frame at 60 Hz and 3.9 and 4.4 ms at 30 Hz.

This test runs the job the saver's worker runs for every frame. It paints, encodes and hands back the upload. Portraits come from their own thread, and with `gpu=1` the device arrives while the flight is under way. Nothing is written to a terminal. It flies 45 seconds with `gpu=0`, then 45 with `gpu=1`, or the other way round. The CPU figure is the whole process from the start of a frame to the next tick, so it counts the portrait worker, the device thread and Metal's threads. p95 and p99 are the nearest ranks.

| Flight | Setting | CPU per frame, mean | p95 | p99 | Share of one core |
| --- | --- | ---: | ---: | ---: | ---: |
| Desktop at 60 Hz, CPU first | `gpu=0` | 5.67 ms | 10.21 ms | 21.15 ms | 34.0% |
| | `gpu=1` | 2.75 ms | 4.34 ms | 21.14 ms | 16.5% |
| Desktop at 60 Hz, GPU first | `gpu=0` | 5.61 ms | 9.19 ms | 21.67 ms | 33.7% |
| | `gpu=1` | 2.80 ms | 3.72 ms | 20.77 ms | 16.8% |
| Phone at 30 Hz, CPU first | `gpu=0` | 9.12 ms | 12.54 ms | 39.79 ms | 27.4% |
| | `gpu=1` | 5.23 ms | 6.73 ms | 37.02 ms | 15.7% |
| Phone at 30 Hz, GPU first | `gpu=0` | 9.06 ms | 12.55 ms | 38.89 ms | 27.2% |
| | `gpu=1` | 4.65 ms | 5.58 ms | 36.78 ms | 13.9% |

The desktop flights use a 2916 × 1705 pane at a 0.375 scale with the shared-memory transfer. The phone flights use a 1219 × 2070 pane at 0.21875 with PNG8. [The rows](data/gpu-trial-flight.csv) hold every frame.

**p99 is the portrait worker.** It paints each portrait on its own thread. While it runs, it adds up to a whole frame period of CPU to every frame it overlaps. It overlapped 111 to 124 of the 2,700 desktop frames and 56 to 61 of the 1,350 phone frames, with either setting. We count a frame as overlapping when other threads used more than 5 ms of CPU during it.

**The first GPU frame's spike is gone.** The device was ready in time for frame 3 and frame 1 at the desktop settings and frame 4 and frame 0 at the phone settings. The CPU painted the frames before those. The first GPU frame's job took 2.8 and 2.4 ms at the desktop settings and 5.2 and 7.9 ms at the phone settings, encoding included. In the prototype the first frame took 12 to 90 ms. The device thread now draws a small frame through every pipeline before it hands the device over. Three of the four were ordinary frames for their flight. The 7.9 ms one was above its flight's p99 of 6.7 ms. It was that flight's frame 0, and frame 0 took 6.7 to 9.2 ms in the phone flights whichever painter had it.

**No texture as large as a portrait was made inside a frame.** Each flight made 27 textures inside frames, 17 of them in the first GPU frame. All 27 together took 3.5 to 4.8 ms. They are the sky's fixed images and the galaxies' previews. The prototype's worst frames were the ones that met a new portrait, at up to 14 ms of CPU.

### How long does a frame wait for the GPU?

**About 0.8 ms on average, and never more than 6.9 ms.** The frame thread sleeps while the GPU draws and copies the frame. That time uses no CPU, so the CPU figures above don't show it. It still counts against the deadline.

| Flight | Wait per GPU frame, mean | p99 | Longest | Job's elapsed time, mean | p99 | Longest |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Desktop, CPU first | 0.85 ms | 1.79 ms | 6.86 ms | 2.45 ms | 4.49 ms | 10.17 ms |
| Desktop, GPU first | 0.81 ms | 1.39 ms | 3.00 ms | 2.52 ms | 4.38 ms | 14.39 ms |
| Phone, CPU first | 0.83 ms | 2.12 ms | 6.68 ms | 4.33 ms | 8.06 ms | 13.28 ms |
| Phone, GPU first | 0.70 ms | 1.47 ms | 6.65 ms | 3.70 ms | 6.66 ms | 11.22 ms |

With `gpu=0` the job's elapsed time averaged 5.0 ms at the desktop settings and 7.9 to 8.0 ms at the phone settings. Its longest were 18.8 and 14.8 ms at the desktop settings and 17.6 and 17.0 ms at the phone settings. Two desktop jobs took longer than the 16.7 ms period with `gpu=0`. None did with `gpu=1`.

**More GPU frames sat idle for a while.** A job sat idle for more than 3 ms beyond its own CPU time on 10 and 16 desktop frames with `gpu=1` against 5 and 3 with `gpu=0`. At the phone settings it was 27 and 16 against 12 and 10. Over the four flights the GPU wait was 46% of that idle time, from 26% to 72% by flight. We didn't find where the rest went. By the rule above none of those frames overlapped the portrait worker. One came close. In the first desktop flight a frame sat idle for 7.6 ms with 4.6 ms of CPU on other threads, and its neighbours had 10 to 20 ms. A thread that sleeps once more per frame has one more chance to wake late, and that is our guess.

## The whole saver in a test terminal

**In the first eight runs the saver used 14.4 fewer points of a core at the desktop settings and 9.3 fewer at the phone settings.** Here the whole saver runs: its clock, its worker, the encoder and its writes. The [test terminal](../tests/terminal.py) plays a terminal in a pty, answers the probes and reads what the saver sends. It checked every image in the desktop runs. The timed phone runs skipped the image checks, and the traced phone runs below made them. Each run lasts 45 seconds. The runs went in this order.

| Run | Settings | Load before | Saver CPU, one core | Fresh images/s | Longest gap | Peak memory | Painted on the GPU | Device ready | Wait per GPU frame |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | Desktop, `gpu=0` | 17.33 | 34.80% | 60.00 | 26.5 ms | 92 MiB | | | |
| 2 | Desktop, `gpu=1` | 13.59 | 19.03% | 59.89 | 46.8 ms | 125 MiB | 2,684 of 2,693 | 144.4 ms | 0.82 ms |
| 3 | Desktop, `gpu=1` | 9.20 | 20.20% | 60.00 | 26.3 ms | 130 MiB | 2,694 of 2,697 | 39.5 ms | 0.90 ms |
| 4 | Desktop, `gpu=0` | 6.85 | 33.29% | 59.96 | 52.2 ms | 93 MiB | | | |
| 5 | Phone, `gpu=0` | 5.87 | 28.77% | 29.98 | 65.5 ms | 85 MiB | | | |
| 6 | Phone, `gpu=1` | 4.91 | 19.05% | 30.00 | 46.7 ms | 126 MiB | 1,345 of 1,348 | 71.5 ms | 0.88 ms |
| 7 | Phone, `gpu=1` | 4.50 | 15.50% | 30.00 | 65.0 ms | 123 MiB | 1,347 of 1,349 | 36.0 ms | 0.87 ms |
| 8 | Phone, `gpu=0` | 8.02 | 24.35% | 30.00 | 37.0 ms | 90 MiB | | | |

All eight passed the terminal's checks and ended with `gpu_failed=0`. [The runs as a file](data/gpu-trial-runs.csv) add the saver's other counters.

**Desktop: 34.0% without and 19.6% with, on average.** The two pairs saved 15.8 and 13.1 points. **Phone: 26.6% without and 17.3% with.** The two pairs saved 9.7 and 8.9 points. The phone runs spread more. Two runs of the same setting differed by 3.6 and 4.4 points.

**We can't tell the settings apart on pacing.** In these desktop runs the saver had 2 and 1 gaps over 25 ms without the GPU and 5 and 3 with it. The test terminal waited more than 25 ms for a frame 2 and 2 times without and 10 and 4 times with. In the traced pair below, its reader's longest interval was 22.2 ms without and 33.5 ms with. Each of those pairs leans toward `gpu=1`. [The later runs](#seven-later-desktop-runs) had one run without the GPU, with 7 gaps, and six with it, with 2 to 10. Over the eleven timed desktop runs the saver averaged 5.0 gaps with the GPU and 3.3 without, and only three ran without. That is a lean and not a result. Counting gaps in the pipeline measurement would settle it. The longest gap shows nothing either: 26.5 and 52.2 ms without and 46.8 and 26.3 ms with.

**The phone runs show no direction.** They had 1 and 0 gaps over 50 ms without the GPU and 0 and 2 with it.

**Peak memory rose by 33 to 41 MiB.** It went from 92 and 93 MiB to 125 and 130 MiB at the desktop settings, and from 85 and 90 MiB to 126 and 123 MiB at the phone settings. We didn't split that between the driver, the textures and the readback buffer. The later desktop runs peaked at 124 to 135 MiB with it and 87 MiB without. This is resident memory, which leaves out what the GPU holds for the saver. [The pipeline flights](gpu-pipeline.md#memory) read the footprint too, and it was about 450 MiB higher with `gpu=1`.

### Seven later desktop runs

**The saving held on the final code. Runs with `gpu=1` spread more than the first ones showed.** [Review](#does-it-hand-over-and-back) changed what a failed frame does, so we ran seven more 45-second desktop runs. Three used the final build. Four then compared the build as measured with the final one, all with `gpu=1`, in the order measured, final, final, measured.

| Run | Build | Setting | Load before | Saver CPU, one core | Gaps over 25 ms | Peak memory | Device ready |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 9 | Final | `gpu=1` | 2.41 | 21.71% | 2 | 135 MiB | 64.0 ms |
| 10 | Final | `gpu=0` | 3.37 | 33.31% | 7 | 87 MiB | |
| 11 | Final | `gpu=1` | 6.29 | 21.63% | 7 | 124 MiB | 83.3 ms |
| 12 | As measured | `gpu=1` | 7.50 | 21.88% | 7 | 128 MiB | 171.5 ms |
| 13 | Final | `gpu=1` | 6.91 | 20.55% | 10 | 135 MiB | 38.4 ms |
| 14 | Final | `gpu=1` | 6.49 | 21.38% | 2 | 131 MiB | 39.5 ms |
| 15 | As measured | `gpu=1` | 5.84 | 17.95% | 4 | 130 MiB | 37.7 ms |

All seven passed and ended with `gpu_failed=0`.

**We can't rule out a small cost from the change, and we doubt there is one.** In the last four runs the build as measured used 21.9% and 18.0%, and the final build used 20.6% and 21.4% between those two. Over every desktop run with `gpu=1`, the final build averaged 21.3% over four runs and the build as measured 19.5% over five. That is 1.9 points apart. The loads and the order differ. A successful frame gained only a panic guard and one field read, so we don't think the code explains it. On the final build alone the saving is 12.3 points here, or 9.7 on Rex's base.

**Over all nine desktop runs `gpu=1` used 18.0 to 21.9% and averaged 20.3%.** That counts the traced run below. The four runs with `gpu=0` used 32.9 to 34.8% and averaged 33.6%. The saving averages 13.3 points. One build gave 18.0% and 21.9% a few minutes apart, so a single pair can't place the saving closer than a few points.

The three phone pairs, the traced one included, averaged 27.7% without and 17.2% with.

### Where did the CPU go?

**Painting gave up 3.0 and 5.6 ms of CPU per image. The other stages took back 0.6 and 1.2 ms.** Four more runs wrote the saver's trace, so each stage's CPU can be read apart. The test terminal checked every traced tick against what the saver sent.

| CPU per image | Desktop, `gpu=0` | Desktop, `gpu=1` | Phone, `gpu=0` | Phone, `gpu=1` |
| --- | ---: | ---: | ---: | ---: |
| Painting, on the worker | 4.55 ms | 1.51 ms | 7.06 ms | 1.50 ms |
| Encoding | 0.06 ms | 0.10 ms | 0.95 ms | 1.56 ms |
| Writing | 0.15 ms | 0.24 ms | 0.49 ms | 0.60 ms |
| Everything else in the process | 0.73 ms | 1.19 ms | 1.49 ms | 2.02 ms |
| The whole saver | 5.49 ms | 3.04 ms | 9.99 ms | 5.67 ms |
| Share of one core | 32.9% | 18.2% | 30.0% | 17.0% |

**Painting fell by 3.0 ms per image at the desktop settings and 5.6 ms at the phone settings.** With `gpu=1` the worker's share is the walk, the draw list, the submit and the copy out of the readback buffer. It came to 1.5 ms at both sizes.

**The rest of the saver gave some of that back.** Everything else in the process rose by 0.46 and 0.52 ms per image. That row holds the portrait worker, the device thread and Metal's own threads. Encoding and writing rose too, by 0.13 ms per image at the desktop settings and 0.72 ms at the phone settings.

**PNG8 encoding cost 65% more CPU for the same work.** It went from 0.95 to 1.56 ms per image. The images were the same size, 91,292 and 91,274 bytes each on average. At the desktop settings the encoding stage is a copy into shared memory, and it went from 0.06 to 0.10 ms. We don't know why. With `gpu=1` the worker sleeps while the GPU draws, and [paced frames already cost more than back-to-back ones](gpu-painter.md#a-45-second-flight). A thread that has just slept may resume on a slower core or with a cold cache. That is our guess, and we didn't test it. [The pipeline flights](gpu-pipeline.md#the-phone-settings) later found slower clocks at the phone settings, which would explain part of it.

[The stage figures as a file](data/gpu-trial-stages.csv) also give each stage's elapsed time.

## What it costs

**Memory, a larger `gpu` build, more CPU after painting and a wait in every frame.**

- **Memory.** 33 to 41 MiB more resident memory at the peak in the first eight runs, and up to 48 MiB in the later ones. By footprint it is [about 450 MiB more](gpu-pipeline.md#memory). Metal charges about 340 MiB of that to a process while it draws and copies, and macOS keeps it wired.
- **A larger program, in the `gpu` build only.** The saver is 1,305,216 bytes without the feature and 6,404,832 bytes with it. Without it the program links only `libSystem` and `libiconv`. With it, it also links Metal and QuartzCore. `Cargo.lock` lists the 118 extra packages either way.
- **Work at the start.** The device was ready 36 to 144 ms after the painter started in the first four timed runs and 38 to 172 ms in the six later ones. The first run after a build needed 491 ms. The CPU paints meanwhile. It painted the first 2 to 9 images in those runs. The first batch still left one tick later in two of the four, after 52.1 and 69.2 ms. It left after 35 ms in the other two and in all four runs without the GPU.
- **More CPU in the later stages,** as above.
- **A wait in every frame.** The worker sleeps 0.7 to 0.9 ms per frame for the GPU.
- **Two painters and two sets of pixels.** [The comparison](gpu-painter.md#how-close-are-the-pixels) covers how they differ.

Five things are left as they are for a trial.

- **A failed GPU stays off** for the rest of the run. Textures made before the failure stay until their images are dropped. The device stays until the saver exits, because letting go of it waits for the GPU.
- **A command buffer that fails on Metal isn't caught,** as [above](#does-it-hand-over-and-back).
- **A caught panic still prints its message,** which may land on the saver's screen.
- **Nothing joins the device thread at exit.** The portrait worker isn't joined today either. Every run here exited cleanly.
- **Only the command line sets it.** We didn't try the Lua launcher.

## Not measured

[The pipeline flights](gpu-pipeline.md) have since measured the first five of these.

- **The pipeline.** The saver, the Rex server and the app together. The stop rule needs this.
- **Power.** `powermetrics` needs administrator rights, and we didn't run it.
- **GPU use.** We sampled the machine's GPU utilization every two seconds during the flights. It read 9% to 28% with `gpu=0` and 6% to 20% with `gpu=1`, in no consistent direction. Other programs dominate that figure, so it tells us nothing about the saver. We have no reading for one process.
- **A quiet machine.** A virtual machine ran throughout, and we didn't record how much CPU it used. The load average before a run ranged from 4.5 to 17.3.
- **Sharing the GPU with a viewer.** No viewer ran.
- **A host with no usable GPU.** [A test](../rust/terminal/src/bin/hubble-hd/gpu.rs) covers that path without a GPU, and another destroys a working device. Neither is a real host without one.
- **Other machines.** One Apple GPU on Metal. On Vulkan, wgpu can panic when a device is lost during the wait. The saver catches a panic in a frame and paints on the CPU. We have no such host to try it on.
- **Why encoding and writing cost more, and where the idle frames wait.** [The pipeline flights](gpu-pipeline.md#the-phone-settings) found part of the first: at the phone settings the cores ran slower.
- **Other seeds and scenes.** Seed 3 of the field only.

## What to do next

**Steps 3 and 4 of [the plan](gpu-painter.md#what-to-do-next) are done.** [The pipeline flights](gpu-pipeline.md) measured the saver, the Rex server and the app together with `gpu=0` and `gpu=1`, in both orders, at the desktop and phone settings, and read power alongside. The pipeline's CPU fell by 17 points at the desktop settings and 9 at the phone settings. The CPU and GPU power we can count fell at both. The stop rule didn't trigger. [What comes next is there](gpu-pipeline.md#what-to-do-next).

**We predicted about 10 points at the desktop settings, and it saved 17.** This is what we wrote before those flights. With `gpu=0` the saver used 32.9 to 34.8% of a core here. In the complete flights it used 26.4 and 26.6% at the same pane, scale, rate and seed. We don't know why it ran hotter here. The test terminal isn't Rex, and the machine was busier. Over all the desktop runs `gpu=1` cut the saver's CPU by 40% on average, and by 35 to 47% by run. On 26.5% that is 10.5 points, between 9.2 and 12.3. We had estimated 10 to 14. The prediction was low. Scaling a percentage onto a smaller base undercounted it. The saver saved 2.2 ms a frame here and 2.8 ms with Rex, and we don't know why it saved less here.

## Reproduce

Run from the repository root on macOS. Build with the feature first, as [above](#what-the-trial-is).

The hand-over test, the late frame and the test without a device:

```fish
set tests cargo test --locked --release --features gpu --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd
$tests field::tests::gpu::live_gpu_hands_over_and_back -- --ignored --exact --nocapture --test-threads=1
$tests gpu::tests::a_late_frame_does_not_wait_for_the_gpu -- --ignored --exact --nocapture --test-threads=1
$tests gpu::tests::without_a_device_the_cpu_keeps_every_frame -- --exact
```

The paced flights. Each runs both settings and takes about 90 seconds.

```fish
set flight $tests field::tests::gpu::fly_live_painter -- --ignored --exact --nocapture --test-threads=1
set phone HUBBLE_GPU_PANE=1219x2070 HUBBLE_GPU_SCALE=0.21875 HUBBLE_GPU_HZ=30 HUBBLE_GPU_FORMAT=png8
$flight
env $phone $flight
env $phone HUBBLE_GPU_FIRST=gpu $flight
env HUBBLE_GPU_FIRST=gpu $flight
```

The saver in the test terminal. Run the short checks first, then the timed runs with `gpu` set to 0, 1, 1 and 0. The later runs repeat the desktop line.

```fish
set desktop --pane 108x31x27x55 scene=field mode=filtered format=auto scale=0.375 fps=60 seed=3 speed=1 adaptive=0
set phone --pane 53x46x23x45 scene=field seed=3 fps=30 scale=0.21875 format=png8
set trial python3 tests/terminal.py --rust --expect-timer
$trial --stats --check-motion --seconds 3 $desktop gpu=1 seconds=1.35
$trial --stats --check-motion --seconds 2.5 $phone gpu=1 seconds=1.35
for g in 0 1 1 0
    $trial --stats --check-motion --seconds 47 $desktop gpu=$g seconds=45
end
for g in 0 1 1 0
    $trial --timing-only --seconds 47 $phone gpu=$g seconds=45
end
```

The traced runs, in the order we ran them. Each needs a new file for its trace.

```fish
set lab (mktemp -d)
set traced $trial --check-motion --check-trace --seconds 49
$traced --save-trace "$lab/desktop-0.csv" $desktop gpu=0 seconds=45
$traced --save-trace "$lab/desktop-1.csv" $desktop gpu=1 seconds=45
$traced --save-trace "$lab/phone-1.csv" $phone gpu=1 seconds=45
$traced --save-trace "$lab/phone-0.csv" $phone gpu=0 seconds=45
```

To check what a build links, run `otool -L rust/target/release/hubble-hd` after building with and without `--features gpu`.

### The runs

We ran on 22 December 2026 on an Apple M4 Max on AC power with macOS 27.2.1, Rust 1.100.0 and wgpu 31.0.1 on Metal. The adapter reported itself as an integrated GPU. A virtual machine ran throughout. We didn't record how much CPU it used.

In the order they ran. The load is the one-minute average just before and just after.

| Runs | What | Load |
| --- | --- | ---: |
| Four flights, not used | Desktop pair, then phone pair | 12.8 to 12.9, 12.1 to 12.8, 12.8 to 27.6, 27.6 to 38.7 |
| Eight timed terminal runs | The table above | 17.3 falling to 4.5, then 8.0 |
| Four flights | Desktop CPU first, phone CPU first, phone GPU first, desktop GPU first | 7.3 to 13.5, 13.5 to 7.6, 7.6 to 5.9, 5.9 to 6.2 |
| Four traced terminal runs | Desktop `gpu=0`, desktop `gpu=1`, phone `gpu=1`, phone `gpu=0` | 4.8 to 6.2, 6.2 to 10.9, 10.9 to 15.5, 15.5 to 11.1 |
| Seven later terminal runs | [The table above](#seven-later-desktop-runs) | 2.4 to 7.5 before each |

**We flew the flights twice and use the second set.** During the first set the load rose from 13 to 39, and those flights didn't record the wait for the GPU. Their desktop pair saved 13.5 and 16.8 points. Their phone pair flew under the heaviest load and saved 7.8 and 9.5. We didn't keep their rows. In that set's first flight many GPU frames stalled 15 frames apart, and so did some CPU frames. The pattern didn't return on the quieter machine.

The code changed three times, never in what a successful frame does. After the first flights we added the wait counter. After all the runs we moved the painter's constructor into a helper for the test without a device. After review we changed what a failed frame does, gave the first draw its own five-second limit and guarded each frame against a panic inside wgpu. Runs 9, 10, 11, 13 and 14 used the final code. Every other measurement is from before that last change. The three GPU tests and the short terminal check passed again on the final code.

### Read the columns

In [gpu-trial-flight.csv](data/gpu-trial-flight.csv), one row per frame:

- `run` names the settings, the rate and the setting that flew first. `painter` is `cpu` for `gpu=0` and `gpu` for `gpu=1`. `frame` counts from 0, and its camera time is `frame` over the rate.
- `tick_ns` is the whole process's CPU from the start of the frame's job to the next tick.
- `thread_ns` and `elapsed_ns` are the calling thread's CPU and the elapsed time of the job. `paint_ns` is the elapsed time of its painting.
- `gpu_frames`, `gpu_loads`, `gpu_load_ns` and `gpu_wait_ns` are running totals after the frame: frames painted on the GPU, textures made inside frames and their time, and the time spent waiting for the GPU.

In [gpu-trial-runs.csv](data/gpu-trial-runs.csv), one row per timed run. `build` is `measured` for the code as first measured and `final` for the code after review. `load_before` and `load_after` are one-minute load averages, and we didn't record the second for the later runs. `memory_mib` is the peak resident memory. The other columns are the saver's [exit summary](rust-flight.md#read-the-exit-summary) and the `gpu_` fields above.

In [gpu-trial-stages.csv](data/gpu-trial-stages.csv), one row per traced run. The `_cpu_ms` columns are CPU per image, and `other_cpu_ms` is the process's CPU less the three stages. `paint_ms`, `encode_ms` and `write_ms` are elapsed time per image. `upload_bytes` is the mean per image. The last four columns are totals for the run.
