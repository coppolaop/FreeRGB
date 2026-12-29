"""Exercise release validation and packaging without changing the checkout."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
import zipfile

import release


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.original = release.ROOT
        self.temp = tempfile.TemporaryDirectory()
        release.ROOT = Path(self.temp.name)
        for name in ("Cargo.toml", "Cargo.lock", "app.manifest"):
            shutil.copyfile(self.original / name, release.ROOT / name)

    def tearDown(self):
        release.ROOT = self.original
        self.temp.cleanup()

    def test_versions_and_synchronization(self):
        for invalid in ("01.2.3", "1.2", "v1.2.3", "1.2.3-rc.1", "65536.0.0"):
            with self.assertRaises(ValueError):
                release.version_tuple(invalid)
        release.set_version("1.2.3")
        self.assertEqual(release.check(), "1.2.3")
        path = release.ROOT / "Cargo.lock"
        path.write_text(path.read_text().replace('version = "1.2.3"', 'version = "1.2.4"'))
        with self.assertRaises(ValueError):
            release.check()

    def test_existing_versions_cannot_be_republished(self):
        subprocess.run(["git", "init", "--quiet", str(release.ROOT)], check=True)
        # A tag needs an object, but no commit or identity configuration.
        blob = subprocess.check_output(
            ["git", "hash-object", "-w", "--stdin"], input=b"release", cwd=release.ROOT
        ).decode().strip()
        subprocess.run(["git", "tag", "v1.2.3", blob], cwd=release.ROOT, check=True)
        for version in ("1.2.2", "1.2.3"):
            with self.assertRaises(ValueError):
                release.check_release(version)
        release.check_release("1.2.4")
        release.check_release("1.10.0")

    def test_package_contents_and_checksum(self):
        for name in ("target/release/FreeRGB.exe", "target/release/PawnIOLib.dll",
                     "README.md", "LICENSE", "vendor/pawnio/COPYING", "vendor/pawnio/README.md"):
            path = release.ROOT / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(name.encode())
        release.package("1.2.3")
        archive = release.ROOT / "dist/FreeRGB-v1.2.3-windows-x64.zip"
        with zipfile.ZipFile(archive) as bundle:
            self.assertIn("PawnIOLib.dll", bundle.namelist())
            self.assertIn("vendor/pawnio/COPYING", bundle.namelist())
            self.assertEqual(bundle.read("FreeRGB.exe"), b"target/release/FreeRGB.exe")
        self.assertEqual(archive.with_suffix(".zip.sha256").read_text().split()[0],
                         hashlib.sha256(archive.read_bytes()).hexdigest())
        (release.ROOT / "target/release/PawnIOLib.dll").unlink()
        with self.assertRaises(FileNotFoundError):
            release.package("1.2.3")


if __name__ == "__main__":
    unittest.main()
