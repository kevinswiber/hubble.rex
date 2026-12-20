-- An endless zoom into a deep field, after the Hubble Space Telescope's pictures of one. Every
-- speck is a galaxy. The ones near the middle grow until the view passes through them, and there
-- are always more behind.
--
-- It draws eight pixels to a cell, two wide and four tall, in the two colors that fit the cell
-- best, so it needs a terminal with the octant characters of Unicode 16, as Rex has.

local FPS = 20
-- How long everything takes to double in size.
local DOUBLING_SECONDS = 3.2
-- The whole field turns slowly, this many degrees a second.
local ROLL = 0.8
-- A galaxy that the view passes through comes along every time the field has grown this much.
local HERO_GROWTH = 5.5
-- How many specks there are for each thousand pixels, and how many larger galaxies there are for
-- each speck.
local SPECKS, MIDDLING = 8.5, 0.045
-- Stars of our own galaxy, with the four spikes that Hubble's mirror mount gives them.
local STARS = 3

local floor, sqrt, sin, cos, exp, log = math.floor, math.sqrt, math.sin, math.cos, math.exp, math.log
local random, max, min, pi = math.random, math.max, math.min, math.pi

-- Glyphs. Bit 0 is a cell's top left pixel, bit 1 the one beside it, and so on down.

-- The shapes that had characters of their own before the octants, which skip them.
local OLDER = {
  [0] = " ",
  [3] = "\240\159\174\130",
  [5] = "▘",
  [10] = "▝",
  [15] = "▀",
  [63] = "\240\159\174\133",
  [80] = "▖",
  [85] = "▌",
  [90] = "▞",
  [95] = "▛",
  [160] = "▗",
  [165] = "▚",
  [170] = "▐",
  [175] = "▜",
  [192] = "▂",
  [240] = "▄",
  [245] = "▙",
  [250] = "▟",
  [252] = "▆",
  [255] = "█",
}
-- Newer than most fonts. Their opposites are octants, so those are drawn with the colors swapped.
local RARE = { [1] = true, [2] = true, [20] = true, [40] = true, [64] = true, [128] = true }
local GLYPHS = {}
do
  local code = 0x1CD00
  for bits = 0, 255 do
    if OLDER[bits] then
      GLYPHS[bits] = OLDER[bits]
    elseif not RARE[bits] then
      GLYPHS[bits] = string.char(240, 128 + floor(code / 4096) % 64, 128 + floor(code / 64) % 64, 128 + code % 64)
      code = code + 1
    end
  end
end

-- The brightness of a color channel, from light that can be any amount.
local LEVELS, FULL = {}, 96
for index = 0, 400 do
  local light = index / FULL
  local shade = 255 * (1 - exp(-1.5 * light)) / (1 - exp(-1.5 * 1.6))
  LEVELS[index] = min(255, floor(shade / 6 + 0.5) * 6)
end

-- Pictures of galaxies, from above. Each is a square of light in three colors, with smaller copies
-- of itself for when it is far off.

---@param size integer
---@param paint fun(u: number, v: number, r: number): number, number, number
local function picture(size, paint)
  local red, green, blue = {}, {}, {}
  local index = 0
  for j = 0, size - 1 do
    local v = (j + 0.5) * 2 / size - 1
    for i = 0, size - 1 do
      local u = (i + 0.5) * 2 / size - 1
      local r = sqrt(u * u + v * v)
      index = index + 1
      if r < 1 then
        red[index], green[index], blue[index] = paint(u, v, r)
      else
        red[index], green[index], blue[index] = 0, 0, 0
      end
    end
  end
  local top = { size = size, red = red, green = green, blue = blue }
  local level = top
  while level.size > 4 do
    local half = level.size / 2
    local smaller = { size = half, red = {}, green = {}, blue = {}, larger = level }
    for _, channel in ipairs({ "red", "green", "blue" }) do
      local from, to = level[channel], smaller[channel]
      for j = 0, half - 1 do
        for i = 0, half - 1 do
          local at = 2 * j * level.size + 2 * i + 1
          to[j * half + i + 1] = (from[at] + from[at + 1] + from[at + level.size] + from[at + level.size + 1]) / 4
        end
      end
    end
    level = smaller
  end
  -- The smallest first.
  return level
