# Developing Hubble HD

Run these commands from the repository root. See [the README](../README.md#running-it-by-hand) for a local release build.

## Build a native ZIP

Run `python3 tools/package.py` from a clean Git checkout on the target machine. On Windows use `python tools/package.py`. The [packager](../tools/package.py) uses the Python standard library, Git and the native Rust build tools. It builds with `--locked`, checks that the executable starts, and writes a versioned ZIP and SHA-256 file under `rust/target/dist/`. It refuses to overwrite existing outputs.

The ZIP includes the [installation guide](install.md), the executable, Rex module, character saver, Clutch example, revision and dependency notices. The packager checks the ARM64 or x64 header for the selected platform and runs the extracted binary from a temporary folder. See the [native release checklist](native-release.md) for Developer ID signing, notarization and distribution checks.

## Tests

```fish
tests/run.sh
stylua --check . && luacheck .
cargo test --locked --workspace --all-features --manifest-path rust/Cargo.toml
```

- `tests/module_spec.lua` checks the launcher with the available Lua runtimes, including Rex’s built-in Lua.
- `tests/render_spec.lua` checks scaling, empty layers and buffer sizes without starting a terminal.
- `tests/flight_profile.py` [checks a saved Rust trace](rex-profile.md#collect-another-trace) for uneven camera steps, late writes and [upload pacing](rex-profile.md#checking-a-capped-flight). The test suite checks its clock arithmetic with synthetic traces.
- `tests/pose_profile.py` [matches marked camera positions to window samples](pose-tracking.md). The optional Mac reader records numbers and timestamps only.
- `tests/rex_traffic.py` [measures the Mac server's built-in Tailscale traffic](rex-traffic.md#measure-a-remote-flight) around a Rust flight. Its offline tests need neither Rex nor a network.
- `tests/run.sh --rust` checks the release build in a simulated terminal on macOS or Linux. It includes [the pause regression](../tests/pause.py) for resize, camera continuity and dismissal. For a single run with timing and resource measurements, use `python3 tests/terminal.py --rust --stats scene=field`. See the [terminal checks](rust-flight.md#check-the-output).

| Path | What's there |
| --- | --- |
| `rust/terminal/src/bin/hubble-hd/` | The Rust renderer and terminal launcher |
| `macos/` | [Prototype macOS screensaver](../macos/README.md) that shares the Rust renderer |
| `savers/hubble.lua` | The saver in characters, for screensaver.rex |
| `lua/hubble/init.lua` | Registers the HD and character savers with screensaver.rex |
| `docs/galaxies.md`, `docs/galaxies/` | Pictures of each kind of galaxy, and the script that makes them |
| `rust/` | [Reusable Kitty encoder and terminal code shared by Hubble and Dusk](../rust/README.md) |
| `docs/rust-flight.md` | [Rust flight, motion tests and slow-reader measurements](rust-flight.md) |
| `docs/rust-field.md` | [Endless Rust field, Rex configuration and full-flight measurements](rust-field.md) |
| `docs/rendering-plan.md` | [Rendering plan and current progress](rendering-plan.md) |
| `docs/rendering-decisions.md` | [What we tried and why](rendering-decisions.md), with [full-flight measurements](data/flight-measurements.csv) |
| `docs/rendering.md` | [Performance comparisons](rendering.md) and [ideas for adapting to load and battery power](rendering.md#can-a-saver-adjust-while-it-runs) |
| `docs/performance.md` | What `hubble-hd` costs in processor, memory and data sent, and how to measure it again |
