# Hubble rendering plan

Make the Rust flight as smooth as the preferred Filtered preview, then find out how cheaply we can sustain it in Rex. Keep the Rust renderer useful to other Kitty graphics programs. Rex owns launch and session policy. The standalone program owns its clock, input and pixels.

The [decision log](rendering-decisions.md) holds the evidence, including unsuccessful ideas. The [flight guide](rust-flight.md) covers building, running and checking the prototype. Update this plan as each decision changes.

## 1. Establish the visual reference · complete

Use **Filtered, PNG, scale 0.375, 60 Hz** as the local quality target. Keep the 24-second seed 3 flight, normal speed, a 2560 × 1440 pane and the same camera path for comparisons. Follow a star during the slow zoom, watch for jumps at sky replacement and check the rotating dust lanes at closest approach. Include a slower camera when testing motion.

The [first comparison](rendering-decisions.md#what-the-extra-cpu-buys) found a clear preference for this motion. It used about a quarter of a core more than Dense on the test Mac. Dense remains the lower-cost control and the binary's default. The installed Lua savers stay separate.

## 2. Profile the whole path · measured on Mac

The [Rex profile](rex-profile.md) found the largest CPU difference in the server. The foreground measurement also confirmed more regular window changes with Filtered 60. The [measurements](rex-measurements.csv) include an unattached server control.

Compare the reference with Filtered 30 at the same scale and Dense 60 at half scale. Hold the pane, seed, speed, scene and upload budget fixed. Include the full pass and report seconds 10–19 separately.

- Measure the Rust process, a local Rex server and the graphical Rex app separately. Record idle cost, version, pane size, client visibility and how each measurement was taken. An unattached server is a useful control.
- Separate paint and encode CPU from time spent awaiting writes. Check whether the viewer actually receives fresh poses. Record display timing only where it can be observed.
- Report CPU in fractions of a core, peak memory, bytes per second, first frame, late updates and dismissal time. Measure link traffic separately when a remote connection is available.

**Decision.** Identify which component accounts for the extra work. Start there. If a component cannot be measured, preserve the results for the others and document the missing observation.

## 3. Reduce the cost of Filtered · measured with the Mac app

[Shared RGB](rex-profile.md#send-pixels-through-local-shared-memory) preserved the sampled pixels. On the unattached single-spiral control it reduced combined saver and server CPU from 102% to 57% of a core. [Waiting briefly for a late paint](rex-profile.md#a-late-paint-can-still-make-the-tick) recovered four poses in one flight. On the [attached Mac fly-through](rex-profile.md#same-pane-both-orders), shared RGB saved **17% across all three processes** at similar observed cadence. Prefer it for local Filtered runs where the server can open the shared images. Keep PNG for comparison and measure remote viewing separately.

[`format=auto`](rust-flight.md#choose-a-transfer-at-startup) opts into that preference without changing the binary defaults. It checks the transfer at startup. An upload cap keeps the pixels inline. This is independent of the update-rate controller.

Keep the reference motion and image quality fixed. Use the profile to choose a change, compare identical poses and verify decoded pixels. Check the whole flight again with the same controls. Count completed frames and fresh poses so skipped work cannot masquerade as a saving. If the terminal dominates, investigate transfer and decode costs before tuning the painter.

**Decision.** Keep changes that reduce measured cost without worsening motion, detail, wake or resize behavior. Record the conditions that would justify revisiting rejected changes.

## 4. Exercise a representative Hubble flight · both orders measured

[`scene=pass`](rust-flight.md#fly-through-a-group-of-galaxies) brings in companions, dust, gas and nearby stars. [Motion and pixel checks](rendering-decisions.md#what-changes-on-a-fly-through) and [an isolated pass](rex-profile.md#through-the-disk) passed. The real plugin launched the command in an isolated floating pane and returned to the parent on dismissal. The Mac comparison ran PNG, shared RGB, shared RGB and PNG in one pane with matched warm-ups. PNG used almost the same CPU first and last. The [window timings](rex-window-measurements.csv) include the slow approach and overlap at 15–18.79 seconds.

The [second Mac comparison](rex-profile.md#original-luajit-and-rust-in-the-mac-app) ran the original LuaJIT saver first and last around two Rust passes. Rust cut mean peak saver memory from 391 to 17 MiB. Total CPU rose from 97.1% to 106.5% of a core. This gives us a local target of **9.4 percentage points** to recover while keeping the preferred motion. The scenes differ, so compare changes to the Rust flight against the same Rust flight.

Bring multiple galaxies, a fly-through, dust and gas into an opt-in Rust scene in small steps. Keep the single spiral as a stable benchmark. Compare against the Lua flight at the same key moments, including approach, passage and exit. Recheck the cost of the overlap between layers before porting more galaxy types.

**Decision.** Verify that the optimization holds on a busy scene, the flight still feels continuous and the binary runs through the existing screensaver command without LuaJIT or FFI.

## 5. Adapt to sustained pressure · opt-in prototype tested

[`adaptive=1`](rust-flight.md#adapt-to-a-slow-machine-or-reader) can halve the Filtered update rate under load. It [slowed and recovered](rendering-decisions.md#when-should-the-rate-change) under simulated backpressure. Replaying all twelve recorded Filtered traces produced zero switches. Sampling, rendering mode and camera speed stay fixed. Host power policy remains a separate proposal.

Keep explicit settings and offer adaptation as an option. Measure consecutive missed deadlines, encoding work and blocked writes separately. Try modest changes in sampling or update frequency while preserving fractional motion and elapsed camera time. Keep a byte budget for slow connections. Evaluate Dense only when retaining images is worth the visible change.

Recover more slowly than we reduce quality. Test overload, recovery, resize and dismissal on a controlled clock. Treat battery or energy-saver policy as an independent cap and measure actual energy use before claiming savings. Leave room for a [Rex block](rendering.md#keeping-the-renderer-portable) to supply settings later.

**Decision.** Check transitions for visible jumps, repeated switching and stale frames. Choose a general default only after testing the representative flight with a graphical client.

## Next comparison

1. **Test fewer pixels at 60 Hz.** Compare Filtered at 0.375 and 0.333 with the same Rust pass, shared RGB, seed 3, speed, pane and fixed cadence. In this pane the [sampling grid](../rust/terminal/src/bin/hubble-hd/camera.rs) predicts 674 × 394 instead of 759 × 444, about 21% fewer pixels per frame. CPU savings remain unmeasured. Check distant stars and dust at matched poses first. If detail holds up, compare all three processes and window gaps with equal warm-ups in both orders. Keep 0.375 as the reference.
2. **Check presentation timing.** The four PNG and shared RGB runs produced four sender gaps over 25 ms and 241 window gaps over 25 ms. Look for long intervals followed by short ones. For the original LuaJIT flight, inspect seconds 11–13 where both runs had several gaps over 33⅓ ms. Separate the terminal's presentation timing from the observer's sampling if client timestamps become available. A sender-only measurement cannot establish the cause.
3. **Exercise an adaptive transition separately.** Use the same fly-through and compare fixed and adaptive settings under a repeatable slowdown and recovery. Check the displayed changes, time to recover, skipped ticks, wake and resize. Keep the camera speed and Filtered sampling fixed. Only reduce cadence for sustained pressure.
4. **Measure a remote viewer.** Compare actual link bytes, client CPU and displayed motion with a paced inline control. Check what the server forwards. Access to a shared memory object only establishes that the saver and terminal reader share a namespace.
