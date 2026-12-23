# Would a GPU paint the field for less?

**Yes for painting, by about four to one in CPU time. Painting is only part of what the saver costs.** A [wgpu](https://wgpu.rs) prototype drew the same 180 poses as the CPU painter and read every frame back. At the desktop size it used about 1.0 ms of CPU per frame against 4.3 to 4.6 ms. The slowest CPU frames took 12 to 15 ms. Those poses took about 2 ms through the GPU. The pixels were close but not identical.

This is a comparison inside a test. The saver still paints on the CPU, and `hubble-hd` links none of this. We haven't decided whether to port the painter. The next step would be an opt-in setting measured in a live flight.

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

1. Paint on the CPU and time it on the thread's CPU clock.
2. Walk the scene again with the hook on. A port still pays for this walk.
3. Upload any texture the renderer hasn't seen.
4. Replay the list three times. Keep the quickest as the steady cost and report the first as well.
5. Compare the two frames channel by channel.

We ran on 22 December 2026 on an Apple M4 Max on AC power with macOS 27.2.1, Rust 1.100.0 and wgpu 31.0.1 on Metal. Each size ran twice, in the order desktop, full, phone, phone, full, desktop. **The machine was busy, with a load average near 44 from other work.** CPU times count only this process. Elapsed times include waiting for a core, so read them as upper bounds. [The per-pose rows](gpu-painter.csv) hold every figure below.

## Cost per frame

Each cell gives the two runs. The GPU path adds the walk to the replay. Its CPU column counts the whole process during the replay, including Metal's own threads.

| Frame | CPU painter, mean | p95 | Slowest | GPU path CPU, mean | p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Desktop, 759 × 444 | 4.34, 4.62 ms | 8.43, 10.01 ms | 12.10, 14.53 ms | 0.99, 1.13 ms | 1.45, 1.57 ms |
| Full scale, 2024 × 1184 | 20.94, 22.48 ms | 41.71, 44.00 ms | 50.87, 54.38 ms | 1.56, 1.62 ms | 2.21, 2.11 ms |
| Phone, 260 × 441 | 3.33, 3.66 ms | 5.71, 6.69 ms | 7.94, 10.04 ms | 0.93, 1.01 ms | 1.33, 1.50 ms |

Elapsed time matters for a deadline. The quickest replay had a warm GPU. The first replay followed a few milliseconds of CPU work, which is closer to one frame per tick.

| Frame | GPU path elapsed, quickest of three, mean | p95 | First replay, mean | p95 |
| --- | ---: | ---: | ---: | ---: |
| Desktop | 1.43, 1.61 ms | 2.55, 2.30 ms | 2.29, 2.20 ms | 3.65, 3.88 ms |
| Full scale | 2.59, 2.49 ms | 3.69, 3.41 ms | 3.45, 3.06 ms | 6.59, 4.39 ms |
| Phone | 1.37, 1.38 ms | 1.94, 2.02 ms | 1.96, 1.90 ms | 3.86, 2.55 ms |

**The CPU painter's cost follows the pixels. The GPU path's barely moves.** Full scale has 7.1 times the samples of the desktop frame. The CPU took about 4.8 times as long and the GPU path about 1.5 times. At full scale the CPU painter can't hold 60 Hz. Sending that many pixels through a terminal is a separate limit.

**The phone frame has a third of the samples and still costs the CPU 3.3 to 3.7 ms.** A desktop frame holds about 6,400 primitives and at most 8,529. That count sets a floor for the CPU painter. The renderer drew them in 24 draws on average and never more than 32.

At the desktop size the GPU path's elapsed time split into 0.33 to 0.35 ms for the walk, 0.19 to 0.25 ms to build the draws, 0.12 to 0.16 ms to submit, 0.70 to 0.73 ms waiting for the frame and 0.09 to 0.12 ms to copy it out. The walk's median was 0.27 ms. Its slowest poses took 3.5 to 3.7 ms. On the 15 poses that meet a new texture, the walk also converts that texture to RGBA.

The hooks compile away without the `gpu` feature. An unmodified build ran the [original profile](rust-field.md#reproduce-the-checks) in the same session at a mean of 3.84 ms per frame. The CPU painter's mean moved between 3.84 and 4.62 ms across runs on this busy machine.

## How close are the pixels?

| Frame | Channels that differ, mean | Worst pose | Differ by more than 2 levels, mean | Worst pose | Largest difference |
| --- | ---: | ---: | ---: | ---: | ---: |
| Desktop | 5.23% | 14.62% | 0.005% | 0.018% | 6 |
| Full scale | 3.57% | 8.05% | 0.003% | 0.007% | 5 |
| Phone | 11.33% | 20.91% | 0.032% | 0.074% | 6 |

Both runs of each size gave the same counts, so the GPU repeated its own output on this machine.

The shaders copy the CPU's rounding. A glow truncates each channel to a byte before adding. A disk rounds the filtered texel to a byte, then the tinted light. The remaining differences come from filtering. The CPU blends texels and mipmap levels with 8-bit weights and rounds between steps. The sampler keeps more precision. In the one difference image we looked at, at 23.5 s, the differences sat inside galaxy disks and the stars between them matched.

**No checksum would carry over.** The profiles and traces compare `rgb_crc32` and `png8_crc32` between runs. A GPU frame would never match a CPU frame, and we don't know that two GPUs agree. We tested one.

## What would a live flight save?

These are estimates from the per-frame costs, not measurements of a flight.

- **Desktop at 60 Hz.** The GPU path used 3.35 to 3.49 ms less CPU per frame. That is about a fifth of one core. In the [simulated terminal](rust-field.md#what-a-simulated-terminal-can-measure) the saver used 48 to 50% of a core. With the Rex server and the Mac app, the [whole pipeline](rex-complete.md) came to 115%.
- **Phone at 30 Hz.** 2.40 to 2.65 ms less per frame is 7 to 8% of a core. The saver used [about 40%](rust-field.md#cpu-at-the-phone-settings) at those settings.
- **The slowest frames.** At 60 Hz the painter and encoder share 16.7 ms. The CPU's slowest poses took 12 to 15 ms of it. The same poses took 1.2 ms of CPU and 1.8 to 2.0 ms elapsed through the GPU.

The terminal's work stays the same. The saver still encodes and hands over every frame, and Rex still decodes it. Preparing each galaxy's portrait also stays on the CPU. That took about [2 CPU seconds over 45 seconds](rust-field.md#how-much-memory-can-detail-save) of travel on a worker thread.

## What it would cost

- **Two painters.** A host without a usable GPU still needs the CPU painter. That includes a remote Linux host, a container and some virtual machines. The CPU painter would also stay as the reference for every checksum.
- **A slower start.** The adapter, device and four pipelines were ready 31 to 154 ms after the test asked for them. The first frame then took 12 to 51 ms. One earlier run, the first after building, needed 695 ms to become ready. That run isn't in the table. Today the saver shows its [first image after about 54 ms](rust-field.md#what-a-simulated-terminal-can-measure). A port could paint on the CPU until the device is ready.
- **More dependencies.** `Cargo.lock` grows from 35 packages to 153. The test executable grows from 2.2 MB to 7.2 MB with wgpu's default backends.

## Not measured

- **Power.** The GPU would wake 60 times a second. We have no reading of what that draws.
- **Other machines.** One Apple GPU on Metal. No Windows, Linux, older or integrated Intel hardware.
- **A live flight.** No clock, worker thread, encoder, terminal or Rex took part.
- **A GPU that idles between frames.** The replays ran back to back. The first replay is the closer guide.
- **Memory.** The prototype keeps every texture it uploads. A port would release a portrait with its galaxy.

## Reproduce

Run from the repository root. The test prints one CSV row per pose.

```fish
set trial cargo test --locked --release --features gpu --manifest-path rust/Cargo.toml -p saver-terminal --bin hubble-hd field::tests::gpu::profile_gpu_field -- --ignored --exact --nocapture --test-threads=1
$trial
env HUBBLE_GPU_SCALE=1 $trial
env HUBBLE_GPU_PANE=1219x2070 HUBBLE_GPU_SCALE=0.21875 $trial
```

Set `HUBBLE_PROFILE_FRAMES` to an existing directory to save both paintings of five poses as PNG files, with their difference multiplied by 64. It refuses to overwrite a file.

The [workspace checks](../rust/README.md#check-it) use `--all-features`, so on this branch they build wgpu as well. The comparison itself is ignored unless named.

### Read the columns

- `run`, `width`, `height` and `ready_ms` repeat on every row of a run. `ready_ms` is the time to get the adapter, the device and the pipelines.
- `prims` and `draws` count the recorded calls and the draws they became.
- `cpu_paint_ns` and `walk_ns` are thread CPU time for the CPU painter and for the walk with the hooks on. These and the other CPU columns read zero on Windows, where the test has no such clock.
- `upload_ns` is the elapsed time to queue new textures. The transfer itself lands in the first replay.
- `gpu_first_ns` is the elapsed time of the first replay. `gpu_wall_ns`, `gpu_thread_ns` and `gpu_process_ns` describe the quickest of three: elapsed time, the calling thread's CPU and the whole process's CPU.
- `build_ns`, `submit_ns`, `wait_ns` and `copy_ns` split that quickest replay's elapsed time.
- `differ_pct` and `over_2_pct` are the shares of color channels that differ at all and by more than two levels. `max_diff` is the largest difference in levels.
