"""Build a native Hubble ZIP from a clean checkout. No installation or publishing."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo


ROOT = Path(__file__).resolve().parents[1]
MANIFEST = "rust/Cargo.toml"
SPEC = "examples/clutch/hubble.lua"
FILES = ("lua/hubble/init.lua", "savers/hubble.lua", "LICENSE")


def output(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf-8")


def revision():
    if output("git", "status", "--porcelain", "--untracked-files=normal"):
        raise SystemExit("Commit or set aside checkout changes before packaging a named revision.")
    return output("git", "rev-parse", "HEAD").strip()


def notices(packages):
    """Keep notices for build dependencies too, including the bundled C library."""
    sections = []
    for pkg in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if not pkg["source"]:
            continue
        folder = Path(pkg["manifest_path"]).parent
        prefixes = ("license", "copying", "copyright", "notice")
        names = sorted(f.name for f in folder.iterdir()
                       if f.is_file() and f.name.lower().startswith(prefixes))
        if not names:
            raise SystemExit(f"Check missing license files for {pkg['name']}.")
        if pkg["name"] == "libdeflate-sys":
            names.append("libdeflate/COPYING")
        sections.append(f"== {pkg['name']} {pkg['version']} ({pkg['license']}) ==")
        for name in names:
            sections.extend([name, (folder / name).read_text(encoding="utf-8").strip()])
    return ("\n\n".join(sections) + "\n").encode()


def build(host):
    args = ["--locked", "--manifest-path", MANIFEST]
    info = json.loads(output("cargo", "metadata", *args, "--format-version", "1",
                             "--filter-platform", host))
    target = ROOT / "rust/target"
    if Path(info["target_directory"]).resolve() != target.resolve():
        raise SystemExit("Build in the checkout's own rust/target directory.")
    result = output("cargo", "build", *args, "--release", "--bin", "hubble-hd",
                    "--message-format=json-render-diagnostics")
    executables = [
        Path(msg["executable"])
        for msg in map(json.loads, result.splitlines())
        if msg["reason"] == "compiler-artifact"
        and msg.get("executable")
        and msg["target"]["name"] == "hubble-hd"
    ]
    filename = "hubble-hd.exe" if os.name == "nt" else "hubble-hd"
    exe = target / "release" / filename
    if executables != [exe] or not exe.is_file() or exe.is_symlink():
        raise SystemExit(f"Expected a native Cargo build at {exe}. Check the build target.")
    if "scene=field" not in output(str(exe), "--help"):
        raise SystemExit("Could not verify field support in the native executable.")
    return exe, notices(info["packages"])


def bundle(name, timestamp, exe, third_party, commit, host):
    spec = (ROOT / SPEC).read_bytes()
    source = b"/rust/target/release/hubble-hd"
    if spec.count(source) != 1:
        raise SystemExit("Check the executable path in the Clutch example.")
    data = {path: (ROOT / path).read_bytes() for path in FILES}
    binary = f"bin/{exe.name}"
    data[binary] = exe.read_bytes()
    data[SPEC] = spec.replace(source, b"/bin/hubble-hd")
    data["README.md"] = (ROOT / "docs/install.md").read_bytes()
    data["BUILD.txt"] = f"revision {commit}\ntarget {host}\n".encode()
    data["THIRD-PARTY.txt"] = third_party
    buffer = io.BytesIO()
    with ZipFile(buffer, "w") as archive:
        for path, content in sorted(data.items()):
            member = ZipInfo(f"{name}/{path}", time.gmtime(timestamp)[:6])
            member.create_system = 3  # Preserve execute permission on Unix.
            member.external_attr = (0o100755 if path == binary else 0o100644) << 16
            archive.writestr(member, content, compress_type=ZIP_DEFLATED)
    return buffer.getvalue()


def package():
    commit = revision()
    version = output("rustc", "-vV")
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    name = f"hubble-hd-{commit[:12]}-{host}"
    archive = ROOT / "rust/target/dist" / (name + ".zip")
    check = archive.with_suffix(".zip.sha256")
    if archive.exists() or check.exists():
        raise SystemExit(f"Move the existing {archive.name} and its checksum before packaging again.")
    exe, licenses = build(host)
    stamp = int(output("git", "show", "-s", "--format=%ct", commit))
    data = bundle(name, stamp, exe, licenses, commit, host)
    if revision() != commit:
        raise SystemExit("The checkout changed while packaging.")
    archive.parent.mkdir(parents=True, exist_ok=True)
    digest = hashlib.sha256(data).hexdigest()
    with archive.open("xb") as f:
        f.write(data)
    with check.open("xb") as f:
        f.write(f"{digest}  {archive.name}\n".encode())
    print(archive)
    print("SHA256", digest)


if __name__ == "__main__":
    argparse.ArgumentParser(description=__doc__).parse_args()
    try:
        package()
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
