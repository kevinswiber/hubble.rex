"""Check a published target and exercise its real installer in disposable storage."""
import argparse
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import tempfile

import package
import release


def parse_pin(text):
    if not re.fullmatch(r"v[0-9][0-9A-Za-z.-]* [0-9a-f]{12} [0-9a-f]{64} [0-9a-f]{64}", text.strip()):
        raise SystemExit("Invalid release pin")
    return text.split()


def pins(tag, target):
    if not re.fullmatch(r"v\d+\.\d+\.\d+(?:-[\w.-]+)?", tag):
        raise SystemExit("Expected a release tag")
    path = f"native/{target}.txt"
    current = parse_pin((package.ROOT / path).read_text())
    ref = f"refs/tags/{tag}"
    if current != package.output("git", "show", f"{ref}:{path}").split() or current[0] != tag:
        raise SystemExit("Checkout pins do not match the release tag")
    # Preview and stable tags can reuse a binary. Find the last distinct cache key.
    history = package.output("git", "log", "--format=%H", ref, "--", path)
    for commit in history.splitlines():
        prior = parse_pin(package.output("git", "show", f"{commit}:{path}"))
        if prior[3] != current[3]:
            return current, prior
    raise SystemExit("No earlier binary for rollback. Fetch complete release history.")


def download(directory, name, tag):
    url = f"https://github.com/kevinswiber/hubble.rex/releases/download/{tag}/{name}"
    path = directory / name
    subprocess.run(["curl", "-q", "-fsSL", "--proto", "=https", "--retry", "2",
                    "--max-time", "90", "-o", str(path), url], check=True)
    return path


def exercise(root, target, current, prior, archive):
    mac = target.endswith("darwin")
    script = "install.sh" if mac else "install.ps1"
    shutil.copyfile(package.ROOT / "native" / script, root / script)
    command = ["/bin/bash"] if mac else ["pwsh", "-NoProfile", "-NonInteractive", "-File"]
    env = os.environ.copy()
    env["HOME" if mac else "LOCALAPPDATA"] = str(root)
    cache = root / (".local/share" if mac else "") / "rex/hubble/managed"

    def install(pin, source=None, reject=False):
        (root / (target + ".txt")).write_text(" ".join(pin) + "\n")
        result = subprocess.run([*command, str(root / script), *([str(source)] if source else [])],
                                env=env, text=True, capture_output=True, timeout=150)
        if reject:
            if not result.returncode or "SHA-256 mismatch" not in result.stderr:
                raise SystemExit(f"Expected checksum rejection, got {result}")
            return
        if result.returncode:
            raise SystemExit(result.stdout + result.stderr)
        exe = cache / pin[3] / ("hubble-hd" if mac else "hubble-hd.exe")
        if release.sha(exe.read_bytes()) != pin[3] or (cache / "target").read_text().strip() != target:
            raise SystemExit("Unexpected cache selection")
        return exe

    old = install(prior)
    install(current, root / "bad.zip", reject=True)
    new = install(current, archive)
    install(prior, root / "missing.zip")
    old.write_bytes(b"damaged")
    install(prior, root / "missing.zip", reject=True)
    if release.sha(new.read_bytes()) != current[3]:
        raise SystemExit("Rollback damaged the new executable")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("target", choices=release.TARGETS)
    args = parser.parse_args()
    target = args.target
    if platform.system() != ("Darwin" if target.endswith("darwin") else "Windows"):
        parser.error("Run on the matching operating system")
    current, prior = pins(args.tag, target)
    with tempfile.TemporaryDirectory(prefix="Hubble verify ") as tmp:
        root = Path(tmp)
        name = f"hubble-hd-{current[1]}-{target}.zip"
        download(root, name, args.tag)
        download(root, name + ".sha256", args.tag)
        archive, _ = release.verify(root, target, args.tag)
        (root / "bad.zip").write_bytes(b"damaged")
        exercise(root, target, current, prior, archive)
        print(f"PASS {target} {prior[0]} to {args.tag}, checksum rejection, offline rollback and cache damage")


if __name__ == "__main__":
    main()
