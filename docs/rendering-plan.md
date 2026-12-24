# Hubble rendering plan

Make the Rust flight as smooth as the preferred Filtered preview, then find out how cheaply we can sustain it in Rex. Keep the Rust renderer useful to other Kitty graphics programs. Rex owns launch and session policy. The standalone program owns its clock, input and pixels.

The [field guide](rust-field.md) covers the screensaver and the [flight guide](rust-flight.md) covers controlled comparisons. The [decision log](rendering-decisions.md) holds the evidence, including unsuccessful ideas. Update this plan as each decision changes.

**Shipped in [v0.3.0](native-release.md#stable-v030-verification).** The [optional battery cap](install.md#optional-battery-cap) limits the host to 30 Hz on battery and restores the configured rate on AC. Lower rates stay in effect. All four published packages passed the installer checks. Both ARM64 hosts upgraded through Clutch and started fresh flights after one minute of idle time.

**Shipped in [v0.2.0](native-release.md#stable-v020-verification).** Hubble HD now pauses an idle flight ten seconds after the last Rex app disconnects from its session. The first returning viewer resumes the same flight. A hidden app may still count as attached. See [setup and opt-out](install.md#when-the-last-viewer-leaves).

Use the Rust field through [Clutch](managed-install.md) or [native ZIPs](install.md) for Mac and Windows on ARM64 and x64. Both ARM64 hosts passed [visible playback on v0.1.0](native-release.md#stable-v010-verification) and the v0.2.0 upgrade, idle and reconnect checks. The [original script](luajit.md) remains available. Running the binary without arguments still selects the Dense study.

[Next milestone](#next-milestone) tracks proposed work. The numbered experiments below record the decisions at the time. Keep immediate placement and [explicit remote settings](remote-viewing.md) until the [revisit conditions](#67-playback-decision-and-revisit-triggers) change.

For a repeatable Mac run use `scene=field seed=3 --stats`. This selects Filtered, automatic transfer, 0.375 scale, 60 Hz, detail 2 and no adaptation. Keep `scene=pass mode=filtered format=auto scale=0.375 fps=60 seed=3` as the control for the [Mac measurements](rex-traffic.md) and [iPad observation](rex-profile.md#a-remote-ipad-and-a-local-viewer).

**On a Mac**, keep 0.375 for fine stars. Try [`format=shm-zlib`](rex-transfers.md) to lower server CPU at the same quality if Hubble has room to do the compression. Try [scale 0.333](rex-profile.md#does-a-smaller-frame-help-in-the-full-field) for less CPU at 60 Hz or [detail 0](rex-profile.md#does-lower-detail-help-in-the-mac-app) for less memory. We measured each change separately.

**On a Windows host**, start with [`scene=field trust=1 fps=30` in Rex](windows.md). Windows cannot probe for graphics. Only use `trust=1` in a compatible terminal. Viewing a Mac pane from Windows still uses the Mac executable.

**On this iPhone**, use `fps=30 scale=0.25 format=png8 palette=gradient`. This combines the [sharper size in the phone comparison](rendering-decisions.md#which-scale-should-we-use-on-the-phone) with the [smoother glow in a separate live test](tablet-resolution.md#what-did-the-viewer-see). Use 0.21875 if the connection struggles.

**On this iPad**, use `fps=30 scale=0.2925 format=png8 palette=standard crowd=0.5` for detail. The [first check looked smooth](tablet-resolution.md#what-did-the-viewer-see), but the [next pair showed brief jitter at both sizes](tablet-resolution.md#did-a-larger-picture-cause-the-jitter). Keep the [longer smooth reference at 0.21875](tablet-focus.md#the-ipad-run) as the lighter option.

For both mobile choices keep placement immediate, adaptation off and no upload cap. Keep [SSH and built-in Tailscale](rex-traffic.md#does-ssh-change-the-path) measurements separate.

## 1. Establish the visual reference · complete

Use **Filtered, PNG, scale 0.375, 60 Hz** as the local quality target. Keep the 24-second seed 3 flight, normal speed, a 2560 × 1440 pane and the same camera path for comparisons. Follow a star during the slow zoom, watch for jumps at sky replacement and check the rotating dust lanes at closest approach. Include a slower camera when testing motion.

The [first comparison](rendering-decisions.md#what-the-extra-cpu-buys) found a clear preference for this motion. It used about a quarter of a core more than Dense on the test Mac. Dense remains the lower-cost control and the binary's default. The installed Lua savers stay separate.

## 2. Profile the whole path · measured on Mac

The [Rex profile](rex-profile.md) found the largest CPU difference in the server. The foreground measurement also confirmed more regular window changes with Filtered 60. The [measurements](data/rex-measurements.csv) include an unattached server control.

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

[`scene=pass`](rust-flight.md#fly-through-a-group-of-galaxies) brings in companions, dust, gas and nearby stars. [Motion and pixel checks](rendering-decisions.md#what-changes-on-a-fly-through) and [an isolated pass](rex-profile.md#through-the-disk) passed. The real plugin launched the command in an isolated floating pane and returned to the parent on dismissal. The Mac comparison ran PNG, shared RGB, shared RGB and PNG in one pane with matched warm-ups. PNG used almost the same CPU first and last. The [window timings](data/rex-window-measurements.csv) include the slow approach and overlap at 15–18.79 seconds.

The [second Mac comparison](rex-profile.md#original-luajit-and-rust-in-the-mac-app) ran the original LuaJIT saver first and last around two Rust passes. Rust cut mean peak saver memory from 391 to 17 MiB. Total CPU rose from 97.1% to 106.5% of a core. This gives us a local target of **9.4 percentage points** to recover while keeping the preferred motion. The scenes differ, so compare changes to the Rust flight against the same Rust flight.

Keep the single spiral and the fixed pass to isolate changes in projection and transfer. The 9.4-point difference belongs to the fixed pass. Establish a new baseline for the complete field.

**Decision.** Verify that the optimization holds on a busy scene, the flight still feels continuous and the binary runs through the existing screensaver command without LuaJIT or FFI.

## 5. Adapt to sustained pressure · opt-in prototype tested

[`adaptive=1`](rust-flight.md#adapt-to-a-slow-machine-or-reader) can halve the Filtered update rate under load. It [slowed and recovered](rendering-decisions.md#when-should-the-rate-change) under simulated backpressure. Replaying all twelve recorded Filtered traces produced zero switches. Sampling, rendering mode and camera speed stay fixed. Host power policy remains a separate proposal.

Keep explicit settings and offer adaptation as an option. Measure consecutive missed deadlines, encoding work and blocked writes separately. Try modest changes in sampling or update frequency while preserving fractional motion and elapsed camera time. Keep a byte budget for slow connections. Evaluate Dense only when retaining images is worth the visible change.

Recover more slowly than we reduce quality. Test overload, recovery, resize and dismissal on a controlled clock. Treat battery or energy-saver policy as an independent cap and measure actual energy use before claiming savings. Leave room for a [Rex block](rendering.md#keeping-the-renderer-portable) to supply settings later.

**Decision.** Check transitions for visible jumps, repeated switching and stale frames. Choose a general default only after testing the representative flight with a graphical client.

## 6. Separate image, camera and delivery jitter · renderer checked

| Question | Evidence | Decision |
| --- | --- | --- |
| Can fewer pixels close the CPU gap? | [Both scales in one Mac pane](rex-profile.md#fewer-pixels-at-60-hz) at 60 Hz saved 8.0 points of one core with the cached sky, short of 9.4. [Fine detail changed](rendering-decisions.md#how-much-detail-survives-at-0333). | Keep 0.375 for quality. Offer 0.333 for 21.2% fewer local RGB bytes per frame. Avoid a mid-flight scale switch. |
| Why do many stars jump together? | The [old sky replacement](rendering-decisions.md#why-the-sky-jumped-every-358-seconds) caused a step over three times normal every 3.58 seconds. The direct sky brought it back to a normal step. | Project and filter the stars at every Filtered pose. Keep the retained modes intact. |
| Why can movement accelerate at startup? | The first camera step included about 100 ms of painter setup. The [scheduled camera](rendering-decisions.md#which-clock-should-drive-the-camera) took 5,827 single-tick steps in [four isolated flights](rex-profile.md#checking-the-new-camera-clock). | Anchor at the first completed image. Skip expired ticks under load. Keep measuring real delivery separately with [saved traces](rex-profile.md#collect-another-trace). |
| Are pauses followed by jumps? | In the [earlier transfer comparison](rex-profile.md#what-happens-during-a-long-gap), 111 of 241 window gaps above 25 ms were followed by one below 12.5 ms. | Track pairs of intervals and unchanged samples alongside average update rate. Obtain client timestamps before assigning a cause. |
| How much motion does recovery cost? | A [slow-reader comparison](rendering-decisions.md#when-should-the-rate-change) halved uploads during seconds 2–6, even after the reader recovered. Camera speed stayed within 0.2% of real time. | Keep cadence changes opt-in. Test an actual viewer before shortening the recovery window. |
| Can the direct sky cost less? | [Skipping zero contributions](rendering-decisions.md#which-star-samples-can-we-skip) reduced mean painting CPU by 5.9% for the 0.375 pass. All compared RGB bytes matched. | Keep the tighter bounds. Leave out [two slower layer changes](rendering-decisions.md#two-shortcuts-we-left-out). Reuse the fixed camera profile for new ideas. |

## 7. Port the complete field first · verified in an isolated Rex server

The fixed pass reuses two spiral textures and one gas curtain. Hubble continually paints new galaxies, steers through them and replenishes several depths of the field. Texture preparation, memory, the work per pose and even the number of compressed bytes can change. A timing improvement on the repeating flight could miss the cost that matters in the saver.

1. `scene=field` paints the seven spiral styles and ten other kinds, including interacting pairs. The [same selectors](galaxies.md) work in both versions. The Rust populations and textures differ from LuaJIT's.
2. The field follows a continuous course through groups, companions, foreground stars, dust, gas and supernovae. The [preview and portrait schedule](rendering-decisions.md#keep-a-new-galaxy-from-popping-into-view) limits memory and keeps expensive texture work away from input handling.
3. The [Lua launcher](rust-field.md#in-rex) can run a specified Rust binary directly. A [real plugin launch](rust-field.md#check-the-launcher-separately) on a private server passed the resize, dismissal and focus checks without a graphical client.
4. At the [same sender rate](rust-field.md#what-the-port-costs) the full field used 10.68 percentage points more of one core and 104 MiB more peak memory than the pass in the test terminal. [Reusing distant galaxy traits](rendering-decisions.md#reuse-the-description-of-the-sky) saved about 5% of layer CPU at the same camera times with matching pixels.
5. [Holding fewer textures in advance and lighting dust a row at a time](rendering-decisions.md#how-long-do-we-need-the-textures) reduced peak memory at detail 2 from 109.69 to 94.00 MiB in the offline test. All 540 frame checksums matched across the three detail levels. Check the effect on peak memory with a viewer next.
6. The first [iPhone field run](rex-profile.md#an-iphone-viewing-the-full-field) showed frequent pauses, flashes and catch-up despite 59.97 sender updates/s. At 30 Hz and 0.25 scale the viewer saw a few short stalls. The log showed 14 requests to connect to the same block in 107 seconds around the first run and no similar burst around the second. [Compare new images with completed placements](rust-flight.md#read-the-exit-summary) and measure the remote connection separately.

**Decision.** Use the full field for performance decisions. Keep detail 2 for quality and try 0 to reduce memory. Keep the texture level fixed while the camera moves.

## 8. Keep the phone stream continuous · phone reference chosen

1. Use Filtered at 30 Hz and 0.25 as the phone reference. [Smaller images](rex-profile.md#smaller-images-at-the-same-rate) at 0.1875 saved another 37.6% in a local PNG test with the same number of updates. The [third phone run](rex-profile.md#did-01875-help-the-phone) still had short stalls. Keep the local default.
2. The [traffic diagnostic](rex-traffic.md#one-minute-on-an-iphone) measured 100.85 Mbit/s with shared RGB and 29.38 Mbit/s with the first PNG8 palette. The viewer reported smoother motion and coarser shading in bright galaxies. Hubble CPU rose from 17.98% to 37.24% of a core. Neither one-minute log window showed a repeat stream request in the separate host check.
3. [Preparing a new size before the next tick](rex-profile.md#can-we-avoid-a-held-pose-on-resize) avoided a held pose in two simulated shared RGB height changes. In the first PNG8 phone run both late fresh frames spanned resizes. We extended early repaint to inline transfers and verified it in a simulated terminal. It cannot fix a stalled reader.
4. [Revising the fixed palette](rex-traffic.md#keeping-color-in-bright-galaxies) cut RMS error 46% in highlights and 20% overall on the five views outside the fit. Their total upload size increased 0.13%.
5. The [iPhone follow-up](rex-profile.md#iphone-follow-up-with-png8) had a few small stutters in 106.7 seconds. Hubble placed 3,200 new images in 3,200 batches. Two intervals exceeded 50 ms and neither spanned a resize. The report could not associate the longest write with the longest gap. [Three new counters](rex-profile.md#reading-the-gap-timings) now measure work on the closing tick, its upload and the next interval.

**Decision.** Keep the [phone option](rust-field.md#keep-both-choices-in-rex) at 30 Hz, 0.25 scale and PNG8 as a reference. Preserve the full-color default. The [recorded flight](#12-match-a-phone-recording-to-the-sender) shows why sender gaps alone cannot describe playback.

## 9. Share a flight across devices · waiting for per-viewer timing

[One pane has one stream](rendering-decisions.md#can-one-pane-adapt-to-three-viewers). The [viewer diagnostic](rendering-decisions.md#inspect-one-shared-pane) can show attachments, ownership and each app's last requested grid. A non-owner can resize silently. We found no per-viewer playback measurements. Keep the setting explicit and the producer controller optional. Revisit if Rex exposes recent pressure or presentation times for each visible viewer. Test a slow non-owner, backgrounding, reconnects and owner changes before allowing one device to lower everyone's rate.

## 10. Reduce memory at the reference settings · measured locally

[Compact star maps and a cheaper texture coordinate conversion](rendering-decisions.md#smaller-maps-with-the-same-stars) matched the checksums of all 180 reference poses in both orders. Mean offline peak memory fell 7.2%. In the [45-second terminal pair](rust-field.md#same-flight-with-smaller-maps) the peak fell from 90 to 86 MiB, CPU hardly changed and the second flight had more long gaps. Keep the memory change and the same camera, rate and visual defaults.

## 11. Identify which poses reach the window · measured on one Mac

The [opt-in corner mark](pose-tracking.md) numbers scheduled Filtered camera poses from zero, including any slots the sender missed. The reader passed offline checks with repeated, skipped, damaged and unreadable marks. Newly placed images also matched the sender trace under shared RGB, PNG8 and a delayed reader with a resize. Keep the mark out of traffic comparisons and normal flights because it changes the pixels and may affect compression.

The [Mac window observation](pose-tracking.md#what-reached-the-mac-window) matched 1,455 consecutive poses with no unreadable numbers between them. All 66 intervals above 25 ms ended with the next camera step. The longest spanned 28.039 ms at the window and 16.670 ms at the sender. We saw no pauses over two periods in this run. The [earlier trials](rex-traffic.md#what-follows-a-pause) sometimes did.

**Decision.** Keep the camera timing and rate controller. A held window image can be followed by the next pose even when the writer is on time. Obtain independent viewer timestamps before attributing variability to Rex or the observer.

## 12. Match a phone recording to the sender

The [marked iPhone recording](pose-tracking.md#what-reached-the-iphone-recording) took 114.53 seconds to cover 29.87 seconds of the sender trace. We read 631 distinct poses out of 894 sent between the matching endpoints. The recording had 12 holds over a second. Even during those holds Hubble never took more than 40.831 ms between new images. The brief bursts of catch-up left the recording 84.67 seconds further behind by the end.

**Decision.** Treat accumulated delay as a separate problem from jitter. Compare elapsed time between the same two poses on both clocks. The producer's rate controller cannot see this delay. Keep the private recording out of the repo and distinguish these capture times from actual display times.

## 13. Check whether the Mac keeps sending

In the [ten-second iPhone control](rex-traffic.md#ten-seconds-on-the-iphone), the viewer estimated eight or nine seconds of visible animation. The Mac helper sent only 17,331 bytes in the 30 intervals after the flight. Hubble spent 7.293 seconds writing, up from 0.385 seconds in the first ten seconds of the marked run. The 165.292 ms worst gap included a 165.229 ms image transfer. The long playback delay didn't recur. We can't isolate the effect of recording from these two runs.

**Decision.** Keep the phone reference and the optional controller. In a [simulated 20 Mbit/s terminal](rex-traffic.md#can-we-keep-30-hz-under-write-pressure), 0.21875 scale at 30 Hz preserved nearly every update. At 0.25 the controller deliberately slowed to 15 Hz and saved more CPU. Use these results to pick a trial. They can't predict how the phone will display it.

## 14. Try a smaller image at 30 Hz

The viewer noticed no stalls or jitter during the [ten-second iPhone run at 0.21875](rex-traffic.md#a-smaller-image-on-the-iphone). Hubble sent 299 new images with a maximum interval of 36.447 ms. It spent 173 ms writing, down from 7,293 ms at 0.25. The second run had no resizes. Neither showed a sustained transfer after exit. We also reproduced and fixed a [log lookup failure](rex-traffic.md#measure-a-remote-flight) caused by different state directories in the shell and the running Mac server.

The viewer found 0.25 a little sharper. At 0.21875 the [30-second follow-up](rex-traffic.md#thirty-seconds-on-the-iphone) stayed smooth through the larger images around 26 seconds. The first 120 offline samples estimated the live mean bytes per upload within 0.1%. The Mac helper averaged 20.1, 22.6 and 26.5 Mbit/s across successive groups of ten samples. The only sender interval above 50 ms ended at 1.989 seconds.

**Decision.** Use 0.21875 at 30 Hz when playback needs help. Keep 0.25 as the sharper reference and leave the Mac settings alone. [Stronger lossless compression](rex-traffic.md#can-compression-keep-the-sharper-image) at 0.25 recovered about half the byte savings of the smaller scale on nine matched views. Keep the current encoder. At a similar average upload rate, 0.25 at 24 Hz is a possible fallback for detail. Its motion on the phone remains untested.

## 15. Reduce field CPU at the same detail

Keep the smooth phone setting (Filtered PNG8, 0.21875, 30 Hz) and the local 0.375 reference. Profile the busiest work, check reference RGB checksums and paired PNG8 uploads, then compare fresh terminal processes in both orders. Keep camera time, palette, texture detail and cadence fixed.

**Decision.** Keep the [texture sampler and cloud table](rendering-decisions.md#sampling-the-same-pixels-for-less-cpu). At 180 desktop poses they saved 12.7% of drawing CPU and 5.1% of portrait preparation CPU. All reference checksums matched. In [four local runs at the phone settings](rust-field.md#cpu-at-the-phone-settings) mean saver CPU barely moved, from 40.68% to 40.38% of a core. The result reversed with order. Don't promise smoother playback or an overall CPU saving.

## 16. Separate image delivery from placement

Three of the four longest gaps in the CPU comparison ended in a slow inline transfer followed by an interval under 18 ms. Test whether reserving part of the frame period for delivery before a fixed placement time could smooth those pairs. Check the extra delay, slow transfers, dismissals and resizes. Keep one image in flight.

**Decision.** Keep [`place_ms=8`](rust-field.md#timing-png8-placements) experimental and leave the default at zero. In [four 30-second runs](rendering-decisions.md#does-a-placement-delay-smooth-the-sender) with a simulated terminal, the delay roughly halved the 95th percentile of interval error in both orders. Gaps over 50 ms fell from 16 to 4, but the longest grew from 60.5 to 78.9 ms. Placement came 5.3 ms later on average. A slow transfer used up the reserved time. A click or resize could interrupt the wait.

## 17. Check whether a viewer sees a difference

**Keep immediate placement.** In [three iPhone pairs](rendering-decisions.md#did-the-iphone-viewer-see-a-difference) at 0.21875, 30 Hz and PNG8, both settings looked smooth. On the two stable pairs, allowing 8 ms per tick for transfer reduced p95 interval error by 32% and 52% but added about 5 ms of average delay. The viewer found the second image sequence softer and its highlights more blown out in the last two pairs. Reversing the order changed which setting looked softer.

## 18. Check the cost of preserving detail

**Keep the current colors.** At 0.25 the [shadow color experiment](rex-traffic.md#can-we-simplify-only-the-dark-colors) missed the 0.21875 size target with the current encoder on all nine views when it kept nonblack pixels. The most aggressive merge with stronger compression met the combined target at the cost of changing 31% of pixels and still missed three individual views.

## 19. Check which images Hubble sent

**Compare fresh images by camera position and pane size.** In the [simulated phone pane](rendering-decisions.md#do-repeated-flights-send-the-same-images), two 30-second immediate flights matched all 898 checksums, including the first detail transition and the bright approach. The second run had one interval above 50 ms. The previous iPhone pairs had no checksums.

## 20. Separate the second flight from the setting

**Keep immediate placement and the current palette.** In the [iPhone control](rendering-decisions.md#did-the-phone-control-change-color), both flights used identical settings. The viewer thought the second still looked a little softer and possibly warmer. All 898 shared image checksums matched. The first flight had one extra image. That report didn't say when it appeared. The [comparison tool](rust-field.md#compare-placement-times-in-one-pane) now distinguishes a later endpoint from a skipped position and a pane size change.

**Compare the cost at shared camera positions.** The [timed scale comparison](rex-traffic.md#what-does-the-sharper-scale-cost-in-motion) found 24.2% more upload bytes at 0.25 across 895 matched images, rising to 26.2% from seconds 23 to 27. This measures the terminal commands on the host.

## 21. Choose a phone scale and check the longer flight

**Keep the sharper 0.25 as the phone reference.** Both [30-second flights](rendering-decisions.md#which-scale-should-we-use-on-the-phone) looked smooth in one stable pane. At 0.21875 the sender used 19.5% fewer bytes per matched image and had one gap over 50 ms versus seven. The saver CPU difference was 0.2 percentage points. No need for more back-to-back comparisons to choose a scale.

**Keep the rate fixed unless there is sustained pressure.** Over [90 seconds in a simulated terminal](rex-profile.md#ninety-seconds-at-the-phone-settings), 13 of 2,692 intervals exceeded 50 ms, with both slow writes and ticks without a new image. The [recorded timings](rex-profile.md#would-this-trace-trigger-a-slowdown) would keep the optional controller at 30 Hz. If visible stalls return, use the [gap report](rex-profile.md#split-a-sender-gap) to separate pacing, worker time and transfer cost. If the sender stays on time, check [network traffic and stream continuity](rex-traffic.md#measure-a-remote-flight) separately.

## 22. Measure the field in a visible Mac pane · complete

**Keep detail 2 as the local reference.** In [four 45-second flights](rex-profile.md#does-lower-detail-help-in-the-mac-app) with equal warm-ups and order 2, 0, 0, 2, detail 0 cut Hubble's mean peak memory by 43%. Combined CPU fell 1.7%. Hubble sent all 10,800 images and the Mac window reader matched 10,799. Neither detail level consistently improved the spacing of window readings. The [decision log](rendering-decisions.md#does-texture-detail-reduce-desktop-cpu) explains where the CPU savings showed up.

## 23. Keep 60 Hz with fewer pixels · complete

**Offer 0.333 as a lower CPU option.** With detail 2 and scales 0.375, 0.333, 0.333, 0.375 in one Mac pane, combined CPU fell in both orders. The [full field](rex-profile.md#does-a-smaller-frame-help-in-the-full-field) saved 4.3% on average and 13.9% during the [previously identified busy stretch](rex-profile.md#did-motion-suffer-when-the-server-was-busiest). The smaller frame shifted the peak from second 26 to 18. Both scales delivered every measured pose. Keep 0.375 for quality given the [differences in the fine detail](rendering-decisions.md#should-the-desktop-field-use-a-smaller-frame).

## 24. Compare both complete savers · complete

In [four unmarked flights](rex-engines.md), Rust cut peak saver memory by 77% and showed sustained motion about 431 ms sooner. The Mac window reader saw fewer long gaps. Combined CPU rose 17.7% even though the Rust process used 54% less. Keep the Rust field opt-in and the current 60 Hz quality reference. The [decision log](rendering-decisions.md#what-did-replacing-luajit-buy) records why a short test would have given the opposite result for CPU.

## 25. Measure exact changes between full images · complete

**Keep whole frames.** In [28 pairs of consecutive camera positions](rendering-decisions.md#can-exact-rectangle-edits-reduce-the-work), changed RGB values reached every 32 × 32 tile. Even 16 × 16 tiles covered 99.57% of the area on average. The 8 × 8 grid still required thousands of separate rectangles per pair.

## 26. Locate the additional Rex CPU · server profiled

**Compression dominates the server when the Mac watches.** The [profile](rex-server-profile.md) found 12,001 of 14,320 running samples in the compressor during the full Rust flight. We saw none there with LuaJIT. An unattached server also had a much smaller CPU difference. We [profiled the app separately](rex-app-profile.md). Rex [acknowledged the inline PNG samples](rex-traffic.md#does-rex-refuse-these-pngs) at both phone scales and the Mac reference size.

## 27. Move compression into Hubble · complete

**Keep `format=shm-zlib` opt-in.** [Five Mac trials](rex-transfers.md) held Filtered at 0.375 and 60 Hz. Compressing the shared object cut CPU across all three processes by 7.0% overall and 13.9% during seconds 25–28. The window reader saw all 1,740 camera positions in each shared trial. The saver itself used more CPU, and an inline zlib control cost more overall. The default stays on raw shared RGB when the probe succeeds.

## 28. Compare both Rust transfers with LuaJIT · complete

**Compressing in Hubble narrowed the CPU gap.** In [six unmarked 45-second flights](rex-complete.md), the compressed option saved 5.5% overall against raw Rust and 13.6% over seconds 25–28. Combined CPU peaked in second 18 again. It remained 16.7% above LuaJIT over the full flight. The window reader counted zero gaps over two periods with compressed Rust, one with raw Rust and 39 with LuaJIT. These are two trials per option on one Mac.

## 29. Time the LuaJIT layer replacements · complete

**A sender can stay on time while window changes pause.** In the [paired timing diagnostic](lua-uploads.md), five large uploads each lined up with a gap of 33–43 ms in the Mac window. All 120 placement intervals in those two seconds stayed below 20 ms. The simulated terminal was a slower reader than Rex. Keep the PTY tests for sender behavior and check the receiving window separately.

## 30. Check whether Rust draws a fuller frame · complete

**Keep the visual difference in the comparison.** With the same seed and settings, Rust put [2.26 times as many distant galaxy centers](field-density.md) inside the frame. The Mac reader found about 30% more area changing per update. Reducing `crowd` to 0.5 saved 17.3% of the compressed bytes at common camera times and 2.8% of Hubble's own CPU. This test didn't measure an attached viewer. Keep `crowd=1` for the reference picture.

## 31. Locate the additional Mac app CPU · complete

**Both Rust paths pay for decoding.** The [Mac profile](rex-app-profile.md) put zlib at 4.6% of a core with LuaJIT, 13.3% with raw Rust and 13.8% with compressed Rust. All those samples ran on the terminal thread. Main-thread CPU fell with Rust. LuaJIT spent less time decoding overall, but it did much of that work in short bursts near the [recurring window holds](lua-uploads.md).

## 32. Keep the pixels and skip entropy coding · codec and server checked

**A faster decoder comes with a larger handoff.** On the [same nine RGB images](stored-blocks.md), Wuffs took 0.033 ms per frame to decode stored blocks versus 1.513 ms for level 1. An isolated Rex server accepted both stored samples. At 60 Hz the two full flights imply 60.66 MB/s for stored blocks versus 22.73 MB/s for level 1. No app watched that test.

## 33. Try stored blocks in the Rust sender · complete

**The cost of encoding fell much more than the cost of running Hubble.** The [same-binary comparison](stored-blocks.md#how-much-did-hubble-save) cut encoding from 3.68 to 0.25 ms of CPU per image. Painting rose from 4.01 to 6.70 ms. Hubble went from 46.82% to 44.07% of one core during 180 matched positions in a simulated terminal. Both stored runs had one sender gap above 25 ms. Keep the new diagnostic out of automatic selection.

## 34. Measure stored blocks with one Mac viewer · complete

**Keep level 1.** In [four 45-second flights](rex-stored.md), stored blocks reduced Hubble CPU, raised Rex CPU and cost **7.3% more overall** in the two orders combined. They saved 12.6% during the bright approach. Picking the cheaper result every second in hindsight would save only 1.08% over level 1. Leave stored blocks as a diagnostic.

## 35. Reuse cloud calculations in galaxy textures · complete

**Keep the row cache.** [Eight galaxy textures](rendering-decisions.md#can-we-prepare-galaxies-more-cheaply) cost 14.9% less CPU with about 0.84 MiB more peak resident memory in the fixed camera test. Checksums matched at all 180 samples and 1,676 common positions in the test terminal. Drawing each frame still costs about the same. The foreground comparison above predates this change.

## 36. Separate missing samples from repeated images · offline check complete

The [timing report](pose-tracking.md#how-long-did-one-pose-repeat) now tracks gaps in the reader's own samples. [In 34 of 35 long intervals near the checks](rex-stored.md#were-the-missing-readings-specific-to-these-checks), no sample arrived for over two periods. In the same bands across 13 earlier flights we found zero long intervals. These tests used different settings. Verify the effect by changing only the check schedule.

## 37. Pace Filtered uploads between ticks · sender check complete

With `mbps=20`, [waking when the budget opens](rendering-decisions.md#pacing-between-ticks) raised the simulated phone sender from 20.7 to 27.4 images/s at the same scale and quality. That consumed more of the budget and 3.2 more percentage points of one CPU core. Leave pacing off by default. For a remote comparison, hold the pane, viewer, scale and encoding fixed, then compare uncapped PNG8 with the 20 Mb/s cap. Measure both actual traffic and how promptly the display stops.

## 38. Hand the same PNG8 to Rex through shared memory · server check complete

[Four 26-second runs](rex-shared-png8.md) reduced Rex server CPU by 19.0% and the combined cost of Hubble and the server by 6.2%. All four sent the same 779 camera positions at 30 Hz. Keep `format=shm-png8` as a command-line experiment. Leave the Lua launcher and automatic transfer unchanged.

## 39. Reproduce the camera before comparing pixels · complete

[Replaying the scheduled nanoseconds](rex-shared-png8.md#which-timestamp-recreates-the-image) reproduced all 779 timed PNG8 checksums. At the printed microseconds, 673 checksums differed even though just 0.0044% of pixels changed. Use the slot and the original period for exact comparisons. [A color table for large disks](rendering-decisions.md#can-a-color-table-speed-up-large-galaxies) preserved the reference images and increased drawing time in the initial trial. Keep the original calculation.

## 40. Combine adaptive and upload limits · sender check complete

**Keep painting while waiting to send.** With `adaptive=1` and `mbps=8`, [a simulated reader slowdown](rendering-decisions.md#when-the-rate-and-byte-limits-overlap) exposed an extra two-tick delay after the reader recovered. Using the later deadline raised the sender from 7.49 to 12.68 images/s in seconds 3–6. Hubble CPU rose from 8.12% to 14.31% of a core. Both options remain off by default. A [clock test for slow painting](rendering-decisions.md#what-if-painting-takes-longer-than-one-tick) subsequently showed the worker needed both ticks of lead at half rate. The timing table covers the earlier slow-reader comparison.

## 41. Compare the handoffs on an iPad · both orders complete

**Shared improved sender timing in both orders. Playback results differed.** In [two iPad pairs](rex-shared-png8.md#what-the-ipad-viewer-saw), all 898 camera positions matched within each pair. Shared cut elapsed write time by 93.5% and 89.4% while whole-helper traffic fell 2.7% and 1.5%. It looked much smoother once. In reverse order both flights looked jittery. Keep automatic selection and the phone recommendation unchanged. The separate iPhone attempt stopped before launch.

## 42. Check the cost of the iPad frames · offline checks complete

Keep the current [PNG8 encoding](rex-traffic.md#can-smaller-png8-files-keep-exactly-the-same-colors) and [sky painter](rendering-decisions.md#can-the-painter-skip-offscreen-galaxies). Lossless compression changes bought little for their CPU cost. Skipping whole groups of distant galaxies saved 2.25% of drawing CPU at best. The extra cost during the approach at 20–30 seconds came mainly from the nearby galaxies and the passage through them. Keep that interval in the next playback check.

## 43. Separate motion in the source images from live delivery · iPad clips viewed

A [replay of 898 camera positions](tablet-motion.md) reproduced both aggregate image byte counts. The largest whole-image change came at 25.7 seconds. In [four older Mac runs](rex-shared-png8.md#was-the-beginning-less-regular), the highest p95 sender error came in the first ten seconds. The handoff script now reports timing by window and counts gaps across boundaries. Neither result establishes what the iPad displayed.

**Both stretches looked smooth on the iPad at both rates.** The [viewer report](tablet-motion.md#what-the-viewer-saw) covers 2–8 and 12–18 seconds. We have no browser timing counters from that device. Keep the field defaults and the phone recommendation unchanged.

## 44. Separate image traffic from playback timing · iPad comparison complete

Rex acknowledged all 90 pictures on a [private server](tablet-motion.md#what-we-verified-on-the-mac). With the revised timer the [iPad viewer](tablet-motion.md#what-the-ipad-viewer-saw-in-rex) saw smooth playback with both live images and frame numbers, with a possible stall in the final Rex clock pass. Frame selection reduced sender p95 interval error from 7.64 to 1.89 ms. The preload cost as much as sending all 90 pictures once. Keep the loop as a diagnostic and measure fresh images for the endless saver.

## 45. Compare placement timing and image size · local measurements complete

**Keep immediate placement.** In [four flights in a test terminal](tablet-motion.md#can-the-next-image-arrive-before-placement) at the iPad size, waiting up to 16 ms saved about 0.5 ms of p95 reader timing error at the cost of 14 ms of added delay. All 898 images matched in each run. [Scale 0.21875](tablet-motion.md#how-much-room-does-a-smaller-image-buy) reduced terminal upload bytes by 19.1% overall and 20.8% through seconds 23–27.

## 46. Compare live iPad scales · first pair complete

The [smaller image](tablet-motion.md#what-changed-on-the-ipad) saved 19.1% of upload bytes at 895 common camera positions and looked smoother even though Hubble's timing error rose in every window. Keep the phone and desktop settings. One sender cannot identify a struggling viewer.

## 47. Try fewer distant galaxies before slowing the camera updates · local tests complete

The [PNG8 tests](field-pressure.md) saved 20.7% per matched sequence by halving distant galaxies, compared with 0.12% by removing five foreground stars. At a 14 Mb/s reader limit, `adaptive=crowd` held 30 Hz after the fade while `adaptive=1` had switched to 15 Hz. Keeping motion cost more CPU and total traffic. At 6 Mb/s the field faded, slowed, then restored motion and finally detail after the reader recovered. With a 15 Mb/s upload budget alone, fading allowed 130 more updates over 30 seconds.

## 48. Check how the fade looks under a byte limit · both orders complete

In the [first live pair](field-pressure.md#did-the-controller-overcorrect), the fade looked natural and the second flight felt steadier despite several mild stutters. In reverse both looked smooth. Fading first saved 4.45% of terminal bytes and delivered 131 more images to the terminal in each pair. It cost another 1.3–1.4 percentage points of a CPU core. Each fade happened once and all four targets held at 30 Hz. Keep `adaptive=crowd` optional for a deliberate 15 Mb/s terminal budget and leave the uncapped settings alone.

## 49. Compare the picture independently of pacing · fixed images complete

The [three-density comparison](field-density.md#how-does-density-change-the-tablet-image) puts 898 camera positions on the same clock. In reverse the fading flight might have looked cleaner. At half density, the number of pure-white pixels in the PNG8 images fell by 51%. At three-quarter density most of that difference remained, but only 171 images fit the budget, compared with 444 at half density. Keep the midpoint available as a visual choice. The data give no reason to weaken the reduction for this budget.

## 50. Choose a scale for the preferred sky · sender comparison complete

The viewer chose `crowd=0.5` with the settings initially hidden. Keep that value fixed from the first image. At scale 0.25 this [lighter sky](field-density.md#can-the-lighter-sky-pay-for-more-pixels) cost less than the original 0.21875 full sky on average, but took more bytes at every position in seconds 23–27. Keep 0.21875 on the tablet and leave the general default alone.

## 51. Check the clock under sustained slow writes · traces analyzed

In two [slow-reader traces](field-pressure.md#can-the-camera-jump-when-the-sender-looks-steady), camera steps sometimes doubled while the sender was still finishing images at regular intervals. A correction using the observed wake delay helped the opening in replay but made the worst catch-up bigger after the reader recovered. Measure camera steps against completion intervals before revisiting the controller or the clock.

## 52. Hold the preferred sky through a longer flight · viewer check complete

The [fixed half-density flight](tablet-focus.md) looked smooth through 259 seconds at a reported 29.99 fresh images per second. Keep it as the iPad reference. At 291 × 394, [two sharpening filters](tablet-focus.md#what-happened-when-we-sharpened-the-image) raised peak upload size and made consecutive images change less like the larger reference. Leave both out of the saver.

## 53. Use more pixels with a smaller palette · sender check complete

The [compact palette](tablet-focus.md#can-we-spend-fewer-colors-on-the-larger-image) preserves the brightest 53 entries of the standard palette. The 333 × 450 compact image used less data than 291 × 394 in every rolling second of the first 898 camera positions. Both reached 30 Hz in a private terminal. Hubble used an additional 1.64 percentage points of one core. Keep `palette=compact` opt-in.

## 54. Check finer detail on the iPad · short flight viewed

The [preferred still](tablet-focus.md#which-image-did-the-viewer-prefer) was 333 × 450 with the standard 256 colors. In motion the 120-color version looked good, possibly better than the earlier smaller setting, with bands in the galaxy halo. All 451 updates fit into 15.076 seconds with no sender gaps over 50 ms. This run ended before the busiest passage.

## 55. Spend more shades on gentle gradients · sender check complete

At 0.25 the [gradient option](tablet-focus.md#can-we-reduce-banding) reduced large brightness steps by 40% in the opening ten seconds and 18% overall in the sampled pictures. A second seed gave a smaller improvement. It added 2.5% to the compact upload total and kept the busiest 30 images below the smaller control's peak. All 898 positions matched their expected pixels in a private terminal. Keep this choice explicit.

## 56. Separate the glow from the size of a sample · replays complete

Gradient was the clear pick for the smoother glow in a live iPhone run. In a separate [297 × 505 replay](tablet-resolution.md#how-much-would-the-extra-detail-cost) gradient saved 20.3% of terminal bytes over standard. A [lossless filter check](tablet-resolution.md#can-different-png-filters-preserve-standard-for-fewer-bytes) saved at most 0.16% across eight tablet images.

The same scale gave the tablet more pane pixels per rendered pixel. At 0.2925 the tablet matched the earlier phone ratio. Gradient at that size cost 3.1% more terminal bytes than standard at 0.25, with 37% more pixels. The two [standard sender checks](tablet-resolution.md#did-the-sender-hold-the-rate) each missed one camera position. Neither establishes tablet playback.

## 57. Time a late frame against the missed poll · measured under load

The [trace now pairs a missed check with the end of encoding](rex-profile.md#when-did-encoding-finish-relative-to-the-missed-tick). A brief 60 Hz stress test produced six completed gaps. Four frames finished encoding within 1.3 ms after the poll. Two needed over 5 ms. A seventh miss at exit had no following image. The shorter checks at 0.25 and 0.5625 had no misses. Keep the timing policy unchanged.

## 58. Choose the iPad settings · viewer check complete

The viewer chose 0.2925, rechecked compact and gradient at that size and preferred standard. Motion stayed smooth in Rex through the busy part around 25 seconds. In a separate [898-position replay](tablet-resolution.md#how-much-would-the-extra-detail-cost) the heaviest 30-image window began at 25.3 seconds. Reducing scale to 0.25 saved 22% of terminal bytes overall. The 0.21875 fallback saved 37%. The longer playback observation belongs to the smaller image.

## 59. Try the larger field on the iPad · jitter at both scales

On the complete field the viewer liked the picture at 0.375 but saw frequent short jitters. The 0.2925 repeat had the same symptom with 32.6% fewer terminal bytes. Both sent 898 images at 30 Hz. The [matched replay](tablet-resolution.md#did-a-larger-picture-cause-the-jitter) reproduced both byte totals. The peak 30 images cost 60.08 and 38.88 Mb respectively. We have no client timestamps and no network measurements from these runs.

At 0.2925 the longest sender gap was 44.663 ms, followed by 21.892 ms. Both fell below the 50 ms late threshold. The existing controller saw no worker or write overruns. Avoid further density or scale changes on that evidence.

## 60. Hold iPad resolution fixed and vary placement · keep immediate placement

In [two pairs](tablet-resolution.md#did-steadier-placement-help-on-the-ipad) the 16 ms offset cut p95 sender interval error by about 69% and added 13.6–13.8 ms to the mean time from scheduled tick to placement. Every shared pose had matching PNG8 checksums within its pair. Both settings looked jittery in one location and smooth in another. A change of location also meant a change of time. These results leave the source of the jitter open.

## 61. Match a recording to the sender · offline checks passed

[Mark one flight](pose-tracking.md#record-one-ipad-flight) with a readable clock and a camera number in the same image. Compare the video timestamps to the trace without synchronizing clocks. [Bracket changes between readings](pose-tracking.md#could-sampling-alone-explain-a-stutter) before interpreting a short stutter. In a synthetic movie all 78 readings matched the expected sequence. The iPad pairs above had no recording.

## 62. Check remote playback advice · keep the current iPad settings

We [checked the suggested fixes](remote-checklist.md) against the live field and the projects that inspired them. An isolated Rex server answered `CSI 5 n` after placement without an app attached. A reply cannot tell us when an iPad displayed the image. Over 897 transitions in the unmarked iPad replay, zero full-width rows matched anywhere in the previous image. Unchanged 32 × 32 tiles covered 0.052% of the area. Keep whole images and measure what the viewer receives before changing pacing.

## 63. Establish a smooth iPad reference · recording matched

The viewer described the [marked flight](pose-tracking.md#what-reached-the-ipad-recording) as smooth throughout. From pose 12 through 898 the movie took 2.23 ms longer than Hubble over 29.53 s. Three of 873 recorded changes showed a repeat span more than a frame longer than the corresponding sender interval. The largest occurred during ordinary writes and the recording caught up by pose 687. Keep the existing profile. Use this run as a control if a visibly jittery one becomes available.

## 64. Verify a clean Mac installation and rollback · passed

[Seven launches in one private Rex session](rust-field.md#check-the-launcher-separately) covered the older LuaJIT setup, a module upgrade, all three Rust menu choices, a return to LuaJIT and the character saver alone. Each command survived resize and returned focus on dismissal. A separate Clutch check exposed a fallback to LuaJIT after a failed Rust setup. The [optional local spec](rust-field.md#use-a-local-build-with-clutch) preserves the plugin error and selects the character saver in that case. The default launcher behavior is unchanged.

## 65. Verify Windows ARM64 and rollback · passed

The [native checks](windows.md#what-the-native-tests-cover) exposed two bugs. Hubble changed console flags on exit and a late key release could dismiss the saver. Both fixes passed on Windows, including the refusal path without `trust=1`. Seven launches across two private Rex sessions covered upgrade, resize, dismissal, focus and rollback. We also saw the field move in the Windows app over Remote Desktop. The [visible 60 Hz run](windows.md#why-start-at-30-hz) spent 9.46 of 14 seconds writing. A background run at 30 Hz kept pace with no expired ticks. Use 30 Hz in the Windows example. Client playback timing remains unmeasured.

## 66. Try native packages outside the checkout · passed

Built [versioned ZIPs](../tools/package.py) from `cce17632b56e` on both ARM64 hosts. Verified SHA-256, extracted into paths with spaces and ran each binary. The [manual setup](install.md#add-it-to-rex) registered the expected commands on both hosts. Windows also passed the example's Lua callback. On the Mac, Clutch loaded the packaged plugin and selected `hubble-hd`. With its binary removed, Clutch reported the setup error and kept the character saver. Neither archive needs the LuaJIT script. These checks used isolated configurations with the idle watcher off.

## 67. Playback decision and revisit triggers

**Keep sending complete images with immediate placement.** Leave the Rust saver, mobile presets, Windows settings and opt-in adaptation unchanged. Stop sweeping fixed delays. Preserve the diagnostic probes. The [stable release](native-release.md#stable-v010-verification) retained those choices.

| Observation | Decision now | Reopen when |
| --- | --- | --- |
| [Preloaded selection](tablet-motion.md#live-png-versus-explicit-selection-on-two-mobile-viewers) made both short loops steadier. [Continuous replacement](tablet-motion.md#explicit-selection-while-replacing-frames) needed essentially the same PTY bytes as live and split the results across viewers. | Reserve selection for repeated clips. Keep the 45-slot ring out of the saver. | A real looping mode needs it, or Rex gains a way to transfer future images independently of presentation. Compare equal unique uploads, startup cost, memory, resize and dismissal. |
| [Half a tick](tablet-motion.md#does-waiting-half-a-tick-before-uploading-help) missed upload deadlines. [8 ms](tablet-motion.md#eight-milliseconds-versus-immediate-refill) met them but did not consistently improve motion. | No fixed upload delay. Count ordinary cadence error, long holds and missing poses together. | A repeatable visible regression survives matched runs in both orders on the same viewer. Require improvement across those measures with no new deadline misses before adopting a delay. |
| [Windows redraws](rex-cadence.md#windows-redraw-control) produced presentations while the automatic image stayed still. Mobile playback also varied with requested delay. | No redraw heartbeat, GPU workaround or automatic Kitty playback dependency. Share the small repro with Rex if desired. | Rex reports a playback fix, a new backend becomes available, or a physical Windows comparison is practical. Rerun the standalone controls before testing a full flight. |
| Sender timing and viewer timing can disagree. One pane can serve several devices. | Keep explicit remote settings. Avoid reducing quality for every viewer based on connection type. | Rex exposes per-viewer queue depth, frame age or presentation timestamps, or a local signal consistently predicts the symptom. Verify on simultaneous viewers before changing adaptation. |

## Next milestone

**Measure sustained power savings before changing defaults.** A [local Mac build](energy.md#live-charger-transitions-on-24-december-2026) switched 60 → 30 → 60 Hz in one flight without a camera jump. Both Windows builds ran in an ARM64 VM on AC. Keep `battery=1` opt-in until we test a physical Windows laptop and repeat the [Mac power comparison](energy.md#next-comparison-in-rex) across several full measurement intervals in both orders.

The [v0.3.0 idle checks](native-release.md#live-clutch-upgrade-and-fresh-idle-activation) verified startup. Keep the [live disconnect and return test](native-release.md#check-a-live-idle-flight) and [quick reconnect and resize](unseen.md#quick-return-and-resize) as separate viewer checks.

The [original measurements](unseen.md) found 60 Hz delivery on an app-free private server and 15.9% of one core in a Windows idle flight with zero connected apps. A lost Windows client retained its size request for about a minute. Keep attachment as the pause signal and track OS visibility separately.

| Proposed milestone | Work and decision criteria |
| --- | --- |
| 0.3.x · Maintenance | Review fixed-pose tolerances across CPUs and repeat the idle checklist for each release. Record physical x64 playback when hardware is available. |
| Next · Efficiency | Compare full-session CPU, memory and power on battery and on AC over longer runs. Test recovery after pressure clears. Offer explicit quality, remote and energy-saving profiles with individual overrides. Make the standalone field the default while retaining explicit study scenes. |
| Platform integration | Keep attachment policy in screensaver.rex. Evaluate new viewer signals when Rex exposes them. Compare [Windows pane dimensions](windows.md#can-rex-supply-the-missing-size) at equal sample counts before increasing resolution. Keep Mac GPU painting opt-in until its [memory and power trade-off](gpu-pipeline.md#what-to-do-next) holds on more machines. |
| Later | Use a second full saver to guide library extraction. Revisit custom blocks if they provide lifecycle or presentation feedback. Review LuaJIT retirement after more native installations. |

Treat host battery policy separately from viewer speed. Keep adapting to local pressure optional. Reopen mobile pacing only for a reproducible viewer regression or useful new telemetry.

## Deferred investigations

The following investigations are on hold until the corresponding problem recurs.

**Check ordinary loads before adding a wait.** The inline phone report now counts isolated misses with encoding completed within 5 ms. If these recur during visible stutters, compare immediate polling with a bounded 2 ms wait. Check the following gap, camera step and dismissal time. A completion timestamp alone cannot show when the channel delivered the image.

**Check recovery before changing the thresholds.** The two live pairs held the same byte limit throughout. Neither tested the return to full density. Separate a slow reader that recovers from a standing upload budget. Look for delayed restoration or repeated changes under sustained spare capacity. Compare the timing with fixed `crowd=0.5 adaptive=0` if interruptions recur. A new viewer comparison is most useful when it can locate the interruptions or measure how long the view takes to clear.

**Separate timing artifacts from playback.** [At 34 of 36 checks](rex-stored.md#when-did-the-gaps-begin-relative-to-the-checks) a long gap began 23–54 ms after the CPU timestamp preceding the queries. The largest gap fell elsewhere. Excluding the CPU intervals that included the checks left stored blocks 7.5% more expensive. Record the start and end of each query and offset the schedule across trials. Keep the input and ownership guards. Compare the preselected timing bands as well as the entire flight.

Keep `format=shm-zlib` opt-in. Test 30 Hz separately at fixed scale to measure the effect of fewer frames. Before changing automatic selection, measure a slower host and a real remote viewer, including the time until the remote window catches up after dismissal.

### Earlier proposals

1. **Put the updated renderer in front of a viewer.** Run cached, direct, direct, cached in one visible Mac pane with equal warm-ups. Compare `db695c7` with `6eb0cf9` using [the same procedure](rex-profile.md#reproducing-the-viewer-comparison) with shared RGB, `scene=pass`, seed 3, normal speed, 0.375, 60 Hz, adaptation off and `--trace` on both. Check startup, the six former sky refreshes, seconds 10–19, all three CPU rates and long/short window pairs. Only the newer build records camera time. The [short host comparison](rex-profile.md#did-the-motion-fixes-cost-more) covers only the approach. Compare scales separately.
2. **Identify the remaining holds.** Pair the [timed layer uploads](lua-uploads.md) with client receipt and presentation timestamps if available. A window observer can miss changes. A sender can keep writing while a downstream client falls behind.
3. **Check recovery with an attached viewer.** Once the capped comparison is clear, repeat the [slowdown and recovery](field-pressure.md#does-a-slow-reader-trigger-the-right-change) with a viewer. Check the displayed steps, time to recover, skipped ticks, wake and resize. Keep the camera speed and sampling fixed.
4. **Measure what reaches the remote viewer.** The [first iPad and local runs](rex-profile.md#a-remote-ipad-and-a-local-viewer) confirmed good perceived motion and a shared memory handoff on the Mac. Use the [Tailscale diagnostic](rex-traffic.md#measure-a-remote-flight) in the same visible remote pane. Compare timed `auto`, PNG and `auto` flights. Check app count, pane size, resizes, completion, busy seconds and background traffic. Add a paced inline control if the viewer has trouble keeping up. Record viewer CPU and presentation timing separately when available. Keep the same-Mac transfer check separate from iPad results.
