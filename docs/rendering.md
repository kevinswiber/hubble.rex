# What to change on a slow connection

These measurements cover the LuaJIT saver with its built-in and optional Rust encoders. The [standalone Rust field](rust-field.md#rate-and-transfer) sends a complete image on each update, so reducing `fps` has a larger effect there.

Try `scale=0.5` alone first. It preserves the 60 fps target and the usual zoom steps. If traffic still matters more than smooth fades, try `fps=24 scale=0.5 detail=0 mbps=8`. Both work with the LuaJIT encoder.

## Why a frame limit isn't enough

Moving six sheets usually takes a few hundred bytes. Replacing just one took up to 4.18 MB in the measurements below. At 16 megabits per second, that much data would take over two seconds to transfer without further compression. Reducing frame rate does little about that cost.

- **Movement.** `fps` sets the target for changing the visible rectangles. The clock keeps going during stalls. Missed ticks are skipped, and a crop or star that rounds to the same placement is left alone. New images and resizes invalidate the remembered placement. Input gets a chance between slices of drawing even at 1 fps.
- **Pixels.** `scale` changes how many samples Hubble paints. The terminal still gets the full crop grid, including the normal adjustment for a galaxy going past at high speed. `detail` sets the size of the pictures for big galaxies and how large the foreground sheet can be. The foreground stars keep their own resolution.
- **Replacements.** With `mbps` set, the writer starts at most one transfer per frame, picking the earliest due unsent sheet. At 8 Mbps, it waits at least 80 ms after starting an 80,000-byte transfer before starting the next one. Time spent writing counts. Idle time never earns credit. Old images keep moving while new ones wait. When a galaxy changes sheets, both replacements have to be complete before either goes on screen.

### How half scale affects motion

Kitty takes whole source pixels for a crop. Sending a 952-pixel-wide near sheet across a 2560-pixel pane makes a one-pixel step move an edge by about 2.7 display pixels. At low speeds the crop can stay put for several frames and then jump. The saver can send 60 synchronized batches a second throughout.

Hubble now paints that sheet on 952 × 535 samples and repeats each in a 2 × 2 block before encoding. The terminal gets a 1904 × 1070 image, so it can take exactly the same steps as at full scale. This costs more memory and more compressed bytes than uploading the small raster directly. Repetition can look blocky up close. Hubble fades out dithering by half scale to avoid an enlarged pattern that changes on redraw. The Lua packer uses zlib level 3 below full scale and level 1 otherwise. The Rust packer uses libdeflate level 1 throughout.

[The motion test](../tests/render_spec.lua) uses a fixed clock, seed 3 and a 2560 × 1440 pane. It compares the entire sequence of crop rectangles at half and full scale through one normal zoom interval per sheet. These are counts of ticks with an unchanged crop at 60 fps. The earlier version is `58a2182`.

| Sheet | Ticks | Earlier half scale | Revised half scale | Full scale |
| --- | ---: | ---: | ---: | ---: |
| Deep | 214 | 145 | 88 | 88 |
| Middle | 90 | 35 | 2 | 2 |
| Near | 44 | 4 | 0 | 0 |

The same check at 24 fps found 26 holds on the deep sheet over 85 ticks before the change and zero afterward. It checks the geometry of an individual sheet between replacements. Painting, network delay and client frame scheduling can still affect what a viewer sees.

### Keeping the old sheet moving during an upload

The [Kitty protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/#remote-client) splits an inline image into chunks of up to 4096 base64 characters. Other graphics commands have to wait until that transfer is finished. When pacing is enabled, Hubble asks separately whether the terminal can store a one-pixel image and [edit its first frame](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-animation-frame-data). Without a positive reply, including with `trust=1`, it sends whole images. The same fallback applies without compression or with an older Rust encoder.

On a terminal that supports edits, the target is one frame's worth of bytes at the selected rate, with a 32 KiB floor to avoid too many tiny edits. When a compressed replacement costs more than twice that, Hubble uploads a blank, unplaced image, then overwrites it in bands of rows. Each band is a separate transfer. The size adapts to the encoded bytes, so the bright center of a galaxy can use fewer rows per band than the dark edges. The saver can move the old image and respond to input between transfers. It swaps in the replacement only after the final band.

The budget counts encoded upload bytes, including escape sequences and blank bases. It excludes the initial field, star atlas and placement commands. Allow one transfer beyond the time budget. A blank base or a single row can exceed the band target. Changing the aspect ratio by more than 4% starts a fresh field. If turns or fades jump, raise `mbps` or leave it out. For a very slow link, use the character saver.

## Measurements

Local diagnostics on 20 December 2026, Apple M4 Max, macOS 27.2.1, LuaJIT 2.1.1795877850. Each row is a separate 60-second run at 2560×1440 with `seed=3`. The original is [135144e](https://github.com/kevinswiber/hubble.rex/commit/135144e58d07d95daf7df3ed082b97ae9bd9e766) with the same test reader. The [earlier baseline](performance.md) has three more original runs. CPU is a share of one core across the saver process, including any worker. Memory is peak RSS in MiB. MB/s counts **all bytes read from the pseudo-terminal**. FPS counts synchronized output batches, including ticks that leave placements unchanged.

The revised runs below used the LuaJIT packer. Image counts include the atlas and each base once. An edit counts toward bytes and transfer size.

| Settings | FPS | Placements | Images | MB/s | Largest transfer | CPU | MiB | Longest gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Only `scale=0.5` | 60.0 | 22,484 | 1,387 | 3.16 | 1.374 MB | 54% | 278 | 23 ms |
| 24 fps, half scale, detail 0, 8 Mbps with edits | 24.0 | 9,723 | 325 | 0.64 | 0.082 MB | 32% | 196 | 80 ms |

The paced run used 955 edits and placed 122 images assembled from bands. It sent 38 MB in a minute. A lower replacement rate means larger steps in rotation and fading. One interval took 80 ms, so the target frame rate is an average.

### Earlier measurements

These runs predate full-size crops at reduced scale and banded transfers. The candidate here is `58a2182`. The two half-scale rows show the cost of the earlier, visibly coarser motion.

| Settings | FPS | Placements | Images | MB/s | Largest replacement | CPU | MiB | Longest gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original | 59.7 | 30,216 | 1,392 | 7.93 | 4.17 MB | 67% | 317 | 36 ms |
| New defaults | 59.2 | 20,834 | 1,415 | 8.06 | 4.17 MB | 90% | 285 | 51 ms |
| New defaults, repeat | 59.5 | 21,340 | 1,302 | 7.69 | 3.86 MB | 61% | 377 | 49 ms |
| Only `fps=24` | 24.0 | 10,415 | 1,301 | 7.57 | 4.18 MB | 70% | 307 | 71 ms |
| 24 fps, half scale, detail 0 | 24.0 | 9,654 | 1,177 | 1.73 | 0.67 MB | 34% | 182 | 59 ms |
| Same with `mbps=8` | 24.0 | 9,800 | 581 | 0.74 | 0.62 MB | 41% | 182 | 46 ms |
| Rust encoder, full size | 59.2 | 21,678 | 1,341 | 6.78 | 3.67 MB | 60% | 346 | 177 ms |
| Rust encoder, repeat | 59.6 | 21,487 | 1,332 | 6.59 | 3.29 MB | 58% | 339 | 64 ms |

The first default run sent 31% fewer placements than the original but consumed more CPU. I repeated the Rust and default runs in reverse order. The default CPU figure dropped from 90% to 61%, while the Rust runs used 60% and 58%. The longest gap with Rust was 177 ms once and 64 ms on repeat. These runs support keeping the encoder optional. They do not establish a default CPU improvement or consistently smoother animation.

Reducing FPS alone still left nearly all the upload traffic. Half scale and lower detail together saved much more. With pacing too, the saver wrote 44 MB in a minute instead of 475 MB, about 91% less. For that comparison the loss of sharpness and fewer fade steps are intentional. Pacing trades freshness for traffic and can leave more time for painting. It is a poor way to set a CPU limit.

Even with the same seed, a real-time run can consume random numbers in a different order as background painting and drawing interleave. A separate fixed-step check sampled nonempty near and pass sheets every 150 ms of simulated time from 0 through 18 seconds after painting the initial pictures. Both Lua versions produced 173 images totaling 116,925,779 encoded bytes and the same running pixel CRC32 (`b7124639`). Drawing and packing took 4.78 and 4.01 CPU seconds respectively, while painting took 7.78 and 9.58 seconds. The picture painters themselves did not change. This small check cannot explain the full real-time CPU difference.

### A slow reader

Each 20-second trial used `--read-mbps 16`, which delays reads from the pseudo-terminal. No Rex client, SSH, congestion control or network participated. All paced rows use `fps=24 scale=0.5 detail=0 mbps=8`.

| Settings | Output FPS | MB/s | Largest transfer | Longest gap |
| --- | ---: | ---: | ---: | ---: |
| Earlier defaults | 26.5 | 1.50 | 2.66 MB | 1,336 ms |
| Earlier paced, smaller crops | 21.1 | 0.66 | 0.41 MB | 207 ms |
| Revised paced, terminal ignores edits | 19.9 | 0.80 | 0.530 MB | 292 ms |
| Revised paced, terminal accepts edits | 24.0 | 0.62 | 0.083 MB | 53 ms |

With the revised crops, the whole-image run had 41 gaps longer than 62.5 ms. The banded run had none. It used 47% of a core versus 35% for whole images and placed fewer replacements. These trials used the same band sizing and pacing as the one-minute measurements. The final version separates the two probe replies and also discards pending images on coroutine failure. The worst observed gap in one trial is no guarantee of latency.

## Where Rust helps

The [standalone flight study](rendering-decisions.md) follows one spiral through the close pass. It compares fractional sampling, retained layers and PNG, with a repeatable benchmark and the measurements behind each decision.

[The Rust crate](../rust/) contains the producer side of Kitty graphics. It uploads packed RGB or RGBA in chunks, places a crop and deletes an image. Dusk uses it directly. The optional LuaJIT bridge takes over compression, base64 and chunk framing for Hubble. The flight, painters, scheduling and terminal stay in LuaJIT. Hubble has a single writer, with one encoding job at a time. No unbounded queue of old frames accumulates.

[The same-input comparison](../tests/encode.lua) timed the two packers on the same 53 near and pass rasters in one process, alternating which went first. It includes crossing the LuaJIT boundary, waiting for the worker and copying the result back. It excludes painting, terminal writes and display.

| Encoder | Time to pack | Encoded bytes |
| --- | ---: | ---: |
| LuaJIT and system zlib, level 1 | 858 ms | 36.09 MB |
| Rust and libdeflate, level 1 | 449 ms | 31.66 MB |

The Rust encoder took about 48% less time and produced 12% fewer bytes in this test. An earlier development build took 1,067 and 562 ms respectively with the same encoded sizes. This comparison changes the compression library as well as the language. The bridge also needs extra buffers, a C compiler at build time and a native binary for each platform. Keep it optional. The [full Rust port](rust-field.md#what-the-port-costs) has its own painters and transfer strategy. Its costs need a separate comparison.

## What terminal-browser contributed

[The pixel-kitty presenter](https://github.com/zenbu-labs/terminal-browser/blob/e1bb06fd2d8a52552b58f87226a2dc62b5dbf437/pixel/engine/crates/pixel-kitty/src/present/mod.rs#L325-L345) checks for frame edits when animation is requested. Its [animation path](https://github.com/zenbu-labs/terminal-browser/blob/e1bb06fd2d8a52552b58f87226a2dc62b5dbf437/pixel/engine/crates/pixel-kitty/src/present/animation.rs#L37-L82) updates damaged rectangles. Hubble borrows the probe and overwrite technique. A zoom can change almost every pixel on a sheet, so Hubble uses edits to make time for movement between transfers. The old image stays untouched until the new one is ready.

The browser also [accounts separately for terminal output and image data](https://github.com/zenbu-labs/terminal-browser/blob/e1bb06fd2d8a52552b58f87226a2dc62b5dbf437/pixel/engine/crates/pixel-core/src/engine/frame.rs#L54-L63). Hubble's `mbps` controls just the replacement stream into the terminal. A one-pixel test on a disposable local Rex 1.1.0-snapshot.3518 server accepted shared memory and inline uploads and rejected raw RGBA file transfer with a request for PNG. Shared memory would need its own lifetime management and a measure of the cost beyond that local handoff.

The same Rex build acknowledged compressed, multi-chunk RGB and RGBA edits and subsequent crop placements. With Hubble and the Rust library, a local PTY relay recorded both probe replies, 17 row edits, 97 synchronized batches and a clean exit on a key. No display client was attached.

## How Rex and Zellij fit

Hubble is a producer. [Zellij #5428](https://github.com/zellij-org/zellij/pull/5428) taught the multiplexer to receive Kitty images and send them on. Its [original placement cache](https://github.com/zellij-org/zellij/blob/0e6e4404027a187f1399a43bf91bdbd13d9636e1/zellij-server/src/output/mod.rs#L544-L615) skips unchanged geometry for the same image. Hubble now does that at the source. [Outbound zlib](https://github.com/zellij-org/zellij/pull/5608) came later in Zellij. Hubble already used it.

A small crop command can turn into a big transfer farther along. Zellij at `ffc52e2` [builds a scaled variant for a source rectangle](https://github.com/zellij-org/zellij/blob/ffc52e2e4ddb7896b264f5b4b91566d6d7e6fbd9/zellij-server/src/panes/kitty_graphics/grid_state.rs#L307-L389) and [caches transmissions by variant](https://github.com/zellij-org/zellij/blob/ffc52e2e4ddb7896b264f5b4b91566d6d7e6fbd9/zellij-server/src/output/mod.rs#L1295-L1359). Changing a crop can therefore require a new raster on that path. Zellij also [coalesces redraw requests](https://github.com/zellij-org/zellij/blob/ffc52e2e4ddb7896b264f5b4b91566d6d7e6fbd9/zellij-server/src/background_jobs.rs#L189-L239) and [paces structured client frames](https://github.com/zellij-org/zellij/blob/ffc52e2e4ddb7896b264f5b4b91566d6d7e6fbd9/zellij-server/src/screen.rs#L3735-L3862). None of that establishes what Rex sends.

[Rex for Windows preview.53](https://www.superlogical.com/rex/changelog#windows-0.1.1-preview.53) added a client Max FPS setting under Settings → Interface → Rendering. A client drawing less often can still receive a busy stream. Rex also documents [compression over SSH](https://www.superlogical.com/rex/changelog#mac-0.1.0-preview.35). I found no documented way for this terminal program to read a viewer's actual presentation rate. Kitty's [image and placement responses](https://sw.kovidgoyal.net/kitty/graphics-protocol/#suppressing-responses-from-the-terminal) do not give it a display clock, and Hubble suppresses responses with `q=2`. The controls here apply to the whole pane. Actual network bytes, terminal decode cost and visible FPS need measurements with a connected client.

The existing [command interface](https://github.com/kevinswiber/screensaver.rex#any-terminal-program) is enough for Rust. On a temporary local Rex 1.1.0-snapshot.3518 server with screensaver.rex `333dc45` and its watcher off, Hubble with the Rust library and Dusk each opened a floating pane, entered the alternate screen, exited on a key and returned focus. This checked manual launch and dismissal. No app was attached. Remote idle selection [prefers Lua savers](https://github.com/kevinswiber/screensaver.rex#sessions-on-other-hosts) because a command needs to exist where it runs.

### Keeping the renderer portable

The [Rust encoder](../rust/README.md#use-it-from-another-rust-saver) needs only a writer. Displaying its output requires a terminal that understands Kitty graphics. A separate Cargo project used it to write an upload, placement and deletion to a byte buffer. Dusk also ran in a plain pseudo-terminal with no Rex environment. That checked the output and key handling. It didn't test how another terminal displays the images.

The [standalone Rust flight](rust-flight.md) uses the command interface. Lua passes settings at launch. Rust owns the clock, scene and terminal. [Dusk](../rust/terminal/examples/dusk.rs) shares the clock, input handling and encoder. A future Rex block could send changes to the same running saver without adding Rex messages to the renderer.

The [Rex 1.1 preview](https://www.superlogical.com/rex/changelog?platform=server) offers a terminal UI for block plugins. On the same Rex snapshot, a test block received a resize event and a Lua `rex.block.call` changed its requested rate from 60 to 24. Rex rejected zero against the block's schema. This tested a live setting only. The block didn't render frames.

## Can a saver adjust while it runs?

The Lua saver skips missed ticks and reads `fps`, `scale`, `detail` and `mbps` at launch. The Rust flight can also [halve the Filtered update rate under load](rust-flight.md#adapt-to-a-slow-machine-or-reader). The Rust field can [fade half the distant galaxies first](field-pressure.md). Its optional controller measures local work and reader delays, and can use a byte budget supplied by the user. Automatic changes to resolution and power policy remain proposals.

When [several devices share a pane](rendering-decisions.md#can-one-pane-adapt-to-three-viewers), Rex reports attachments, reconnections and the applied size. None identifies which screen is struggling. Keep a single explicit profile for that pane.

| Signal on the rendering host | First adjustment to try |
| --- | --- |
| Painting or encoding repeatedly runs late | In the Rust field, try `adaptive=crowd`. For a sheet renderer, paint fewer samples on the next replacement. Keep the crop grid and camera clock steady to avoid bringing back [half-scale jitter](#how-half-scale-affects-motion). |
| Writes repeatedly block | Try smaller compressed images or send fewer updates. A slow write alone can't identify a slow network. |
| Inline images repeatedly exceed the configured upload budget | Try reducing background density while keeping the same grid. Keep pacing the actual bytes even when fewer objects are visible. |
| The host switches to battery or enables an energy saver | Offer a lower frame cap and less frequent repaints to reduce wakeups and CPU work. Measure power use before claiming savings. |

Keep adjustment optional. Measure painting, encoding and blocked writes separately, excluding deliberate waits. Step down after sustained pressure and recover more slowly, within the user's limits. Plugging back in should lift only the battery cap. A slow writer may still need pacing. A remote viewer's battery state and actual display rate would require feedback from that viewer.

On macOS, read the source at startup and again on an [IOKit notification](https://developer.apple.com/documentation/iokit/1523868-iopsnotificationcreaterunloopsou). A local probe read the current source with `IOPSGetProvidingPowerSourceType`. Switching power sources was untested. [Low Power Mode](https://developer.apple.com/documentation/xcode/responding-to-power-notifications) is a separate signal. Windows exposes [AC and battery saver status](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-system_power_status). Linux hosts with UPower expose [`OnBattery`](https://upower.freedesktop.org/docs/UPower.html). If a signal is unavailable, leave the user's settings alone.

## Repeat the measurements

For crop counts, run `luajit tests/render_spec.lua --stats`. To include the earlier version on this branch, pass the path to its script.

```fish
set earlier (mktemp -d)
git show 58a2182:hubble-hd.lua > "$earlier/hubble-hd.lua"
luajit tests/render_spec.lua --stats "$earlier/hubble-hd.lua"
```

On macOS, [build the library](../rust/README.md#use-the-optional-luajit-bridge), then run these commands from the repository root.

```fish
set encoder "$PWD/rust/target/release/librex_saver.dylib"
set bench --pane 320x80x8x18 --stats --check-motion
set small fps=24 scale=0.5 detail=0
python3 tests/terminal.py $bench --seconds 60 seed=3
python3 tests/terminal.py $bench --seconds 60 seed=3 fps=24
python3 tests/terminal.py $bench --seconds 60 seed=3 scale=0.5
python3 tests/terminal.py $bench --seconds 60 seed=3 $small
python3 tests/terminal.py $bench --seconds 60 --frame-edits seed=3 $small mbps=8
python3 tests/terminal.py $bench --seconds 60 seed=3 encoder="$encoder"
python3 tests/terminal.py $bench --seconds 20 --read-mbps 16 seed=3
python3 tests/terminal.py $bench --seconds 20 --read-mbps 16 seed=3 $small mbps=8
python3 tests/terminal.py $bench --seconds 20 --read-mbps 16 --frame-edits seed=3 $small mbps=8
luajit tests/encode.lua "$encoder"
```

For the original, copy the current reader alongside the old script in a temporary directory. The harness keeps the terminal stream in memory for the protocol checks, so run one at a time.

```fish
set original (mktemp -d)
mkdir "$original/tests"
git show 135144e:hubble-hd.lua > "$original/hubble-hd.lua"
cp tests/terminal.py "$original/tests/"
python3 "$original/tests/terminal.py" $bench --seconds 60 seed=3
```
