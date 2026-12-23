# What happens when the original saver pauses near eleven seconds?

When the original LuaJIT field gets close to the first galaxy, it sends a series of large, already compressed images through the terminal. **Five replacements stand out.** The first four arrive roughly a fifth of a second apart. There is a longer wait for the fifth. We see that pattern in the terminal data, [Rex server activity](rex-server-profile.md) and [gaps in two Mac window recordings](rex-engines.md#a-recurring-pause-near-eleven-seconds).

The original [scheduling code](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L2789-L2805) limits the lifetime of the close-up layer to 0.2 seconds while a nearby galaxy sharpens. That layer is named `pass`. The saver draws a replacement, compresses it and tries to [send it early](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L3369-L3406), immediately after a frame. It still needs to place the next crop on time. At 60 Hz the whole interval is 16.67 ms.

## The sender kept moving

**Every large replacement lined up with a long gap in the Mac window, even as the saver kept sending placements on time.** In a separate 15-second run we timed both sides at once. From second 11 up to 13, none of the 120 intervals between completed placement writes exceeded 20 ms. The longest was 19.365 ms. Six of the 118 intervals between observed window changes lasted more than two 60 Hz periods.

| Upload start, s | PTY bytes | Write, ms | Placement gap, ms | Window gap started after, ms | Window gap, ms | Placements completed during gap |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 11.097180 | 3,275,645 | 11.399 | 16.702 | 12.093 | 41.754 | 3 |
| 11.297175 | 3,396,646 | 11.923 | 16.659 | 12.337 | 33.771 | 2 |
| 11.498829 | 3,520,388 | 12.605 | 15.230 | 10.486 | 42.599 | 3 |
| 11.698605 | 3,604,985 | 12.603 | 15.235 | 10.501 | 41.767 | 3 |
| 12.965270 | 2,843,596 | 9.816 | 16.187 | 10.434 | 33.462 | 2 |

For each early `pass` upload in the two seconds, measure from the completion of the preceding placement to the completion of the next one. Pair the upload with a window gap over 33⅓ ms if their **starts** differ by at most one 60 Hz period. All five matched. The fifth column measures from the start of the write to the last change before the gap. Only the third and fourth writes were still in progress when the corresponding gap started.

There were exceptions in both directions. A sixth gap of 33.907 ms at 12.358 s had no match. Of 16 other early uploads of at least 1 MB from second 1 to 15, only one at 10.882 s matched a long gap. The three longest gaps in the table each contained a reading with zero changes. The other two had no intermediate reading. We can't tell how the compositor or the display handled those intervals.

The evidence points to a delay after the sender handed off the bytes. It doesn't separate Rex's handling of a large image, client rendering and the window observer. It also doesn't show a universal size limit. A controller that sees only the sender's clock could miss the problem entirely.

A later [profile of the Mac app](rex-app-profile.md#why-lower-average-cpu-can-still-mean-a-pause) found a series of short decoding bursts. Five 50 ms intervals contained 66 of the 77 zlib samples in seconds 11–13. They occurred around the same five points in the flight. We took the profile separately, so we still can't assign a particular window gap to a decoder call.

### How we paired the clocks

The [other six flights](rex-complete.md) used unmodified programs. We took a disposable copy of the original script for this additional run. We recorded the start and end of the [placement and early upload](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L3372-L3382) and the [upload of a layer already due](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L3312-L3316) around each call to `send`. We held the timings in memory until exit. We excluded this instrumented copy from the CPU, startup and memory comparison.

The [1,096 writes](data/lua-writes.csv) include 875 placements. The [1,054 window readings](data/lua-observed.csv) include 869 changes of at least 20 green values. On this Mac the sender and launcher used `CLOCK_MONOTONIC_RAW`. The window observer converted ScreenCaptureKit display timestamps to this clock using the Mach timebase and an offset measured at startup. All times in both files are in microseconds from process launch. Using one or 40 changed values instead of 20 left the six long gaps in seconds 11–13 unchanged.

## The choice of terminal reader matters

With a simulated terminal the interval to the next placement grew to 23–28 ms at every one of the five uploads. With a private Rex server and no viewer, it stayed within a fraction of a millisecond of one frame. The table pairs the five transfers by sequence in **separate runs** at the same seed and dimensions. Times are in milliseconds.

| Replacement | PTY bytes, MB | PTY read span | PTY placement gap | Write to Rex | Placement gap at Rex sender |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 3.28 | 24.81 | 24.85 | 9.59 | 16.64 |
| 2 | 3.40 | 25.65 | 25.70 | 10.70 | 16.43 |
| 3 | 3.52 | 27.13 | 27.17 | 10.67 | 16.42 |
| 4 | 3.60 | 27.50 | 27.57 | 11.05 | 16.78 |
| 5 | 2.84 | 23.16 | 23.29 | 7.74 | 16.84 |

- [Simulated terminal readings](data/lua-placements.csv) use the original script at `135144e` with `seed=3` and a 108 × 31 terminal at 2916 × 1705. The reader timestamped each PTY read and reconstructed Kitty commands after the run. It found 813 synchronized placements in 14 seconds. Of 118 intervals starting from 11 up to 13 seconds, only the five in the table exceeded 20 ms. The other 113 lasted at most 18.854 ms. `place_us` times the end of a placement. `since_us` is the gap **before** that row. `upload` names the next transfer, identified from the paired [image IDs](https://github.com/kevinswiber/hubble.rex/blob/135144e/hubble-hd.lua#L3227-L3232). For the table, subtract the first read timestamp of that transfer from its last and use the following row's placement gap.
- [Private Rex writes](data/lua-unattached.csv) use a diagnostic copy of that script with the same geometry and seed. We timed `send` with the script's monotonic clock. We collected timings in memory and printed them after restoring the terminal. `frame` writes place the crops. `early` writes send the next layer ahead of time. `due` writes deliver a missing layer before placing it. The five large `pass` writes were all early. None of the 120 intervals starting from 11 up to 13 seconds exceeded 17.781 ms. The server had no app connected in this test.
- [Server samples with the Mac app](data/lua-rex-bins.csv) come from the original, unmodified LuaJIT command in the separate Xcode recording. Count running samples in successive half-open 50 ms bins from launch. In seconds 11–13, bins starting at 11.05, 11.30, 11.50, 11.70 and 12.95 seconds had 20–27 samples each. The other 35 bins had at most eight. Of the 121 samples in those five bins, 49 ended in `read` and 52 in native Rex code outside the symbolized Go range. None of the 191 samples in the two-second span included the zlib compressor.

A PTY read can straddle the end of one command and the start of the next. A completed write only tells us that the operating system took the bytes. These separate trials have different startup times and readers. Don't subtract their timestamps to estimate viewer latency.
