"""Offline Windows integration tests for download validation and file replacement."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PS = Path(os.environ.get("SystemRoot", "C:/Windows")) / "System32/WindowsPowerShell/v1.0/powershell.exe"


class UpdaterTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.stage = self.root / '.freergb-update-123-456'
        (self.stage / 'payload').mkdir(parents=True)
        (self.root / 'FreeRGB.exe').write_bytes(b'old-exe')
        (self.root / 'PawnIOLib.dll').write_bytes(b'old-dll')
        (self.root / 'FreeRGB-data').mkdir()
        (self.root / 'FreeRGB-data/settings.json').write_text('settings')
        (self.stage / 'payload/FreeRGB.exe').write_bytes(b'new-exe')
        (self.stage / 'payload/PawnIOLib.dll').write_bytes(b'new-dll')

    def tearDown(self):
        self.temp.cleanup()

    def apply(self):
        return subprocess.run([str(PS), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
                               '-File', str(ROOT / 'tools/update-apply.ps1'), '-Stage', str(self.stage),
                               '-Executable', str(self.root / 'FreeRGB.exe'), '-ParentId', '0', '-NoRestart'],
                              capture_output=True)

    def test_success_preserves_settings_and_cleans_staging(self):
        result = self.apply()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / 'FreeRGB.exe').read_bytes(), b'new-exe')
        self.assertEqual((self.root / 'PawnIOLib.dll').read_bytes(), b'new-dll')
        self.assertEqual((self.root / 'FreeRGB-data/settings.json').read_text(), 'settings')
        self.assertFalse(self.stage.exists())

    def test_partial_failure_restores_both_original_files(self):
        (self.stage / 'payload/PawnIOLib.dll').unlink()
        result = self.apply()
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual((self.root / 'FreeRGB.exe').read_bytes(), b'old-exe')
        self.assertEqual((self.root / 'PawnIOLib.dll').read_bytes(), b'old-dll')
        self.assertTrue((self.stage / 'backup/FreeRGB.exe').exists())
        self.assertTrue((self.root / 'update-error.log').exists())

    def test_existing_pending_files_are_not_overwritten(self):
        (self.root / 'FreeRGB.exe.freergb-old').write_bytes(b'pending')
        self.assertNotEqual(self.apply().returncode, 0)
        self.assertEqual((self.root / 'FreeRGB.exe').read_bytes(), b'old-exe')
        self.assertEqual((self.root / 'FreeRGB.exe.freergb-old').read_bytes(), b'pending')

    def test_locked_library_restores_original_executable(self):
        import ctypes
        kernel = ctypes.WinDLL('kernel32', use_last_error=True)
        kernel.CreateFileW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32,
                                      ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p]
        kernel.CreateFileW.restype = ctypes.c_void_p
        kernel.CloseHandle.argtypes = [ctypes.c_void_p]
        handle = kernel.CreateFileW(str(self.root / 'PawnIOLib.dll'), 0x80000000, 1, None, 3, 0, None)
        self.assertNotEqual(handle, ctypes.c_void_p(-1).value)
        try:
            self.assertNotEqual(self.apply().returncode, 0)
        finally:
            kernel.CloseHandle(handle)
        self.assertEqual((self.root / 'FreeRGB.exe').read_bytes(), b'old-exe')
        self.assertEqual((self.root / 'PawnIOLib.dll').read_bytes(), b'old-dll')

    def test_waits_for_parent_before_replacing_files(self):
        parent = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'])
        helper = subprocess.Popen([str(PS), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
                                   '-File', str(ROOT / 'tools/update-apply.ps1'), '-Stage', str(self.stage),
                                   '-Executable', str(self.root / 'FreeRGB.exe'), '-ParentId', str(parent.pid), '-NoRestart'],
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            deadline = time.monotonic() + 15
            while not (self.stage / 'ready').exists() and helper.poll() is None and time.monotonic() < deadline:
                time.sleep(0.05)
            self.assertTrue((self.stage / 'ready').exists())
            self.assertEqual((self.root / 'FreeRGB.exe').read_bytes(), b'old-exe')
            parent.terminate()
            parent.wait(timeout=5)
            _, stderr = helper.communicate(timeout=15)
            self.assertEqual(helper.returncode, 0, stderr)
            self.assertEqual((self.root / 'FreeRGB.exe').read_bytes(), b'new-exe')
        finally:
            if parent.poll() is None:
                parent.kill()
                parent.wait()
            if helper.poll() is None:
                helper.kill()
            helper.communicate()

    def download(self, corrupt=False, missing=False, wrong_version=False):
        # Override only the transport: exercise real hashing, ZIP handling and PE version checks.
        archive = self.root / 'fixture.zip'
        with zipfile.ZipFile(archive, 'w') as bundle:
            bundle.write(ROOT / 'target/release/FreeRGB.exe', 'FreeRGB.exe')
            if not missing:
                bundle.writestr('PawnIOLib.dll', b'fixture-dll')
            bundle.writestr('../escape.txt', b'must never be extracted')
        checksum = '0' * 64 if corrupt else hashlib.sha256(archive.read_bytes()).hexdigest()
        version = '0.0.0' if wrong_version else __import__('tomllib').loads((ROOT / 'Cargo.toml').read_text())['package']['version']
        (self.root / 'fixture.sha256').write_text(f'{checksum}  FreeRGB-v{version}-windows-x64.zip\n')
        # Use an empty staging payload so extraction can detect duplicate paths safely.
        for path in (self.stage / 'payload').iterdir():
            path.unlink()
        script = """
function Invoke-WebRequest {
 param($Uri, $OutFile, [switch]$UseBasicParsing, $TimeoutSec)
 $source = if ($Uri -eq 'fixture-checksum') { $env:FIXTURE_CHECKSUM } else { $env:FIXTURE_ZIP }
 Copy-Item -LiteralPath $source -Destination $OutFile
}
& $env:DOWNLOAD_SCRIPT -Stage $env:UPDATE_STAGE -Version $env:UPDATE_VERSION -ZipUrl fixture-zip -ChecksumUrl fixture-checksum
"""
        env = dict(os.environ, FIXTURE_CHECKSUM=str(self.root / 'fixture.sha256'), FIXTURE_ZIP=str(archive),
                   DOWNLOAD_SCRIPT=str(ROOT / 'tools/update-download.ps1'), UPDATE_STAGE=str(self.stage), UPDATE_VERSION=version)
        return subprocess.run([str(PS), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', script], env=env, capture_output=True)

    def test_download_checks_hash_and_extracts_only_runtime_files(self):
        result = self.download()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.stage / 'payload/FreeRGB.exe').exists())
        self.assertFalse((self.stage / 'escape.txt').exists())

    def test_corrupt_download_is_rejected(self):
        self.assertNotEqual(self.download(corrupt=True).returncode, 0)
        self.assertFalse((self.stage / 'payload/FreeRGB.exe').exists())

    def test_incomplete_archive_is_rejected(self):
        self.assertNotEqual(self.download(missing=True).returncode, 0)

    def test_mismatched_executable_version_is_rejected(self):
        self.assertNotEqual(self.download(wrong_version=True).returncode, 0)


if __name__ == '__main__':
    unittest.main()
