# Install Hubble HD from a ZIP

The ZIP contains a standalone Rust screensaver, the matching Rex plugin, a character saver and a Clutch example. You can run it without a compiler, LuaJIT, Python or a source checkout. Use a terminal with Kitty graphics. For an idle screensaver, install [screensaver.rex](https://github.com/kevinswiber/screensaver.rex) on the machine that runs the pane.

## Optional battery cap

With v0.3.0, add `battery=1` to the command line or `battery = 1` to the Hubble plugin’s `settings` table. This caps playback at 30 Hz while the Mac or Windows host runs on battery and restores the configured rate on AC. Lower rates stay in effect. The Windows example already uses 30 Hz, so a higher AC rate requires changing `fps` as well. Keep `trust = 1` on Windows.

## Optional Rex block

With v0.4.0 on a Mac, Hubble can run as its own kind of Rex block. Rex then tells it to hold frames when nobody has its terminal open. Uncomment `block = true` in the Clutch example, or add it to your `setup` call. It is off by default and not available on Windows. See [Run Hubble as a Rex block](https://github.com/kevinswiber/hubble.rex/blob/v0.4.0/docs/rex-block.md).

## When the last viewer leaves

With a compatible screensaver.rex watcher, a new Hubble HD idle flight pauses after ten seconds without an attached Rex app. The last image stays in place. Reconnecting resumes the camera. A hidden app can stay attached. Set `pause_unseen = false` in screensaver.rex to keep playing. Manual launches and `sessions = "all"` are unaffected. Both the Rust binary and its Lua registration must support pausing. The v0.1.0 binary keeps rendering.

## Choose the host

Choose the archive for the machine that will run Hubble. An iPad viewing a Mac session uses the Mac binary. The folder name includes the source revision and Rust target. `BUILD.txt` gives the full revision.

| Target | Host |
| --- | --- |
| `aarch64-apple-darwin` | Mac with Apple silicon |
| `x86_64-apple-darwin` | Intel Mac |
| `x86_64-pc-windows-msvc` | Windows x64 |
| `aarch64-pc-windows-msvc` | Windows on ARM64 |

The Windows build needs the Microsoft Visual C++ v14 runtime. If Windows reports a missing `VCRUNTIME140.dll`, install the **ARM64** or **x64** package matching the executable from [Microsoft's Visual C++ Redistributable downloads](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170) and try again.

Use a build from a source you trust. Compare the ZIP's SHA-256 with the supplied checksum. On a Mac use `shasum -a 256` on the ZIP. In PowerShell use `Get-FileHash -Algorithm SHA256`. Extract the ZIP into a new directory and keep the whole versioned folder together. Leave your current installation in place until you have tried the new one.

Check the release notes for the exact ZIP's signing and notarization status. Local Mac builds can have an ad-hoc signature. A Developer ID signature alone does not establish notarization. Gatekeeper may block an unnotarized download even when its checksum matches. Windows builds through v0.4.0 are unsigned. If the OS blocks a download, build the reviewed source locally instead of disabling security checks.

On macOS, from the directory containing the ZIP and its matching checksum, replace `NAME` with the complete archive filename including `.zip`. Stop if verification fails.

```fish
shasum -a 256 -c NAME.sha256
```

In PowerShell, use the same filename convention.

```powershell
$zip = 'NAME'
$expected = (Get-Content -LiteralPath "$zip.sha256" -Raw).Trim()
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash
if ($expected -ne "$hash  $zip") { throw 'Checksum or filename mismatch' }
```

## Try the field

Open a Rex pane in the extracted folder. On a Mac, run the following.

```fish
./bin/hubble-hd scene=field seed=3 --stats
```

In Rex for Windows, use PowerShell. Windows needs `trust=1` to skip the graphics probe. Only set it in a terminal you know supports Kitty graphics.

```powershell
.\bin\hubble-hd.exe scene=field trust=1 fps=30 seed=3 --stats
```

Press a key or click after half a second to dismiss. The seed repeats the course. Omit it for a new course each time. Use `--help` for the full settings list. With no arguments the executable runs the original single-galaxy study.

On a Mac build packaged with GPU support, add `gpu=1` to try accelerated painting. CPU painting remains the default. The GPU uses extra memory and does not reduce the volume of terminal graphics sent to remote viewers. Windows packages are CPU-only.

## Select an installed version

Extract the versioned folder under the directory for your host below. Replace `FOLDER` with its name. These first-install commands create a stable path used by the packaged Clutch example. Stop if `current` already exists.

```fish
cd ~/.local/share/rex/hubble
test -x FOLDER/bin/hubble-hd; and ln -sh FOLDER current
```

```powershell
Set-Location "$env:LOCALAPPDATA\rex\hubble"
if (!(Test-Path FOLDER/bin/hubble-hd.exe -PathType Leaf)) { throw 'Missing binary' }
New-Item -ItemType Junction -Path current -Target (Resolve-Path FOLDER).Path
```

## Add it to Rex

**With [Clutch](https://github.com/kevinswiber/clutch.rex)**, copy `examples/clutch/hubble.lua` from the extracted folder to `plugins/hubble.lua` in your Rex configuration directory. If that file already exists, merge the changes. The packaged example uses the link above. For a custom location, set `checkout` to the absolute path containing `bin`. To opt in on a GPU-capable Mac, replace the settings line with `settings = { gpu = 1 },`.

In your screensaver plugin spec, keep `"kevinswiber/hubble.rex"` in `dependencies` and add Hubble to the list of savers inside the existing `opts` function. To select Hubble for idle playback, set `opts.saver = hubble.name()` and choose a delay such as `opts.idle_minutes = 1`.

```lua
local hubble = require("hubble")
opts.savers = hubble.savers(opts.savers)
```

**Without Clutch**, put the following before your existing `screensaver.setup` call. Change the folder first. This assumes `screensaver.rex` is already on the Lua search path.

```lua
local root = "/absolute/path/to/hubble.rex"
package.path = root .. "/lua/?/init.lua;" .. package.path
local windows = package.config:sub(1, 1) == "\\"
local hubble = require("hubble").setup({
  rust = root .. (windows and "/bin/hubble-hd.exe" or "/bin/hubble-hd"),
  settings = windows and { trust = 1, fps = 30 } or nil,
})
```

Use `savers = hubble.savers()` in the setup table, or `hubble.savers(existing_savers)` to extend your current table. Keep your existing idle selection or use `saver = hubble.name()`.

### Verify the selection

Run `rex config check` and resolve any errors before `rex config reload`. Check **Plugins: Status** if using Clutch. In **List Screensavers**, verify that `hubble-hd` starts with the absolute path of the new binary and `scene=field`. The Windows example adds `fps=30 trust=1`. Try `rex do screensaver_start name=hubble-hd` in the intended pane.

The Clutch example keeps `hubble`, the character saver, available if Rust setup fails. Clutch can report plugin errors even when the overall config check succeeds. If the binary passes the path check but will not start, try the standalone command above.

### Update or roll back

Extract each version into a separate folder. Test the new executable directly first. Record the old link target. From the same parent directory, confirm `current` is a symbolic link on Mac or a junction on Windows. If it is an ordinary directory, stop. On Mac use `ln -sfn NEW_FOLDER current`. In PowerShell rename the junction with `Rename-Item current previous` (choose an unused name), then repeat the junction command with the new folder. Check and reload Rex and verify the command as above. To roll back, point the link at the old folder and reload. Leave versioned folders intact while any old process is running. To return to a LuaJIT installation, restore its original plugin and settings. The native package omits the LuaJIT script.
