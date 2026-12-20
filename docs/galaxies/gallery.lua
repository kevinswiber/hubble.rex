-- Makes the pictures in ../galaxies.md: three of each kind of big galaxy, side by side, as
-- hubble-hd.lua draws them. Run it again when how they look has changed. It needs LuaJIT, ffmpeg
-- and a POSIX shell, so macOS or Linux, and takes about a quarter of a minute:
--
--   luajit docs/galaxies/gallery.lua          every kind
--   luajit docs/galaxies/gallery.lua ring     one kind
--
-- A picture is a frame of the saver with one big galaxy in the middle of it, about as large as it
-- gets before the view goes through it.

local ffi = require("ffi")
local floor, max, min = math.floor, math.max, math.min

-- The kinds, as `only` names them, and a seed for each of the three that are shown. Another seed is
-- another galaxy.
local KINDS = {
  { "grand", 1, 3, 6 },
  { "pinwheel", 12, 13, 14 },
  { "barred", 22, 23, 25 },
  { "woolly", 31, 33, 34 },
  { "golden", 42, 43, 44 },
  { "ringed", 52, 54, 55 },
  { "pale", 61, 62, 64 },
  { "pair", 72, 73, 74 },
  { "edge", 81, 83, 82 },
  { "lenticular", 91, 93, 96 },
  { "giant", 101, 103, 104 },
  { "irregular", 111, 113, 115 },
  { "sombrero", 121, 122, 124 },
  { "ring", 131, 132, 133 },
  { "cluster", 141, 143, 145 },
  { "dwarf", 151, 152, 153 },
  { "stripped", 163, 164, 165 },
}
-- How many pixels square the pane is that the saver draws for, how much of its middle is kept, how
-- large that ends up, and how wide the line between two is. A sheet of the saver's is no smaller
-- than the pane at this size.
local PANE, KEPT, SIDE, LINE = 1380, 1080, 540, 8
-- The galaxy's radius, as a share of the pane's height. The view enters one at 0.42.
local RADIUS = 0.45
-- How flat a galaxy that lies at a slant looks, at the flattest. Its kind is hard to tell from
-- nearer its edge than this.
local FLATTEST = 0.6

local here = arg[0]:match("^(.*)/[^/]*$") or "."

if not arg[1] then
  -- Each kind in a run of its own, since the saver takes `only` when it is loaded. All at once.
  local runs = {}
  for _, kind in ipairs(KINDS) do
    runs[#runs + 1] = string.format("'%s' '%s' %s &", arg[-1], arg[0], kind[1])
  end
  os.exit(os.execute(table.concat(runs, " ") .. " wait") == 0 and 0 or 1)
end

local seeds
for _, kind in ipairs(KINDS) do
  if kind[1] == arg[1] then
    seeds = { unpack(kind, 2) }
  end
end
if not seeds then
  io.stderr:write("gallery: ", arg[1], " is not a kind of big galaxy.\n")
  os.exit(1)
end

-- With nothing to go through, the galaxy stays on the sheet it came on, and at its brightest.
local saver = assert(loadfile(here .. "/../../hubble-hd.lua"))(
  "library",
  "only=" .. arg[1],
  "group=1",
  "through=0",
  "novae=0",
  "wander=0"
)

---One frame, PANE square: three floats a pixel, up to 255.
---@param seed integer
---@return ffi.cdata* light
local function frame(seed)
  math.randomseed(seed)
  local field = saver.Field.new(PANE, PANE)
  field:prepare()
  field:populate()
  -- The first big galaxy and the small ones that go round it come first. Those are kept, and put
  -- where the galaxy is in the middle and large.
  local near = field.near
  local hero, kept = near.galaxies[1], {}
  for index, galaxy in ipairs(near.galaxies) do
    if index > 1 and galaxy.hero then
      break
    end
    kept[index] = galaxy
  end
  local larger, x, y = RADIUS * near.height / hero.radius, hero.x, hero.y
  for _, galaxy in ipairs(kept) do
    galaxy.x, galaxy.y, galaxy.radius = (galaxy.x - x) * larger, (galaxy.y - y) * larger, galaxy.radius * larger
  end
  hero.flat = max(hero.flat, FLATTEST)
  near.galaxies = kept
  while field:paint() do
  end
  for _, galaxy in ipairs(kept) do
    -- Long enough ago to have come up out of the dark.
    galaxy.born = 9
  end

  local light = ffi.new("float[?]", PANE * PANE * 3)
  for _, sheet in ipairs(field.sheets) do
    field:draw(sheet, 0)
    assert(sheet.image_width == PANE and sheet.image_height == PANE, "a sheet is smaller than PANE")
    local bytes, each = field.bytes, sheet.opaque and 3 or 4
    for at = 0, PANE * PANE - 1 do
      local alpha = each == 4 and bytes[at * 4 + 3] / 255 or 1
      for channel = 0, 2 do
        light[at * 3 + channel] = light[at * 3 + channel] * (1 - alpha) + bytes[at * each + channel] * alpha
      end
    end
  end
  -- The stars of our own galaxy, in front of it all.
  for _, star in ipairs(field:move_stars(9)) do
    local reach = saver.star_reach(PANE, star.step)
    local bytes, wide = saver.star_image(reach, unpack(saver.STAR_HUES[star.hue]))
    local left, top = floor(star.x) - reach, floor(star.y) - reach
    for row = max(0, -top), min(wide, PANE - top) - 1 do
      for column = max(0, -left), min(wide, PANE - left) - 1 do
        local from, at = (row * wide + column) * 4, ((top + row) * PANE + left + column) * 3
        local alpha = bytes[from + 3] / 255
        for channel = 0, 2 do
          light[at + channel] = light[at + channel] * (1 - alpha) + bytes[from + channel] * alpha
        end
      end
    end
  end
  return light
end

-- The middles of the three, in a row, with a line between.
local width = #seeds * KEPT + (#seeds - 1) * LINE
local strip = ffi.new("uint8_t[?]", width * KEPT * 3)
ffi.fill(strip, width * KEPT * 3, 56)
local edge = (PANE - KEPT) / 2
for index, seed in ipairs(seeds) do
  local light = frame(seed)
  for row = 0, KEPT - 1 do
    local from, at = ((row + edge) * PANE + edge) * 3, (row * width + (index - 1) * (KEPT + LINE)) * 3
    for part = 0, KEPT * 3 - 1 do
      strip[at + part] = min(255, light[from + part] + 0.5)
    end
  end
end

local ppm, out = os.tmpname(), here .. "/" .. arg[1] .. ".jpg"
local file = assert(io.open(ppm, "wb"))
file:write(string.format("P6\n%d %d\n255\n", width, KEPT), ffi.string(strip, width * KEPT * 3))
file:close()
local made = os.execute(
  string.format("ffmpeg -v error -y -f image2 -i '%s' -vf scale=-2:%d:flags=lanczos -q:v 4 '%s'", ppm, SIDE, out)
)
os.remove(ppm)
if made ~= 0 then
  io.stderr:write("gallery: ffmpeg could not write ", out, "\n")
  os.exit(1)
end
print(out)
