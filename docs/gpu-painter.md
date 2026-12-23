# Would a GPU paint the field for less?

**Yes, at the sizes we use.** A [wgpu](https://wgpu.rs) prototype replayed the painter's draw list on the GPU and read every frame back. Back to back at the desktop size it used 1.0 to 1.1 ms of CPU per frame where the CPU painter used 3.3 to 3.4 ms. That is about a third.

**In a simulated 45-second flight it saved about 17% of one core.** Each painter flew alone, sleeping between frames as the saver does. At the desktop size at 60 Hz the GPU path saved 2.9 ms per frame. At the phone size at 30 Hz it saved 5.8 to 5.9 ms per frame.

**A live desktop flight would probably save less. We estimate 10 to 14%.** The live saver spends less on painting than the test did. The desktop figure also rests on one undisturbed flight.

The GPU path has slow frames of its own. Its first frame took 12 to 90 ms. A frame that meets new textures used up to 14 ms of CPU. At a very small frame it costs more than the CPU painter. The pixels were close but not identical.

This is a comparison inside a test. When we ran it the saver painted on the CPU only, and `hubble-hd` linked none of this. [We said we would try it live before deciding](#what-to-do-next). [The trial](gpu-trial.md) now does that behind `gpu=1`. [With Rex](gpu-pipeline.md) it saved 17 points at the desktop settings, more than the 10 to 14 we estimate here.

## What we compared

The [field](rust-field.md) paints each frame from four kinds of primitive. All four map to one instanced rectangle with a different [fragment shader](../rust/terminal/src/bin/hubble-hd/gpu.wgsl).

| Primitive | CPU painter | GPU replay |
| --- | --- | --- |
| Galaxy disks | A rotated, inclined texture blended between two mipmap levels and added to the frame | Trilinear sampler at the same level, additive blend |
| Small stars and unresolved galaxies | A Gaussian spot, truncated to a byte and added | The same Gaussian in the shader, additive blend |
| Gas sheets | A texture that absorbs what is behind it and adds its own light | Premultiplied blend |
| Bright foreground stars | A core with four spikes, blended by its own opacity | The same formula, alpha blend |

The [tests](../rust/terminal/src/bin/hubble-hd/field/tests/gpu.rs) put a hook in each of the four. With the hook on, the painter records the call and skips its own drawing. The [renderer](../rust/terminal/src/bin/hubble-hd/gpu.rs) turns that list into draws, renders into an 8-bit RGBA image, copies it to a buffer, waits for it and drops the alpha channel. Added light gives the same clamped sum in any order, so those draws are grouped by texture. Sheets and bright stars keep their order.

**The GPU path** is everything a GPU painter would do for one frame: walk the scene with the hooks on, hand any new textures to the renderer, replay the list once and read the frame back. **The CPU painter** is the saver's own `render` call. Each has its own field, so each builds its own sky. Portraits are finished before either clock starts.

We ran two tests.

- **Poses.** The 180 camera times of the [fixed profile](rust-field.md#how-much-memory-can-detail-save), back to back: seed 3, detail 2, at `0.25 × i` seconds. Each pose runs the CPU painter, then the GPU path, and counts the whole process's CPU across each until it returns. It then replays twice more, requires the three frames to have the same checksum, and compares the GPU frame with the CPU frame channel by channel.
- **Flights.** 45 seconds at 60 Hz or 30 Hz with one painter and nothing else, then the same with the other. Frame `i` paints camera time `i / rate`. Each frame waits for a tick, finishes any portraits with no clock running, then paints, and the thread sleeps to the next tick. A tick that passes meanwhile is skipped, so a flight covers 45 seconds of camera time in about 47 seconds. The whole process's CPU is counted from the start of the painting to the next tick. That includes Metal's own threads and work that finishes after the call returns.

We ran on 22 December 2026 on an Apple M4 Max on AC power with macOS 27.2.1, Rust 1.100.0 and wgpu 31.0.1 on Metal. The pose runs and the controls started at one-minute load averages of 6.0 to 8.4. The flights started at 7.4 to 10.8. **A virtual machine started during the last flight and the load average reached 39.** That flight's CPU painter flew second and is marked below. [The runs](#the-runs) lists every run. [The pose rows](data/gpu-painter.csv) and [the flight rows](data/gpu-painter-flight.csv) hold every per-frame figure in the tables.

## Poses, back to back

Each cell gives the two runs. p95 is the 171st of the 180 values in order. The share is the GPU path's mean over the painter's.

| Frame | CPU painter, mean | p95 | GPU path, mean | p95 | GPU path's share |
| --- | ---: | ---: | ---: | ---: | ---: |
| Desktop, 759 × 444 | 3.32, 3.38 ms | 6.39, 6.59 ms | 1.00, 1.08 ms | 1.03, 1.10 ms | 30%, 32% |
| Phone, 260 × 441 | 2.61, 2.61 ms | 4.03, 4.11 ms | 0.94, 0.95 ms | 1.16, 1.08 ms | 36%, 37% |
| Full scale, 2024 × 1184 | 18.93, 18.87 ms | 37.45, 37.57 ms | 1.45, 1.44 ms | 1.48, 1.64 ms | 8%, 8% |
| Small, 101 × 59 | 0.49, 0.50 ms | 0.60, 0.61 ms | 0.84, 0.85 ms | 0.86, 0.92 ms | 171%, 170% |

**The GPU path costs about the same at every size.** Its mean stayed between 0.8 and 1.5 ms from 6,000 samples to 2.4 million. Full scale has 7.1 times the samples of the desktop frame. The CPU painter took 5.6 to 5.7 times as long there and the GPU path 1.3 to 1.5 times.

**At full scale the CPU painter can't hold 60 Hz.** It took longer than one 60 Hz period on 91 and 92 of the 180 poses. The GPU path would paint those frames. A raw frame at that size is 7.2 MB against 1.0 MB at the desktop size, and the terminal still has to carry it.

**Below some size the GPU loses.** At 101 × 59 the CPU painter used 0.5 ms and the GPU path used 0.8 ms.

**The phone frame has a third of the desktop's samples and costs the painter 77 to 79% as much.** The painter [sizes everything from the frame's height](../rust/terminal/src/bin/hubble-hd/field/sky.rs), and the phone frame is 441 rows against 444. Each galaxy and glow covers about as many samples in both. The small frame records as many primitives as the desktop, 6,464 against 6,397 on average, and costs a seventh as much. The painter's cost follows the samples each primitive covers.

**Fifteen poses carry 24 to 30% of the GPU path's CPU.** Fifteen of the 180 desktop poses meet a texture the renderer hasn't seen. They used 24% and 30% of the GPU path's CPU. The test doesn't record how many textures a pose hands over, so we go by time. A pose counts as meeting new textures when the handover step took more than 1 µs. On every pose that step took either under 0.3 µs or at least 57 µs. On the other 165 the GPU path used 0.83 and 0.82 ms. The first run's 165 include the [unexplained pose](#the-slow-poses) at 18.25 s, and without it that mean is 0.79 ms. On the 165, the walk used 0.26 ms of the thread's CPU. The quickest of the three replays took 0.57 and 0.56 ms of elapsed time: 0.10 and 0.11 ms to build the draws, 0.05 and 0.06 ms to submit, 0.37 and 0.34 ms waiting for the frame and 0.05 ms to copy it out. A desktop frame holds about 6,400 primitives. The renderer drew them in 24 draws on average and never more than 32.

**We saw no cost from the hooks.** As a control, the [original profile](rust-field.md#reproduce-the-checks) ran between the pose runs. Its mean was 3.33 and 3.28 ms without the `gpu` feature and 3.25 and 3.37 ms with it. [Its rows](data/gpu-painter-control.csv) are kept as well. Three earlier profiles of the same painter, poses and size measured [3.114 ms](rendering-decisions.md#sampling-the-same-pixels-for-less-cpu), [3.123 ms](rendering-decisions.md#can-we-prepare-galaxies-more-cheaply) and [3.268 ms](rendering-decisions.md#can-a-color-table-speed-up-large-galaxies).

### The slow poses

The painter's slowest desktop pose in the [reference profile](data/field-poses.csv) is 26.75 s, at 9.90 ms. Here it took 8.44 and 8.38 ms. One run had a slower pose, 14.25 s at 10.02 ms. The GPU path used 0.85 and 0.84 ms at 26.75 s.

The GPU path's slowest desktop poses were the first one, those with new textures and one we can't explain.

| Pose | GPU path CPU | CPU painter |
| --- | ---: | ---: |
| 0.00 s, the first frame | 13.16, 19.09 ms | 2.06, 2.11 ms |
| 2.00 s, new textures | 6.27, 11.00 ms | 2.18, 2.19 ms |
| 24.25 s, new textures | 6.67, 6.95 ms | 4.63, 4.68 ms |
| 18.25 s, no new texture | 7.46, 0.92 ms | 2.37, 2.14 ms |

Six of the fifteen poses with new textures cost 2.6 ms or more in both runs. The other nine cost 0.8 to 1.1 ms, like any other pose. On the costly ones the walk converts the texture to RGBA and the renderer copies it to the GPU. At 2.00 s the walk took 2.13 and 3.56 ms and the handover took 2.67 and 5.33 ms. The CPU painter pays neither. Its portrait is already in memory.

**The pose at 18.25 s was slow in half the runs, and we don't know why.** It met no new texture. It cost the GPU path 6.4 to 7.5 ms in four of the eight pose runs and 0.9 to 1.3 ms in the other four. The time went to the replay, which took 6.2 to 6.9 ms of elapsed time. That pose follows the test's longest pause. Two portraits take about 0.6 s for each field there, so the GPU had sat idle for over a second. We didn't confirm that as the cause. No flight showed it. Apart from the first frame and the new textures, no flight frame cost the GPU path more than 4.1 ms.

The GPU path used more CPU than the painter on 5 and 4 of the 180 desktop poses: the first, three with new textures and, in one run, 18.25 s. A port could convert and hand over each texture on the worker that paints it. We haven't tried that.

## A 45-second flight

Each row is one painter flying alone. The share of a core is its total CPU over the 45 seconds of camera time. That is the CPU the painting asks for, not a reading of the process over the flight's elapsed time. p95 and p99 are the nearest ranks.

| Flight | Painter | CPU per frame, mean | p95 | p99 | Share of one core |
| --- | --- | ---: | ---: | ---: | ---: |
| Desktop at 60 Hz, CPU first | CPU | 4.83 ms | 8.14 ms | 9.98 ms | 29.0% |
| | GPU | 1.94 ms | 3.04 ms | 3.46 ms | 11.7% |
| Desktop at 60 Hz, GPU first | CPU, disturbed | 6.54 ms | 13.04 ms | 17.79 ms | 39.2% |
| | GPU | 2.00 ms | 2.75 ms | 3.19 ms | 12.0% |
| Phone at 30 Hz, CPU first | CPU | 7.87 ms | 10.95 ms | 11.74 ms | 23.6% |
| | GPU | 1.98 ms | 2.95 ms | 3.42 ms | 5.9% |
| Phone at 30 Hz, GPU first | CPU | 7.70 ms | 10.51 ms | 11.45 ms | 23.1% |
| | GPU | 1.91 ms | 2.64 ms | 3.11 ms | 5.7% |

**The GPU path saved 17.3 points of a core at the desktop size and 17.7 and 17.4 points at the phone size.** That is 2.88 ms per frame at 60 Hz and 5.89 and 5.80 ms at 30 Hz. The desktop figure comes from the first flight only. In the last flight the GPU flew first at 2.00 ms per frame, which matches. The CPU painter then flew while the virtual machine started, so we don't use its 6.54 ms.

**Frames cost more on average in the flights.** At the 180 pose times the desktop painter averaged 4.61 ms in the undisturbed flight, against 3.32 and 3.38 ms back to back. The flight was the cheaper of the two at 14 and 27 of those times. Over the whole flight the painter averaged 4.83 ms. At the phone size it went from 2.61 ms to 7.7 to 7.9 ms at 30 Hz. The GPU path went from about 1 ms to about 2 ms at both sizes. We didn't isolate why. The flights sleep between frames, paint every frame in between, run one painter alone and replay once. Any of those could matter. Sleeping is our guess, because a thread that sleeps most of the time may wake on a slower core or with cold caches. Paced runs in a Rex pane were also well above the back-to-back cost. [Four at the phone pane, 30 Hz and a 0.25 scale](rex-shared-png8.md#one-pane-in-both-orders) spent 9.6 to 9.7 ms of CPU per image painting. Their images were 297 × 505, about 1.3 times the samples of ours.

**The GPU path's cost barely changed between the two sizes.** It used 1.9 to 2.0 ms per frame in all four flights.

**New textures cost little over a flight.** We count a flight frame as meeting new textures when the handover step took more than 1 µs in both flights of its size. That gives fifteen frames, and six of them cost more than 5 ms. At the desktop size those fifteen used 89.0 and 85.9 ms of CPU in total, first frame included. That is 0.2% of a core. They still matter for a deadline. After the first frame, the worst used 11.4 and 13.6 ms of CPU at the desktop size and 9.6 and 12.7 ms at the phone size. One frame passed in only one of the two flights. Frame 2165 spent 22.5 µs in the handover step in the last flight and 42 ns in the first.

**Few paintings took longer than a period.** These are painting times, not deadlines. The test doesn't record when a frame was due or shown, and portraits run before the painting clock starts. In the first desktop flight one CPU painting took 18.4 ms, just over the 16.7 ms period. The painter's p99 was 10.7 ms. The GPU path's only painting over a period was its first, at 90.5 ms, and its p99 was 7.4 ms. At the phone size no CPU painting took longer than the 33.3 ms period. The GPU path's first did in one of the two flights, at 45.6 ms. In the disturbed flight 89 CPU paintings took longer than a period.

## How close are the pixels?

| Frame | Channels that differ, mean | Worst pose | Differ by more than 2 levels, mean | Worst pose | Largest difference |
| --- | ---: | ---: | ---: | ---: | ---: |
| Desktop | 5.23% | 14.62% | 0.005% | 0.018% | 6 |
| Full scale | 3.57% | 8.05% | 0.003% | 0.007% | 5 |
| Phone | 11.33% | 20.91% | 0.032% | 0.074% | 6 |
| Small | 5.85% | 15.23% | 0.003% | 0.034% | 3 |

**Every GPU frame differed from its CPU frame.** No pose had the same RGB checksum on both.

**The GPU's checksums repeated.** The three replays of a pose always matched. Every pose's checksum matched between the two runs of each size.

**The hooks didn't change the CPU painter's output.** In both desktop runs and all four control runs its checksum matched the [reference profile](data/field-poses.csv) (`final2`) at all 180 poses.

The shaders copy the CPU's rounding where they can. A glow truncates each channel to a byte before adding. A disk rounds the filtered texel to a byte, then the tinted light. We didn't isolate where the remaining differences come from. Texture filtering is the likely source. The CPU blends texels and mipmap levels with 8-bit weights and rounds between steps, and the GPU's sampler does its own arithmetic. In the one difference image we looked at, at 23.5 s, the differences sat inside galaxy disks and the stars between them matched.

**RGB checksums wouldn't carry over.** The fixed profiles compare `rgb_crc32` between runs, and a GPU frame doesn't match a CPU frame. The live trace records `png8_crc32` instead. We didn't run GPU frames through the PNG8 palette, so we don't know whether those would match. We also don't know that two GPUs agree. We tested one.

## What would a live flight save?

These are estimates from a test. No flight ran with a terminal or Rex.

**Desktop at 60 Hz: we estimate 10 to 14% of one core, below the test flight's 17%.** In [complete flights with the default raw transfer](rex-complete.md) the saver used 26.5% of a core, the Rex server 49.9% and the Mac app 38.6%. That comes to 115%. The saver spent 4.41 and 4.44 ms of CPU per image on everything it does. Portraits take about 0.7 ms of that. Our controls spent 1.82 to 1.85 CPU seconds on the eight portraits their 180 poses need, and a 45-second flight at 60 Hz spreads the same eight over 2,700 images. That leaves about 3.75 ms per image for painting, the shared copy and the writes.

**The test flight ran hotter than that.** Its painter alone used 4.83 ms per frame, and we don't know why. So its saving of 2.88 ms per frame, or 17%, is unlikely to carry over. To match it, a live GPU path would have to cost under 0.9 ms per frame with nothing spent on the copy or the writes. Back to back at this size it averaged 1.00 and 1.08 ms, or 0.83 and 0.82 ms without the new-texture poses. In the flights it averaged 1.94 and 2.00 ms. Suppose live painting took the whole 3.75 ms.

| If the live GPU path cost | It would save |
| --- | ---: |
| What it cost the test flight, 1.94 ms | 1.8 ms per image, 11% |
| The same 40% of the painter as in the test flight | 2.2 ms per image, 13% |
| What it cost back to back, 1.00 ms | 2.75 ms per image, 16.5% |

The copy and the writes aren't free, so each row is a little high. Back to back the GPU path saved 2.3 ms per pose, which would be 14% at 60 Hz. The poses are 15 frames apart at 60 Hz, so they meet the first frame and new textures 15 times as often as a flight does. That counts against the GPU path.

**The 10 to 14% is our judgment, not a measurement.** It takes the first two rows, lowered a little for the copy and the writes, and the back-to-back 14%. The third row is optimistic, because the GPU path cost about twice as much in the flights. It isn't a ceiling. With new textures as rare as they are in a flight, the back-to-back cost would be about 0.84 ms. What the GPU path would cost live is the unknown.

**Phone at 30 Hz: about 17% of one core.** The flights saved 5.89 and 5.80 ms per frame. The saver used [about 40%](rust-field.md#cpu-at-the-phone-settings) at those settings with PNG8 output. That is about 13.5 ms per image for painting, encoding, writing and portraits together, so the test's 7.7 to 7.9 ms for painting fits inside it. Back to back the saving was 1.7 ms per pose. That would be 5% at 30 Hz, but back to back doesn't match how a 30 Hz flight runs.

The terminal's work stays the same. The saver still encodes and hands over every frame, and Rex still decodes it. Preparing each galaxy's portrait also stays on the CPU. The control runs here spent 1.82 to 1.85 CPU seconds on the eight portraits their 180 poses need. The test paints them one at a time between poses. The saver uses a worker thread.

## What it would cost

- **Two painters.** A host without a usable GPU still needs the CPU painter. That includes a remote Linux host, a container and some virtual machines. The CPU painter would also stay as the reference for every checksum.
- **Work at the start.** The adapter, device and four pipelines were ready 23 to 51 ms after the test asked for them. The GPU path's first frame then took 12 to 90 ms. Eight of the twelve runs took under 18 ms and the other four took 24 to 90 ms. Among the four flights, the two slowest first frames, 90.5 and 45.6 ms, came where the CPU painter flew first, so the device had waited through a whole flight. With the GPU first they took 24.2 and 12.5 ms. One pose run took 62.3 ms with no such wait. Neither figure includes the rest of a process start, and we didn't measure a live start. For scale, the complete flights sent their first batch after 52 ms and showed first motion after 87 to 88 ms. A port could paint on the CPU until the device is ready.
- **More dependencies.** `Cargo.lock` grows from 35 packages to 153. The test executable grows from 2,178,176 to 7,231,856 bytes with wgpu's default backends.

## What to do next

**Don't replace the painter. Try the GPU path live behind an opt-in setting.** The estimates say a live desktop flight could save roughly 10 to 14 points of a core. The pipeline uses 115 there and the saver 26.5. At the phone settings the test saved about 17 points of the saver's 40. That is enough to be worth a live trial. It isn't enough to decide on, because the test ran hotter than the live saver and nothing here measured power or a viewer.

The trial should do four things.

1. Prepare textures on the portrait worker, so new textures don't land in a frame.
2. Paint on the CPU until the device is ready.
3. Measure the saver, the Rex server and the app together, in both orders, at the desktop and phone settings.
4. Read power and GPU use alongside CPU.

**Stop if the pipeline's total CPU doesn't fall or power rises.** The price of keeping it is a second painter, pixels that no longer match and 118 more packages.

[The trial](gpu-trial.md) has built the first two steps and measured the saver on its own. [The pipeline flights](gpu-pipeline.md) did steps 3 and 4. The pipeline's CPU fell by 17 points at the desktop settings and 9 at the phone settings, and the CPU and GPU power we can count fell, so the stop rule didn't trigger. They also found that macOS charges the saver about 450 MiB more memory at the peak, most of it wired.

## Not measured

- **A live flight.** No clock, worker thread, encoder, terminal or Rex took part.
- **A second undisturbed desktop flight for the CPU painter.** The machine got busy before we could repeat it.
- **Why frames cost more in the flights, and why the test ran hotter than the live saver.**
- **Why the GPU was slow at 18.25 s in half the pose runs.**
- **Deadlines.** The flights record how long each painting took. They don't record when a frame was due or shown.
- **Power and GPU time.** The GPU would wake 60 times a second. We have no reading of what that draws or how busy the GPU was.
- **Sharing the GPU with a viewer.** The Rex app draws the picture on the same machine. We didn't record what else used the GPU.
- **Other machines.** One Apple GPU on Metal. No Windows, Linux, older or integrated Intel hardware.
- **A cold start.** One earlier run, the first after building, needed 695 ms to become ready. We didn't keep its rows.
- **An exact match.** A shader could filter textures by hand with the CPU's 8-bit weights. We didn't try it.
- **PNG8 output.** We compared RGB frames only.
- **Other seeds and scenes.** Seed 3 of the field only.
- **Memory.** The prototype keeps every texture it is given. A port would release a portrait with its galaxy.

## Reproduce

Run from the repository root. Each test prints one CSV row per pose or frame.

```fish
set poses cargo test --locked --release --features gpu --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd field::tests::gpu::profile_gpu_field -- --ignored --exact --nocapture --test-threads=1
set flight cargo test --locked --release --features gpu --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd field::tests::gpu::fly_gpu_field -- --ignored --exact --nocapture --test-threads=1
set phone HUBBLE_GPU_PANE=1219x2070 HUBBLE_GPU_SCALE=0.21875
$poses
env HUBBLE_GPU_SCALE=1 $poses
env $phone $poses
env HUBBLE_GPU_SCALE=0.05 $poses
$flight
env HUBBLE_GPU_FIRST=gpu $flight
env $phone HUBBLE_GPU_HZ=30 $flight
env $phone HUBBLE_GPU_HZ=30 HUBBLE_GPU_FIRST=gpu $flight
```

The trial changed one thing these tests report. A texture is now made during the walk that first meets it, so a rerun counts that time in `walk_ns` as well as in `upload_ns`. The committed rows predate that. After the change, a rerun of the desktop poses gave the same 180 checksums for both painters.

Each flight test runs both painters and takes about 95 seconds. For the pose test, set `HUBBLE_PROFILE_FRAMES` to an existing directory to save both paintings of five poses as PNG files, with their difference multiplied by 64. It refuses to overwrite a file.

The control is the original profile, with and without the feature.

```fish
set control cargo test --locked --release --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd
set profile field::tests::profile_field -- --ignored --exact --nocapture --test-threads=1
$control $profile
$control --features gpu $profile
```

To check the dependency count, count the `[[package]]` lines in `rust/Cargo.lock` here and at `cce1763`. Cargo prints the test executable's path after `Running unittests`.

The [workspace checks](../rust/README.md#check-it) use `--all-features`, so on this branch they build wgpu as well. Both comparisons are ignored unless named.

### The runs

In the order they ran. The load is the one-minute average just before the run. [The same table as a file](data/gpu-painter-runs.csv) adds the frame size.

| Run | Test | Load | Ready |
| --- | --- | ---: | ---: |
| `plain-1` | Control, no feature | 5.95 | |
| `desktop-1` | Poses | 5.95 | 50.5 ms |
| `gpu-1` | Control, `gpu` feature | 6.19 | |
| `full-1` | Poses | 7.13 | 25.7 ms |
| `phone-1` | Poses | 6.96 | 25.4 ms |
| `small-1` | Poses | 6.97 | 25.3 ms |
| `small-2` | Poses | 6.97 | 24.6 ms |
| `phone-2` | Poses | 6.97 | 25.5 ms |
| `full-2` | Poses | 7.05 | 23.8 ms |
| `gpu-2` | Control, `gpu` feature | 8.37 | |
| `desktop-2` | Poses | 8.37 | 46.0 ms |
| `plain-2` | Control, no feature | 8.18 | |
| `desktop-60hz-cpu-first` | Flight | 7.41 | 44.2 ms |
| `phone-30hz-cpu-first` | Flight | 8.91 | 26.4 ms |
| `phone-30hz-gpu-first` | Flight | 7.81 | 22.9 ms |
| `desktop-60hz-gpu-first` | Flight | 10.76, then 39.18 after | 39.5 ms |

### Read the columns

In [gpu-painter.csv](data/gpu-painter.csv), one row per pose:

- `run`, `width`, `height`, `ready_ms` and `load_1m` repeat on every row of a run. `ready_ms` is the time to get the adapter, the device and the pipelines.
- `prims` and `draws` count the recorded calls and the draws they became.
- `cpu_paint_ns` is the painting thread's CPU time for the CPU painter. `cpu_tick_ns` is the whole process's CPU over the same call.
- `walk_ns` is the thread's CPU time for the walk with the hooks on. `upload_ns` is the elapsed time of the step that hands new textures to the renderer. Over 1,000 means the pose met new textures. `gpu_first_ns` is the elapsed time of the first replay.
- `gpu_path_ns` is the elapsed time of the walk, the handover and the first replay together. `gpu_tick_ns` is the whole process's CPU over the same span.
- `gpu_wall_ns`, `gpu_thread_ns` and `gpu_process_ns` describe the quickest of the three replays: elapsed time, the calling thread's CPU and the whole process's CPU. `build_ns`, `submit_ns`, `wait_ns` and `copy_ns` split its elapsed time.
- `differ_pct` and `over_2_pct` are the shares of color channels that differ at all and by more than two levels. `max_diff` is the largest difference in levels.
- `cpu_crc32` and `gpu_crc32` are checksums of the two RGB frames.

In [gpu-painter-flight.csv](data/gpu-painter-flight.csv), one row per frame:

- `run` names the size, the rate and the painter that flew first. `painter` is `cpu` or `gpu`. `frame` counts from 0, and its camera time is `frame` over the rate.
- `tick_ns` is the whole process's CPU from the start of the painting to the next tick.
- `thread_ns` and `elapsed_ns` are the calling thread's CPU and the elapsed time of the painting itself.
- `upload_ns` is the elapsed time of the step that hands new textures to the renderer, and `prims` is the number of recorded calls. Both are 0 for the CPU painter. We count a frame as meeting new textures when `upload_ns` is over 1,000 in both flights of its size.

In [gpu-painter-control.csv](data/gpu-painter-control.csv), `feature` says whether the build had the `gpu` feature and `load_1m` is as above. The other columns are those of the [original profile](rust-field.md#how-much-memory-can-detail-save). A pose's painting time is the sum of `sky_ns`, `galaxies_ns`, `passage_ns` and `stars_ns`.

In [gpu-painter-runs.csv](data/gpu-painter-runs.csv), one row per run in the order they ran: the test, the frame size, the one-minute load average before the run and, for flights, after it, and `ready_ms`.

The CPU columns read zero anywhere but macOS and Linux, where the tests have no such clocks.
