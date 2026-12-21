-- Check scale and crop calculations without a terminal, a clock or a costly painting.
local ffi = require("ffi")
local load_saver = assert(loadfile("hubble-hd.lua"))

local function check(scale, expected_width, expected_height)
  local saver = load_saver("library", "scale=" .. scale)
  local field = saver.Field.new(802, 450)
  local sheet = field.deep
  -- No specks. The opaque background still needs all its pixels.
  sheet.count = 0
  local length = field:draw(sheet, 0)
  assert(sheet.width == 802 and sheet.height == 450, "scale changed the simulation")
  assert(sheet.image_width == expected_width and sheet.image_height == expected_height)
  assert(length == expected_width * expected_height * 3)
  assert(ffi.sizeof(field.bytes) == expected_width * expected_height * 4)
  local x, y, w, h = field:window(sheet, 0, 3, sheet.image_width, sheet.image_height)
  assert(x >= 0 and y >= 0 and x + w <= expected_width and y + h <= expected_height)
  assert(w < expected_width and h < expected_height)

  assert(field:draw(field.pass, 0) == 16, "an empty sheet needs four transparent pixels")
  assert(ffi.string(field.bytes, 16) == string.rep("\0", 16))
  local packer = saver.Packer.new(16)
  assert(not pcall(packer.pack, packer, 1, field.bytes, 4, 4, 4), "packed more than the reserved space")
  assert(not pcall(packer.pack, packer, 1, ffi.new("uint8_t[2]"), 2, 2, 4), "read past the input")
end

check(1, 802, 450)
check(0.5, 400, 224)
check(0, 200, 112)
check(2, 802, 450)
print("PASS render_spec")
