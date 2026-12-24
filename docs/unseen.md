# Does Hubble keep drawing without a viewer?

**Yes, once the flight is running.** With no Rex app connected, Hubble HD v0.1.0 sent 898 complete images in 15 seconds. Hubble alone averaged 31% of one core. A 30 Hz cap halved the image count but only reduced Hubble’s CPU use to 25%. No viewer was needed to acknowledge the images.

**The default launcher already avoids some of this work.** In [screensaver.rex at d73eedd](https://github.com/kevinswiber/screensaver.rex/tree/d73eedda740996ecf801ae0325d74ab48ae3381f/lua/screensaver), `Pane.sessions` selects attached sessions when the idle timer fires. It skips lost connections and deduplicates sessions. With no attached app it returned an empty list in our test. The explicit `sessions = "all"` option bypasses that filter.

After launch, `watch.lua` checks idle time and tracks block creation and closure. It does not repeat the attachment check for each local saver. We deliberately opened the layer through `Pane.show` to isolate what a running saver costs. The [Windows test](#two-apps-on-one-windows-flight) below follows an actual idle launch through a disconnect.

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

## Two apps on one Windows flight

On 23 December 2026 the Windows idle watcher logged a Hubble start in one session. We checked the running executable against the [stable ARM64 pin](../native/aarch64-pc-windows-msvc.txt). Rex Server 1.1.0-snapshot.3773 reported the Mac and Windows apps attached to that session. Only Windows requested a size. This measures session membership, not two screens presenting images.

We disconnected just the Mac app's saved Windows host, then reconnected it. The same Hubble process accumulated 0.984 CPU seconds over 3.558 seconds with Windows alone. The same saver block stayed at 98 × 27 cells. The Mac returned with a **new client ID**. No sample caught a lost record for that explicit host disconnect.

We repeated the Mac disconnect, closed the Windows viewer, reopened Windows and then reconnected the Mac. The same saver block and process survived the entire cycle. We verified the process start time and both restored app connections, then confirmed the temporary Windows launch task was gone.

| Connected apps | Windows records | Size requests | Observation |
| --- | --- | --- | --- |
| Mac and Windows | connected | 1 | Both attached to one session |
| Windows | connected | 1 | Mac disconnected |
| None | lost | 1 | **2.031 CPU seconds over 12.793 seconds**, or **15.9% of one core** |
| Windows | lost + connected | 2 | New Windows client ID |
| Mac and Windows | lost + connected | 2 | Both apps back on the original session |
| Mac and Windows | connected | 1 | Old Windows record and request gone |

The old Windows record was still present 58.984 seconds after we first saw `lost` and absent at 63.066 seconds. Treat that as a sampling bound for this run. Waiting for an empty list would have missed the entire unattended interval. The CPU figure covers 21 consecutive samples with no connected app. We did not measure frame count, visible playback, power or the effect of abrupt network loss in this VM.

Use a fresh list of apps attached to the session when deciding whether to pause. Tracking the launch-time IDs would miss a returning Mac. Counting size requests would have missed the Mac even before it left. [Samples](data/viewer-cycle.csv) use elapsed time and cumulative Hubble CPU since the first observation in each phase. The guest queried app membership and the exact block's terminal size in succession, so a transition can fall between those reads.

## Observe a pane

From another terminal, use the [read-only probe](../tests/rex_viewers.lua) with the saver’s session and block IDs.

```fish
rex --autostart=false do -s SESSION_ID -b BLOCK_ID tests/rex_viewers.lua layout=1 watch=1 --for 60s
```

The probe combines events for 200 ms. In a separate private test with a sleeping command it reported normal → minimized → normal → inactive in order. It does not take ownership or request a size. Keep it out of timing runs. See [the other fields](rendering-decisions.md#inspect-one-shared-pane).

- `apps=0 lost=0` means the snapshot found no attached app. Other consumers such as a CLI stream may still exist. A lost connection can recover.
- `tab=inactive` means the pane’s Rex window differs from the active window in that session. `layer=minimized` means Rex tells viewers to skip drawing that layer while its blocks keep running.
- `tab=active layer=normal` is compatible with a covered or minimized **OS window**. The client and session schemas we checked do not establish OS visibility or actual presentation. Missing layout information is reported as `?`. Never treat a missing response as proof of absence.

## Original experiment plan

1. **Test the watcher in observation mode.** Replay the two sequences above. Count connected apps per session, ignore explicit `lost` records and defer action on unknown states. Expect no pause for the Mac-only disconnect, one pause decision after ten seconds with neither app connected and one resume when Windows returns. Check event delivery against periodic snapshots, including a reconnect before the grace period ends. Test network loss and OS minimization separately.
2. **Start with a narrow policy in screensaver.rex.** Track only idle launches owned by this watcher. On membership changes, schedule a fresh check after a short grace period (try 10 seconds). Recheck the exact session and block, counting every attached app across platforms. Cancel on reconnect, uncertainty, wake or replacement. Leave manual savers and explicit all-session use alone. Avoid per-frame queries.
3. **Protect the return path.** Closing a saver can reveal the underlying shell on reconnect. The current policy arms only once per idle period, and an exit can wake other sessions. Test those cases before shipping. Prefer a cooperative pause that holds the last image and still accepts dismissal if preserving the overlay is required. Resume on a fresh camera clock without replaying missed frames. Keep Rex membership outside the standalone renderer.
4. **Require a measurable win.** After the grace period expect no new uploads and host CPU close to the idle baseline. Verify that a remaining viewer sees uninterrupted motion, a returning viewer sees no backlog, and resize and dismissal still work. Keep power policy separate.

## Repeat the initial measurement

Run a private Rex server on a fresh Unix socket with an empty config, temporary state and restore disabled. Check the server PID and verify zero app clients before and after each sample. Create a session with a sleeping command. Confirm the attached-session filter returns no sessions, then call `Pane.show` explicitly with full bounds and a command that sets the PTY to 108 × 31 cells and 2916 × 1705 pixels before executing the pinned Mac binary.

Use `scene=field seed=3 fps=60 seconds=15 --stats`, then repeat at 30 Hz. Keep defaults for CPU painting, scale 0.375, detail 2 and automatic transfer. Confirm `format=shm` and zero resizes. Starting about 650 ms after launch, difference cumulative process CPU seconds from `ps -o time=` over four wall seconds per state. Minimize with `session.set_layer_state`, restore with focus, then create a second active window. Verify each state with `session.view`. Collect final counters from stderr. One run per rate is enough to detect continued work, not to set a default.

## Cooperative pause experiment

On 23 December 2026, the candidate Rust renderer and the companion screensaver.rex watcher ran on two private Rex servers (snapshot.3773). We supplied a fixed idle time and simulated one attached app, then a lost connection, then a connected app. The watcher started a real command saver, checked the real block, signalled the renderer, and left the same block open until key dismissal. Production configurations and v0.1.0 binaries were unchanged.

| Host | Phase | Wall seconds | Hubble CPU | Server CPU | Watcher CPU |
| --- | --- | ---: | ---: | ---: | ---: |
| Apple Silicon Mac | Active | 5.005 | 11.39% | 7.79% | 0.00% |
| | Paused | 5.004 | 0.00% | 0.00% | 0.00% |
| | Resumed | 5.002 | 26.99% | 9.00% | 0.00% |
| Windows 11 ARM64 VM | Active | 5.013 | 9.66% | 5.30% | 0.00% |
| | Paused | 5.021 | 0.00% | 0.00% | 0.00% |
| | Resumed | 5.004 | 21.23% | 4.68% | 0.00% |

CPU is cumulative process time differenced over each sample, as a percentage of one core. The Mac used `ps -o time=` and the VM used `TotalProcessorTime`. Relative to the first active window, **19.18 and 14.96 percentage points** of combined Hubble and server CPU fell below measurement resolution. The pause still has timers and file checks. We did not measure energy, graphical clients or end-to-end reconnect latency. The field gets busier as the camera travels, so the higher resumed figures do not isolate a cost of resuming.

Both machines used the CPU release build, the private server’s default pane and `trust=1 scene=field format=png8 seed=3 fps=60 seconds=55`. We measured after startup, waited for the ten-second grace period and signal creation, sampled after 600–650 ms, restored membership, then sampled again after signal removal and the same settling delay. Each phase ran once. These small panes and inline transfers differ from the earlier Mac shared-memory runs.

### How to use it

The candidate screensaver.rex watcher defaults to `pause_unseen = true` for cooperative commands with `sessions = "attached"`. The candidate Hubble adapter marks its Rust command with `pause_file = true`. Set `pause_unseen = false` to disable pausing, or `observe_viewers = true` for logs only. The released v0.1.0 executable ignores the signal. Use the plugin's normal Rust command registration. Only new local idle launches participate. The observer-only option logs decisions without sending signals.

A launcher can set `SCREENSAVER_PAUSE_FILE` to a unique absolute path per launch. While requesting a pause, refresh an empty regular file there every three seconds. Remove it to resume. Hubble checks at most five times per second, between ticks, after presenting an image. Missing, invalid or eight-second-old files mean play. A paint already submitted can finish. The terminal keeps its last placement and accepts input. Paused time is excluded from animation and tick scheduling. The `seconds` limit and wall-time sender statistics still include it.

After building the release binary, run `python3 tests/pause.py` on a POSIX host to check silent output while paused, camera continuity on return, dismissal during a second hold and terminal restoration. A separate Rust test checks lease expiry.

## Real connections with the default enabled

On 23 December 2026 we ran the candidate watcher and Rust Hubble together in temporary sessions on the live Mac and Windows ARM64 Rex servers. We forced the idle threshold for the test session only and used a distinct layer label. The apps, membership changes, command registration, file signals and renderer were real. We omitted `pause_unseen` from the test configuration. Both flights used the filtered field at 30 Hz, PNG8, scale 0.25, seed 3. The installed plugins stayed unchanged.

| Host | Connected apps | Hubble CPU before last exit | Paused | After first return |
| --- | --- | ---: | ---: | ---: |
| Windows VM | 2 → 1 → 0 → 1 → 2 | 6.23% | 0.39% | 7.28% |
| Mac | 1 → 0 → 1 | 2.00% | 0.00% | 18.20% |

The Windows app kept the flight running after the Mac disconnected. With both gone we saw a pause file, then saw it disappear when Windows rejoined. Both apps reattached, with Hubble at 5.43% CPU. The first two-app sample read 0.00% without a pause file. The guest watcher log did not stream over SSH, so we used direct checks of membership, file state and process time. On the Mac the watcher logged zero apps and requested a pause ten seconds later. It released the pause in the same logged second as the reconnect.

Each flight kept its original process and block and accepted a dismissal key after reconnect. Windows samples lasted 2, 4 and 3 seconds. Mac samples lasted 4, 5 and 4 seconds. These are short process CPU samples as a share of one core, with a changing scene and potentially different pane sizes. Use them to verify the lifecycle. They cannot establish a typical savings percentage, visible playback quality or time to the first displayed frame.

### Quick return and resize

In a second Mac flight on 23 December 2026, we closed and reopened the actual viewer twice. The watcher counted zero apps both times. The first return after 2.49 seconds cancelled the timer. The pause file stayed absent past the original deadline. On the second disconnect the watcher requested a pause after ten seconds. We resized only the temporary floating layer to 55% width and 62% height while it was held. The same viewer application reattached after 13.14 seconds away.

The same process and block went from 108 × 30 cells (2916 × 1650 pane pixels) to 58 × 18 (1566 × 990). The sender trace recorded 66 new uploads at the smaller pane size before key dismissal. The last old-size pose was 27.766666 s and the first new-size pose was 27.800000 s, one 30 Hz step apart. That is animation time. The trace does not measure how quickly the client displayed the new image. The automated terminal test now resizes during a pause and verifies fresh uploads after return.
