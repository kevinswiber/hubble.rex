# Preparing a native Hubble preview

Build both targets at the same full Git commit in clean, isolated checkouts. Retain the installed version for rollback. The binaries run on the host serving the pane. Phones and tablets need no package of their own.

## Build

Run `python3 tests/test_package.py` first. Use the normal Cargo configuration and the checkout’s own target directory. The packager builds with the lockfile, collects license notices, checks the ZIP layout and revision, and runs the packaged executable with `--help` outside the checkout. It never installs or publishes the output.

On Apple silicon, use the exact fingerprint of the intended Developer ID Application identity. The signing step uses a timestamp and hardened runtime on a staged copy. It leaves the Cargo binary untouched. Omit the option for a local developer build.

```fish
security find-identity -v -p codesigning
python3 tools/package.py --gpu --developer-id FINGERPRINT
```

The Mac preview includes the experimental field renderer. Omit `--gpu` for a smaller CPU-only build. Keep CPU painting as the default because the device has a substantial memory cost (see [measurements](gpu-pipeline.md)). The ZIP includes upstream workspace licenses for crates missing them in Cargo, matched by source revision. Recheck those files on dependency updates.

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
5. Obtain release approval before tagging or publishing. Attach both archives, their checksums and platform-specific caveats. Keep the source-build path available.
