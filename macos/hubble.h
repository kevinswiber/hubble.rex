// The renderer's C interface. rust/terminal/src/bin/hubble-hd/macos.rs
// implements it. Call every function from one thread at a time.
#pragma once
#include <stdint.h>

typedef struct Hubble Hubble;

/// Start a flight on a CAMetalLayer, which the renderer retains. `options`
/// are hubble-hd's field settings, such as "seed=101 speed=0.8". Never NULL.
/// If it couldn't start, hubble_draw returns -1 and hubble_note says why.
Hubble *hubble_open(void *layer, uint32_t width, uint32_t height, const char *options);

/// The GPU's name, or why the renderer stopped. Valid until the next call.
const char *hubble_note(const Hubble *hubble);

/// The size of the layer in pixels.
void hubble_resize(Hubble *hubble, uint32_t width, uint32_t height);

/// Show the flight at `elapsed` seconds. 1 if a frame went to the screen, 0 if
/// the layer had no room for one, -1 if the renderer has stopped for good.
int32_t hubble_draw(Hubble *hubble, double elapsed);

void hubble_close(Hubble *hubble);
