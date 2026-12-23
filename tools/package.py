"""Build a native Hubble ZIP from a clean checkout. No installation or publishing."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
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


def check_machine(data, host):
    """Reject a mismatched architecture even if the host can emulate it."""
    if host == "aarch64-apple-darwin":
        if data[:8] != struct.pack("<II", 0xfeedfacf, 0x0100000c):
            raise SystemExit("Expected a native ARM64 Mach-O executable.")
    elif host == "aarch64-pc-windows-msvc":
        offset = int.from_bytes(data[60:64], "little")
        if data[:2] != b"MZ" or offset < 64 or data[offset:offset+6] != b"PE\0\0\x64\xaa":
            raise SystemExit("Expected a native ARM64 PE executable.")


def sign_mac(exe, identity):
    subprocess.run(["codesign", "--force", "--sign", identity, "--options", "runtime",
                    "--timestamp", "--identifier", "dev.swiber.hubble.hd", str(exe)], check=True)
    verify_mac(exe)


def verify_mac(exe):
    subprocess.run(["codesign", "--verify", "--strict", "--verbose=2",
                    "-R", '=anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists'
                    ' and identifier "dev.swiber.hubble.hd"', str(exe)], check=True)


def verify_bundle(data, name, commit, host, exe, signed):
    """Only run a binary that matches the local build we just packaged."""
    binary = "bin/" + exe.name
    paths = (*FILES, binary, SPEC, "README.md", "BUILD.txt", "THIRD-PARTY.txt")
    with ZipFile(io.BytesIO(data)) as archive, tempfile.TemporaryDirectory(prefix="Hubble check ") as tmp:
        if sorted(archive.namelist()) != sorted(f"{name}/{path}" for path in paths):
            raise SystemExit("Unexpected ZIP layout.")
        if archive.read(name + "/BUILD.txt") != f"revision {commit}\ntarget {host}\n".encode():
            raise SystemExit("Wrong ZIP revision or host.")
        if not archive.getinfo(name + "/" + binary).external_attr >> 16 & 0o111:
            raise SystemExit("Missing executable permission.")
        archive.extractall(tmp)
        folder = Path(tmp) / name
        installed = folder / binary
        content = installed.read_bytes()
        if content != exe.read_bytes():
            raise SystemExit("Packaged executable differs from the staged build.")
        check_machine(content, host)
        if os.name != "nt":
            installed.chmod(0o755)  # Python extraction ignores the stored Unix mode.
        if signed:
            verify_mac(installed)
        help_text = subprocess.check_output([str(installed), "--help"], cwd=folder,
                                            timeout=15, text=True, encoding="utf-8")
        if "scene=field" not in help_text:
            raise SystemExit("Extracted executable failed the field smoke test.")


def package(identity=None):
    if identity and (sys.platform != "darwin" or identity == "-"):
        raise SystemExit("--developer-id requires a Mac and a Developer ID Application identity.")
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
    with tempfile.TemporaryDirectory(prefix="hubble-stage-") as tmp:
        staged = Path(tmp) / exe.name
        shutil.copyfile(exe, staged)
        if os.name != "nt":
            staged.chmod(0o755)
        if identity:
            sign_mac(staged, identity)
        data = bundle(name, stamp, staged, licenses, commit, host)
        verify_bundle(data, name, commit, host, staged, bool(identity))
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
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--developer-id", metavar="IDENTITY",
                        help="sign the staged Mac executable with a Developer ID Application identity")
    args = parser.parse_args()
    try:
        package(args.developer_id)
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
