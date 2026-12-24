"""Test the native ZIP layout without compiling or running Hubble."""

import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import package


class NativePackageTest(unittest.TestCase):
    def test_standalone_layout(self):
        for filename in ("hubble-hd", "hubble-hd.exe"):
            with self.subTest(filename=filename), tempfile.TemporaryDirectory() as directory:
                exe = Path(directory) / filename
                exe.write_bytes(b"example")
                data = package.bundle("test", 1700000000, exe, b"notices", "abc", "host")
                with ZipFile(io.BytesIO(data)) as archive:
                    binary = "test/bin/" + filename
                    self.assertEqual(archive.read(binary), b"example")
                    self.assertTrue(archive.getinfo(binary).external_attr >> 16 & 0o111)
                    self.assertEqual(archive.read("test/THIRD-PARTY.txt"), b"notices")
                    self.assertEqual(archive.read("test/BUILD.txt"), b"revision abc\ntarget host\n")
                    spec = archive.read("test/examples/clutch/hubble.lua")
                    self.assertIn(b'"/bin/hubble-hd"', spec)
                    self.assertIn(b"/rex/hubble/current", spec)
                    self.assertNotIn(b"/absolute/path", spec)
                    self.assertNotIn(b"rust/target", spec)
                    self.assertIn(b"trust=1", archive.read("test/README.md"))
                    for path in ("lua/hubble/init.lua", "savers/hubble.lua", "LICENSE"):
                        self.assertEqual(archive.read("test/" + path), (package.ROOT / path).read_bytes())
                    self.assertEqual(len(archive.namelist()), 8)

    def test_windows_smoke_cleanup_retries_only_transient_access_errors(self):
        path = Path("smoke.exe")
        for code in (5, 32):
            locked = PermissionError()
            locked.winerror = code
            with patch.object(Path, "unlink", side_effect=[locked, None]), patch.object(package.time, "sleep") as wait:
                package.remove_windows_smoke_binary(path)
                wait.assert_called_once_with(0.1)
        with patch.object(Path, "unlink", side_effect=PermissionError()), patch.object(package.time, "sleep") as wait:
            with self.assertRaises(PermissionError):
                package.remove_windows_smoke_binary(path)
            wait.assert_not_called()

    def test_windows_smoke_cleanup_stops_after_one_second(self):
        locked = PermissionError()
        locked.winerror = 5
        with patch.object(Path, "unlink", side_effect=locked), patch.object(package.time, "sleep") as wait:
            with self.assertRaises(PermissionError):
                package.remove_windows_smoke_binary(Path("smoke.exe"))
            self.assertEqual(wait.call_count, 10)

    def test_windows_refuses_gpu_before_build(self):
        with self.assertRaisesRegex(SystemExit, "Mac packages"):
            package.build("aarch64-pc-windows-msvc", gpu=True)

    def test_mac_requirement_is_inline(self):
        with patch.object(package.subprocess, "run") as run:
            package.verify_mac(Path("hubble-hd"))
            args = run.call_args.args[0]
            self.assertTrue(args[args.index("-R") + 1].startswith("=anchor apple generic"))
            self.assertTrue(run.call_args.kwargs["check"])

    def test_host_architecture(self):
        mac = "aarch64-apple-darwin"
        windows = "aarch64-pc-windows-msvc"
        mach = bytes.fromhex("cffaedfe 0c000001")
        pe = b"MZ" + bytes(58) + bytes.fromhex("40000000 50450000 64aa")
        package.check_machine(mach, mac)
        package.check_machine(pe, windows)
        intel = mach[:4] + bytes.fromhex("07000001")
        amd = pe[:-2] + bytes.fromhex("6486")
        package.check_machine(intel, "x86_64-apple-darwin")
        package.check_machine(amd, "x86_64-pc-windows-msvc")
        with self.assertRaises(SystemExit):
            package.check_machine(mach, "x86_64-apple-darwin")
        with self.assertRaises(SystemExit):
            package.check_machine(pe, "x86_64-pc-windows-msvc")
        for binary, host in [(pe, mac), (mach, windows), (pe[:-2]+b"\x64\x86", windows),
                             (mach[:4]+bytes.fromhex("07000001"), mac), (b"MZ", windows)]:
            with self.assertRaises(SystemExit):
                package.check_machine(binary, host)

    def test_extracted_smoke_check_rejects_mismatch_before_launch(self):
        with tempfile.TemporaryDirectory() as directory:
            exe = Path(directory) / "hubble-hd"
            host = "aarch64-apple-darwin"
            exe.write_bytes(bytes.fromhex("cffaedfe 0c000001"))
            data = package.bundle("test", 1700000000, exe, b"notices", "abc", host)
            with patch.object(package, "verify_mac") as verify, \
                    patch.object(package.subprocess, "check_output", return_value="scene=field") as run:
                package.verify_bundle(data, "test", "abc", host, exe, True)
                path = verify.call_args.args[0]
                self.assertNotEqual(path, exe)
                self.assertEqual(run.call_args.args[0], [str(path), "--help"])
                self.assertEqual(run.call_args.kwargs["cwd"], path.parent.parent)
                with self.assertRaisesRegex(SystemExit, "revision"):
                    package.verify_bundle(data, "test", "other", host, exe, True)
                exe.write_bytes(b"other")
                with self.assertRaisesRegex(SystemExit, "differs"):
                    package.verify_bundle(data, "test", "abc", host, exe, True)
                run.assert_called_once()
                verify.assert_called_once()

    def test_keep_bundled_c_library_notice(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            pkg = dict(name="libdeflate-sys", version="1", license="Apache-2.0", source="registry",
                       manifest_path=str(folder / "Cargo.toml"))
            with self.assertRaisesRegex(SystemExit, "missing license"):
                package.notices([pkg])
            (folder / "LICENSE").write_text("wrapper text")
            (folder / "libdeflate").mkdir()
            (folder / "libdeflate/COPYING").write_text("C library text")
            text = package.notices([pkg])
            self.assertIn(b"wrapper text", text)
            self.assertIn(b"C library text", text)


if __name__ == "__main__":
    unittest.main()
