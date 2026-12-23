-- Check the pixels and their movement without a terminal or a costly painting.
local ffi = require("ffi")
local load_saver = assert(loadfile("hubble-hd.lua"))

-- Long gaps should leave the view where it was and keep the next frame moving.
local wall = 10
local now = load_saver("library").flight_clock(function()
  return wall
end)
local start = now()
for _, gap in ipairs({ 6, 36000 }) do
  wall = wall + gap
  assert(now() == start)
  wall = wall + 0.125
  start = start + 0.125
  assert(now() == start)
end
wall = wall + 5
assert(now() == start + 5)

local function check(scale, samples_wide, samples_high)
  local saver = load_saver("library", "scale=" .. scale)
  local field = saver.Field.new(802, 450)
  local sheet = field.deep
  sheet.count = 0
  local length = field:draw(sheet, 0)
  assert(sheet.width == 802 and sheet.height == 450, "scale changed the simulation")
  assert(sheet.image_width == sheet.width and sheet.image_height == sheet.height, "lost crop precision")
  assert(length == 802 * 450 * 3)
  assert(ffi.sizeof(field.bytes) == 802 * 450 * 4)
  assert(ffi.sizeof(field.light) == samples_wide * samples_high * 12)
  local x, y, w, h = field:window(sheet, 0, 3, sheet.image_width, sheet.image_height)
  assert(x >= 0 and y >= 0 and x + w <= sheet.width and y + h <= sheet.height)
  assert(w < sheet.width and h < sheet.height)

  assert(field:draw(field.pass, 0) == 16, "an empty sheet needs four transparent pixels")
  assert(ffi.string(field.bytes, 16) == string.rep("\0", 16))
  local packer = saver.Packer.new(16)
  assert(not pcall(packer.pack, packer, 1, field.bytes, 4, 4, 4), "packed more than the reserved space")
  assert(not pcall(packer.pack, packer, 1, ffi.new("uint8_t[2]"), 2, 2, 4), "read past the input")
  assert(not pcall(packer.pack, packer, 1, ffi.new("uint8_t[16]"), 2, 1, 4, nil, 2), "read past the last row")
end

check(1, 802, 450)
check(0.5, 401, 225)
check(0.75, 602, 338)
check(0, 201, 113)
check(2, 802, 450)

-- One bright point off center exercises overlapping expansion in both directions.
-- Compare the transmitted RGB and RGBA against the point's unexpanded samples.
local function point(field, sheet, radius)
  sheet.count, sheet.next_hero = 0, 1
  sheet.galaxies = {
    {
      x = -sheet.width / 4,
      y = -sheet.height / 4,
      radius = radius,
      born = 9,
      turn = 0,
      spin = 0,
      bright = 1,
      tint = { 1, 0.8, 0.6 },
      picture = {},
    },
  }
  return field:draw(sheet, 0)
end

local small = load_saver("library", "scale=0.5").Field.new(8, 4)
local large = load_saver("library", "scale=0.25").Field.new(16, 8)
for _, name in ipairs({ "deep", "middle" }) do
  local depth = name == "deep" and 3 or 4
  local n = point(small, small[name], 2)
  assert(point(large, large[name], 4) == n * 4)
  assert(ffi.string(small.bytes, n) ~= string.rep("\0", n))
  for y = 0, 7 do
    for x = 0, 15 do
      local source = (math.floor(y / 2) * 8 + math.floor(x / 2)) * depth
      assert(ffi.string(small.bytes + source, depth) == ffi.string(large.bytes + (y * 16 + x) * depth, depth))
    end
  end
end

-- Same heading and clock. Count the crop changes between replacements.
local function track(load_version, scale, fps)
  local saver = load_version("library", "scale=" .. scale, "novae=0", "detail=0")
  math.randomseed(3)
  local field = saver.Field.new(2560, 1440)
  local crops = {}
  for _, sheet in ipairs({ field.deep, field.middle, field.near }) do
    point(field, sheet, 1)
    local held, ticks = 0, math.floor(sheet.every * fps)
    for tick = 0, ticks do
      local x, y, w, h = field:window(sheet, 0, tick / fps, sheet.image_width, sheet.image_height)
      local crop = table.concat({ x, y, w, h }, ",")
      if tick > 0 and crop == crops[#crops] then
        held = held + 1
      end
      crops[#crops + 1] = crop
    end
    if arg[1] == "--stats" then
      local version = load_version == load_saver and "current" or "earlier"
      print(("%s %d fps scale=%g %s held %d/%d"):format(version, fps, scale, sheet.name, held, ticks))
    end
  end
  return table.concat(crops, " ")
end

local earlier = arg[1] == "--stats" and arg[2] and assert(loadfile(arg[2]))
for _, fps in ipairs({ 24, 60 }) do
  if earlier then
    track(earlier, 0.5, fps)
  end
  assert(track(load_saver, 0.5, fps) == track(load_saver, 1, fps), "half scale changed the zoom steps")
end
print("PASS render_spec")
