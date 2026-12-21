# hubble.rex

An endless zoom through a deep field of galaxies, after the Hubble Space Telescope's pictures of one. It is drawn in your terminal in real pixels, at up to 60 frames a second. Every big galaxy is painted when it comes, so no two are the same, and the view goes right through them.

https://github.com/user-attachments/assets/d5ec4b44-ccb5-47f8-8c08-d1fa2e3316df

It is a screensaver for [Rex](https://www.superlogical.com/rex/docs) through [screensaver.rex](https://github.com/kevinswiber/screensaver.rex), and it also runs by hand in a terminal. There are two savers:

| Saver | Draws in | Needs |
| --- | --- | --- |
| `hubble-hd` | Pixels | [LuaJIT](https://luajit.org) and a terminal with the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/), which Rex has |
| `hubble` | Characters | Only screensaver.rex |

[The kinds of galaxy](docs/galaxies.md) has pictures of all 17 kinds that `hubble-hd` paints.

There is also an [experimental Rust flight](docs/rust-flight.md). It runs without LuaJIT. Try a [fly-through](docs/rust-flight.md#fly-through-a-group-of-galaxies) or compare four ways to move a star field and one rotating spiral. The [experiment log](docs/rendering-decisions.md) covers jitter, compression and the costs of each approach. The two savers above still use their usual launchers.

None of this is a photograph. The program paints every galaxy itself. The project isn't affiliated with NASA, ESA, or STScI.

## Requirements

For `hubble-hd`:

- LuaJIT 2.1. See [Installing LuaJIT](#installing-luajit).
- A terminal with the Kitty graphics protocol. Rex for Mac and Rex for Windows are the ones it has been tested in. In a terminal without the protocol it says so and exits.
- zlib, to make the images small to send. macOS has it. On Windows the saver uses the one in [Git for Windows](https://git-scm.com/download/win), or a `zlib1.dll` beside LuaJIT or on the `PATH`. Without one it still runs, but slowly.

To use either saver as a screensaver:

- [Rex](https://www.superlogical.com/rex/docs) and [screensaver.rex](https://github.com/kevinswiber/screensaver.rex), on macOS or Windows.
- [clutch.rex](https://github.com/kevinswiber/clutch.rex) to install them, or a `require` in your own `init.lua`.

Tested on 2026-12-20:

| System | LuaJIT | Rex |
| --- | --- | --- |
| macOS on Apple silicon | 2.1, from Homebrew | Server 1.1.0-snapshot.3518 |
| Windows 11 on ARM64 | 2.1, from Scoop | Server 1.1.0-snapshot.3539, Rex for Windows 0.1.1-snapshot.897 |

The original LuaJIT version held about 60 frames a second on both at full detail. The [new measurements](docs/rendering.md) cover macOS only. Linux, and other terminals with the protocol such as Kitty and Ghostty, should work and haven't been tried.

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

Clone the repository and run the saver in a Rex pane:

```sh
git clone https://github.com/kevinswiber/hubble.rex
luajit hubble.rex/hubble-hd.lua
```

A key or a click ends it. [Settings](#settings) follow the command as `name=value`:

```sh
luajit hubble.rex/hubble-hd.lua speed=2 wander=0 only=pair,ring
```

### Over a slower connection

Try `scale=0.5` first. It keeps the usual 60 fps target and the same zoom steps. The image is softer. To limit traffic further, pace the replacement images and lower the frame rate.

```fish
luajit hubble-hd.lua fps=24 scale=0.5 detail=0 mbps=8
```

The same settings work in `hubble.setup({ settings = { fps = 24, scale = 0.5, detail = 0, mbps = 8 } })`. They affect every viewer of the pane. If the terminal can edit images, Hubble sends large replacements in bands while the old sheet keeps moving. The flight keeps its speed, but a tight budget makes turns and fades less frequent. Leave out `mbps` if smooth fades matter more.

Lowering `fps` alone mostly saves small commands that move images. [What the measurements show](docs/rendering.md) explains why, how the budget works and when the optional Rust encoder helps.

## As a Rex screensaver

Install it on the machine you sit at, which is where screensaver.rex runs.

A remote viewer of this machine sees the same saver as a local viewer. For a [session hosted elsewhere](https://github.com/kevinswiber/screensaver.rex#sessions-on-other-hosts), screensaver.rex picks a portable Lua saver on idle. Include `"hubble"` among the selected names to make the character version eligible. Starting `hubble-hd` explicitly on another host needs its script and LuaJIT at the configured paths there.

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
4. Try it without waiting for idle:

   ```sh
   rex do screensaver_start name=hubble-hd
   ```

`hubble.savers()` returns both savers in the form that screensaver.rex's `savers` option takes, and adds them to a table you pass it. `hubble.name()` is `"hubble-hd"` where LuaJIT is installed and `"hubble"` where it isn't, so one config works on every machine. To have it take turns with other savers, give `saver` a list:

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

The module takes two options. Neither is needed.

| Option | Default | Description |
| --- | --- | --- |
| `luajit` | Looked for | The LuaJIT that runs `hubble-hd`: its path, or a name your shell can find. `false` does without `hubble-hd`. |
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

A setting that doesn't exist, or a kind of galaxy that doesn't, is an error when the config loads. With clutch.rex it shows in **Plugins: Status**, and the saver runs with its defaults.

Left to itself, the module looks for LuaJIT in every directory on the Rex server's `PATH`. Then it looks where Homebrew, MacPorts, and Nix put programs, in `/usr/bin`, and in `~/.local/bin`. On Windows it looks in Scoop's `shims` folder. If yours is somewhere else, name it with `luajit`.

## Settings

These are `hubble-hd`'s. All but `only` and `encoder` take a number.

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
- **There is no saver named "hubble-hd".** The module didn't find LuaJIT. Set the [`luajit`](#options) option to its path and reload your Rex config.
- **The saver opens and closes at once.** Run its command by hand in a Rex pane to see what it says. **List Screensavers** in the command palette shows the command.
- **It is slow, and says so when it ends.** It found no zlib. On Windows, install Git for Windows or put a `zlib1.dll` beside `luajit.exe`.
- **It uses too much of the processor.** Try `detail=1`, or `detail=0`.

## How it draws

There are three sheets of galaxies, one behind another, and the nearer ones grow faster. A sheet is an image that the terminal keeps. Between uploads the saver tells the terminal which part of each sheet to show, a little less each time, which is the zoom. A crop that hasn't moved a whole pixel can be left alone. Before a sheet starts to look soft, a sharp one painted for where the zoom has got to takes its place.

Three more sheets in front are for going through a big galaxy. The galaxy moves on to one of them when it is near, and that one speeds up, as anything does that you are about to pass. The other two have the galaxy's glowing gas and its stars, which go by faster still.

Painting a new galaxy takes time. It runs a little at a time between frames, which is why this needs LuaJIT. Rex's own Lua is many times too slow for it.

## Development

```sh
tests/run.sh
stylua --check . && luacheck .
```

- `tests/module_spec.lua` tests the module under LuaJIT, Lua, and Rex's own Lua.
- `tests/render_spec.lua` checks scaling, empty layers and buffer sizes without starting a terminal.
- `tests/flight_profile.py` [checks a saved Rust trace](docs/rex-profile.md#collect-another-trace) for uneven camera steps and late writes. The test suite checks its clock arithmetic with synthetic traces.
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
| `docs/rendering-plan.md` | [Rendering plan and current progress](docs/rendering-plan.md) |
| `docs/rendering-decisions.md` | [What we tried and why](docs/rendering-decisions.md), with [full-flight measurements](docs/flight-measurements.csv) |
| `docs/rendering.md` | [Performance comparisons](docs/rendering.md) and [ideas for adapting to load and battery power](docs/rendering.md#can-a-saver-adjust-while-it-runs) |
| `docs/performance.md` | What `hubble-hd` costs in processor, memory and data sent, and how to measure it again |

## License

[MIT](LICENSE)
