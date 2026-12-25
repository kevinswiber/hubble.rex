-- Use this instead of the local Hubble spec. Requires published ZIPs.
local windows = package.config:sub(1, 1) == "\\"
return {
  "kevinswiber/hubble.rex",
  tag = "v0.3.0",
  build = windows and { "pwsh", "-NoProfile", "-NonInteractive", "-File", "native/install.ps1" }
    or { "/bin/bash", "native/install.sh" },
  opts = {
    settings = windows and { trust = 1, fps = 30 } or nil,
    -- block = true, -- Run as a Rex block. Needs a hubble-hd newer than v0.3.0. Not on Windows.
  },
  config = function(_, opts)
    local hubble = require("hubble")
    hubble.setup({ luajit = false })
    hubble.setup({ rust = hubble.managed_binary(), settings = opts.settings, block = opts.block })
  end,
}
