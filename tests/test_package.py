"""Test the native ZIP layout without compiling or running Hubble."""

import io
from pathlib import Path
import sys
import tempfile
import unittest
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
                    self.assertNotIn(b"rust/target", spec)
                    self.assertIn(b"trust=1", archive.read("test/README.md"))
                    for path in ("lua/hubble/init.lua", "savers/hubble.lua", "LICENSE"):
                        self.assertEqual(archive.read("test/" + path), (package.ROOT / path).read_bytes())
                    self.assertEqual(len(archive.namelist()), 8)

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
