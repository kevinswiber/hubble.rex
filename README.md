# hubble.rex

Hubble HD is a Rust screensaver for [Rex](https://www.superlogical.com/rex/docs) and a standalone program for terminals with [Kitty graphics](https://sw.kovidgoyal.net/kitty/graphics-protocol/). Fly through an endless field of galaxies at up to 60 frames a second. Hubble paints each galaxy as you approach it, right down to the dust lanes and stars you pass on the way through.

https://github.com/user-attachments/assets/d624b16a-b14a-42e0-8d14-45f2f52dd9e4

*Rendered offline in Rust at 4K and shown here at 1440p60. The clip starts 7.5 seconds into `hubble-hd scene=field seed=101`.*

## Get started

- **In Rex**, [install with Clutch](docs/managed-install.md) on the Mac or Windows host running [screensaver.rex](https://github.com/kevinswiber/screensaver.rex). Clutch downloads the matching Rust executable and verifies its checksum.
- **In a terminal**, [download a native ZIP](docs/install.md) or [build from source](#running-it-by-hand). Windows also needs the [Visual C++ runtime](docs/install.md#choose-the-host).

Already using the original script? The [LuaJIT guide](docs/luajit.md) covers installation, settings and troubleshooting. Existing configurations keep working.

## Running it by hand

To build from source, install Rust, Cargo and a C compiler. From the checkout on macOS, run the following in a Rex pane. Press a key or click to exit. Omit `seed=101` for a new course each time.

```fish
cargo build --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd
./rust/target/release/hubble-hd scene=field seed=101
```

On a [Windows host](docs/windows.md) with a compatible Rex terminal, use PowerShell. Windows requires `trust=1` to skip the graphics probe. Start at 30 Hz.

```powershell
cargo build --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd
.\rust\target\release\hubble-hd.exe scene=field seed=101 trust=1 fps=30
```

## Settings

Pass settings as `name=value` after the command. Try `speed=0.8` for a slower flight, `only=pair,ring` to choose which large galaxies you approach, or `crowd=0.5` to thin out the background. See the [illustrated guide to all 17 kinds](docs/galaxies.md), [field settings](docs/rust-field.md#settings) and [rate and transfer controls](docs/rust-field.md#rate-and-transfer).

### Over a slower connection

For the Rust field, start with **30 Hz and PNG8**. The viewer preferred a smoother glow on the [iPhone](docs/rust-field.md#viewing-from-a-phone) and more detail with the standard palette on the [iPad](docs/rust-field.md#viewing-from-an-ipad). You can [put both in the Rex menu](docs/rust-field.md#keep-both-choices-in-rex) and keep full color on the Mac. Everyone viewing a pane sees the same setting.

```fish
# iPhone
./rust/target/release/hubble-hd scene=field fps=30 scale=0.25 format=png8 palette=gradient
# iPad
./rust/target/release/hubble-hd scene=field fps=30 scale=0.2925 format=png8 palette=standard crowd=0.5
```

On the iPad, 0.2925 looked smooth through one busy approach. In a [later comparison](docs/tablet-resolution.md#did-a-larger-picture-cause-the-jitter), both 0.375 and 0.2925 showed frequent brief jitter. Keep 0.2925 for detail or use `scale=0.21875` on either device for a lighter load. That size [stayed smooth for over four minutes on the iPad](docs/tablet-focus.md#the-ipad-run), with softer small stars.

PNG8 trades some color precision and host CPU for lower traffic. Omit both `format` and `palette` for full color. The [shared PNG8 experiment](docs/rex-shared-png8.md) reduced local CPU. The [iPad results](docs/rex-shared-png8.md#what-the-ipad-viewer-saw) varied with run order.

The Rust field can [fade distant galaxies before lowering the frame rate](docs/field-pressure.md). Add `adaptive=crowd --stats` to try it. This responds to sustained trouble drawing or sending frames, or to an explicit upload budget. A slow viewer can still fall behind without a signal reaching Hubble. Adaptation is off by default.

On the iPad, [preloaded clips](docs/tablet-motion.md) looked smooth at both 30 and 60 Hz. For live viewing, keep 30 Hz while checking [how Rex connects over Tailscale or SSH](docs/rex-traffic.md#does-ssh-change-the-path).

## As a Rex screensaver

Install Hubble on the server running screensaver.rex. Everyone viewing a pane sees the same flight. For [sessions hosted elsewhere](https://github.com/kevinswiber/screensaver.rex#sessions-on-other-hosts), include `"hubble"` in the rotation to allow the portable character saver on idle.

On Windows, read `%APPDATA%\rex` wherever this page says `~/.config/rex`.

### With clutch.rex

1. Set up [clutch.rex](https://github.com/kevinswiber/clutch.rex#installation) if you haven't. On Windows, follow its [Windows guide](https://github.com/kevinswiber/clutch.rex/blob/main/docs/windows.md).
2. Copy [managed.lua](examples/clutch/managed.lua) to `~/.config/rex/plugins/hubble.lua`. Follow the [managed installation guide](docs/managed-install.md) for prerequisites, updates and rollback. If you built from source, use the [local build spec](docs/rust-field.md#use-a-local-build-with-clutch) instead.
3. Add a plugin spec in `~/.config/rex/plugins/screensaver.lua`. If you already have one for screensaver.rex, add the `dependencies` line and the lines that use `hubble` to it:

   ```lua
   return {
     "kevinswiber/screensaver.rex",
     dependencies = { "kevinswiber/hubble.rex" },
     opts = function(_, opts)
       local hubble = require("hubble")
       opts.idle_minutes = 5
       opts.savers = hubble.savers(opts.savers)
       opts.saver = hubble.name()
       return opts
     end,
   }
   ```

4. Reload your Rex config (`rex config reload`) and run **Plugins: Sync** from the command palette, or `rex do clutch_sync reload=true`.
5. Check **List Screensavers**. To try HD without waiting for idle, run the following in the target pane. Use `name=hubble` for the character saver.

   ```fish
   rex do screensaver_start name=hubble-hd
   ```

To rotate Hubble with other savers, set `opts.saver = { "dvd", "matrix", hubble.name() }` in the screensaver spec. To customize the flight, edit `opts.settings` in the Hubble spec. Keep `trust = 1` on Windows.

### Without a plugin manager

For a downloaded build, follow the [ZIP instructions](docs/install.md). For a source build, clone both projects into your home directory’s `src` folder. Add these lines to `~/.config/rex/init.lua` before the [Rust launcher example](docs/rust-field.md#in-rex).

```lua
local src = (os.getenv("HOME") or os.getenv("USERPROFILE")) .. "/src"
for _, dir in ipairs({ src .. "/screensaver.rex", src .. "/hubble.rex" }) do
  package.path = dir .. "/lua/?.lua;" .. dir .. "/lua/?/init.lua;" .. package.path
end
```

Set `rust` to the absolute executable path in the launcher example. On Windows, include `trust = 1` in `settings`. Reload with `rex config reload`.

## If it doesn't work

- **Hubble HD is missing or launches the wrong program.** Check **Plugins: Status** and **List Screensavers**. Look for the executable path followed by `scene=field`. [Check the module and executable paths](docs/rust-field.md#use-a-local-build-with-clutch) even if `rex config check` succeeds.
- **The saver opens and closes at once.** Run its command by hand in a Rex pane to see what it says. **List Screensavers** in the command palette shows the command.
- **The Rex server uses a lot of CPU.** With the Rust field on a Mac, try [`format=shm-zlib`](docs/rex-transfers.md). Hubble does the compression. In the [45-second tests](docs/rex-complete.md), this cut server CPU by 65% and total CPU by 5.5% at the same resolution and 60 Hz. It takes more CPU in Hubble itself.
- **The saver uses too much of the processor.** To keep the Rust field at 60 Hz, try `scale=0.333`. In a [Mac comparison](docs/rex-profile.md#does-a-smaller-frame-help-in-the-full-field) that saved 4.3% CPU across Hubble and Rex. Try `fps=30` to paint fewer frames. The [adaptive setting](docs/rust-field.md#rate-and-transfer) can slow down when Hubble struggles to keep up, but it can't see CPU use inside Rex.
- **It uses too much memory.** In the Rust field, try `detail=0`. In a [Mac comparison](docs/rex-profile.md#does-lower-detail-help-in-the-mac-app), Hubble's peak fell from 87 to 50 MiB. CPU across Hubble and Rex fell only 1.7%. Keep the default `detail=2` for finer stars.

## How it draws

The Rust field projects each galaxy at a fractional pixel position and sends one complete image per update. The [rendering notes](docs/rendering-decisions.md#why-port-the-field-first) explain how it prepares the next group while the current one moves.

A background thread prepares detailed galaxy images. Rex's Lua module passes the command and its arguments to screensaver.rex. See the [controlled flights](docs/rust-flight.md) and [experiment log](docs/rendering-decisions.md) for measurements of jitter, compression and CPU use.

The field is inspired by the Hubble Space Telescope’s deep field photographs. The project isn't affiliated with NASA, ESA, or STScI.

## Development

### Build a native ZIP

Run `python3 tools/package.py` from a clean Git checkout on the target machine. On Windows use `python tools/package.py`. The [packager](tools/package.py) uses the Python standard library, Git and the native Rust build tools. It builds with `--locked`, checks that the executable starts, and writes a versioned ZIP and SHA-256 file under `rust/target/dist/`. It refuses to overwrite existing outputs.

The ZIP includes the [installation guide](docs/install.md), the executable, Rex module, character saver, Clutch example, revision and dependency notices. The packager checks the ARM64 or x64 header for the selected platform and runs the extracted binary from a temporary folder. See the [native release checklist](docs/native-release.md) for Developer ID signing, notarization and distribution checks.

### Tests

```fish
tests/run.sh
stylua --check . && luacheck .
cargo test --locked --workspace --all-features --manifest-path rust/Cargo.toml
```

- `tests/module_spec.lua` tests the module under LuaJIT, Lua, and Rex's own Lua.
- `tests/render_spec.lua` checks scaling, empty layers and buffer sizes without starting a terminal.
- `tests/flight_profile.py` [checks a saved Rust trace](docs/rex-profile.md#collect-another-trace) for uneven camera steps, late writes and [upload pacing](docs/rex-profile.md#checking-a-capped-flight). The test suite checks its clock arithmetic with synthetic traces.
- `tests/pose_profile.py` [matches marked camera positions to window samples](docs/pose-tracking.md). The optional Mac reader records numbers and timestamps only.
- `tests/rex_traffic.py` [measures the Mac server's built-in Tailscale traffic](docs/rex-traffic.md#measure-a-remote-flight) around a Rust flight. Its offline tests need neither Rex nor a network.
- `tests/terminal.py` runs `hubble-hd.lua` in a pty that plays the terminal. Pass `--rust` to run the [standalone Rust build](docs/rust-flight.md#try-it) instead. It checks every graphics command the saver sends, dismissal with a key or the optional Rust timer, and terminal restoration. It needs macOS or Linux. With `--stats` it also says what the saver cost, which is how the numbers in [What `hubble-hd` costs](docs/performance.md) were made.

| Path | What's there |
| --- | --- |
| `rust/terminal/src/bin/hubble-hd/` | The Rust renderer and terminal launcher |
| `savers/hubble.lua` | The saver in characters, for screensaver.rex |
| `lua/hubble/init.lua` | Registers the HD and character savers with screensaver.rex |
| `docs/galaxies.md`, `docs/galaxies/` | Pictures of each kind of galaxy, and the script that makes them |
| `rust/` | [Reusable Kitty encoder and terminal code shared by Hubble and Dusk](rust/README.md) |
| `docs/rust-flight.md` | [Rust flight, motion tests and slow-reader measurements](docs/rust-flight.md) |
| `docs/rust-field.md` | [Endless Rust field, Rex configuration and full-flight measurements](docs/rust-field.md) |
| `docs/rendering-plan.md` | [Rendering plan and current progress](docs/rendering-plan.md) |
| `docs/rendering-decisions.md` | [What we tried and why](docs/rendering-decisions.md), with [full-flight measurements](docs/flight-measurements.csv) |
| `docs/rendering.md` | [Performance comparisons](docs/rendering.md) and [ideas for adapting to load and battery power](docs/rendering.md#can-a-saver-adjust-while-it-runs) |
| `docs/performance.md` | What `hubble-hd` costs in processor, memory and data sent, and how to measure it again |

## License

[MIT](LICENSE)
