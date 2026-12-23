-- An endless zoom through a deep field, after the Hubble Space Telescope's pictures of one, drawn
-- in real pixels with the Kitty graphics protocol. Runs under LuaJIT, in a terminal that has the
-- protocol, until a key or a click. savers/hubble.lua draws the same thing in characters.
--
-- There are three sheets of galaxies, one behind another, and the nearer ones grow faster. A sheet
-- is an image that the terminal keeps. Every frame only says which part of it to show, a little
-- less each time, which is the zoom, and takes a few bytes. Before a sheet starts to look soft, a
-- sharp one drawn for where the zoom has got to takes its place.
--
-- Three more sheets in front are for going through a big galaxy. The galaxy moves on to one of them
-- when it is near, and that one speeds up as anything does that the view is about to pass. The other
-- two have the galaxy's glowing gas and its stars, which go by faster still, each at its own speed.
--
-- Everything moves away from the point that the view is heading for, as it does on the way through
-- anything. That point strays about the pane: the view holds a heading, then swings to another.

if not jit then
  -- Rex's own Lua has no ffi and is many times too slow for this. screensaver.rex runs a saver in
  -- it unless the config names a command for the saver, as require("hubble").savers() does.
  error(
    "Hubble HD runs under LuaJIT, not Rex's own Lua. Give screensaver.rex the savers that "
      .. 'require("hubble").savers() returns, which start it with LuaJIT, and reload the Rex config.',
    0
  )
end
local ffi = require("ffi")

