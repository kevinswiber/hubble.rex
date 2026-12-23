-- Use this instead of the local Hubble spec. Requires published ZIPs.
local windows = package.config:sub(1, 1) == "\\"
return {
  "kevinswiber/hubble.rex",
  tag = "v0.1.0-preview.1",
  build = windows and { "pwsh", "-NoProfile", "-NonInteractive", "-File", "native/install.ps1" }
    or { "/bin/bash", "native/install.sh" },
  opts = {
    settings = windows and { trust = 1, fps = 30 } or nil,
  },
  config = function(_, opts)
    local hubble = require("hubble")
    hubble.setup({ luajit = false })
    hubble.setup({ rust = hubble.managed_binary(), settings = opts.settings })
  end,
}
