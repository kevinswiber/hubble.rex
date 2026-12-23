# hubble.rex

An endless zoom through a deep field of galaxies, after the Hubble Space Telescope's pictures of one. It is drawn in your terminal in real pixels, at up to 60 frames a second. Every big galaxy is painted when it comes, so no two are the same, and the view goes right through them.

https://github.com/user-attachments/assets/d624b16a-b14a-42e0-8d14-45f2f52dd9e4

*Rendered offline in Rust at 4K and shown here at 1440p60. The clip starts 7.5 seconds into `hubble-hd scene=field seed=101`.*

It is a screensaver for [Rex](https://www.superlogical.com/rex/docs) through [screensaver.rex](https://github.com/kevinswiber/screensaver.rex), and it also runs by hand in a terminal. There are two savers:

| Saver | Draws in | Needs |
| --- | --- | --- |
| `hubble-hd` | Pixels | The [Rust executable](docs/rust-field.md) or [LuaJIT](https://luajit.org), and a terminal with the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/), which Rex has |
| `hubble` | Characters | Only screensaver.rex |

[The kinds of galaxy](docs/galaxies.md) has pictures of all 17 kinds that `hubble-hd` paints.

The [Rust field](docs/rust-field.md) paints all 17 kinds on a changing course. It runs on its own or as the HD command in Rex. Existing configurations keep their LuaJIT or character saver. The [controlled flights](docs/rust-flight.md) and [experiment log](docs/rendering-decisions.md) cover jitter, compression and the costs of each approach.

None of this is a photograph. The program paints every galaxy itself. The project isn't affiliated with NASA, ESA, or STScI.

**Choosing an HD saver?** In [six Mac flights at 60 Hz](docs/rex-complete.md), Rust showed a [denser sky](docs/field-density.md), started moving about 0.4 seconds sooner than the original LuaJIT saver and used about 80% less peak saver memory. We saw fewer long gaps between window changes. Counting Hubble, the Rex server and the Mac app, Rust used 23.5% more CPU with raw shared images and 16.7% more with compressed ones.

## Requirements

For **Rust**, use a terminal with Kitty graphics. [Install through Clutch](docs/managed-install.md), [download a native ZIP](docs/install.md), or build `hubble-hd` with Rust, Cargo and a C compiler. The executable runs without LuaJIT, Lua FFI or a separate encoder library. Both Windows builds use the [Visual C++ runtime](docs/install.md#choose-the-host). The [field guide](docs/rust-field.md) covers setup and platform limits.

For the **LuaJIT** version, install LuaJIT and check your terminal and zlib.

- LuaJIT 2.1. See [Installing LuaJIT](#installing-luajit).
- A terminal with the Kitty graphics protocol. Rex for Mac and Rex for Windows are the ones it has been tested in. In a terminal without the protocol it says so and exits.
- zlib, to make the images small to send. macOS has it. On Windows the saver uses the one in [Git for Windows](https://git-scm.com/download/win), or a `zlib1.dll` beside LuaJIT or on the `PATH`. Without one it still runs, but slowly.

To use either saver as a screensaver:

- [Rex](https://www.superlogical.com/rex/docs) and [screensaver.rex](https://github.com/kevinswiber/screensaver.rex), on macOS or Windows.
- [clutch.rex](https://github.com/kevinswiber/clutch.rex) to install them, or a `require` in your own `init.lua`.

LuaJIT tests on 20 December 2026

| System | LuaJIT | Rex |
| --- | --- | --- |
| macOS on Apple silicon | 2.1, from Homebrew | Server 1.1.0-snapshot.3518 |
| Windows 11 on ARM64 | 2.1, from Scoop | Server 1.1.0-snapshot.3539, Rex for Windows 0.1.1-snapshot.897 |

The original LuaJIT version held about 60 frames a second on both at full detail. The Rust field has run in Rex on [Apple silicon](docs/rust-field.md#check-the-launcher-separately) and [Windows on ARM64](docs/windows.md). Linux and other terminals with Kitty graphics remain untested.

## Installing LuaJIT

On macOS, with [Homebrew](https://brew.sh):

```sh
brew install luajit
```

On Windows, with [Scoop](https://scoop.sh), in PowerShell:

```powershell
scoop install luajit
```

Check it with `luajit -v`. Any LuaJIT 2.1 will do, so one from another package manager is fine.

## Running it by hand

For Rust, run these commands from the checkout in a Rex pane on a Mac. Press a key or click to exit. Add `seed=3` to replay the example course.

```fish
cargo build --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd
./rust/target/release/hubble-hd scene=field
```

On a [Windows host](docs/windows.md) with a compatible Rex terminal, use PowerShell. Windows requires `trust=1` to skip the graphics probe. Start at 30 Hz.

```powershell
cargo build --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd
.\rust\target\release\hubble-hd.exe scene=field trust=1 fps=30
```

For LuaJIT, clone the repository and run the script in a Rex pane.

```sh
git clone https://github.com/kevinswiber/hubble.rex
luajit hubble.rex/hubble-hd.lua
```

A key or a click ends it. [Settings](#settings) follow the command as `name=value`:

```sh
luajit hubble.rex/hubble-hd.lua speed=2 wander=0 only=pair,ring
```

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

For the LuaJIT script, try `scale=0.5` first. It keeps the usual 60 fps target and the same zoom steps. The image is softer. To limit traffic further, pace the replacement images and lower the frame rate.

```fish
luajit hubble-hd.lua fps=24 scale=0.5 detail=0 mbps=8
```

The same settings work in `hubble.setup({ settings = { fps = 24, scale = 0.5, detail = 0, mbps = 8 } })`. They affect every viewer of the pane. If the terminal can edit images, Hubble sends large replacements in bands while the old sheet keeps moving. The flight keeps its speed, but a tight budget makes turns and fades less frequent. Leave out `mbps` if smooth fades matter more.

With LuaJIT, lowering `fps` alone mostly saves small commands that move images. [What the measurements show](docs/rendering.md) explains why. The Rust field sends a fresh image per update. See [rate and transfer controls](docs/rust-field.md#rate-and-transfer) for the trade-off.

## As a Rex screensaver

Install it on the host running screensaver.rex. For Rust, see the [managed Clutch preview](docs/managed-install.md) for automatic installation, follow the [ZIP instructions](docs/install.md) or [build the binary](docs/rust-field.md#run-it) and load the Lua module from that same checkout. You can [set the binary path directly](docs/rust-field.md#in-rex) or use the [Clutch example with a character fallback](docs/rust-field.md#use-a-local-build-with-clutch).

A remote viewer of this machine sees the same saver as a local viewer. For a [session hosted elsewhere](https://github.com/kevinswiber/screensaver.rex#sessions-on-other-hosts), screensaver.rex picks a portable Lua saver on idle. Include `"hubble"` among the selected names to make the character version eligible. Starting `hubble-hd` explicitly on another host needs the Rust executable or the script and LuaJIT at the configured paths there.

On Windows, read `%APPDATA%\rex` wherever this page says `~/.config/rex`.

### With clutch.rex

1. Set up [clutch.rex](https://github.com/kevinswiber/clutch.rex#installation) if you haven't. On Windows, follow its [Windows guide](https://github.com/kevinswiber/clutch.rex/blob/main/docs/windows.md).
2. Add a plugin spec in `~/.config/rex/plugins/screensaver.lua`. If you already have one for screensaver.rex, add the `dependencies` line and the lines that use `hubble` to it:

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

3. For a local Rust build, add the [Hubble spec](docs/rust-field.md#use-a-local-build-with-clutch) alongside this one before reloading. Otherwise the module looks for LuaJIT.
4. Reload your Rex config (`rex config reload`) and run **Plugins: Sync** from the command palette, or `rex do clutch_sync reload=true`.
5. Check **List Screensavers**. To try HD without waiting for idle, run the following in the target pane. Use `name=hubble` for the character saver.

   ```fish
   rex do screensaver_start name=hubble-hd
   ```

`hubble.savers()` returns the available savers in the form that screensaver.rex's `savers` option takes, and adds them to a table you pass it. `hubble.name()` is `"hubble-hd"` when you choose Rust or the module finds LuaJIT. Otherwise it returns `"hubble"`. To have it take turns with other savers, give `saver` a list.

```lua
opts.saver = { "dvd", "matrix", hubble.name() }
```

### Without a plugin manager

Clone both repositories, and load them from `~/.config/rex/init.lua`:

```lua
local src = os.getenv("HOME") .. "/src" -- on Windows, os.getenv("USERPROFILE")
for _, dir in ipairs({ src .. "/screensaver.rex", src .. "/hubble.rex" }) do
  package.path = dir .. "/lua/?.lua;" .. dir .. "/lua/?/init.lua;" .. package.path
end

local hubble = require("hubble")
require("screensaver").setup({
  idle_minutes = 5,
  saver = hubble.name(),
  savers = hubble.savers(),
})
```

Then reload your Rex config (`rex config reload`).

## Options

Call `hubble.setup()` without arguments to use the defaults.

| Option | Default | Description |
| --- | --- | --- |
| `rust` | Unset | Absolute path to the [Rust executable](docs/rust-field.md#in-rex) on the server. Takes precedence over `luajit` and starts `scene=field`. |
| `luajit` | Looked for | Path or command name for LuaJIT. `false` disables the LuaJIT launcher. |
| `settings` | `{}` | `hubble-hd`'s [settings](#settings) by name. |

With clutch.rex, give the plugin a spec of its own beside the one for screensaver.rex:

```lua
return {
  {
    "kevinswiber/hubble.rex",
    opts = {
      settings = { speed = 0.8, gas = 2.4, only = { "spiral", "pair", "ring" } },
    },
  },
  {
    "kevinswiber/screensaver.rex",
    dependencies = { "kevinswiber/hubble.rex" },
    -- opts as above
  },
}
```

Without a plugin manager, call `hubble.setup({ settings = { speed = 0.8 } })` before `hubble.savers()`.

An unknown setting or galaxy kind raises an error when the config loads. Clutch can catch that error and continue loading plugins. Check **Plugins: Status** and **List Screensavers** to see which command was registered.

Left to itself, the module looks for LuaJIT in every directory on the Rex server's `PATH`. Then it looks where Homebrew, MacPorts, and Nix put programs, in `/usr/bin`, and in `~/.local/bin`. On Windows it looks in Scoop's `shims` folder. If yours is somewhere else, name it with `luajit`.

## Settings

These are the **LuaJIT** defaults. All but `only` and `encoder` take a number. The [Rust field](docs/rust-field.md#settings) accepts the same visual controls, adds `format`, `adaptive` and an experimental [PNG8 placement delay](docs/rust-field.md#timing-png8-placements), and has its own sampling and transfer defaults.

| Setting | Default | Description |
| --- | --- | --- |
| `fps` | `60` | Target frames per second, rounded down and limited to 1 through 60. |
| `scale` | `1` | Fraction of each sheet's width and height to paint, limited to 0.25 through 1. At 0.5 Hubble paints a quarter as many samples and repeats each in a 2×2 block before compression. The terminal keeps the usual image dimensions. |
| `mbps` | `0` | Pace replacement uploads in decimal megabits per second. Zero or less turns pacing off. Positive values below 1 use 1. The initial field, star atlas and placement commands are outside this budget. One transfer can go at once. This can be a whole image. |
| `encoder` | `""` | Absolute path of a trusted [Rust encoder built for LuaJIT](rust/README.md#use-the-optional-luajit-bridge). Empty uses the built-in packer. |
| `speed` | `1` | How fast the view moves in. `2` is twice as fast. |
| `space` | `1` | How long the wait is between one lot of big galaxies and the next. `2` is twice as long. |
| `group` | `3` | How many big galaxies come together, at the most. |
| `pass_near`, `pass_far` | `0.5`, `0.6` | How near the view passes a big galaxy, at the nearest and at the farthest, in its own radii from its middle. Under `1` goes through its disk. |
| `wander` | `0.5` | How far the view's heading strays from the middle of the pane. At `0` everything comes out of the middle. At `1` it goes as far as the edges. |
| `hold`, `swing` | `30`, `10` | About how many seconds the view keeps one heading, and how many it takes to swing to the next. |
| `turn` | `1` | How fast the galaxies turn. `0` stops them. |
| `turn_at` | `0.07` | How large a galaxy is before it starts to turn: its radius, as a share of the pane's height. |
| `through` | `1` | What going through a big galaxy looks like. At `0` it only fades out as it nears. Above that it comes on faster until it is past, and its stars stream by. `2` is twice as many stars. |
| `enter` | `0.42` | How large a galaxy is when the view starts to go through it: its radius, as a share of the pane's height. |
| `gas` | `1.8` | How much of a galaxy's glowing gas goes by on the way through it, in curtains like an aurora's. `0` is none. |
| `relief` | `1` | How much the light in the middle of a big galaxy shows on its dust. `0` is none. |
| `companions` | `1` | How many small galaxies keep a big one company. `1` is up to three each, and `0` is none. |
| `novae` | `10` | How often a star blows up in a big galaxy and outshines the rest of it for a few seconds. `1` is about once a minute, `10` is about every six seconds, and `0` is never. |
| `detail` | `2` | How sharp a big galaxy is from close by: `0`, `1`, or `2`. Each step up takes more of the processor and of memory. `2` has all the pixels the pane has. |
| `crowd` | `1` | How many small, far galaxies there are. `2` is twice as many. |
| `stars` | `5` | How many of our own galaxy's stars are in the way. |
| `only` | All kinds | Only these [kinds of big galaxy](docs/galaxies.md), with commas between. In the module's `settings` it can also be a list. |
| `seed` | `0` | A number other than `0` gives the same show each time. |
| `trust` | `0` | `1` takes it that the terminal can show images without asking it. For a terminal that can, but doesn't say so. |

The `hubble` saver has no settings. The numbers at the top of [savers/hubble.lua](savers/hubble.lua) say how fast it goes and how full the field is.

## If it doesn't work

- **"This terminal doesn't say that it can show images."** The terminal has no Kitty graphics protocol, or doesn't answer when asked. If you know that it can show images, add `trust=1`. Otherwise use `hubble`.
- **"Hubble HD runs under LuaJIT, not Rex's own Lua."** screensaver.rex found `hubble-hd.lua` in its `screensavers` folder and ran it as a Lua saver. Take the copy out of that folder, and give screensaver.rex the savers from `hubble.savers()`, which start it with LuaJIT.
- **There is no saver named "hubble-hd".** Set the [`rust` or `luajit` option](#options) to the program's path and reload your Rex config.
- **You chose Rust but see LuaJIT or only the character saver.** [Check the module and executable paths](docs/rust-field.md#use-a-local-build-with-clutch). A successful `rex config check` can coexist with a Clutch setup error.
- **The saver opens and closes at once.** Run its command by hand in a Rex pane to see what it says. **List Screensavers** in the command palette shows the command.
- **It is slow, and says so when it ends.** It found no zlib. On Windows, install Git for Windows or put a `zlib1.dll` beside `luajit.exe`.
- **The Rex server uses a lot of CPU.** With the Rust field on a Mac, try [`format=shm-zlib`](docs/rex-transfers.md). Hubble does the compression. In the [45-second tests](docs/rex-complete.md), this cut server CPU by 65% and total CPU by 5.5% at the same resolution and 60 Hz. It takes more CPU in Hubble itself.
- **The saver uses too much of the processor.** To keep the Rust field at 60 Hz, try `scale=0.333`. In a [Mac comparison](docs/rex-profile.md#does-a-smaller-frame-help-in-the-full-field) that saved 4.3% CPU across Hubble and Rex. Try `fps=30` to paint fewer frames. The [adaptive setting](docs/rust-field.md#rate-and-transfer) can slow down when Hubble struggles to keep up, but it can't see CPU use inside Rex. With LuaJIT, try `detail=1` or `detail=0`.
- **It uses too much memory.** In the Rust field, try `detail=0`. In a [Mac comparison](docs/rex-profile.md#does-lower-detail-help-in-the-mac-app), Hubble's peak fell from 87 to 50 MiB. CPU across Hubble and Rex fell only 1.7%. Keep the default `detail=2` for finer stars.

## How it draws

The Rust field projects each galaxy at a fractional pixel position and sends one complete image per update. The [rendering notes](docs/rendering-decisions.md#why-port-the-field-first) explain how it prepares the next group while the current one moves.

In LuaJIT there are three sheets of galaxies, one behind another, and the nearer ones grow faster. A sheet is an image that the terminal keeps. Between uploads the saver tells the terminal which part of each sheet to show, a little less each time, which is the zoom. A crop that hasn't moved a whole pixel can be left alone. Before a sheet starts to look soft, a sharp one painted for where the zoom has got to takes its place.

Three more sheets in front are for going through a big galaxy. The galaxy moves on to one of them when it is near, and that one speeds up, as anything does that you are about to pass. The other two have the galaxy's glowing gas and its stars, which go by faster still.

The LuaJIT version paints each new galaxy a little at a time between frames. The Rust version prepares its detailed image on a background thread. Rex's own Lua only needs to pass the command and its arguments to screensaver.rex.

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
| `hubble-hd.lua` | The saver in pixels, a program for LuaJIT |
| `savers/hubble.lua` | The saver in characters, for screensaver.rex |
| `lua/hubble/init.lua` | The module that tells screensaver.rex about both |
| `docs/galaxies.md`, `docs/galaxies/` | Pictures of each kind of galaxy, and the script that makes them |
| `rust/` | [Reusable Kitty encoder, optional LuaJIT bridge and terminal code shared by Hubble and Dusk](rust/README.md) |
| `docs/rust-flight.md` | [Rust flight, motion tests and slow-reader measurements](docs/rust-flight.md) |
| `docs/rust-field.md` | [Endless Rust field, Rex configuration and full-flight measurements](docs/rust-field.md) |
| `docs/rendering-plan.md` | [Rendering plan and current progress](docs/rendering-plan.md) |
| `docs/rendering-decisions.md` | [What we tried and why](docs/rendering-decisions.md), with [full-flight measurements](docs/flight-measurements.csv) |
| `docs/rendering.md` | [Performance comparisons](docs/rendering.md) and [ideas for adapting to load and battery power](docs/rendering.md#can-a-saver-adjust-while-it-runs) |
| `docs/performance.md` | What `hubble-hd` costs in processor, memory and data sent, and how to measure it again |

## License

[MIT](LICENSE)
