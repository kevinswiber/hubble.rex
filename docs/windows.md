# Hubble HD on Windows ARM64

Start with **`scene=field trust=1 fps=30`** in Rex for Windows. This keeps full color and gives the terminal longer to accept each frame. Windows needs `trust=1` because Hubble cannot probe Kitty graphics there. Only use it in a compatible terminal. A Windows viewer of a Mac pane still uses the Mac settings.

## Run it

Use the [native ZIP instructions](install.md) if you have a package. To build from a checkout, use native Rust and the MSVC C++ build tools for ARM64. In PowerShell, from the repository root, run the following.

```powershell
cargo build --release --locked --manifest-path rust/Cargo.toml --bin hubble-hd
.\rust\target\release\hubble-hd.exe scene=field trust=1 fps=30 seed=3 --stats
```

For more detail in a small window try adding `format=png8 scale=0.625`. This trades color depth for more image samples. The choice was tested for sender timing only. Keep `fps=30`. Press a key or click after the first half second to exit.

For Clutch, follow the [local build instructions](rust-field.md#use-a-local-build-with-clutch). With manual registration, call `hubble.setup` before building the saver table and use forward slashes in the Lua path.

```lua
local hubble = require("hubble").setup({
  rust = "C:/Tools/Hubble/bin/hubble-hd.exe",
  settings = { trust = 1, fps = 30 },
})
```

## Why start at 30 Hz?

On 22 December 2026 we ran the ARM64 binary from `8e4694b` in Rex for Windows `0.1.1-snapshot.939` on server `1.1.0-snapshot.3718`, API 65. We saw the field move in the Windows app over Remote Desktop. The stars and fine detail looked soft. We did not measure screen presentation times.

The 14-second run targeted 60 Hz with `scene=field seed=3 trust=1` and automatic transfer. Hubble sent 690 images at 49.54 fresh images/s. It spent 9.46 s writing, 0.88 s painting and 0.46 s encoding. The longest write took 130.5 ms. Of 205 fresh-image gaps over 25 ms, one included a resize. These counters locate delays at the terminal write. They can't separate the costs of the Windows console, Rex and its viewers.

### How many pixels were we drawing?

Rex reported 61 × 23 cells at 23 × 46 pixels each, or 1403 × 1058 pixels. The [terminal library](../rust/terminal/src/lib.rs) uses an 8 × 16 estimate when the OS reports only rows and columns. That gave Hubble 488 × 368 at the same cell count. At scale 0.375, [the sampler](../rust/terminal/src/bin/hubble-hd/camera.rs) makes a 183 × 138 image, which Rex stretches to fill the pane. This can explain some of the softness. A scale tuned on the Mac won't necessarily look the same here.

`pane_px` in `--stats` gives the initial size. The visible run began at 640 × 384 before the app attached and resized the pane. For the comparison below we set the cell count **before** starting each command and checked for zero resizes.

### Can Rex supply the missing size?

**Yes, once the app has sized the saver pane.** A `size` call on the specific terminal block gave us the applied cell dimensions. In all seven private launches it returned 80 × 24 at 8 × 16 initially and 103 × 37 at 9 × 17 after a controlled resize. The visible 23 × 46 cells came from a separate app session. The [screensaver launcher](https://github.com/kevinswiber/screensaver.rex/blob/d73eedda740996ecf801ae0325d74ab48ae3381f/lua/screensaver/pane.lua) prepares the command before it creates the floating pane. It then gives up block ownership so the app can size it. A size copied into the command at launch can already be stale. The Windows implementation of `window_size()` in Crossterm 0.29.0 returns `Unsupported` even after a resize.

If we add this later, keep the Rex calls in an adapter. Read the applied size for the new saver block by its session and block IDs and follow [size changes](rendering-decisions.md#can-one-pane-adapt-to-three-viewers). Keep the current fallback available. We would still need separate feedback to learn when a viewer displayed a frame.

Hold the sample count steady for the first comparison. At 1403 × 1058, `scale=0.375` would request **526 × 397**, or **8.27 times** as many samples as 183 × 138. On the same pane, `scale=0.21875` with real pixels would give 307 × 231, close to the 305 × 230 already tested at `scale=0.625` with estimated pixels. These are calculations. The current executable still uses the estimate on Windows.

### Four short sender checks

We ran the first eight seconds of seed 3 once per row, in order, in a background Rex pane. All four used `scene=field trust=1 seconds=8 --stats` and the same 61 × 23 cells. The terminal byte count includes Kitty framing and Base64. It does not measure network traffic.

| Target | Format | Scale | Image | Fresh Hz | Late gaps | Expired ticks | Terminal MB | Longest write |
| ---: | --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 60 | auto → zlib | 0.375 | 183 × 138 | 56.52 | 82 | 27 | 25.68 | 83.8 ms |
| 30 | auto → zlib | 0.375 | 183 × 138 | 30.00 | 9 | 0 | 13.62 | 36.7 ms |
| 30 | PNG8 | 0.5 | 244 × 184 | 28.02 | 22 | 16 | 6.46 | 112.5 ms |
| 30 | PNG8 | 0.625 | 305 × 230 | 29.79 | 15 | 2 | 9.38 | 61.0 ms |

A late gap exceeds 1.5 periods, so the threshold is 25 ms at 60 Hz and 50 ms at 30 Hz. The 30 Hz full-color run kept its target and expired no ticks. The larger PNG8 image used 31% fewer terminal bytes over the same interval and nearly kept pace. The smaller PNG8 run had the longest write. A single pass per setting can't establish a ranking across machines or even a repeatable difference between the two PNG8 sizes. We kept the 60 Hz binary default and chose 30 Hz in the Windows Clutch example.

## What the native tests cover

We checked out Hubble `135144e` and `c37a4f7` and [screensaver.rex `d73eedd`](https://github.com/kevinswiber/screensaver.rex/tree/d73eedda740996ecf801ae0325d74ab48ae3381f) in new folders. The first locked release build used an empty target directory and Rust 1.98.1 for `aarch64-pc-windows-msvc`. After the fixes below, the updated ARM64 build passed 102 active Rust workspace tests. Nineteen manual studies were skipped.

| Case | Observed before the fix | Result on `8e4694b` |
| --- | --- | --- |
| Start with console echo off, line input on | Missing `trust=1` and a successful timed run both changed input flags from `0x1f3` to `0x1f7` | Refusal leaves the terminal untouched. Timed exit restores `0x1f3`. |
| Start with virtual terminal output off | Output flags changed from `0x3` to `0x7` and stayed there | During the run `0x7`, after exit `0x3` |
| Send an Enter release at one second, followed by a press 450 ms later if still running | Release alone ended the run | Stayed open through release and dismissed on press |

The mode check used a child in a dedicated console and restored the parent flags after each case. Hubble now [saves both modes](../rust/terminal/src/console.rs) before enabling raw input and [ignores release events](../rust/terminal/src/lib.rs). The key test used Windows console input records. Key dismissal was also tested through Rex.

The plugin checks used a separate executable path with spaces, a private named pipe, temporary state, no app and no idle watcher. Four valid configurations loaded. An absent binary, an older Lua module with the Rust option, and missing `trust=1` all failed configuration checks.

Seven launches covered the original LuaJIT command, a module upgrade, the Rust desktop, phone and iPad commands, a return to LuaJIT and finally the character saver. Each opened a floating pane, stayed on the alternate screen in the same process through a resize from 80 × 24 to 103 × 37, and returned focus on `q`. We verified the registered argument lists and foreground programs. The mobile choices ran on Windows without mobile viewers.

The first private session completed the legacy launch. The next status query timed out at our three-second CLI limit after a successful reload. A fresh private session with Rex's normal ten-second timeout verified both registrations and completed the remaining six launches. The two sessions were empty before removal. The visible app check was a separate direct launch. Windows x64, idle activation and sustained client playback remain untested.

## What a second machine needs

The Windows ZIP from `cce17632b56e` contains the same executable that passed the console checks. We inspected the packaged binaries with `llvm-objdump -p` on the Windows executable and `otool -L` on the Mac executable. Neither listed LuaJIT or an external image encoder. Windows listed `VCRUNTIME140.dll`. The Mac listed only the system libraries `libSystem` and `libiconv`.

The Windows test machine already had the [Visual C++ runtime](install.md#choose-the-host). A successful launch there leaves open whether a fresh Windows installation has it. Check that dependency before distributing a release. The preview archives have SHA-256 checksums. The Windows executable has no embedded signature and the Mac executable has an ad hoc linker signature.
