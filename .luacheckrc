-- lua/ and savers/ run in Rex's own Lua, which is Lua 5.1. hubble-hd.lua and the gallery run under
-- LuaJIT.
std = "lua51"

files["hubble-hd.lua"] = { std = "luajit" }
files["docs/galaxies/gallery.lua"] = { std = "luajit" }
files["tests/**"] = { std = "luajit" }

-- Line length is enforced by StyLua (which preserves unbreakable string literals).
max_line_length = false
