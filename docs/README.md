# Hubble HD guides

## Install and run

- [Install with Clutch](managed-install.md) for automatic downloads, upgrades and rollback in Rex.
- [Install a native ZIP](install.md) for a manual setup on macOS or Windows.
- [Run from source and tune the flight](rust-field.md) with camera, galaxy and rendering settings.
- [View over a slower connection](remote-viewing.md) with starting points for iPhone and iPad.
- [Try the native macOS screensaver](../macos/README.md), a prototype that needs neither Rex nor a terminal.
- [Explore all 17 galaxy types](galaxies.md) and choose which ones to fly through.

The [older LuaJIT script](luajit.md) has a separate guide and may be deprecated soon.

## Develop and release

Start with the [development guide](development.md) for the source map, build commands and tests. See the [native release checklist](native-release.md) for packaging, signing and verification.

## Investigate performance

| Question | Start here |
| --- | --- |
| Why does the renderer work this way? | [Rendering decisions](rendering-decisions.md) and [controlled flights](rust-flight.md) |
| Does an unseen saver keep drawing? | [Idle sessions and viewer visibility](unseen.md) |
| How should we compare AC and battery use? | [Energy measurements and trial design](energy.md) |
| Where does the CPU time go? | [Full flights in Rex](rex-complete.md) and [profiling](rex-profile.md) |
| When does GPU painting help? | [GPU trial](gpu-trial.md) and [pipeline measurements](gpu-pipeline.md) |
| How can Hubble respond to load? | [Backpressure](field-pressure.md) and [adaptive controls](rust-field.md#rate-and-transfer) |
| Why might remote playback stutter? | [Traffic](rex-traffic.md), [frame timing](pose-tracking.md) and [preloaded clips](tablet-motion.md) |

The reports link to their measurements. Browse [all CSV data](data/) to work with the original numbers.
