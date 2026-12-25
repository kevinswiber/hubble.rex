local checkout = "/absolute/path/to/hubble.rex"
local windows = package.config:sub(1, 1) == "\\"
local binary = checkout .. "/rust/target/release/hubble-hd"
return {
  "kevinswiber/hubble.rex",
  dir = checkout,
  opts = {
    rust = windows and binary .. ".exe" or binary,
    -- Use trust only in a Windows Rex pane that supports Kitty graphics.
    settings = windows and { trust = 1, fps = 30 } or nil,
    -- block = true, -- Run as a Rex block. Needs Rex block plugins. Not on Windows.
  },
  config = function(_, opts)
    local hubble = require("hubble")
    -- Keep the character saver if Clutch catches an error in the Rust setup.
    hubble.setup({ luajit = false })
    hubble.setup(opts)
  end,
}
