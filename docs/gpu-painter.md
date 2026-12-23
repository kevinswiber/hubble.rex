# Would a GPU paint the field for less?

**Yes. Tick for tick, the GPU path used a quarter to a third of the CPU painter's CPU at the desktop and phone sizes.** A [wgpu](https://wgpu.rs) prototype drew the same 180 poses as the CPU painter and read every frame back. At the desktop size it used 1.5 to 1.9 ms of CPU per frame where the painter used 5.8 to 7.0 ms.

**We can't give the saving in absolute terms yet.** The machine was busy during every run. An earlier profile measured the same painter at 3.1 ms. Our estimate for a desktop flight at 60 Hz is 7 to 14% of one core. The whole pipeline uses 115%.

The GPU path has slow frames of its own. Its first frame took 16 to 139 ms. Its two worst frames with new textures took 7 to 12 ms of CPU at the desktop size. The pixels were close but not identical.

This is a comparison inside a test. The saver still paints on the CPU, and `hubble-hd` links none of this. [We wouldn't port the painter on these numbers](#what-to-do-next).

## What we compared

The [field](rust-field.md) paints each frame from four kinds of primitive. All four map to one instanced rectangle with a different [fragment shader](../rust/terminal/src/bin/hubble-hd/gpu.wgsl).

| Primitive | CPU painter | GPU replay |
| --- | --- | --- |
| Galaxy disks | A rotated, inclined texture blended between two mipmap levels and added to the frame | Trilinear sampler at the same level, additive blend |
| Small stars and unresolved galaxies | A Gaussian spot, truncated to a byte and added | The same Gaussian in the shader, additive blend |
| Gas sheets | A texture that absorbs what is behind it and adds its own light | Premultiplied blend |
| Bright foreground stars | A core with four spikes, blended by its own opacity | The same formula, alpha blend |

The [test](../rust/terminal/src/bin/hubble-hd/field/tests/gpu.rs) puts a hook in each of the four. With the hook on, the painter records the call and skips its own drawing. The [renderer](../rust/terminal/src/bin/hubble-hd/gpu.rs) turns that list into draws, renders into an 8-bit RGBA image, copies it to a buffer, waits for it and drops the alpha channel. Added light gives the same clamped sum in any order, so those draws are grouped by texture. Sheets and bright stars keep their order.

Each pose follows the same steps. The poses are those of the [fixed profile](rust-field.md#how-much-memory-can-detail-save): seed 3, detail 2, at `0.25 × i` seconds for `i = 0…179`, with each portrait finished before the pose.

1. **The CPU painter's tick.** Paint the frame. Count the whole process's CPU until the next tick.
2. **The GPU path's tick.** Walk the scene with the hooks on, hand over any new textures, replay the list once and read the frame back. Count the whole process's CPU until the next tick. That includes Metal's own threads and work that finishes after the call returns.
3. Replay twice more with everything warm. The quickest of the three gives the split of a replay's time. All three frames must have the same checksum.
4. Compare the two frames channel by channel.

A run is either back to back or paced. A paced run sleeps until the next 60 Hz or 30 Hz tick before each painter, as a saver does between frames. A back to back run doesn't wait.

We ran on 22 December 2026 on an Apple M4 Max on AC power with macOS 27.2.1, Rust 1.100.0 and wgpu 31.0.1 on Metal. Twelve runs went in this order: desktop, full scale, phone, small, small, phone, full scale, desktop, then desktop at 60 Hz, phone at 30 Hz, phone at 30 Hz, desktop at 60 Hz. **The machine was busy with other work. Its one-minute load average was 42 to 55 at the start of each run.** [The per-pose rows](gpu-painter.csv) hold every per-frame figure in the tables below.

## CPU per frame

Each cell gives the two runs. p95 is the 171st of the 180 values in order. The share is the GPU path's mean over the painter's.

| Frame | Pace | CPU painter, mean | p95 | GPU path, mean | p95 | GPU path's share |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Desktop, 759 × 444 | Back to back | 5.83, 5.95 ms | 11.87, 11.90 ms | 1.53, 1.48 ms | 1.84, 1.93 ms | 26%, 25% |
| Desktop | 60 Hz | 6.87, 7.02 ms | 12.20, 12.92 ms | 1.84, 1.94 ms | 2.21, 2.19 ms | 27%, 28% |
| Phone, 260 × 441 | Back to back | 4.47, 4.19 ms | 8.80, 7.12 ms | 1.41, 1.39 ms | 1.89, 1.93 ms | 31%, 33% |
| Phone | 30 Hz | 8.15, 7.60 ms | 12.08, 10.76 ms | 2.10, 2.10 ms | 2.34, 2.32 ms | 26%, 28% |
| Full scale, 2024 × 1184 | Back to back | 26.59, 26.69 ms | 52.76, 53.22 ms | 2.15, 2.16 ms | 2.56, 2.65 ms | 8%, 8% |
| Small, 101 × 59 | Back to back | 0.87, 0.87 ms | 1.49, 1.46 ms | 1.46, 1.53 ms | 1.86, 1.88 ms | 168%, 175% |

**The GPU path costs about the same at every size.** Its mean stayed between 1.4 and 2.2 ms from 6,000 samples to 2.4 million. Full scale has 7.1 times the samples of the desktop frame. The CPU painter took about 4.5 times as long there and the GPU path about 1.4 times. At full scale the CPU painter can't hold 60 Hz. Sending that many pixels through a terminal is a separate limit.

**Below some size the GPU loses.** At 101 × 59 the CPU painter used 0.87 ms and the GPU path used 1.5 ms.

**The phone frame has a third of the desktop's samples and costs the painter about three quarters as much.** The painter [sizes everything from the frame's height](../rust/terminal/src/bin/hubble-hd/field/sky.rs), and the phone frame is 441 rows against 444. Each galaxy and glow covers about as many samples in both. The small frame records as many primitives as the desktop, 6,464 against 6,397 on average, and costs a seventh as much. The painter's cost follows the samples each primitive covers.

**Pacing raised both costs.** The desktop painter went from 5.8 to 6.0 ms back to back to 6.9 to 7.0 ms at 60 Hz. The phone painter went from 4.2 to 4.5 ms to 7.6 to 8.2 ms at 30 Hz. The GPU path rose by 0.3 to 0.7 ms. We didn't isolate why. A thread that sleeps on a busy machine may wake on a slower core with cold caches.

**The painter's own cost depended on what ran before it.** As a control, the [original profile](rust-field.md#reproduce-the-checks) ran four times after these runs, with and without the `gpu` feature. It paints the same poses back to back and does nothing else. Its mean was 4.39 and 4.73 ms without the feature and 4.80 and 4.70 ms with it, at load averages of 52 to 57. [Its rows](gpu-painter-control.csv) are kept as well. The hooks cost nothing we could see. In the comparison the painter follows three replays and a pass over both frames, and it took 5.8 to 6.0 ms.

Nothing else in the process used CPU during the painter's tick. Its process time and the painting thread's time agreed within 0.11 ms on every pose.

## Elapsed time through the GPU

Elapsed time matters for a deadline. This is the walk, any new textures and one replay, for the 179 poses after the first. It includes waiting for a core on a busy machine. p95 is the 171st of the 179.

| Frame | Pace | Mean | p95 | Slowest |
| --- | --- | ---: | ---: | ---: |
| Desktop | Back to back | 2.25, 2.30 ms | 3.36, 4.30 ms | 13.44, 11.36 ms |
| Desktop | 60 Hz | 2.46, 2.38 ms | 4.36, 3.60 ms | 14.58, 12.04 ms |
| Phone | Back to back | 2.14, 2.44 ms | 3.46, 5.91 ms | 10.74, 12.16 ms |
| Phone | 30 Hz | 2.78, 2.70 ms | 4.48, 4.10 ms | 48.56, 20.58 ms |
| Full scale | Back to back | 3.58, 3.47 ms | 6.43, 5.57 ms | 11.53, 11.92 ms |
| Small | Back to back | 2.31, 2.15 ms | 4.88, 4.39 ms | 17.65, 14.51 ms |

We didn't time the CPU painter's elapsed time. It can't be less than its CPU time.

With everything warm, the quickest of three replays plus the walk took 1.64 and 1.62 ms at the desktop size, back to back. That split into 0.38 and 0.39 ms for the walk, 0.24 and 0.23 ms to build the draws, 0.17 ms to submit, 0.71 and 0.70 ms waiting for the frame and 0.13 ms to copy it out. The walk's median was 0.30 ms.

## The slow frames

**The GPU path removes the painter's slow frames and adds a few of its own.**

Back to back at the desktop size, one pose was slow for the painter in both runs: 26.75 s, at 15.72 and 17.45 ms. Each run had one slower pose, at 18.05 and 18.15 ms. The other run painted those in 12.00 and 7.88 ms, which points to the busy machine. The [reference profile](field-poses.csv) has the same pose slowest at 9.90 ms. The GPU path used 1.15 and 1.18 ms of CPU at 26.75 s.

The GPU path's slowest ticks at the desktop size, back to back and then at 60 Hz:

| Pose | GPU path CPU, back to back | CPU painter | GPU path CPU, 60 Hz | CPU painter |
| --- | ---: | ---: | ---: | ---: |
| 0.00 s, the first frame | 20.79, 15.60 ms | 2.54, 2.24 ms | 18.15, 17.28 ms | 3.22, 3.73 ms |
| 2.00 s, new textures | 12.10, 8.75 ms | 7.46, 3.81 ms | 11.97, 10.60 ms | 6.41, 4.60 ms |
| 24.25 s, new textures | 8.13, 7.12 ms | 8.47, 6.65 ms | 9.72, 9.63 ms | 8.90, 8.05 ms |

Fifteen of the 180 poses meet a texture the renderer hasn't seen. Six of them cost more than 4 ms of CPU in every desktop run. The other nine cost under 3 ms. On those fifteen the walk converts the texture to RGBA and the renderer copies it to the GPU. At 2.00 s, back to back, the walk took 3.41 and 2.77 ms and the handover took 6.22 and 3.95 ms. The CPU painter pays neither. Its portrait is already in memory.

At the desktop and phone sizes the GPU path used more CPU than the painter on 2 to 4 of the 180 poses. A port could convert and hand over each texture on the worker that paints it. We haven't tried that.

## How close are the pixels?

| Frame | Channels that differ, mean | Worst pose | Differ by more than 2 levels, mean | Worst pose | Largest difference |
| --- | ---: | ---: | ---: | ---: | ---: |
| Desktop | 5.23% | 14.62% | 0.005% | 0.018% | 6 |
| Full scale | 3.57% | 8.05% | 0.003% | 0.007% | 5 |
| Phone | 11.33% | 20.91% | 0.032% | 0.074% | 6 |
| Small | 5.85% | 15.23% | 0.003% | 0.034% | 3 |

**The GPU repeated its own frames exactly.** The three replays of a pose always matched. The checksum of every pose matched between all runs of the same size, paced or not.

**The hooks didn't change the CPU painter.** In all four desktop runs and all four control runs its checksum matched the [reference profile](field-poses.csv) (`final2`) at all 180 poses.

The shaders copy the CPU's rounding. A glow truncates each channel to a byte before adding. A disk rounds the filtered texel to a byte, then the tinted light. The remaining differences come from filtering. The CPU blends texels and mipmap levels with 8-bit weights and rounds between steps. The sampler keeps more precision. In the one difference image we looked at, at 23.5 s, the differences sat inside galaxy disks and the stars between them matched.

**No checksum would carry over.** The profiles and traces compare `rgb_crc32` and `png8_crc32` between runs. A GPU frame would never match a CPU frame, and we don't know that two GPUs agree. We tested one.

## What would a live flight save?

These are estimates, not measurements of a flight.

**Desktop at 60 Hz: 7 to 14% of one core.** On this busy machine the GPU path saved 4.30 and 4.47 ms per frame back to back and 5.03 and 5.08 ms at 60 Hz. Those figures are too high. An [earlier profile](rendering-decisions.md#sampling-the-same-pixels-for-less-cpu) of the same painter, poses and size measured 3.114 ms per pose, and no saving can exceed what the painter costs. We bound it two ways.

- If the GPU path keeps its 25 to 28% share, it saves 2.2 to 2.3 ms per frame.
- If the GPU path costs what it did here, 1.48 to 1.94 ms, it saves 1.2 to 1.6 ms.

At 60 Hz, 1.2 to 2.3 ms per frame is 7 to 14% of a core. In the [most recent complete flights](rex-complete.md) the saver used 26.5% of a core, the Rex server 49.9% and the Mac app 38.6%. That comes to 115%. A GPU painter would bring it to somewhere between 101% and 108%.

**Phone at 30 Hz: 8 to 18% of one core on this busy machine.** The GPU path saved 2.81 and 3.07 ms back to back and 5.50 and 6.05 ms at 30 Hz. We have no earlier profile at this size to correct those with. The saver used [about 40%](rust-field.md#cpu-at-the-phone-settings) at those settings.

The terminal's work stays the same. The saver still encodes and hands over every frame, and Rex still decodes it. Preparing each galaxy's portrait also stays on the CPU. That took about [2 CPU seconds over 45 seconds](rust-field.md#how-much-memory-can-detail-save) of travel on a worker thread.

## What it would cost

- **Two painters.** A host without a usable GPU still needs the CPU painter. That includes a remote Linux host, a container and some virtual machines. The CPU painter would also stay as the reference for every checksum.
- **A slower start.** The adapter, device and four pipelines were ready 29 to 94 ms after the test asked for them. The first frame then took 16 to 139 ms. Seven of the twelve runs took 16 to 20 ms and the other five took 55 to 139 ms. Today the saver shows its [first image after about 54 ms](rust-field.md#what-a-simulated-terminal-can-measure). A port could paint on the CPU until the device is ready.
- **More dependencies.** `Cargo.lock` grows from 35 packages to 153. The test executable grows from 2,178,176 to 7,232,592 bytes with wgpu's default backends.

## What to do next

**Don't port the painter on these numbers.** At the default desktop setting the estimate is 7 to 14 points out of 115. The Rex server and the Mac app use 88 of them, and a GPU painter doesn't touch those. The price is a second painter and pixels that no longer match.

**Rerun this on a quiet machine first.** The commands below take a few minutes. That gives the GPU path's cost without other work competing, which is the number the estimate lacks.

**If the quiet run looks good, try it where the CPU painter can't go.** At full scale the painter needs 27 ms per frame and the GPU path needs 2.2 ms. A trial should be an opt-in setting. It should prepare textures on the portrait worker, paint on the CPU until the device is ready, and measure the saver, the Rex server and the app together in both orders.

## Not measured

- **A quiet machine.** No run started with a load average under 41.
- **Power and GPU time.** The GPU would wake 60 times a second. We have no reading of what that draws or how busy the GPU was.
- **Sharing the GPU with a viewer.** The Rex app draws the picture on the same machine. Nothing else was drawing during these runs.
- **Other machines.** One Apple GPU on Metal. No Windows, Linux, older or integrated Intel hardware.
- **A cold start.** One earlier run, the first after building, needed 695 ms to become ready. We didn't keep its rows.
- **A live flight.** No clock, worker thread, encoder, terminal or Rex took part.
- **Other seeds and scenes.** Seed 3 of the field only.
- **Memory.** The prototype keeps every texture it is given. A port would release a portrait with its galaxy.

## Reproduce

Run from the repository root. The test prints one CSV row per pose.

```fish
set trial cargo test --locked --release --features gpu --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd field::tests::gpu::profile_gpu_field -- --ignored --exact --nocapture --test-threads=1
set phone HUBBLE_GPU_PANE=1219x2070 HUBBLE_GPU_SCALE=0.21875
$trial
env HUBBLE_GPU_SCALE=1 $trial
env $phone $trial
env HUBBLE_GPU_SCALE=0.05 $trial
env HUBBLE_GPU_HZ=60 $trial
env $phone HUBBLE_GPU_HZ=30 $trial
```

Set `HUBBLE_PROFILE_FRAMES` to an existing directory to save both paintings of five poses as PNG files, with their difference multiplied by 64. It refuses to overwrite a file.

The control is the original profile, with and without the feature.

```fish
set control --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd field::tests::profile_field -- --ignored --exact --nocapture --test-threads=1
cargo test --locked --release $control
cargo test --locked --release --features gpu $control
```

To check the dependency count, count the `[[package]]` lines in `rust/Cargo.lock` here and at `cce1763`. Cargo prints the test executable's path after `Running unittests`.

The [workspace checks](../rust/README.md#check-it) use `--all-features`, so on this branch they build wgpu as well. The comparison itself is ignored unless named.

### Read the columns

In [gpu-painter.csv](gpu-painter.csv):

- `run`, `width`, `height`, `hz`, `ready_ms` and `load_1m` repeat on every row of a run. `hz` is 0 for a back to back run. `ready_ms` is the time to get the adapter, the device and the pipelines. `load_1m` is the one-minute load average just before the run.
- `prims` and `draws` count the recorded calls and the draws they became.
- `cpu_paint_ns` is the painting thread's CPU time for the CPU painter. `cpu_tick_ns` is the whole process's CPU from the start of that paint to the next tick. Back to back, the next tick is the end of the paint.
- `walk_ns` is the thread's CPU time for the walk with the hooks on. `upload_ns` is the elapsed time to hand new textures to the renderer. `gpu_first_ns` is the elapsed time of the first replay.
- `gpu_path_ns` is the elapsed time of the walk, the handover and the first replay together. `gpu_tick_ns` is the whole process's CPU from the start of the walk to the next tick.
- `gpu_wall_ns`, `gpu_thread_ns` and `gpu_process_ns` describe the quickest of the three replays: elapsed time, the calling thread's CPU and the whole process's CPU. `build_ns`, `submit_ns`, `wait_ns` and `copy_ns` split its elapsed time.
- `differ_pct` and `over_2_pct` are the shares of color channels that differ at all and by more than two levels. `max_diff` is the largest difference in levels.
- `cpu_crc32` and `gpu_crc32` are checksums of the two frames.
- The CPU columns read zero on Windows, where the test has no such clock.

In [gpu-painter-control.csv](gpu-painter-control.csv), `feature` says whether the build had the `gpu` feature and `load_1m` is as above. The other columns are those of the [original profile](rust-field.md#how-much-memory-can-detail-save). A pose's painting time is the sum of `sky_ns`, `galaxies_ns`, `passage_ns` and `stars_ns`.
