-- Tests for lua/hubble/init.lua, which tells screensaver.rex about the savers. It runs in Rex's own
-- Lua, so the tests run there too:
--
--   luajit tests/module_spec.lua
--   lua tests/module_spec.lua
--   rex --autostart=false config check tests/module_spec.lua

local script_path = debug.getinfo(1, "S").source:gsub("^@", ""):gsub("\\", "/")
local root = script_path:match("^(.*)/tests/[^/]+$") or "."
package.path = root .. "/lua/?.lua;" .. root .. "/lua/?/init.lua;" .. package.path

local hubble = require("hubble")
local count, failed = 0, {}

---@param name string
---@param fn fun()
local function test(name, fn)
  count = count + 1
  local ok, err = pcall(fn)
  if not ok then
    failed[#failed + 1] = name .. ": " .. tostring(err)
  end
end

---@param actual any
---@param expected any
local function eq(actual, expected)
  if actual ~= expected then
    error(("expected %s, got %s"):format(tostring(expected), tostring(actual)), 2)
  end
end

---Fail unless `fn` raises an error whose message contains `text`.
---@param fn fun()
---@param text string
local function raises(fn, text)
  local ok, err = pcall(fn)
  if ok or not tostring(err):find(text, 1, true) then
    error(('expected an error containing "%s", got %s'):format(text, ok and "none" or tostring(err)), 2)
  end
end

---@param path string
---@return boolean
local function readable(path)
  local file = io.open(path, "r")
  if file then
    file:close()
  end
  return file ~= nil
end

test("finds its own checkout", function()
  eq(hubble.script, hubble.dir .. "/hubble-hd.lua")
  eq(readable(hubble.script), true)
  eq(readable(hubble.saver), true)
  eq(hubble.dir:find("\\", 1, true), nil)
end)

test("names hubble-hd as a command for the LuaJIT it is given", function()
  hubble.setup({ luajit = "/somewhere/luajit" })
  local savers = hubble.savers()
  eq(savers.hubble.path, hubble.saver)
  eq(savers.hubble.command, nil)
  eq(savers["hubble-hd"].pause_file, nil)
  eq(#savers["hubble-hd"].command, 2)
  eq(savers["hubble-hd"].command[1], "/somewhere/luajit")
  eq(savers["hubble-hd"].command[2], hubble.script)
  eq(savers["hubble-hd"].path, nil)
  eq(hubble.name(), "hubble-hd")
end)

test("does without hubble-hd when told to", function()
  hubble.setup({ luajit = false })
  eq(hubble.savers()["hubble-hd"], nil)
  eq(hubble.savers().hubble.path, hubble.saver)
  eq(hubble.name(), "hubble")
end)

local function load_with(path, env)
  setmetatable(env, { __index = _G })
  local chunk = assert(loadfile(root .. "/" .. path, "t", env))
  if setfenv then
    setfenv(chunk, env)
  end
  return chunk()
end

-- Load a fresh copy for each platform with just one file available. Any lookup of the
-- LuaJIT script, the PATH or an FFI library fails the test.
local binary = "/My Tools/hubble-hd"
local function rust_module(path, windows, api)
  local function unexpected(name)
    error("unexpected lookup: " .. tostring(name))
  end
  local function open(file, mode)
    if file == path or file == path .. ".other" then
      return io.open(hubble.saver, mode)
    elseif file == path .. ".missing" then
      return nil
    end
    return unexpected(file)
  end
  return load_with("lua/hubble/init.lua", {
    package = { config = windows and "\\" or "/" },
    io = { open = open },
    os = { getenv = unexpected },
    require = unexpected,
    rex = api,
  })
end

-- A stand-in for Rex's Lua API, which records the plugins that are declared to it.
local function fake_rex()
  local plugins = {}
  return {
    plugin = function(spec)
      plugins[#plugins + 1] = spec
    end,
  }, plugins
end

test("the Clutch example keeps the character saver when Rust setup fails", function()
  for _, windows in ipairs({ false, true }) do
    local path = windows and [[C:\My Tools\hubble-hd.exe]] or binary
    local rust = rust_module(path, windows)
    local spec = load_with("examples/clutch/hubble.lua", {
      package = { config = windows and "\\" or "/" },
      require = function(name)
        eq(name, "hubble")
        return rust
      end,
    })
    eq(spec.opts.rust, spec.dir .. "/rust/target/release/hubble-hd" .. (windows and ".exe" or ""))
    spec.opts.rust = path
    spec.config(spec, spec.opts)
    eq(rust.savers()["hubble-hd"].pause_file, true)
    local command = rust.savers()["hubble-hd"].command
    eq(command[1], path)
    eq(table.concat(command, " ", 2), windows and "scene=field fps=30 trust=1" or "scene=field")
    raises(function()
      spec.config(spec, { rust = path .. ".missing" })
    end, "`rust` needs the absolute path")
    eq(rust.name(), "hubble")
    eq(rust.savers()["hubble-hd"], nil)
    eq(rust.savers().hubble.path, rust.saver)
  end
end)

test("Clutch selects the pinned build for the installed host without running a process", function()
  for _, windows in ipairs({ false, true }) do
    for _, arch in ipairs({ "aarch64", "x86_64" }) do
      local config = { config = windows and "\\" or "/" }
      local base = windows and "C:/A B/rex/hubble/managed/" or "/A B/.local/share/rex/hubble/managed/"
      local target = arch .. (windows and "-pc-windows-msvc" or "-apple-darwin")
      local digest = string.rep("a", 64)
      local path = base .. digest .. (windows and "/hubble-hd.exe" or "/hubble-hd")
      local function open(file)
        local text
        if file == base .. "target" then
          text = target
        elseif file:sub(-#target - 4) == target .. ".txt" then
          text = "v1 abc " .. digest
        elseif file == path then
          text = "x"
        else
          error("unexpected path " .. file)
        end
        return {
          read = function()
            return text
          end,
          close = function() end,
        }
      end
      local rust = load_with("lua/hubble/init.lua", {
        package = config,
        io = { open = open },
        os = {
          getenv = function(key)
            eq(key, windows and "LOCALAPPDATA" or "HOME")
            return windows and "C:\\A B" or "/A B"
          end,
        },
      })
      local spec = load_with("examples/clutch/managed.lua", {
        package = config,
        require = function()
          return rust
        end,
      })
      eq(spec.build[#spec.build], windows and "native/install.ps1" or "native/install.sh")
      spec.config(spec, spec.opts)
      local cmd = rust.savers()["hubble-hd"].command
      eq(cmd[1], path)
      eq(table.concat(cmd, " ", 2), windows and "scene=field fps=30 trust=1" or "scene=field")
      target = "../other"
      raises(rust.managed_binary, "invalid platform")
    end
  end
end)

test("a native package never advertises a missing LuaJIT script", function()
  local packaged = load_with("lua/hubble/init.lua", {
    io = {
      open = function(file)
        if file:match("hubble%-hd%.lua$") then
          return nil
        end
        error("unexpected lookup: " .. file)
      end,
    },
    os = {
      getenv = function()
        error("unexpected LuaJIT search")
      end,
    },
  })
  eq(packaged.name(), "hubble")
  eq(packaged.savers()["hubble-hd"], nil)
  eq(packaged.savers().hubble.path, packaged.saver)
end)

test("Rust starts the field without a LuaJIT or its script", function()
  local rust = rust_module(binary)
  rust.setup({ rust = binary, luajit = false })
  local mine = { bonsai = { command = { "cbonsai" } } }
  eq(rust.savers(mine), mine)
  eq(mine.bonsai.command[1], "cbonsai")
  eq(mine.hubble.path, rust.saver)
  eq(mine["hubble-hd"].title, "Hubble HD")
  eq(mine["hubble-hd"].path, nil)
  eq(#mine["hubble-hd"].command, 2)
  eq(mine["hubble-hd"].command[1], binary)
  eq(mine["hubble-hd"].command[2], "scene=field")
  eq(rust.name(), "hubble-hd")
  rust.setup({
    rust = binary,
    luajit = "ignored",
    settings = {
      only = { "grand", "pair" },
      adaptive = 1.0,
      format = "auto",
      seed = "18446744073709551615",
      trust = "0",
      fps = 24.0,
      scale = 0.375,
    },
  })
  eq(
    table.concat(rust.savers()["hubble-hd"].command, " ", 2),
    "scene=field adaptive=1 format=auto fps=24 only=grand,pair scale=0.375 seed=18446744073709551615 trust=0"
  )
  eq(rust.luajit(), nil)
  rust.setup({ rust = binary, settings = { adaptive = "crowd", mbps = 16 } })
  eq(table.concat(rust.savers()["hubble-hd"].command, " ", 2), "scene=field adaptive=crowd mbps=16")
  rust.setup({ rust = binary, settings = { crowd = 0.5, fps = 30, scale = 0.21875, format = "png8" } })
  eq(table.concat(rust.savers()["hubble-hd"].command, " ", 2), "scene=field crowd=0.5 format=png8 fps=30 scale=0.21875")
  rust.setup({ luajit = "luajit" })
  eq(table.concat(rust.savers()["hubble-hd"].command, " "), "luajit " .. rust.script)
end)

test("only inline Rust PNG8 accepts a palette", function()
  local rust = rust_module(binary)
  for _, name in ipairs({ "standard", "compact", "gradient" }) do
    rust.setup({ rust = binary, settings = { palette = name, format = "png8" } })
    eq(table.concat(rust.savers()["hubble-hd"].command, " ", 2), "scene=field format=png8 palette=" .. name)
  end
  for _, bad in ipairs({
    { palette = "compact" },
    { palette = "compact", format = "auto" },
    { palette = "gradient", format = "png" },
    { palette = "standard", format = "png" },
    { palette = "other", format = "png8" },
  }) do
    raises(function()
      rust.setup({ rust = binary, settings = bad })
    end, "palette")
  end
  raises(function()
    hubble.setup({ luajit = "luajit", settings = { palette = "compact" } })
  end, "palette is not a setting")
end)

test("only fixed rate Rust PNG8 accepts a placement delay", function()
  local rust = rust_module(binary)
  local function check(settings)
    rust.setup({ rust = binary, settings = settings })
  end
  check({ place_ms = 0 })
  check({ format = "png8", fps = 30, place_ms = 16 })
  check({ format = "png8", place_ms = 8.0 })
  eq(table.concat(rust.savers()["hubble-hd"].command, " ", 2), "scene=field format=png8 place_ms=8")
  for _, bad in ipairs({
    { place_ms = 1 },
    { format = "png8", place_ms = 8, adaptive = 1 },
    { format = "png8", place_ms = 8, adaptive = "crowd" },
    { format = "png8", place_ms = 8, mbps = 20 },
    { format = "png8", place_ms = 9 },
    { format = "png8", fps = 30, place_ms = 17 },
    { format = "png8", place_ms = -1 },
    { format = "png8", place_ms = 1.5 },
  }) do
    raises(function()
      check(bad)
    end, "place_ms")
  end
  raises(function()
    hubble.setup({ luajit = "luajit", settings = { place_ms = 8 } })
  end, "place_ms is not a setting")
end)

test("Rust requires a readable absolute path", function()
  for _, path in ipairs({
    binary,
    [[C:\My Tools\hubble-hd.exe]],
    "C:/Tools/hubble-hd.exe",
    [[\\host\share\hubble-hd.exe]],
  }) do
    local windows = path ~= binary
    local rust = rust_module(path, windows)
    if windows then
      raises(function()
        rust.setup({ rust = path, settings = { trust = 1, gpu = 1 } })
      end, "CPU-only")
      raises(function()
        rust.setup({ rust = path })
      end, "cannot probe for graphics on Windows")
    end
    rust.setup({ rust = path, settings = windows and { trust = 1 } or nil })
    eq(rust.savers()["hubble-hd"].command[1], path)
    local bad = { false, true, "", "hubble-hd", "./hubble-hd", [[C:hubble-hd]], path .. "\0", path .. ".missing" }
    bad[#bad + 1] = windows and "/tools/hubble-hd" or [[C:\Tools\hubble-hd.exe]]
    for _, other in ipairs(bad) do
      raises(function()
        rust.setup({ rust = other })
      end, "`rust` needs the absolute path")
    end
  end
end)

test("Rust checks its own settings before opening a pane", function()
  local rust = rust_module(binary)
  local function check(settings)
    rust.setup({ rust = binary, settings = settings })
  end
  check({ battery = 1 })
  eq(rust.savers()["hubble-hd"].command[3], "battery=1")
  check({ gpu = 1 })
  eq(rust.savers()["hubble-hd"].command[2], "scene=field")
  eq(rust.savers()["hubble-hd"].command[3], "gpu=1")
  for _, format in ipairs({ "auto", "shm", "shm-zlib", "png", "png8", "zlib" }) do
    check({ format = format, trust = 0, mbps = 0 })
    eq(rust.options.settings.format, format)
  end
  check({ speed = 0.05, fps = 1, scale = 0.125, mbps = 1e6, seed = 0, adaptive = 0, trust = 1 })
  check({ fps = 30, scale = 0.1875 })
  eq(rust.options.settings.scale, "0.1875")
  check({ speed = 4, fps = 60, scale = 1, mbps = 0, seed = 3.0, only = "spiral, edge" })
  eq(rust.options.settings.only, "spiral,edge")
  eq(rust.options.settings.seed, "3")
  for name, values in pairs({
    fps = { 0, 60.1, 61, 12.5 },
    seed = { -1, 1.5, 1 + 1e-15, math.huge, "18446744073709551616", "abc" },
    speed = { 0.049, 4.01 },
    scale = { 0.1249, 1.01 },
    mbps = { -0.1, 1e6 + 1 },
    trust = { 2, -1 },
    gpu = { 0.1, 2 },
    adaptive = { 0.1, 2 },
    battery = { -1, 0.5, 2 },
    format = { "jpeg", false },
  }) do
    for _, value in ipairs(values) do
      raises(function()
        check({ [name] = value })
      end, name .. " must be")
    end
  end
  for name, value in pairs({ encoder = "", scene = "stars", mode = "dense", seconds = 1 }) do
    raises(function()
      check({ [name] = value })
    end, name .. " is not a setting")
  end
  for _, format in ipairs({ "shm", "shm-zlib" }) do
    for _, settings in ipairs({ { format = format, trust = 1 }, { format = format, mbps = 0.5 } }) do
      raises(function()
        check(settings)
      end, "format=" .. format .. " requires trust=0 and mbps=0")
    end
  end
  raises(function()
    check({ only = "quasar" })
  end, "there is no kind of galaxy called quasar")
  raises(function()
    check({ gas = math.huge })
  end, "the gas setting takes a number")
  eq(rust.options.settings.seed, "3")
  raises(function()
    hubble.setup({ luajit = "luajit", settings = { format = "auto" } })
  end, "format is not a setting")
end)

test("leaves the Rex block off unless asked", function()
  local api, plugins = fake_rex()
  local rust = rust_module(binary, false, api)
  rust.setup({ rust = binary })
  rust.setup({ rust = binary, block = false })
  eq(#plugins, 0)
  eq(rust.savers()["hubble-block"], nil)
  eq(rust.name(), "hubble-hd")
end)

test("declares the block plugin through a rex.plugin that is a callable table", function()
  -- Rex 1.1 gives a table with __call, not a function.
  local plugins = {}
  local callable = setmetatable({}, {
    __call = function(_, spec)
      plugins[#plugins + 1] = spec
    end,
  })
  local rust = rust_module(binary, false, { plugin = callable })
  rust.setup({ rust = binary, block = true })
  eq(#plugins, 1)
  eq(plugins[1].command[2], "rex-plugin")
  eq(rust.name(), "hubble-block")
end)

test("declares the block plugin once and offers its saver", function()
  local api, plugins = fake_rex()
  local rust = rust_module(binary, false, api)
  rust.setup({ luajit = false })
  rust.setup({ rust = binary, block = true })
  rust.setup({ rust = binary, block = true })
  eq(#plugins, 1)
  eq(plugins[1].name, "hubble")
  eq(#plugins[1].command, 2)
  eq(plugins[1].command[1], binary)
  eq(plugins[1].command[2], "rex-plugin")
  eq(rust.name(), "hubble-block")
  local savers = rust.savers()
  eq(savers["hubble-block"].title, "Hubble block")
  eq(savers["hubble-block"].block, "dev.swiber.hubble.field")
  eq(savers["hubble-block"].command, nil)
  eq(savers["hubble-block"].path, nil)
  eq(savers["hubble-block"].pause_file, nil)
  eq(next(savers["hubble-block"].options), nil)
  eq(savers["hubble-hd"].command[1], binary)
  eq(savers.hubble.path, rust.saver)
end)

test("gives the block its settings as numbers and text", function()
  local rust = rust_module(binary, false, fake_rex())
  rust.setup({
    rust = binary,
    block = true,
    settings = { seed = 101, fps = "30", gpu = 1, adaptive = "crowd", only = { "grand", "pair" } },
  })
  local options = rust.savers()["hubble-block"].options
  eq(options.seed, 101)
  eq(options.fps, "30")
  eq(options.gpu, 1)
  eq(options.adaptive, "crowd")
  eq(options.only, "grand,pair")
  eq(options.scene, nil)
  options.seed = 7
  eq(rust.savers()["hubble-block"].options.seed, 101)
  rust.setup({ rust = binary, block = true, settings = { seed = "18446744073709551615" } })
  eq(rust.savers()["hubble-block"].options.seed, "18446744073709551615")
  eq(rust.savers()["hubble-block"].options.fps, nil)
end)

test("takes the block's executable from an earlier setup", function()
  local api, plugins = fake_rex()
  local rust = rust_module(binary, false, api)
  rust.setup({ rust = binary })
  rust.setup({ block = true, settings = { palette = "compact", format = "png8" } })
  eq(plugins[1].command[1], binary)
  eq(rust.savers()["hubble-hd"].command[1], binary)
  eq(rust.savers()["hubble-block"].options.palette, "compact")
end)

test("refuses to declare a second block program", function()
  local api, plugins = fake_rex()
  local rust = rust_module(binary, false, api)
  rust.setup({ rust = binary, block = true })
  raises(function()
    rust.setup({ rust = binary .. ".other", block = true })
  end, "hubble: the block plugin is already declared with another program")
  eq(#plugins, 1)
  eq(rust.options.rust, binary)
end)

test("says what a Rex block needs", function()
  local api, plugins = fake_rex()
  local rust = rust_module(binary, false, api)
  raises(function()
    rust.setup({ block = true })
  end, "hubble: `block` needs `rust`")
  raises(function()
    rust.setup({ rust = binary, block = 1 })
  end, "hubble: `block` is true or false")
  raises(function()
    rust.setup({ rust = binary, block = true, settings = { fps = 0 } })
  end, "fps must be")
  eq(#plugins, 0)
  local old = rust_module(binary, false, {})
  old.setup({ luajit = false })
  raises(function()
    old.setup({ rust = binary, block = true })
  end, "has no rex.plugin")
  eq(old.name(), "hubble")
  eq(old.savers()["hubble-block"], nil)
  local path = [[C:\My Tools\hubble-hd.exe]]
  local windows = rust_module(path, true, api)
  raises(function()
    windows.setup({ rust = path, block = true, settings = { trust = 1 } })
  end, "hubble: `block` is not available on Windows")
  eq(#plugins, 0)
end)

test("adds to the savers it is given", function()
  hubble.setup({ luajit = "luajit" })
  local mine = { bonsai = { command = { "cbonsai" } } }
  eq(hubble.savers(mine), mine)
  eq(mine.bonsai.command[1], "cbonsai")
  eq(mine["hubble-hd"].command[1], "luajit")
end)

test("passes settings on in order, as the script takes them", function()
  hubble.setup({
    luajit = "luajit",
    settings = { speed = 2, fps = 24, mbps = 8, scale = 0.5, only = { "pair", "ring" }, gas = "0.5", novae = 0 },
  })
  eq(
    table.concat(hubble.savers()["hubble-hd"].command, " ", 3),
    "fps=24 gas=0.5 mbps=8 novae=0 only=pair,ring scale=0.5 speed=2"
  )
  hubble.setup({ luajit = "luajit", settings = { only = "spiral, edge" } })
  eq(table.concat(hubble.savers()["hubble-hd"].command, " ", 3), "only=spiral,edge")
end)

test("starts again from the defaults each time", function()
  hubble.setup({ luajit = "luajit", settings = { speed = 2 } })
  hubble.setup({ luajit = "luajit" })
  eq(#hubble.savers()["hubble-hd"].command, 2)
end)

test("says what is wrong with an option or a setting", function()
  raises(function()
    hubble.setup({ settings = { sped = 2 } })
  end, "sped is not a setting. The settings are companions, crowd, detail,")
  raises(function()
    hubble.setup({ settings = { speed = "fast" } })
  end, "the speed setting takes a number, not fast")
  raises(function()
    hubble.setup({ settings = { only = "pair,quasar" } })
  end, "there is no kind of galaxy called quasar. The kinds are barred, cluster, dwarf,")
  raises(function()
    hubble.setup({ settings = { only = 3 } })
  end, "the only setting takes kinds of galaxy")
  for _, bad in ipairs({ "nan", 0 / 0, math.huge, -math.huge }) do
    raises(function()
      hubble.setup({ settings = { fps = bad } })
    end, "the fps setting takes a number")
  end
  raises(function()
    hubble.setup({ settings = { encoder = "./relative" } })
  end, "encoder needs the absolute path")
  raises(function()
    hubble.setup({ luajit = true })
  end, "`luajit` is the path of a LuaJIT")
  raises(function()
    hubble.setup({ fast = true })
  end, "fast is not an option")
end)

test("looks for LuaJIT on the PATH and where package managers put it", function()
  hubble.setup()
  local found = hubble.luajit()
  if found then
    eq(readable(found), true)
    eq(hubble.name(), "hubble-hd")
  else
    eq(hubble.name(), "hubble")
  end
end)

-- Under LuaJIT the script itself can be asked: it stops at a setting or a kind it doesn't know.
if jit then
  test("knows the same settings and kinds as the script", function()
    local source = assert(io.open(hubble.script, "r")):read("*a")
    local settings, kinds = {}, {}
    for line in source:match("\nlocal OPTIONS = (%b{})"):gmatch("[^\r\n]+") do
      local name, value = line:match("^  ([%a_]+) = (.-),$")
      if name then
        settings[#settings + 1] = name .. "=" .. (tonumber(value) and value or "")
      end
    end
    for kind in source:gmatch('\n  { name = "(%a+)", odds = ') do
      kinds[#kinds + 1] = kind
    end
    eq(#settings, 26)
    eq(#kinds, 18)
    -- Every one of them at once, which the module checks and the script then takes.
    local wanted = {}
    for _, each in ipairs(settings) do
      local name, value = each:match("^(.-)=(.*)$")
      wanted[name] = name == "only" and kinds or name == "encoder" and "" or tonumber(value)
    end
    hubble.setup({ luajit = "luajit", settings = wanted })
    local command = hubble.savers()["hubble-hd"].command
    eq(#command, 2 + #settings)
    local library = assert(loadfile(hubble.script))("library", unpack(command, 3))
    eq(type(library.Field), "table")
    -- Rust accepts every galaxy and every shared setting except LuaJIT's encoder library.
    wanted.encoder = nil
    local rust = rust_module(binary)
    rust.setup({ rust = binary, settings = wanted })
    eq(#rust.savers()["hubble-hd"].command, 2 + #settings - 1)
    eq(rust.options.settings.only, table.concat(kinds, ","))
  end)
end

hubble.setup()
if #failed > 0 then
  for _, message in ipairs(failed) do
    io.stderr:write("FAIL ", message, "\n")
  end
  error(("module_spec: %d of %d failed"):format(#failed, count), 0)
end
print(("PASS module_spec: %d tests"):format(count))
