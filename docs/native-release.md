# Preparing a native Hubble release

For a fresh release, build all four targets at the same full Git commit in clean, isolated checkouts. Retain the installed version for rollback. The binaries run on the host serving the pane. Phones and tablets need no package of their own.

## Repeatable checks

| When | Where | What passes |
| --- | --- | --- |
| Pull request or push to main | [Renderer and launcher](../.github/workflows/checks.yml) on Ubuntu | Lua launcher and viewer specs, Python diagnostics and release check fixtures, locked CPU workspace tests, and a release binary in a private terminal. The terminal exercises pause, resize, resume, signals, shared-memory stalls and cleanup. |
| Before pinning | [Native release candidates](../.github/workflows/native.yml) on four native runners | Build the same revision on both architectures of macOS and Windows, check ZIP layout and machine headers, then run each extracted binary. Sign and notarize separately on the trusted Mac. |
| After publication | [Published native packages](../.github/workflows/published.yml) on the same four runner types | Each host anonymously downloads its ZIP and checksum, checks the build record and both pinned digests, verifies Mac notarization where applicable, and runs the installer in disposable storage. |
| Before recommending an upgrade | Mac and Windows VM running Rex | Check the real Clutch revision approvals, lockfile, idle start, viewer transitions, process continuity, visible motion and dismissal. Record which machines and viewers participated. |

The CPU image test uses seed 3 at 0 and 25 seconds, a 192 × 100 raster and the preview path to remove portrait worker timing. Each quadrant’s red, green and blue totals must stay within 2% of the reference. Inspect changed images before updating baselines. This coarse check can miss a local artifact or timing regression. GPU, Swift display capture, and the Lua runtime embedded in Rex still need separate coverage.

### Recheck a published release

For a manual run, select a branch or tag containing the checks and matching pins. Enter the release tag as the workflow input. For local checks, use the v0.3.0 tag for v0.3.0 or `8040c4f` for v0.2.0, which predates the workflows. Use a full Git history with tags. The checker compares each checkout pin with the requested tag and finds the preceding distinct executable in that pin’s history. This skips a preview that used the same bytes. The preceding archive must still be publicly available.

Run from the root on a matching host with Python 3, Git and curl. Windows needs PowerShell 7. For x64 replace `aarch64` with `x86_64`.

```fish
python3 -B tools/check_public.py v0.3.0 aarch64-apple-darwin
```

On Windows run `python -B tools/check_public.py v0.3.0 aarch64-pc-windows-msvc`.

The [checker](../tools/check_public.py) installs the previous binary, rejects a damaged ZIP, installs the new one, switches back with a missing ZIP to prove cache reuse, and rejects a damaged cached executable. It changes only temporary files. It does not exercise Clutch’s plugin selection, change a live lockfile or publish a release. If a job fails, check the failing target before recommending upgrades. Keep the previous working spec and lockfile available.

### Check a live idle flight

