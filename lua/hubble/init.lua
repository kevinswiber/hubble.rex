-- Tells screensaver.rex where the character saver is and how to start the pixel saver with
-- LuaJIT or the Rust executable. Written for Rex's own Lua, which is Lua 5.1.
--
--   local hubble = require("hubble")
--   require("screensaver").setup({ saver = hubble.name(), savers = hubble.savers() })
local M = {}

-- True on Windows, where Lua's directory separator is a backslash.
local WINDOWS = package.config:sub(1, 1) == "\\"

---@class HubbleOptions
---@field luajit? string|false The LuaJIT that runs hubble-hd: its path, or a name that the shell can find. Left out, it is looked for. `false` disables LuaJIT.
---@field rust? string Absolute path to the Rust hubble-hd executable. Takes precedence over `luajit`.
---@field settings? table<string, number|string|string[]> Settings of hubble-hd's by name, such as `{ speed = 2 }`.

---The options in use.
---@type HubbleOptions
M.options = { settings = {} }

---@param name string
---@return string? value Nil when the variable is unset or empty.
local function env(name)
  local value = os.getenv(name)
  return value ~= "" and value or nil
end

---@param path string
---@return boolean
local function readable(path)
  local file = io.open(path, "r")
  if file then
    file:close()
    return true
  end
  return false
end

-- This checkout: where this file is, less lua/hubble/init.lua. With forward slashes, which Rex,
-- Lua and LuaJIT all take on Windows too.
do
  local here = debug.getinfo(1, "S").source:gsub("^@", "")
  if WINDOWS then
    here = here:gsub("\\", "/")
  end
  local dir = here:gsub("/?lua/hubble/init%.lua$", "")
  M.dir = dir ~= "" and dir or "."
end

-- The LuaJIT program and the character saver that screensaver.rex runs itself.
M.script = M.dir .. "/hubble-hd.lua"
M.saver = M.dir .. "/savers/hubble.lua"

