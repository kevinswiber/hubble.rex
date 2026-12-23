-- Compare both packers on exactly the same pixels. See docs/rendering.md.
-- Run from the repository root, with the absolute path of the Rust library.
local ffi = require("ffi")
local load_saver = assert(loadfile("hubble-hd.lua"))
local saver = load_saver("library")
local native = load_saver("library", "encoder=" .. assert(arg[1], "give the path of the Rust encoder"))
math.randomseed(3)
local field = saver.Field.new(2560, 1440)
local function new_lane(name, library)
  return { name = name, packer = library.Packer.new(ffi.sizeof(field.bytes)), elapsed = 0, sent = 0 }
end
local lua, rust = new_lane("LuaJIT + zlib", saver), new_lane("Rust + libdeflate", native)
assert(lua.packer.stream, "this comparison requires zlib")
local count = 0

local function pack(sheet, lane)
  local start = saver.now()
  lane.room =
    lane.packer:pack(42, field.bytes, sheet.image_width, sheet.image_height, sheet.opaque and 3 or 4, lane.room)
  lane.elapsed = lane.elapsed + (saver.now() - start)
  lane.sent = lane.sent + lane.room.length
end

field:prepare()
field:populate()
while field:paint() do
end
-- Sample the approach, hand-off and flight through the galaxy. Alternate who goes first.
for step = 0, 36 do
  for _, sheet in ipairs({ field.near, field.pass }) do
    field:draw(sheet, step == 0 and 0 or 0.5)
    if sheet.image_width > 2 then
      pack(sheet, count % 2 == 0 and lua or rust)
      pack(sheet, count % 2 == 0 and rust or lua)
      count = count + 1
    end
  end
end
assert(count > 37, "did not reach the foreground galaxy")
for _, lane in ipairs({ lua, rust }) do
  print(("%s: %d images, %.1f ms, %.2f MB"):format(lane.name, count, lane.elapsed * 1000, lane.sent / 1e6))
end
