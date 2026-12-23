# Hubble HD with LuaJIT

**Running the Rust executable `hubble-hd`?** Skip this guide. You don’t need LuaJIT.

This guide covers the original [hubble-hd.lua](../hubble-hd.lua) renderer. Existing installations can keep using it. For a new installation, start with [Hubble HD in Rust](../README.md).

## Requirements

- LuaJIT 2.1. See [Installing LuaJIT](#installing-luajit).
- A terminal with the Kitty graphics protocol. Rex for Mac and Rex for Windows are the ones it has been tested in. In a terminal without the protocol it says so and exits.
- zlib, to make the images small to send. macOS has it. On Windows the saver uses the one in [Git for Windows](https://git-scm.com/download/win), or a `zlib1.dll` beside LuaJIT or on the `PATH`. Without one it still runs, but slowly.

LuaJIT tests on 20 December 2026

| System | LuaJIT | Rex |
| --- | --- | --- |
| macOS on Apple silicon | 2.1, from Homebrew | Server 1.1.0-snapshot.3518 |
| Windows 11 on ARM64 | 2.1, from Scoop | Server 1.1.0-snapshot.3539, Rex for Windows 0.1.1-snapshot.897 |

The original LuaJIT version held about 60 frames a second on both at full detail.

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

For the LuaJIT script, try `scale=0.5` first. It keeps the usual 60 fps target and the same zoom steps. The image is softer. To limit traffic further, pace the replacement images and lower the frame rate.

```fish
luajit hubble.rex/hubble-hd.lua fps=24 scale=0.5 detail=0 mbps=8
```

The same settings work in `hubble.setup({ settings = { fps = 24, scale = 0.5, detail = 0, mbps = 8 } })`. They affect every viewer of the pane. If the terminal can edit images, Hubble sends large replacements in bands while the old sheet keeps moving. The flight keeps its speed, but a tight budget makes turns and fades less frequent. Leave out `mbps` if smooth fades matter more.

With LuaJIT, lowering `fps` alone mostly saves small commands that move images. [What the measurements show](rendering.md) explains why. The Rust field sends a fresh image per update. See [rate and transfer controls](rust-field.md#rate-and-transfer) for the trade-off.

## As a Rex screensaver

Install [screensaver.rex](https://github.com/kevinswiber/screensaver.rex) and LuaJIT on the Rex server. Leave the `rust` option unset. With Clutch, use the screensaver spec below on its own and omit the managed or local Rust spec. If you're switching back, see [how to restore discovery](rust-field.md#update-or-switch-back).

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

3. Reload your Rex config (`rex config reload`) and run **Plugins: Sync** from the command palette, or `rex do clutch_sync reload=true`.
4. Check **List Screensavers**. To try HD without waiting for idle, run the following in the target pane. Use `name=hubble` for the character saver.

   ```fish
   rex do screensaver_start name=hubble-hd
   ```

`hubble.savers()` returns the available savers in the form that screensaver.rex's `savers` option takes, and adds them to a table you pass it. `hubble.name()` is `"hubble-hd"` when you choose Rust or the module finds LuaJIT. Otherwise it returns `"hubble"`. To have it take turns with other savers, give `saver` a list.

```lua
opts.saver = { "dvd", "matrix", hubble.name() }
```

### Without a plugin manager

Clone screensaver.rex and hubble.rex into your home directory’s `src` folder, and load them from `~/.config/rex/init.lua`:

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
| `rust` | Unset | Absolute path to the [Rust executable](rust-field.md#in-rex) on the server. Takes precedence over `luajit` and starts `scene=field`. |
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

These are the **LuaJIT** defaults. All but `only` and `encoder` take a number. The [Rust field](rust-field.md#settings) accepts the same visual controls, adds `format`, `adaptive` and an experimental [PNG8 placement delay](rust-field.md#timing-png8-placements), and has its own sampling and transfer defaults.

| Setting | Default | Description |
| --- | --- | --- |
| `fps` | `60` | Target frames per second, rounded down and limited to 1 through 60. |
| `scale` | `1` | Fraction of each sheet's width and height to paint, limited to 0.25 through 1. At 0.5 Hubble paints a quarter as many samples and repeats each in a 2×2 block before compression. The terminal keeps the usual image dimensions. |
| `mbps` | `0` | Pace replacement uploads in decimal megabits per second. Zero or less turns pacing off. Positive values below 1 use 1. The initial field, star atlas and placement commands are outside this budget. One transfer can go at once. This can be a whole image. |
| `encoder` | `""` | Absolute path of a trusted [Rust encoder built for LuaJIT](#use-the-optional-luajit-bridge). Empty uses the built-in packer. |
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
| `only` | All kinds | Only these [kinds of big galaxy](galaxies.md), with commas between. In the module's `settings` it can also be a list. |
| `seed` | `0` | A number other than `0` gives the same show each time. |
| `trust` | `0` | `1` takes it that the terminal can show images without asking it. For a terminal that can, but doesn't say so. |

The `hubble` saver has no settings. The numbers at the top of [savers/hubble.lua](../savers/hubble.lua) say how fast it goes and how full the field is.

## If it doesn't work

- **"This terminal doesn't say that it can show images."** The terminal has no Kitty graphics protocol, or doesn't answer when asked. If you know that it can show images, add `trust=1`. Otherwise use `hubble`.
- **"Hubble HD runs under LuaJIT, not Rex's own Lua."** screensaver.rex found `hubble-hd.lua` in its `screensavers` folder and ran it as a Lua saver. Take the copy out of that folder, and give screensaver.rex the savers from `hubble.savers()`, which start it with LuaJIT.
- **There is no saver named "hubble-hd".** Set the [`rust` or `luajit` option](#options) to the program's path and reload your Rex config.
- **The saver opens and closes at once.** Run its command by hand in a Rex pane to see what it says. **List Screensavers** in the command palette shows the command.
- **It is slow, and says so when it ends.** It found no zlib. On Windows, install Git for Windows or put a `zlib1.dll` beside `luajit.exe`.
- **High CPU usage.** Try `detail=1` or `detail=0`.

## Use the optional LuaJIT bridge

The original script can use a [Rust library](../rust/README.md#use-the-optional-luajit-bridge) to encode images. The standalone Rust executable already includes its own encoder.

On macOS, build and try the library from the repository root.

```fish
cargo build --locked --release --manifest-path rust/Cargo.toml -p rex-saver --features luajit
set encoder "$PWD/rust/target/release/librex_saver.dylib"
luajit hubble-hd.lua encoder="$encoder"
```

The same absolute path goes in `settings.encoder` in Hubble's Lua module. Only load a library you built or trust. With this setting absent, Hubble uses its usual LuaJIT packer. A bad path or incompatible library raises an error. There is no automatic library search. The expected Linux and Windows filenames are `librex_saver.so` and `rex_saver.dll`. Those builds have not been tested here.

To test the library, run these commands in the same shell.

```fish
luajit tests/encode.lua "$encoder"
python3 tests/terminal.py --check-motion --stats seed=3 encoder="$encoder"
python3 tests/terminal.py --frame-edits --check-motion --stats --pane 320x80x8x18 seed=3 scale=0.5 mbps=8 encoder="$encoder"
```

## How it draws

In LuaJIT there are three sheets of galaxies, one behind another, and the nearer ones grow faster. A sheet is an image that the terminal keeps. Between uploads the saver tells the terminal which part of each sheet to show, a little less each time, which is the zoom. A crop that hasn't moved a whole pixel can be left alone. Before a sheet starts to look soft, a sharp one painted for where the zoom has got to takes its place.

Three more sheets in front are for going through a big galaxy. The galaxy moves on to one of them when it is near, and that one speeds up, as anything does that you are about to pass. The other two have the galaxy's glowing gas and its stars, which go by faster still.

The LuaJIT version paints each new galaxy a little at a time between frames.

## Comparing the renderers

In [six Mac flights at 60 Hz](rex-complete.md), Rust showed a [denser sky](field-density.md), started moving about 0.4 seconds sooner than the original LuaJIT saver and used about 80% less peak saver memory. We saw fewer long gaps between window changes. Counting Hubble, the Rex server and the Mac app, Rust used 23.5% more CPU with raw shared images and 16.7% more with compressed ones.
