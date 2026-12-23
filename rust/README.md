# Terminal screensavers in Rust

[Dusk](terminal/examples/dusk.rs) and the [endless Hubble field](../docs/rust-field.md) are standalone commands. Both use the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/). Neither needs Rex or LuaJIT. Hubble also includes [controlled flights](../docs/rust-flight.md) for comparing motion and transfer costs.

| Package | What another saver can reuse |
| --- | --- |
| [`rex-saver`](src/lib.rs) | The encoder writes zlib or PNG uploads, edits, placements and deletes to any `std::io::Write`. It also has an optional bridge for [LuaJIT Hubble](../README.md). |
| [`saver-terminal`](terminal/src/lib.rs) | The terminal session, graphics checks, elapsed clock, resize, wake handling and an optional [two-rate controller](terminal/src/cadence.rs). The saver supplies its own scene and decides when to send images. |

## Try Dusk

With Rust, Cargo and a C compiler installed, run Dusk from this repository’s root in a pane that supports Kitty graphics.

```fish
cargo run --locked --release --manifest-path rust/Cargo.toml --example dusk
```

Press a key or click to quit after the first half second. Dusk assumes graphics support. It uploads a landscape once and pans over it at 24 fps. Only the crop changes. Compare this with Hubble, where the galaxies also turn, brighten and fade, so it needs fresh pixels.

