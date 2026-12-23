# A standalone Hubble flight in Rust

Start with [the endless field](rust-field.md) for the screensaver. `scene=field` chooses **Filtered at 60 ticks/s**, scale 0.375 and automatic transfer. It paints all 17 galaxy kinds, steers between groups and follows stars and gas through each encounter. See the [field measurements](rust-field.md#what-the-port-costs) for this workload.

Keep `scene=flight`, `scene=stars` and `scene=pass` for controlled comparisons. The first repeats one rotating spiral every 24 seconds, the second isolates the sky and the third repeats a fly-through. On the test Mac, [shared RGB](#local-shared-memory-experiment) saved [17% across Hubble and Rex](rex-profile.md#same-pane-both-orders) on the fixed pass at similar window timing to PNG. Try [0.333 for fewer pixels](rex-profile.md#fewer-pixels-at-60-hz) at the same rate, 0.5 for more detail or 30 ticks/s to send fewer images. See the [experiment log](rendering-decisions.md) for the trade-offs.

## Try it

Build from the repository root with Rust, Cargo and a C compiler. Run one command at a time in a terminal with Kitty graphics. Press a key or click after the first half second to exit.

```fish
cargo build --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd
set flight "$PWD/rust/target/release/hubble-hd"
$flight scene=field seed=3 --stats
$flight mode=filtered format=auto fps=60 scale=0.375 --stats
$flight mode=filtered format=png fps=30 scale=0.5 --stats
$flight
$flight mode=hybrid format=png
$flight mode=dense fps=24 mbps=8
```

To see the difference in the sky, follow one bright star near an edge. Try the same settings for each mode. Retained and Dense replace the sky about every 3.58 seconds at normal speed, or 14.3 seconds at quarter speed. Filtered now [draws the stars directly](rendering-decisions.md#why-the-sky-jumped-every-358-seconds) at every pose. Watch the star through that boundary, then bring back the spiral with `scene=flight` and watch how evenly its arms turn.

```fish
$flight scene=stars mode=retained speed=0.25
$flight scene=stars mode=dense speed=0.25
$flight scene=stars mode=filtered speed=0.25
$flight --help
```

Without arguments the binary preserves the original experiment, `mode=dense format=zlib scene=flight scale=0.5 speed=1 fps=60 seed=3 mbps=0 trust=0 adaptive=0`. The three study scenes use the first heading of Hubble's seed 3 camera throughout. The [field](rust-field.md#settings) has its own defaults and follows a changing course. `scale` sets the sampling resolution. `fps` caps ticks and `mbps` paces uploads, with zero disabling pacing. The clock uses elapsed time and skips missed deadlines.

### Choose a transfer at startup

Use **`format=auto`** to let Filtered choose once at startup. With `--stats`, the last field on exit shows the selected format. An explicit shared memory or PNG choice fails if its probe fails. The three study scenes default to zlib. The field defaults to automatic transfer. Compressed shared memory is opt-in.

| Settings with `format=auto` | Order of preference |
| --- | --- |
| Filtered with probes and no upload cap | Shared RGB on macOS or Linux, then PNG, then zlib |
| Filtered with a positive `mbps` cap | PNG, then zlib |
| `trust=1` or any other rendering mode | zlib |

Hubble still requires a successful base graphics query unless `trust=1`. A shared memory probe needs a positive reply and a reader that removes the test object's name. A missing facility, refusal or unconfirmed removal lets Hubble try PNG. Terminal I/O errors end the run. If the first full image times out, Hubble exits. Later timeouts drop the abandoned image and let the flight continue. It never switches formats in the middle of a flight.

The probe checks the handoff to the terminal server. In a [remote iPad trial](rex-profile.md#a-remote-ipad-and-a-local-viewer) the server could open shared RGB on the Mac. Hubble cannot observe how Rex forwards the images. Use the [optional network diagnostic](rex-traffic.md#measure-a-remote-flight) when viewing a Mac through Rex's built-in Tailscale. An explicit byte budget paces inline uploads to the server. [Adaptive timing](#adapt-to-a-slow-machine-or-reader) is a separate option.

### Fly through a group of galaxies

Add `scene=pass` to a Filtered command. Leave the seed, scale, frame rate and format unchanged to compare with the single spiral.

```fish
rust/target/release/hubble-hd scene=pass mode=filtered scale=0.375 fps=60 format=auto --stats
```

For a timed comparison, add `seconds=24.3` to run for about one pass at normal speed. The timer starts after the terminal probes and includes painter startup. It checks elapsed time at each tick, even if adaptation skips an update. An OS write, a pending paint or cleanup can delay exit. You can still dismiss early. Omit `seconds` for an unlimited flight.

![A blue spiral approaching from the left with pink and blue glowing gas across its arms](rust-pass.png)

*The Rust renderer at second 15, seed 3, 759 × 444 samples.*

Watch the small companions as they move off screen. At second 11 the camera enters the disk off center. The spiral stops turning and expands faster. Gas and dust cross the arms, then nearby stars pass even faster as the next group comes into view. The disk fades by second 18.79. The next group approaches from the other side. The camera keeps moving across the 24-second boundary.

The [motion comparison](rendering-decisions.md#what-changes-on-a-fly-through) explains how this uses the Lua flight's speeds and reduces shimmer in distant galaxies. The [server profile](rex-profile.md#through-the-disk) covers the overlapping layers.

### In Rex

For the complete field, [set `rust` on the Hubble module](rust-field.md#in-rex). This registers the Rust command under the usual `hubble-hd` name. Leave the module alone to keep your existing savers and add a comparison separately.

Add a name to the existing [screensaver.rex command table](https://github.com/kevinswiber/screensaver.rex#any-terminal-program) before setup. Use an absolute path on the machine running the saver. Pick **Hubble flight** with **Choose Screensaver…** to try it without changing the configured default.

```lua
opts.savers = opts.savers or {}
opts.savers["hubble-flight"] = {
  title = "Hubble flight",
  command = { "/path/to/hubble-hd", "scene=field", "seed=3" },
}
```

Lua passes arguments once. The executable owns the terminal, input, animation and graphics. It needs no LuaJIT, FFI or separate encoder library. The [terminal loop and graphics encoder](../rust/README.md) are shared with Dusk. A future block could change a running saver's limits. [Battery adjustments](rendering.md#can-a-saver-adjust-while-it-runs) remain a proposal.

For the fixed fly-through, use `"scene=pass", "mode=filtered", "format=auto", "fps=60", "scale=0.375"` after the path. On an isolated server, `screensaver.rex` at `333dc45` opened that version with `Pane.show`. We verified the foreground process path and that sending `q` removed just the saver and left its parent pane running. This exercised a direct command launch without the idle watcher or a graphical app.

On Unix the command checks Kitty graphics support. With `format=png` it asks specifically about PNG. If the terminal declines, use `format=zlib`. Use `trust=1` only in a known compatible terminal. It skips all probes and disables row edits. Other platforms currently require this setting. The Rust command has run in Rex on Apple silicon and Windows ARM64.

`format=png8` explicitly selects indexed PNG for Filtered mode. It checks an indexed image before the first upload unless you supply `trust=1`. A refusal restores the terminal and exits. Try `format=png` for full color. The [phone comparison](rex-traffic.md#one-minute-on-an-iphone) shows the cost of each choice. Automatic negotiation never reduces the number of colors.

### Local shared memory experiment

When Hubble and the terminal server share a POSIX memory namespace, use this path for the same Filtered samples with less CPU on the test Mac. The [attached comparison](rex-profile.md#same-pane-both-orders) ran the fly-through below with PNG and shared RGB in both orders.

```fish
rust/target/release/hubble-hd scene=pass mode=filtered format=shm fps=60 scale=0.375 --stats
rust/target/release/hubble-hd scene=pass mode=filtered format=shm-zlib fps=60 scale=0.375 --stats
```

All shared formats require macOS or Linux, `mode=filtered`, `trust=0` and `mbps=0`. The upload command carries only the name and metadata. Each format probes with a one-pixel object in its own encoding and requires a positive reply and removal of the query object. If the probe fails, try `format=auto`. For a slow connection, use a paced inline format. The local command rate cannot predict the server's network traffic.

- **`format=shm`** stores raw RGB. Rex can compress it for viewers.
- **`format=shm-zlib`** compresses the same RGB in Hubble. The shared object holds a zlib stream. Kitty's `o=z` describes the compression and `S` gives the stored length in bytes. The reader still gets the full color and resolution. With `format=zlib` those compressed bytes travel inline through the terminal as Base64.
- **`format=shm-png8`** is a [command-line experiment](rex-shared-png8.md). It passes the same fixed-palette PNG as `format=png8` via shared memory. Use immediate placement. The Lua settings table accepts inline PNG8 only for indexed color.

For a [local diagnostic](stored-blocks.md#try-the-rust-comparison) only, add `--trace --stored-blocks` to explicit `format=shm-zlib` and redirect stderr to a CSV. This keeps the zlib wrapper but sends all the RGB bytes. With [one local Mac viewer](rex-stored.md) it used 2.74 times the shared bytes and 7.3% more CPU overall. Leave this flag off when comparing normal transfers.

Only one shared object can be outstanding. The terminal must unlink it before the next upload. The saver checks at each tick and discards a stale pose after a long wait. If the terminal never takes the first image, the saver exits with an error after 750 ms. Once it has taken one, a late release means a busy terminal. The saver then waits up to 10 seconds, removes the name and sends a current image. It cleans up on refusal, timeout, keyboard or mouse dismissal and on hangup, interrupt and termination signals. A forced kill or crash can still leave one object. Unlinking an image does not confirm it was displayed.

After the first frame, a shared transfer can [wait briefly](rex-profile.md#a-late-paint-can-still-make-the-tick) if the next image is almost ready. Both shared and inline Filtered transfers can [repaint a queued pose on resize](rex-profile.md#can-we-avoid-a-held-pose-on-resize) when `adaptive=0` and `mbps=0`. `paint_waits` counts waits for both purposes and `paint_arrivals` counts images received during them. `shared_bytes` counts the payload stored in shared objects before page rounding, raw RGB for `shm`, compressed RGB for `shm-zlib` and a complete PNG for `shm-png8`. `upload_bytes` counts the image commands separately.

### Adapt to a slow machine or reader

For `scene=field`, [`adaptive=crowd`](field-pressure.md) can reduce the number of distant galaxies first. The [`--stats` counters](field-pressure.md#what-can-the-saver-actually-detect) separate painting delays, long writes and over-budget uploads even with adaptation off. An explicit `mbps` limit can trigger the fade by itself. Only sustained trouble doing the work or waiting on the reader can trigger half rate.

Add `adaptive=1` to any Filtered flight. The saver can halve the update rate under sustained pressure and return to the requested rate after recovery. At 60 Hz that means 30 Hz while struggling. The camera keeps its speed, sampling resolution and fractional motion. Keyboard, mouse, resize and shared object checks keep the original clock.

```fish
rust/target/release/hubble-hd mode=filtered scene=pass format=png scale=0.375 fps=60 adaptive=1 --stats
```

Watch `rate_changes` for the number of transitions and `skipped_ticks` for the updates deliberately omitted by this policy. An odd number of transitions means Hubble finished at half rate. Keep `adaptive=0` for fixed-rate comparisons. A slow connection may still need an explicit `mbps` upload budget. The saver has no feedback about the client's display, battery or link speed. See the [thresholds and recovery test](rendering-decisions.md#when-should-the-rate-change).

With a positive `mbps` setting, Filtered can [wake between ticks](rendering-decisions.md#pacing-between-ticks). It spaces upload starts using the size of the previous Kitty transfer, including inline encoding. Large images can still take longer than one frame. The limit applies to Hubble's local writes. Measure the remote connection separately.

With both `adaptive=1` and a positive `mbps`, the [later deadline wins](rendering-decisions.md#when-the-rate-and-byte-limits-overlap). The saver can start painting during a skipped tick. A tick counted in `skipped_ticks` may also fall inside a wait for the upload budget. Count actual images with `skies`.

## Which motion changes?

At 2560 × 1440 and half scale, all modes paint 1032 × 580 sky samples.

| Mode | Sky | Spiral |
| --- | --- | --- |
| Retained | Repeat each sample in a 2 × 2 block and move a whole-pixel crop. | Move a crop between repaints, up to 10 new poses per simulation second. |
| Dense | Repeat each sample in a 4 × 4 block for half the step size. The larger image costs an extra 21.5 MB of uncompressed RGB. | Same as Retained. |
| Hybrid | Same as Dense. | Send a transparent layer at fractional positions, up to 20 poses per simulation second. Hold its position between updates. |
| Filtered | Sample at fractional positions. | Rotate at each new sample time and send a single RGB view of both layers. |

The [camera test](../rust/terminal/src/bin/hubble-hd/camera.rs) replays the first interval at an ideal 60 ticks/s. The two grids matched all 2,148 rectangles from the Lua camera across both speeds, including the initial positions. A hold means that the entire crop repeated. Step error measures how much the projected motion of 25 points differs from continuous zoom, in root mean square display pixels per tick.

| Speed | Ticks | Retained holds | Dense holds | Retained error | Dense error |
| --- | ---: | ---: | ---: | ---: | ---: |
| Normal | 214 | 88 | 13 | 0.50 px | 0.26 px |
| Quarter | 858 | 712 | 579 | 0.29 px | 0.20 px |

Filtered avoids this rounding, but a repaint can still change a star's brightness or shape. A late upload, terminal redraw or network stall can still hold the view. A count of output batches can hide a stationary sky when the spiral keeps moving.

## What the terminal received

The following tables are the **original three-mode study** with zlib. The [follow-up measurements](rendering-decisions.md#results-after-the-changes) cover the full approach, Hybrid, PNG and the revised painters.

Local diagnostics on 20 December 2026 with an Apple M4 Max, macOS 27.2.1 and a release build. One short run per row at 2560 × 1440, scale 0.5, speed 1 and seed 3. A pseudo-terminal counted completed synchronized updates between the first and last batch, including replacements. Gaps exclude startup. MB/s includes all bytes from the process. CPU is a percentage of one core, RSS is the process peak and wake is time from sending a key to process exit. These measurements exclude the cost of drawing in a client.

| Run | Updates/s | p95 gap | Worst gap | MB/s | CPU | RSS | Wake |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Stars · retained | 35.6 | 50 ms | 51 ms | 0.10 | 1% | 18 MiB | 6 ms |
| Stars · dense | 56.4 | 33 ms | 35 ms | 0.21 | 2% | 59 MiB | 4 ms |
| Stars · filtered | 60.0 | 19 ms | 22 ms | 6.92 | 41% | 15 MiB | 3 ms |
| Flight · retained | 57.9 | 26 ms | 31 ms | 8.91 | 31% | 31 MiB | 22 ms |
| Flight · dense | 58.4 | 27 ms | 33 ms | 8.98 | 31% | 78 MiB | 30 ms |
| Flight · filtered, serial | 40.5 | 35 ms | 37 ms | 27.73 | 61% | 18 MiB | 3 ms |
| Flight · filtered, overlapped | 57.6 | 20 ms | 36 ms | 43.31 | 77% | 23 MiB | 18 ms |

The sky runs lasted 4.4 seconds. The flight runs cover the opening 10 seconds, before the closest pass. All targeted 60 ticks/s. After the initial runs, the unpaced filtered path started painting the next frame while writing the current one. The last row measures that change. There is one painter and one terminal writer, with at most one job in progress.

### A slower reader

The reader drained about 16 megabits/s. The saver targeted 24 ticks/s with `mbps=8` for seven seconds. This models backpressure on a local pipe. Real network latency, Rex forwarding and client presentation can change the result.

| Run | Updates/s | p95 gap | Worst gap | MB/s | CPU | RSS | Wake |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Dense · whole images | 13.6 | 300 ms | 553 ms | 0.95 | 8% | 73 MiB | 8 ms |
| Dense · row edits | 24.0 | 48 ms | 60 ms | 0.68 | 9% | 108 MiB | 23 ms |
| Filtered · whole images | 1.8 | 882 ms | 882 ms | 0.98 | 7% | 17 MiB | 8 ms |

The row-edit run followed the whole-image runs. Both dense runs took about 306 ms to show the first sky. With edits the saver sent 138 bands. It could move the visible crops between bands while a replacement filled in off screen. The spiral still had to wait for fresh pixels to turn. Use `mode=dense fps=24 mbps=8` as a starting point on a limited connection. The newer `format=png` setting applies to complete images. When the saver splits a large replacement it still sends a zlib base and zlib row edits.

With pacing on, the retained modes check for a separate acknowledgement of a [Kitty frame edit](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-animation-frame-data). If supported, they split large replacements into independent row edits. The first sky always arrives whole. Without a reply all images arrive whole. Pacing delays the next transfer based on bytes already sent. It allows a burst of one transfer and excludes placement commands. Resize or wake can [cancel an upload](https://sw.kovidgoyal.net/kitty/graphics-protocol/#deleting-images) between protocol chunks. A blocked system write must return first.

## Check the output

To measure only painting, use the [fixed camera profile](rendering-decisions.md#two-shortcuts-we-left-out). For per-tick CPU and elapsed times, see the [Rex profile and trace instructions](rex-profile.md#collect-another-trace).

For the focused terminal checks, run `sh tests/run.sh --rust` after building the release binary on macOS or Linux. Run the workspace tests separately with `cargo test --locked --release --workspace --manifest-path rust/Cargo.toml`. The default shell suite does not build Rust.

For shared memory, the PTY reader opens the images, checks sizes and permissions, then removes their names. The following checks cover success, a late reader, a pause after the first image, refusal, a false positive, a timeout and dismissal with a reader that has stopped. They use CPython's POSIX shared memory module. The `auto` cases also check the exact probe order, reported format and actual image payload.

For `wake` and `hangup`, the test must dismiss the saver before the 750 ms timeout on the first shared image. The harness starts its timer before a 200 ms launch delay. A 1.45 s wake check reached the timeout and produced no exit statistics. The 0.93 s check below reached the dismissal path. Use `stall` to test the timeout itself.

```fish
set trial python3 tests/terminal.py --rust --pane 128x36x8x16
set automatic mode=filtered scene=pass format=auto scale=0.375
$trial --expect-timer --stats --check-motion $automatic seconds=1.1
$trial --expect-timer --stats --resize 96x27 mode=filtered format=png seconds=1.15
$trial --seconds 2 --stats --check-motion $automatic
$trial --seconds 2 --stats --shm-reader false-ok $automatic
$trial --seconds 2 --stats --shm-reader reject --no-png $automatic
$trial --seconds 2 --stats $automatic mbps=8
$trial --seconds 2 --stats $automatic trust=1
for transfer in shm shm-zlib shm-png8
    set shared mode=filtered format=$transfer scale=0.375
    $trial --seconds 2 --check-trace --check-motion $shared
    $trial --seconds 2 --shm-reader delay --resize 96x27 --check-motion $shared
    $trial --seconds 4 --shm-reader pause $shared
    for behavior in reject false-ok stall
        $trial --seconds 2 --shm-reader $behavior $shared
    end
    for behavior in wake hangup
        $trial --seconds 0.93 --click --shm-reader $behavior $shared
    end
end
```

On Unix, the Rust saver handles HUP, INT and TERM in every format. The saver ends at its next tick, as it does for a key. If no tick comes within 1.5 seconds, because the terminal is gone or has stopped reading, a separate thread removes any shared image and ends the process. A blocked output stream can prevent terminal restoration in this fallback. For the legacy LuaJIT saver, use a key or click. External TERM and HUP can leave that terminal in raw mode.

```fish
for signal in HUP INT TERM
    $trial --seconds 1.5 --signal $signal mode=filtered format=png8 scale=0.375
    $trial --seconds 1.5 --signal $signal $automatic
    $trial --seconds 1.5 --signal $signal mode=dense
end
```

After building, run these checks from the repository root on macOS or Linux. The [test terminal](../tests/terminal.py) retains the stream in memory and validates the images, crops, edits and cleanup.

```fish
python3 tests/terminal.py --rust --stats --check-motion --seconds 2 --pane 128x36x8x16
python3 tests/terminal.py --rust --check-motion --click --seconds 2 --pane 128x36x8x16 mode=filtered format=png
python3 tests/terminal.py --rust --stats --check-motion --seconds 2 --pane 128x36x8x16 mode=hybrid format=png
python3 tests/terminal.py --rust --no-png mode=filtered format=png
python3 tests/terminal.py --rust --check-motion --stats --frame-edits --seconds 3 --pane 320x80x8x18 --read-mbps 16 mode=dense fps=24 mbps=8
python3 tests/terminal.py --rust --no-graphics
```

For longer comparisons, `--timing-only` counts bytes and update boundaries, then checks the number of batches against the program's counters. It discards the image data. The original measurements used a separate reader with this approach. The commands below exercise the current paths, including the overlap and row-edit changes. Omit `--frame-edits` from the last command to simulate a terminal that only accepts whole images.

```fish
set reader python3 tests/terminal.py --rust --timing-only --pane 320x80x8x18
for mode in retained dense filtered
    $reader --seconds 4.4 scene=stars mode=$mode
    $reader --seconds 10 scene=flight mode=$mode
end
$reader --seconds 7 --frame-edits --read-mbps 16 mode=dense fps=24 mbps=8
```

On an isolated Rex 1.1.0-snapshot.3518 server with screensaver.rex `333dc45`, the three original modes and later the PNG Filtered and Hybrid paths opened a focused floating pane, entered the alternate screen, accepted a resize and returned focus on a key. The idle watcher was off, LuaJIT was absent from the path and Rex Lua reported no FFI. Dusk passed the same lifecycle check. A separate Kitty 0.45.0 run checked graphics negotiation and key dismissal. The [Mac viewer comparison](rex-profile.md#same-pane-both-orders) used a directly launched command in a temporary pane. Remote viewer cost remains unmeasured.

### Read the exit summary

Use `--stats` for a whole run of any length. It prints one line after restoring the terminal. A batch is a synchronized update that Hubble finished flushing. Rex can still buffer it or skip displaying it.

For the timing of **each** long update, collect a [short trace](rex-profile.md#split-a-sender-gap) and split each interval at the wake of the tick that ended it. Use `--stats` when you only need the worst gap or expect a longer flight.

If `worker_misses` is nonzero, the [trace can show when encoding finished](rex-profile.md#when-did-encoding-finish-relative-to-the-missed-tick) relative to an empty check. A frame that finishes a fraction of a millisecond late can still wait a full tick. This diagnoses the sender. A viewer can also stall downstream.

| Question | Fields to read |
| --- | --- |
| How much time went into startup? | `first_batch_ms` and `elapsed_ms` start just before terminal setup and probes. The first stops at the first completed batch. The second includes dismissal and cleanup. `first_batch_tick` starts at 1. Both first-batch fields are zero if no update completed. |
| Did the comparison finish at the same size? | `pane_px` is the initial pixel size. `resizes` counts observed changes in cells or pixels, including during uploads. The OS can merge notifications. `limit_reached=1` means the requested `seconds` ended the flight. An ordinary dismissal or an unlimited flight reports zero. |
| Did we send on every tick after startup? | For a run with at least one batch, subtract `first_batch_tick - 1` from `ticks - batches`. If the difference is zero, every observed tick from the first batch onward produced an update. The clock can skip expired deadlines before counting a tick. |
| How regular were the updates? | `sender_hz` divides `batches - 1` by the seconds from first to last batch. `sender_max_ms` is the longest gap between them. `sender_gt25` counts gaps strictly over 25 ms. These fields are zero with fewer than two batches. A 33 ms gap is normal at 30 Hz. |
| How many gaps exceeded the requested cadence? | `target_fps` is the requested rate. `sender_late` counts intervals longer than 1.5 requested periods, strictly over 25 ms at 60 Hz or 50 ms at 30 Hz. This includes intentional delays from pacing or adaptation. It measures time between completed updates. |
| Was the picture new? | Filtered mode also reports `fresh_hz`, `fresh_max_ms` and `fresh_gt25` between placements of new composites. Repositioning the same image after a resize counts only toward the sender rate. `fresh_resize_gt25` counts long fresh intervals containing one or more observed size changes. A freshly rendered image may have identical pixels. |
| Did a resize coincide with a hold? | `fresh_late` applies the same 1.5-period threshold to new composites. `fresh_resize_late` counts the subset that span a resize. `fresh_gap_end_ms` and `fresh_gap_resizes` locate the first longest interval between new images and count the changes within it. Its endpoints can differ from the longest batch interval. |
| What happened during the longest sender gap? | `gap_end_ms` gives its end on the same clock as `first_batch_ms`. `gap_empty_ticks` counts intervening ticks that sent nothing. `gap_expired` counts scheduled slots the clock passed over. `gap_resizes` and `gap_shm_waits` count size changes and ticks spent waiting for shared memory release. These fields describe the first longest interval between batches, including its ending tick. They are zero before two batches complete. |
| Did a transfer delay that update? | `gap_work_ms` measures wall time on the tick that ended the longest sender gap, from tick handling through the placement flush. `gap_write_ms` is the image transfer within that time, zero if none. Subtract work from `sender_max_ms` to find how much of the interval passed before that tick, including normal pacing and any intervening ticks. The painter can run in parallel. |
| Did the sender immediately catch up? | `gap_next_ms` gives the interval from the end of that gap to the very next completed batch, even if it only changed a placement. It reads `none` if there is no following batch. At 30 Hz compare it with 33.33 ms. These three fields follow `sender_max_ms` even if the longest gap between fresh images happened elsewhere. |
| Was the reader slow or did the clock skip ahead? | `shm_waits` counts ticks where the previous shared image had yet to be released. `expired_ticks` counts scheduled slots missed through the last tick processed, even before the first image. `skipped_ticks` counts ticks deliberately skipped by the adaptive controller. The three totals cover the run, including waits after the final send. |
| How much CPU did Hubble use? | On macOS and Linux, `saver_cpu_pct` measures process CPU over `elapsed_ms`, with 100% equal to one core. It includes background texture preparation in the field. Measure Rex and the viewer separately. |
| Can I follow the same course again? | `seed` reports the actual unsigned seed, including the one chosen at startup for `scene=field seed=0`. Pass the reported value back with the same settings and build. |
| Which layers got fresh pixels? | `skies` and `spirals` count freshly placed views of each layer. A moving crop increments neither counter. A composite counts for both unless the scene is stars only. |
| What did Hubble send? | `uploads` counts completed base uploads and `edits` counts row edits. `upload_bytes` counts the image commands including inline data. `shared_bytes` counts the local payload after any compression. `format` gives the selected transfer. A key can [dismiss the saver after an upload but before placement](rex-app-profile.md#how-to-repeat-the-profile). |
| How long did the work take? | `paint_ms`, `encode_ms` and `write_ms` are elapsed totals that can overlap. `max_write_ms` measures the longest single transfer. Transfers include input checks and flushing. They exclude deliberate pacing and [waiting for a shared image to be released](rendering-decisions.md#should-a-remote-viewer-trigger-a-lower-rate). |
| How long did an uploaded image wait for placement? | `place_wait_ms` sums actual elapsed time in the optional [PNG8 wait](rust-field.md#timing-png8-placements), including late wake-ups and interrupted waits. A wait is part of `gap_work_ms` on that tick and excluded from `write_ms`. A timer can skip the last upload if its earliest placement would reach the limit. It cannot interrupt a blocking write. |
| Did the GPU paint? | Only with `gpu=1`, a [trial](gpu-trial.md#what-the-trial-is). `gpu_frames` counts composites painted on the GPU. `gpu_ready_ms` runs from the painter's start until its device could paint. `gpu_wait_ms` is the total time the painter waited for the GPU. `gpu_loads` and `gpu_load_ms` cover textures made inside a frame. `gpu_failed` is 1 with no usable device and 2 after a device failed. |

See [the iPhone field run](rex-profile.md#an-iphone-viewing-the-full-field) for a case where the batch and image counts differ. These counters describe work on the sender. The clock discovers expired slots on the next tick, so a write that blocks across several deadlines can affect the next interval's count. Observing a resize or a wait within an interval cannot establish why the viewer paused. For a closer look at individual ticks, [collect a trace](rex-profile.md#collect-another-trace). Its clock starts after the probes and it keeps only the first 3,600 ticks.


## Shutdown and recovery checks at 64f0f16

The Mac release workspace tests passed (105 passed, 22 ignored). Six PTY cases covered INT, TERM, HUP, first-image timeout, hangup while holding an image and a delayed second release. In a separate 12-second probe we withheld the second full image indefinitely. The next name arrived after 10.033 seconds and the previous name was already gone. A broken stderr pipe during argument or terminal errors gave exit codes 2 and 1 respectively.

A two-second 640 × 384 Mac Rex field run sent 118 shared images. The Mac run preceded the final change to diagnostics on broken streams. The native Windows ARM64 build ran in a 640 × 384 Rex pane with `scene=field fps=30 trust=1 seconds=2 --stats`. It sent five zlib images in 2.37 seconds and spent 1.87 seconds writing, with a longest write of 481 ms. Two other idle savers had started on that host. These are launch checks on different hosts, formats and loads. Neither measures display cadence or isolates the cause of slow writes.
