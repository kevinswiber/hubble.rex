# Does the GPU painter pay off with Rex?

**Yes. At the desktop settings the saver, the Rex server and the Mac app together used 101% of one core with `gpu=1`, where they used 118% without it.** That is 17 points. Each of the four pairs saved 16.5 to 17.1. The saver fell from 27.1% to 10.2%. The server and the app did the same work either way.

**At the phone settings the three used 72% with it and 81% without, on a quiet machine.** That is 9 points. The saver saved 15, and the server and the app took 6 back in CPU time. They ran the same instructions on slower clocks.

**The power we can count fell.** The three processes drew 2.9 W of CPU power at the desktop settings with `gpu=1` and 3.9 W without. At the phone settings they drew 0.25 W and 0.36 W. The chip's GPU drew about 0.02 W more. CPU and GPU power together fell in all eight pairs. The whole system drew 20.1 W with it and 21.5 W without at the desktop settings on the quiet machine. At the phone settings its reading showed no direction.

**[The stop rule](gpu-painter.md#what-to-do-next) doesn't trigger.** It says to stop if the pipeline's total CPU doesn't fall or power rises. The CPU fell at both settings and in every pair. CPU power fell by far more than GPU power rose. The whole system's power fell at the desktop settings and showed no direction at the phone settings.

**It has one cost we hadn't seen: macOS charges the saver about 450 MiB more memory.** The saver's memory footprint peaked at 522 to 543 MiB with `gpu=1` and 82 to 93 MiB without. Its resident memory rose by only 36 to 39 MiB, which is what [the trial](gpu-trial.md) reported. [About 340 MiB of it is what Metal charges a process while it draws and copies](#memory). A Metal program with no wgpu pays the same for one small render pass and one copy pass, and gets it back a second after its last pass. The saver never stops drawing. **Most of it is wired, so macOS can't compress it or swap it out.** A Metal program kept all of its 340 MiB through 54 seconds at the warn level of memory pressure, and the saver still held about 380 MB of it at that level.

These are two series of eight 70-second flights on one Mac, with the Mac app as the only viewer. No phone took part.

## The desktop settings

| Two flights each | Hubble | Rex server | Mac app | Combined | Other busy cores |
| --- | ---: | ---: | ---: | ---: | ---: |
| Series 1, `gpu=0` | 27.52% | 51.68% | 40.58% | 119.78% | 4.6 |
| Series 1, `gpu=1` | 10.60% | 51.67% | 40.46% | 102.73% | 4.5 |
| Series 2, `gpu=0` | 26.72% | 50.97% | 38.69% | 116.39% | 1.1 |
| Series 2, `gpu=1` | 9.75% | 50.23% | 39.59% | 99.56% | 1.1 |

100% means one core. Each figure covers the first 45 seconds of sampling, as in [the complete flights](rex-complete.md). Those measured 114.95% for the same command without the GPU, of which the saver was 26.49%.

**The saving was 17 points on a busy machine and on a quiet one.** Other programs, mostly a virtual machine, kept about four and a half cores busy through series 1 and about one through series 2. The saving was 17.1 and 16.8 points.

| Run | Series | Setting | Hubble | Rex server | Mac app | Combined |
| ---: | ---: | --- | ---: | ---: | ---: | ---: |
| 1 | 1 | `gpu=0` | 27.83% | 51.67% | 40.46% | 119.96% |
| 2 | 1 | `gpu=1` | 10.59% | 51.55% | 40.74% | 102.89% |
| 3 | 1 | `gpu=1` | 10.61% | 51.78% | 40.17% | 102.57% |
| 4 | 1 | `gpu=0` | 27.21% | 51.69% | 40.70% | 119.60% |
| 9 | 2 | `gpu=0` | 26.42% | 51.03% | 39.49% | 116.94% |
| 10 | 2 | `gpu=1` | 10.04% | 50.43% | 39.35% | 99.82% |
| 11 | 2 | `gpu=1` | 9.45% | 50.02% | 39.83% | 99.29% |
| 12 | 2 | `gpu=0` | 27.01% | 50.91% | 37.90% | 115.83% |

**The server and the app ran the same instructions.** Series 2 also counted instructions and cycles. The server ran 6.80 billion instructions a second with either setting, and the app 1.48 billion. The saver ran 5.40 billion without the GPU and 0.96 billion with it.

**The saving grew through the flight.** The pipeline saved 11 to 12 points over the first ten seconds, 18 to 19 over the next 35 and 22 after that. Without the GPU the saver cost more as the flight went on, and with it the saver cost less. Without the GPU it used 24.6% of a core in the first ten seconds and 29.0% after second 45. With it, it used 12.9% and 7.3%.

| Seconds | Series 1, `gpu=0` | Series 1, `gpu=1` | Series 2, `gpu=0` | Series 2, `gpu=1` |
| --- | ---: | ---: | ---: | ---: |
| 0 to 10 | 112.7% | 101.0% | 111.1% | 99.7% |
| 10 to 45 | 121.8% | 103.2% | 117.9% | 99.5% |
| 45 to 69 | 124.8% | 103.1% | 121.9% | 99.7% |

**The worst second fell from 161 to 168% to 144 to 150%.** Without the GPU the worst second was second 26, during the approach, in all four flights. With it second 26 used 45 points less on average, and the worst second became second 18. No second of the first 45 used more with `gpu=1` than without, on average over the four pairs.

**We had predicted 10 points, and the prototype's flight came closest.** [The trial](gpu-trial.md#what-to-do-next) took the 40% it saved in a test terminal and applied it to the saver's 26.5%. That undercounted. [The prototype's flight](gpu-painter.md#a-45-second-flight) saved 2.9 ms a frame, which is 17.4 points at 60 Hz. We measured 16.9 points, or 2.8 ms a frame. The test terminal saved 2.2 ms a frame, and we don't know why it saved less.

### What the saver reported

| Run | Setting | Fresh images/s | Longest gap | Gaps over 25 ms | Painted on the GPU | Device ready | Wait per GPU frame |
| ---: | --- | ---: | ---: | ---: | --- | ---: | ---: |
| 1 | `gpu=0` | 60.00 | 18.7 ms | 0 | | | |
| 2 | `gpu=1` | 59.97 | 35.2 ms | 2 | 4,192 of 4,198 | 85.5 ms | 0.66 ms |
| 3 | `gpu=1` | 60.00 | 22.0 ms | 0 | 4,192 of 4,199 | 93.3 ms | 1.16 ms |
| 4 | `gpu=0` | 60.00 | 18.8 ms | 0 | | | |
| 9 | `gpu=0` | 59.97 | 48.8 ms | 1 | | | |
| 10 | `gpu=1` | 60.00 | 21.1 ms | 0 | 4,193 of 4,200 | 101.5 ms | 0.90 ms |
| 11 | `gpu=1` | 60.00 | 19.9 ms | 0 | 4,192 of 4,199 | 101.5 ms | 1.15 ms |
| 12 | `gpu=0` | 60.00 | 20.9 ms | 0 | | | |

**We still can't tell the settings apart on pacing.** Three gaps over 25 ms in eight 70-second flights, two with the GPU and one without. Every flight ended with no expired tick and no resize, and every GPU flight with `gpu_failed=0`. The CPU painted the first six or seven images while the device got ready. Nothing read the window this time, so these are the saver's own counters.

## The phone settings

| Two flights each, series 2 | Hubble | Rex server | Mac app | Combined |
| --- | ---: | ---: | ---: | ---: |
| `gpu=0` | 40.69% | 16.23% | 24.22% | 81.13% |
| `gpu=1` | 25.86% | 20.51% | 25.71% | 72.08% |

These flights use the phone's settings: 30 Hz, a 0.21875 scale and PNG8. The pane is 53 cells wide like the phone's, and 1431 × 1705 pixels where the phone's is 1219 × 2070. The Mac app drew it. **This is a phone-sized picture on a Mac, not a phone.**

**The pairs saved 8.4 and 9.7 points.** The saver saved 14.8. The server used 4.3 more and the app 1.5 more.

**The server and the app used more CPU time for the same work, because their cores ran slower.** At these settings almost everything runs on the efficiency cores. Those change speed with the load.

| Series 2, means | Instructions, billions/s | | Cycles, billions/s | | Clock while running, GHz | |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| | `gpu=0` | `gpu=1` | `gpu=0` | `gpu=1` | `gpu=0` | `gpu=1` |
| Hubble | 2.238 | 0.994 | 0.826 | 0.374 | 2.09 | 1.51 |
| Rex server | 0.585 | 0.582 | 0.278 | 0.265 | 1.73 | 1.27 |
| Mac app | 0.810 | 0.811 | 0.461 | 0.441 | 1.92 | 1.70 |
| All three | 3.633 | 2.387 | 1.565 | 1.080 | | |

These counters cover the whole flight, from 0.3 to 69 seconds. Over it the server ran the same instructions in 4% fewer cycles. Its clock ran 27% slower, so those cycles took 31% more CPU time, 21.0% of a core against 16.1%. **The cores ran slower, and CPU time rose for work that hadn't changed.** We think they slowed because there was less to do. At these settings CPU time undercounts the saving. The three processes ran 34% fewer instructions and 31% fewer cycles, and used 29% less energy.

**Slower clocks would explain part of why the later stages looked more expensive in the trial.** [It found](gpu-trial.md#where-did-the-cpu-go) that PNG8 encoding cost 65% more CPU for the same bytes, and guessed at a slower core. The trial didn't measure clocks. Here the saver's clock fell by 28%. If it fell the same way there, the same cycles took 38% more CPU time, which is part of the 65% and not all of it. The saver's encoder also took twice as long by the wall clock, 6.2 seconds per flight against 3.1 for the same 173 MB of images. A clock 28% slower doesn't account for that either. At the desktop settings the saver and the server run on the performance cores at 3.5 to 3.7 GHz with either setting, and their CPU time didn't rise. So the smaller rise the trial saw at the desktop settings stays unexplained.

### Series 1 is no use for CPU time here

| Run | Setting | Hubble | Rex server | Mac app | Combined | Other busy cores | P-core share, Hubble |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | `gpu=0` | 32.43% | 10.84% | 20.78% | 64.05% | 5.1 | 0.14 |
| 6 | `gpu=1` | 20.72% | 16.00% | 24.96% | 61.68% | 4.9 | 0.15 |
| 7 | `gpu=1` | 21.71% | 16.93% | 25.18% | 63.83% | 3.8 | 0.14 |
| 8 | `gpu=0` | 39.05% | 15.56% | 29.06% | 83.68% | 1.3 | 0.16 |
| 13 | `gpu=0` | 40.34% | 15.99% | 24.18% | 80.51% | 1.2 | 0.16 |
| 14 | `gpu=1` | 25.83% | 20.53% | 25.72% | 72.08% | 1.0 | 0.11 |
| 15 | `gpu=1` | 25.90% | 20.49% | 25.70% | 72.09% | 1.3 | 0.11 |
| 16 | `gpu=0` | 41.04% | 16.46% | 24.25% | 81.75% | 1.1 | 0.16 |

**The virtual machine went quiet during series 1, and the same setting then read 64% and 84%.** Runs 5 and 8 sent the same images, and both ran on the efficiency cores. We think those cores ran faster while the rest of the machine was busy, as series 2 shows they do under load. Series 1 didn't count cycles, so we can't check. Its energy figures point the same way as series 2's. We flew both settings again on the quiet machine with the counters added.

The saver held 30 fresh images a second in all eight. One flight without the GPU had two late images and the rest had none. The GPU painted all but three or four images.

## Power

**CPU power fell by 1.0 W at the desktop settings and 0.10 to 0.15 W at the phone settings.** This is the kernel's own estimate of the energy each process's CPU time used. It needs no administrator rights.

| Two flights each | Hubble | Rex server | Mac app | The three | GPU, whole chip | Whole system |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Desktop 1, `gpu=0` | 1.34 W | 2.23 W | 0.30 W | 3.88 W | 0.70 W | 35.3 W |
| Desktop 1, `gpu=1` | 0.33 W | 2.14 W | 0.30 W | 2.77 W | 0.73 W | 29.0 W |
| Desktop 2, `gpu=0` | 1.35 W | 2.21 W | 0.37 W | 3.93 W | 0.45 W | 21.5 W |
| Desktop 2, `gpu=1` | 0.34 W | 2.36 W | 0.34 W | 3.04 W | 0.47 W | 20.1 W |
| Phone 1, `gpu=0` | 0.275 W | 0.044 W | 0.082 W | 0.401 W | 0.346 W | |
| Phone 1, `gpu=1` | 0.171 W | 0.034 W | 0.058 W | 0.264 W | 0.367 W | |
| Phone 2, `gpu=0` | 0.280 W | 0.036 W | 0.038 W | 0.355 W | 0.293 W | 9.07 W |
| Phone 2, `gpu=1` | 0.188 W | 0.028 W | 0.035 W | 0.251 W | 0.315 W | 8.80 W |

**The saver's CPU power fell from 1.34 W to 0.33 W at the desktop settings.** The four pairs saved 0.88 to 1.20 W across the three processes. The server drew 0.14 W more with the GPU in series 2, in both pairs, and 0.09 W less in series 1, for the same instructions. We can't explain that.

**GPU power rose by about 0.02 W.** This is the whole chip's GPU, from the same energy counters `powermetrics` reads. All four pairs at the phone settings read 0.014 to 0.029 W more with `gpu=1`. The desktop pairs spread from 0.07 W less to 0.11 W more around the same mean. CPU and GPU power together fell in all eight pairs, by 0.77 to 1.16 W at the desktop settings and 0.08 to 0.13 W at the phone settings. The GPU drew 0.003 to 0.08 W in the five seconds before each flight, so most of what it draws in a flight is the app and the compositor showing the picture.

**The saver kept the GPU busy 2 to 3% of the time.** That is 2.1 to 3.4% at the desktop settings and 1.8 to 2.3% at the phone settings. The app used it 3.9 to 4.4% of the time at the desktop settings with either setting, and the compositor 23 to 33%.

**The whole system drew 1.3 and 1.5 W less at the desktop settings on the quiet machine.** That is the battery's mean of the system's load over a minute inside each flight, and it covers the display and everything else running. In series 1 the virtual machine moved it by more than the saver could, and the phone flights of that series have no usable figure. At the phone settings on the quiet machine it read 1.0 W less in one pair and 0.5 W more in the other. A tenth of a watt is below what it resolves. So at the phone settings the result rests on the CPU and GPU counters.

The compositor's CPU isn't in the totals, as before. It used 18.8% of a core without the GPU and 18.1% with it at the desktop settings, and 15.5% and 14.9% at the phone settings in series 2.

## Memory

**The saver's footprint rose by about 450 MiB at the peak. Its resident memory rose by 36 to 39 MiB.**

| Peak, by flight | Desktop, `gpu=0` | Desktop, `gpu=1` | Phone, `gpu=0` | Phone, `gpu=1` |
| --- | ---: | ---: | ---: | ---: |
| Resident | 88 to 98 MiB | 123 to 136 MiB | 85 to 87 MiB | 120 to 124 MiB |
| Footprint | 85 to 93 MiB | 531 to 543 MiB | 82 to 84 MiB | 522 to 524 MiB |

The footprint is what Activity Monitor shows as Memory. It includes memory the GPU holds for a process, which resident memory leaves out. The peak came about 37 seconds into each flight with `gpu=1`. Averaged after the first second, the footprint was about 420 MiB higher: 499 MiB against 80 at the desktop settings and 494 against 76 at the phone settings. [The trial](gpu-trial.md#what-it-costs) reported resident memory only.

**Most of it is GPU memory that arrives with the saver's first draw.** Six seconds into a run at the desktop settings `footprint` listed 383 MB of graphics memory in 91 regions, out of 482 MB. It listed all of it as dirty and none as reclaimable. Without the GPU the whole saver was 64 MB. The footprint had already reached 360 MiB at the first sample after the GPU was ready, 108 ms after launch. The saver calls the GPU ready after a small first draw of its own.

**It hardly follows the picture.** The peak was 531 to 543 MiB at the desktop size and 522 to 524 MiB at the phone size. We ran the desktop settings in the left pane of the split with parts of the scene off, and read it again at six seconds.

| Settings added | Graphics memory | Regions |
| --- | ---: | ---: |
| None | 383 MB | 91 |
| `crowd=0` | 380 MB | 69 |
| `crowd=0 companions=0 gas=0`, two runs | 380 MB | 67 and 65 |
| `novae=0 stars=0 through=0` | 383 MB | 90 |
| `detail=0` | 369 MB | 80 |

**Metal charges it to any process that draws and copies.** [A Metal program with no wgpu](../tests/metal_device.swift) makes a device and a queue, then runs the passes it is told to.

| Plain Metal | Peak footprint |
| --- | ---: |
| A device and a queue of 4,096 command buffers | 4.4 MiB |
| One empty command buffer | 4.7 MiB |
| One copy pass that fills a 4 KB buffer | 142 MiB |
| One render pass that clears a 64-pixel target | 204 MiB |
| The same, read back from a shared target with no copy pass | 203 MiB |
| One of each, in either order | 340 MiB |
| Two of each | 340 MiB |

The first copy pass costs about 137 MiB and the first render pass about 199 MiB, however small they are. More passes of a kind add nothing. A queue of 64 command buffers costs the same as one of 4,096.

**Metal gives it back about a second after the last pass.** [A sampler](../tests/footprint_timeline.py) read that program every 20 ms. Its footprint reached 340 MiB within 150 ms of the launch and was under 10 MiB again at 1.3 seconds, with the process still running.

**wgpu pays the charge for a moment when it opens a device, because it draws once to test the GPU.** [A small program](../rust/terminal/examples/gpu_device.rs) asks for the adapter and the device the way the saver does and stops where it is told.

| Stops after | Peak footprint | Peak resident |
| --- | ---: | ---: |
| Nothing | 1.9 MiB | 5.8 MiB |
| The adapter | 3.8 to 4.0 MiB | 11 MiB |
| The device, with wgpu's strict WebGPU flag | 5.6 MiB | 15 MiB |
| The device | 364 MiB | 17 MiB |
| One cleared 64-pixel target, with the strict flag | 342 MiB | 17 MiB |
| One cleared 64-pixel target | 364 to 495 MiB | 18 MiB |

When wgpu opens a device on Metal it tests indirect command buffers. The test runs a compute pass, draws once and copies the pixel out, so it pays for a render pass and a copy pass. The strict flag turns the test off, and the device then costs 5.6 MiB until the first frame. wgpu also clears a small buffer of its own in a queue's first submission, which is a copy pass. So one cleared target pays for both pools even with the test off. The memory hint, lower limits and clearing the instance flags each left the total at 364 MiB or more.

**The test's memory doesn't stay.** With `hold` the program keeps its device for five seconds, and the sampler reads it every 20 ms. The sampler also prints the highest footprint the kernel recorded, which catches a peak that comes and goes between two samples.

| Program | Runs | Peak | Footprint after launch |
| --- | ---: | ---: | --- |
| The device | 6 | 364 to 365 MiB | 10 MiB within 47 to 173 ms, and 8 MiB after two seconds |
| The device, with the strict flag | 4 | 5.6 MiB | 5.6 MiB throughout |
| One cleared target | 12 | 364 to 495 MiB | 335 MiB in eight runs and about 358 in four, until 1.1 to 1.4 s, then 12 to 15 MiB |
| One cleared target, with the strict flag | 6 | 342 MiB | 342 MiB until 1.1 to 1.3 s, then 11 to 14 MiB |

**It goes when its queue goes.** The test runs its passes on a command queue of its own, and that queue is released when the test returns. Plain Metal does the same. With `drop` our Metal program releases its queue and keeps the device. In four runs its footprint was back to 8 MiB within 73 to 92 ms of the launch. With the queue kept it stayed at 340 MiB until 1.1 to 1.3 seconds.

**The test can still raise the peak by far more than 22 MiB.** A program that draws as soon as its device is open peaked at 364 to 495 MiB over 22 runs, against 342 with the test off. It was 364 MiB in seven runs and over 400 in eleven. Ten of the runs were under `/usr/bin/time -l` and reached 420. The other twelve were under the sampler, which reads the same counter in the kernel, and reached 495. That looks like the program's own pools arriving before Metal has freed the test's. Plain Metal shows the same with no wgpu. With one queue dropped and a second drawing at once, it peaked at 388 to 452 MiB in six runs, against 340 with a single queue.

**What it holds afterwards moves by a few MiB.** With the test on, one cleared target held 335 MiB in eight runs and about 358 in four. With it off it held 342 every time. Plain Metal held 332 MiB after a dropped queue and 340 with a single one, so the lower figure isn't wgpu's doing. We can't explain either figure.

We got this wrong twice. We first counted 22 MiB of the test as memory the saver keeps. Then we called 22 MiB all that the test adds to a peak. Three runs agreed on it, and we passed over a 411 MiB reading in one timeline. Review caught both. [The readings are here](gpu-device-memory.txt).

**So the saver holds about 340 MiB because it never stops drawing.** It runs a render pass and copy passes for every frame, so Metal never gets its second of quiet. wgpu's test moved what one cleared target holds by 7 MiB down or 17 up, and we didn't run the saver without the test. The rest, about 100 MiB at the peak, we didn't split.

**The Rex app pays part of it too.** It draws with Metal. We read it ten times after the flights. It held 200 MB of this kind of memory in the first reading and 8 MB in the other nine. That is close to what one render pass costs. We didn't check what it was drawing.

**macOS didn't take it back at the warn level.** The memory is wired while the process draws, which means the system can't compress it or swap it out. `footprint -w` shows how much of each kind is wired and how much has been swapped. It prints MB and means MiB.

| Read while it drew | Pressure level | Graphics memory | Of it wired | Swapped |
| --- | --- | ---: | ---: | ---: |
| The Metal program, 60 rounds a second | Warn | 329 MB | 329 MB | 0 |
| The saver in the test terminal, `gpu=1`, at 8 s | Warn | 382 MB | 381 MB | 0 |
| The same run at 16 s | Warn | 370 MB | 370 MB | 0 |
| The saver in the test terminal, `gpu=0` | Warn | None | | |

We drew with the Metal program for 70 seconds and ran `memory_pressure -l warn` from second 10 to second 35. That takes real memory until macOS reports the warn level. A run in the Rex pane had read 383 MB of the same graphics memory, so the test terminal's figures stand for it. The level reached warn at second 15 and stayed there to the end. **The footprint stayed at 340 MiB for all 54 of those seconds.** The program ran 60 rounds in every second but one, which had 59. Swap in use didn't change. In the reading at the warn level macOS had compressed or swapped 2,624 KB of the program's other memory and none of the 329 MB. So the pressure reached this process and left that memory alone.

**This Mac was at the edge of the warn level on its own.** It read warn before we added anything and normal a minute and a half later. After our pressure was gone it stayed at warn for at least five minutes, with about as much memory free as before. That may be left over from our test. The Mac had 6.7 GiB in swap throughout, and three virtual machines held about 23 GiB. So a wired 340 MiB probably costs something here: it is memory other programs can't use. We didn't record the level during the flights.

We didn't try the critical level. On a Mac that already has 6.7 GiB in swap, that puts other programs at risk.

**We found nothing from Apple about this memory. One public report shows the same pattern.** Our searches of Apple's Metal documentation and developer forums found nothing that names it or gives its size. [A report on the Text³ editor](https://github.com/Zanttux/text3/issues/527) found the same pattern with a Metal program of its own, on an M5 with 24 GB and the same macOS build. It concludes that Apple's GPU driver keeps one command pool for copy and compute passes and one for render passes. Each is charged at the first commit that uses it and freed about a second after the last. Its pools were 28.5 and 38.5 MiB, 67 MiB together. Ours are 137 and 199 MiB. **So the size seems to depend on the Mac. That M5's two pools were a fifth the size of this M4 Max's.** The M5's figures are that report's and not ours, and its probes and raw data aren't published.

We read about two other things and tested neither. Metal 4 gives an app its own [command allocator](https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api), whose memory the app can reset and use again. wgpu 31 uses the older command queue. wgpu has [an open issue](https://github.com/gfx-rs/wgpu/issues/11506) about the time its test adds when a device opens. We found none about the memory, so we added [our readings](https://github.com/gfx-rs/wgpu/issues/11506#issuecomment-8006375850) to that one. We didn't read one Apple forum thread, [on residency sets that aren't freed](https://developer.apple.com/forums/thread/839089), because it asked for a bot check.

**Leaving wgpu would avoid part of it at most.** The render pass's 199 MiB stays. A Metal program that reads its target back with no copy pass costs 203 MiB. The saver copies three ways through wgpu: to read each frame back, to send each frame's instances and to send each new texture. All three would have to go to save the 137 MiB. The Text³ report says much the same of its 28.5 MiB: it goes only if every copy pass does, and that would take a patched wgpu.

## How these flights differ from the earlier ones

- **Newer Rex.** Server `1.1.0-snapshot.3718` and Mac app `1.0.2-snapshot.2514`. [The complete flights](rex-complete.md) used `3642` and `2489`. The flights without the GPU read 116 to 120% here against 115% there.
- **Longer flights.** Each flew 70 seconds, so that one of the battery's one-minute power readings fell inside it. CPU shares still cover the first 45 seconds. Energy, GPU time and the compositor cover seconds 0.3 to 69.
- **No window reader.** It needs Screen Recording permission. So there is no first motion and no count of window changes.
- **The sidebar was hidden.** That gave the same 108 × 31 cells and 2916 × 1705 pixels as before.
- **A quieter Rex.** Idle CPU before each flight was 0.4 to 1.4% for the server and under 0.1% for the app. Before it was 2.9% and 3.8%.
- **A lighter observer.** It used 0.6 to 0.8% of a core, against 5.6 to 6.3%.

## Not measured

- **A phone.** Its CPU, its GPU and its battery. The phone-settings flights drew in the Mac app.
- **A remote viewer, an iPad or more than one viewer.**
- **Battery power.** The Mac was on its adapter.
- **Power at the wall or by rail.** CPU power is the kernel's estimate for each process. `powermetrics` needs administrator rights, and we didn't run it. Memory and display power are only in the system figure.
- **What the window showed.** Nothing read it.
- **The 340 MiB on another Mac, or at the critical pressure level.** A public report read 67 MiB on an M5. We haven't checked that, or its account of what the memory holds.
- **GPU power to better than a few hundredths of a watt.**
- **Heat and long runs.** Each flight lasted 70 seconds.
- **The Lua launcher.** Only the command line set `gpu=1`.
- **Other machines, seeds and scenes.** One Apple M4 Max, seed 3 of the field.

## What to do next

**Keep it as an opt-in trial, and weigh the memory.** The pipeline's CPU fell and so did the power we can count, so the stop rule lets it continue. The price now reads: a second painter, pixels that differ by a few levels, 118 more packages, a program five times the size, and about 450 MiB more memory at the peak by macOS's count. In the test terminal about 380 MB of it was wired.

1. **Decide whether 17 points of a core and 1 W are worth about 380 MB of wired memory.** The saver still held it at the warn level of memory pressure. A public report read 67 MiB on an M5, so it may be smaller on a smaller Mac. Take our own readings on one. Leaving wgpu would save 137 MiB of it at most, and only if the frame, the instances and the textures all travel without a copy pass.
2. **Measure a phone.** These settings saved 9 points and 0.1 W on a Mac. The phone's own cost is what matters there.
3. **Measure on battery,** where the system reading is the answer and not a cross-check.
4. **Read the window,** to settle pacing.

## Reproduce

Run from the repository root on macOS, with the Mac app as the only viewer and Rex in front with nothing over it. Build with the feature first, as in [the trial](gpu-trial.md#what-the-trial-is).

```fish
set lab (mktemp -d)
swiftc -O -o "$lab/gpu-energy" tests/gpu_energy.swift -lIOReport
set rex "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"
```

Make a session with one pane and show it in the Mac app. Hide the sidebar, so the pane is 108 × 31 cells. Split it with `rex split --ratio 42`, which gave a right pane of 53 × 31 cells. Set `wide` and `narrow` to the two panes' block IDs. Zoom the left pane with `rex zoom $wide --on` for the desktop flights and `--off` for the phone flights.

```fish
set fly python3 tests/rex_pipeline.py --rex "$rex" --out "$lab/runs" --gpu-energy "$lab/gpu-energy"
set n 0
for g in 0 1 1 0
    set n (math $n + 1)
    $fly --block $wide --label d$n-gpu$g -- scene=field seed=3 format=shm gpu=$g
end
set n 0
for g in 0 1 1 0
    set n (math $n + 1)
    $fly --block $narrow --label p$n-gpu$g -- scene=field seed=3 fps=30 scale=0.21875 format=png8 gpu=$g
end
python3 tests/rex_pipeline_summary.py --runs "$lab/runs" --out "$lab" --series d1-gpu0 d2-gpu1 d3-gpu1 d4-gpu0 p1-gpu0 p2-gpu1 p3-gpu1 p4-gpu0
```

Each flight takes two minutes. The harness warms the saver up for three seconds and dismisses it. It samples five idle seconds. It launches five seconds before the battery's next one-minute reading, samples about every 100 ms and sends a key after 70 seconds. Then it prints the flight's shares, the first sample's time, the pane's size and the app in front, so a bad flight shows at once.

The memory of a bare device, and of Metal alone:

```fish
cargo build --release --locked --features gpu --manifest-path rust/Cargo.toml -p saver-terminal --example gpu_device
for stage in none adapter "device strict" device "frame strict" frame "frame usage" "frame downlevel" "frame noflags"
    echo $stage
    /usr/bin/time -l rust/target/release/examples/gpu_device (string split " " $stage) 2>&1 | grep "peak memory footprint"
end
swiftc -O -o "$lab/metal-device" tests/metal_device.swift
for passes in none empty fill clear read "clear fill" "fill clear" "clear fill clear fill"
    echo $passes
    /usr/bin/time -l "$lab/metal-device" 4096 (string split " " $passes | string match -v none) 2>&1 | grep "peak memory footprint"
end
python3 tests/footprint_timeline.py "$lab/metal-device" 4096 clear fill hold
python3 tests/footprint_timeline.py --seconds 3 rust/target/release/examples/gpu_device device hold
python3 tests/footprint_timeline.py --seconds 3 rust/target/release/examples/gpu_device frame hold
python3 tests/footprint_timeline.py --seconds 3 "$lab/metal-device" 4096 clear fill drop hold
python3 tests/footprint_timeline.py --seconds 5 --every 1 "$lab/metal-device" 4096 clear fill drop clear fill pace=4
```

For a running saver, `footprint -w (pgrep -n hubble-hd)` lists its memory by kind, with what is wired and what is swapped. `footprint (pgrep -x Rex)` does the same for the Mac app.

The memory under pressure. The last command takes real memory from the whole Mac, so run it only on a machine you can afford to slow down. Stop it with Control-C after 25 seconds, or sooner if the level reads 4.

```fish
python3 tests/footprint_timeline.py --seconds 70 --every 1 "$lab/metal-device" 4096 clear fill pace=70 &
sleep 10
memory_pressure -l warn
```

While the level reads 2, `footprint -w (pgrep -n metal-device)` in a second terminal shows the wired column. The saver in the test terminal, read the same way:

```fish
python3 tests/terminal.py --rust --expect-timer --stats --seconds 26 --pane 108x31x27x55 scene=field mode=filtered format=auto scale=0.375 fps=60 seed=3 speed=1 adaptive=0 gpu=1 seconds=24 &
sleep 8
footprint -w (pgrep -n hubble-hd)
```

### The runs

We flew on 22 December 2026 between 20:31 and 21:09 on an Apple M4 Max with ten performance and four efficiency cores, on its adapter, with macOS 27.2.1 and the built-in display at 120 Hz. The saver was the `gpu` build of `9737fd4`, 6,404,832 bytes, with Rust 1.100.0 and wgpu 31.0.1 on Metal. Every flight used the same file.

| Runs | What | Order | Other busy cores |
| --- | --- | --- | ---: |
| 1 to 4 | Desktop, series 1 | `gpu` 0, 1, 1, 0 | 4.5 to 4.7 |
| 5 to 8 | Phone, series 1 | `gpu` 0, 1, 1, 0 | 5.1 falling to 1.3 |
| 9 to 12 | Desktop, series 2 | `gpu` 0, 1, 1, 0 | 1.1 to 1.2 |
| 13 to 16 | Phone, series 2 | `gpu` 0, 1, 1, 0 | 1.0 to 1.3 |

**We flew each series twice and stopped there.** Series 1 was the plan. Its phone flights couldn't be compared, as [above](#series-1-is-no-use-for-cpu-time-here). Before series 2 we added the instruction, cycle and performance-core counters to the harness. We flew the desktop flights again too, to have them on a quiet machine with those counters. Both desktop series agree, so both are reported.

Three eight-second flights checked the harness: one before each series, and one before the phone flights of series 1. They aren't in the files. Rex was in front before and after every flight. The first sample came 5 to 13 ms after launch.

The first `footprint` readings came at 20:50, between the two series. The five six-second runs with parts of the scene off came right after the last flight. One of them repeated another's settings. The small programs came after those. The plain Metal passes, their timing and the Rex app's readings came 25 to 45 minutes after the last flight. We kept the Rex app's first reading and its last six.

The pressure run came at 22:00. A watchdog was set to stop `memory_pressure` at the critical level, after 25 seconds or if swap grew by 2 GB. It stopped it at 25 seconds. The saver's readings in the test terminal came a minute later, with our pressure gone and the Mac still at the warn level.

The readings of what stays after a device opens came the next morning. The Mac had restarted, so it was at the normal level with no swap in use. We read the peaks again then, three runs of each. After review we took the runs behind the second table at 12:12, a second apart. The Mac was at the normal level when they began and at the warn level when they ended, with no swap in use. The sampler prints a point when the level changes, and the first such point came in the third run of plain Metal with its queue kept. So as far as it shows, the wgpu runs under the sampler came before the change, and the queue-drop runs, the paced runs and the runs under `/usr/bin/time` came after it. A change between two runs wouldn't show. We don't know whether it changed the readings.

**The restart cleared the raw files.** The flights' raw runs, the memory readings and the pressure run were in a temporary folder. The CSV files here were built from the flights before that, and a reviewer had rebuilt them from the raw runs and got the same bytes. The other readings of 22 December now exist only as the figures in this report.

### Read the columns

In [gpu-pipeline.csv](data/gpu-pipeline.csv), one row per flight in the order they flew:

- `run`, `label`, `series`, `setting` and `gpu` name the flight. `first_sample_us` is the first sample's time after launch.
- `saver_pct`, `server_pct`, `app_pct`, `rex_pct` and `sum_pct` are shares of one core over `span_us`, the first 45 seconds of sampling. `steady_pct` leaves out the first second. `flight_saver_pct` and its neighbors cover `flight_span_us`, from 0.3 to 69 seconds.
- `helper_pct` is Rex's network helper. `observer_pct` is the harness. `idle_server_pct`, `idle_app_pct`, `idle_compositor_pct`, `idle_gpu_w` and `idle_compositor_gpu_pct` are from the five seconds before the flight.
- `compositor_pct` is WindowServer's CPU. `machine_cores` is how many cores the whole machine kept busy, and `other_cores` is that less the three processes and the compositor.
- `saver_w`, `server_w`, `app_w` and `cpu_w` are CPU power from each process's energy counter. `gpu_w` is the whole chip's GPU. `system_w` is the battery's mean system load over the minute inside the flight.
- `saver_gpu_pct`, `app_gpu_pct` and `compositor_gpu_pct` are the share of the time each kept the GPU busy.
- `_ginstr_s` and `_gcycles_s` are billions of instructions and cycles a second. `_ghz` is cycles per second of CPU time. `_pcore_share` is the share of CPU time spent on performance cores. Of these, series 1 has only `saver_pcore_share`.
- `saver_peak_mib` is peak resident memory and `saver_footprint_mib` is the peak footprint, both from the samples.
- The columns from `pane_px` to `gpu_failed` are the saver's [exit summary](rust-flight.md#read-the-exit-summary) and [the `gpu_` fields](gpu-trial.md#what-the-trial-is). At 30 Hz every interval is over 25 ms, so read `fresh_late` there. `front` is the app in front before and after.

In [gpu-pipeline-cpu.csv](data/gpu-pipeline-cpu.csv), one row per second of each flight, with each interval's real length in `span_us`. Weight by it.

In [gpu-pipeline-samples.csv](data/gpu-pipeline-samples.csv), every sample. `phase` is `idle` or `flight`, and `t_us` counts from the launch in a flight. The other columns are running totals: CPU time and time on performance cores in nanoseconds, energy in nanojoules, instructions and cycles. `saver_rss` and `saver_footprint` are bytes.

In [gpu-pipeline-readings.csv](data/gpu-pipeline-readings.csv), the slower readings, nine per flight. `reading` names each: two around the idle sample, then the start, 15, 30, 45 and 69 seconds, one after the saver left and one when the battery's minute closed. The GPU columns are each process's GPU time in nanoseconds and the chip's GPU energy in nanojoules. The tick columns are the machine's CPU ticks. The battery columns are its running sum of load in milliwatts, its count of seconds and when it last updated.