---Where a LuaJIT might be: every directory on the PATH, then the ones that package managers put
---programs in. A Rex server that the desktop started may not have those on its PATH.
---@return string[]
local function places()
  local dirs = {}
  local function add(dir)
    if dir and dir ~= "" then
      dirs[#dirs + 1] = dir
    end
  end
  for entry in (env("PATH") or ""):gmatch(WINDOWS and "[^;]+" or "[^:]+") do
    -- Only a whole path. One that starts from wherever the server happens to be could be anyone's.
    local dir = entry:gsub('"', "")
    if WINDOWS and (dir:match("^%a:[\\/]") or dir:match("^\\\\")) or not WINDOWS and dir:sub(1, 1) == "/" then
      add(dir)
    end
  end
  local home = env(WINDOWS and "USERPROFILE" or "HOME")
  if WINDOWS then
    -- Scoop, for one person and for everyone.
    local scoop = env("SCOOP") or home and home .. "\\scoop"
    add(scoop and scoop .. "\\shims")
    add((env("ProgramData") or "C:\\ProgramData") .. "\\scoop\\shims")
  else
    -- Homebrew on Apple silicon and on Intel, MacPorts, the system's own, Nix, and a person's own.
    add("/opt/homebrew/bin")
    add("/usr/local/bin")
    add("/opt/local/bin")
    add("/usr/bin")
    add(home and home .. "/.nix-profile/bin")
    add("/run/current-system/sw/bin")
    add(home and home .. "/.local/bin")
  end
  return dirs
end

---The LuaJIT to run hubble-hd with: the `luajit` option, or the first one found.
---@return string? luajit Nil if there is none, the option is `false`, or Rust is selected.
function M.luajit()
  local set = M.options.luajit
  if M.options.rust or set == false then
    return nil
  end
  if set then
    return set
  end
  -- A native ZIP contains the character saver and the Rust executable only.
  if not readable(M.script) then
    return nil
  end
  for _, dir in ipairs(places()) do
    local path = dir:gsub("[\\/]+$", "") .. (WINDOWS and "\\luajit.exe" or "/luajit")
    if readable(path) then
      return path
    end
  end
  return nil
end

-- A Rust installation need not include the LuaJIT script. Keep the shared settings and kinds
-- in step with it in tests/module_spec.lua. Leave defaults and clamping to the executable.
local RUST = { settings = { only = "text", format = "text", palette = "text" }, kinds = {} }
local RUST_NUMBERS = [[
  adaptive battery companions crowd detail enter fps gas gpu group hold mbps novae pass_far pass_near place_ms
  relief scale seed space speed stars swing through trust turn turn_at wander
]]
local RUST_KINDS = [[
  barred cluster dwarf edge giant golden grand irregular lenticular pair pale pinwheel ring
  ringed sombrero spiral stripped woolly
]]
for name in RUST_NUMBERS:gmatch("%S+") do
  RUST.settings[name] = "number"
end
for name in RUST_KINDS:gmatch("%S+") do
  RUST.kinds[name] = true
end

-- Opening a directory can succeed on Unix. Check for a first byte, without running the program.
local function rust_binary(path)
  if type(path) ~= "string" or path:find("%z") then
    return false
  end
  if WINDOWS then
    local full = path:gsub("\\", "/")
    if not (full:match("^%a:/.") or full:match("^//[^/]+/[^/]+/.")) then
      return false
    end
  elseif path:sub(1, 1) ~= "/" then
    return false
  end
  local file = io.open(path, "rb")
  if not file then
    return false
  end
  local first = file:read(1)
  file:close()
  return first ~= nil and #first == 1
end

local RUST_RANGES = { speed = { 0.05, 4 }, mbps = { 0, 1e6 }, scale = { 0.125, 1 } }

-- Rust parses the seed as u64. A decimal string can carry all its digits even in Lua 5.1.
local function rust_seed(value)
  local digits
  if type(value) == "number" and value >= 0 and value % 1 == 0 then
    digits = tostring(value):match("^%d+$") or ("%.0f"):format(value)
  elseif type(value) == "string" and value:match("^%d+$") then
    digits = value:gsub("^0+(%d)", "%1")
  end
  if not digits or #digits > 20 or (#digits == 20 and digits > "18446744073709551615") then
    error("hubble: seed must be an integer from 0 to 18446744073709551615", 0)
  end
  return value == 0 and "0" or digits
end

local function rust_number(name, n)
  if name == "gpu" and WINDOWS and n == 1 then
    error("hubble: Windows packages are CPU-only", 0)
  end
  if name == "trust" or name == "adaptive" or name == "battery" or name == "gpu" then
    if n ~= 0 and n ~= 1 then
      error(("hubble: %s must be 0 or 1"):format(name), 0)
    end
    return n == 0 and "0" or "1"
  end
  if name == "fps" then
    if n < 1 or n > 60 or n % 1 ~= 0 then
      error("hubble: fps must be an integer from 1 to 60", 0)
    end
    return ("%.0f"):format(n)
  end
  if name == "place_ms" then
    if n < 0 or n > 500 or n % 1 ~= 0 then
      error("hubble: place_ms must be a whole number from 0 to 500", 0)
    end
    return n == 0 and "0" or ("%.0f"):format(n)
  end
  local range = RUST_RANGES[name]
  if range and (n < range[1] or n > range[2]) then
    error(("hubble: %s must be between %s and %s"):format(name, range[1], range[2]), 0)
  end
  return tostring(n)
end

---What hubble-hd.lua can be told, read from the script, which is where both are kept: its
---settings, each with whether it takes a number, and the kinds of galaxy that `only` can name.
---@return { settings: table<string, "number"|"text">, kinds: table<string, boolean> }
local function known()
  local file = io.open(M.script, "r")
  if not file then
    error("hubble: " .. M.script .. " is missing", 0)
  end
  local settings, kinds, inside = {}, {}, false
  for whole in file:lines() do
    -- Git on Windows may have checked the file out with a carriage return on every line.
    local line = whole:gsub("\r$", "")
    if line == "local OPTIONS = {" then
      inside = true
    elseif inside and line == "}" then
      inside = false
    elseif inside then
      local name, value = line:match("^  ([%a_]+) = (.-),$")
      if name then
        settings[name] = tonumber(value) and "number" or "text"
      end
    else
      local kind = line:match('^  { name = "(%a+)", odds = ')
      if kind then
        kinds[kind] = true
      end
    end
  end
  file:close()
  return { settings = settings, kinds = kinds }
end

---@param names table<string, any>
---@return string
local function listed(names)
  local list = {}
  for name in pairs(names) do
    list[#list + 1] = name
  end
  table.sort(list)
  return table.concat(list, ", ")
end

---One of hubble-hd's settings as the script takes it, or an error that says what is wrong. A
---saver's pane closes when its program fails, so a mistake has to be caught here to be seen.
---@param can table The LuaJIT script's settings and kinds, or RUST.
---@param name any
---@param value any
---@return string
local function setting(can, name, value)
  local kind = type(name) == "string" and can.settings[name]
  if not kind then
    error(("hubble: %s is not a setting. The settings are %s."):format(tostring(name), listed(can.settings)), 0)
  end
  if can == RUST and name == "seed" then
    return rust_seed(value)
  end
  if can == RUST and name == "adaptive" and value == "crowd" then
    return value
  end
  if kind == "number" then
    local n = tonumber(value)
    if not n or n ~= n or math.abs(n) == math.huge then
      error(("hubble: the %s setting takes a number, not %s"):format(name, tostring(value)), 0)
    end
    return can == RUST and rust_number(name, n) or tostring(n)
  end
  if name == "palette" then
    if value ~= "standard" and value ~= "compact" and value ~= "gradient" then
      error("hubble: palette must be standard, compact or gradient", 0)
    end
    return value
  end
  if name == "format" then
    if not ({ auto = true, shm = true, ["shm-zlib"] = true, png = true, png8 = true, zlib = true })[value] then
      error("hubble: format must be auto, shm, shm-zlib, png, png8 or zlib", 0)
    end
    return value
  end
  if name == "encoder" then
    if value == "" then
      return value
    end
    local absolute = type(value) == "string"
      and (WINDOWS and value:match("^%a:[\\/]") or not WINDOWS and value:sub(1, 1) == "/")
    if not absolute or value:find("%z") or not readable(value) then
      error("hubble: encoder needs the absolute path of a readable library", 0)
    end
    return value
  end
  -- `only`, which is kinds of galaxy: a list of them, or text with commas between.
  local wanted = {}
  if type(value) == "table" then
    for _, each in ipairs(value) do
      wanted[#wanted + 1] = tostring(each)
    end
  elseif type(value) == "string" then
    for each in value:gmatch("[^,%s]+") do
      wanted[#wanted + 1] = each
    end
  else
    error(("hubble: the %s setting takes kinds of galaxy, not %s"):format(name, tostring(value)), 0)
  end
  for _, each in ipairs(wanted) do
    if not can.kinds[each] then
      error(("hubble: there is no kind of galaxy called %s. The kinds are %s."):format(each, listed(can.kinds)), 0)
    end
  end
  return table.concat(wanted, ",")
end

-- Only the OS target is machine state. Clutch restores the pin with the checkout.
-- No subprocess or network access during config load.
function M.managed_binary()
  local home = assert(env(WINDOWS and "LOCALAPPDATA" or "HOME"), "hubble: missing home directory")
  local base = home:gsub("\\", "/") .. (WINDOWS and "" or "/.local/share") .. "/rex/hubble/managed/"
  local function line(path)
    local file = assert(io.open(path, "r"), "hubble: run Plugins: Build to install the native saver")
    local value = file:read("*l") or ""
    file:close()
    return (value:gsub("\r$", ""))
  end
  local target = line(base .. "target")
  local suffix = WINDOWS and "-pc-windows-msvc" or "-apple-darwin"
  assert(target == "aarch64" .. suffix or target == "x86_64" .. suffix, "hubble: invalid platform")
  local digest = line(M.dir .. "/native/" .. target .. ".txt"):match(" ([0-9a-f]+)$")
  assert(digest and #digest == 64, "hubble: invalid release pin")
  return base .. digest .. (WINDOWS and "/hubble-hd.exe" or "/hubble-hd")
end

---Set the options. Not needed for the defaults.
---@param opts? HubbleOptions
---@return table M
function M.setup(opts)
  opts = opts or {}
  if type(opts) ~= "table" then
    error("hubble: the options are a table", 0)
  end
  local options = { settings = {} }
  for name, value in pairs(opts) do
    if name == "rust" then
      if not rust_binary(value) then
        error("hubble: `rust` needs the absolute path of a readable hubble-hd executable", 0)
      end
      options.rust = value
    elseif name == "luajit" then
      if value ~= false and (type(value) ~= "string" or value == "") then
        error("hubble: `luajit` is the path of a LuaJIT, or false to disable LuaJIT", 0)
      end
      options.luajit = value
    elseif name == "settings" then
      if type(value) ~= "table" then
        error("hubble: `settings` is a table of hubble-hd's settings, such as { speed = 2 }", 0)
      end
      local can = opts.rust and RUST or known()
      for key, each in pairs(value) do
        options.settings[key] = setting(can, key, each)
      end
    else
      error(("hubble: %s is not an option. The options are luajit, rust and settings."):format(tostring(name)), 0)
    end
  end
  local settings = options.settings
  if options.rust and WINDOWS and settings.trust ~= "1" then
    error("hubble: Rust cannot probe for graphics on Windows. Set trust=1 in a compatible terminal.", 0)
  end
  local shared = settings.format == "shm" or settings.format == "shm-zlib"
  if shared and (settings.trust == "1" or tonumber(settings.mbps or 0) ~= 0) then
    error("hubble: format=" .. settings.format .. " requires trust=0 and mbps=0", 0)
  end
  if settings.palette and settings.format ~= "png8" then
    error("hubble: palette requires format=png8", 0)
  end
  if settings.place_ms and settings.place_ms ~= "0" then
    if settings.format ~= "png8" or (settings.adaptive or "0") ~= "0" or tonumber(settings.mbps or 0) ~= 0 then
      error("hubble: place_ms requires format=png8, adaptive=0 and mbps=0", 0)
    end
    if tonumber(settings.place_ms) * tonumber(settings.fps or 60) > 500 then
      error("hubble: place_ms must fit in half a frame period", 0)
    end
  end
  M.options = options
  return M
end

---The savers, as screensaver.rex's `savers` option takes them: `hubble`, and `hubble-hd` where
---there is a Rust executable or LuaJIT to run it.
---@param into? table A `savers` table to add them to, which is returned.
---@return table savers
function M.savers(into)
  local savers = into or {}
  savers.hubble = { title = "Hubble", path = M.saver }
  local program = M.options.rust or M.luajit()
  if program then
    local command, names = { program, M.options.rust and "scene=field" or M.script }, {}
    for name in pairs(M.options.settings) do
      names[#names + 1] = name
    end
    table.sort(names)
    for _, name in ipairs(names) do
      command[#command + 1] = name .. "=" .. M.options.settings[name]
    end
    savers["hubble-hd"] = { title = "Hubble HD", command = command, pause_file = M.options.rust and true or nil }
  end
  return savers
end

---The better saver that this machine can run, for screensaver.rex's `saver` option: `hubble-hd`
---where Rust is selected or LuaJIT is available, and `hubble` elsewhere.
---@return "hubble-hd"|"hubble"
function M.name()
  return (M.options.rust or M.luajit()) and "hubble-hd" or "hubble"
end

return M
