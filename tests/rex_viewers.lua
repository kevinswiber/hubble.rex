-- Read-only diagnostic for one Rex terminal. Run outside the observed pane.
--   rex do -s SESSION -b BLOCK tests/rex_viewers.lua [layout=1] [watch=1 --for 60s]
-- An attached app may be looking elsewhere. A request is only a size hint.
-- luacheck: read globals rex
local session, block = rex.session_id, rex.block_id
assert(session and block, "select a session and terminal with -s and -b")
local platforms = { macos = true, ios = true, windows = true, linux = true, web = true, freebsd = true }

local function grid(size)
  return size and ("%dx%d"):format(size.columns, size.rows) or "?"
end

-- This describes the server layout, never the visibility of an OS window.
local layout = rex.args and rex.args.layout == 1
local function placement()
  local view = rex.call("session.view", { session_id = session })
  if view and view.active_window_id then
    for _, window in ipairs(view.windows or {}) do
      for _, layer in ipairs(window.layers or {}) do
        for _, item in ipairs(layer.blocks or {}) do
          if item.block_id == block and window.window_id then
            local tab = window.window_id == view.active_window_id and "active" or "inactive"
            return " tab=" .. tab .. " layer=" .. (layer.state == "minimized" and "minimized" or "normal")
          end
        end
      end
    end
  end
  return " tab=? layer=?"
end

local function snapshot()
  local apps = rex.call("client.list", { session_id = session, kinds = { "app" } })
  local size = rex.block.call("com.superlogical.terminal", "size", {
    session_id = session,
    block_id = block,
  })
  if not apps or not size or type(size.desired) ~= "table" then
    return "unknown (could not read app connections and size requests)"
  end

  local requests = {}
  for _, item in ipairs(size.desired) do
    if item.client_id then
      requests[item.client_id] = item
    end
  end
  local owner = size.owner and "other" or "none"
  local grids, lost = {}, 0
  for _, app in ipairs(apps.clients or {}) do
    if app.connection_state == "lost" then
      lost = lost + 1
    else
      local owns = app.client_id and app.client_id == size.owner
      if owns then
        owner = "app"
      end
      local platform = (app.info or {}).platform
      if not platforms[platform] then
        platform = "other"
      end
      grids[#grids + 1] = (owns and "*" or "") .. platform .. "=" .. grid(requests[app.client_id])
    end
  end
  table.sort(grids)
  local summary = ("applied=%s owner=%s requests=%d apps=%d lost=%d"):format(
    grid(size),
    owner,
    #size.desired,
    #grids,
    lost
  )
  if layout then
    summary = summary .. placement()
  end
  if #grids == 0 then
    return summary
  end
  return summary .. " " .. table.concat(grids, " ")
end

local last, pending
local function report()
  pending = nil
  local line = snapshot()
  if line ~= last then
    print(line)
  end
  last = line
end

if rex.args and rex.args.watch == 1 then
  -- One refresh per burst. Attaching, taking ownership and requesting a
  -- size are separate operations. A non-owner resize can be silent.
  local function changed()
    if not pending then
      pending = rex.after(0.2, report)
    end
  end
  if layout then
    rex.on("session_view_changed", changed)
  end
  rex.on("client_connected", changed)
  rex.on("client_disconnected", changed)
  rex.on("client_connection_changed", changed)
  rex.on("block_owner_changed", function(_, ev)
    if ev.block_id == block then
      changed()
    end
  end)
  rex.on("terminal.size_changed", function(ctx)
    if ctx.block_id == block then
      changed()
    end
  end)
  rex.on("block_closed", function(_, ev)
    if ev.block_id == block then
      rex.stop(0)
    end
  end)
end
report()
