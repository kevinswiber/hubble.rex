"""Check final GitHub assets on the signing Mac. Upload only with --draft."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import tempfile
from zipfile import ZipFile

import package

TARGETS = [arch + "-" + os for arch in ("aarch64", "x86_64")
           for os in ("apple-darwin", "pc-windows-msvc")]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def verify(directory, target, tag):
    pin = (package.ROOT / "native" / (target + ".txt")).read_text().split()
    if len(pin) != 4 or pin[0] != tag or not re.fullmatch("[0-9a-f]{12}", pin[1]):
        raise SystemExit(f"Invalid release pin for {target}")
    _, rev, archive_hash, binary_hash = pin
    name = f"hubble-hd-{rev}-{target}"
    path = directory / (name + ".zip")
    check = directory / (name + ".zip.sha256")
    if sha(path.read_bytes()) != archive_hash or check.read_text().strip() != f"{archive_hash}  {path.name}":
        raise SystemExit(f"ZIP or checksum mismatch for {target}")
    mac = target.endswith("darwin")
    with ZipFile(path) as z:
        binary = z.read(name + "/bin/hubble-hd" + ("" if mac else ".exe"))
        commit = package.output("git", "rev-parse", "--verify", rev + "^{commit}").strip()
        if z.read(name + "/BUILD.txt") != f"revision {commit}\ntarget {target}\n".encode():
            raise SystemExit(f"Wrong source or platform for {target}")
        if sha(binary) != binary_hash:
            raise SystemExit(f"Executable mismatch for {target}")
        package.check_machine(binary, target)
    if mac:
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "hubble-hd"
            exe.write_bytes(binary)
            exe.chmod(0o755)
            subprocess.run(["codesign", "--verify", "--strict", "--check-notarization",
                            "-R", '=notarized and anchor apple generic and identifier "dev.swiber.hubble.hd"'
                            ' and certificate leaf[subject.OU] = "VF8AG9AF93"', str(exe)], check=True)
    print(f"Verified {path.name}")
    return path, check


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("--directory", type=Path, default=package.ROOT / "rust/target/dist")
    parser.add_argument("--draft", action="store_true", help="create an unpublished GitHub release draft")
    args = parser.parse_args()
    if not re.fullmatch(r"v[0-9]+[.][0-9]+[.][0-9]+(?:-[0-9A-Za-z]+(?:[.-][0-9A-Za-z]+)*)?", args.tag):
        parser.error("Expected a version tag starting with v")
    files = [p for target in TARGETS for p in verify(args.directory, target, args.tag)]
    if args.draft:
        head = package.revision()
        subprocess.run(["gh", "release", "create", args.tag, "--repo", "kevinswiber/hubble.rex",
                        "--draft", *(["--prerelease"] if "-" in args.tag else []),
                        "--target", head, "--title", "Hubble HD " + args.tag,
                        "--notes", "Mac builds are signed and notarized with opt-in GPU rendering. "
                        "Windows builds are unsigned and CPU-only. See docs/install.md.", *files], check=True)


if __name__ == "__main__":
    main()
