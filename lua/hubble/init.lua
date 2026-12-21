-- Tells screensaver.rex about the two savers in this checkout: where the one drawn in characters
-- is, and how to start the one drawn in pixels, which needs LuaJIT. Written for Rex's own Lua,
-- which is Lua 5.1.
--
--   local hubble = require("hubble")
--   require("screensaver").setup({ saver = hubble.name(), savers = hubble.savers() })
local M = {}

-- True on Windows, where Lua's directory separator is a backslash.
local WINDOWS = package.config:sub(1, 1) == "\\"

---@class HubbleOptions
---@field luajit? string|false The LuaJIT that runs hubble-hd: its path, or a name that the shell can find. Left out, it is looked for. `false` does without hubble-hd.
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

-- The saver drawn in pixels, which is a program for LuaJIT, and the one drawn in characters, which
-- screensaver.rex runs itself.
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
---@return string? luajit Nil if there is none, or the option is `false`.
function M.luajit()
  local set = M.options.luajit
  if set == false then
    return nil
  end
  if set then
    return set
  end
  for _, dir in ipairs(places()) do
    local path = dir:gsub("[\\/]+$", "") .. (WINDOWS and "\\luajit.exe" or "/luajit")
    if readable(path) then
      return path
    end
  end
  return nil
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
---@param can table What `known` returns.
---@param name any
---@param value any
---@return string
local function setting(can, name, value)
  local kind = type(name) == "string" and can.settings[name]
  if not kind then
    error(("hubble: %s is not a setting. The settings are %s."):format(tostring(name), listed(can.settings)), 0)
  end
  if kind == "number" then
    local n = tonumber(value)
    if not n or n ~= n or math.abs(n) == math.huge then
      error(("hubble: the %s setting takes a number, not %s"):format(name, tostring(value)), 0)
    end
    return tostring(n)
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
    if name == "luajit" then
      if value ~= false and (type(value) ~= "string" or value == "") then
        error("hubble: `luajit` is the path of a LuaJIT, or false to do without hubble-hd", 0)
      end
      options.luajit = value
    elseif name == "settings" then
      if type(value) ~= "table" then
        error("hubble: `settings` is a table of hubble-hd's settings, such as { speed = 2 }", 0)
      end
      local can = known()
      for key, each in pairs(value) do
        options.settings[key] = setting(can, key, each)
      end
    else
      error(("hubble: %s is not an option. The options are luajit and settings."):format(tostring(name)), 0)
    end
  end
  M.options = options
  return M
end

---The savers, as screensaver.rex's `savers` option takes them: `hubble`, and `hubble-hd` where
---there is a LuaJIT to run it.
---@param into? table A `savers` table to add them to, which is returned.
---@return table savers
function M.savers(into)
  local savers = into or {}
  savers.hubble = { title = "Hubble", path = M.saver }
  local luajit = M.luajit()
  if luajit then
    local command, names = { luajit, M.script }, {}
    for name in pairs(M.options.settings) do
      names[#names + 1] = name
    end
    table.sort(names)
    for _, name in ipairs(names) do
      command[#command + 1] = name .. "=" .. M.options.settings[name]
    end
    savers["hubble-hd"] = { title = "Hubble HD", command = command }
  end
  return savers
end

---The better saver that this machine can run, for screensaver.rex's `saver` option: `hubble-hd`
---where there is a LuaJIT, and `hubble` where there isn't.
---@return "hubble-hd"|"hubble"
function M.name()
  return M.luajit() and "hubble-hd" or "hubble"
end

return M
