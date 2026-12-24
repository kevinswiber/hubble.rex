# Hubble HD in Rust

Run `scene=field` for the endless screensaver. It draws all [17 kinds of galaxy](galaxies.md) along a changing course. Galaxies approach in groups, rotate, flare and thin out as the view enters their stars and gas. The camera keeps moving through the next group.

![A bright irregular galaxy fills the upper center of a deep field. A spiral approaches below it.](rust-field.png)

*Seed 3 at 23.5 seconds, detail 2. These are the original 759 × 444 RGB samples from the fixed-time renderer.*

## Run it

If you have a [native ZIP](install.md), it includes the program and matching Lua files. To build from a checkout, use Rust, Cargo and a C compiler. The commands here use a Mac. For [Windows](windows.md), use the `.exe` and add `trust=1` in a known compatible terminal. Press a key or click after the first half second to dismiss.

```fish
cargo build --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd
set hd "$PWD/rust/target/release/hubble-hd"
$hd scene=field seed=3 --stats
$hd scene=field
$hd scene=field only=pair,ring group=1
```

The field starts at **Filtered, 0.375 scale, 60 Hz, automatic transfer and detail 2**. This keeps the fractional motion from the preferred preview. Omit the seed for a fresh course. `--stats` prints the chosen seed and [timing counters](rust-flight.md#read-the-exit-summary) on exit. Repeat a positive seed with the same settings and build to follow the same course. Load can affect when a detailed image becomes available.

With no arguments the binary still runs the original Dense single-spiral study. Use the [controlled flights](rust-flight.md) to isolate one effect or reproduce an earlier result. `scene=pass` repeats the fixed fly-through every 24 seconds.

## In Rex

Use the [Hubble module](../README.md#as-a-rex-screensaver) from the same checkout as the binary. Set `rust` to an absolute executable path on the host running the command. Register the savers once. If you already have a screensaver configuration, call `hubble.setup` before building its `savers` table and keep your existing options.

```lua
local hubble = require("hubble").setup({
  rust = "/absolute/path/to/hubble.rex/rust/target/release/hubble-hd",
  settings = { detail = 2, pass_far = 0.6, novae = 10 },
})
require("screensaver").setup({
  saver = hubble.name(),
  savers = hubble.savers(),
})
```

The Lua module registers `hubble-hd` as an argument list starting with the executable and `scene=field`. Other settings follow in sorted order. The Rust executable owns the clock, input, painting, Kitty commands and cleanup. It runs without LuaJIT, `hubble-hd.lua`, FFI or a separate encoder library. The character saver remains available as `hubble`.

`rust` takes precedence over `luajit`, even when `luajit = false`. The module checks for an absolute, readable, nonempty file and validates settings before the pane opens. Run the binary by hand to confirm execute permission and platform compatibility. To keep LuaJIT and Rust in the menu together, use [a second command entry](rust-flight.md#in-rex).

On macOS and Linux the command can probe for graphics and try local shared memory. Windows requires `settings = { trust = 1 }` in a known compatible terminal, or `trust=1` on the command line. That skips probing and `auto` uses zlib. On [Windows ARM64](windows.md) start with `settings = { trust = 1, fps = 30 }`.

### Use a local build with Clutch

[Build Hubble](#run-it) first. Keep the checkout somewhere permanent. Clutch loads the Lua module, and the Rust executable runs separately on that same host. The example selects `hubble-hd.exe` and adds `fps=30 trust=1` on Windows. Use it only in a compatible terminal.

1. Use the [screensaver.rex spec](../README.md#with-clutchrex) that depends on `kevinswiber/hubble.rex` and calls `hubble.savers(opts.savers)`. Keep your other savers and idle settings. Use `hubble.name()` wherever you want Hubble in the rotation.
2. Add [`examples/clutch/hubble.lua`](../examples/clutch/hubble.lua) as `plugins/hubble.lua` beside that spec. If you already have a Hubble spec, merge the fields into it. Set `checkout` to the absolute path of the repository you built. The example sets both `dir` and `opts.rust` from that path. This lets you test a branch even when the plugin manager would otherwise load an older module.
3. Run `rex config check`. Resolve any errors before `rex config reload`. Check **Plugins: Status** for both plugins. In **List Screensavers**, the `hubble-hd` command should begin with your binary followed by `scene=field`. To inspect just that entry from the CLI with `jq`, use the command below.

```fish
rex do screensaver_status --json | jq '.options.savers["hubble-hd"].command'
```

**Why the two setup calls?** Clutch can log a plugin error and continue. The first call disables LuaJIT discovery. The second installs the Rust command only after validating the options. If it fails, the [screensaver spec](../README.md#with-clutchrex) picks `hubble`, the character saver, and the error stays visible in Clutch. With the ordinary defaults, a failed setup can leave `hubble-hd` pointing to LuaJIT. This fallback covers configuration errors. A binary that passes validation but fails at launch still needs to be repaired or replaced.

| Symptom | What to check |
| --- | --- |
| `rust is not an option` | The Lua module predates the Rust launcher. Check that `dir` points to the checkout you built. |
| `rust` needs a readable executable | Check the absolute path and rebuild if the binary is missing or empty. |
| The command starts with `luajit` or the query prints `null` | Inspect **Plugins: Status** before retrying. A successful config check alone doesn't identify the active renderer. |

### Update or switch back

- **Update.** The launcher runs the file at `rust`. Updating the Lua plugin alone leaves the binary as it was. Keep a copy of the working binary and settings, then [rebuild](#run-it) from the matching checkout. Try `scene=field` by hand. If the checkout is temporary, copy the executable somewhere permanent and use that absolute path in your setup and any extra menu entries.
- **Restore an earlier Rust build.** Restore its binary and matching settings. Reload your Rex configuration if you changed the path, settings or menu. A running saver picks up the new command the next time it starts.
- **Return to LuaJIT or the character saver.** Restore the previous setup table before registering the savers. With Clutch, restore your previous Hubble spec, including its `dir`, `config` and `opts` fields. LuaJIT rejects Rust-only keys such as `palette` and `format`. Calling `hubble.setup()` with no options clears the settings and restores automatic LuaJIT discovery. Use `hubble.setup({ luajit = false })` to keep just the character saver. Remove any extra Rust menu entries and reload the configuration.

## Settings

The [LuaJIT settings](luajit.md#settings) describe the same visual controls. The field uses its own random sequence, population schedule, exposure and texture sizes. A LuaJIT seed will produce a different sky. The Rust binary already contains the encoder, so it rejects the LuaJIT `encoder` option.

| Controls | Defaults | Effect in the Rust field |
| --- | --- | --- |
| `only` | All kinds | A comma-separated list, or a Lua list in `settings`. `spiral` selects the seven spiral styles. Naming a style limits that family to the named styles. Small background galaxies keep their variety. |
| `seed` | `0` | Zero chooses a fresh course. A positive 64-bit unsigned integer repeats it. Use a decimal string in Lua to preserve every digit of large seeds. |
| `speed`, `space`, `group` | `1`, `1`, `3` | Camera speed from 0.05 to 4, approach interval multiplier from 0.05 to 10⁶, and one to twelve large galaxies per group. |
| `pass_near`, `pass_far` | `0.5`, `0.6` | Offset of the first galaxy from the camera heading at entry, measured in its radii. Range 0 to 1,000. The upper bound is raised to at least the lower one. |
| `wander`, `hold`, `swing` | `0.5`, `30`, `10` | Heading range from 0 to 0.9, average steady and turning intervals from 1 to 10⁶ camera seconds. Set `wander=0` for centered travel. |
| `turn`, `turn_at` | `1`, `0.07` | Angular speed multiplier from 0 to 1,000 and starting radius from 0.001 to 1,000 pane heights. Zero turn stops rotation. |
| `through`, `enter`, `gas` | `1`, `0.42`, `1.8` | Passing star density from 0 to 12, entry radius from 0.2 to 0.8 pane heights and gas density from 0 to 20. `through=0` lets galaxies fade without a passage. |
| `relief`, `detail` | `1`, `2` | Light and shade on dust lanes from 0 to 100. Detail 0, 1 and 2 use 1024, 1280 and 1536 pixels per texture side. |
| `companions`, `novae` | `1`, `10` | Companion multiplier from 0 to 10 and target flares per minute from 0 to 600. An eligible disk must be available. |
| `crowd`, `stars` | `1`, `5` | Density of distant galaxies from 0 to 8 and count of bright foreground stars from 0 to 256. Try `crowd=0.5` for a [sparser sky](field-density.md). |
| `palette` | `standard` | For explicit `format=png8` only. Use `standard` for 256 colors, `compact` for 120 colors with [protected highlights](tablet-focus.md#can-we-spend-fewer-colors-on-the-larger-image), or `gradient` for 252 colors with [extra shades in smooth areas](tablet-focus.md#can-we-reduce-banding). Each palette stays fixed during playback. |
| `adaptive` | `0` | Off. Use `1` to halve the update rate under sustained load. Use `crowd` to [fade half the distant galaxies first](field-pressure.md). In Lua, use `adaptive = "crowd"`. |
| `place_ms` | `0` | Experimental [PNG8 placement timing](#timing-png8-placements). Whole milliseconds after the scheduled tick, at most half a period. Requires `format=png8`, `adaptive=0` and `mbps=0` when enabled. |
| `gpu` | `0` | A trial. `1` [paints on the GPU](gpu-trial.md) once its device is ready and on the CPU until then. [With Rex](gpu-pipeline.md) it used less CPU and power and about 450 MiB more memory at the peak, most of it wired. It needs a build with `--features gpu`. Any other build rejects it. |

Scene-specific numbers are clamped to these ranges. `group` and `stars` round down and `detail` rounds to the nearest level. The shared command controls, including `speed`, `scale` and `fps`, reject out-of-range values. `seconds`, `--stats`, `--trace` and the [`--mark-poses` diagnostic](pose-tracking.md) are for direct commands. The Lua launcher selects the field and its required Filtered mode.

## Automatic battery cap

Use a matching v0.3.0 or newer binary and Lua launcher. Leave this key out when using v0.2.0 or earlier.

```fish
./rust/target/release/hubble-hd scene=field fps=60 battery=1 --stats
```

In Rex, add `battery = 1` to the Rust launcher's `settings` table. With Clutch, use `opts.settings` in the Hubble spec. Omit the key or set it to zero to disable it.

On macOS and Windows, Hubble checks power on the **rendering host** at startup and about every two seconds during playback. Unplugging caps the requested rate at 30 Hz. Reconnecting restores the configured rate. Rates at or below 30 Hz need no checks. An unknown reading keeps the last rate, starting with the configured rate. Other platforms keep the configured rate.

The cap preserves resolution, density, camera speed and the current flight. Adaptive feedback and bandwidth limits can slow delivery further. With `--stats`, `target_fps` is the configured rate, `effective_fps` is the final clock rate and `battery_changes` counts changes after startup. For a mixed-rate trace, inspect the differences in `scheduled_us` and `pose_us` directly. Fixed-rate analysis assumes a single frame grid. See the [power and motion measurements](energy.md).

## Rate and transfer

- **For less memory**, start with `detail=0`. This changes the large textures and the fine structure of their stars. It keeps the frame dimensions and the same camera path.
- **For less work per second**, try `fps=30`. The field sends a whole image per update. `fps` accepts integers from 1 to 60. `adaptive=1` [halves the rate under sustained pressure](rust-flight.md#adapt-to-a-slow-machine-or-reader) and recovers more slowly. It keeps Filtered, scale and detail fixed. The default is off.
- **To preserve motion**, try `adaptive=crowd`. It keeps the foreground stars and close encounters, fades out a stable subset of the background and can still halve the rate. Recovery restores motion before density. With PNG8, fewer galaxies [reduced bytes per frame](field-pressure.md#fewer-stars-or-fewer-galaxies). Keeping the higher rate can still cost more CPU and bytes per second. Raw shared images stay the same size.
- **To save Rex server CPU at the same resolution**, try `format=shm-zlib` or add `format = "shm-zlib"` to the Lua `settings` table. Hubble compresses the full-color pixels. In the [Mac transfer comparison](rex-transfers.md), server CPU fell from 49.0% to 17.2% of a core, Hubble went from 27.3% to 51.2% and combined CPU fell 7.0%. Leave the default if the painter is already struggling.
- **For a smaller image at 60 Hz**, try `scale=0.333`. In [four Mac flights](rex-profile.md#does-a-smaller-frame-help-in-the-full-field), this saved 4.3% across Hubble and Rex overall and 13.9% during a close approach. Keep 0.375 for sharper stars. Scale acts on both dimensions after the grid is limited to about 2.4 million pixels. The field accepts 0.125 to 1 and the study scenes start at 0.25.
- **For a slow connection**, start by measuring [what the client receives](rex-traffic.md#measure-a-remote-flight). `format=auto` probes shared memory, PNG and finally uses zlib. A local Rex server can accept `shm` even with a remote viewer. The server controls the next hop. A positive `mbps` paces inline uploads to the server and disables shared memory. Zero turns pacing off. A positive value below 1 is raised to 1. The largest accepted value is 10⁶.

In either the command or the Lua launcher, use `format=png`, `format=png8`, `format=zlib`, `format=shm` or `format=shm-zlib` to force a transfer. The standalone command also accepts [`format=shm-png8` for experiments](rex-shared-png8.md). All [shared memory options](rust-flight.md#local-shared-memory-experiment) require local access to the same memory objects, `trust=0` and `mbps=0`. The command has no client presentation or battery signal. See the [power and plugin design notes](rendering.md#can-a-saver-adjust-while-it-runs).

### Viewing from a phone

**Start with `fps=30 scale=0.25 format=png8 palette=gradient` and leave placement immediate.** The recommendations for size and color come from separate observations. Both 0.25 and 0.21875 looked smooth in the [paired iPhone flights](rendering-decisions.md#which-scale-should-we-use-on-the-phone). The viewer had found 0.25 a little sharper. Saver CPU was close at 38.6% and 38.4% of one core.

**If you see pauses, try `scale=0.21875` at the same 30 Hz.** It saved 19.5% in Kitty upload bytes at matching camera positions. The sender had one gap over 50 ms at the smaller size and seven at 0.25. The smaller size also stayed smooth through [a separate 30-second traffic check](rex-traffic.md#thirty-seconds-on-the-iphone). A [longer 0.25 flight](rex-profile.md#iphone-follow-up-with-png8) on a different pane had a few small stutters.

Compared with automatic transfer, PNG8 gave [smoother motion and lower traffic](rex-traffic.md#one-minute-on-an-iphone) at the cost of more CPU on the Mac and coarser shading. The [updated palette](rex-traffic.md#keeping-color-in-bright-galaxies) keeps more color in bright areas, though some bands remain.

**The viewer preferred gradient** for a smoother glow around the bright galaxy in a live iPhone run. A [separate replay at the earlier phone size](tablet-resolution.md#how-much-would-the-extra-detail-cost) used 20.3% fewer terminal bytes than standard at `scale=0.25 crowd=0.5`. We have no timing comparison for the live palette choice.

### Viewing from an iPad

**For detail, start with standard at 0.2925, 30 Hz and half the distant galaxies.** The viewer preferred this picture after checking all three palettes. They saw [brief jitter at both 0.375 and 0.2925](tablet-resolution.md#did-a-larger-picture-cause-the-jitter) and [smooth playback at 0.2925 in a different location](tablet-resolution.md#did-steadier-placement-help-on-the-ipad). Delaying placement made no visible difference in either comparison.

```fish
./rust/target/release/hubble-hd scene=field fps=30 scale=0.2925 format=png8 palette=standard crowd=0.5
```

For idle playback use `settings = { fps = 30, scale = 0.2925, format = "png8", palette = "standard", crowd = 0.5 }` in [the launcher](#in-rex). To keep desktop playback unchanged, [add a menu choice](#keep-both-choices-in-rex) instead. Leave the upload cap and adaptation off and placement immediate. Add `seed=3 --stats` to the direct command to revisit the same course.

**To investigate a pause**, add `--overlay` to show a readable camera number and elapsed sender time. For a recording, [mark one iPad flight](pose-tracking.md#record-one-ipad-flight) to include a machine-readable number and save the sender trace. Omit both marks for normal viewing and image comparisons.

**For a lighter stream**, lower just the scale. These costs come from a [replay of the same 898 camera positions](tablet-resolution.md#how-much-would-the-extra-detail-cost) on a 1600 × 2160 pane. A smaller image can still jitter.

| Scale | Image | Terminal upload | When to use it |
| --- | --- | ---: | --- |
| 0.2925 | 390 × 527 | 93.26 MB | Preferred detail. About the same pane pixels per sample as the phone at 0.25. |
| 0.25 | 333 × 450 | 72.61 MB | First step down. Saves 22% while keeping the palette and 30 Hz target. |
| 0.21875 | 291 × 394 | 58.84 MB | Saves 37%. [Smooth for 4 minutes and 19 seconds](tablet-focus.md#the-ipad-run) with softer stars and edges. |

The [lighter background](field-density.md#how-does-density-change-the-tablet-image) keeps foreground stars and large galaxies. On built-in Tailscale the earlier [full-density pair](tablet-motion.md#what-changed-on-the-ipad) showed more jitter at 0.25. Adding `adaptive=crowd` to the half-density setting can thin the background again to a quarter under pressure.

The experimental `format=shm-png8` shortened writes in [both orders](rex-shared-png8.md#what-the-ipad-viewer-saw). Shared looked much smoother when it ran second. Both flights looked jittery when it ran first. Leave the transfer choice explicit. Add `--visual` to the [comparison](rex-shared-png8.md#next-viewer-check) to skip traffic measurement if several Rex apps are connected.

The iPad viewer saw no jitter in the [preloaded opening and middle](tablet-motion.md#what-the-viewer-saw) at 30 or 60 Hz. In [a short Rex comparison](tablet-motion.md#what-the-ipad-viewer-saw-in-rex) at 30 Hz, both live images and preloaded frame selections looked smooth. There may have been a stall when Rex ran the animation clock.

### Comparing remote settings

If you prefer to start with the full sky and already use a 15 Mb/s terminal upload budget, try `adaptive=crowd`. In [both orders](field-pressure.md#did-the-controller-overcorrect) the sender produced about 19% more images with slightly less terminal traffic and a little more CPU. The fade looked natural and both flights looked smooth in reverse. Leave the ordinary phone and iPad profiles uncapped unless you need a limit.

To [compare fixed densities](field-density.md#compare-fixed-populations-in-rex), run `python3 tests/phone_handoff.py --density --visual`. This holds the scale and target rate constant and leaves the byte cap off.

To [compare adaptive settings](field-pressure.md#compare-the-policies-in-one-rex-pane), run `python3 tests/phone_handoff.py --adaptive --visual`. Both policies use the same 15 Mb/s terminal upload limit. It takes about a minute and skips the single-app requirement for measuring traffic. Watch for a change in the background as well as the motion.

If the animation keeps playing well past the timer, [measure traffic after exit](rex-traffic.md#does-traffic-continue-after-exit) with screen recording off. In one [marked phone recording](pose-tracking.md#what-reached-the-iphone-recording) the sender sustained almost 30 Hz while the recording fell 84.67 seconds further behind. The optional rate controller sees only the producer's work.

Omit both `format` and `palette` for full color. A [smaller 0.1875 raster](rex-profile.md#did-01875-help-the-phone) softened small features without a clear improvement in playback. These choices keep Filtered sampling and normal camera speed.

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.25 --stats
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.25 format=png8 --stats
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.21875 format=png8 --stats
```

For the phone choice in the Lua launcher, set `settings = { fps = 30, scale = 0.25, format = "png8", palette = "gradient" }` alongside `rust`. This applies to every viewer of that saver. Omit the seed for a new flight each time. You can [inspect which apps have requested a size](rendering-decisions.md#inspect-one-shared-pane) without changing the saver. Rex doesn't report which screen is struggling.

If the connection still struggles, try an [explicit upload budget](rendering-decisions.md#pacing-between-ticks). This spaces Hubble's uploads to Rex. A 20 Mb/s budget gave 27.4 new images/s in a simulated terminal. We haven't tested that cap on the phone. Leave `mbps=0` for the original phone settings.

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.21875 format=png8 mbps=20 seconds=30 --stats
```

### Timing PNG8 placements

**Leave `place_ms` off unless you want to test it.** An upload can take 2 ms on one tick and 12 ms on the next. Even at a steady 30 Hz, Hubble then sends the two placement commands about 43 ms apart. If the following upload takes 2 ms, the next interval shrinks to about 23 ms.

Try `place_ms=8` to give the upload the first 8 ms of each tick. An image that takes 2 ms to send waits about 6 ms before placement. A 12 ms transfer goes straight to placement. Hubble can paint the following image during the wait. It keeps one unplaced upload, checks input and resizes, and opens the synchronized update only when it's ready to place the image. The camera, scale and palette stay the same.

```fish
./rust/target/release/hubble-hd scene=field seed=3 fps=30 scale=0.21875 format=png8 place_ms=8 seconds=30 --stats
```

To try it in the Rust launcher, use `settings = { fps = 30, scale = 0.21875, format = "png8", place_ms = 8 }`. Remove `place_ms` to go back. This applies to everyone viewing the pane. A slow client can still fall behind. The [local comparison](rendering-decisions.md#does-a-placement-delay-smooth-the-sender) found fewer long and short intervals, an extra 5.3 ms on average from scheduled tick to placement and one worse pause. In [three iPhone pairs](rendering-decisions.md#did-the-iphone-viewer-see-a-difference), the viewer found both settings smooth. The second flight looked softer in two pairs, even after reversing the order. Keep immediate placement.

### Compare placement times in one pane

On macOS or Linux, use the [current release build](#run-it) in the pane you want to watch. Settle the pane size and leave screen recording off. To compare motion with the sharper image first, run

```fish
python3 tests/placement.py --scales --reverse
```

Watch for holds and catch-ups through the bright approach at 23–27 seconds. The scene starts over after 30 seconds. The command above runs 0.25 first, then 0.21875. Both flights use seed 3, Filtered, 30 Hz, PNG8, detail 2 and immediate placement. A key or click after the initial half-second guard stops the comparison. The [helper](../tests/placement.py) reads Hubble's trace in memory and leaves the Rex configuration and logs alone.

| Run from the checkout | First flight | Second flight |
| --- | --- | --- |
| `python3 tests/placement.py --control` | 0.21875, immediate | Same settings |
| `python3 tests/placement.py` | 0.21875, immediate | 0.21875, 8 ms offset |
| `python3 tests/placement.py --scales` | 0.21875, immediate | 0.25, immediate |
| `python3 tests/placement.py --ipad` | 0.2925, immediate | 0.2925, 16 ms offset |

The iPad pair holds `crowd=0.5` and `palette=standard` fixed. Use an unmetered link. Watch for brief stutters throughout each flight. The helper prints the order and timing after both flights. In [two pairs](tablet-resolution.md#did-steadier-placement-help-on-the-ipad) the delay cut sender timing error by about 69% at the 95th percentile. The viewer saw no benefit.

Add `--reverse` to any comparison that changes a setting. For the same scale, a current build compares [PNG8 checksums](rex-profile.md#collect-another-trace) at matching camera positions and pane sizes. In the [iPhone control](rendering-decisions.md#did-the-phone-control-change-color) the second flight appeared softer and possibly warmer despite matching checksums. For color and sharpness, compare the same still at both scales side by side.

The first image time starts after the terminal probes. `last pose` gives the final camera time, and `jumps` counts steps spanning more than one camera tick. A single jump can skip several positions. For unpaired images, the report lists up to three camera times per cause in each flight. The other flight may have stopped at an earlier camera position, skipped an image or used a different pane size.

The report shows the pane and image dimensions with the number of fresh images at each size. For example, a 1219 × 2070 pane gives 260 × 441 at 0.21875 and 297 × 505 at 0.25. The upload total counts Kitty image commands in decimal MB. With `--scales`, the [mean upload](rex-traffic.md#what-does-the-sharper-scale-cost-in-motion) in kB compares only shared positions, in flight order. The helper omits the means after a resize or when it can't match uploads to placements. To measure network traffic, use the [separate traffic test](rex-traffic.md#measure-a-remote-flight).

**Read p95 alongside the longest gap and what you saw.** The p95 error describes how far intervals strayed from 33⅓ ms. It can miss rare pauses. Short and late gaps are below half a period and above one and a half periods. The offset is the average time from a scheduled tick to placement. CPU covers the saver as a percentage of one core. Treat flights with pane changes separately.

**Delay then catch-up** counts 30 Hz sender intervals at least a quarter period too long followed immediately by one at least a quarter period too short. A 44.7 ms gap followed by 21.9 ms qualifies even though neither counts as late. The denominator counts adjacent pairs with two single camera steps, consecutive ticks and no resize or expired slot. This is a timing diagnostic. It cannot count jitters on the screen.

If the longest gap exceeds 50 ms, the report [splits it at the start of the closing tick](rex-profile.md#split-a-sender-gap). Time before wake includes normal pacing and any intervening ticks without a new image, even if a resize placed an old image. Check the wake offset and expired deadlines for late scheduling. Compare elapsed time with CPU for the closing write and the worker jobs credited during the gap. The worker can paint ahead, so its times overlap the split.

### Keep both choices in Rex

Keep full color for local use and select a mobile setting when you need it. This is a complete alternative to the setup above on a Mac host. If you already register savers, set `hd` to the absolute binary path and add only the two new entries to your existing `savers` table before setup. Keep your current idle choice.

```lua
local hd = "/absolute/path/to/hubble.rex/rust/target/release/hubble-hd"
local hubble = require("hubble").setup({ rust = hd })
local savers = hubble.savers()
savers["hubble-phone"] = {
  title = "Hubble HD (phone)",
  command = { hd, "scene=field", "fps=30", "scale=0.25", "format=png8", "palette=gradient" },
}
savers["hubble-ipad"] = {
  title = "Hubble HD (iPad)",
  command = { hd, "scene=field", "fps=30", "scale=0.2925", "format=png8", "palette=standard", "crowd=0.5" },
}
require("screensaver").setup({ saver = hubble.name(), savers = savers })
```

In **Choose Screensaver…** select **Hubble HD (phone)** or **Hubble HD (iPad)**. All three HD entries use the same executable. This example keeps `hubble-hd` as the idle choice. If you use `saver = "random"`, the extra entries can also be picked at random.

On a Windows host, use the full path to `hubble-hd.exe`, pass `settings = { trust = 1, fps = 30 }` to `hubble.setup` alongside `rust = hd` and add `"trust=1"` to each mobile command. The host determines whether to skip probing, regardless of the viewing device.

Every viewer of one pane sees the same stream. Select a setting that works for everyone watching. Hubble has [no presentation feedback for individual viewers](rendering-decisions.md#can-one-pane-adapt-to-three-viewers). To remove the extra choices, delete the two entries and reload your configuration.

## What the port costs

**With one Mac viewer**, the [45-second comparison](rex-complete.md) measured 87–88 MiB of peak memory for the Rust saver and 490 MiB for the original LuaJIT saver, averaged over two runs each. First sustained motion came after 85–88 ms versus 489 ms. Counting the Rex server and Mac app brought total CPU to 115% of one core with raw Rust, 109% with compressed Rust and 93% with LuaJIT. The [earlier comparison](rex-engines.md) saw a smaller LuaJIT memory peak and the same ordering for raw Rust and LuaJIT.

### What a simulated terminal can measure

The fixed pass missed two costs. A full field continuously paints new large galaxies, and its sky contains small galaxies with their own textures. Measure the field before deciding what to trade for smoothness.

On 21 December 2026 the same release build (`f7f31eb`, Rust 1.100.0, Apple M4 Max, macOS 27.2.1) ran the [test terminal](../tests/terminal.py) once per scene for 45 seconds after short checks of both scenes. Fixed pass first. Both used 2916 × 1705 pixels, 759 × 444 samples, seed 3, speed 1, Filtered, 60 Hz, automatic transfer with shared memory selected, no byte limit and no adaptation.

| Sender or process measurement | Fixed pass | Full field |
| --- | ---: | ---: |
| Updates per second after startup | 60.00 | 60.00 |
| Complete images | 2,694 | 2,697 |
| First batch including probes | 103.1 ms | 53.8 ms |
| Longest sender gap | 30.772 ms | 22.746 ms |
| Sender gaps over 25 ms | 2 | 0 |
| Mean elapsed paint time per upload | 6.42 ms | 7.48 ms |
| Saver CPU as a share of one core | 39.80% | 50.48% |
| Peak resident memory | 15 MiB | 119 MiB |

The [run records](data/field-terminal.csv) include the two 1.35-second checks. Each timed trial produced a fresh composite on every observed tick from the first send through the timer. The reader saw an 18.4 ms p95 gap in both trials. Sender and reader timestamps differ. A single run in one order cannot establish a startup or jitter advantage. A separate [two-minute iPhone observation](rex-profile.md#an-iphone-viewing-the-full-field) illustrates how resizing can add updates without adding images.

These two timed runs preceded the [memory changes](rendering-decisions.md#how-long-do-we-need-the-textures). The updated binary passed short terminal tests for a random course, replaying its reported seed, resizing and dismissal. The [follow-up](#same-flight-with-smaller-maps) uses a fresh control with those changes already in place.

Each frame handed **1,010,988 bytes** to the local reader. Those bytes and the small commands that refer to them are separate from traffic between the Rex server and an app. The [earlier Mac viewer measurements](rex-profile.md#original-luajit-and-rust-in-the-mac-app) covered the fixed pass. This test excludes the server, viewer and network. It cannot establish a CPU win over LuaJIT or rule out visible jitter.

### Same flight with smaller maps

**Keep detail 2.** A [smaller representation of the star maps](rendering-decisions.md#smaller-maps-with-the-same-stars) saves memory without changing the reference images. We repeated the 45-second field test on the same Mac on battery, control first, using the same pane dimensions and settings as above. Each process started fresh after its own 1.35-second check. The [terminal records](data/field-terminal.csv) include both checks.

| Local pseudo-terminal | Previous schedule and dust changes already in place (`8c7efc3`) | New sampler and star maps (`322a6a4`) |
| --- | ---: | ---: |
| Peak resident memory | 90 MiB | 86 MiB |
| Saver CPU as a share of one core | 48.37% | 48.01% |
| Fresh images | 2,696 | 2,694 |
| Fresh images/s after startup | 59.98 | 59.93 |
| Reader p95 gap | 17.7 ms | 17.9 ms |
| Sender gaps above 25 ms | 3 | 12 |
| Longest sender gap | 29.644 ms | 56.500 ms |

The new run used less memory. CPU was close and the worst gaps grew. The [gap counters](rex-profile.md#reading-the-gap-timings) put the 56.500 ms interval at 41.676 s. Two scheduled deadlines expired between sends. There were no intervening empty ticks, resizes or shared-image waits in that interval. Its closing tick took 3.181 ms including a 0.134 ms write. The next interval was 10.269 ms. A slow final write doesn't explain the hold. These counters can't identify what delayed the tick. This single pair gives no basis to promise smoother playback or to attribute the extra holds to the changes. No Rex app or network took part.

### CPU at the phone settings

The [updated sampler and cloud table](rendering-decisions.md#sampling-the-same-pixels-for-less-cpu) saved 12.7% of drawing CPU in the desktop pose test. **The whole sender was about even at the phone settings.** On the same M4 Max on AC power, we ran the previous release (`538fccb`, A) and the updated one (B) through the local test terminal. Each used seed 3, the full field, detail 2, 30 Hz, PNG8, 0.21875 scale, no rate adaptation and a 1219 × 2070 pane. Each started in a fresh process after a short payload check of each build.

| [Run order](data/field-phone-terminal.csv) | Saver CPU, one core | Fresh images/s | Gaps over 50 ms | Longest gap | Write ending that gap | Next interval |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A1 | 41.39% | 29.97 | 1 | 81.958 ms | 49.346 ms | 17.633 ms |
| B1 | 40.64% | 30.00 | 4 | 57.733 ms | 25.391 ms | 7.583 ms |
| B2 | 40.12% | 30.00 | 7 | 59.966 ms | 28.137 ms | 5.853 ms |
| A2 | 39.97% | 29.97 | 8 | 65.088 ms | 1.282 ms | 35.973 ms |

Mean CPU moved from 40.68% to 40.38%. It fell in the first pair and rose in the reverse pair. The automatic clock expired no ticks. A2's longest gap included an intervening tick without a placement. The other three longest gaps each ended in a slow transfer, then a short interval. The updated runs had more gaps over 50 ms in total despite lower maxima. There's no consistent improvement in pacing here. These are sender intervals. No Rex app, phone or remote connection participated.

To reproduce, run the short check on each binary, then the timing command in both orders. The 31-second guard leaves a second for the 30-second timer to close. Only the short check decodes the images.

```fish
set trial python3 tests/terminal.py --rust --expect-timer --pane 53x46x23x45
set phone scene=field seed=3 fps=30 scale=0.21875 format=png8
$trial --check-motion --stats --seconds 2.5 $phone seconds=1.35
$trial --timing-only --seconds 31 --window 0 10 --window 10 20 --window 20 30 $phone seconds=30
```

### How much memory can detail save?

We sampled the same 45 seconds of camera travel at 180 fixed times. Each tier ran once in its own release test process, first in order 1, 0, 2 and then in order 2, 0, 1 after two memory changes. All prepared the same eight large galaxies. The offline test completes each texture synchronously, so it separates the work of preparing the next galaxy from painting a frame. These are the [updated results](data/field-resources.csv) at `906656a`.

| Detail | Texture side | Peak test RSS | CPU for eight textures | Mean CPU per frame |
| --- | ---: | ---: | ---: | ---: |
| 0 | 1024 | 46.55 MiB | 0.895 s | 3.705 ms |
| 1 | 1280 | 67.23 MiB | 1.420 s | 3.795 ms |
| 2 | 1536 | 94.00 MiB | 2.063 s | 3.812 ms |

Detail 0 cut the test process peak by **50%** and preparation CPU by **57%** relative to 2. The 1.17 CPU seconds saved over 45 seconds of travel would amount to about 2.6 percentage points of a core for preparation alone at normal speed. Per-frame CPU changed little. These offline values exclude terminal work and measure CPU time on one thread. The timed flight above reports elapsed paint time with concurrent work and whole-process CPU.

The [foreground Mac comparison](rex-profile.md#does-lower-detail-help-in-the-mac-app) found a similar saving with Rex displaying the flight. Detail 0 brought Hubble's mean peak down from 87.27 to 49.68 MiB and saved 2.82 percentage points of a core in the saver. The combined CPU cost of Hubble, the Rex server and the Mac app fell by 1.7%. Both settings sent the same number and size of frames.

Detail changes where small stars and bright regions form. At six seconds, just 0.36% of color channels differed by more than eight levels between detail 0 and 2. At 23.5 seconds that rose to 7.13%. Detail 1 does not always look closer to 2. Keep the choice fixed for a flight. Try 0 first when memory matters. Keep 2 as the visual reference. See [the decision log](rendering-decisions.md#why-port-the-field-first) for the cache, camera and transition checks.

At detail 2, [reusing cloud calculations](rendering-decisions.md#can-we-prepare-galaxies-more-cheaply) later cut preparation time for those eight textures from 1.989 to 1.693 CPU seconds, with about 0.84 MiB more peak memory. The change preserved every measured frame at that detail. It needs no setting.

## Reproduce the checks

On macOS or Linux, build the release executable above. The pseudo-terminal test answers Kitty probes, reads shared images and checks motion, timing and cleanup without opening a graphical window.

```fish
set trial python3 tests/terminal.py --rust --stats --expect-timer --check-motion --pane 108x31x27x55
set opts mode=filtered format=auto scale=0.375 fps=60 seed=3 speed=1 adaptive=0
for scene in pass field
    $trial --seconds 3 scene=$scene $opts seconds=1.35
end
for scene in pass field
    $trial --seconds 47 scene=$scene $opts seconds=45
end
```

The [manual profile](../rust/terminal/src/bin/hubble-hd/field/tests.rs) uses the same dimensions and camera times each run. `HUBBLE_PROFILE_DETAIL` defaults to 2. Omit `HUBBLE_PROFILE_FRAMES` to skip the five PPM stills per tier. It needs an existing output directory and refuses to overwrite a still.

```fish
set frames (mktemp -d)
for d in 1 0 2
    env HUBBLE_PROFILE_DETAIL=$d HUBBLE_PROFILE_FRAMES=$frames cargo test --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd field::tests::profile_field -- --ignored --exact --nocapture --test-threads=1
end
echo $frames
```

To measure resident memory on macOS, use the **test executable** printed after `Running unittests`, excluding Cargo and the compiler. For each tier we ran `/usr/bin/time -l` around that executable with `--ignored --exact --nocapture --test-threads=1 field::tests::profile_field`. Divide maximum resident bytes by 1,048,576. [The pose data](data/field-poses.csv) records CPU nanoseconds and RGB checksums. Sum `portrait_ns` where `portraits` is nonzero. Per-frame CPU adds `sky_ns`, `galaxies_ns`, `passage_ns` and `stars_ns`. Planning, previews, frame allocation and checksums are outside that sum.

To repeat the [tablet painting test](rendering-decisions.md#can-the-painter-skip-offscreen-galaxies), run the same camera at the iPad pane size of 1600 × 2160 and scale 0.25. The 333 × 450 RGB samples precede PNG8 encoding. Compare the RGB checksums to [the tablet reference](data/field-tablet.csv). Use a separate directory if exporting stills, since both profiles use the same filenames.

```fish
cargo test --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd field::tests::profile_tablet_field -- --ignored --exact --nocapture --test-threads=1
```

### Check the launcher separately

**Clean installation and rollback on 22 December 2026.** We used fresh local clones of Hubble `135144e` (LuaJIT), Hubble `e99b747` (Rust available) and [screensaver.rex `d73eedd`](https://github.com/kevinswiber/screensaver.rex/tree/d73eedda740996ecf801ae0325d74ab48ae3381f). We built with the [locked release command](#run-it), an empty target directory and the Mac's configured compiler cache. The binary matched the development build byte for byte. The checkout and the separate executable location both had spaces in their paths.

We ran one session on an isolated Apple silicon Mac server, Rex `1.1.0-snapshot.3718`, API 65. We used a private Unix socket, temporary home and state, no restored sessions, no app and no idle watcher. We loaded the plugins directly via `package.path` and reloaded the server configuration at each step.

| Step | Configuration | Verified foreground program |
| --- | --- | --- |
| 1 | Old Hubble module with LuaJIT, `detail=0 seed=3` | LuaJIT running the old script |
| 2 | New module with the same settings | LuaJIT running the new script |
| 3 | [Three Rust menu choices](#keep-both-choices-in-rex) | The installed binary with the desktop, phone and iPad arguments in turn |
| 4 | Restore the settings from step 2 | LuaJIT, with both mobile entries gone |
| 5 | Set `luajit = false` without a Rust path | Rex running the character saver, with only `hubble` registered by this module |

All seven `screensaver_start` calls opened a focused floating pane. Each process stayed on the alternate screen through a resize from 80 × 24 to 103 × 37 cells. A `q` sent to that pane closed it and restored focus to the original pane. We verified the session was empty before removing it. This tests the command and pane lifecycle. The phone and iPad entries ran on the Mac without mobile viewers.

**Clutch configuration check.** Separately, we loaded the [local spec](../examples/clutch/hubble.lua) with [Clutch `234608c`](https://github.com/kevinswiber/clutch.rex/tree/234608cff07da8b7ed27265fbb5961cd09ebcf5c) in `rex config check`. Both plugins used local directories with automatic installation off. A valid build registered Rust. A missing binary, an old module or an invalid setting each left the character saver and a Hubble plugin error. Removing just the initial `luajit = false` setup made the missing-binary case register LuaJIT instead. The config check returned success in both cases, with warnings about missing optional paths. We checked the plugin errors and resolved commands directly. This didn't exercise Clutch's network installation or an idle trigger.

#### Earlier launcher checks

On 22 December 2026 we loaded the [menu example](#keep-both-choices-in-rex) in Lua and LuaJIT with screensaver.rex `d73eedd`, a stub for Rex action registration and the watcher disabled. The plugin resolved all three command lists. The two mobile commands matched the [standalone examples](remote-viewing.md). Resetting the Hubble module restored LuaJIT discovery, and disabling LuaJIT left the character saver. In [a private terminal](../tests/terminal.py) all three Rust commands drew changing frames, resized, dismissed on a key or click and restored the terminal. These were short functional checks without a Rex server or viewer.

The Lua tests cover argument validation, the character saver, LuaJIT discovery, Rust precedence, large decimal seeds and simulated Windows paths. A real Rex configuration check with screensaver.rex `333dc45` resolved the Rust command with LuaJIT disabled and the script missing. We passed those arguments to the test terminal, added `--trace`, resized and dismissed by click. Separate checks exercised shared memory refusal, PNG refusal and a terminal without graphics.

On an isolated Rex server with no viewer, a temporary home, no restored sessions and the idle watcher disabled, we invoked the plugin's `screensaver_start` action for `hubble-hd`. The focused floating pane ran the release binary from `f7f31eb` with `scene=field seed=3`. It remained active through a resize. A targeted `q` removed the saver and restored focus to the original pane. The empty test session and isolated server were removed. The installed configuration was left alone.
