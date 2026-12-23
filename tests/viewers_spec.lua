-- Probe a shared terminal without attaching to a real session.
local apps = {
  clients = {
    { client_id = "A", info = { platform = "macos", label = "private" } },
    { client_id = "B", info = { platform = "ios" } },
    { client_id = "C", info = { platform = "ios" } },
  },
}
local view
local size = {
  columns = 144,
  rows = 42,
  owner = "A",
  desired = {
    { client_id = "C", columns = 48, rows = 36 },
    { client_id = "A", columns = 144, rows = 42 },
    { client_id = "B", columns = 96, rows = 40 },
  },
}
local events, lines, timers, stopped = {}, {}, {}, false
local api = {
  session_id = "s",
  block_id = "b",
  args = {},
  call = function(method, args)
    if method == "session.view" then
      assert(args.session_id == "s")
      return view
    end
    assert(method == "client.list" and args.session_id == "s" and args.kinds[1] == "app")
    return apps
  end,
  block = {
    call = function(creator, method, args)
      assert(creator == "com.superlogical.terminal" and method == "size")
      assert(args.session_id == "s" and args.block_id == "b")
      return size
    end,
  },
  on = function(name, fn)
    events[name] = fn
  end,
  after = function(delay, fn)
    assert(delay > 0)
    timers[#timers + 1] = fn
    return {}
  end,
  stop = function(code)
    stopped = code == 0
  end,
}
local env = setmetatable({
  rex = api,
  print = function(line)
    lines[#lines + 1] = line
  end,
}, { __index = _G })
local probe = assert(loadfile("tests/rex_viewers.lua", "t", env))
if setfenv then
  setfenv(probe, env)
end
probe()
assert(next(events) == nil)
assert(lines[1] == "applied=144x42 owner=app requests=3 apps=3 lost=0 *macos=144x42 ios=48x36 ios=96x40")

api.args.watch = 1
probe()
events.block_owner_changed({}, { block_id = "elsewhere" })
events["terminal.size_changed"]({ block_id = "elsewhere" })
assert(#timers == 0)
apps.clients[1].connection_state = "lost"
size.columns, size.rows, size.owner = 48, 36, "C"
events.client_connection_changed()
events.block_owner_changed({}, { block_id = "b" })
events["terminal.size_changed"]({ block_id = "b" })
assert(#timers == 1)
table.remove(timers)()
assert(lines[3] == "applied=48x36 owner=app requests=3 apps=2 lost=1 *ios=48x36 ios=96x40")

apps.clients = { { client_id = "D", info = { platform = "private" } } }
events.client_disconnected()
events.client_connected()
table.remove(timers)()
assert(lines[4] == "applied=48x36 owner=other requests=3 apps=1 lost=0 other=?")
size = nil
events.client_connection_changed()
table.remove(timers)()
assert(lines[5]:match("^unknown"))
events.block_closed({}, { block_id = "elsewhere" })
assert(not stopped)
events.block_closed({}, { block_id = "b" })
assert(stopped)
api.args.layout = 1
local layer = { blocks = { { block_id = "b" } } }
view = { active_window_id = "w", windows = { { window_id = "w", layers = { layer } } } }
size = { columns = 80, rows = 24, desired = {} }
apps.clients = {}
probe()
assert(lines[#lines]:match("apps=0 lost=0 tab=active layer=normal$"))
layer.state = "minimized"
events.session_view_changed()
table.remove(timers)()
assert(lines[#lines]:match("tab=active layer=minimized$"))
view.active_window_id, layer.state = "other", nil
apps.clients = { { info = { platform = "ios" } } }
events.session_view_changed()
events.client_connected()
assert(#timers == 1)
table.remove(timers)()
assert(lines[#lines]:match("apps=1 lost=0 tab=inactive layer=normal ios=%?$"))
view = nil
events.session_view_changed()
table.remove(timers)()
assert(lines[#lines]:match("tab=%? layer=%?"))
print("PASS viewer snapshots and event handling")
