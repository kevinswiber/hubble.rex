# Managed Hubble HD in Clutch

The example targets v0.4.0. Check [published releases](https://github.com/kevinswiber/hubble.rex/releases) before switching tags. If v0.4.0 is still in draft, keep [the v0.3.0 spec](https://github.com/kevinswiber/hubble.rex/blob/v0.3.0/examples/clutch/managed.lua). Existing local installations can keep using the [ZIP method](install.md).

Clutch installs the Rust executable. Rex runs the plugin with its built-in Lua. No separate Lua or LuaJIT installation is required.

## Install once per Rex server

Use a managed Git checkout of Hubble. Remove any competing local Hubble spec or manual Hubble package path from the configuration **after backing it up**. Keep the other screensavers and their options. On Windows provide PowerShell 7 (`pwsh`) on the Rex server's PATH and the matching Visual C++ runtime. On macOS the installer uses the system shell, curl, unzip, shasum and codesign.

Copy [managed.lua](../examples/clutch/managed.lua) to the Rex config's `plugins/hubble.lua`. The example pins the release tag so a branch update cannot silently change the binary selection. Add Hubble to the existing screensaver spec. For example, to start only Hubble HD after one minute while retaining the manual menu, use the following.

```lua
return {
  "kevinswiber/screensaver.rex",
  dependencies = { "kevinswiber/hubble.rex" },
  opts = function(_, opts)
    local hubble = require("hubble")
    opts.savers = hubble.savers(opts.savers)
    opts.saver = hubble.name()
    opts.idle_minutes = 1
    return opts
  end,
}
```

Reload the configuration and choose **Plugins: Install** or **Plugins: Sync**. If revision approval is enabled, review the tagged commit and build step in Clutch before proceeding. For an existing managed checkout use **Rebuild** if Clutch reports an assumed build. Check **Plugins: Status** and **List Screensavers**. Expect an absolute path under `rex/hubble/managed`, followed by `scene=field`. On Windows expect `fps=30 trust=1` as well. The Mac defaults to CPU. To try the GPU, replace the Mac settings with `{ gpu = 1 }`.

## Update and recover

**Upgrading from v0.3.0** keeps the same playback settings. After v0.4.0 is published, change the tag and update the plugin. To [run Hubble as a Rex block](rex-block.md) on a Mac, then add `block = true` to `opts` and update screensaver.rex to [6c8eb8e](https://github.com/kevinswiber/screensaver.rex/commit/6c8eb8e) or newer. Remove `block` before rolling back to an older build.

**Upgrading from v0.2.0** keeps the same playback settings by default. Change the tag and update the plugin before enabling [the battery cap](rust-field.md#automatic-battery-cap). Use `settings = { battery = 1 }` on Mac or `settings = { trust = 1, fps = 60, battery = 1 }` on Windows in the Hubble spec. A fixed rate of 30 Hz or less needs no cap. Remove the battery key before rolling back to an older build.

**Upgrading from v0.1.0 or its preview** requires a new executable. Set `tag = "v0.4.0"` and update [screensaver.rex](https://github.com/kevinswiber/screensaver.rex/commit/7a2183e45cbf7e4e61d5d5c1e122f51066abb409) to include the viewer observer. The next idle launch can then [pause when the last viewer leaves](install.md#when-the-last-viewer-leaves).

1. Save the working Clutch lockfile or record the current plugin commit. Change the tag in the spec to the next published version, reload, then use **Plugins: Update**. The build runs outside config load when the managed checkout changes.
2. On failure Clutch can withhold the plugin. Use **Plugins: Build** to retry a transient failure. A digest mismatch needs investigation. Never fix it by trusting the bytes just downloaded.
3. To roll back, restore the previous tag in the spec, reload, then restore the saved lockfile and use **Plugins: Restore** or select the old managed commit and rebuild. Reload and check the path. The old binary can be reused offline if the checkout and binary are cached. A missing checkout may still need Git access. Returning to a version before managed installs requires restoring the old spec.
4. If a cached executable is damaged, stop using it, move its entire digest directory aside, and rebuild. The installer never overwrites a cached executable.

The cache lives at `~/.local/share/rex/hubble/managed` or `%LOCALAPPDATA%/rex/hubble/managed`. A marker records only the host target. The checked-out pin selects the executable by SHA-256. Rollback changes that selection with the plugin revision. It leaves manual installs, their `current` links, and running processes alone. Keep old digest directories until you no longer need rollback.

## What is verified

The trusted plugin commit supplies the installer and the expected ZIP and binary hashes. Each build checks a cached binary or downloads the exact GitHub Release ZIP, checks it before extracting only the expected executable, verifies the executable and tries `--help` before moving it into place. New Mac installs also check the Developer ID team and identifier. Windows builds are unsigned. Ordinary config loads do no network access or hashing. Review the plugin revision and build command before trusting them. These checks do not protect against a malicious plugin revision or local modification after verification.