end

-- From 1 in the middle to 0 at the edge, holding out until near it.
local function fade(r)
  local left = min(1, (1 - r) * 2.6)
  return left * left * (3 - 2 * left)
end

---@param arms integer
---@param winding number How tightly the arms wind.
---@param bar number How long the bar through the middle is, or 0 for none.
---@param rough number How ragged the arms are.
local function spiral(size, arms, winding, bar, rough)
  -- Clusters of young stars, and the pink clouds they are born in, strung along the arms.
  local knots = {}
  for _ = 1, 46 do
    local r = 0.2 + 0.68 * sqrt(random())
    local angle = (winding * log(r) + 2 * pi * random(arms) + (random() - 0.5) * 0.9) / arms
    knots[#knots + 1] = {
      u = r * cos(angle),
      v = r * sin(angle),
      wide = 1 / (0.012 + 0.022 * random()) ^ 2,
      bright = 0.35 + 0.75 * random(),
      pink = random() < 0.35,
    }
  end
  local rows = {}
  for _, knot in ipairs(knots) do
    for row = floor((knot.v + 1) * 8) - 1, floor((knot.v + 1) * 8) + 1 do
      rows[row] = rows[row] or {}
      rows[row][#rows[row] + 1] = knot
    end
  end
  local wave_a, wave_b = random() * 6, random() * 6
  return picture(size, function(u, v, r)
    local angle = math.atan2 and math.atan2(v, u) or math.atan(v, u)
    local phase = arms * angle - winding * log(r + 0.02)
    phase = phase + rough * (sin(5 * u + wave_a + 3 * v) + sin(7 * v - 4 * u + wave_b))
    local crest = 0.5 + 0.5 * cos(phase)
    local arm = crest * crest * (1.3 - 0.3 * crest)
    -- Dust lies along the inner edge of each arm.
    local dust = 0.5 + 0.5 * cos(phase + 1.15)
    dust = 1 - 0.55 * dust * dust * dust * dust * min(1, r * 6)
    local disk = exp(-2.3 * r) * fade(r)
    local grain = 0.72 + 0.56 * random()
    local young = disk * arm * 1.75 * grain * min(1, r * 5)
    local old = disk * 0.36 * dust
    local core = 1.5 * exp(-(r / 0.085) ^ 1.1) + 0.5 * exp(-(r / 0.2) ^ 1.6)
    if bar > 0 then
      core = core + 0.8 * exp(-(v / 0.06) ^ 2 - (u / bar) ^ 4)
    end
    young = young * dust
    local red = core * 1.05 + old * 1.0 + young * 0.62
    local green = core * 0.84 + old * 0.78 + young * 0.76
    local blue = core * 0.55 + old * 0.58 + young * 1.12
    for _, knot in ipairs(rows[floor((v + 1) * 8)] or {}) do
      local du, dv = u - knot.u, v - knot.v
      local near = (du * du + dv * dv) * knot.wide
      if near < 5 then
        local light = knot.bright * exp(-near) * (1.2 - r)
        red = red + light * (knot.pink and 1.0 or 0.6)
        green = green + light * (knot.pink and 0.42 or 0.8)
        blue = blue + light * (knot.pink and 0.62 or 1.15)
      end
    end
    return red, green, blue
  end)
end

-- A smooth ball of old stars.
local function elliptical(size)
  return picture(size, function(_, _, r)
    local light = (1.5 / (1 + (r / 0.13) ^ 1.8)) * fade(r)
    return light, light * 0.84, light * 0.6
  end)
end

-- A disk seen from its edge, with a dark lane of dust along it.
local function edge_on(size)
  return picture(size, function(u, v, r)
    local across = v / 0.075
    local disk = exp(-across * across) * exp(-2.0 * u * u) * 1.1
    local bulge = 1.2 * exp(-((u / 0.2) ^ 2 + (v / 0.15) ^ 2))
    local lane = 1 - 0.8 * exp(-((v - 0.012) / 0.022) ^ 2) * min(1, (1 - r) * 3)
    local warm, cool = (disk * 0.6 + bulge) * lane * fade(r), disk * 0.5 * lane * fade(r)
    return warm + cool * 0.6, warm * 0.82 + cool * 0.75, warm * 0.56 + cool * 1.1
  end)
end

-- A small ragged one, blue with new stars.
local function irregular(size)
  local blobs = {}
  for index = 1, 9 do
    local angle, r = random() * 2 * pi, random() * 0.5
    blobs[index] = { r * cos(angle), 0.6 * r * sin(angle), 1 / (0.08 + 0.2 * random()) ^ 2, 0.3 + 0.5 * random() }
  end
  return picture(size, function(u, v, r)
    local light = 0
    for _, blob in ipairs(blobs) do
      local du, dv = u - blob[1], v - blob[2]
      light = light + blob[4] * exp(-(du * du + dv * dv) * blob[3])
    end
    light = light * fade(r) * (0.7 + 0.6 * random())
    return light * 0.66, light * 0.78, light * 1.1
  end)
end

-- What colors a galaxy's light. The farther, the redder, and dust reddens some too.
local WHITE, GOLD, ORANGE, RED, BLUE =
  { 1, 1, 1 }, { 1.1, 0.95, 0.75 }, { 1.2, 0.8, 0.5 }, { 1.25, 0.55, 0.36 }, { 0.75, 0.95, 1.3 }
local TINTS = { WHITE, WHITE, WHITE, GOLD, GOLD, ORANGE, ORANGE, RED, BLUE, BLUE }

---@param state table
---@param distance number From the middle, in pixels.
---@param radius number
---@param kind "speck"|"middling"|"hero"
local function add(state, distance, radius, kind)
  local pictures = state.pictures
  local galaxy = {
    kind = kind,
    angle = random() * 2 * pi,
    distance = distance,
    radius = radius,
    tint = TINTS[random(#TINTS)],
    -- How it lies: which way it leans, how far, and how it has turned.
    lean = random() * pi,
    flat = 0.28 + 0.72 * sqrt(random()),
    turn = random() * 2 * pi,
    spin = (random(2) * 2 - 3) * (0.05 + 0.05 * random()),
    bright = 0.75 + 0.5 * random(),
    age = 0,
  }
  local roll = random()
  if kind == "hero" then
    state.last_hero = state.last_hero % #pictures.spirals + 1
    galaxy.picture = pictures.spirals[state.last_hero]
    galaxy.flat = 0.5 + 0.5 * random()
    galaxy.tint = random() < 0.3 and GOLD or WHITE
    galaxy.bright = 1.1
  elseif roll < 0.5 then
    galaxy.picture = pictures.spirals[random(#pictures.spirals)]
  elseif roll < 0.76 then
    galaxy.picture, galaxy.flat = pictures.elliptical, 0.6 + 0.4 * random()
  elseif roll < 0.88 then
    galaxy.picture, galaxy.flat, galaxy.spin = pictures.edge_on, 1, 0
  else
    galaxy.picture, galaxy.tint = pictures.irregular, random() < 0.7 and WHITE or BLUE
  end
  state.galaxies[#state.galaxies + 1] = galaxy
  return galaxy
end

-- A radius for a new speck. Most are tiny.
local function speck_radius()
  return min(3.2, 0.32 / (random() + 0.02) ^ 0.55)
end

---@param state table
---@param screen ScreensaverScreen
local function fill(state, screen)
  local width, height = screen.columns * 2, screen.rows * 4
  state.width, state.height = width, height
  state.reach = sqrt(width * width + height * height) / 2
  state.red, state.green, state.blue, state.from, state.to = {}, {}, {}, {}, {}
  for index = 1, width * height do
    state.red[index], state.green[index], state.blue[index] = 0, 0, 0
  end
  for y = 0, height - 1 do
    state.from[y], state.to[y] = width, -1
  end
  -- In order and with nothing left out, which keeps them quick to write to.
  for index = 1, screen.columns * screen.rows do
    screen.glyphs[index], screen.colors[index], screen.behinds[index] = " ", 0, 0
  end
  state.galaxies, state.stars = {}, {}
  -- As if it had been going for a while.
  state.specks = floor(SPECKS * width * height / 1000)
  for _ = 1, state.specks do
    add(state, state.reach * sqrt(random()), speck_radius(), "speck").age = 9
  end
  for _ = 1, floor(state.specks * MIDDLING * 3) do
    local grown = exp(random() * 3)
    local distance = 1.5 * exp(random() * log(state.reach / 2)) * grown
    if distance < state.reach then
      add(state, distance, (0.5 + random()) * grown, "middling").age = 9
    end
  end
  local radius = height * 0.3
  while radius > 0.6 do
    add(state, radius * (0.3 + 0.3 * random()), radius, "hero").age = 9
    radius = radius / HERO_GROWTH
  end
  state.next_hero = log(radius * HERO_GROWTH / 0.6)
  for index = 1, STARS do
    state.stars[index] = {
      angle = random() * 2 * pi,
      distance = state.reach * (0.25 + 0.7 * random()),
      age = 9,
      size = 0.6 + 0.6 * random(),
    }
  end
end

---Add a galaxy's light to the pixels it covers.
---@param state table
---@param galaxy table
---@param x number Its middle, in pixels from the left edge.
---@param y number
---@param bright number
local function shine(state, galaxy, x, y, bright)
  local width, height, radius = state.width, state.height, galaxy.radius
  local all_red, all_green, all_blue = state.red, state.green, state.blue
  local from, to = state.from, state.to
  local tint = galaxy.tint
  local tint_red, tint_green, tint_blue = tint[1] * bright, tint[2] * bright, tint[3] * bright
  if radius < 0.9 then
    -- Too small to have a shape.
    local px, py = floor(x), floor(y)
    if px >= 0 and px < width and py >= 0 and py < height then
      local index = py * width + px + 1
      local light = 0.62 * (0.25 + radius * radius)
      all_red[index] = all_red[index] + light * tint_red
      all_green[index] = all_green[index] + light * tint_green * 0.92
      all_blue[index] = all_blue[index] + light * tint_blue * 0.85
      if px < from[py] then
        from[py] = px
      end
      if px > to[py] then
        to[py] = px
      end
    end
    return
  end
  local level = galaxy.picture
  while level.larger and level.size < radius * 1.5 do
    level = level.larger
  end
  local size, red, green, blue = level.size, level.red, level.green, level.blue
  local half = size / 2
  -- From a pixel's place to the picture's: lean, stretch what the tilt flattened, and turn.
  local lean_cos, lean_sin = cos(galaxy.lean), sin(galaxy.lean)
  local turn_cos, turn_sin = cos(galaxy.turn), sin(galaxy.turn)
  local long, short = 1 / radius, 1 / (radius * galaxy.flat)
  local ax, ay = lean_cos * long, lean_sin * long
  local bx, by = -lean_sin * short, lean_cos * short
  local ux, uy = ax * turn_cos - bx * turn_sin, ay * turn_cos - by * turn_sin
  local vx, vy = ax * turn_sin + bx * turn_cos, ay * turn_sin + by * turn_cos
  -- Each row crosses the ellipse where a quadratic says.
  local qa = ux * ux + vx * vx
  local tall = sqrt(qa) * radius * radius * galaxy.flat
  local step_u, step_v = ux * half, vx * half
  for py = max(0, floor(y - tall)), min(height - 1, floor(y + tall)) do
    local dy = py + 0.5 - y
    local qb, qc = (ux * uy + vx * vy) * dy, (uy * uy + vy * vy) * dy * dy - 0.97
    local under = qb * qb - qa * qc
    if under > 0 then
      under = sqrt(under)
      local first = max(0, floor(x + (-qb - under) / qa + 0.5))
      local last = min(width - 1, floor(x + (-qb + under) / qa - 0.5))
      if first <= last then
        if first < from[py] then
          from[py] = first
        end
        if last > to[py] then
          to[py] = last
        end
        local dx = first + 0.5 - x
        local u, v = (ux * dx + uy * dy + 1) * half, (vx * dx + vy * dy + 1) * half
        for index = py * width + first + 1, py * width + last + 1 do
          local at = floor(v) * size + floor(u) + 1
          all_red[index] = all_red[index] + red[at] * tint_red
          all_green[index] = all_green[index] + green[at] * tint_green
          all_blue[index] = all_blue[index] + blue[at] * tint_blue
          u, v = u + step_u, v + step_v
        end
      end
    end
  end
end

local function light(state, px, py, amount)
  if px >= 0 and px < state.width and py >= 0 and py < state.height then
    local index = py * state.width + px + 1
    state.red[index] = state.red[index] + amount * 0.95
    state.green[index] = state.green[index] + amount
    state.blue[index] = state.blue[index] + amount * 1.15
    if px < state.from[py] then
      state.from[py] = px
    end
    if px > state.to[py] then
      state.to[py] = px
    end
  end
end

---A star close by: a point with four spikes.
local function spike(state, star, x, y, bright)
  local px, py = floor(x), floor(y)
  light(state, px, py, 1.8 * bright)
  local reach = floor(state.height * 0.085 * star.size + 0.5)
  for step = 1, reach do
    local left = 1 - step / (reach + 1)
    local amount = bright * 0.95 * left * left
    light(state, px - step, py, amount)
    light(state, px + step, py, amount)
    light(state, px, py - step, amount)
    light(state, px, py + step, amount)
  end
  for dy = -1, 1, 2 do
    light(state, px - 1, py + dy, 0.35 * bright)
    light(state, px + 1, py + dy, 0.35 * bright)
  end
end

---Turn the light into cells, and the light off.
---@param state table
---@param screen ScreensaverScreen
local function develop(state, screen)
  local width, columns = state.width, screen.columns
  local red, green, blue, from, to = state.red, state.green, state.blue, state.from, state.to
  local glyphs, colors, behinds = screen.glyphs, screen.colors, screen.behinds
  local shades, at = {}, {}
  for row = 0, screen.rows - 1 do
    local first, last = width, -1
    for y = row * 4, row * 4 + 3 do
      first, last = min(first, from[y]), max(last, to[y])
      from[y], to[y] = width, -1
    end
    local first_column, last_column = floor(first / 2), floor(last / 2)
    local cell = row * columns
    for column = 0, columns - 1 do
      cell = cell + 1
      local lit = false
      if column >= first_column and column <= last_column then
        local index = row * 4 * width + column * 2 + 1
        at[1], at[2] = index, index + 1
        at[3], at[4] = index + width, index + width + 1
        at[5], at[6] = index + 2 * width, index + 2 * width + 1
        at[7], at[8] = index + 3 * width, index + 3 * width + 1
        local low, high = 1000, 0
        for bit = 1, 8 do
          index = at[bit]
          local shade = red[index] + green[index] * 1.6 + blue[index] * 0.6
          shades[bit] = shade
          if shade < low then
            low = shade
          end
          if shade > high then
            high = shade
          end
        end
        if high > 0.07 then
          lit = true
          -- The pixels brighter than halfway take one color, and the rest the other.
          local middle = (low + high) / 2
          local bits, value, count = 0, 1, 0
          local r1, g1, b1, r2, g2, b2 = 0, 0, 0, 0, 0, 0
          for bit = 1, 8 do
            index = at[bit]
            if shades[bit] >= middle then
              bits, count = bits + value, count + 1
              r1, g1, b1 = r1 + red[index], g1 + green[index], b1 + blue[index]
            else
              r2, g2, b2 = r2 + red[index], g2 + green[index], b2 + blue[index]
            end
            value = value * 2
            red[index], green[index], blue[index] = 0, 0, 0
          end
          local scale = FULL / count
          local over = LEVELS[min(400, floor(r1 * scale))] * 65536
            + LEVELS[min(400, floor(g1 * scale))] * 256
            + LEVELS[min(400, floor(b1 * scale))]
          local under = 0
          if count < 8 then
            scale = FULL / (8 - count)
            under = LEVELS[min(400, floor(r2 * scale))] * 65536
              + LEVELS[min(400, floor(g2 * scale))] * 256
              + LEVELS[min(400, floor(b2 * scale))]
          end
          if RARE[bits] then
            bits, over, under = 255 - bits, under, over
          end
          glyphs[cell], colors[cell], behinds[cell] = GLYPHS[bits], over, under > 0 and under or nil
        elseif high > 0 then
          for bit = 1, 8 do
            index = at[bit]
            red[index], green[index], blue[index] = 0, 0, 0
          end
        end
      end
      if not lit then
        glyphs[cell], colors[cell], behinds[cell] = nil, nil, nil
      end
    end
  end
end

return {
  title = "Hubble deep field",
  fps = FPS,
  -- Every cell is set every frame.
  retained = true,
  background = 0x000000,

  start = function()
    return {
      last_hero = 0,
      pictures = {
        spirals = {
          spiral(128, 2, 7.5, 0, 0.16),
          spiral(128, 2, 6, 0.2, 0.2),
          spiral(128, 3, 9, 0, 0.38),
          spiral(128, 4, 10, 0.12, 0.3),
        },
        elliptical = elliptical(32),
        edge_on = edge_on(64),
        irregular = irregular(32),
      },
    }
  end,

  frame = function(screen, state)
    if screen.resized then
      fill(state, screen)
    end
    local growth = 2 ^ (1 / (DOUBLING_SECONDS * FPS))
    local doublings = log(growth)
    local roll = ROLL * pi / 180 / FPS
    local middle_x, middle_y, height, reach = state.width / 2, state.height / 2, state.height, state.reach

    -- New ones, faint at first. As many as the growth carries off the edges.
    local wanted = state.specks * 2 * doublings + (state.owed or 0)
    for _ = 1, floor(wanted) do
      add(state, reach * sqrt(random()), speck_radius(), "speck")
      if random() < MIDDLING then
        -- Near enough to the middle to grow before it leaves.
        add(state, 1.5 * exp(random() * log(reach / 3)), 0.5 + 0.7 * random(), "middling")
      end
    end
    state.owed = wanted % 1
    state.next_hero = state.next_hero + doublings
    if state.next_hero >= log(HERO_GROWTH) then
      state.next_hero = state.next_hero - log(HERO_GROWTH)
      add(state, 0.6 * (0.3 + 0.35 * random()), 0.6, "hero")
    end

    local galaxies, kept = state.galaxies, 0
    for index = 1, #galaxies do
      local galaxy = galaxies[index]
      galaxy.distance, galaxy.radius = galaxy.distance * growth, galaxy.radius * growth
      galaxy.angle, galaxy.lean = galaxy.angle + roll, galaxy.lean + roll
      galaxy.turn = galaxy.turn + galaxy.spin / FPS
      galaxy.age = galaxy.age + 1 / FPS
      local radius = galaxy.radius
      -- The view passes through the largest, which thin out to nothing.
      local near = (radius / height - 0.55) / 1.1
      if galaxy.distance - radius < reach and near < 1 then
        kept = kept + 1
        galaxies[kept] = galaxy
        local bright = galaxy.bright * min(1, galaxy.age / 2.5)
        if near > 0 then
          bright = bright * (1 - near) ^ 2
        end
        shine(
          state,
          galaxy,
          middle_x + galaxy.distance * cos(galaxy.angle),
          middle_y + galaxy.distance * sin(galaxy.angle),
          bright
        )
      end
    end
    for index = #galaxies, kept + 1, -1 do
      galaxies[index] = nil
    end

    -- The stars are far nearer than any galaxy, but they drift off with the rest.
    for index, star in ipairs(state.stars) do
      star.distance, star.angle, star.age = star.distance * growth ^ 0.7, star.angle + roll, star.age + 1 / FPS
      if star.distance > reach * 1.1 then
        star = {
          angle = random() * 2 * pi,
          distance = reach * (0.12 + 0.6 * random()),
          age = 0,
          size = 0.6 + 0.6 * random(),
        }
        state.stars[index] = star
      end
      spike(
        state,
        star,
        middle_x + star.distance * cos(star.angle),
        middle_y + star.distance * sin(star.angle),
        min(1, star.age / 3)
      )
    end
    develop(state, screen)
  end,
}
