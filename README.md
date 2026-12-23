# hubble.rex

Hubble HD is a Rust screensaver for [Rex](https://www.superlogical.com/rex/docs) and a standalone program for terminals with [Kitty graphics](https://sw.kovidgoyal.net/kitty/graphics-protocol/). Fly through an endless field of galaxies at up to 60 frames a second. Hubble paints each galaxy as you approach it, right down to the dust lanes and stars you pass on the way through.

https://github.com/user-attachments/assets/d624b16a-b14a-42e0-8d14-45f2f52dd9e4

*Rendered offline in Rust at 4K and shown here at 1440p60. The clip starts 7.5 seconds into `hubble-hd scene=field seed=101`.*

## Get started

The `hubble-hd` executable is written in Rust. Rex uses its built-in Lua to launch it.

- **In Rex**, [install with Clutch](docs/managed-install.md) on the Mac or Windows host running [screensaver.rex](https://github.com/kevinswiber/screensaver.rex). Clutch downloads the matching Rust executable and verifies its checksum.
- **In a terminal**, [download a native ZIP](docs/install.md) or [build from source](#running-it-by-hand). Windows also needs the [Visual C++ runtime](docs/install.md#choose-the-host).

> Note: An older [LuaJIT version](docs/luajit.md) is still available but may be deprecated soon.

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

For remote viewing, see [Hubble HD over a slower connection](docs/remote-viewing.md) for iPhone and iPad settings and ways to reduce traffic.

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

Browse the [documentation](docs/README.md) or see the [development guide](docs/development.md) for tests, packaging and a map of the source code.

## License

[MIT](LICENSE)
