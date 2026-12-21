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
