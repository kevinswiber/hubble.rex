# Does Hubble keep drawing without a viewer?

**Yes, once the flight is running.** With no Rex app connected, Hubble HD v0.1.0 sent 898 complete images in 15 seconds. Hubble alone averaged 31% of one core. A 30 Hz cap halved the image count but only reduced Hubble’s CPU use to 25%. No viewer was needed to acknowledge the images.

**The default launcher already avoids some of this work.** In [screensaver.rex at d73eedd](https://github.com/kevinswiber/screensaver.rex/tree/d73eedda740996ecf801ae0325d74ab48ae3381f/lua/screensaver), `Pane.sessions` selects attached sessions when the idle timer fires. It skips lost connections and deduplicates sessions. With no attached app it returned an empty list in our test. The explicit `sessions = "all"` option bypasses that filter.

After launch, `watch.lua` checks idle time and tracks block creation and closure. It does not repeat the attachment check for each local saver. We deliberately opened the layer through `Pane.show` to isolate what a running saver costs. This does **not** tell us how often real sessions keep their layer after a disconnect.

## What the host spent

Apple M4 Max, macOS 27.2.1, Rex Server 1.1.0-snapshot.3773 (API 69), 23 December 2026. CPU percentages are shares of one core. The idle server with a sleeping shell command used 0.33% over three seconds. [Raw results](data/unseen.csv)

| Target | Rex layout | Hubble CPU | Rex server CPU | Combined |
| --- | --- | ---: | ---: | ---: |
| 60 Hz | Active tab, normal layer | 23.40% | 9.46% | 32.86% |
| 60 Hz | Minimized layer | 25.40% | 8.97% | 34.37% |
| 60 Hz | Inactive tab, normal layer | 28.88% | 6.72% | 35.60% |
| 30 Hz | Active tab, normal layer | 21.42% | 7.97% | 29.39% |
| 30 Hz | Minimized layer | 22.65% | 7.22% | 29.87% |
| 30 Hz | Inactive tab, normal layer | 20.68% | 5.48% | 26.16% |

Each row covers about four seconds. The scene advanced between rows, so differences between rows cannot establish a cost caused by minimization. The important result is that work continued in every state. The [earlier 45-second flights](rex-server-profile.md) also found substantial work without a viewer.

Whole-flight counters include startup and the gaps between samples. At 60 Hz Hubble handed Rex 908 MB through shared memory, versus 454 MB at 30 Hz. These are local bytes. We did not measure network traffic, app CPU, watts or battery life. Both flights met their target cadence with zero resizes, no worker misses and maximum writes under 4 ms. There was no obvious backpressure signal. Adaptation was off.

## Observe a pane

From another terminal, use the [read-only probe](../tests/rex_viewers.lua) with the saver’s session and block IDs.

```fish
rex --autostart=false do -s SESSION_ID -b BLOCK_ID tests/rex_viewers.lua layout=1 watch=1 --for 60s
```

The probe combines events for 200 ms. In a separate private test with a sleeping command it reported normal → minimized → normal → inactive in order. It does not take ownership or request a size. Keep it out of timing runs. See [the other fields](rendering-decisions.md#inspect-one-shared-pane).

- `apps=0 lost=0` means the snapshot found no attached app. Other consumers such as a CLI stream may still exist. A lost connection can recover.
- `tab=inactive` means the pane’s Rex window differs from the active window in that session. `layer=minimized` means Rex tells viewers to skip drawing that layer while its blocks keep running.
- `tab=active layer=normal` is compatible with a covered or minimized **OS window**. The client and session schemas we checked do not establish OS visibility or actual presentation. Missing layout information is reported as `?`. Never treat a missing response as proof of absence.

## What to try next

1. **Measure the real transition first.** Observe a disposable auto-started saver with two apps. Disconnect one, then the other. Check whether the block survives, how long lost records linger and whether the watcher gets the events. Repeat with a brief reconnect, switching tabs and minimizing the OS window. If Rex already removes the block, skip redundant cleanup.
2. **Start with a narrow policy in screensaver.rex.** Track only idle launches owned by this watcher. On membership changes, schedule a fresh check after a short grace period (try 10 seconds). Recheck the exact session and block, counting every attached app across platforms. Cancel on reconnect, uncertainty, wake or replacement. Leave manual savers and explicit all-session use alone. Avoid per-frame queries.
3. **Protect the return path.** Closing a saver can reveal the underlying shell on reconnect. The current policy arms only once per idle period, and an exit can wake other sessions. Test those cases before shipping. Prefer a cooperative pause that holds the last image and still accepts dismissal if preserving the overlay is required. Resume on a fresh camera clock without replaying missed frames. Keep Rex membership outside the standalone renderer.
4. **Require a measurable win.** After the grace period expect no new uploads and host CPU close to the idle baseline. Verify that a remaining viewer sees uninterrupted motion, a returning viewer sees no backlog, and resize and dismissal still work. Keep power policy separate.

## Repeat the measurement

Run a private Rex server on a fresh Unix socket with an empty config, temporary state and restore disabled. Check the server PID and verify zero app clients before and after each sample. Create a session with a sleeping command. Confirm the attached-session filter returns no sessions, then call `Pane.show` explicitly with full bounds and a command that sets the PTY to 108 × 31 cells and 2916 × 1705 pixels before executing the pinned Mac binary.

Use `scene=field seed=3 fps=60 seconds=15 --stats`, then repeat at 30 Hz. Keep defaults for CPU painting, scale 0.375, detail 2 and automatic transfer. Confirm `format=shm` and zero resizes. Starting about 650 ms after launch, difference cumulative process CPU seconds from `ps -o time=` over four wall seconds per state. Minimize with `session.set_layer_state`, restore with focus, then create a second active window. Verify each state with `session.view`. Collect final counters from stderr. One run per rate is enough to detect continued work, not to set a default.