-- What can be set. Each can also be given as name=value when this is run, which is the quick way
-- to try one out:
--
--   luajit hubble-hd.lua speed=2 wander=0 only=pair,ring
local OPTIONS = {
  -- How fast the view moves in. 2 is twice as fast.
  speed = 1,
  -- How often to move the images the terminal keeps. The flight still runs in real time.
  fps = 60,
  -- The fraction of each sheet's width and height to draw. Half is a quarter of the pixels.
  scale = 1,
  -- Pace replacement images in megabits per second. 0 sends them as soon as they are ready.
  mbps = 0,
  -- Optional absolute path to the Rust encoder built with the luajit feature.
  encoder = "",
  -- How long the wait is between one lot of big galaxies and the next. 2 is twice as long.
  space = 1,
  -- How many big galaxies come together, at the most. They gather in groups, as they do.
  group = 3,
  -- How near the view passes a big galaxy, at the nearest and at the farthest, in its own radii
  -- from its middle. Under 1 goes through its disk.
  pass_near = 0.5,
  pass_far = 0.6,
  -- How far the view's heading strays from the middle of the pane. At 0 it keeps to the middle,
  -- and everything comes out of there. At 1 it goes as far as the edges.
  wander = 0.5,
  -- About how many seconds it keeps one heading, and how many it takes to swing to the next.
  hold = 30,
  swing = 10,
  -- How fast the galaxies turn. 0 stops them.
  turn = 1,
  -- How large a galaxy is before it starts to turn: its radius, as a share of the pane's height.
  -- It is up to speed at three times that. Smaller ones cover too few pixels to turn evenly.
  turn_at = 0.07,
  -- What going through a big galaxy looks like. At 0 it only fades out as it nears. Above that it
  -- comes on faster and faster until it is past, and its stars stream by: 2 is twice as many stars.
  through = 1,
  -- How large a galaxy is when the view starts to go through it: its radius, as a share of the
  -- pane's height.
  enter = 0.42,
  -- How much of a galaxy's glowing gas goes by on the way through it, in curtains like an aurora's.
  -- 0 is none, and twice the number is twice as much.
  gas = 1.8,
  -- How much the light in the middle of a big galaxy shows on its dust: the side of a lane that
  -- faces the middle lit, and what is behind the lane in its shade. 0 is none.
  relief = 1,
  -- How many small galaxies keep a big one company: 1 is up to three each, and 0 is none.
  companions = 1,
  -- How often a star blows up in one of the big galaxies and outshines the rest of it for a few
  -- seconds: 1 is about once a minute, 10 is about every six seconds, and 0 is never.
  novae = 10,
  -- How sharp a big galaxy is from close by: 0, 1 or 2. Each step up is a larger picture of every
  -- big galaxy and more pixels to show it on, and takes more of the processor and of memory: 2
  -- has all the pixels the pane has.
  detail = 2,
  -- How many small far galaxies there are. 2 is twice as many.
  crowd = 1,
  -- How many of our own galaxy's stars are in the way.
  stars = 5,
  -- Only these kinds of big galaxy, to have a look at them, with commas between: any of spiral,
  -- pair, edge, lenticular, giant, irregular, sombrero, ring, cluster, dwarf and stripped, and of
  -- the spirals grand, pinwheel, barred, woolly, golden, ringed and pale. docs/galaxies.md has
  -- pictures of each.
  only = "",
  -- A number other than 0 gives the same show each time.
  seed = 0,
  -- 1 takes it that the terminal can show images without asking it, for one that can but doesn't
  -- say so.
  trust = 0,
}
for _, word in ipairs({ ... }) do
  local name, value = tostring(word):match("^([%a_]+)=(.*)$")
  if name then
    local number = type(OPTIONS[name]) == "number"
    local parsed = number and tonumber(value)
    if OPTIONS[name] == nil or number and (not parsed or parsed ~= parsed or math.abs(parsed) == math.huge) then
      local names = {}
      for known in pairs(OPTIONS) do
        names[#names + 1] = known
      end
      table.sort(names)
      io.stderr:write(
        "hubble-hd: ",
        word,
        " is not a setting. The settings are ",
        table.concat(names, ", "),
        ", and all but `only` and `encoder` take a number.\n"
      )
      os.exit(1)
    end
    OPTIONS[name] = parsed or value
  end
end
-- Kept to what works.
OPTIONS.speed, OPTIONS.space = math.max(0.05, OPTIONS.speed), math.max(0.05, OPTIONS.space)
OPTIONS.group, OPTIONS.stars = math.max(1, math.floor(OPTIONS.group)), math.max(0, math.floor(OPTIONS.stars))
OPTIONS.pass_near = math.max(0, OPTIONS.pass_near)
OPTIONS.pass_far = math.max(OPTIONS.pass_near, OPTIONS.pass_far)
OPTIONS.wander = math.max(0, math.min(0.9, OPTIONS.wander))
OPTIONS.hold, OPTIONS.swing = math.max(1, OPTIONS.hold), math.max(1, OPTIONS.swing)
OPTIONS.turn, OPTIONS.crowd = math.max(0, OPTIONS.turn), math.max(0, OPTIONS.crowd)
OPTIONS.turn_at, OPTIONS.through = math.max(0.001, OPTIONS.turn_at), math.max(0, OPTIONS.through)
OPTIONS.enter = math.max(0.2, math.min(0.8, OPTIONS.enter))
OPTIONS.detail = math.max(0, math.min(2, math.floor(OPTIONS.detail + 0.5)))
OPTIONS.gas = math.max(0, OPTIONS.gas)
OPTIONS.companions, OPTIONS.novae = math.max(0, OPTIONS.companions), math.max(0, OPTIONS.novae)

local FPS = math.max(1, math.min(60, math.floor(OPTIONS.fps)))
OPTIONS.scale = math.max(0.25, math.min(1, OPTIONS.scale))
local UPLOAD_RATE = OPTIONS.mbps > 0 and math.max(1, OPTIONS.mbps) * 1e6 / 8 or nil
-- The most pixels in a sheet. The terminal stretches it to the pane.
local SHEET_PIXELS = 2.4e6
-- The sheets, from the back. `doubling` is how many seconds it takes to double in size, and
-- `growth` the most it grows before a sharp one replaces it. `share` is of SHEET_PIXELS.
local SHEETS = {
  { name = "deep", doubling = 26, growth = 1.10, share = 1.0 },
  { name = "middle", doubling = 11, growth = 1.10, share = 0.8 },
  { name = "near", doubling = 6, growth = 1.09, share = 0.85 },
  -- A big galaxy that the view is going through. It keeps up with the sheet behind until one
  -- comes, and there is nothing on it otherwise. It has more pixels than the rest, since this is
  -- where a galaxy is seen from nearest, and is drawn on fewer whenever fewer will do.
  { name = "pass", doubling = 6, growth = 1.1, share = ({ 0.85, 1.4, 2.1 })[OPTIONS.detail + 1] },
  -- That galaxy's glowing gas, which goes by between it and its stars. It is soft, so few pixels
  -- will do.
  { name = "veil", doubling = 3.5, growth = 1.35, share = 0.2 },
  -- That galaxy's stars.
  { name = "through", doubling = 2.4, growth = 1.15, share = 0.6 },
}
-- How fast the big galaxies turn, at the least and at the most, in degrees a second. The terminal
-- can't turn an image, so a sheet is drawn again whenever the edge of something on it has gone
-- TURN_STEP pixels, but no more often than TURN_FPS. A step has to be well under a pixel, or it
-- shows as a tick.
local HERO_TURN = { 1.2, 2.2 }
local TURN_STEP, TURN_FPS = 0.5, 10
-- Big galaxies come by every time the near sheet has doubled in size about this many times.
local HERO_WAIT = 2.1
-- How many pixels across a big galaxy's own picture is.
local HERO_PIXELS = ({ 1024, 1280, 1536 })[OPTIONS.detail + 1]
-- Stars of our own galaxy have the four spikes that Hubble's mirror mount gives them.
local STAR_DOUBLING = 15
-- Input in the first moments is the key or the hand that started this.
local GRACE_SECONDS = 0.5

local floor, sqrt, sin, cos, exp, log = math.floor, math.sqrt, math.sin, math.cos, math.exp, math.log
local atan2, random, max, min, pi = math.atan2, math.random, math.max, math.min, math.pi
local TAU = 2 * pi

ffi.cdef([[
typedef struct { unsigned short rows, columns, width, height; } hubble_size;
typedef struct { long seconds, nanoseconds; } hubble_time;
typedef struct { int fd; short events, revents; } hubble_poll;
int ioctl(int, unsigned long, ...);
int isatty(int);
int clock_gettime(int, hubble_time *);
int poll(hubble_poll *, unsigned int, int);
long read(int, void *, size_t);
long write(int, const void *, size_t);
typedef struct {
  const unsigned char *next_in; unsigned int avail_in; unsigned long total_in;
  unsigned char *next_out; unsigned int avail_out; unsigned long total_out;
  const char *msg; void *state; void *zalloc; void *zfree; void *opaque;
  int data_type; unsigned long adler; unsigned long reserved;
} hubble_zlib;
const char *zlibVersion(void);
int deflateInit_(hubble_zlib *, int, const char *, int);
int deflate(hubble_zlib *, int);
int deflateReset(hubble_zlib *);
int deflateEnd(hubble_zlib *);
void *rex_saver_new_v1(void);
bool rex_saver_start_v1(void *, uint32_t, uint32_t, uint32_t, const uint8_t *, size_t);
bool rex_saver_edit_v1(void *, uint32_t, uint32_t, uint32_t, const uint8_t *, size_t, uint32_t);
intptr_t rex_saver_wait_v1(void *, uint32_t, const uint8_t **);
void rex_saver_free_v1(void *);
unsigned long deflateBound(hubble_zlib *, unsigned long);
]])
local C = ffi.C
local MAC, WINDOWS = ffi.os == "OSX", ffi.os == "Windows"
if WINDOWS then
  -- Windows has its own ways to tell the time and to talk to a terminal.
  ffi.cdef([[
typedef struct {
  uint16_t kind, unused; int32_t down; uint16_t repeats, key, scan, letter; uint32_t state;
} hubble_event;
typedef struct {
  int16_t width, height, x, y; uint16_t colors; int16_t left, top, right, bottom, most_width, most_height;
} hubble_screen;
void *GetStdHandle(uint32_t);
int GetConsoleMode(void *, uint32_t *);
int SetConsoleMode(void *, uint32_t);
int GetConsoleScreenBufferInfo(void *, hubble_screen *);
int ReadConsoleInputW(void *, hubble_event *, uint32_t, uint32_t *);
int WriteFile(void *, const void *, uint32_t, uint32_t *, void *);
uint32_t WaitForSingleObject(void *, uint32_t);
int QueryPerformanceCounter(int64_t *);
int QueryPerformanceFrequency(int64_t *);
uint32_t timeBeginPeriod(uint32_t);
uint32_t timeEndPeriod(uint32_t);
int SetDllDirectoryA(const char *);
]])
  -- Windows looks for a library in the folder a program was started in before it looks along the
  -- PATH, and that folder can be anyone's. This has it leave that folder out.
  C.SetDllDirectoryA("")
end

---The time, in seconds, from a clock that only goes forward.
local system_time
if WINDOWS then
  local ticks, rate = ffi.new("int64_t[1]"), ffi.new("int64_t[1]")
  C.QueryPerformanceFrequency(rate)
  local second = tonumber(rate[0])
  function system_time()
    C.QueryPerformanceCounter(ticks)
    return tonumber(ticks[0]) / second
  end
else
  local time_box = ffi.new("hubble_time")
  function system_time()
    C.clock_gettime(MAC and 6 or 1, time_box)
    return tonumber(time_box.seconds) + tonumber(time_box.nanoseconds) / 1e9
  end
end

-- After sleep or a stalled terminal, resume from the last view. Trying to draw
-- hours of exponential growth in one step can leave the painter stuck.
local function flight_clock(read_time)
  local last = read_time()
  local elapsed = last
  return function()
    local at = read_time()
    local step = at - last
    last = at
    if step <= 5 then
      elapsed = elapsed + step
    end
    return elapsed
  end
end
local now = flight_clock(system_time)

-- Drawing takes longer than a frame, so it is done a little at a time between frames: anything
-- slow calls `pause` often, and it comes back once there is time again.
local pause_at = math.huge
local function pause()
  if now() >= pause_at then
    coroutine.yield()
  end
end

-- Noise -------------------------------------------------------------------------------------

local LATTICE = ffi.new("float[?]", 65536)
local function smooth_noise(x, y)
  local ix, iy = floor(x), floor(y)
  local fx, fy = x - ix, y - iy
  fx, fy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
  local x0, y0 = ix % 256, iy % 256
  local x1, y1 = (x0 + 1) % 256, (y0 + 1) % 256 * 256
  y0 = y0 * 256
  local top = LATTICE[y0 + x0] + (LATTICE[y0 + x1] - LATTICE[y0 + x0]) * fx
  local bottom = LATTICE[y1 + x0] + (LATTICE[y1 + x1] - LATTICE[y1 + x0]) * fx
  return top + (bottom - top) * fy
end

-- From 0 to 1, and rougher the more octaves it has.
local function clouds(x, y, octaves)
  local sum, weight, total = 0, 1, 0
  for _ = 1, octaves do
    sum, total = sum + weight * smooth_noise(x, y), total + weight
    x, y, weight = x * 2.03 + 17.1, y * 2.03 + 9.7, weight * 0.55
  end
  return sum / total
end

-- Pictures of galaxies, from above ------------------------------------------------------------

-- Light is kept as a whole number of these parts.
local UNIT = 8192

---Half the size, each pixel the average of four.
local function halve(light, size)
  local half = size / 2
  local smaller = ffi.new("float[?]", half * half * 3)
  for j = 0, half - 1 do
    for i = 0, half - 1 do
      local from, to = (2 * j * size + 2 * i) * 3, (j * half + i) * 3
      for channel = 0, 2 do
        local at = from + channel
        smaller[to + channel] = (light[at] + light[at + 3] + light[at + size * 3] + light[at + size * 3 + 3]) / 4
      end
    end
  end
  return smaller
end

---Add a smaller picture to a larger one, smoothly stretched to its size.
local function spread(small, small_size, light, size, keep, amount)
  local ratio, limit = small_size / size, small_size - 1.001
  for j = 0, size - 1 do
    local v = min(limit, max(0, (j + 0.5) * ratio - 0.5))
    local iv = floor(v)
    local fv = v - iv
    for i = 0, size - 1 do
      local u = min(limit, max(0, (i + 0.5) * ratio - 0.5))
      local iu = floor(u)
      local fu = u - iu
      local a, at = (iv * small_size + iu) * 3, (j * size + i) * 3
      local b = a + small_size * 3
      for channel = 0, 2 do
        local top = small[a + channel] * (1 - fu) + small[a + 3 + channel] * fu
        local bottom = small[b + channel] * (1 - fu) + small[b + 3 + channel] * fu
        light[at + channel] = light[at + channel] * keep + amount * (top * (1 - fv) + bottom * fv)
      end
    end
    if size > 300 then
      pause()
    end
  end
end

-- Gas and dust scatter the light that goes through them, so it spreads from the bright parts over
-- everything near, and a little over everything. `SCATTER` is how much of the light does.
local SCATTER = 0.5
local function diffuse(light, size, scatter)
  scatter = scatter or SCATTER
  local sizes, pictures = { size }, { light }
  while sizes[#sizes] > 8 do
    pictures[#pictures + 1] = halve(pictures[#pictures], sizes[#sizes])
    sizes[#sizes + 1] = sizes[#sizes] / 2
    pause()
  end
  -- From the widest glow to the tightest, each one on top of the last.
  for index = #sizes - 1, 3, -1 do
    spread(pictures[index + 1], sizes[index + 1], pictures[index], sizes[index], 0.42, 0.62)
  end
  local glow, glow_size = pictures[3], sizes[3]
  for j = 0, glow_size - 1 do
    for i = 0, glow_size - 1 do
      -- None past the edge of the picture.
      local u, v = (i + 0.5) * 2 / glow_size - 1, (j + 0.5) * 2 / glow_size - 1
      local left = max(0, min(1, (1 - sqrt(u * u + v * v)) / 0.4))
      left = left * left * (3 - 2 * left)
      for at = (j * glow_size + i) * 3, (j * glow_size + i) * 3 + 2 do
        glow[at] = glow[at] * left
      end
    end
  end
  spread(glow, glow_size, light, size, 1 - scatter * 0.45, scatter)
end

---Add a round glow to a picture. `x`, `y` and how `wide` it is are in pixels.
local function dab(light, size, x, y, wide, red, green, blue)
  if wide < 0.55 then
    -- No narrower than shows, and no more light for it.
    local less = wide * wide / 0.3025
    wide, red, green, blue = 0.55, red * less, green * less, blue * less
  end
  local reach, sharp = wide * 2.4 + 0.5, 1 / (wide * wide)
  for py = max(0, floor(y - reach)), min(size - 1, floor(y + reach)) do
    local dy = py + 0.5 - y
    for px = max(0, floor(x - reach)), min(size - 1, floor(x + reach)) do
      local dx = px + 0.5 - x
      local amount, at = exp(-(dx * dx + dy * dy) * sharp), (py * size + px) * 3
      light[at] = light[at] + red * amount
      light[at + 1] = light[at + 1] + green * amount
      light[at + 2] = light[at + 2] + blue * amount
    end
  end
end

---Call `place` at `count` places, more of them where `map` is larger. `most` is the largest that
---counts for more.
local function sprinkle(map, size, count, most, place)
  local tries = count * 60
  while count > 0 and tries > 0 do
    local x, y = random() * size, random() * size
    local here = map[floor(y) * size + floor(x)]
    if here > random() * most then
      place(x, y, here)
      count = count - 1
    end
    tries = tries - 1
    if tries % 4096 == 0 then
      pause()
    end
  end
end

---Light a galaxy's dust from its middle. The side of a lane that faces the middle catches the
---light, and what lies behind the lane is in its shade. Both wear off with distance from the
---middle, as its light does.
---@param thick ffi.cdata* How thick the dust is at each place.
---@param lamp table How far the middle's light has its `reach`, how `bright` it is, and its `tint`.
local function relief(light, size, thick, lamp)
  local strength = OPTIONS.relief
  if strength <= 0 then
    return
  end
  -- The slope of the dust is taken between two places this far to either side.
  local step, half = max(1.5, size / 340), size / 2
  local bulge, tint = lamp.reach * 0.16, lamp.tint
  local reach = 0.12 + 2 * bulge
  local function at(x, y)
    local i, j = floor(x), floor(y)
    local fx, fy = x - i, y - j
    local place = j * size + i
    return (thick[place] * (1 - fx) + thick[place + 1] * fx) * (1 - fy)
      + (thick[place + size] * (1 - fx) + thick[place + size + 1] * fx) * fy
  end
  local edge = math.ceil(step) + 1
  for j = edge, size - edge - 1 do
    local v = (j + 0.5) / half - 1
    for i = edge, size - edge - 1 do
      local u = (i + 0.5) / half - 1
      local r = sqrt(u * u + v * v)
      if r > 0.004 and r < 0.97 then
        local dx, dy = u / r * step, v / r * step
        local slope = at(i + dx, j + dy) - at(i - dx, j - dy)
        -- Not in the middle itself, where the light is on every side.
        local out = min(1, max(0, (r - 0.5 * bulge) / (1.5 * bulge)))
        local near = strength * lamp.bright * out * out * (3 - 2 * out) / (1 + (r / reach) * (r / reach))
        local place = (j * size + i) * 3
        if slope > 0 then
          -- Little of it comes back out of the thick of a lane.
          local lit = 0.36 * near * slope / (1 + slope) * exp(-0.8 * thick[j * size + i])
          light[place] = light[place] + lit * tint[1]
          light[place + 1] = light[place + 1] + lit * tint[2]
          light[place + 2] = light[place + 2] + lit * tint[3]
        else
          local shade = 1 / (1 - 1.5 * near * slope / (1 - slope))
          light[place], light[place + 1], light[place + 2] =
            light[place] * shade, light[place + 1] * shade, light[place + 2] * shade
        end
      end
    end
    pause()
  end
end

---A square picture, and smaller copies of it for when it is far off, the smallest first.
---@param size integer
---@param paint fun(u: number, v: number, r: number): number, number, number, number?, number? The
---light at a place, how thick two kinds of thing are there, and how thick the dust is.
---@param scatter? fun(light: ffi.cdata*, first: table, second: table) Adds those things. A table
---has the `map` and its `mean`.
---@param glow? number How much of the light scatters, if not SCATTER.
---@param lamp? table The light in the middle, for `relief`.
local function picture(size, paint, scatter, glow, lamp)
  local light = ffi.new("float[?]", size * size * 3)
  local thick = lamp and ffi.new("float[?]", size * size)
  local first = scatter and { map = ffi.new("float[?]", size * size), mean = 0 }
  local second = scatter and { map = ffi.new("float[?]", size * size), mean = 0 }
  for j = 0, size - 1 do
    local v = (j + 0.5) * 2 / size - 1
    for i = 0, size - 1 do
      local u = (i + 0.5) * 2 / size - 1
      local r = sqrt(u * u + v * v)
      if r < 1 then
        local at = j * size + i
        local red, green, blue, one, other, dust = paint(u, v, r)
        light[at * 3], light[at * 3 + 1], light[at * 3 + 2] = red, green, blue
        if thick then
          thick[at] = dust or 0
        end
        if scatter then
          one, other = one or 0, other or 0
          first.map[at], second.map[at] = one, other
          first.mean, second.mean = first.mean + one, second.mean + other
        end
      end
    end
    pause()
  end
  if thick then
    relief(light, size, thick, lamp)
  end
  if scatter then
    first.mean, second.mean = first.mean / (size * size), second.mean / (size * size)
    scatter(light, first, second)
  end
  pause()
  if size >= 256 then
    -- Nothing is as sharp as a pixel: a telescope spreads every point a little.
    spread(halve(light, size), size / 2, light, size, 0.62, 0.38)
    pause()
  end
  diffuse(light, size, glow)
  local level
  while true do
    local count = size * size * 3
    local parts = ffi.new("uint16_t[?]", count)
    for at = 0, count - 1 do
      parts[at] = min(65535, light[at] * UNIT + 0.5)
    end
    -- Each one knows the next larger.
    level = { size = size, parts = parts, larger = level }
    pause()
    if size <= 4 or size % 2 == 1 then
      return level
    end
    light, size = halve(light, size), size / 2
  end
end

-- From 1 in the middle to 0 at the edge.
local function fade(r, from)
  local left = min(1, (1 - r) / (1 - from))
  return left * left * (3 - 2 * left)
end

-- From 0 at `from` to 1 at `to`.
local function smooth(from, to, x)
  local t = min(1, max(0, (x - from) / (to - from)))
  return t * t * (3 - 2 * t)
end

-- A thin line wherever noise crosses its middle, and the thinner the higher `power` is.
local function vein(x, y, octaves)
  return 1 - math.abs(2 * clouds(x, y, octaves) - 1)
end

-- What a galaxy is made of. Its old stars are golden. Its young ones are blue, of two shades. The
-- clouds that stars are born in glow pink, and dust takes more of the blue out of light than of
-- the red.
local WARM = { { 1, 0.86, 0.62 }, { 1, 0.78, 0.5 }, { 1, 0.91, 0.74 }, { 1, 0.82, 0.62 } }
local COOL = {
  { { 0.56, 0.78, 1.25 }, { 0.76, 0.87, 1.15 } },
  { { 0.45, 0.88, 1.2 }, { 0.62, 0.74, 1.3 } },
  { { 0.6, 0.72, 1.3 }, { 0.84, 0.74, 1.2 } },
  { { 0.7, 0.86, 1.15 }, { 0.95, 0.9, 1.02 } },
  { { 0.5, 0.8, 1.3 }, { 0.66, 0.92, 1.1 } },
}
local GLOW = { { 1.2, 0.3, 0.46 }, { 1.15, 0.34, 0.7 }, { 1.25, 0.4, 0.36 }, { 1.05, 0.36, 0.9 } }
local DUST = { { 0.5, 0.9, 1.4 }, { 0.42, 0.95, 1.6 }, { 0.62, 0.95, 1.25 } }

-- Kinds of spiral. `arms` is how many, `wind` how tightly they wind, `rough` how far they stray,
-- `width` how wide they are, of the way to the next, and `flock` how much of the disk is in short
-- scraps of arm rather than long ones. `core` is how much the old stars in the middle outshine the
-- rest, `young` and `glow` how bright the arms and their clouds are, `dust` how much of that there
-- is, and `lopsided` how much more of the disk is on one side. `bar` and `ring` are there or not.
local KINDS = {
  { name = "grand", odds = 27, arms = { 2, 2 }, wind = 2.9, rough = 0.5, width = 0.13, flock = 0.12 },
  { name = "pinwheel", odds = 19, arms = { 3, 5 }, wind = 2.3, rough = 1.2, width = 0.17, flock = 0.4 },
  { name = "barred", odds = 17, arms = { 2, 2 }, wind = 4.4, rough = 0.35, width = 0.12, flock = 0.1 },
  { name = "woolly", odds = 13, arms = { 3, 5 }, wind = 3.6, rough = 1.3, width = 0.2, flock = 0.62 },
  { name = "golden", odds = 11, arms = { 2, 2 }, wind = 4.3, rough = 0.4, width = 0.1, flock = 0.2 },
  { name = "ringed", odds = 5, arms = { 2, 3 }, wind = 3.6, rough = 0.7, width = 0.14, flock = 0.3 },
  { name = "pale", odds = 8, arms = { 2, 3 }, wind = 3.3, rough = 0.5, width = 0.2, flock = 0.15 },
}
local TRAITS = {
  grand = { core = 1, young = 1.1, glow = 1.2, dust = 1.2 },
  pinwheel = { core = 0.5, young = 1.25, glow = 1.5, dust = 1, lopsided = 0.3 },
  barred = { core = 0.85, young = 1.1, glow = 1.1, dust = 1.1, bar = true },
  woolly = { core = 1.1, young = 0.9, glow = 0.8, dust = 1.5 },
  golden = { core = 1.6, young = 0.7, glow = 0.6, dust = 1.3 },
  ringed = { core = 0.9, young = 0.8, glow = 1.1, dust = 0.8, ring = true },
  -- One that has all but stopped making stars.
  pale = { core = 1.25, young = 0.36, glow = 0.15, dust = 0.9 },
}
for _, kind in ipairs(KINDS) do
  for key, value in pairs(TRAITS[kind.name]) do
    kind[key] = value
  end
end

---@param plain? boolean Not one with a bar.
local function pick_kind(plain)
  local roll = random(100)
  for _, kind in ipairs(KINDS) do
    roll = roll - kind.odds
    if roll <= 0 then
      return plain and TRAITS[kind.name].bar and KINDS[1] or kind
    end
  end
  return KINDS[1]
end

---A cloud that stars are being born in: a few puffs of glowing gas, and the hot stars that light
---it a little to one side. `wide` is in pixels.
local function nebula(light, size, x, y, wide, bright, glow)
  local red, green, blue = bright * glow[1] * 0.55, bright * glow[2] * 0.55, bright * glow[3] * 0.55
  for _ = 1, wide > 1.6 and 2 + floor(wide) or 1 do
    local off, way, part = wide > 1.6 and wide * 0.9 * sqrt(random()) or 0, random() * TAU, 0.35 + 0.4 * random()
    dab(light, size, x + off * cos(way), y + off * sin(way), wide * part, red, green, blue)
  end
  for _ = 1, wide > 3 and 3 or 1 do
    local off, way = wide * 0.5 * random(), random() * TAU
    dab(
      light,
      size,
      x + off * cos(way),
      y + off * sin(way),
      max(0.6, wide * 0.22),
      bright * 0.8,
      bright * 0.7,
      bright * 0.8
    )
  end
end

---Scatter over a picture what new stars bring: glowing clouds where `births` is high, and
---clusters and the brightest single stars where `stars` is. The counts are for a picture 1024
---wide whose galaxy fills it, and `scale` is how much smaller this one is.
local function newborn(light, size, scale, stars, births, cool, glow, clouded, clusters, singles)
  local area = scale * scale
  local ar, ag, ab, br, bg, bb = cool[1][1], cool[1][2], cool[1][3], cool[2][1], cool[2][2], cool[2][3]
  -- The clouds that stars are born in: most of them small, a few very large, and in bunches.
  sprinkle(births.map, size, floor(clouded * area), births.mean * 4, function(x, y)
    local most = 0.8 + 6 * random() ^ 4
    for index = 1, random(1, 6) do
      local wide, bright = (index == 1 and most or 0.7 + most * 0.6 * random()) * scale, 0.3 + 0.6 * random()
      local away, toward = index == 1 and 0 or most * (1 + 3 * random()) * scale, random() * TAU
      nebula(light, size, x + away * cos(toward), y + away * sin(toward), wide, bright, glow)
    end
  end)
  -- Clusters of young stars.
  sprinkle(stars.map, size, floor(clusters * area), stars.mean * 4, function(x, y)
    local wide, bright, hue = (0.7 + 1.5 * random() ^ 2) * scale, 0.1 + 0.8 * random() ^ 3, random()
    dab(
      light,
      size,
      x,
      y,
      wide,
      bright * (ar + (br - ar) * hue),
      bright * (ag + (bg - ag) * hue),
      bright * (ab + (bb - ab) * hue)
    )
  end)
  if size > 300 then
    -- And single stars: the brightest of them are blue, and a few are red.
    sprinkle(stars.map, size, floor(singles * area), stars.mean * 3, function(x, y)
      local bright = 0.04 + 0.55 * random() ^ 7
      if random() < 0.1 then
        dab(light, size, x, y, 0.6, bright * 1.2, bright * 0.75, bright * 0.45)
      else
        dab(light, size, x, y, 0.6, bright * 0.75, bright * 0.88, bright * 1.15)
      end
    end)
  end
end

---Scatter the clusters of old stars that swarm about a ball of them.
local function swarm(light, size, scale, balls, count)
  sprinkle(balls.map, size, floor(count * scale * scale), balls.mean * 6, function(x, y)
    local bright = 0.1 + 0.45 * random() ^ 3
    dab(light, size, x, y, (0.7 + 0.5 * random()) * scale, bright, bright * 0.9, bright * 0.7)
  end)
end

-- A ball of old stars looks as round from the side as from above, so the middle of a disk that
-- lies at a slant is drawn over it again, less flattened. A picture that wants this says so in
-- `ball`: how far the ball reaches, of the picture, how bright it is, and its color.
---A star near enough to have a glow round it.
local function mote_picture(size)
  return picture(size, function(_, _, r)
    local light = (5 * exp(-((r / 0.14) ^ 1.6)) + 0.5 * exp(-r / 0.22)) * fade(r, 0.3)
    return light, light, light
  end, nil, 0)
end

---A star that has blown up: a point, with the cross that a telescope makes of a bright one.
local function nova_picture(size)
  return picture(size, function(u, v, r)
    local along, across = math.abs(u), math.abs(v)
    local cross = exp(-across / 0.011 - along / 0.28) + exp(-along / 0.011 - across / 0.28)
    local light = (9 * exp(-((r / 0.035) ^ 1.3)) + 0.5 * exp(-r / 0.11) + 1.2 * cross) * fade(r, 0.3)
    return light * 0.93, light * 0.97, light * 1.1
  end, nil, 0)
end

-- The colors that a galaxy's gas glows in where stars are being made, and what little there is of
-- it shows in where they aren't.
local VEIL_HUES = { { 0.5, 0.92, 0.82 }, { 1.0, 0.55, 0.66 }, { 0.6, 0.76, 1.0 } }
local OLD_VEIL_HUES = { { 1.0, 0.78, 0.5 }, { 0.9, 0.55, 0.35 }, { 1.0, 0.9, 0.75 } }

---A curtain of the gas of a galaxy that the view is going through, lit by the stars in it.
local function veil_picture(size, old)
  local ox, oy = random() * 200, random() * 200
  local hues = old and OLD_VEIL_HUES or VEIL_HUES
  return picture(size, function(u, v, r)
    -- It hangs in folds, which run the long way.
    local body = smooth(0.3, 0.75, clouds(u * 1.2 + ox, v * 3 + oy, 4))
    local folds = vein(u * 1.4 + oy, v * 4.5 + ox, 3)
    local light = 0.6 * body * (0.6 + 0.8 * folds * folds) * (1 - r * r) ^ 2
    local hue = max(0, min(1.999, (clouds(u * 1.7 + ox + 40, v * 2.6 + oy + 9, 2) - 0.25) * 4))
    local first, second, mix = hues[floor(hue) + 1], hues[floor(hue) + 2], hue % 1
    return light * (first[1] + (second[1] - first[1]) * mix),
      light * (first[2] + (second[2] - first[2]) * mix),
      light * (first[3] + (second[3] - first[3]) * mix)
  end, nil, 0.7)
end

local BALL = 0.16
local function ball_picture(size)
  return picture(size, function(_, _, r)
    local light = (1.5 * exp(-((r / BALL) ^ 0.9)) + 0.4 * exp(-((r / (BALL * 2.8)) ^ 1.4))) * fade(r, 0.3)
    return light, light, light
  end, nil, 0)
end

---What paints a spiral: the light at a place, what to scatter over it afterwards, and its `ball`.
---@param size integer
---@param kind table One of KINDS.
---@param share? number How much of the picture it is to fill, if not all.
---@return function paint, function scatter, table ball
local function spiral_light(size, kind, share)
  local scale = size / 1024 * (share or 1)
  local arms = random(kind.arms[1], kind.arms[2])
  local tight = kind.wind * (0.85 + 0.3 * random())
  local rough = kind.rough * (0.75 + 0.5 * random())
  local width = kind.width * (0.85 + 0.3 * random())
  local flock = kind.flock
  local bar = kind.bar and 0.32 + 0.1 * random() or 0
  local ring_at, ring_wide = 0.5 + 0.14 * random(), 0.04 + 0.03 * random()
  local bulge = (0.045 + 0.03 * random()) * (0.7 + 0.5 * kind.core)
  -- Where the arms begin, and where on the way round.
  local inner = bar > 0 and bar * 0.9 or bulge * 1.5
  local reference, offset = bar > 0 and log(bar) or 0, bar > 0 and 0 or random() * TAU
  local young_light, dusty = kind.young * (0.85 + 0.3 * random()), kind.dust * (0.8 + 0.5 * random())
  local glowing = kind.glow * (0.75 + 0.5 * random())
  local lopsided, heavy = (kind.lopsided or 0.08) * random(), random() * TAU
  local warm, cool, glow, veil = WARM[random(#WARM)], COOL[random(#COOL)], GLOW[random(#GLOW)], DUST[random(#DUST)]
  local wr, wg, wb = warm[1], warm[2], warm[3]
  local ar, ag, ab, br, bg, bb = cool[1][1], cool[1][2], cool[1][3], cool[2][1], cool[2][2], cool[2][3]
  local vr, vg, vb = veil[1], veil[2], veil[3]
  local ox, oy = random() * 200, random() * 200
  local octaves = size > 1100 and 6 or size > 300 and 5 or 3

  return function(u, v, r)
    local angle = atan2(v, u)
    local rr = r * (1 + lopsided * cos(angle - heavy))
    -- The arms wind less and less toward the middle.
    local depth = log(rr + 0.07) - reference
    -- How far across the way from one arm to the next: 0 at an arm's inner edge.
    local wave = clouds(u * 2.3 + ox, v * 2.3 + oy, 3) - 0.5
    local x = -(arms * (angle - tight * depth) + rough * 6 * wave * min(1, rr * 2.5) + offset) / TAU
    x = x - floor(x)
    -- An arm comes up sharply at its inner edge and trails off outward.
    local rise = x / width
    local arm = rise * exp(1 - rise)
    arm = arm * arm
    local before = x > 0.5 and x - 1 or x
    local lane = (before - 0.012) / 0.045
    lane = exp(-lane * lane)
    local beside = before / 0.2
    beside = exp(-beside * beside)
    local after = (x - 0.16) / 0.2
    after = exp(-after * after)

    -- The disk with some of the winding taken out. What noise draws there trails along the arms.
    local turned = angle - 0.6 * tight * depth
    local su, sv = rr * cos(turned), rr * sin(turned)
    local fu = su + 0.07 * (clouds(su * 6 + oy, sv * 6 + ox, 2) - 0.5)
    local fv = sv + 0.07 * (clouds(su * 6 + ox + 40, sv * 6 + oy + 40, 2) - 0.5)
    local beads = clouds(su * 6.5 + ox, sv * 6.5 + oy, 3)
    beads = beads * beads
    local patches = clouds(u * 13 + oy, v * 13 + ox, octaves)
    local tufts = clouds(u * 31 + ox + 20, v * 31 + oy + 60, 3)
    local flake = clouds(fu * 11 + ox + 90, fv * 11 + oy, 4)
    local scrap = smooth(0.4, 0.78, flake)
    local rim = (flake - 0.45) / 0.03
    rim = exp(-rim * rim)
    local thread = vein(fu * 12 + ox + 7, fv * 12 + oy + 3, 4)
    thread = thread * thread
    thread = thread * thread
    thread = thread * thread * thread
    -- Spurs leave the lanes outward, less wound than the arms are.
    local loose = angle - 0.25 * tight * depth
    local spur = vein(rr * cos(loose) * 17 + oy + 11, rr * sin(loose) * 17 + ox + 5, 3)
    spur = spur * spur * spur
    spur = spur * spur * spur
    local lace = vein(fu * 31 + oy + 70, fv * 31 + ox + 23, 3)
    lace = lace * lace * lace
    lace = lace * lace

    local outer = fade(r, 0.4)
    local begun = smooth(inner * 0.8, inner * 0.8 + 0.12, rr)
    local disk = exp(-rr / 0.3) * outer

    -- Dust lies along the inner edge of each arm, in threads beside it and in spurs off it.
    local dust = dusty
      * 2.4
      * smooth(0.015, 0.09, rr)
      * min(1, (1 - r) * 3)
      * exp(-rr / 0.5)
      * (
        (1 - flock) * lane * (0.2 + 1.2 * beads + 2.2 * thread) * 1.5
        + flock * rim * (0.5 + 1.5 * thread)
        + thread * 1.7 * (0.06 + beside * (1 - flock) + 0.45 * flock)
        + spur * 1.1 * (0.04 + after * (1 - flock) + 0.3 * flock)
        + lace * 0.5 * (0.25 + beside) * smooth(0.45, 0.6, patches)
      )

    local clumps = patches * patches * (0.4 + 2.4 * tufts * tufts)
    local young = young_light
      * disk
      * begun
      * 2.3
      * (0.2 + 4.6 * clumps)
      * ((1 - flock) * arm * (0.25 + 2.8 * beads) + flock * (0.12 + scrap * scrap * (0.5 + arm) * 0.8) + 0.035)
    -- Where stars are being born: just outside the dust.
    local spark = (x - 0.6 * width) / (0.5 * width)
    local birth = exp(-rr / 0.4)
      * outer
      * begun
      * ((1 - flock) * exp(-spark * spark) * beads * 4 + flock * rim)
      * patches
    if kind.ring then
      local band = (rr - ring_at) / ring_wide
      -- With no edge to it: it thins out over a long way on either side.
      band = (0.7 * exp(-band * band) + 0.3 * exp(-math.abs(band) * 0.8)) * (0.3 + 3 * patches * patches)
      -- Nor is it whole: it is in stretches, some bright and some hardly there.
      local stretch = clouds(u / (r + 0.001) * 2.6 + ox + 31, v / (r + 0.001) * 2.6 + oy + 17, 3)
      band = band * (0.1 + 3.2 * stretch * stretch)
      young, birth = young * 0.8 + band * 0.34, birth * 0.7 + band * 0.4
    end

    local old = 0.34 * exp(-rr / 0.22) * outer * (1 + 0.6 * arm * begun) * (0.86 + 0.28 * tufts)
    local core = kind.core
      * (1.5 * exp(-((r / bulge) ^ 0.9)) + (bar > 0 and 0.1 or 0.4) * exp(-((r / (bulge * 2.8)) ^ 1.4)))
    if bar > 0 then
      local along, across = math.abs(u) / bar, v / (bar * (0.17 + 0.05 * wave))
      -- Beside the bar, inside the arms, there is little.
      local lens = 1 - 0.78 * (1 - smooth(bar * 0.8, bar * 1.08, r))
      old, young, dust = old * lens, young * lens, dust * (0.4 + 0.6 * lens)
      core = core + 1.25 * exp(-across * across - along * along * along * along) * (0.8 + 0.4 * patches)
      -- A lane of dust runs down the leading side of each half, bends in to the middle at one end
      -- and out into an arm at the other.
      local bend = bar * (0.03 + 0.07 * along * along + 0.1 * smooth(0.75, 1.1, along))
        + 0.05 * (clouds(u * 9 + ox, v * 9 + oy + 15, 3) - 0.5)
      local side = ((u > 0 and -v or v) - bend) / (bar * (0.022 + 0.03 * thread))
      dust = dust
        + dusty * 2.2 * exp(-side * side) * smooth(0.06, 0.25, along) * max(0, 1.12 - along) * (0.35 + 1.3 * patches)
      -- And a small bright ring of new stars round the very middle.
      local hoop = (r - bar * 0.13) / (bar * 0.035)
      young = young + 0.5 * exp(-hoop * hoop) * (0.4 + 2 * patches * patches)
    end

    -- The middle of the disk is old and golden, and its edge is young and blue.
    local age = min(1, rr * 1.7)
    local old_red, old_green, old_blue = wr + (0.84 - wr) * age, wg + (0.8 - wg) * age, wb + (0.9 - wb) * age
    local hue = smooth(0.35, 0.7, clouds(u * 2.6 + ox + 50, v * 2.6 + oy, 2))
    local kr, kg, kb = exp(-dust * vr), exp(-dust * vg), exp(-dust * vb)
    -- The young stars are in among the dust, and not all of them behind it.
    local red = (core * wr + old * old_red) * kr + young * (ar + (br - ar) * hue) * (0.3 + 0.7 * kr)
    local green = (core * wg + old * old_green) * kg + young * (ag + (bg - ag) * hue) * (0.3 + 0.7 * kg)
    local blue = (core * wb + old * old_blue) * kb + young * (ab + (bb - ab) * hue) * (0.3 + 0.7 * kb)
    return red, green, blue, young, birth, dust
  end, function(light, stars, births)
    newborn(light, size, scale, stars, births, cool, glow, 210 * glowing, 1400, 70000)
  end, { reach = bulge / BALL, bright = kind.core, tint = warm }
end

---@param size integer
---@param kind? table One of KINDS.
local function spiral(size, kind)
  local paint, scatter, ball = spiral_light(size, kind or pick_kind())
  local made = picture(size, paint, scatter, nil, ball)
  made.ball = ball
  return made
end

-- A smooth ball of old stars.
local function elliptical(size)
  return picture(size, function(_, _, r)
    local light = 1.9 / (1 + (r / 0.07) ^ 1.7) * fade(r, 0.1)
    return light, light * 0.83, light * 0.57
  end)
end

-- A disk seen from its edge, with a band of dust along it. `style` is "disk" for a spiral, "spindle"
-- for a disk with no arms, whose dust is one thin clean line, and "burst" for one so full of new
-- stars that they blow its gas out above and below it.
local function edge_on(size, style)
  if not style then
    local roll = random()
    style = roll < 0.24 and "spindle" or roll < 0.38 and "burst" or "disk"
  end
  local spindle, burst = style == "spindle", style == "burst"
  local ox, oy = random() * 200, random() * 200
  local warm, cool, glow, veil = WARM[random(#WARM)], COOL[random(#COOL)], GLOW[random(#GLOW)], DUST[random(#DUST)]
  local plump, dusty = 0.6 + 0.9 * random(), 1.2 + 0.8 * random()
  local octaves = size > 1100 and 6 or size > 300 and 5 or 3
  -- The far side of the disk shows a little above the near one.
  local tip = spindle and 0.006 * random() or 0.012 + 0.02 * random()
  -- The ends of some are bent, one up and one down.
  local bend = not spindle and random() < 0.4 and (random() < 0.5 and 1 or -1) * (0.25 + 0.5 * random()) or 0
  if spindle then
    plump, dusty = 1.3 + 0.7 * random(), 2.4 + 1.4 * random()
  end

  local knots = {}
  for _ = 1, spindle and 0 or size > 300 and 420 or 40 do
    local u, hue, cloud =
      (random() + random() - 1) * (burst and 0.6 or 0.86), random(), random() < (burst and 0.6 or 0.45)
    local bright = (0.2 + 0.7 * random() ^ 3) * (1 - math.abs(u))
    local color = cloud and glow or cool[hue < 0.5 and 1 or 2]
    knots[#knots + 1] = {
      u = u,
      v = (random() + random() - 1) * 0.035 * (1.1 - math.abs(u))
        + tip * 0.5
        + bend * (u > 0 and 1 or -1) * max(0, math.abs(u) - 0.3) ^ 2,
      wide = (cloud and 0.003 or 0.0016) + 0.005 * random() ^ 2,
      red = bright * color[1],
      green = bright * color[2],
      blue = bright * color[3],
    }
  end

  return picture(size, function(u, v, r)
    local out = math.abs(u)
    local w = v - bend * (u > 0 and 1 or -1) * max(0, out - 0.3) ^ 2
    local patches = clouds(u * 16 + ox, w * 44 + oy, octaves)
    local threads = clouds(u * 34 + oy, w * 60 + ox, octaves)
    local ragged = clouds(u * 7 + ox, w * 12 + oy + 60, 3) - 0.5
    local edge = fade(r, 0.3)
    local thick = 0.05 * (1.15 - 0.7 * out) * (spindle and 0.6 or 1)
    local disk = exp(-math.abs(w / (thick * 1.7)) ^ 1.3) * exp(-2.4 * u * u)
    local thin = exp(-((w - tip * 0.5) / (thick * 0.75)) ^ 2) * exp(-1.6 * u * u)
    local bulge, band, wisps
    if spindle then
      -- A great ball, and a wide faint glow about it.
      bulge = plump * (1.5 * exp(-((u * u / 0.03 + v * v / 0.013) ^ 0.5)) + 0.22 * exp(-(u * u / 0.4 + v * v / 0.05)))
      band = exp(-(((w + tip * 0.3 + 0.004 * ragged) / (0.004 + 0.0045 * (1 - out))) ^ 2)) * (1 - smooth(0.5, 0.8, out))
      wisps = exp(-((w / (thick * 0.95)) ^ 2)) * max(0, threads - 0.5) * 0.5
    else
      bulge = plump * 1.6 * exp(-((u * u / 0.022 + v * v / 0.011) ^ 0.58))
      band = exp(-(((w + tip * 0.3 + 0.022 * ragged) / (0.012 + 0.014 * (1 - out))) ^ 2))
      -- Wisps of dust reach up out of the band.
      wisps = exp(-((w / (thick * 0.95)) ^ 2)) * max(0, threads - 0.5) * 5
    end
    local dust = dusty * min(1, (1 - r) * 2.5) * (band * (0.7 + 1.9 * patches) + wisps)
    local young = spindle and 0 or thin * edge * (0.15 + 2.6 * patches * patches) * min(1, out * 2.4 + 0.15)
    local old, hue = (disk * 0.62 + bulge) * edge, min(1, max(0, 0.5 + 2.2 * ragged))
    local plume = 0
    if burst then
      -- The middle is all new stars and torn dust, and the gas goes out in glowing red strands.
      local up = math.abs(v)
      local middle = exp(-(u * u / 0.06 + w * w / 0.004))
      young, dust = young * (1 + 2.5 * middle), dust + 2.6 * middle * max(0, threads - 0.38) * 4
      local strand = vein(u * 13 + ox + 31, v * 4.5 + oy + 17, 4)
      strand = strand * strand * strand
      strand = strand * strand * strand
      plume = 1.1
        * exp(-((u / (0.06 + 0.5 * up)) ^ 2))
        * smooth(0.012, 0.08, up)
        * exp(-up / 0.22)
        * edge
        * (0.1 + 3 * strand + 0.35 * patches)
    end
    local age = min(1, out * 1.5)
    local red = old * (warm[1] + (0.85 - warm[1]) * age) + young * (cool[1][1] + (cool[2][1] - cool[1][1]) * hue)
    local green = old * (warm[2] + (0.8 - warm[2]) * age) + young * (cool[1][2] + (cool[2][2] - cool[1][2]) * hue)
    local blue = old * (warm[3] + (0.86 - warm[3]) * age) + young * (cool[1][3] + (cool[2][3] - cool[1][3]) * hue)
    return red * exp(-dust * veil[1]) + plume * 1.25,
      green * exp(-dust * veil[2]) + plume * 0.3,
      blue * exp(-dust * veil[3]) + plume * 0.25
  end, function(light)
    for _, knot in ipairs(knots) do
      dab(
        light,
        size,
        (knot.u + 1) * size / 2,
        (knot.v + 1) * size / 2,
        max(0.6, knot.wide * size / 2),
        knot.red,
        knot.green,
        knot.blue
      )
    end
  end)
end

-- A great ball of old stars with a ring of dust round it, seen from a little above the ring, as
-- the Sombrero is. The near half of the ring is in front of the ball and darkens it.
local function sombrero(size)
  local scale = size / 1024
  local tilt, ring = 0.11 + 0.13 * random(), 0.72 + 0.1 * random()
  local plump, dusty = 0.62 + 0.2 * random(), 2.2 + 1.2 * random()
  local warm, cool, veil = WARM[random(#WARM)], COOL[random(#COOL)], DUST[random(#DUST)]
  local ox, oy, octaves = random() * 200, random() * 200, size > 1100 and 6 or size > 300 and 5 or 3
  return picture(size, function(u, v, r)
    -- Where this is in the plane of the ring, and how far round it.
    local pv = v / tilt
    local rho = sqrt(u * u + pv * pv)
    local around = atan2(pv, u)
    local turned = around - 2.2 * log(rho + 0.05)
    local su, sv = rho * cos(turned), rho * sin(turned)
    local patches = clouds(su * 9 + ox, sv * 9 + oy, octaves)
    local ragged = clouds(u * 5 + ox + 40, pv * 5 + oy, 3) - 0.5
    local thread = vein(su * 16 + oy, sv * 16 + ox, 4)
    thread = thread * thread
    thread = thread * thread * thread
    local edge = fade(r, 0.2)

    local squashed = sqrt(u * u + (v / plump) ^ 2)
    local ball = (2.8 / (1 + (squashed / 0.1) ^ 1.6) + 0.6 * exp(-squashed / 0.04)) * edge
    local inside = 1 - smooth(ring - 0.06, ring + 0.05, rho)
    local disk = 0.5 * exp(-rho / 0.34) * inside * (0.8 + 0.4 * patches) * edge

    -- The dust is in rings within the ring, ragged at the outside.
    -- The ring has some height, which shows most where it crosses in front.
    local across = sqrt((u * u + tilt * tilt * pv * pv) / (rho * rho + 1e-9))
    local out = (rho - ring - 0.05 * ragged) / (ring * sqrt(0.0144 + (0.034 / across) ^ 2))
    local band = exp(-out * out) + 0.3 * exp(-((rho - ring * 0.62) / (ring * 0.1)) ^ 2)
    local dust = dusty
      * edge
      * (band * (0.25 + 1.9 * patches * patches + 1.6 * thread) + 0.3 * thread * inside * smooth(0.25, 0.5, rho))
    -- How much of the ball's light comes from behind the dust: most of it on the near side.
    local behind = min(0.93, max(0.07, 0.5 + 0.75 * pv / ring))
    local kr, kg, kb = exp(-dust * veil[1]), exp(-dust * veil[2]), exp(-dust * veil[3])
    -- Young stars at the ring's inner edge.
    local lit = (rho - ring * 0.86) / (ring * sqrt(0.0064 + (0.02 / across) ^ 2))
    lit = exp(-lit * lit) * (0.2 + 2.6 * patches * patches) * edge
    local young = 0.34 * lit
    local red = ball * warm[1] * (1 - behind + behind * kr) + (disk * 0.98 + young * cool[1][1]) * (0.4 + 0.6 * kr)
    local green = ball * (warm[2] + 0.04) * (1 - behind + behind * kg)
      + (disk * 0.93 + young * cool[1][2]) * (0.4 + 0.6 * kg)
    local blue = ball * (warm[3] + 0.1) * (1 - behind + behind * kb)
      + (disk * 0.86 + young * cool[1][3]) * (0.4 + 0.6 * kb)
    return red, green, blue, lit * (0.3 + 0.7 * kg), ball ^ 0.6
  end, function(light, stars, balls)
    local area = scale * scale
    sprinkle(stars.map, size, floor(5000 * area), stars.mean * 5, function(x, y)
      local bright = 0.05 + 0.5 * random() ^ 5
      dab(light, size, x, y, 0.6, bright * 0.75, bright * 0.88, bright * 1.15)
    end)
    -- The ball has hundreds of clusters of old stars about it.
    swarm(light, size, scale, balls, 420)
  end, 0.4)
end

---Add the shell of gas that hot stars have blown round themselves. In pixels.
local function shell(light, size, x, y, radius, wide, red, green, blue)
  local reach, lumps, where = radius + wide * 2.5, random(2, 4), random() * TAU
  for py = max(0, floor(y - reach)), min(size - 1, floor(y + reach)) do
    for px = max(0, floor(x - reach)), min(size - 1, floor(x + reach)) do
      local dx, dy = px + 0.5 - x, py + 0.5 - y
      local far = sqrt(dx * dx + dy * dy)
      local off = (far - radius) / wide
      -- Brighter on some sides than on others, and faintly filled.
      local amount = exp(-off * off) * (0.12 + 0.88 * cos(lumps * 0.5 * atan2(dy, dx) + where) ^ 4)
        + 0.3 * exp(-(far / radius) ^ 4)
      local at = (py * size + px) * 3
      light[at] = light[at] + red * amount
      light[at + 1] = light[at + 1] + green * amount
      light[at + 2] = light[at + 2] + blue * amount
    end
  end
end

-- A small ragged galaxy with no arms, whose stars can be told apart, and with bubbles of glowing
-- gas where new ones are forming.
local function irregular(size)
  local scale = size / 1024
  local ox, oy, octaves = random() * 200, random() * 200, size > 1100 and 6 or size > 300 and 5 or 3
  local lean, long = random() * TAU, 0.2 + 0.12 * random()
  local warm, cool, glow = WARM[random(#WARM)], COOL[random(#COOL)], GLOW[random(#GLOW)]
  local barred = random() < 0.6 and 0.5 + 0.5 * random() or 0
  return picture(size, function(u, v, r)
    -- A lumpy outline.
    local wu = u + 0.3 * (clouds(u * 1.6 + ox, v * 1.6 + oy, 3) - 0.5)
    local wv = v + 0.3 * (clouds(u * 1.6 + oy + 30, v * 1.6 + ox + 9, 3) - 0.5)
    local bu, bv = wu * cos(lean) + wv * sin(lean), wv * cos(lean) - wu * sin(lean)
    local edge = fade(r, 0.45)
    local body = exp(-((bu * bu / (long * 0.8) + bv * bv / (long * 0.36)) ^ 0.75)) * edge
    local bar = barred * exp(-(bu * bu / (long * 0.22) + bv * bv / (long * 0.022))) * edge
    local patches = clouds(u * 5.5 + ox, v * 5.5 + oy, octaves)
    local tufts = clouds(u * 17 + oy, v * 17 + ox, 4)
    local young = body ^ 0.6 * smooth(0.4, 0.72, patches) * (0.15 + 3.2 * tufts * tufts)
    local thread = vein(u * 11 + ox + 5, v * 11 + oy + 8, 4)
    thread = thread * thread
    thread = thread * thread * thread
    local dust = 1.5 * thread * smooth(0.5, 0.7, clouds(u * 3 + oy, v * 3 + ox, 2)) * body
    local kr, kg, kb = exp(-dust * 0.5), exp(-dust * 0.9), exp(-dust * 1.4)
    local old = 0.42 * body + 0.7 * bar
    local hue = smooth(0.35, 0.7, clouds(u * 2.6 + ox + 50, v * 2.6 + oy, 2))
    local cr = cool[1][1] + (cool[2][1] - cool[1][1]) * hue
    local cg = cool[1][2] + (cool[2][2] - cool[1][2]) * hue
    local cb = cool[1][3] + (cool[2][3] - cool[1][3]) * hue
    local thick = young
    young = young * 0.3
    return (old * warm[1] + young * cr) * kr,
      (old * (warm[2] + 0.03) + young * cg) * kg,
      (old * (warm[3] + 0.12) + young * cb) * kb,
      thick + 0.3 * old,
      thick * thick
  end, function(light, stars, births)
    local area = scale * scale
    -- Bubbles, and smaller clouds.
    sprinkle(births.map, size, random(5, 12), births.mean * 5, function(x, y)
      local radius, bright = (6 + 26 * random() ^ 2) * scale, 0.2 + 0.25 * random()
      if radius > 3 then
        shell(
          light,
          size,
          x,
          y,
          radius,
          max(0.8, radius * (0.14 + 0.1 * random())),
          bright * glow[1],
          bright * glow[2],
          bright * glow[3]
        )
      end
      for _ = 1, random(2, 5) do
        local off, way = radius * random(), random() * TAU
        nebula(light, size, x + off * cos(way), y + off * sin(way), max(0.8, radius * 0.16), 0.5 + 0.4 * random(), glow)
      end
    end)
    sprinkle(births.map, size, floor(90 * area), births.mean * 4, function(x, y)
      nebula(light, size, x, y, (0.8 + 4 * random() ^ 3) * scale, 0.3 + 0.6 * random(), glow)
    end)
    sprinkle(stars.map, size, floor(600 * area), stars.mean * 4, function(x, y)
      local bright, hue = 0.1 + 0.7 * random() ^ 3, random()
      dab(
        light,
        size,
        x,
        y,
        (0.7 + 1.4 * random() ^ 2) * scale,
        bright * (cool[1][1] + (cool[2][1] - cool[1][1]) * hue),
        bright * (cool[1][2] + (cool[2][2] - cool[1][2]) * hue),
        bright * (cool[1][3] + (cool[2][3] - cool[1][3]) * hue)
      )
    end)
    if size > 300 then
      sprinkle(stars.map, size, floor(170000 * area), stars.mean * 3, function(x, y)
        local bright, kind = 0.07 + 0.9 * random() ^ 6, random()
        if kind < 0.14 then
          dab(light, size, x, y, 0.6, bright * 1.2, bright * 0.78, bright * 0.45)
        elseif kind < 0.3 then
          dab(light, size, x, y, 0.6, bright, bright * 0.95, bright * 0.8)
        else
          dab(light, size, x, y, 0.6, bright * 0.75, bright * 0.88, bright * 1.15)
        end
      end)
    end
  end, 0.4)
end

-- A ball of a few hundred thousand old stars: most of them yellow, the brightest red, and a few
-- blue.
local function cluster(size)
  local scale = size / 1024
  local heart = 0.07 + 0.05 * random()
  return picture(size, function(_, _, r)
    local edge = fade(r, 0.25)
    local thick = edge / (1 + (r / heart) ^ 2) ^ 1.35
    local haze = 0.8 * thick
    return haze, haze * 0.9, haze * 0.72, thick, 0
  end, function(light, stars)
    sprinkle(stars.map, size, floor(42000 * scale * scale), 1, function(x, y)
      local bright, kind = 0.06 + 1.1 * random() ^ 6, random()
      local wide = size > 300 and 0.6 + 0.5 * bright or 0.6 * scale
      if kind < 0.16 then
        bright = bright * 1.5
        dab(light, size, x, y, wide, bright * 1.2, bright * 0.72, bright * 0.4)
      elseif kind < 0.26 then
        dab(light, size, x, y, wide, bright * 0.7, bright * 0.86, bright * 1.2)
      else
        dab(light, size, x, y, wide, bright, bright * 0.93, bright * 0.76)
      end
    end)
  end, 0.25)
end

-- A disk of old stars with no arms: a great ball in the middle, a smooth lens of light round it,
-- and often rings of dust close in.
local function lenticular(size)
  local scale = size / 1024
  local warm, cool, veil = WARM[random(#WARM)], COOL[random(#COOL)], DUST[random(#DUST)]
  local ox, oy, octaves = random() * 200, random() * 200, size > 1100 and 6 or size > 300 and 5 or 3
  local heart = 0.055 + 0.035 * random()
  -- Some have hardly any dust, and in some it reaches a long way out.
  local dusty = random() < 0.75 and 0.7 + 1.5 * random() or 0.08
  local reach, tight = 0.14 + 0.3 * random() ^ 2, 9 + 9 * random()
  local ring_at, ringed = 0.5 + 0.2 * random(), random() < 0.5 and 0.03 + 0.06 * random() or 0
  local bar = random() < 0.3 and 0.2 + 0.1 * random() or 0
  -- And in a few the dust still makes stars.
  local lively = random() < 0.3 and 0.25 + 0.3 * random() or 0
  local made = picture(size, function(u, v, r)
    local angle = atan2(v, u)
    local old = 2.3 * exp(-((r / heart) ^ 0.8)) + 0.55 * exp(-r / 0.17) + 0.12 * exp(-((r / 0.45) ^ 2.4))
    local band = (r - ring_at) / 0.13
    old = old + ringed * exp(-band * band)
    if bar > 0 then
      local along, across = u / bar, v / (bar * 0.3)
      old = old + 0.45 * exp(-along * along * along * along - across * across)
    end
    -- The dust winds round so tightly that it is nearly rings, and comes in broken arcs.
    -- Nor are they quite round.
    local bent = r * (1 + 0.5 * (clouds(u * 4 + oy + 20, v * 4 + ox, 3) - 0.5))
    local turned = angle - 0.9 * tight * log(bent + 0.03)
    local su, sv = r * cos(turned), r * sin(turned)
    local patches = clouds(su * 5 + ox, sv * 5 + oy, octaves)
    local wound = (angle - tight * log(bent + 0.03)) / TAU
    wound = wound - floor(wound)
    local lane = (wound - 0.5) / (0.07 + 0.2 * patches)
    lane = exp(-lane * lane)
    local thread = vein(su * 9 + oy, sv * 9 + ox, 4)
    thread = thread * thread
    thread = thread * thread * thread
    local where = smooth(0.012, 0.05, r)
      * (1 - smooth(reach * 0.75, reach, r))
      * (0.1 + 0.9 * smooth(0.4, 0.62, clouds(su * 2.2 + ox + 70, sv * 2.2 + oy, 3)))
    local dust = dusty * where * (lane * (0.3 + 2.4 * patches * patches) + 1.5 * thread * (0.3 + lane))
    local kr, kg, kb = exp(-dust * veil[1]), exp(-dust * veil[2]), exp(-dust * veil[3])
    local young = lively * where * lane * patches * patches * smooth(0.5, 0.8, clouds(u * 9 + oy, v * 9 + ox, 3)) * 2.2
    old = old * fade(r, 0.35)
    -- Some of the ball is in front of the dust.
    return old * warm[1] * (0.35 + 0.65 * kr) + young * cool[1][1],
      old * (warm[2] + 0.03) * (0.35 + 0.65 * kg) + young * cool[1][2],
      old * (warm[3] + 0.08) * (0.35 + 0.65 * kb) + young * cool[1][3],
      young,
      old ^ 0.6
  end, function(light, stars, balls)
    if lively > 0 then
      newborn(light, size, scale, stars, stars, cool, GLOW[1], 60, 500, 9000)
    end
    swarm(light, size, scale, balls, 380)
  end, 0.4)
  made.ball = { reach = heart * 1.25 / BALL, bright = 1.5, tint = warm }
  return made
end

-- A giant ball of old stars, of the kind that sits in the middle of a cluster of galaxies, with
-- thousands of clusters of stars about it and smaller galaxies near. Some have swallowed a spiral,
-- whose dust is still there, and some bend the light of what is far behind them into arcs.
local function giant(size)
  local scale, half = size / 1024, size / 2
  local warm, cool, glow = WARM[random(#WARM)], COOL[random(#COOL)], GLOW[random(#GLOW)]
  local ox, oy, octaves = random() * 200, random() * 200, size > 1100 and 6 or size > 300 and 5 or 3
  local lean, squash, heart = random() * TAU, 0.62 + 0.38 * random(), 0.035 + 0.03 * random()
  local lean_cos, lean_sin = cos(lean), sin(lean)
  -- A band of dust across the middle, or wisps of it, or none.
  local roll = random()
  local banded, wispy = roll < 0.3, roll >= 0.3 and roll < 0.55
  local across, long, thick = random() * TAU, 0.3 + 0.2 * random(), 0.028 + 0.02 * random()
  local across_cos, across_sin, warp = cos(across), sin(across), (random() - 0.5) * 0.5
  -- Shells: what is left of a galaxy that fell in, in arcs on one side and then the other.
  local ripples, phase = random() < 0.35 and 0.25 + 0.3 * random() or 0, random()
  return picture(size, function(u, v, r)
    local bu, bv = u * lean_cos + v * lean_sin, (v * lean_cos - u * lean_sin) / squash
    local m = sqrt(bu * bu + bv * bv)
    local old = (3 / (1 + (m / heart) ^ 1.18) + 0.6 * exp(-m / 0.02)) * fade(r, 0.12)
    if ripples > 0 then
      local turn = log(m + 0.02) * 2.6 + phase + (bu > 0 and 0 or 0.5)
      turn = turn - floor(turn)
      local arc, along = (turn - 0.5) / 0.12, bu * bu / (m * m + 1e-9)
      old = old * (1 + ripples * exp(-arc * arc) * smooth(0.1, 0.25, m) * along * along)
    end
    local dust, young = 0, 0
    if banded or wispy then
      local patches = clouds(u * 9 + ox, v * 9 + oy, octaves)
      local thread = vein(u * 10 + oy + 5, v * 10 + ox + 8, 4)
      thread = thread * thread
      thread = thread * thread * thread
      if banded then
        local lu, lv = u * across_cos + v * across_sin, v * across_cos - u * across_sin
        lv = lv - warp * lu * math.abs(lu) / long + 0.03 * (clouds(lu * 6 + ox, oy + 3.3, 3) - 0.5)
        local inside = 1 - smooth(long * 0.65, long, math.abs(lu))
        local off = lv / (thick * (0.7 + 0.6 * patches))
        dust = 3.2 * exp(-off * off) * inside * (0.35 + 1.8 * patches * patches + 1.4 * thread)
        -- New stars along both edges of the band.
        local rim = (math.abs(lv) - thick * 1.25) / (thick * 0.5)
        young = 0.5 * exp(-rim * rim) * inside * patches * patches * (0.3 + 3 * thread)
      else
        dust = 1.9
          * thread
          * smooth(0.45, 0.7, clouds(u * 2.6 + oy, v * 2.6 + ox, 3))
          * exp(-m / 0.16)
          * smooth(0.01, 0.04, m)
      end
    end
    -- How much of the light comes from behind the dust.
    local behind = banded and 0.88 or 0.6
    local kr, kg, kb = exp(-dust * 0.5), exp(-dust * 0.95), exp(-dust * 1.5)
    return old * warm[1] * (1 - behind + behind * kr) + young * cool[1][1],
      old * (warm[2] + 0.02) * (1 - behind + behind * kg) + young * cool[1][2],
      old * (warm[3] + 0.06) * (1 - behind + behind * kb) + young * cool[1][3],
      young,
      old ^ 0.55
  end, function(light, stars, balls)
    if banded then
      newborn(light, size, scale * 0.8, stars, stars, cool, glow, 120, 700, 14000)
    end
    swarm(light, size, scale, balls, 2600)
    for _ = 1, random(3, 9) do
      local far, way, wide = 0.2 + 0.68 * random(), random() * TAU, (1.5 + 9 * random() ^ 2) * scale
      local x, y, bright = (1 + far * cos(way)) * half, (1 + far * sin(way)) * half, 0.5 + 0.7 * random()
      dab(light, size, x, y, wide, bright * 0.5, bright * 0.43, bright * 0.3)
      dab(light, size, x, y, wide * 0.4, bright, bright * 0.86, bright * 0.62)
    end
    if random() < 0.3 then
      -- Arcs: galaxies far behind, drawn out round it.
      for _ = 1, random(2, 5) do
        local far, way, long_arc = (0.3 + 0.5 * random()) * half, random() * TAU, 0.15 + 0.5 * random()
        local bright, hue = 0.1 + 0.2 * random(), random() < 0.7 and 1.15 or 0.6
        local steps = floor(long_arc * far)
        for step = 0, steps do
          local at, left = way + step / far, bright * sin(pi * step / max(1, steps))
          dab(light, size, half + far * cos(at), half + far * sin(at), 0.9, left * 0.7, left * 0.8, left * hue)
        end
      end
    end
    if random() < 0.15 then
      -- A jet from the very middle.
      local way, long_jet = random() * TAU, floor((0.16 + 0.16 * random()) * half)
      for step = 3, long_jet do
        local left = (1 - step / long_jet) * (0.12 + 0.5 * clouds(step * 0.11 + ox, oy, 2) ^ 2)
        dab(
          light,
          size,
          half + step * cos(way),
          half + step * sin(way),
          max(0.7, 1.3 * scale),
          left * 0.8,
          left * 0.9,
          left * 1.15
        )
      end
    end
  end, 0.45)
end

-- What a small galaxy leaves when it goes straight through the middle of a large one: a ring of
-- new stars spreading outward, like a ripple on a pond. In some the middle is left clear. In
-- others it is knocked to one side, with a second ring close round it and spokes between the two.
local function ring_galaxy(size)
  local scale = size / 1024
  local warm, cool, glow = WARM[random(#WARM)], COOL[random(#COOL)], GLOW[random(#GLOW)]
  local ox, oy, octaves = random() * 200, random() * 200, size > 1100 and 6 or size > 300 and 5 or 3
  local at, wide, heart = 0.56 + 0.16 * random(), 0.05 + 0.05 * random(), 0.05 + 0.035 * random()
  local spokes, off_x, off_y = random() < 0.5 and random(5, 9) or 0, 0, 0
  if spokes > 0 then
    local way, far = random() * TAU, 0.04 + 0.1 * random()
    off_x, off_y = far * cos(way), far * sin(way)
  end
  local inner, skew, oval = at * (0.26 + 0.1 * random()), random() * TAU, 0.1 * random()
  local ar, ag, ab, br, bg, bb = cool[1][1], cool[1][2], cool[1][3], cool[2][1], cool[2][2], cool[2][3]
  local made = picture(size, function(u, v, r)
    local rr = r * (1 + oval * cos(2 * (atan2(v, u) - skew)))
    local cu, cv = u - off_x, v - off_y
    local cr = sqrt(cu * cu + cv * cv)
    local patches = clouds(u * 10 + ox, v * 10 + oy, octaves)
    local tufts = clouds(u * 27 + oy, v * 27 + ox, 3)
    -- Brighter and wider on some sides of the ring than on others.
    local beads = clouds(u / (r + 0.001) * 3.5 + ox + 9, v / (r + 0.001) * 3.5 + oy + 4, 3)
    local off = (rr - at) / (wide * (0.6 + 0.9 * beads))
    -- The outer side is the sharper one, though neither has an edge.
    off = off > 0 and off * 1.3 or off
    local band = 0.72 * exp(-off * off) + 0.28 * exp(-math.abs(off) * 0.75)
    -- It is in stretches, some bright and some hardly there, and one side has more than the other.
    local side = 0.75 + 0.45 * cos(atan2(v, u) - skew * 1.7)
    local young = 0.9
      * band
      * (0.2 + 4 * patches * patches * (0.4 + 2.4 * tufts * tufts))
      * (0.1 + 2.6 * beads * beads)
      * side
    local birth = band * patches * beads
    local thread = vein(u * 14 + ox + 3, v * 14 + oy + 6, 4)
    thread = thread * thread
    thread = thread * thread * thread
    local dust = 1.4 * band * thread
    local old = 0.08 * exp(-rr / 0.4) + 0.12 * band
    if spokes > 0 then
      local between = smooth(inner, inner + 0.08, cr) * (1 - smooth(at - wide * 2.5, at - wide * 0.5, rr))
      local turned = atan2(cv, cu) - 1.1 * log(cr + 0.1)
      local spoke = max(0, cos(spokes * turned + 9 * (clouds(u * 3 + oy, v * 3 + ox, 3) - 0.5)))
      spoke = spoke * spoke
      spoke = spoke * spoke
      -- They are wisps, not arms.
      spoke = spoke * spoke * between * smooth(0.3, 0.75, clouds(cu * 13 + ox, cv * 13 + oy, 4)) * 2.2
      local hoop = (cr - inner) / 0.04
      hoop = exp(-hoop * hoop) * (0.15 + 1.5 * beads * tufts)
      young = young + 0.14 * spoke * (0.3 + 1.6 * patches) + 0.2 * hoop * patches
      old, birth = old + 0.05 * spoke + 0.3 * hoop, birth + 0.3 * hoop * patches
    end
    local core = 1.9 * exp(-((cr / heart) ^ 0.9)) + 0.2 * exp(-((cr / (heart * 2.4)) ^ 1.6))
    local hue = smooth(0.35, 0.7, clouds(u * 2.6 + ox + 50, v * 2.6 + oy, 2))
    local kr, kg, kb = exp(-dust * 0.5), exp(-dust * 0.9), exp(-dust * 1.4)
    local edge = fade(r, 0.5)
    young, old = young * edge, old * edge
    return (core + old) * warm[1] * kr + young * (ar + (br - ar) * hue) * (0.3 + 0.7 * kr),
      (core + old) * warm[2] * kg + young * (ag + (bg - ag) * hue) * (0.3 + 0.7 * kg),
      (core + old) * warm[3] * kb + young * (ab + (bb - ab) * hue) * (0.3 + 0.7 * kb),
      young,
      birth * edge
  end, function(light, stars, births)
    newborn(light, size, scale, stars, births, cool, glow, 260, 1500, 60000)
  end, 0.3)
  if spokes == 0 then
    made.ball = { reach = heart / BALL, bright = 1.2, tint = warm }
  end
  return made
end

-- A dwarf: a thin scatter of stars with hardly any shape to it, that the sky shows through.
local function dwarf(size)
  local scale = size / 1024
  local ox, oy = random() * 200, random() * 200
  local lean, long = random() * TAU, 0.55 + 0.45 * random()
  local lean_cos, lean_sin = cos(lean), sin(lean)
  -- The young ones are blue and still making stars. The old ones are yellow and have stopped.
  local young, glow = random() < 0.55, GLOW[random(#GLOW)]
  return picture(size, function(u, v, r)
    local bu, bv = u * lean_cos + v * lean_sin, (v * lean_cos - u * lean_sin) / long
    local lumps = clouds(u * 3 + ox, v * 3 + oy, 3)
    local thick = exp(-((sqrt(bu * bu + bv * bv) / 0.42) ^ 1.8)) * fade(r, 0.3) * (0.5 + lumps)
    local haze = 0.09 * thick
    if young then
      return haze * 0.75, haze * 0.86, haze, thick, thick * smooth(0.55, 0.8, clouds(u * 6 + oy, v * 6 + ox, 3))
    end
    return haze, haze * 0.9, haze * 0.7, thick, 0
  end, function(light, stars, births)
    sprinkle(stars.map, size, floor(60000 * scale * scale), 1.5, function(x, y)
      local bright, kind = 0.07 + 0.9 * random() ^ 6, random()
      if kind < (young and 0.45 or 0.06) then
        dab(light, size, x, y, 0.6, bright * 0.75, bright * 0.88, bright * 1.15)
      elseif kind < (young and 0.58 or 0.26) then
        dab(light, size, x, y, 0.6, bright * 1.2, bright * 0.76, bright * 0.45)
      else
        dab(light, size, x, y, 0.6, bright, bright * 0.94, bright * 0.78)
      end
    end)
    if young then
      sprinkle(births.map, size, random(2, 6), births.mean * 5, function(x, y)
        nebula(light, size, x, y, (1.5 + 5 * random()) * scale, 0.4 + 0.4 * random(), glow)
      end)
    end
  end, 0.3)
end

---Draw a streamer of stars that has been pulled out of a galaxy: wide and faint, with knots of
---new stars in it. It starts at `x`, `y` going `heading`, bends round `cx`, `cy` the `sense` way
---as an arm would, and straightens, widens and fades over `long`, straying by `wobble` as it goes.
---Places and lengths are in the picture's own measure, where the middle is 0 and the edge 1.
local function trail(light, size, x, y, heading, cx, cy, sense, long, wide, bright, wobble, knots, cool, glow, flares)
  local half, scale, gone, pitch = size / 2, size / 1024, 0, 0.5 + 0.4 * random()
  local ar, ag, ab, br, bg, bb = cool[1][1], cool[1][2], cool[1][3], cool[2][1], cool[2][2], cool[2][3]
  while gone < long do
    local t, out = gone / long, sqrt(x * x + y * y)
    if out > 0.93 then
      break
    end
    local here, edge = wide * (0.8 + 1.5 * t), min(1, (0.93 - out) / 0.12)
    local left = bright * (1 - t) ^ 1.2 * edge * (0.7 + 0.6 * random())
    local px, py, across = (x + 1) * half, (y + 1) * half, here * half
    local jx, jy = (random() - 0.5) * across * 0.6, (random() - 0.5) * across * 0.6
    dab(light, size, px + jx, py + jy, across, left * 0.2, left * 0.22, left * 0.25)
    dab(light, size, px - jx, py - jy, across * 0.45, left * 0.2, left * 0.22, left * 0.26)
    for _ = 1, knots do
      local kx, ky = px + (random() + random() - 1) * across, py + (random() + random() - 1) * across
      local shine, hue = (1 - t) ^ 0.8 * edge * (0.03 + 0.5 * random() ^ 4), random()
      dab(
        light,
        size,
        kx,
        ky,
        max(0.6, (0.6 + 1.3 * random() ^ 2) * scale),
        shine * (ar + (br - ar) * hue),
        shine * (ag + (bg - ag) * hue),
        shine * (ab + (bb - ab) * hue)
      )
      if random() < (flares or 0.012) then
        nebula(light, size, kx, ky, (0.8 + 2.4 * random()) * scale, (0.3 + 0.4 * random()) * edge, glow)
      end
    end
    local step = here * 0.45
    local far = max(0.02, sqrt((x - cx) ^ 2 + (y - cy) ^ 2))
    heading = heading + sense * cos(min(1.5, pitch + 0.8 * t)) * step / far + wobble * (random() - 0.5)
    x, y, gone = x + step * cos(heading), y + step * sin(heading), gone + step
    pause()
  end
end

---A picture of galaxies that are together.
---@param size integer
---@param members table[] Each says where it is (`x`, `y`), how much of the picture it fills
---(`share`), how it lies (`cos` and `sin` of its lean, `flat`, `mirror`), which way it is pulled
---(`tx`, `ty`) and how hard (`pull`), and has its `paint`, and the `heart`, `core` and `warm` of
---the ball in its middle. A later one is in front of an earlier.
---@param between? fun(u: number, v: number): number, number, number What there is where they
---meet: new stars, the clouds they are born in, and dust.
---@param after fun(light: ffi.cdata*, stars: table, births: table)
local function gather(size, members, between, after)
  return picture(size, function(u, v)
    local red, green, blue, young, birth = 0, 0, 0, 0, 0
    for index = 1, #members do
      local member = members[index]
      local ex, ey = u - member.x, v - member.y
      -- Toward what pulls it, the disk is drawn out, and a little the other way too.
      local along, across = ex * member.tx + ey * member.ty, ey * member.tx - ex * member.ty
      local stretch = 1 + member.pull * sqrt(ex * ex + ey * ey) / member.share * (along > 0 and 1 or 0.4)
      along = along / stretch
      local dx, dy = along * member.tx - across * member.ty, along * member.ty + across * member.tx
      local lu = (dx * member.cos + dy * member.sin) / member.share
      local lv = (dy * member.cos - dx * member.sin) / (member.share * member.flat) * member.mirror
      local lr = sqrt(lu * lu + lv * lv)
      if lr < 1 then
        local r1, g1, b1, y1, n1, dust = member.paint(lu, lv, lr)
        -- What is drawn out is thinner. And this one's dust dims those behind it.
        local thin = 1 / stretch ^ 0.8
        dust = dust * 0.7
        red = red * exp(-dust * 0.5) + r1 * thin
        green = green * exp(-dust * 0.9) + g1 * thin
        blue = blue * exp(-dust * 1.4) + b1 * thin
        young, birth = young + y1 * thin, birth + n1 * thin
      end
      -- The ball in its middle is round, however the disk lies.
      local ball = member.core * 1.5 * (1 - member.flat) * exp(-((sqrt(ex * ex + ey * ey) / member.heart) ^ 0.9))
      red, green, blue = red + ball * member.warm[1], green + ball * member.warm[2], blue + ball * member.warm[3]
    end
    if between then
      local stars, clouded, dust = between(u, v)
      red = red * exp(-dust * 0.5) + stars * 0.62
      green = green * exp(-dust * 0.9) + stars * 0.8
      blue = blue * exp(-dust * 1.4) + stars * 1.2
      young, birth = young + stars, birth + clouded
    end
    return red, green, blue, young, birth
  end, after)
end

-- Two galaxies that have come close. Each draws the near side of the other out toward itself and
-- flings the far side off in a long tail, and where their gas collides, stars are born in a rush.
local function interacting(size)
  -- From a pair that is only beginning to pull at each other to one that has all but merged.
  local close = random()
  local apart, toward = 0.65 - 0.4 * close, random() * TAU
  local tx, ty = cos(toward), sin(toward)
  -- What shows of a disk is the inner half of its share or so.
  local larger = 0.5 + 0.1 * random() + 0.06 * close
  local smaller = larger * (0.5 + 0.5 * random())
  local weight = smaller * smaller / (larger * larger + smaller * smaller)
  local members = {}
  for index = 1, 2 do
    local share, side = index == 1 and larger or smaller, index == 1 and -weight or 1 - weight
    -- A bar doesn't outlast being pulled about.
    local paint, scatter, ball = spiral_light(size, pick_kind(true), share)
    local lean = random() * pi
    members[index] = {
      x = tx * apart * side,
      y = ty * apart * side,
      share = share,
      tx = index == 1 and tx or -tx,
      ty = index == 1 and ty or -ty,
      pull = (0.2 + 0.35 * random()) * (0.6 + 0.4 * close),
      lean = lean,
      cos = cos(lean),
      sin = sin(lean),
      flat = 0.4 + 0.6 * random(),
      mirror = random() < 0.5 and 1 or -1,
      paint = paint,
      scatter = scatter,
      heart = ball.reach * BALL * share,
      core = ball.bright,
      warm = ball.tint,
    }
  end
  local cool, glow = COOL[random(#COOL)], GLOW[random(#GLOW)]
  local ox, oy = random() * 200, random() * 200
  local mx, my = (members[1].x + members[2].x) / 2, (members[1].y + members[2].y) / 2
  local reach, rush = apart * 0.5 + 0.08, max(0, (close - 0.35) / 0.65)
  local between = rush > 0
      and function(u, v)
        local du, dv = u - mx, v - my
        local amount = rush * exp(-(du * du + dv * dv) / (reach * reach))
        local patches, tufts = clouds(u * 8 + ox, v * 8 + oy, 4), clouds(u * 21 + oy, v * 21 + ox, 3)
        local thread = vein(u * 9 + ox + 3, v * 9 + oy + 7, 4)
        thread = thread * thread
        thread = thread * thread * thread
        return amount * 2.2 * patches * patches * (0.3 + 2.4 * tufts * tufts),
          amount * 1.5 * patches,
          amount * (2.6 * thread + 1.2 * smooth(0.5, 0.75, clouds(u * 3.5 + oy, v * 3.5 + ox, 3)))
      end
    or nil
  return gather(size, members, between, function(light, stars, births)
    for _, member in ipairs(members) do
      member.scatter(light, stars, births)
      -- The tail leaves from the far side, the way the arms trail.
      local away = atan2(-member.ty, -member.tx) - member.mirror * (0.3 + 0.8 * random())
      local slant = away - member.lean
      local from = member.share * 0.5 / sqrt(cos(slant) ^ 2 + (sin(slant) / member.flat) ^ 2)
      trail(
        light,
        size,
        member.x + from * cos(away),
        member.y + from * sin(away),
        away + member.mirror * (pi / 2 - 0.6),
        member.x,
        member.y,
        member.mirror,
        (0.4 + 0.8 * random()) * (0.5 + 0.5 * close),
        member.share * (0.09 + 0.06 * random()),
        0.08 + 0.08 * random(),
        0.12,
        4,
        cool,
        glow
      )
    end
    local gap = apart - (larger + smaller) * 0.5
    if gap > 0.03 then
      -- A bridge from the one to the other.
      local first, second = members[1], members[2]
      trail(
        light,
        size,
        first.x + tx * larger * 0.5,
        first.y + ty * larger * 0.5,
        toward + (random() - 0.5) * 0.4,
        second.x,
        second.y,
        0,
        gap * 1.3,
        0.03 + 0.02 * random(),
        0.07 + 0.06 * random(),
        0.1,
        3,
        cool,
        glow
      )
    end
  end)
end

-- A spiral falling into a cluster of galaxies. The hot gas there blows its own gas out behind it,
-- where it goes on making stars in long streamers, as a jellyfish trails its arms.
local function stripped(size)
  local wind, share = random() * TAU, 0.6 + 0.1 * random()
  local paint, scatter, ball = spiral_light(size, pick_kind(true), share)
  local lean = random() * pi
  local member = {
    x = -cos(wind) * 0.36,
    y = -sin(wind) * 0.36,
    share = share,
    tx = cos(wind),
    ty = sin(wind),
    pull = 0.12,
    cos = cos(lean),
    sin = sin(lean),
    flat = 0.45 + 0.5 * random(),
    mirror = random() < 0.5 and 1 or -1,
    paint = paint,
    heart = ball.reach * BALL * share,
    core = ball.bright,
    warm = ball.tint,
  }
  local cool, glow = { { 0.5, 0.75, 1.3 }, { 0.62, 0.82, 1.25 } }, GLOW[random(#GLOW)]
  return gather(size, { member }, nil, function(light, stars, births)
    scatter(light, stars, births)
    for _ = 1, random(4, 8) do
      local side, from = (random() - 0.5) * 2.2, share * (0.3 + 0.3 * random())
      trail(
        light,
        size,
        member.x + from * cos(wind + side),
        member.y + from * sin(wind + side) * member.flat,
        wind + (random() - 0.5) * 0.7,
        member.x,
        member.y,
        0,
        0.35 + 0.6 * random(),
        share * (0.03 + 0.05 * random() ^ 2),
        0.14 + 0.12 * random(),
        0.22,
        random(8, 16),
        cool,
        glow,
        0.04
      )
    end
  end)
end
-- The field ---------------------------------------------------------------------------------

-- What colors a galaxy's light. The farther, the redder, and dust reddens some too.
local WHITE, GOLD, ORANGE = { 1, 1, 1 }, { 1.1, 0.94, 0.72 }, { 1.2, 0.8, 0.5 }
local RED, BLUE = { 1.25, 0.5, 0.3 }, { 0.7, 0.92, 1.3 }
local TINTS = {
  deep = { WHITE, GOLD, GOLD, ORANGE, ORANGE, RED, RED, BLUE, BLUE },
  middle = { WHITE, WHITE, WHITE, GOLD, GOLD, ORANGE, RED, BLUE, BLUE },
  near = { WHITE, WHITE, WHITE, GOLD },
}

-- How a pixel's light shows: bright parts level off rather than clip.
local CURVE_STEPS, CURVE_TOP = 4096, 5
local CURVE = ffi.new("float[?]", CURVE_STEPS + 1)
for index = 0, CURVE_STEPS do
  local light = index / CURVE_STEPS * CURVE_TOP
  CURVE[index] = min(255, 262 * (1 - exp(-1.45 * light)) ^ 0.92)
end
-- Dither evens out dim shades. On a coarse grid the pattern itself can flicker
-- as the picture changes. Fade it out by half scale.
local DITHER = ffi.new("float[64]")
for y = 0, 7 do
  for x = 0, 7 do
    local value, mask, both = 0, 32, bit.bxor(x, y)
    for shift = 0, 2 do
      value = value + mask * (bit.rshift(both, shift) % 2) + mask / 2 * (bit.rshift(x, shift) % 2)
      mask = mask / 4
    end
    DITHER[y * 8 + x] = 0.5 + ((value + 0.5) / 64 - 0.5) * max(0, 2 * OPTIONS.scale - 1)
  end
end

-- The big galaxies: what kinds there are, how often each comes, the flattest it may lie (`tilt`,
-- for those that lie at a slant), how fast it turns, of what a spiral does, and whether its stars
-- are all old.
local HEROES = {
  { name = "spiral", odds = 46, tilt = 0.3, turn = 1 },
  { name = "pair", odds = 9, paint = interacting },
  { name = "edge", odds = 8, paint = edge_on },
  { name = "lenticular", odds = 6, paint = lenticular, tilt = 0.3, turn = 0.4, old = true },
  { name = "giant", odds = 6, paint = giant, old = true },
  { name = "irregular", odds = 6, paint = irregular, tilt = 0.6, turn = 0.5 },
  { name = "sombrero", odds = 4, paint = sombrero, old = true },
  { name = "ring", odds = 2, paint = ring_galaxy, tilt = 0.45, turn = 0.5 },
  { name = "cluster", odds = 4, paint = cluster, old = true },
  { name = "dwarf", odds = 4, paint = dwarf, tilt = 0.7 },
  { name = "stripped", odds = 3, paint = stripped },
}

---Which of the big galaxies there are to be, and which of the spirals: all, or those that
---OPTIONS.only names.
---@return table heroes
---@return table? kinds
local function chosen()
  local wanted, known, heroes, kinds = {}, {}, { odds = 0 }, nil
  for name in OPTIONS.only:gmatch("[^,%s]+") do
    wanted[name] = true
  end
  for _, kind in ipairs(KINDS) do
    known[#known + 1] = kind.name
    if wanted[kind.name] then
      kinds, wanted.spiral, wanted[kind.name] = kinds or {}, true, nil
      kinds[#kinds + 1] = kind
    end
  end
  local all = next(wanted) == nil
  for _, hero in ipairs(HEROES) do
    known[#known + 1] = hero.name
    if all or wanted[hero.name] then
      heroes[#heroes + 1], heroes.odds, wanted[hero.name] = hero, heroes.odds + hero.odds, nil
    end
  end
  local stray = next(wanted)
  if stray then
    table.sort(known)
    error(("there is no kind of galaxy called %s. The kinds are %s."):format(stray, table.concat(known, ", ")), 0)
  end
  return heroes, kinds
end

local Field = {}
Field.__index = Field

-- Round down to even dimensions, as a zoom takes pixels off both edges.
local function scaled(size, fraction)
  return max(2, floor(size * fraction / 2) * 2)
end

-- Only the terminal's crop needs even dimensions. An image 802 pixels wide
-- can be painted on exactly 401 samples at half scale.
local function samples(size)
  return max(2, floor(size * OPTIONS.scale + 0.5))
end

---@param width integer The pane's, in pixels.
---@param height integer
function Field.new(width, height)
  for index = 0, 65535 do
    LATTICE[index] = random()
  end
  local self = setmetatable({ sheets = {}, width = width, height = height }, Field)
  local largest, painted = 0, 0
  for index, plan in ipairs(SHEETS) do
    if plan.name == "pass" and OPTIONS.through == 0 then
      break
    end
    local scale = min(1, sqrt(SHEET_PIXELS * plan.share / (width * height)))
    local sheet = {
      index = index,
      name = plan.name,
      doubling = plan.doubling / OPTIONS.speed,
      -- The share of itself that it grows by in a second.
      rate = log(2) * OPTIONS.speed / plan.doubling,
      growth = plan.growth,
      opaque = index == 1,
      every = plan.doubling / OPTIONS.speed * log(plan.growth) / log(2),
      width = scaled(width, scale),
      height = scaled(height, scale),
      galaxies = {},
      -- How long it has been going, in seconds.
      time = 0,
      owed = 0,
      next_hero = 0,
      -- Galaxies that are on their way to it from another sheet.
      arriving = {},
    }
    sheet.reach = sqrt(sheet.width ^ 2 + sheet.height ^ 2) / 2
    sheet.from, sheet.to = ffi.new("int[?]", sheet.height), ffi.new("int[?]", sheet.height)
    largest = max(largest, sheet.width * sheet.height)
    painted = max(painted, samples(sheet.width) * samples(sheet.height))
    self.sheets[index], self[plan.name] = sheet, sheet
  end
  self.view, self.scaled = {}, {}
  self.light = ffi.new("float[?]", painted * 3)
  self.bytes = ffi.new("uint8_t[?]", largest * 4)
  self.library = { spirals = {} }

  self.heroes, self.kinds = chosen()

  -- Where the view heads to begin with.
  local far, way = OPTIONS.wander * 0.6 * sqrt(random()), random() * TAU
  local hold = OPTIONS.hold * (0.6 + 0.8 * random()) / OPTIONS.speed
  self.legs = { { from = 0, arrives = 0, ends = hold, x = far * cos(way), y = far * sin(way) } }
  return self
end

---The stretch of the way that a time falls in. The view swings to a new heading and then holds it
---for a while, and that is a leg. Where it heads is a share of the way from the middle of the pane
---to its edges.
function Field:leg(time)
  local legs = self.legs
  while legs[#legs].ends < time do
    local last = legs[#legs]
    local x, y
    for _ = 1, 8 do
      local far, way = OPTIONS.wander * sqrt(random()), random() * TAU
      x, y = far * cos(way), far * sin(way)
      -- Far enough from the last to be worth the swing.
      if (x - last.x) ^ 2 + (y - last.y) ^ 2 > (0.6 * OPTIONS.wander) ^ 2 then
        break
      end
    end
    local arrives = last.ends + OPTIONS.swing * (0.8 + 0.4 * random()) / OPTIONS.speed
    legs[#legs + 1] = {
      from = last.ends,
      arrives = arrives,
      ends = arrives + OPTIONS.hold * (0.6 + 0.8 * random()) / OPTIONS.speed,
      x = x,
      y = y,
      was_x = last.x,
      was_y = last.y,
    }
    if #legs > 40 then
      table.remove(legs, 1)
    end
  end
  local index = #legs
  while index > 1 and legs[index].from > time do
    index = index - 1
  end
  return legs[index]
end

---Where the view is heading at a time.
function Field:heading(time)
  local leg = self:leg(time)
  if time >= leg.arrives then
    return leg.x, leg.y
  end
  -- It starts to swing gently and settles gently.
  local t = max(0, (time - leg.from) / (leg.arrives - leg.from))
  t = t * t * t * (t * (6 * t - 15) + 10)
  return leg.was_x + (leg.x - leg.was_x) * t, leg.was_y + (leg.y - leg.was_y) * t
end

-- The most that going through a galaxy speeds up the sheet it is on.
local TOP_GEAR = 10

---How many times faster than usual the sheets in front are going, for the big galaxy that the view
---is going through. The nearer the view is to anything, the faster that grows, and without end: as
---one over how far there is left to go.
function Field:gear(time)
  local rush = self.rush
  if not rush or time <= rush.from then
    return 1
  end
  local rate = self.near.rate
  if rush.till and time > rush.till then
    -- Out the far side, it eases back.
    local top = min(TOP_GEAR, 1 / max(1e-6, 1 - rate * (rush.till - rush.from)))
    return 1 + (top - 1) * exp(-(time - rush.till) / 0.3)
  end
  return min(TOP_GEAR, 1 / max(1e-6, 1 - rate * (time - rush.from)))
end

---How fast a sheet is growing at a time: the share of itself that it grows by in a second.
function Field:rate(sheet, time)
  if sheet.name == "pass" then
    return sheet.rate * self:gear(time)
  elseif sheet.name == "veil" then
    -- The gas goes by faster than the galaxy it is in, being nearer.
    return max(sheet.rate, 1.15 * self.pass.rate * self:gear(time))
  elseif sheet.name == "through" then
    -- And the stars faster than that.
    return max(sheet.rate, 1.3 * self.pass.rate * self:gear(time))
  end
  return sheet.rate
end

---How a sheet moves between two times. Everything on it moves away from where the view is heading,
---and the faster the farther from there it is, so what was at `p` comes to be at
---`growth * (p - carried)`.
---@return number growth
---@return number carried_x As a share of half the sheet's width.
---@return number carried_y And of half its height.
function Field:carry(sheet, from, to)
  local steps = max(1, math.ceil((to - from) / 0.05))
  local step = (to - from) / steps
  local grown, carried_x, carried_y = 0, 0, 0
  for index = 1, steps do
    local time = from + (index - 0.5) * step
    local more = self:rate(sheet, time) * step
    local x, y = self:heading(time)
    local weight = more * exp(-grown - more / 2)
    carried_x, carried_y = carried_x + weight * x, carried_y + weight * y
    grown = grown + more
  end
  return exp(grown), carried_x, carried_y
end

---The part of a sheet's image to show at `time`, when it was drawn for `drawn`.
---@param width? integer The image's, when it isn't the sheet's.
---@param height? integer
---@return integer x, integer y, integer width, integer height
function Field:window(sheet, drawn, time, width, height)
  width, height = width or sheet.width, height or sheet.height
  local growth, carried_x, carried_y = self:carry(sheet, drawn, time)
  local across = max(2, min(width, floor(width / growth / 2 + 0.5) * 2))
  local down = max(2, min(height, floor(height / growth / 2 + 0.5) * 2))
  local x = floor((width - across) / 2 + carried_x * width / 2 + 0.5)
  local y = floor((height - down) / 2 + carried_y * height / 2 + 0.5)
  return max(0, min(width - across, x)), max(0, min(height - down, y)), across, down
end

---Paint the pictures that the small galaxies share.
function Field:prepare()
  local library = self.library
  for index = 1, 9 do
    -- One of each kind, and then some.
    library.spirals[index] = spiral(256, KINDS[index])
  end
  library.elliptical, library.irregulars = elliptical(256), { irregular(128), irregular(128) }
  library.edges = { edge_on(256, "disk"), edge_on(256, "spindle"), sombrero(256) }
  library.ball, library.mote, library.nova = ball_picture(256), mote_picture(64), nova_picture(128)
  library.veils = {
    young = { veil_picture(256), veil_picture(256), veil_picture(256) },
    old = { veil_picture(256, true), veil_picture(256, true) },
  }
  self.round = { picture = library.ball, turn = 0, mirror = 1, tint = { 1, 1, 1 } }
  -- Its cross leans as those of our own galaxy's stars do.
  self.star = { picture = library.nova, lean = 0.21, turn = 0, flat = 1, mirror = 1, tint = { 1, 1, 1 } }
  -- The rest can wait until there is time to paint them. The last is painted first.
  library.lenses, library.pairs, library.rings = {}, {}, {}
  self.extras = {
    { "rings", ring_galaxy, 128 },
    { "pairs", interacting, 256 },
    { "irregulars", dwarf, 128 },
    { "lenses", lenticular, 256 },
    { "pairs", interacting, 256 },
    { "lenses", lenticular, 256 },
    { "pairs", interacting, 256 },
  }
  collectgarbage()
end

---@param x number Where it is, from the middle of the sheet.
---@param y number
local function add(self, sheet, x, y, radius, born)
  local library, roll = self.library, random()
  local galaxy = {
    x = x,
    y = y,
    radius = radius,
    born = born,
    tint = TINTS[sheet.name][random(#TINTS[sheet.name])],
    -- How it lies: which way it leans, how far, and how it is turned.
    lean = random() * pi,
    flat = 0.25 + 0.75 * sqrt(random()),
    turn = random() * TAU,
    bright = 0.75 + 0.7 * random(),
    -- The arms trail, whichever way round it is.
    mirror = random() < 0.5 and 1 or -1,
    spin = 0,
  }
  if roll < 0.46 then
    galaxy.picture = library.spirals[random(#library.spirals)]
  elseif roll < 0.66 then
    galaxy.picture, galaxy.flat = library.elliptical, 0.55 + 0.45 * random()
    galaxy.tint = random() < 0.5 and GOLD or ORANGE
  elseif roll < 0.76 then
    galaxy.picture, galaxy.flat = library.edges[random(#library.edges)], 1
  elseif roll < 0.84 then
    galaxy.picture = library.irregulars[random(#library.irregulars)]
  elseif roll < 0.92 and #library.lenses > 0 then
    galaxy.picture = library.lenses[random(#library.lenses)]
  elseif roll < 0.985 and #library.pairs > 0 then
    galaxy.picture, galaxy.flat = library.pairs[random(#library.pairs)], 1
  elseif #library.rings > 0 then
    galaxy.picture = library.rings[random(#library.rings)]
  else
    galaxy.picture = library.spirals[random(#library.spirals)]
  end
  sheet.galaxies[#sheet.galaxies + 1] = galaxy
  return galaxy
end

---Pick what the next big galaxy is: not what either of the last two was, unless a spiral.
local function pick_hero(self)
  local heroes, hero = self.heroes, nil
  for _ = 1, 20 do
    local roll = random() * heroes.odds
    for _, other in ipairs(heroes) do
      roll, hero = roll - other.odds, other
      if roll <= 0 then
        break
      end
    end
    if hero.name == "spiral" or #heroes < 4 or hero ~= self.last_hero and hero ~= self.hero_before then
      break
    end
  end
  if hero.name ~= "spiral" then
    self.last_hero, self.hero_before = hero, self.last_hero
  end
  return hero
end

---Bring in a big galaxy, small as yet. It gets a picture of its own, and stays out of sight until
---that is painted. It is put where the way the view is going to go will take it past at the
---distance asked for.
---@param off_x number Where it is to be once it is large, from where the view is heading then, in
---its own radii.
---@param off_y number
local function add_hero(self, sheet, radius, off_x, off_y, group)
  local time, half_x, half_y = sheet.time, sheet.width / 2, sheet.height / 2
  -- When it will be large, and the leg of the way that is in. It is there by the time the view has
  -- swung round to that heading.
  local large = time + max(0, log(sheet.height * 0.15 / radius)) / log(2) * sheet.doubling
  local leg = self:leg(large)
  local growth, carried_x, carried_y = self:carry(sheet, time, max(time, leg.arrives))
  local galaxy = add(
    self,
    sheet,
    leg.x * half_x / growth + off_x * radius + carried_x * half_x,
    leg.y * half_y / growth + off_y * radius + carried_y * half_y,
    radius,
    0
  )
  galaxy.hero, galaxy.bright, galaxy.picture, galaxy.group = true, 1.1, nil, group
  galaxy.tint = random() < 0.12 and GOLD or WHITE
  local hero = pick_hero(self)
  galaxy.paint, galaxy.old = hero.paint, hero.old
  galaxy.flat = hero.tilt and hero.tilt + (1 - hero.tilt) * random() or 1
  galaxy.spin = (hero.turn or 0) * (HERO_TURN[1] + (HERO_TURN[2] - HERO_TURN[1]) * random()) * OPTIONS.turn * pi / 180
  if hero.name == "spiral" then
    -- Not a kind that just went by.
    local kind
    for _ = 1, 20 do
      kind = self.kinds and self.kinds[random(#self.kinds)] or pick_kind()
      if kind ~= self.last_kind and kind ~= self.kind_before then
        break
      end
    end
    self.last_kind, self.kind_before = kind, self.last_kind
    galaxy.paint, galaxy.kind = spiral, kind
  end
  return galaxy
end

---Give a big galaxy the small ones that go round it. They are as far off as it is, so they grow
---with it and keep their places by it.
local function add_companions(self, sheet, hero)
  local library = self.library
  for _ = 1, floor(random() * 3 * OPTIONS.companions + 0.5) do
    local far, way = 1.15 + 1.7 * random(), random() * TAU
    local small = add(
      self,
      sheet,
      hero.x + far * hero.radius * cos(way),
      hero.y + far * hero.radius * sin(way),
      hero.radius * (0.035 + 0.065 * random()),
      0
    )
    -- Of the two kinds that small ones are: a ragged one that is making stars, or a smooth old one.
    if random() < 0.55 then
      small.picture, small.tint = library.irregulars[random(#library.irregulars)], WHITE
    else
      small.picture, small.flat = library.elliptical, 0.6 + 0.4 * random()
      small.tint = random() < 0.5 and GOLD or WHITE
    end
    small.bright = 0.45 + 0.4 * random()
  end
end

---Bring in the next big galaxies: one, or a few that are near each other.
---@return integer count
local function add_heroes(self, sheet, radius)
  -- How near the view passes: through about half, and by the rest at a distance.
  local pass = OPTIONS.pass_near + (OPTIONS.pass_far - OPTIONS.pass_near) * random() ^ 2
  -- Not all on the same side.
  sheet.side = (sheet.side or random() * TAU) + 2.4 + 0.8 * (random() - 0.5)
  local x, y = pass * cos(sheet.side), pass * sin(sheet.side)
  local count = min(random(1, OPTIONS.group), random(1, OPTIONS.group))
  -- They are as far off as each other, so the view goes through them together.
  local group = {}
  add_companions(self, sheet, add_hero(self, sheet, radius, x, y, group))
  for _ = 2, count do
    -- A neighbor: smaller or larger, and a few radii off.
    local size, far, way = radius * (0.45 + 0.75 * random()), 2 + 2.5 * random(), random() * TAU
    add_companions(
      self,
      sheet,
      add_hero(self, sheet, size, (x + far * cos(way)) * radius / size, (y + far * sin(way)) * radius / size, group)
    )
  end
  return count
end

---How many times the near sheet doubles before the next big galaxies come, after `count` of them.
local function hero_wait(count)
  return HERO_WAIT * OPTIONS.space * (0.55 + 0.9 * random()) * (0.7 + 0.3 * count)
end

---Paint the picture of the largest galaxy that is waiting for one, or failing that, one more for
---the small ones to share.
---@return boolean painted False when there was nothing to paint.
function Field:paint()
  local next_galaxy
  for _, sheet in ipairs(self.sheets) do
    for _, galaxy in ipairs(sheet.galaxies) do
      if galaxy.paint and (not next_galaxy or galaxy.radius > next_galaxy.radius) then
        next_galaxy = galaxy
      end
    end
  end
  if next_galaxy then
    local made = next_galaxy.paint(HERO_PIXELS, next_galaxy.kind)
    next_galaxy.picture, next_galaxy.paint, next_galaxy.born = made, nil, 0
  else
    local extra = table.remove(self.extras)
    if not extra then
      return false
    end
    local shared = self.library[extra[1]]
    shared[#shared + 1] = extra[2](extra[3])
  end
  -- What painting it took is a good deal, and isn't given back until this.
  collectgarbage()
  return true
end

local SPECK = {
  deep = function()
    return min(20, 0.52 / (random() + 0.0015) ^ 0.64)
  end,
  middle = function()
    return min(34, 2.2 / (random() + 0.008) ^ 0.62)
  end,
}

---Add one of the small far galaxies to a sheet, anywhere on it.
local function add_speck(self, sheet, born)
  local far, way = sheet.reach * sqrt(random()), random() * TAU
  add(self, sheet, far * cos(way), far * sin(way), SPECK[sheet.name](), born)
end

---How fast a galaxy is turning, in radians a second. Only the big ones turn, and not until they
---are near: it starts gently as they come, and has stopped by the time the view goes through.
local function turning(galaxy, sheet)
  if galaxy.spin == 0 then
    return 0
  end
  local size = galaxy.radius / sheet.height
  local stop = OPTIONS.through > 0 and OPTIONS.enter or 1.2
  return galaxy.spin * smooth(1, 3, size / OPTIONS.turn_at) * (1 - smooth(0.6 * stop, 0.92 * stop, size))
end

-- A galaxy that the view is going through thins out as there is less of it ahead: it starts to
-- when this share of the way there is left, and none of it is left at this share.
local THIN_FROM, THIN_TO = 0.5, 0.1
-- What comes up or fades is drawn again each time this much of the light on the screen has come or
-- gone, which is too small a step to see, and at most 30 times a second. FADE_REST
-- is the light of everything else, taking a big galaxy that fills the screen as 1.
local FADE_STEP, FADE_REST = 0.012, 0.4
local FADE_INTERVAL = 1 / 30
-- Only what is this much of the sheet's height across is big enough for its coming or going to show.
local FADE_SIZE = 0.05
-- How many pixels a second the galaxy that the view is going through is drawn on while it fades. It
-- is drawn often then, and this keeps that to about a third of what one core can do.
local FADE_PIXELS = 1.2e7
-- How many seconds a galaxy takes to come up sharp once the view starts to go through it.
local SHARPEN = 1.2

---Whether a galaxy is done with: it has gone on to the sheet that the view goes through it on, or
---the view is through it, or it has faded as it neared.
local function gone(galaxy, sheet)
  if galaxy.leaves then
    return sheet.time >= galaxy.leaves
  elseif galaxy.entered then
    return galaxy.entered / galaxy.radius <= THIN_TO
  end
  return galaxy.radius >= sheet.height * 1.5
end

-- How long ahead a galaxy's move from one sheet to another is set, in seconds, so that both sheets
-- are drawn for the moment it happens.
local LEAD = 0.5

---Send the big galaxies that have come near on to the sheet that the view goes through them on.
local function hand_over(self, sheet)
  local pass, sync = self.pass, self.sync
  if sync and sheet.time >= sync and pass.time >= sync then
    sync, self.sync = nil, nil
  end
  -- The ones that are near enough, and with each the others that are as far off as it is.
  local going
  for _, galaxy in ipairs(sheet.galaxies) do
    local size = galaxy.radius / sheet.height
    if galaxy.hero and galaxy.picture and not galaxy.leaves and size >= OPTIONS.enter and size < 0.9 then
      going = going or {}
      going[galaxy.group] = true
    end
  end
  if not going then
    return
  end
  if not sync then
    local at = max(sheet.time, pass.time) + LEAD
    local rush = self.rush
    if rush and (rush.till and at < rush.till + 1.2 or not rush.till and self:gear(at) > 1.5) then
      -- That sheet is well into another galaxy, and too fast to join. These wait.
      return
    end
    if not rush or rush.till then
      self.rush = { from = at }
    end
    sync, self.sync = at, at
    pass.good_for = min(pass.good_for or LEAD, at - pass.time)
  elseif sync <= sheet.time or sync <= pass.time then
    -- One of the two is already drawn for the last move.
    return
  end
  local scale = pass.height / sheet.height
  for _, galaxy in ipairs(sheet.galaxies) do
    if galaxy.hero and galaxy.picture and not galaxy.leaves and going[galaxy.group] then
      local copy = {}
      for key, value in pairs(galaxy) do
        copy[key] = value
      end
      copy.x, copy.y, copy.radius = galaxy.x * scale, galaxy.y * scale, galaxy.radius * scale
      copy.since, copy.enters, copy.spin = sheet.time, sync, 0
      galaxy.leaves, galaxy.spin = sync, 0
      pass.arriving[#pass.arriving + 1] = copy
    end
  end
end

---Take in the galaxies that have come from the sheet behind.
local function arrive(self, sheet)
  local waiting = sheet.arriving
  for index = #waiting, 1, -1 do
    local galaxy = waiting[index]
    if galaxy.enters <= sheet.time then
      table.remove(waiting, index)
      -- Where the sheet behind took it until then, and where this one has since.
      for turn, mover in ipairs({ self.near, sheet }) do
        local from = turn == 1 and galaxy.since or galaxy.enters
        local growth, carried_x, carried_y = self:carry(mover, from, turn == 1 and galaxy.enters or sheet.time)
        galaxy.x = (galaxy.x - carried_x * sheet.width / 2) * growth
        galaxy.y = (galaxy.y - carried_y * sheet.height / 2) * growth
        galaxy.radius = galaxy.radius * growth
        galaxy.entered = galaxy.entered or galaxy.radius
      end
      sheet.galaxies[#sheet.galaxies + 1] = galaxy
    end
  end
end

-- The colors of the stars that go by, in a galaxy that is still making them and in one that isn't.
local YOUNG_STARS = { BLUE, BLUE, BLUE, { 0.85, 0.95, 1.2 }, { 0.85, 0.95, 1.2 }, WHITE, GOLD, { 1.3, 0.55, 0.75 } }
local OLD_STARS = { GOLD, GOLD, ORANGE, WHITE }
-- How many of them there are at a time on a sheet of a million pixels.
local MOTES = 55

---Bring in the stars of the big galaxies that the view is going through.
local function add_motes(self, sheet, doublings)
  local pass = self.pass
  local scale = sheet.height / pass.height
  local half_x, half_y = sheet.width / 2, sheet.height / 2
  local heading_x, heading_y = self:heading(sheet.time)
  heading_x, heading_y = heading_x * half_x, heading_y * half_y
  local count = MOTES * OPTIONS.through * sheet.width * sheet.height / 1e6
  for _, galaxy in ipairs(pass.galaxies) do
    -- How far through it the view is.
    local depth = 1 - galaxy.entered / galaxy.radius
    if depth > 0 then
      -- As many as leave by the edges, once there are as many as there are going to be.
      local share = smooth(0.08, 0.4, depth) * (1 - smooth(0.8, 1 - THIN_TO, depth))
      galaxy.owed = (galaxy.owed or 0) + count * share * 2 * log(2) * doublings
      local lean_cos, lean_sin = cos(galaxy.lean), sin(galaxy.lean)
      local colors = galaxy.old and OLD_STARS or YOUNG_STARS
      for _ = 1, floor(galaxy.owed) do
        -- They come into sight ahead, mostly, and only where the galaxy is.
        local far, way = sheet.reach * random() ^ 1.6, random() * TAU
        local x, y = heading_x + far * cos(way), heading_y + far * sin(way)
        local dx, dy = x / scale - galaxy.x, y / scale - galaxy.y
        local along, across = dx * lean_cos + dy * lean_sin, (dy * lean_cos - dx * lean_sin) / galaxy.flat
        local out = sqrt(along * along + across * across) / galaxy.radius
        if math.abs(x) < half_x and math.abs(y) < half_y and out < 0.85 and random() > 0.6 * out then
          sheet.galaxies[#sheet.galaxies + 1] = {
            x = x,
            y = y,
            radius = 3 + 4.5 * random() ^ 2.5,
            born = 0,
            mote = true,
            tint = colors[random(#colors)],
            bright = 0.4 + 2.6 * random() ^ 3,
            picture = self.library.mote,
            lean = 0,
            flat = 1,
            turn = 0,
            mirror = 1,
            spin = 0,
          }
        end
      end
      galaxy.owed = galaxy.owed % 1
    end
  end
end

-- How many curtains of gas come in a second, well into a galaxy.
local VEILS = 1.3

---Bring in the glowing gas of the big galaxies that the view is going through.
local function add_veils(self, sheet, seconds)
  local pass = self.pass
  local scale = sheet.height / pass.height
  local half_x, half_y = sheet.width / 2, sheet.height / 2
  local heading_x, heading_y = self:heading(sheet.time)
  heading_x, heading_y = heading_x * half_x, heading_y * half_y
  for _, galaxy in ipairs(pass.galaxies) do
    local depth = 1 - galaxy.entered / galaxy.radius
    if depth > 0 then
      local share = smooth(0.01, 0.12, depth) * (1 - smooth(0.7, 1 - THIN_TO, depth))
      galaxy.veils = (galaxy.veils or 0) + VEILS * OPTIONS.gas * share * seconds
      local veils = self.library.veils[galaxy.old and "old" or "young"]
      local lean_cos, lean_sin = cos(galaxy.lean), sin(galaxy.lean)
      for _ = 1, floor(galaxy.veils) do
        -- Ahead and a little to one side, and only where the galaxy is. Its folds run away from
        -- where the view is heading, which is the way it goes by.
        local far, way = sheet.reach * (0.08 + 0.55 * random()), random() * TAU
        local x, y = heading_x + far * cos(way), heading_y + far * sin(way)
        local dx, dy = x / scale - galaxy.x, y / scale - galaxy.y
        local along, across = dx * lean_cos + dy * lean_sin, (dy * lean_cos - dx * lean_sin) / galaxy.flat
        local out = sqrt(along * along + across * across) / galaxy.radius
        if out < 0.6 then
          -- The nearer the middle of the galaxy, the more light there is on it, and the more of
          -- that is from old stars.
          local lit, old = 0.4 + 1.5 * exp(-out * 3), exp(-out * 5)
          sheet.galaxies[#sheet.galaxies + 1] = {
            x = x,
            y = y,
            radius = sheet.height * (0.1 + 0.16 * random()),
            born = 0,
            veil = true,
            tint = { 1 + 0.15 * old, 1 - 0.05 * old, 1 - 0.3 * old },
            bright = (galaxy.old and 0.2 or 0.3) * (0.6 + 0.8 * random()) * lit,
            picture = veils[random(#veils)],
            lean = way + 0.7 * (random() - 0.5),
            flat = 0.4 + 0.3 * random(),
            turn = 0,
            mirror = random() < 0.5 and 1 or -1,
            spin = 0,
          }
        end
      end
      galaxy.veils = galaxy.veils % 1
    end
  end
end

-- How long a star that has blown up takes to come to its brightest, in seconds, how long its light
-- then takes to fall to about a third, and how long it is kept.
local NOVA_RISE, NOVA_FADE, NOVA_LASTS = 0.7, 3.2, 14

---How bright a star that has blown up is, of its brightest.
local function nova_light(age)
  return smooth(0, NOVA_RISE, age) * exp(-max(0, age - NOVA_RISE) / NOVA_FADE)
end

---Now and then, blow up a star in one of the big galaxies in sight.
local function add_nova(self, sheet, seconds)
  self.next_nova = (self.next_nova or 8 + 30 * random()) - seconds * OPTIONS.novae
  if self.next_nova > 0 then
    return
  end
  local found = {}
  for _, galaxy in ipairs(sheet.galaxies) do
    local size = galaxy.radius / sheet.height
    if galaxy.hero and galaxy.picture and not galaxy.leaves and not galaxy.nova and size > 0.05 and size < 0.36 then
      found[#found + 1] = galaxy
    end
  end
  if #found == 0 then
    -- None is the size for it. Soon, then.
    self.next_nova = 1.5
    return
  end
  -- Out in the disk, where it shows.
  local far, way = 0.22 + 0.4 * random(), random() * TAU
  found[random(#found)].nova = { u = far * cos(way), v = far * sin(way), since = sheet.time }
  self.next_nova = 35 + 50 * random()
end

---Move a sheet on, and bring in what comes into sight with it.
local function advance(self, sheet, seconds)
  local growth, carried_x, carried_y = self:carry(sheet, sheet.time, sheet.time + seconds)
  local doublings = log(growth) / log(2)
  carried_x, carried_y = carried_x * sheet.width / 2, carried_y * sheet.height / 2
  sheet.time = sheet.time + seconds
  local reach = sheet.reach
  local galaxies, kept = sheet.galaxies, 0
  for index = 1, #galaxies do
    local galaxy = galaxies[index]
    galaxy.x, galaxy.y = (galaxy.x - carried_x) * growth, (galaxy.y - carried_y) * growth
    -- A star that is nearer is brighter more than it is larger.
    galaxy.radius = galaxy.radius * (galaxy.mote and growth ^ 0.25 or growth)
    galaxy.born = galaxy.born + doublings
    galaxy.turn = galaxy.turn + turning(galaxy, sheet) * seconds
    local far = sqrt(galaxy.x * galaxy.x + galaxy.y * galaxy.y)
    if far - galaxy.radius < reach and not gone(galaxy, sheet) then
      kept = kept + 1
      galaxies[kept] = galaxy
    end
  end
  for index = #galaxies, kept + 1, -1 do
    galaxies[index] = nil
  end

  if sheet.name == "through" then
    add_motes(self, sheet, doublings)
  elseif sheet.name == "veil" then
    add_veils(self, sheet, seconds)
  elseif sheet.name == "pass" then
    arrive(self, sheet)
    local rush = self.rush
    if rush and not rush.till and sheet.time > rush.from and #galaxies == 0 and #sheet.arriving == 0 then
      -- The view is through the last of them. No sheet is drawn for later than this yet.
      rush.till = max(sheet.time, self.veil.time, self.through.time) + 0.1
    end
  elseif SPECK[sheet.name] then
    -- As many as the growth carries off the edges.
    sheet.owed = sheet.owed + sheet.count * 2 * log(2) * doublings
    for _ = 1, floor(sheet.owed) do
      add_speck(self, sheet, 0)
    end
    sheet.owed = sheet.owed % 1
  else
    sheet.next_hero = sheet.next_hero - doublings
    while sheet.next_hero <= 0 do
      sheet.next_hero = sheet.next_hero + hero_wait(add_heroes(self, sheet, 1.2))
    end
    if OPTIONS.novae > 0 then
      add_nova(self, sheet, seconds)
    end
    if self.pass then
      hand_over(self, sheet)
    end
  end
end

---Fill the sheets as if this had been going for a while.
function Field:populate()
  for _, sheet in ipairs(self.sheets) do
    local area = sheet.width * sheet.height
    if sheet.name == "near" then
      local radius = sheet.height * 0.17
      while radius > 1.5 do
        radius = radius / 2 ^ hero_wait(add_heroes(self, sheet, radius))
      end
    elseif SPECK[sheet.name] then
      sheet.count = area * (sheet.name == "deep" and 2.4e-3 or 1.7e-4) * OPTIONS.crowd
      for _ = 1, sheet.count do
        add_speck(self, sheet, 9)
      end
    end
  end
end

---Add a galaxy's light to the pixels it covers.
local function shine(self, sheet, galaxy, x, y, bright)
  local width, height, radius, light = sheet.width, sheet.height, galaxy.radius, self.light
  local from, to, tint = sheet.from, sheet.to, galaxy.tint
  local tr, tg, tb = tint[1] * bright, tint[2] * bright, tint[3] * bright
  if radius < 1.5 then
    -- Too small to have a shape. Shared between the four nearest pixels, so that it moves evenly.
    local px, py = floor(x - 0.5), floor(y - 0.5)
    if px >= 0 and px < width - 1 and py >= 0 and py < height - 1 then
      local fx, fy = x - 0.5 - px, y - 0.5 - py
      local amount = 0.55 * radius * radius
      for dy = 0, 1 do
        local row = py + dy
        from[row], to[row] = min(from[row], px), max(to[row], px + 1)
        for dx = 0, 1 do
          local at = (row * width + px + dx) * 3
          local part = amount * (dx == 1 and fx or 1 - fx) * (dy == 1 and fy or 1 - fy)
          light[at] = light[at] + part * tr
          light[at + 1] = light[at + 1] + part * tg * 0.9
          light[at + 2] = light[at + 2] + part * tb * 0.8
        end
      end
    end
    return
  end
  local level = galaxy.picture
  -- A small one from a picture that is nearer its own size, which is the softer.
  local keen = 1.3 + 0.5 * min(1, max(0, (radius - 40) / 110))
  while level.larger and level.size < radius * keen do
    level = level.larger
  end
  local size, parts = level.size, level.parts
  local half, limit = size / 2, size - 1.001
  tr, tg, tb = tr / UNIT, tg / UNIT, tb / UNIT
  -- From a pixel's place to the picture's: lean, stretch what the tilt flattened, and turn.
  local lean_cos, lean_sin, turn_cos, turn_sin = cos(galaxy.lean), sin(galaxy.lean), cos(galaxy.turn), sin(galaxy.turn)
  if galaxy.flat == 1 then
    turn_cos, turn_sin = 1, 0
  end
  local long, short = 1 / radius, galaxy.mirror / (radius * galaxy.flat)
  local ax, ay, bx, by = lean_cos * long, lean_sin * long, -lean_sin * short, lean_cos * short
  local ux, uy = ax * turn_cos - bx * turn_sin, ay * turn_cos - by * turn_sin
  local vx, vy = ax * turn_sin + bx * turn_cos, ay * turn_sin + by * turn_cos
  -- Each row crosses the ellipse where a quadratic says.
  local qa = ux * ux + vx * vx
  local tall = sqrt(qa) * radius * radius * galaxy.flat
  local step_u, step_v = ux * half, vx * half
  for py = max(0, floor(y - tall)), min(height - 1, floor(y + tall)) do
    local dy = py + 0.5 - y
    local qb, qc = (ux * uy + vx * vy) * dy, (uy * uy + vy * vy) * dy * dy - 0.98
    local under = qb * qb - qa * qc
    if under > 0 then
      under = sqrt(under)
      local first = max(0, floor(x + (-qb - under) / qa))
      local last = min(width - 1, floor(x + (-qb + under) / qa))
      if first <= last then
        from[py], to[py] = min(from[py], first), max(to[py], last)
        local dx = first + 0.5 - x
        local u, v = (ux * dx + uy * dy + 1) * half - 0.5, (vx * dx + vy * dy + 1) * half - 0.5
        for at = (py * width + first) * 3, (py * width + last) * 3, 3 do
          local cu, cv = min(limit, max(0, u)), min(limit, max(0, v))
          local iu, iv = floor(cu), floor(cv)
          local fu, fv = cu - iu, cv - iv
          local w11 = fu * fv
          local w10, w01 = fu - w11, fv - w11
          local w00 = 1 - fu - w01
          local a = (iv * size + iu) * 3
          local b = a + size * 3
          light[at] = light[at] + tr * (parts[a] * w00 + parts[a + 3] * w10 + parts[b] * w01 + parts[b + 3] * w11)
          light[at + 1] = light[at + 1]
            + tg * (parts[a + 1] * w00 + parts[a + 4] * w10 + parts[b + 1] * w01 + parts[b + 4] * w11)
          light[at + 2] = light[at + 2]
            + tb * (parts[a + 2] * w00 + parts[a + 5] * w10 + parts[b + 2] * w01 + parts[b + 5] * w11)
          u, v = u + step_u, v + step_v
        end
      end
    end
    if radius > 60 then
      pause()
    end
  end
end

---Turn a sheet's light into the bytes of an image: RGB for the one at the back, and RGBA for the
---ones that others show through.
---@return integer length
local function develop(self, sheet)
  local width, light, bytes, opaque = sheet.width, self.light, self.bytes, sheet.opaque
  local scale, depth = CURVE_STEPS / CURVE_TOP, opaque and 3 or 4
  for y = 0, sheet.height - 1 do
    local first, last = sheet.from[y], sheet.to[y]
    ffi.fill(bytes + y * width * depth, width * depth)
    for x = first, last do
      local at = (y * width + x) * 3
      local red, green, blue = light[at], light[at + 1], light[at + 2]
      if red + green + blue > (sheet.smooth and 0.0005 or 0.002) then
        local dither = DITHER[y % 8 * 8 + x % 8]
        red = CURVE[min(CURVE_STEPS, red * scale)]
        green = CURVE[min(CURVE_STEPS, green * scale)]
        blue = CURVE[min(CURVE_STEPS, blue * scale)]
        local to = (y * width + x) * depth
        if opaque then
          bytes[to], bytes[to + 1], bytes[to + 2] =
            min(255, red + dither), min(255, green + dither), min(255, blue + dither)
        else
          -- The brightest of the three is how solid it is, so that what is behind a bright part
          -- is lost in it, and shows through a dim one.
          --
          -- The fewer shades, the less there is to send, so a dim pixel has fewer than a bright one.
          local most = max(red, green, blue)
          if sheet.smooth then
            -- A small image is shown large, where a pattern of few shades would show. It has every
            -- shade there is, and they cost little on so few pixels.
            local alpha = min(255, floor(most + 0.5))
            if alpha > 0 then
              local full = 255 / most / 4
              bytes[to] = min(255, floor(red * full + 0.5) * 4)
              bytes[to + 1] = min(255, floor(green * full + 0.5) * 4)
              bytes[to + 2] = min(255, floor(blue * full + 0.5) * 4)
              bytes[to + 3] = alpha
            end
          else
            local alpha = min(255, floor(most / 2 + dither) * 2)
            if alpha > 0 then
              local step = alpha < 40 and 32 or alpha < 96 and 16 or alpha < 176 and 8 or 4
              local full = 255 / most / step
              bytes[to] = min(255, floor(red * full + dither) * step)
              bytes[to + 1] = min(255, floor(green * full + dither) * step)
              bytes[to + 2] = min(255, floor(blue * full + dither) * step)
              bytes[to + 3] = alpha
            end
          end
        end
      end
    end
    if last >= first then
      ffi.fill(light + (y * width + first) * 3, (last - first + 1) * 12)
    end
    sheet.from[y], sheet.to[y] = width, -1
    if y % 8 == 0 then
      pause()
    end
  end
  return width * sheet.height * depth
end

-- Kitty crops in whole source pixels. Sending a half-size image would make every
-- step of the zoom twice as big, even at 60 fps. Repeat samples before compression
-- so the terminal can move by the same increments as at full detail. Work from
-- the end, so the expanded image never overwrites a sample still to be read.
local function expand(bytes, view, width, height)
  local pixels = ffi.cast("uint32_t *", bytes)
  local stride = width * (view.opaque and 3 or 4)
  local across, down = view.width / width, view.height / height
  local last
  for y = height - 1, 0, -1 do
    local row = floor((y + 0.5) * down)
    if row == last then
      ffi.copy(bytes + y * stride, bytes + (y + 1) * stride, stride)
    else
      local from, to = row * view.width, y * width
      for x = width - 1, 0, -1 do
        local sample = from + floor((x + 0.5) * across)
        if view.opaque then
          local a, b = (to + x) * 3, sample * 3
          bytes[a], bytes[a + 1], bytes[a + 2] = bytes[b], bytes[b + 1], bytes[b + 2]
        else
          pixels[to + x] = pixels[sample]
        end
      end
      last = row
    end
    if y % 8 == 0 then
      pause()
    end
  end
  return stride * height
end

---How much of its light a galaxy shows at an age and a size. New ones come up out of the dark. The
---view goes through some, and there is less of one ahead all the time. The others only fade as they
---near, from when they are `from` of the sheet's height across.
---@return number shown
---@return number age Of what it takes to come up.
---@return number thin What going through it or nearing has left of it.
local function showing(galaxy, height, grows, from, born, radius)
  local age = min(1, born / grows)
  local thin
  if galaxy.entered then
    thin = smooth(THIN_TO, THIN_FROM, galaxy.entered / radius)
  else
    thin = max(0, 1 - max(0, radius / height - from) / (1.45 - from)) ^ 1.6
  end
  return age * age * thin, age, thin
end

---Draw a sheet as it is some seconds later. Leaves the image in `self.bytes`, and how long it is
---good for in `sheet.good_for`.
---@return integer length
function Field:draw(sheet, seconds)
  local sync = self.sync
  -- Whether this is the one that a galaxy changes sheets in.
  sheet.crossed = sync ~= nil
    and (sheet.name == "near" or sheet.name == "pass")
    and sheet.time < sync
    and sheet.time + seconds >= sync
  advance(self, sheet, seconds)
  if not sheet.drawn then
    sheet.drawn = true
    for y = 0, sheet.height - 1 do
      sheet.from[y], sheet.to[y] = sheet.width, -1
    end
  end
  -- A galaxy that is far larger than its picture is as good on fewer pixels, and they are much
  -- less to send, so the sheet that the view goes through one on is drawn as small as will do.
  local view, fine, soft, newest = sheet, 1, 1, 0
  if sheet.name == "pass" then
    soft, newest = 1e9, -1e9
    for _, galaxy in ipairs(sheet.galaxies) do
      soft, newest = min(soft, galaxy.radius * 2 / HERO_PIXELS), max(newest, galaxy.enters)
    end
    -- Nor is there much to see in what is going by fast.
    fine = max(0.2, min(1, 1.5 / soft, (1.7 / self:gear(sheet.time)) ^ 2))
    if sheet.fades then
      -- It is fading, and is drawn too often for more than this.
      fine = max(0.2, min(fine, sqrt(FADE_PIXELS * sheet.fades / (sheet.width * sheet.height))))
    end
    -- One that has just come from the sheet behind is no sharper than it was there, to begin with.
    local behind = self.near.height / sheet.height
    fine = min(fine, behind + (1 - behind) * smooth(0, SHARPEN, sheet.time - newest))
    soft = min(soft, 1e3) * scaled(sheet.height, fine) / sheet.height
  end
  -- Keep the simulation and the zoom independent of the painting resolution.
  local width, height = sheet.width, sheet.height
  if #sheet.galaxies == 0 and not sheet.opaque then
    -- An empty foreground layer needs only one transparent tile, even in a large pane.
    width, height = 2, 2
    view = self.view
    view.width, view.height, view.from, view.to, view.opaque = 2, 2, sheet.from, sheet.to, false
  elseif sheet.name == "pass" or OPTIONS.scale < 1 then
    view = self.view
    width, height = scaled(sheet.width, fine), scaled(sheet.height, fine)
    view.width, view.height = samples(width), samples(height)
    view.from, view.to, view.opaque = sheet.from, sheet.to, sheet.opaque
    view.smooth = fine < 0.75
    fine = view.height / sheet.height
  end
  local across, down = view.width / sheet.width, view.height / sheet.height
  local middle_x, middle_y = sheet.width / 2, sheet.height / 2
  local fastest = 0 -- Pixels a second, at the edge of what turns.
  local flaring = 0 -- How much of its brightest a star that has blown up gains or loses in a second.
  -- The light of the big things that are coming up or fading, and how much of it comes or goes in
  -- a second. A thing that fills the screen at its brightest counts as 1.
  local fading, changing = 0, 0
  local swell = exp(self:rate(sheet, sheet.time) * 0.1) -- How much they grow in a tenth of a second.
  for index, galaxy in ipairs(sheet.galaxies) do
    local bright = galaxy.bright
    -- New ones come up out of the dark.
    local grows = galaxy.hero and 0.6
      or galaxy.mote and 0.5
      or sheet.name == "deep" and 0.7
      or galaxy.veil and 0.4
      or 1.2
    -- One that is waiting to be gone through holds on for longer as it nears.
    local from = galaxy.hero and self.pass and 0.9 or 0.5
    local shown, age, thin = showing(galaxy, sheet.height, grows, from, galaxy.born, galaxy.radius)
    bright = bright * shown
    if galaxy.radius > sheet.height * FADE_SIZE then
      -- How fast its light is changing: over the next tenth of a second, or over a few of them, so
      -- that one which is about to start fading is not left as it is until after it has.
      local soon = showing(galaxy, sheet.height, grows, from, galaxy.born + 0.1, galaxy.radius * swell)
      local later = showing(galaxy, sheet.height, grows, from, galaxy.born + 0.4, galaxy.radius * swell ^ 4)
      local rate = max(math.abs(soon - shown) * 10, math.abs(later - shown) * 2.5)
      if rate > 0 then
        local share = min(1, 3 * galaxy.radius * galaxy.radius * (galaxy.flat or 1) / (sheet.width * sheet.height))
        fading = fading + bright * share
        changing = changing + galaxy.bright * rate * share
      end
    end
    if galaxy.hero and galaxy.picture then
      -- The outer part is too dim to see move.
      fastest = max(fastest, bright > 0.04 and turning(galaxy, sheet) * galaxy.radius * 0.7 or 0)
      if age < 1 and galaxy.radius > 8 then
        -- So that it comes up evenly.
        fastest = max(fastest, TURN_STEP * 8)
      end
      if thin < 1 and thin > 0 and not galaxy.entered then
        -- And goes evenly.
        fastest = max(fastest, TURN_STEP * TURN_FPS)
      end
    end
    if galaxy.picture and bright > 0 then
      local x, y = (middle_x + galaxy.x) * across, (middle_y + galaxy.y) * down
      local tint = galaxy.tint
      if galaxy.radius > 30 and tint ~= WHITE and not galaxy.hero and not galaxy.veil then
        -- What has come this near is no longer reddened by being far.
        local nearer = self.nearer or { 1, 1, 1 }
        local mix = 0.75 * min(1, (galaxy.radius - 30) / 100)
        for channel = 1, 3 do
          nearer[channel] = tint[channel] + (1 - tint[channel]) * mix
        end
        self.nearer, galaxy.tint = nearer, nearer
      end
      local drawn = galaxy
      if fine < 1 then
        drawn = self.scaled
        drawn.radius, drawn.picture, drawn.tint = galaxy.radius * fine, galaxy.picture, galaxy.tint
        drawn.lean, drawn.turn, drawn.flat, drawn.mirror = galaxy.lean, galaxy.turn, galaxy.flat, galaxy.mirror
      end
      shine(self, view, drawn, x, y, bright)
      local ball = galaxy.picture.ball
      if ball and galaxy.flat < 0.9 and galaxy.radius > 6 then
        -- The ball in the middle of a disk is nearly as round from the side as from above.
        local round = self.round
        round.radius, round.lean = drawn.radius * ball.reach, galaxy.lean
        round.flat = sqrt(0.5 + 0.5 * galaxy.flat * galaxy.flat)
        for channel = 1, 3 do
          round.tint[channel] = galaxy.tint[channel] * ball.tint[channel]
        end
        shine(self, view, round, x, y, bright * ball.bright * min(1, (1 - galaxy.flat) * 1.5))
      end
      local nova = galaxy.nova
      if nova and sheet.time - nova.since > NOVA_LASTS then
        nova, galaxy.nova = nil, nil
      end
      if nova then
        -- Where its place in the picture is on the sheet: `shine` the other way round.
        local lean_cos, lean_sin = cos(galaxy.lean), sin(galaxy.lean)
        local turn_cos, turn_sin = cos(galaxy.turn), sin(galaxy.turn)
        if galaxy.flat == 1 then
          turn_cos, turn_sin = 1, 0
        end
        local short = galaxy.mirror / galaxy.flat
        local ax, ay, bx, by = lean_cos, lean_sin, -lean_sin * short, lean_cos * short
        local ux, uy = ax * turn_cos - bx * turn_sin, ay * turn_cos - by * turn_sin
        local vx, vy = ax * turn_sin + bx * turn_cos, ay * turn_sin + by * turn_cos
        local scale = drawn.radius / (ux * vy - uy * vx)
        local since = sheet.time - nova.since
        local star = self.star
        -- A point is the same size from any distance.
        star.radius = view.height * 0.045
        shine(
          self,
          view,
          star,
          x + (nova.u * vy - uy * nova.v) * scale,
          y + (ux * nova.v - vx * nova.u) * scale,
          1.5 * nova_light(since) * bright / galaxy.bright
        )
        flaring = max(flaring, math.abs(nova_light(since + 0.05) - nova_light(since)) * 20)
      end
      galaxy.tint = tint
    end
    if index % 64 == 0 then
      pause()
    end
  end
  local good_for = min(sheet.every, max(1 / TURN_FPS, TURN_STEP / max(fastest, 1e-6)))
  if sheet.name == "pass" or sheet.name == "veil" or sheet.name == "through" then
    -- These speed up, so how long one is good for goes by how fast it is growing. What is soft
    -- already loses nothing by growing more.
    local most = sheet.name == "pass" and max(sheet.growth, min(2.5, soft / 1.1)) or sheet.growth
    good_for = log(most) / (self:rate(sheet, sheet.time) * 1.3)
    if sheet.name == "pass" and sheet.time - newest < SHARPEN + 0.2 then
      good_for = min(good_for, 0.2)
    end
    if sheet.name == "veil" then
      -- So that the gas comes up and goes evenly. It is little to draw.
      good_for = min(good_for, 0.2)
    end
    if #sheet.galaxies == 0 then
      -- There is nothing on it to go soft.
      good_for = 1.5
    end
  end
  if flaring > 0 then
    -- In steps too small to see.
    good_for = min(good_for, max(0.1, 0.05 / flaring))
  end
  sheet.fades = changing > 0 and max(FADE_INTERVAL, FADE_STEP * (FADE_REST + fading) / changing) or nil
  if sheet.fades then
    good_for = min(good_for, sheet.fades)
  end
  if sync and sync > sheet.time and (sheet.name == "near" or sheet.name == "pass") then
    -- A galaxy is about to change sheets, and both are drawn for when it does.
    good_for = min(good_for, sync - sheet.time)
  end
  sheet.good_for = max(0.005, good_for)
  sheet.image_width, sheet.image_height = width, height
  local length = develop(self, view)
  if width ~= view.width or height ~= view.height then
    return expand(self.bytes, view, width, height)
  end
  return length
end

---A star's image: RGBA, square, and an odd number of pixels wide.
---@param reach integer How long its spikes are, in pixels.
local function star_image(reach, red, green, blue)
  local size = reach * 2 + 1
  local bytes = ffi.new("uint8_t[?]", size * size * 4)
  local tilt_cos, tilt_sin = cos(0.21), sin(0.21)
  local core, thin = 0.55 + reach * 0.034, 0.5 + reach * 0.006
  for j = 0, size - 1 do
    for i = 0, size - 1 do
      local dx, dy = i - reach, j - reach
      local r = sqrt(dx * dx + dy * dy)
      local a, b = math.abs(dx * tilt_cos + dy * tilt_sin), math.abs(dy * tilt_cos - dx * tilt_sin)
      local left = max(0, 1 - r / reach)
      local light = 2.6 * exp(-(r / core) ^ 2) + 0.34 * exp(-r / (core * 2.1)) * left
      light = light + (exp(-(a / thin) ^ 2) + exp(-(b / thin) ^ 2)) * 0.9 * left * left * left
      local alpha = floor(255 * (1 - exp(-1.5 * light)) + 0.5)
      if alpha > 0 then
        local at, white = (j * size + i) * 4, min(1, light * 0.55)
        bytes[at], bytes[at + 1] = 255 * (red + (1 - red) * white), 255 * (green + (1 - green) * white)
        bytes[at + 2], bytes[at + 3] = 255 * (blue + (1 - blue) * white), alpha
      end
    end
  end
  return bytes, size
end

-- The sizes that a star's image comes in, from when it is faint to the largest.
local STAR_SIZES = 14

---@param height integer The pane's, in pixels.
local function star_reach(height, step)
  return max(2, floor(height * 0.05 * (step / STAR_SIZES) ^ 1.2 + 0.5))
end

---Move the stars on, and replace the ones that have left.
function Field:move_stars(seconds)
  self.stars = self.stars or {}
  self.star_time = (self.star_time or 0) + seconds
  local middle_x, middle_y = self.width / 2, self.height / 2
  local reach, growth = sqrt(self.width ^ 2 + self.height ^ 2) / 2, 2 ^ (seconds * OPTIONS.speed / STAR_DOUBLING)
  -- They move away from where the view is heading, as everything does.
  local heading_x, heading_y = self:heading(self.star_time)
  heading_x, heading_y = heading_x * middle_x, heading_y * middle_y
  for index = 1, OPTIONS.stars do
    local star = self.stars[index]
    if not star or star.from_x * star.from_x + star.from_y * star.from_y > (reach * 1.05) ^ 2 then
      local far, way = reach * (0.12 + 0.75 * random()), random() * TAU
      star = {
        -- From the middle of the pane.
        from_x = far * cos(way),
        from_y = far * sin(way),
        age = 0,
        size = (0.35 + 0.65 * random() ^ 2) * STAR_SIZES,
        hue = random() < 0.7 and 1 or 2,
      }
      self.stars[index] = star
    end
    star.from_x = heading_x + (star.from_x - heading_x) * growth
    star.from_y = heading_y + (star.from_y - heading_y) * growth
    star.age = star.age + seconds
    star.step = max(1, floor(min(1, star.age / 8) * star.size + 0.5))
    star.x, star.y = middle_x + star.from_x, middle_y + star.from_y
  end
  return self.stars
end

local STAR_HUES = { { 0.72, 0.85, 1 }, { 1, 0.8, 0.55 } }

-- The terminal --------------------------------------------------------------------------------

local ESC = "\27"
local ST = ESC .. "\\"

-- How many pixels a cell is, where the terminal has to be asked, and a guess until it has said.
local cell = { width = 16, height = 32, asked = false }

---Send bytes to the terminal, all of them.
---@type fun(data: ffi.cdata*, length: integer)
local write
---What was typed. Round the wait up to a millisecond so an idle loop sleeps through
---the last fraction of a millisecond instead of repeatedly polling with a timeout of zero.
---@type fun(seconds: number): string
local input
---The pane's size, in cells and in pixels, and whether the pixels are a guess.
---@type fun(): integer, integer, integer, integer, boolean?
local pane_size
---Take keys as they are typed, with nothing shown for them.
---@type fun(): fun() restore Puts the terminal back as it was.
local raw

if WINDOWS then
  -- The console that this runs in: -10 is what it reads from and -11 what it writes to.
  local console_in, console_out = C.GetStdHandle(0xFFFFFFF6), C.GetStdHandle(0xFFFFFFF5)
  local count, events, screen = ffi.new("uint32_t[1]"), ffi.new("hubble_event[128]"), ffi.new("hubble_screen")

  function write(data, length)
    local sent = 0
    while sent < length do
      if C.WriteFile(console_out, data + sent, length - sent, count, nil) == 0 then
        -- The terminal is gone.
        os.exit(1)
      end
      sent = sent + count[0]
    end
  end

  function input(seconds)
    local waited = C.WaitForSingleObject(console_in, max(0, math.ceil(seconds * 1000)))
    if waited == 258 then
      -- Nothing came in time.
      return ""
    end
    if waited ~= 0 or C.ReadConsoleInputW(console_in, events, 128, count) == 0 then
      os.exit(1)
    end
    local typed = {}
    for index = 0, count[0] - 1 do
      local event = events[index]
      -- A key going down that has a character to it, which is how what the terminal sends comes
      -- too. The rest is keys coming up, and the pane changing size or being looked away from.
      if event.kind == 1 and event.down ~= 0 and event.letter ~= 0 then
        typed[#typed + 1] = string.char(min(event.letter, 127))
      end
    end
    return table.concat(typed)
  end

  function pane_size()
    if C.GetConsoleScreenBufferInfo(console_out, screen) == 0 then
      return 80, 24, 80 * cell.width, 24 * cell.height, true
    end
    local columns, rows = screen.right - screen.left + 1, screen.bottom - screen.top + 1
    -- A console doesn't know its size in pixels.
    return columns, rows, columns * cell.width, rows * cell.height, true
  end

  function raw()
    local was_in, was_out = ffi.new("uint32_t[1]"), ffi.new("uint32_t[1]")
    if C.GetConsoleMode(console_in, was_in) == 0 or C.GetConsoleMode(console_out, was_out) == 0 then
      io.stderr:write("hubble-hd: This needs a terminal to run in.\n")
      os.exit(1)
    end
    -- 0x200 gives keys as the characters that a terminal sends for them, and without the bits
    -- for lines, echo and Ctrl+C they come as they are typed. 0x1 and 0x4 have escape sequences
    -- in what is written taken as such.
    C.SetConsoleMode(console_in, 0x200)
    C.SetConsoleMode(console_out, bit.bor(was_out[0], 0x1, 0x4))
    -- Windows wakes a waiting program only every 16 ms or so unless asked for better, and a frame
    -- is 17.
    local timer = ffi.load("winmm")
    timer.timeBeginPeriod(1)
    return function()
      timer.timeEndPeriod(1)
      C.SetConsoleMode(console_in, was_in[0])
      C.SetConsoleMode(console_out, was_out[0])
    end
  end
else
  local INPUT, OUTPUT = 0, 1
  local poll_box, read_box, size_box = ffi.new("hubble_poll[1]"), ffi.new("uint8_t[4096]"), ffi.new("hubble_size")

  function write(data, length)
    local sent = 0
    while sent < length do
      local count = tonumber(C.write(OUTPUT, data + sent, length - sent))
      if count < 0 then
        -- The terminal is gone, or busy.
        if ffi.errno() ~= 4 and ffi.errno() ~= (MAC and 35 or 11) then
          error("terminal write failed", 0)
        end
        C.poll(nil, 0, 2)
      else
        sent = sent + count
      end
    end
  end

  function input(seconds)
    poll_box[0].fd, poll_box[0].events = INPUT, 1
    if C.poll(poll_box, 1, max(0, math.ceil(seconds * 1000))) > 0 then
      local count = tonumber(C.read(INPUT, read_box, 4096))
      if count <= 0 then
        error("terminal input closed", 0)
      end
      return ffi.string(read_box, count)
    end
    return ""
  end

  function pane_size()
    local request = ffi.cast("unsigned long", MAC and 0x40087468 or 0x5413)
    if C.ioctl(OUTPUT, request, size_box) ~= 0 or size_box.columns == 0 then
      return 80, 24, 80 * cell.width, 24 * cell.height, true
    end
    local columns, rows, width, height = size_box.columns, size_box.rows, size_box.width, size_box.height
    if width == 0 or height == 0 then
      -- Not every terminal says.
      return columns, rows, columns * cell.width, rows * cell.height, true
    end
    return columns, rows, width, height
  end

  function raw()
    if C.isatty(INPUT) == 0 or C.isatty(OUTPUT) == 0 then
      error("standard input and output must be terminals", 0)
    end
    -- Change the same terminal we read from, and only after saving its mode.
    local pipe = assert(io.popen("stty -g"))
    local mode = pipe:read("*l")
    pipe:close()
    if not mode or not mode:match("^[%w:=%-]+$") then
      error("could not save terminal mode", 0)
    end
    local function restore()
      return os.execute("stty '" .. mode .. "'") == 0
    end
    if os.execute("stty -icanon -echo -isig min 0 time 0") ~= 0 then
      restore()
      error("could not set terminal mode", 0)
    end
    return restore
  end
end

---@param data string|ffi.cdata*
---@param length? integer How many bytes, if not a string.
local function send(data, length)
  if type(data) == "string" then
    length = #data
    data = ffi.cast("const uint8_t *", data)
  end
  write(data, length)
end

---Whether input has a key or a click in it. The wheel and the terminal's answers don't count.
local function touched(text)
  local click = false
  text = text:gsub(ESC .. "%[<(%d+);%d+;%d+([Mm])", function(button, kind)
    click = click or (kind == "M" and tonumber(button) < 32)
    return ""
  end)
  text = text:gsub(ESC .. "_.-" .. ESC .. "\\", ""):gsub(ESC .. "%[%?[%d;]*c", "")
  return click or text ~= ""
end

---What the terminal answers to a question. It answers the one that goes after it either way, so
---this doesn't wait long for one that it has no answer to.
---@param question string
---@return string answer
local function ask(question)
  send(question .. ESC .. "[c")
  local answer, give_up = "", now() + 2
  while now() < give_up and not answer:find(ESC .. "%[%?[%d;]*c") do
    answer = answer .. input(0.1)
  end
  return answer
end

---Find out how many pixels a cell is, where the pane's size in pixels is only a guess.
local function measure()
  local _, _, _, _, guessed = pane_size()
  if guessed and not cell.asked then
    local height, width = ask(ESC .. "[16t"):match(ESC .. "%[6;(%d+);(%d+)t")
    if tonumber(width) and tonumber(width) > 0 and tonumber(height) > 0 then
      cell.width, cell.height = tonumber(width), tonumber(height)
    end
    -- Once is enough for one that doesn't say.
    cell.asked = not width
  end
end

-- Two characters of base64 for each 12 bits.
local PAIRS = ffi.new("uint8_t[8192]")
do
  local alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  for value = 0, 4095 do
    PAIRS[value * 2] = alphabet:byte(floor(value / 64) + 1)
    PAIRS[value * 2 + 1] = alphabet:byte(value % 64 + 1)
  end
end

-- zlib makes an image a tenth of the size to send. It may be part of this program, or a library:
-- libz most places, and on Windows, which has none of its own, zlib1.dll beside LuaJIT, on the
-- PATH or where Git keeps its own. Without it the images go as they are, which is slow.
local zlib
do
  local places = { "z", "libz.so.1" }
  if WINDOWS then
    local programs = os.getenv("ProgramFiles") or "C:\\Program Files"
    local git = programs .. "\\Git\\"
    places = { "zlib1", "zlib", git .. "mingw64\\bin\\zlib1.dll", git .. "clangarm64\\bin\\zlib1.dll" }
  end
  local found, library = pcall(function()
    return C.zlibVersion and C
  end)
  for _, place in ipairs(places) do
    if not found then
      found, library = pcall(ffi.load, place)
    end
  end
  zlib = found and library or nil
end
local Packer = {}
Packer.__index = Packer

---Turns images into what the terminal takes them as: compressed, in base64, and in pieces.
---@param most integer The most bytes in an image.
function Packer.new(most)
  if OPTIONS.encoder ~= "" then
    local path = OPTIONS.encoder
    assert(
      WINDOWS and path:match("^%a:[\\/]") or not WINDOWS and path:sub(1, 1) == "/",
      "encoder needs an absolute path"
    )
    local lib = ffi.load(path)
    local worker = lib.rex_saver_new_v1()
    assert(worker ~= nil, "could not start the Rust encoder")
    -- Keep the library loaded until the worker has joined, even on an early exit.
    ffi.gc(worker, function(handle)
      lib.rex_saver_free_v1(handle)
    end)
    local edits = pcall(function()
      return lib.rex_saver_edit_v1
    end)
    return setmetatable({ lib = lib, worker = worker, result = ffi.new("const uint8_t *[1]"), edits = edits }, Packer)
  end
  local stream, bound = nil, most + 64
  if zlib then
    stream = ffi.new("hubble_zlib")
    -- A little more searching pays for itself on repeated samples.
    local level = OPTIONS.scale < 1 and 3 or 1
    assert(zlib.deflateInit_(stream, level, zlib.zlibVersion(), ffi.sizeof("hubble_zlib")) == 0, "zlib won't start")
    ffi.gc(stream, function(handle)
      zlib.deflateEnd(handle)
    end)
    bound = tonumber(zlib.deflateBound(stream, most)) + 64
  end
  return setmetatable(
    { stream = stream, most = most, bound = bound, small = ffi.new("uint8_t[?]", bound), edits = stream ~= nil },
    Packer
  )
end

-- Each sheet can have one packed image waiting for its turn. Reuse its buffer.
local function reserve(room, needs)
  if room and room.size >= needs then
    return room
  end
  local size = floor(needs * 1.3)
  return { text = ffi.new("uint8_t[?]", size), size = size }
end

---@param id integer
---@param bytes ffi.cdata*
---@param width integer
---@param height integer
---@param depth integer Bytes to a pixel.
---@param room? { text: ffi.cdata*, size: integer } What an earlier one left, to write over.
---@param row? integer For an edit, the first row to read and overwrite in the image.
---@return { text: ffi.cdata*, size: integer, length: integer } room
function Packer:pack(id, bytes, width, height, depth, room, row)
  local stream, small, length = self.stream, self.small, width * height * depth
  local offset = (row or 0) * width * depth
  assert(offset >= 0 and offset + length <= ffi.sizeof(bytes), "image exceeds its pixel buffer")
  local data = bytes + offset
  if self.worker then
    if row then
      assert(self.lib.rex_saver_edit_v1(self.worker, id, width, height, data, length, row), "encoder is busy")
    else
      assert(self.lib.rex_saver_start_v1(self.worker, id, width, height, data, length), "encoder is busy")
    end
    -- A large image may take more than a frame. Return to the display loop at each deadline.
    repeat
      pause()
      local micros = max(0, min(1e6, (pause_at - now()) * 1e6))
      local n = tonumber(self.lib.rex_saver_wait_v1(self.worker, micros, self.result))
      assert(n >= 0, "Rust encoder stopped")
      if n > 0 then
        room = reserve(room, n)
        ffi.copy(room.text, self.result[0], n)
        room.length = n
        return room
      end
    until false
  end
  assert(length <= self.most, "image exceeds the packer buffer")
  local packed = length
  if stream then
    zlib.deflateReset(stream)
    stream.next_out, stream.avail_out = small, self.bound
    local taken, PIECE = 0, 131072
    while taken < length do
      local count = min(PIECE, length - taken)
      stream.next_in, stream.avail_in = data + taken, count
      taken = taken + count
      local result = zlib.deflate(stream, taken == length and 4 or 0)
      assert(result == (taken == length and 1 or 0), "zlib could not compress an image")
      pause()
    end
    packed = tonumber(stream.total_out)
  else
    ffi.copy(small, data, length)
  end
  small[packed], small[packed + 1] = 0, 0

  local pieces = math.ceil(packed / 3072)
  local needs = pieces * (4096 + 16) + 128
  room = reserve(room, needs)
  local text, at = room.text, 0
  local function put(words)
    ffi.copy(text + at, words, #words)
    at = at + #words
  end
  for piece = 0, pieces - 1 do
    local more = piece < pieces - 1 and 1 or 0
    if piece == 0 then
      local how = stream and "o=z," or ""
      local action = row and ("a=f,r=1,X=1,x=0,y=%d"):format(row) or "a=t"
      put(("%s_G%s,t=d,f=%d,%ss=%d,v=%d,i=%d,q=2,m=%d;"):format(ESC, action, depth * 8, how, width, height, id, more))
    else
      put(ESC .. (row and "_Ga=f,m=" or "_Gm=") .. more .. ",q=2;")
    end
    local first, last = piece * 3072, min(packed, piece * 3072 + 3072)
    for from = first, last - 1, 3 do
      local a, b, c = small[from], small[from + 1], small[from + 2]
      local high, low = (a * 16 + floor(b / 16)) * 2, (b % 16 * 256 + c) * 2
      text[at], text[at + 1], text[at + 2], text[at + 3] = PAIRS[high], PAIRS[high + 1], PAIRS[low], PAIRS[low + 1]
      at = at + 4
    end
    -- What the last piece reads past its end is padding.
    for short = 1, (3 - last % 3) % 3 do
      text[at - short] = 61
    end
    put(ST)
    if piece % 64 == 0 then
      pause()
    end
  end
  room.length = at
  return room
end

-- A multi-chunk Kitty transfer cannot be interrupted to move the visible images.
-- For a large replacement, build an unplaced image with independent row edits.
-- Each one can finish between frames. A single row or the blank base may cost
-- more than the target. Only the encoded edits survive the next drawing.
function Packer:bands(id, bytes, width, height, depth, room, target)
  local edits, row = {}, 0
  local rows = max(1, floor(height * target / room.length))
  while row < height do
    rows = min(rows, height - row)
    self.band = self:pack(id, bytes, width, rows, depth, self.band, row)
    local length = self.band.length
    if length <= target or rows == 1 then
      edits[#edits + 1] = ffi.string(self.band.text, length)
      row = row + rows
    end
    -- Aim a little low. A band through the bright center costs more than its neighbors.
    rows = max(1, min(rows * 2, floor(rows * 0.9 * target / length)))
  end
  ffi.fill(bytes, width * height * depth)
  return self:pack(id, bytes, width, height, depth, room), edits
end

-- The alternate screen, no cursor, and clicks. The pane's edge, which no image covers, goes black.
local ENTER = ESC
  .. "[?1049h"
  .. ESC
  .. "[?25l"
  .. ESC
  .. "[?1000h"
  .. ESC
  .. "[?1006h"
  .. ESC
  .. "]11;#000000"
  .. ST
  .. ESC
  .. "[2J"
local LEAVE = ESC
  .. "_Ga=d,d=A,q=2"
  .. ST
  .. ESC
  .. "]111"
  .. ST
  .. ESC
  .. "[?1006l"
  .. ESC
  .. "[?1000l"
  .. ESC
  .. "[0m"
  .. ESC
  .. "[?25h"
  .. ESC
  .. "[?1049l"

-- The images' numbers. A sheet has two, and the sharp one takes over from the other.
local function sheet_id(sheet, count)
  return sheet.index * 2 + count % 2
end
local function star_id(star)
  return 10 + star.hue * 20 + star.step
end

---@return boolean again Whether to start over, for a pane of another shape.
local function play(frame_edits)
  local columns, rows, width, height = pane_size()
  local shape = width / height
  local field = Field.new(width, height)
  -- The star atlas lives until we restart. A same-shape resize moves the stars but must
  -- not make the crops or the remaining uploads bigger than their original images.
  local star_height = height
  local star_size = star_reach(star_height, STAR_SIZES) * 2 + 1
  local packer = Packer.new(max(ffi.sizeof(field.bytes), star_size * star_size * 4))
  local target = frame_edits and packer.edits and max(32768, floor(UPLOAD_RATE / FPS))
  local shown_at -- When the first sheets were ready.

  -- Where the show has got to, in seconds.
  local function clock()
    return shown_at and now() - shown_at or 0
  end

  local drawer = coroutine.create(function()
    field:prepare()
    field:populate()
    for hue, color in ipairs(STAR_HUES) do
      for step = 1, STAR_SIZES do
        local bytes, size = star_image(star_reach(star_height, step), color[1], color[2], color[3])
        local image = packer:pack(star_id({ hue = hue, step = step }), bytes, size, size, 4)
        send(image.text, image.length)
      end
    end
    for _, sheet in ipairs(field.sheets) do
      sheet.at, sheet.good_for, sheet.takes, sheet.count_drawn = 0, 0, 0, 0
    end
    while true do
      -- The sheet that is needed soonest.
      local sheet
      for _, other in ipairs(field.sheets) do
        if not other.ready and (not sheet or other.at + other.good_for < sheet.at + sheet.good_for) then
          sheet = other
        end
      end
      if sheet then
        -- Drawn for when it is needed, or for when it will be done if that is later.
        local began = clock()
        local at = max(sheet.at + sheet.good_for, shown_at and began + sheet.takes or 0)
        field:draw(sheet, at - sheet.at)
        sheet.at, sheet.count_drawn = at, sheet.count_drawn + 1
        local id = sheet_id(sheet, sheet.count_drawn)
        local wide, tall = sheet.image_width, sheet.image_height
        local depth, edits = sheet.opaque and 3 or 4, nil
        sheet.room = packer:pack(id, field.bytes, wide, tall, depth, sheet.room)
        if target and sheet.shown and sheet.room.length > 2 * target then
          sheet.room, edits = packer:bands(id, field.bytes, wide, tall, depth, sheet.room, target)
        end
        sheet.ready = { at = at, id = id, width = wide, height = tall, pair = sheet.crossed, edits = edits }
        sheet.takes = sheet.takes * 0.7 + (clock() - began) * 0.3
      else
        coroutine.yield("idle")
      end
    end
  end)

  -- Paints in the time that drawing leaves over.
  local painter = coroutine.create(function()
    while true do
      if not shown_at or not field:paint() then
        coroutine.yield("idle")
      end
    end
  end)

  -- One complete transfer at a time. Charge its actual size, including base64 and the Kitty
  -- commands. Time spent blocked in write counts. Never save up credit for a burst after idle.
  local next_upload = 0
  local function preload()
    if UPLOAD_RATE and now() < next_upload then
      return
    end
    local first
    for _, sheet in ipairs(field.sheets) do
      local ready = sheet.ready
      if ready and not ready.sent and (not first or ready.at < first.ready.at) then
        first = sheet
      end
    end
    if first then
      local ready = first.ready
      local text, length = first.room.text, first.room.length
      if ready.part then
        text = ready.edits[ready.part]
        length = #text
      end
      if UPLOAD_RATE then
        next_upload = now() + length / UPLOAD_RATE
      end
      send(text, length)
      if ready.edits and (ready.part or 0) < #ready.edits then
        ready.part = (ready.part or 0) + 1
      else
        ready.sent, ready.edits = true, nil
      end
    end
  end

  -- The terminal remembers a placement. Compare the whole command, including cell offsets.
  -- A new image (even with a recycled id) starts with no remembered placement.
  local function place(out, image, command)
    if image.command ~= command then
      out[#out + 1] = command
      image.command = command
    end
  end

  local function frame(time, seconds)
    local out = {}
    -- Start with a complete field. Thereafter, when pacing, even overdue images have to wait
    -- for preload. The old images keep moving in the meantime.
    local paced = UPLOAD_RATE and field.deep.shown
    -- When a galaxy goes from one sheet to the next, the two change in the same frame.
    local together = true
    if field.pass then
      local behind, ahead = field.near.ready, field.pass.ready
      if behind and behind.pair or ahead and ahead.pair then
        together = behind ~= nil
          and ahead ~= nil
          and behind.pair
          and ahead.pair
          and time >= behind.at
          and time >= ahead.at
          and (not paced or behind.sent and ahead.sent)
      end
    end
    for _, sheet in ipairs(field.sheets) do
      local ready, old = sheet.ready, nil
      if ready and time >= ready.at and (not paced or ready.sent) and (together or not ready.pair) then
        if not ready.sent then
          send(sheet.room.text, sheet.room.length)
        end
        old, sheet.shown, sheet.ready = sheet.shown, ready, nil
      end
      local shown = sheet.shown
      local x, y, across, down = field:window(sheet, shown.at, time, shown.width, shown.height)
      place(
        out,
        shown,
        ("%s[1;1H%s_Ga=p,i=%d,p=1,x=%d,y=%d,w=%d,h=%d,c=%d,r=%d,C=1,z=%d,q=2%s"):format(
          ESC,
          ESC,
          shown.id,
          x,
          y,
          across,
          down,
          columns,
          rows,
          sheet.index,
          ST
        )
      )
      if old then
        out[#out + 1] = ("%s_Ga=d,d=I,i=%d,q=2%s"):format(ESC, old.id, ST)
      end
    end
    local cell_width, cell_height = floor(width / columns), floor(height / rows)
    for index, star in ipairs(field:move_stars(seconds)) do
      local id, reach = star_id(star), star_reach(star_height, star.step)
      local left, top = floor(star.x + 0.5) - reach, floor(star.y + 0.5) - reach
      local cut_x, cut_y, size = max(0, -left), max(0, -top), reach * 2 + 1
      local right, bottom = min(columns * cell_width, left + size), min(rows * cell_height, top + size)
      left, top = max(0, left), max(0, top)
      local visible = right > left and bottom > top
      if star.placed and (star.placed ~= id or not visible) or field.star_ids and field.star_ids[index] ~= id then
        local was = star.placed or field.star_ids[index]
        if was then
          out[#out + 1] = ("%s_Ga=d,d=i,i=%d,p=%d,q=2%s"):format(ESC, was, index, ST)
        end
      end
      star.placed = visible and id or nil
      field.star_ids = field.star_ids or {}
      field.star_ids[index] = star.placed
      if visible then
        place(
          out,
          star,
          ("%s[%d;%dH%s_Ga=p,i=%d,p=%d,x=%d,y=%d,w=%d,h=%d,X=%d,Y=%d,C=1,z=9,q=2%s"):format(
            ESC,
            floor(top / cell_height) + 1,
            floor(left / cell_width) + 1,
            ESC,
            id,
            index,
            cut_x,
            cut_y,
            right - left,
            bottom - top,
            left % cell_width,
            top % cell_height,
            ST
          )
        )
      else
        star.command = nil
      end
    end
    send(ESC .. "[?2026h" .. table.concat(out) .. ESC .. "[?2026l")
    preload()
  end

  -- Delete-all only covers visible placements. A preloaded image can be
  -- entirely offscreen, including when a key arrives between row edits.
  local function discard_pending()
    for _, sheet in ipairs(field.sheets) do
      local ready = sheet.ready
      if ready and (ready.sent or ready.part) then
        send(("%s_Ga=d,d=I,i=%d,q=2%s"):format(ESC, ready.id, ST))
      end
    end
  end

  local started, last = now(), nil
  local next_frame, checked = started, started
  while true do
    local at = now()
    if at >= next_frame then
      if not shown_at then
        local ready = true
        for _, sheet in ipairs(field.sheets) do
          ready = ready and sheet.ready ~= nil
        end
        shown_at = ready and at or nil
      end
      if shown_at then
        frame(at - shown_at, at - (last or at))
        last = at
      end
      -- A frame that is missed is left out.
      next_frame = next_frame + (floor((now() - next_frame) * FPS) + 1) / FPS
    end
    if at - checked > 0.25 then
      checked = at
      local new_columns, new_rows, new_width, new_height = pane_size()
      if new_columns ~= columns or new_rows ~= rows or new_width ~= width or new_height ~= height then
        if math.abs(new_width / new_height / shape - 1) > 0.04 then
          discard_pending()
          send(ESC .. "_Ga=d,d=A,q=2" .. ST .. ESC .. "[2J")
          return true
        end
        -- Near enough the same shape to stretch to.
        columns, rows, width, height = new_columns, new_rows, new_width, new_height
        field.width, field.height = width, height
        for _, sheet in ipairs(field.sheets) do
          if sheet.shown then
            sheet.shown.command = nil
          end
        end
        for _, star in ipairs(field.stars or {}) do
          star.command = nil
        end
      end
    end
    -- A low frame rate must not delay a key or click while the painter is busy.
    pause_at = min(next_frame - 0.001, now() + 1 / 60)
    local idle = true
    for _, work in ipairs({ drawer, painter }) do
      if now() < pause_at then
        local ok, said = coroutine.resume(work)
        if not ok then
          discard_pending()
          error(said, 0)
        end
        idle = said == "idle"
      end
    end
    local typed = input(idle and min(0.25, next_frame - now()) or 0)
    if typed ~= "" and now() - started > GRACE_SECONDS and touched(typed) then
      discard_pending()
      return false
    end
  end
end

---Whether the terminal has the graphics protocol.
local function has_graphics()
  return ask(ESC .. "_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA" .. ST):find("_Gi=31;OK", 1, true) ~= nil
end

-- Some terminals omit the frame number from an edit reply. Wait for the
-- upload's answer separately so its OK can't be mistaken for an edit.
local function has_frame_edits()
  local stored = ask(ESC .. "_Ga=t,i=1,s=1,v=1,f=32;AAAAAA==" .. ST)
  local answer = ""
  if stored:find("_Gi=1;OK" .. ST, 1, true) then
    answer = ask(ESC .. "_Ga=f,i=1,r=1,X=1,s=1,v=1,f=32;AAAA/w==" .. ST)
  end
  send(ESC .. "_Ga=d,d=I,i=1,q=2" .. ST)
  return answer:find("_Gi=1,r=1;OK" .. ST, 1, true) or answer:find("_Gi=1;OK" .. ST, 1, true)
end

local function main()
  math.randomseed(OPTIONS.seed ~= 0 and OPTIONS.seed or os.time() + floor(now() * 1000) % 1000)
  local named, mistake = pcall(chosen)
  if not named then
    io.stderr:write("hubble-hd: ", tostring(mistake), "\n")
    os.exit(1)
  end
  local restore, entered
  local ok, err = pcall(function()
    restore = raw()
    if OPTIONS.trust <= 0 and not has_graphics() then
      error(
        "This terminal doesn't say that it can show images, which this needs. If it can, trust=1 goes ahead "
          .. "without asking. savers/hubble.lua draws the same thing in characters, for screensaver.rex.",
        0
      )
    end
    entered = true
    send(ENTER)
    local edits = UPLOAD_RATE and OPTIONS.trust == 0 and has_frame_edits()
    repeat
      measure()
    until not play(edits)
  end)
  if entered then
    local left, reason = pcall(send, LEAVE)
    if ok then
      ok, err = left, reason
    end
  end
  if restore and restore() == false then
    ok, err = false, "could not restore terminal mode"
  end
  if not ok then
    io.stderr:write("hubble-hd: ", tostring(err), "\n")
    os.exit(1)
  end
  if not zlib and OPTIONS.encoder == "" then
    io.stderr:write("hubble-hd: There was no zlib to make the images small with, so they were slow to send.\n")
  end
end

if ... == "library" then
  return {
    Field = Field,
    Packer = Packer,
    star_image = star_image,
    star_reach = star_reach,
    STAR_HUES = STAR_HUES,
    painters = {
      spiral = spiral,
      edge_on = edge_on,
      irregular = irregular,
      elliptical = elliptical,
      sombrero = sombrero,
      cluster = cluster,
      lenticular = lenticular,
      giant = giant,
      ring = ring_galaxy,
      dwarf = dwarf,
      pair = interacting,
      stripped = stripped,
    },
    KINDS = KINDS,
    LATTICE = LATTICE,
    CURVE = CURVE,
    UNIT = UNIT,
    now = now,
    flight_clock = flight_clock,
  }
end
main()
