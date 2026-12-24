# Hubble as a macOS screensaver

A prototype. It plays the [endless field](../docs/rust-field.md) as a native screensaver, with no terminal and no Rex. It needs macOS 14 or later, Rust and Xcode.

## Try it

Run these from the repository root. The first builds `Hubble.saver` for this Mac's processor, and the second plays it in a window for 30 seconds.

```fish
macos/build.sh
env HUBBLE_OPTIONS="seed=101" rust/target/macos/window rust/target/macos/Hubble.saver 30
```

To build and install it, run the following, then choose **Hubble** in **System Settings › Screen Saver**.

```fish
macos/build.sh --install
```

macOS keeps its screensaver host, `legacyScreenSaver`, running after you dismiss Hubble, and the host keeps the build it loaded. After a rebuild, dismiss the screensaver and end the host so that the next start loads the new one.

```fish
killall legacyScreenSaver
```

To remove it, choose another screensaver and delete `~/Library/Screen Savers/Hubble.saver`.

## Options

Choose **Options…** beside Hubble in **System Settings › Screen Saver**. The test window has the same button.

| Option | Default | What it does |
| --- | --- | --- |
| **Speed** | 1× | Camera speed, from 0.25× to 4×. |
| **Flight** | New each time | Starts a new flight each time, or repeats the one you number. The number is the [seed](../docs/rust-field.md), and the sheet shows the last one that played. |

A change restarts a flight that's already playing. macOS saves the options for each user on each Mac.

## How it works

| File | What it does |
| --- | --- |
| [HubbleView.swift](HubbleView.swift) | The view macOS loads. It owns a Metal layer, keeps the camera's clock and asks for a frame each time the display is ready for one. |
| [Options.swift](Options.swift) | The Options sheet, and how it saves the speed and seed. |
| [hubble.h](hubble.h) | The C interface between the view and the renderer. |
| [macos.rs](../rust/terminal/src/bin/hubble-hd/macos.rs) | A second root for the renderer's source, built as a static library. It catches panics so they can't take down the host. |
| [screen.rs](../rust/terminal/src/bin/hubble-hd/screen.rs) | Replays the `gpu=1` draw list onto the layer at the display's full resolution. |
| [window.swift](window.swift) | Plays the built bundle in a window. |

The view runs at up to 60 frames a second from a display link. If the link goes quiet, the host's own timer takes over. The camera holds still through any pause longer than a tenth of a second.

On macOS 27.2.1 the host played two full-size views on a single display, one hidden behind the other. The view keeps the newest flight for each display and stops the rest.

## See what it's doing

The view logs when it starts, every ten seconds while it plays, and when it stops.

```fish
/usr/bin/log stream --predicate 'subsystem == "dev.swiber.hubble.saver"'
```

## What's missing

- **More options.** The sheet covers speed and seed. `HUBBLE_OPTIONS` passes the other field settings, but it reaches only the test window, where it replaces the saved options.
- **A release build.** The bundle is signed ad hoc and built for one processor. Sharing it needs a universal build, a Developer ID signature and notarization.
- **Several displays.** Hubble plays on each one, but we've only tested a single display.
- **macOS 14 to 26.** On those versions Apple's host can [leave a dismissed screensaver running](https://github.com/AerialScreensaver/ScreenSaverMinimal). We haven't tested them.