For [screensaver.rex](https://github.com/kevinswiber/screensaver.rex#any-terminal-program), add a command to the existing saver table on the host that runs it. Use the absolute path of the built example on that host.

```lua
opts.savers.dusk = {
  title = "Dusk",
  command = { "/path/to/hubble.rex/rust/target/release/examples/dusk" },
}
```

Dusk and Hubble use Crossterm through `saver-terminal`. A command saver owns its terminal and handles its own keys. The plugin's watcher can also close its pane.

## Use it from another Rust saver

Both packages are local and unpublished. If the two checkouts are siblings, the consuming project can [choose its own import name](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#renaming-dependencies-in-cargotoml) in `Cargo.toml`. Hubble and Dusk import the encoder as `kitty_graphics`. Keeping its package name preserves the library filenames used by existing LuaJIT installations.

```toml
[dependencies]
kitty-graphics = { package = "rex-saver", path = "../hubble.rex/rust" }
# Include this dependency if the saver also needs a terminal loop.
saver-terminal = { path = "../hubble.rex/rust/terminal" }
```

See [Dusk's `main`](terminal/examples/dusk.rs) for a complete loop. Pass `false` to `saver_terminal::run` to check for graphics on Unix. Passing `true` assumes a compatible terminal. `Clock::tick` yields the elapsed time and current dimensions, skips missed deadlines and returns `None` on dismissal. Use the encoder on its own when another program already manages the terminal.

After `tick`, use `Clock::scheduled()` for a pose that follows the intended cadence. At 60 Hz, wake-ups at 18 and 34 ms correspond to nominal times of 16.67 and 33.33 ms. A later wake at 70 ms skips the expired 50 ms pose and gives you 66.67 ms. Keep using actual elapsed time for input, timeouts and byte budgets. Hubble [starts its camera when the first frame is ready](../docs/rendering-decisions.md#which-clock-should-drive-the-camera).

For a saver that repaints the whole image, `Cadence::new(clock.period())` can [adapt to sustained pressure](../docs/rendering-decisions.md#when-should-the-rate-change). Call `due` on each tick to decide whether to update the frame. Use `observe` to report actual work or a missed deadline and `reset_samples` on resize. Keep servicing input and cleanup while omitting a frame. This controller uses elapsed durations and needs no Rex APIs.

If the scene can do less work, chain `with_lighter_frames(fade_duration)` on the controller. Call `observe_budgeted(elapsed, work, charge)` instead of `observe`. Pass the longer overlapping stage as `Some(duration)` or `None` for a missed result. The charge is the transfer time at the configured byte rate, or `Duration::ZERO` without a cap. `Adjustment::Work` starts a transition. Sample `reduction(elapsed)` for every new image, from 0 to 1 of the optional work to omit. The scene decides what can disappear. [Hubble fades a stable subset of distant galaxies](../docs/field-pressure.md#how-the-transition-works). `Adjustment::Rate` changes the interval.

If the saver also paces uploads, use `Cadence::interval()` after `observe`. Schedule the next upload at the later of the previous target plus that interval and the time the bytes allow. Allow the painter the whole frame interval, which is two input ticks at half rate. Calling `due` as a second gate can [turn a two-tick wait into four](../docs/rendering-decisions.md#when-the-rate-and-byte-limits-overlap).

```rust
use kitty_graphics::Encoder;
use std::io::{self, Write};

fn draw(out: &mut impl Write, rgb: &[u8]) -> io::Result<()> {
    let mut encoder = Encoder::default();
    let image = encoder.upload(out, 42, 640, 360, rgb)?;
    // Display a crop at the cursor. Later frames can reuse placement 1.
    image.place(out, 1, [40, 20, 560, 320], [80, 24], 1)?;
    out.flush()?;
    // In a saver, keep the image until it leaves the scene.
    image.delete(out)?;
    out.flush()
}
```

Pass packed RGB or RGBA rows without padding. One writer must finish the whole upload before another graphics command. Choose unique nonzero image IDs and reuse a placement ID to move a crop. `delete` frees the named image and its placements. A write error can leave a partial transfer. The caller handles terminal capability checks, input, cleanup, time and backpressure.

For a smooth gradient, try [`encoder.upload_png`](src/png.rs) with the same arguments. PNG preserves the colors and alpha exactly. The [cost comparison](../docs/rendering-decisions.md#change-one-encoder-variable-at-a-time) explains when this saves bytes. In a terminal loop, call `saver_terminal::png_supported(out)?` before reading input events to check that a PNG query succeeds. A raw RGB query alone cannot answer that question. Keep `upload` available for terminals without a positive PNG response.

If your saver draws with up to 256 opaque colors, call `saver_terminal::indexed_png_supported(out)?` before the input loop. With a positive response, `encoder.upload_indexed_png(out, id, width, height, indices, palette)?` sends an 8-bit indexed PNG. Pass one index byte per pixel, in row order, and a slice of RGB triples. Index 0 selects the first triple. Invalid dimensions or out-of-range indices fail before writing. The encoder preserves the supplied colors and indices exactly. Converting a full-color image to a palette is a separate choice for each saver.

For a local reader on macOS or Linux, the optional [`shared` feature](src/shared.rs) provides a POSIX transfer. Check `saver_terminal::shared_supported` first. Buffer the header with `shared::Prepared::upload`, call `publish` before writing that command, then keep the returned lease until `released` succeeds. Bound outstanding transfers and handle cancellation. See [the experiment and limits](../docs/rust-flight.md#local-shared-memory-experiment) before choosing this path.

To compress the pixels on the sender, probe with `saver_terminal::shared_zlib_supported(out)?`. On success, use `shared::Prepared::upload_zlib(&mut encoder, &mut command, id, width, height, pixels)?` and follow the same publication and release steps. Reuse the encoder across frames. `pixel_bytes()` reports the stored payload length after compression. A successful raw probe alone gives no information about the compressed form.

For [indexed PNG in shared memory](../docs/rex-shared-png8.md), check `saver_terminal::shared_indexed_png_supported(out)?`. A custom terminal loop can use `shared::Prepared::query_indexed_png` for that probe. On success, call `shared::Prepared::upload_indexed_png(&mut encoder, &mut command, id, width, height, indices, &palette)?`. It takes ownership of the row-major `Vec<u8>` of indices and borrows the RGB palette. Publish and track the lease as above. Here `pixel_bytes()` includes the PNG header, palette and compressed image data. The local handoff requires no Rex APIs.

`Encoder::default()` compresses at level 1. [`Encoder::with_stored_blocks()`](../docs/stored-blocks.md) keeps the zlib framing and checksum but stores the input verbatim. It changes every upload that uses that encoder. For a shared-memory comparison, use the same `shared_zlib_supported` probe and `upload_zlib` calls. Expect larger objects.

If the terminal acknowledges [Kitty frame edits](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-animation-frame-data), use `encoder.edit(out, &image, [x, y, width, height], pixels)` to overwrite a rectangle in the first frame. The slice holds just that rectangle. This overwrites transparent pixels too. To avoid showing unfinished work, edit a second, unplaced image while moving the crop of the first. Place the new one after the last edit and delete the old one. Each edit is a complete transfer and can span several 4096-character chunks.

## Use the optional LuaJIT bridge

On macOS, build and try the library from the repository root.

```fish
cargo build --locked --release --manifest-path rust/Cargo.toml -p rex-saver --features luajit
set encoder "$PWD/rust/target/release/librex_saver.dylib"
luajit hubble-hd.lua encoder="$encoder"
```

The same absolute path goes in `settings.encoder` in Hubble's Lua module. Only load a library you built or trust. With this setting absent, Hubble uses its usual LuaJIT packer. A bad path or incompatible library raises an error. There is no automatic library search. The expected Linux and Windows filenames are `librex_saver.so` and `rex_saver.dll`. Those builds have not been tested here.

The bridge copies a single raster into a reusable buffer. One worker runs the same Rust encoder as Dusk. Lua can wait up to its next drawing deadline, move the visible sheets and check input while the worker is busy. It copies the completed command into the waiting sheet's buffer before the worker can reuse it. The worker never calls Lua or writes to the terminal. Shutdown joins it even if a frame was in progress.

For paced replacements, Hubble can also submit a band of rows to the worker. The motion settings, decision to split an image and timing of each write stay in Lua. A library built before `rex_saver_edit_v1` still supports whole images.

## Check it

```fish
cargo test --locked --manifest-path rust/Cargo.toml --workspace --all-features
cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets --all-features -- -D warnings
cargo fmt --manifest-path rust/Cargo.toml --all --check
luajit tests/encode.lua "$encoder"
python3 tests/terminal.py --check-motion --stats seed=3 encoder="$encoder"
python3 tests/terminal.py --frame-edits --check-motion --stats --pane 320x80x8x18 seed=3 scale=0.5 mbps=8 encoder="$encoder"
```

The last three commands use the built library above. See [the encoder measurements](../docs/rendering.md) and [the standalone flight checks](../docs/rust-flight.md#check-the-output).
