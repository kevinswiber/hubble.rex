# rex-saver

A small Rust library for sending retained images to a terminal with the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/). Despite the package name, it needs neither Rex nor LuaJIT. The encoder writes to any `std::io::Write`, including a byte buffer. [Dusk](examples/dusk.rs) adds an interactive terminal and works as a standalone command. [Hubble HD](../README.md) can use the same encoder through an optional LuaJIT bridge.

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

Dusk uses Crossterm for the alternate screen, raw input, resize and mouse events. That dependency is just for the example. A command saver owns its terminal and handles its own keys. The plugin's watcher can also close its pane.

## Use it from another Rust saver

This crate is local and unpublished. If the two checkouts are siblings, the consuming project can [choose its own import name](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#renaming-dependencies-in-cargotoml) in `Cargo.toml`. The example uses `kitty_graphics`. Keeping the package name preserves the library filenames used by existing LuaJIT installations.

```toml
[dependencies]
kitty-graphics = { package = "rex-saver", path = "../hubble.rex/rust" }
```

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

If the terminal acknowledges [Kitty frame edits](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-animation-frame-data), use `encoder.edit(out, &image, [x, y, width, height], pixels)` to overwrite a rectangle in the first frame. The slice holds just that rectangle. This overwrites transparent pixels too. To avoid showing unfinished work, edit a second, unplaced image while moving the crop of the first. Place the new one after the last edit and delete the old one. Each edit is a complete transfer and can span several 4096-character chunks.

## Use the optional LuaJIT bridge

On macOS, build and try the library from the repository root.

```fish
cargo build --locked --release --manifest-path rust/Cargo.toml --features luajit
set encoder "$PWD/rust/target/release/librex_saver.dylib"
luajit hubble-hd.lua encoder="$encoder"
```

The same absolute path goes in `settings.encoder` in Hubble's Lua module. Only load a library you built or trust. With this setting absent, Hubble uses its usual LuaJIT packer. A bad path or incompatible library raises an error. There is no automatic library search. The expected Linux and Windows filenames are `librex_saver.so` and `rex_saver.dll`. Those builds have not been tested here.

The bridge copies a single raster into a reusable buffer. One worker runs the same Rust encoder as Dusk. Lua can wait up to its next drawing deadline, move the visible sheets and check input while the worker is busy. It copies the completed command into the waiting sheet's buffer before the worker can reuse it. The worker never calls Lua or writes to the terminal. Shutdown joins it even if a frame was in progress.

For paced replacements, Hubble can also submit a band of rows to the worker. The motion settings, decision to split an image and timing of each write stay in Lua. A library built before `rex_saver_edit_v1` still supports whole images.

## Check it

```fish
cargo test --locked --manifest-path rust/Cargo.toml --all-features
cargo clippy --locked --manifest-path rust/Cargo.toml --all-targets --all-features -- -D warnings
cargo fmt --manifest-path rust/Cargo.toml --check
luajit tests/encode.lua "$encoder"
python3 tests/terminal.py --check-motion --stats seed=3 encoder="$encoder"
python3 tests/terminal.py --frame-edits --check-motion --stats --pane 320x80x8x18 seed=3 scale=0.5 mbps=8 encoder="$encoder"
```

The last two commands use the built library above. See [the measurements](../docs/rendering.md) for the difference between encoding the same images and running a live animation.
