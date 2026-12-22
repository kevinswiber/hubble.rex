local checkout = "/absolute/path/to/hubble.rex"
return {
  "kevinswiber/hubble.rex",
  dir = checkout,
  opts = { rust = checkout .. "/rust/target/release/hubble-hd" },
  config = function(_, opts)
    local hubble = require("hubble")
    -- Keep the character saver if Clutch catches an error in the Rust setup.
    hubble.setup({ luajit = false })
    hubble.setup(opts)
  end,
}
