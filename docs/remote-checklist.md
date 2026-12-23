# What can Hubble do about remote jitter?

**Keep the iPad at 30 Hz, standard PNG8, scale 0.2925, half the distant galaxies and immediate placement.** In the [two placement comparisons](tablet-resolution.md#did-steadier-placement-help-on-the-ipad), the viewer saw jitter with both settings in one location and smooth motion with both in another. We have no measurements of the route or the device's display times. Time and location changed together.

## Which ideas transfer?

| Idea | What we checked on 22 December 2026 | Decision |
| --- | --- | --- |
| Keep only the latest frame | The [writer](../rust/terminal/src/bin/hubble-hd/present.rs) allows one paint job ahead and skips expired clock slots. It rejects stale sizes and obsolete image IDs. A late but valid paint can still appear before the camera catches up. | Keep the bounded pipeline. Hubble cannot discard bytes Rex has already accepted. Look for [delayed playback](pose-tracking.md#record-one-ipad-flight) before adding another drop policy. |
| Wait for the terminal | [KittyBrowser's actual request](#who-answers-kittybrowsers-status-request) got a reply with no viewer attached. | A reply can indicate local progress. It cannot certify iPad presentation. |
| Cache rows or update tiles | Our [offline replay](#would-a-row-cache-help) found zero reusable rows in 897 transitions. Unchanged 32 × 32 tiles covered 0.052% of the area. | Keep whole Filtered images. Recheck for scenes with large stationary regions. |
| Use Kitty animation | Rex accepted [frame edits](rendering.md#what-terminal-browser-contributed) and a [90-frame clip](tablet-motion.md#what-we-verified-on-the-mac). Selecting preloaded frames [on the iPad](tablet-motion.md#what-the-ipad-viewer-saw-in-rex) used very little traffic. | Good for loops. A live flight keeps generating new images. The first pass still needs a transfer. |
| Cap size and compress | The [iPad raster](tablet-resolution.md) was 390 × 527 pixels. [PNG8](../rust/src/png.rs) already uses zlib to compress one-byte indices into a 256-color palette. | Keep 0.2925 for detail. Try 0.21875 on a slower connection. |
| Halve the resolution | The [iPad comparison](tablet-resolution.md#did-a-larger-picture-cause-the-jitter) reduced scale from 0.375 to 0.2925. This saved 32.6% in terminal uploads and both flights still jittered. | We haven't tested exactly half the width and height in a controlled iPad pair. The symptom also varied at a fixed size. |
| Try 15 Hz | The [adaptive policy](rex-traffic.md#can-we-keep-30-hz-under-write-pressure) reached 14.98 updates/s in a throttled terminal test. A fixed 15 Hz iPad flight hasn't been compared here. | A real option under sustained pressure. It doubles the intended interval to 66.7 ms. No evidence yet that the viewer would prefer it. |
| Check blank flashes | [Rex Rune 0.23.1](https://github.com/shuv1337/rex-rune/blob/3f8b1e6d38cb93fac74e82fa361c56f6df9d4973/CHANGELOG.md#L40) reports a blank while replacing a chunked Kitty image. Hubble uploads to the alternate ID and places the complete image before deleting the previous one in a synchronized update. | We already avoid replacing the visible ID in place. The report concerns another client. Check for actual blank frames separately from repeated poses. |
| Check the iOS release | [Rex iOS 1.0.4, build 2509](https://www.superlogical.com/rex/changelog#ios-1.0.4) avoids a redundant resize on returning to an unchanged tab. | Relevant to tab switching. All four placement flights reported zero resizes. The iPad build used for them is unknown. |
| Compare the Mac | The [marked Mac window](pose-tracking.md#what-reached-the-mac-window) showed all 1,455 poses in order with uneven sample intervals. | Useful local reference. The Mac flight differed in size, rate, format and observer. It can't isolate the network in the iPad flights. |
| Check the route | [Tailscale ping](https://tailscale.com/docs/reference/connection-types) tests the two participating nodes. [Rex's built-in node](https://www.superlogical.com/rex/docs/linux/remote-access#built-in-tailscale) can be separate from the Mac's Tailscale app. | A direct or relayed result from another node doesn't identify Rex's route. Correlate [iOS diagnostics](https://www.superlogical.com/rex/docs/reference/ios-settings#setting-developer-mode-network-diagnostics) with the symptom. No route change or packet loss was measured here. |
| Use video | [Kitty graphics](https://sw.kovidgoyal.net/kitty/graphics-protocol/#animation) has image transfers, edits and animation controls. Hubble currently targets a terminal block. | H.264 or WebRTC would need a compatible viewer and delivery path. Keep that separate from tuning the current saver. |

## How large is this stream?

The estimate of 1.3 Gb/s assumes 1.35 million raw RGB pixels, three bytes each, Base64 expansion of 4/3 and 30 images/s. Our iPad image has **205,530 pixels**. The [898-image replay](data/tablet-larger.csv) used 93,259,199 bytes of inline Kitty uploads, about 104 kB per image. Over a 30-second flight that is **24.9 Mb/s**. The largest 30 consecutive uploads cost **38.9 Mb**. These measure terminal input. Rex can change both the format and size on the way to the viewer.

**What would 15 Hz buy?** Keep just the even or just the odd slots in the [larger tablet replay](tablet-resolution.md#reproduce-the-comparison) at 0.2925. The 449 uploads total 46,618,904 or 46,640,295 bytes respectively. Either selection would cost about 12.4 Mb/s over 30 seconds, with 19.4 Mb in the busiest 15 consecutive uploads. This estimates the cost of sampling the same flight at half rate. The actual 15 Hz renderer could choose different images and we haven't measured motion on the iPad at that rate.

The [Rex data API](https://www.superlogical.com/rex/docs/reference/api#dataconnect) documents a WebSocket for the block stream. With [ordinary WebSockets](https://datatracker.ietf.org/doc/html/rfc6455#section-1.7), [TCP delivers bytes in order](https://datatracker.ietf.org/doc/html/rfc9293#section-2.2). A missing segment can delay later bytes until recovery. Sender timing alone cannot establish loss, a growing queue or which hop caused a delay.

## What would distinguish the remaining causes?

The [smooth iPad reference](pose-tracking.md#what-reached-the-ipad-recording) includes short repeats and one sender interval over 50 ms. The matched spans differed by only 2.23 ms across 29.53 seconds. In the [earlier phone recording](pose-tracking.md#what-reached-the-iphone-recording) the difference grew by 84.67 seconds. Treat sustained growth separately from an isolated hold.

Use [one marked flight](pose-tracking.md#record-one-ipad-flight). If a pose holds and the corresponding sender gap is long, inspect the sender's wake, paint and write times. If the sender stays steady, use the recording timestamps to tell a brief hold followed by recovery from delay that keeps growing. Account for gaps in the recording itself. A screen recording alone still leaves transport, client drawing and capture as possible causes.

On an iPad using Rex's built-in Tailscale, [Settings → Tailscale → Connection](https://www.superlogical.com/rex/docs/reference/ios-settings#setting-tailscale-connection) shows how Rex reaches each device. If Network Diagnostics is already on, note any path change or reconnect near the pause. Keep device names, addresses and logs private. A recording without network diagnostics is still useful.

## Who answers KittyBrowser's status request?

[KittyBrowser at 43d013e](https://github.com/graiz/KittyBrowser/blob/43d013e3955d4251b0841596a4c7c1cbd48091f6/src/link.rs#L10-L36) appends an **unnumbered** `CSI 5 n` status request. It matches replies [in order](https://github.com/graiz/KittyBrowser/blob/43d013e3955d4251b0841596a4c7c1cbd48091f6/src/link.rs#L58-L120) and normally allows one or two outstanding frames after replies begin. The technique can limit a local queue even if it cannot measure a particular screen.

We ran Rex server `1.1.0-snapshot.3642`, API revision 64, with a fresh state directory, a Unix socket, no restore and an empty configuration. The server had no app connected at the checks before and after the probe. In one private terminal in raw mode, we read each reply before sending the next request.

| Operation | Result |
| --- | --- |
| Idle `CSI 5 n` | `CSI 0 n` |
| Move to row 1, column 1 and request position with `CSI 6 n` | `CSI 1 ; 1 R` |
| Upload an indexed PNG as image 71, request its Kitty reply, place it and send `CSI 5 n` | Kitty `i=71;OK` then `CSI 0 n` |
| Upload as 72 with Kitty replies suppressed, place 72, delete 71 and send `CSI 5 n` | `CSI 0 n` |

The two transfers used the same 390 × 527 test image and the [clip helper's upload and placement commands](../tests/rex_motion.py). Each upload completed before its synchronized placement. These replies can come from Rex without any display. We haven't measured whether a slow attached viewer also slows replies.

## Would a row cache help?

Leaf's [simulator](https://github.com/DeepanshuMishraa/leaf/blob/0e4e865793c7d368a2bcc3e50361834e56ce228d/extensions/builtin/browser/browserview.rs#L1095-L1105) targets at most about 1.35 megapixels. It [keeps the newest waiting frame](https://github.com/DeepanshuMishraa/leaf/blob/0e4e865793c7d368a2bcc3e50361834e56ce228d/extensions/builtin/browser/browserview.rs#L427-L450), [matches strips by content](https://github.com/DeepanshuMishraa/leaf/blob/0e4e865793c7d368a2bcc3e50361834e56ce228d/extensions/builtin/browser/browserview.rs#L346-L390) and [compresses pixels with zlib](https://github.com/DeepanshuMishraa/leaf/blob/0e4e865793c7d368a2bcc3e50361834e56ce228d/src/kitty.rs#L69-L88). A scroll can move intact rows. Even a slow zoom through a star field changes pixels all over the image.

For the [offline replay](../rust/terminal/src/bin/hubble-hd/field/tests/focus.rs) we allowed strips just one pixel high to match **anywhere** in the preceding image. The 256 palette entries were distinct, so comparing indices gave the same result as comparing RGB. Among 472,719 full-width rows we found **zero matches** and **zero duplicate new rows**. All 898 unmarked image checksums matched the earlier resolution and larger-size replays at scale 0.2925.

| Fixed tile size | Unchanged tiles | Reusable area | Reusable area at 23–27 s | Mean changed tiles per step |
| --- | ---: | ---: | ---: | ---: |
| 8 × 8 | 432,867 / 2,900,898 | 14.83% | 4.49% | 2,751 |
| 16 × 16 | 10,663 / 740,025 | 1.13% | 0.34% | 813 |
| 32 × 32 | 569 / 198,237 | 0.052% | 0.016% | 220 |

The [totals](data/tablet-reuse.csv) group transitions by the arriving slot, with the end exclusive. The busy interval overlaps the final group. Each `tiles_N` counts unchanged tiles at the same coordinates and `area_N` counts their pixels, clipping right and bottom tiles to their real sizes. The area counts exclude framing, merging, compression and the cost of keeping a second image up to date. They cannot predict byte savings. Smaller tiles can leave thousands of changes per step just when the image costs most.

To reproduce, run this from the repository root. Use seed 3, normal speed, `crowd=0.5`, the standard palette and the 30 Hz camera grid built into the test. Slot zero supplies the first reference image.

```fish
cargo test --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd field::tests::focus::compare_tablet_reuse -- --ignored --exact --nocapture --test-threads=1
```
