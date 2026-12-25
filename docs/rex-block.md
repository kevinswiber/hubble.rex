# Run Hubble as a Rex block

Hubble can run as its own kind of Rex block instead of a program in a shell terminal. It looks like any pane. `hubble-hd rex-plugin` is a Rex block plugin that offers the block type `dev.swiber.hubble.field` and runs the same renderer inside it. It is off by default.

## Why use it

Rex tells a block plugin when nobody has the block's terminal open. The plugin then holds Hubble's frames. With Rex.app that happens when the app has another session selected, or when no app is connected.

The block also doesn't start Hubble until someone first looks at it. A saver opened in a session nobody has selected costs nothing.

Rex keeps the terminal open in these cases, so Hubble keeps drawing:

- a hidden tab of the selected session
- a pane covered by a zoomed pane
- a minimized window
- a hidden app

This was seen with Rex.app 1.0.3-snapshot.2524.

## What you need

- macOS or Linux.
- A Rex server with block plugins. This was tested with Rex Server & CLI 1.1.0-snapshot.3792.
- Hubble v0.4.0 or newer. Older releases have no `rex-plugin` subcommand. The releases have no Linux package, so on Linux [build it from source](rust-field.md#run-it).
- To use it as a screensaver, a [screensaver.rex](https://github.com/kevinswiber/screensaver.rex) that accepts block savers.

## Set it up

1. Turn on `block` and give `rust` the absolute path of your `hubble-hd`. Then pass `hubble.savers()` and `hubble.name()` to screensaver.rex as before.

   ```lua
   local hubble = require("hubble").setup({
     rust = "/absolute/path/to/hubble.rex/rust/target/release/hubble-hd",
     block = true,
     settings = { seed = 101 },
   })
   require("screensaver").setup({
     saver = hubble.name(),
     savers = hubble.savers(),
   })
   ```

   With Clutch, add `block = true` to `opts` in your Hubble spec. The [managed example](../examples/clutch/managed.lua) and the [local build example](../examples/clutch/hubble.lua) both have the line commented out.

2. Reload your Rex config.

   ```fish
   rex config reload
   ```

3. Check that the list includes `dev.swiber.hubble.field`.

   ```fish
   rex block types
   ```

`hubble.name()` now returns `hubble-block`. `hubble.savers()` adds that saver beside `hubble` and `hubble-hd`.

## Make a block by hand

```fish
rex block new dev.swiber.hubble.field '{"seed":101}'
```

The options are [Hubble's own settings](rust-field.md#settings) as a JSON object. `scene` is not accepted because the block type fixes it. A bad option is refused with Hubble's own message.

## Keys and actions

Press `p` to pause or resume. Press `n` to start a new course. `n` does nothing in a course's first half second. Any other key ends Hubble and closes the block, as in a terminal.

The same two are Rex actions.

```fish
rex do dev.swiber.hubble.pause
rex do dev.swiber.hubble.new_course
```

## Limits

- Rex has not published the plugin protocol. This was written against API revision 71 and a Rex update may break it. That is why it is off by default.
- It is not available on Windows.
- After a Rex plugin restart a block starts its flight over.
- The GPU painter and other settings work as in a terminal because the same program runs.

## If the type isn't listed

Check that `rust` points to the new build. Then look in the Rex server log for the plugin's start line or error.