1. Follow the [managed upgrade steps](managed-install.md#update-and-recover) on each host. Verify the Hubble lockfile commit against the tag and check for an observer-capable screensaver.rex. Set one minute of idle time, Hubble HD only, window coverage, attached sessions and cooperative pausing. Leave observation-only mode off. Confirm the settings with `rex do screensaver_status --json`.
2. Dismiss existing flights. Use one attached session by default and no other Hubble processes. For multiple sessions use `--sessions N` and keep the same viewer set on all N sessions. Run [check_idle.py](../tools/check_idle.py) from a separate control terminal, such as SSH, that stays accessible when the GUI exits. For the two-viewer test attach both apps to each session. Keep the host idle. Do not start Hubble manually.

   ```fish
   python3 -B tools/check_idle.py aarch64-apple-darwin
   ```

   On Windows run `python -B tools/check_idle.py aarch64-pc-windows-msvc --two-viewers`. Either host accepts the flag. Use `--log PATH` for a nonstandard watcher log or `--timeout SECONDS` to change the four-minute deadline.

3. With two viewers, disconnect one when prompted. Wait for the single-viewer CPU sample. Disconnect the last viewer when prompted, keeping the server running. Closing a window can leave the app attached. Wait for the paused CPU report before reconnecting. Restore all viewers even if the check stops.
4. Confirm visible motion after return, then dismiss the saver. Separately try a return within ten seconds and check that no pause was requested. Try returning at a different pane size and inspect the first image. The private terminal regression checks fresh resized uploads and camera continuity. Only viewer evidence establishes what was displayed.

The read-only live checker follows new watcher log entries, verifies the cached executable against the checkout pin and follows the same set of PIDs. It reports each PID separately. A second viewer returning before the last disconnect restarts the single-viewer sample. It requires a ten-second grace period, a matching block release and a pause file during the hold. Its smoke thresholds are less than 5% of one core over at least five seconds paused and more than 1% while active and after return. Paused CPU must also be less than half of each active sample. These are diagnostic thresholds for the field scene. Investigate a miss before attributing it to the renderer. The checker does not measure power, client frame rate or display latency. Record timings and CPU deltas here without hostnames, session IDs or private logs.

### Live checker qualification

On 23 December 2026 we exercised the checker against the managed v0.2.0 binaries and screensaver.rex `7a2183e`. Both hosts started Hubble on a one-minute idle timer. The Mac ran two GPU flights, one per session. Windows ran one CPU flight with the Windows and Mac apps attached. CPU percentages use one core as 100%. Each row follows the same process throughout.

| Flight | Active with one viewer | Paused | Resumed |
| --- | ---: | ---: | ---: |
| Apple silicon Mac, flight A | 13.16% | 0.18% | 7.05% |
| Apple silicon Mac, flight B | 10.41% | 0.18% | 5.83% |
| Windows 11 ARM64 VM | 17.74% | 0.00% | 11.83% |

The Mac watcher counted zero viewers at 17:14:24 and requested both pauses at 17:14:34. It released both at 17:14:42 when the app returned. Independent process counters advanced 0.01 CPU seconds each in five seconds held.

An initial Windows viewer replacement produced a one-second drop from two viewers to one. The original sample incorrectly kept timing after the count returned to two. We fixed the timer and added a replay regression. On the next flight the count stayed at one for 14 seconds without pausing. It reached zero at 17:17:53, paused at 17:18:03 and resumed at 17:18:12. Independent samples six seconds apart showed no measurable CPU advance during the hold. Both viewers reconnected and all pause files cleared.

These short samples check state transitions. A zero means no change at the available counter precision. Do not infer steady-state savings, power, or visible frame timing from them. The two-session check counts distinct block requests and releases and checks every process. It does not assign a particular PID to a session.

## Build

Run `python3 tests/test_package.py` first. Use the normal Cargo configuration and the checkout’s own target directory. The packager builds with the lockfile, collects license notices, checks the ZIP layout and revision, and runs the packaged executable with `--help` outside the checkout. It never installs or publishes the output.

On Apple silicon, use the exact fingerprint of the intended Developer ID Application identity. The signing step uses a timestamp and hardened runtime on a staged copy. It leaves the Cargo binary untouched. Omit the option for a local developer build.

```fish
security find-identity -v -p codesigning
python3 tools/package.py --gpu --developer-id FINGERPRINT
```

The Mac preview includes the experimental field renderer. Omit `--gpu` for a smaller CPU-only build. Keep CPU painting as the default because the device has a substantial memory cost. The ZIP includes upstream workspace licenses for crates missing them in Cargo, matched by source revision. Recheck those files on dependency updates.

On Windows ARM64 use a native MSVC toolchain with Cargo and Python available.

```powershell
python tests/test_package.py
python tools/package.py
```

Outputs go to `rust/target/dist/`. Keep both files together. Use a fresh output directory for another build of the same revision. The ZIP name identifies the source and target. The checksum identifies the exact artifact, including its timestamped signature.

## Before distribution

1. Record the full revision, toolchain, target, SHA-256, signing status and smoke results for each archive. Verify the checksum again after transferring it. Inspect the actual extracted binary on the target host.
2. With approval to send the signed Mac ZIP to Apple, submit that exact ZIP using an existing Keychain profile. Keep the submission ID. If the wait is interrupted, check the ID before submitting again.

   ```fish
   xcrun notarytool submit PATH_TO_ZIP --keychain-profile PROFILE --wait
   xcrun notarytool info SUBMISSION_ID --keychain-profile PROFILE
   ```

   Require an Accepted result before calling the build notarized. Follow [Apple’s notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow). A ZIP does not carry a stapled ticket. Check an actual browser download on a clean Mac.
3. Record whether the Windows executable has a valid Authenticode signature using `Get-AuthenticodeSignature`. Test the downloaded ZIP on Windows ARM64 with the documented runtime. Do not describe unsigned previews as signed releases.
4. Follow the [installation guide](install.md) in a disposable configuration. Check field launch, dismissal, one idle activation, upgrade and rollback. Confirm the binary comes from the new versioned folder. Preserve existing installations and local plugin settings.
5. Obtain release approval before tagging or publishing. Attach all four archives, their checksums and platform-specific caveats. Keep the source-build path available.

## GitHub release candidates and Clutch pins

Use GitHub Releases for the versioned ZIPs. The repository already hosts the plugin revisions that select them. Each host downloads once per new binary hash. R2 would add a second publishing and retention policy. Revisit it if release download limits, private delivery, or custom caching become a requirement.

[Native release candidates](../.github/workflows/native.yml) builds on four matching runners. It runs for workflow changes on the feature branch and main, for `native-v*` tags and manually once on the default branch. The read-only job retains ZIPs and checksums for seven days. The Mac CI builds are unsigned or ad-hoc test artifacts. Keep Developer ID and notarization credentials on the signing Mac. The workflow has no permission to publish releases.

1. Choose a clean build revision. For local cross-architecture builds pass `--target x86_64-apple-darwin` or `--target x86_64-pc-windows-msvc` on the matching OS. The target Rust standard library, C toolchain and ability to execute the target are required. Prefer matching hardware for validation.
2. Collect the verified Windows workflow artifacts and both final signed, Apple-accepted Mac packages in `rust/target/dist`. For a new release, update each `native/<target>.txt` with four space-separated fields in order. Use the proposed release tag, 12-character build commit, lowercase ZIP SHA-256 and lowercase extracted executable SHA-256. The release commit follows the binary builds so the hashes can be committed without circularity. Verify all four source revisions and any differences. Never replace an asset behind an existing pin.
3. On the signing Mac run `python3 -B tools/release.py v0.1.0-preview.1` with the intended tag. It checks all four ZIPs, sidecars, headers, build records, executable hashes and both notarization tickets. Run `bash tests/managed.sh OLD_MAC_ARM_ZIP NEW_MAC_ARM_ZIP` with two trusted signed packages for a disposable upgrade and rollback test.
4. Commit and push the pins. Only with release approval, add `--draft` to the verification command from a clean checkout to create a GitHub release draft at that commit with eight assets. Tags with a suffix such as `-preview.1` set the prerelease flag. Plain versions such as `v0.1.0` create stable drafts. Review the draft, then publish separately. Verify anonymous download and Clutch Install on a clean profile before recommending migration. Do not use draft URLs or Actions artifacts in the installer.

### First preview evidence

The two ARM64 packages were built at `7d20a73ced7c`, Intel Mac at `f63bc5edb48d`, and Windows x64 on the native [GitHub runner](https://github.com/kevinswiber/hubble.rex/actions/runs/51441303253) at `2b3358cd1507`. Only packaging, tests, docs and CI changed between those commits. The Windows ARM VM ran the x64 Cargo executable, but packaging encountered access denied on the temporary extracted executable. Use the native runner result. Both ARM hosts rejected mismatched ZIPs and reused the prior cached executable in isolated restore tests. These checks used local files. Anonymous release downloads and end-to-end managed Clutch updates remain release checks.

All four matching GitHub runners passed the packaging tests and ran their extracted executable with `--help` at `2b3358c`. On Apple silicon, a disposable Rex config ran the real Clutch install hook against a local Git clone of `9f74682`. A test curl command required the exact proposed GitHub URL and supplied the signed release ZIP from disk. Reloading the spec selected the verified executable under the temporary home with `scene=field`. This covers Clutch execution and URL construction. It leaves the actual GitHub download, managed Windows Clutch integration, and playback on physical Intel and x64 hardware unverified.

### Published preview verification

On 2026-12-23 [v0.1.0-preview.1](https://github.com/kevinswiber/hubble.rex/releases/tag/v0.1.0-preview.1) shipped at `74644c4014c2210b4864e0aef23be7e34d0f7d1e`. The spec explicitly selects the tag because the default branch did not yet contain the managed installer. All four ZIPs and four checksum files matched GitHub's draft hashes, then matched again on anonymous public download.

In separate temporary Rex configurations, Clutch installed the published spec from GitHub on Apple silicon and Windows ARM64. Both checked out the exact tag commit, selected the pinned binary, passed SHA-256 and startup checks, and selected the same command on a fresh config load. Mac selected `scene=field` and passed the notarization check. Windows selected `scene=field fps=30 trust=1`. For isolated Windows tests use a real empty file for GIT_CONFIG_GLOBAL. Git refused NUL as a config path. Neither live configuration was migrated. Revision approval UI, idle activation and x64 Clutch installs were outside these tests.

### Live Clutch migration

Both ARM64 servers approved and installed the tagged Hubble revision through Clutch with revision approval enabled. Each reported a one-minute timer, click wake and only `hubble-hd` for idle playback. The watcher logs and running executable paths confirmed a managed start in one attached session on each host. The Mac crossed the threshold during observation. On Windows the previous overlay had started just before the config changed. After its dismissal the reloaded watcher started the managed executable with the guest already idle for 106 seconds. This verifies activation on an idle guest. It does not time a second Windows threshold crossing.

For migrations, register and approve the Hubble spec first. After the managed build succeeds, replace the manual package path and setup with the dependency and deferred options function in the [managed guide](managed-install.md). Keep custom render settings in the Hubble spec. Check the running executable as well as the watcher log, since the same saver name can refer to an older process. An attached Windows client viewing only a Mac session does not give the Windows watcher a local session.

### Stable v0.1.0 verification

On 2026-12-23 we published [v0.1.0](https://github.com/kevinswiber/hubble.rex/releases/tag/v0.1.0) at `7e4cc19` using the four ZIPs and four checksum files from `v0.1.0-preview.1`. All eight anonymous downloads matched the preview SHA-256 hashes. Both Mac builds passed signature and notarization checks. The Windows builds are unsigned. The ZIPs retain the manual launcher and installation notes from their original build revisions. Use the [tagged plugin](managed-install.md) for managed Clutch installs.

On Apple silicon and Windows 11 ARM64, Clutch upgraded only `hubble.rex` from `74644c4` to `7e4cc19` and preserved the existing settings. After reloading Rex, we verified the lockfile, registered command, executable hash and `--help` on each host. The executable paths stayed the same because the binaries were identical. We also ran each native installer with an empty cache to verify the stable download URLs. A separate Mac test passed offline rollback and rejected a mismatched ZIP and a damaged cache.

With the idle timer set to one minute, we matched each watcher's automatic start to a new process running the pinned executable. The times below bracket the launch between the last idle sample without a process and the first with one.

| Host | Idle time at launch | Playback in the local Rex viewer |
| --- | --- | --- |
| Mac with Apple silicon | 58.7–60.8 seconds | Activity dismissed the first flight. On the next idle start, a spiral grew between frames. |
| Windows 11 ARM64 VM | 59.8–61.8 seconds | A spiral moved through the pane during the automatic flight. |

These checks confirmed visible motion. We did not measure frame rate or jitter. Intel Mac and Windows x64 passed packaging and startup checks. Playback on physical x64 hardware remains unverified.

### Stable v0.2.0 verification

On 23 December 2026 Pacific time (24 December UTC), we published [v0.2.0](https://github.com/kevinswiber/hubble.rex/releases/tag/v0.2.0) at `ffa70cc`. The tag and `main` matched at publication. GitHub listed it as latest. All four ZIPs and four SHA-256 files downloaded anonymously matched the draft assets byte for byte. The public copies passed the release verifier, including both Apple ticket checks.

All four archives come from [b89e91be0815](https://github.com/kevinswiber/hubble.rex/commit/b89e91be081571d417f0e7f9971e91857cc44712). The [Windows ARM64 and x64 jobs](https://github.com/kevinswiber/hubble.rex/actions/runs/51474457407) ran the extracted executables on matching runners. Those builds are unsigned and CPU-only. The release verifier checked the four source records, CPU architectures, ZIP checksums and executable hashes against the [v0.2.0 Clutch pins](https://github.com/kevinswiber/hubble.rex/tree/v0.2.0/native/).

We signed the two GPU-capable Mac builds locally with Developer ID. Apple accepted both ZIPs. Both extracted executables passed the team, identifier and notarization checks and ran with `--help` on Apple silicon after we set quarantine on disposable copies. The standalone `spctl` assessment of the ARM64 CLI reported valid code but rejected it as a non-app. This launch test covers neither a fresh browser download nor native Intel hardware.

The disposable Apple silicon installer test passed initial install, bad checksum rejection, upgrade from the v0.1.0 archive, offline rollback and damaged cache detection.

#### Live Clutch upgrade and viewer return

We upgraded both ARM64 hosts from v0.1.0 through Clutch. Both lockfiles selected `ffa70cc`, and both installed executables matched their pinned SHA-256 hashes. Both hosts used [screensaver.rex at 7a2183e](https://github.com/kevinswiber/screensaver.rex/commit/7a2183e45cbf7e4e61d5d5c1e122f51066abb409) with a one-minute idle timer and the default `pause_unseen = true`. The Mac used a separate checkout with window coverage. Windows used a managed checkout.

| Host | Automatic idle launch and disconnect | Hubble CPU time during the same five-second pause sample |
| --- | --- | --- |
| Apple silicon Mac, GPU enabled | Two sessions each lost their only viewer. Both paused after ten seconds. | Neither process advanced at the counter’s 0.01 s resolution. |
| Windows 11 ARM64 VM, CPU rendering | One session kept rendering with one of two viewers left. It paused ten seconds after the last viewer left. | 0.03125 s, about 0.6% of one core. |

On both hosts the watcher released the pause files in the same logged second that the first viewer returned. CPU time advanced again in all three original processes. We restored both viewers and confirmed no pause files remained.

This single cycle measured watcher decisions and process CPU time. Time to the first displayed frame, GPU power and live x64 upgrades and playback remain unmeasured. The quick reconnect and resize checks used a candidate build before packaging.

### Stable v0.3.0 verification

We published [v0.3.0](https://github.com/kevinswiber/hubble.rex/releases/tag/v0.3.0) on 24 December 2026. The tag and `main` pointed to `db0f4d6` at publication. All four ZIPs and four SHA-256 files downloaded anonymously matched the draft assets byte for byte. The public copies passed the release verifier against the [v0.3.0 pins](https://github.com/kevinswiber/hubble.rex/tree/v0.3.0/native/). The [renderer and launcher checks](https://github.com/kevinswiber/hubble.rex/actions/runs/51643826820) and [published package checks](https://github.com/kevinswiber/hubble.rex/actions/runs/51644056363) passed, including disposable upgrades and offline rollback on both architectures of macOS and Windows.

#### Build and candidate checks

All four packages used [28e98963b89b](https://github.com/kevinswiber/hubble.rex/commit/28e98963b89b3139e5bad1830028faafa36f2429). The later cleanup fix affects only the packaging tool. Each archive passed layout, machine type, revision, extracted executable and checksum checks.

- **macOS**. Rust 1.100.0 on Apple silicon produced the ARM64 and Intel ZIPs with optional GPU rendering. Both extracted binaries ran on this Mac, with Rosetta for Intel. Both passed Developer ID and notarization checks. Apple accepted submissions `519d2f0a-55a7-49b4-a260-f797570042e3` (ARM64) and `36044f8f-cc11-4e37-add5-50e822d63c51` (Intel). The disposable ARM64 installer check passed install, rejection of an incorrect ZIP, upgrade from v0.2.0, offline rollback and detection of a damaged cache.
- **Windows**. Rust 1.98.1 with MSVC in a Windows 11 ARM64 VM produced both unsigned CPU-only packages. The native unit suites passed 107 tests with 19 ignored. In a private Rex server, the extracted binaries each completed a three-second field flight with `trust=1 fps=60 battery=1`. The host reported AC. ARM64 sent 170 images and emulated x64 sent 152. These were headless 640 × 384 sender checks. We did not measure visible playback, native x64 hardware or a physical Windows battery transition.

The x64 smoke command exited successfully but Windows briefly denied deletion of the extracted executable. A disposable copy was removable after 101 ms. The release packaging run retried temporary cleanup after 150 ms. Both ZIPs then passed the updated verifier, which retries only deletion of the tested Windows executable for up to one second on access or sharing errors. It never retries execution or suppresses a persistent failure.

#### Live Clutch upgrade and fresh idle activation

Clutch upgraded both ARM64 hosts from v0.2.0 to `db0f4d6`. We verified each lockfile and installed executable hash. Existing flights could keep running the previous executable, so we dismissed them, reset both idle timers with real input and matched the watcher logs to new processes. Both hosts had a one-minute timer and two attached apps per session.

| Host | Time since last input | Automatic launch |
| --- | --- | --- |
| Apple silicon Mac on AC | About 60 seconds | Four flights across two sessions with experimental pane coverage. All four ran `scene=field battery=1 gpu=1`. |
| Windows 11 ARM64 VM | About 61 seconds | One flight in one session with the existing `scene=field trust=1` settings. |

All five processes used the verified v0.3.0 executables and accumulated CPU time. This check covered startup and launch settings. We did not measure displayed frames, repeat the disconnect cycle or unplug either host during this check. The Mac charger transition used a local build before publication.

### v0.4.0 candidate verification

On 25 December 2026 all four packages used [23f68bad6ec6](https://github.com/kevinswiber/hubble.rex/commit/23f68bad6ec6c2a8449900c560fe9b016e2cf8cb). The [pins](../native/) record the ZIP and executable SHA-256 values. Each archive passed layout, machine type, revision, extracted executable and checksum checks.

- **macOS**. Rust 1.100.0 on Apple silicon produced the ARM64 and Intel ZIPs with optional GPU rendering. Both extracted binaries ran on this Mac after we set quarantine on disposable copies, with Rosetta for Intel. Both passed Developer ID and notarization checks. Apple accepted submissions `102ade7a-4712-4471-8af8-3282b7b51c20` (ARM64) and `0674c9bb-c2c3-43a3-8b1f-bc0f34993069` (Intel). The disposable ARM64 installer check passed install, rejection of an incorrect ZIP, upgrade from v0.3.0, offline rollback and detection of a damaged cache.
- **Rex block**. The [plugin regression](../tests/rex_plugin.py) passed all 23 tests against each extracted Mac binary. In a private Rex Server 1.1.0-snapshot.3792, the extracted ARM64 binary came up as plugin version 0.4.0 at API revision 71. A block started Hubble only when first viewed and held it while unviewed. It handled pause, a new course, resize, `gpu=1 battery=1` and close. Over seven-second samples Hubble used 6.0% of one core while viewed and 0.1% while unviewed. This used a headless viewer. We did not run the Intel binary in a Rex server or press keys in the Rex app.
- **Windows**. The [native runners](https://github.com/kevinswiber/hubble.rex/actions/runs/51863492159) produced both unsigned CPU-only packages and ran each extracted executable with `--help` on matching hardware. The same run built and started unsigned candidates on both Mac runner types. We did not run the Windows builds in a Rex pane. They have no block plugin.

After publishing, verify public downloads, managed upgrades and idle activation separately. The draft checks use local archives.

### Stable v0.4.0 verification

We published [v0.4.0](https://github.com/kevinswiber/hubble.rex/releases/tag/v0.4.0) on 25 December 2026. The tag and `main` pointed to `300a178` at publication. GitHub listed it as latest. All four ZIPs and four SHA-256 files downloaded anonymously matched the draft assets byte for byte. The public copies passed the release verifier against the [v0.4.0 pins](https://github.com/kevinswiber/hubble.rex/tree/v0.4.0/native/). The packages are the ones in the [candidate checks](#v040-candidate-verification).

The [renderer and launcher checks](https://github.com/kevinswiber/hubble.rex/actions/runs/51865281861) passed on the release commit. The [published package checks](https://github.com/kevinswiber/hubble.rex/actions/runs/51865521961) passed on all four runners. Each runner downloaded its ZIP and checksum anonymously and ran the installer in temporary storage. On Apple silicon the public ARM64 package also passed an upgrade from v0.3.0, rejection of a bad checksum, offline rollback and detection of a damaged cache.

#### Live Clutch upgrade and the Rex block on a Mac

On an Apple silicon Mac, Clutch upgraded `hubble.rex` from v0.3.0 at `db0f4d6` to `300a178` with revision approval enabled. The spec followed the [managed guide](managed-install.md) with `tag = "v0.4.0"` and `block = true`. Before the approval Clutch refused the update and v0.3.0 kept running. After the approval in Rex it checked out the tag, ran the installer and recorded a successful build. The lockfile selected `300a178`. Clutch's `verify` reported no issues. The installed executable matched the pinned ARM64 SHA-256.

Rex Server 1.1.0-snapshot.3792 ran that executable as plugin `hubble` version 0.4.0. [screensaver.rex at 6c8eb8e](https://github.com/kevinswiber/screensaver.rex/commit/6c8eb8ee503b0ff3839bb3d57b39f5542d06fb65) selected the `hubble-block` saver. In a temporary session, `screensaver_start` opened a `dev.swiber.hubble.field` block over the session's pane.

| Check in the Rex app | Result |
| --- | --- |
| Picture | Galaxies filled the pane and moved. |
| `p` | Paused the flight, then resumed it. |
| `n` | Started a new course. |
| Click | Closed the saver and returned the shell. |
| GPU painter | The renderer ran `scene=field battery=1 gpu=1`. The I/O Registry listed a GPU device client for it in all 39 samples taken two seconds apart. |

The renderer used about 5 to 6% of one core while viewed. The Rex app was 1.0.3-snapshot.2524.

Moving this Mac from a local build to the release spec first loaded v0.3.0, which has no block plugin. That reload removed the plugin while two Hubble block savers were open. They stayed in their panes as unavailable. With `wake_all = false` a click didn't close them, so we closed them with `rex block close`. Close block savers before a reload that removes the plugin.

We did not wait for an automatic idle start of the block, measure frame rate or run the Intel binary in a Rex server.

#### Live Clutch upgrade on Windows

On the Windows 11 ARM64 VM, one Clutch sync upgraded `hubble.rex` from `db0f4d6` to `300a178` and screensaver.rex from `7a2183e` to `6c8eb8e`. Only the tag changed in the Hubble spec. It keeps `trust = 1` and sets no `block`, because the Windows builds have no block plugin. Revision approval was off on this host for the sync. The lockfile selected `300a178`. Clutch's `verify` reported no issues. The installed executable matched the pinned ARM64 SHA-256.

The `hubble-hd` saver selected the new executable with `scene=field trust=1`. A flight started by hand in a Rex session ran that executable. Over a five-second sample it used 21% of one core.

This check covered the installed executable, the launch settings and CPU time. We did not wait for an automatic idle start, check displayed frames or run the x64 build in a Rex pane.
