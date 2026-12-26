"""Check the actual embedded Windows manifest without executing the application."""
import ctypes
import sys
from pathlib import Path

path = str(Path(sys.argv[1] if len(sys.argv) > 1 else 'target/release/FreeRGB.exe').resolve())
kernel = ctypes.WinDLL('kernel32', use_last_error=True)
kernel.LoadLibraryExW.argtypes = [ctypes.c_wchar_p, ctypes.c_void_p, ctypes.c_uint32]
kernel.LoadLibraryExW.restype = ctypes.c_void_p
kernel.FindResourceW.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
kernel.FindResourceW.restype = ctypes.c_void_p
kernel.LoadResource.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
kernel.LoadResource.restype = ctypes.c_void_p
kernel.SizeofResource.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
kernel.SizeofResource.restype = ctypes.c_uint32
kernel.LockResource.argtypes = [ctypes.c_void_p]
kernel.LockResource.restype = ctypes.c_void_p
kernel.FreeLibrary.argtypes = [ctypes.c_void_p]

module = kernel.LoadLibraryExW(path, None, 2)  # LOAD_LIBRARY_AS_DATAFILE
if not module:
    raise ctypes.WinError(ctypes.get_last_error())
try:
    resource = kernel.FindResourceW(module, 1, 24)  # RT_MANIFEST
    if not resource:
        raise ctypes.WinError(ctypes.get_last_error())
    data = kernel.LockResource(kernel.LoadResource(module, resource))
    manifest = ctypes.string_at(data, kernel.SizeofResource(module, resource))
    assert b'level="requireAdministrator"' in manifest, 'Release lacks administrator manifest'
    print('OK: executável solicita administrador pelo manifesto incorporado')
finally:
    kernel.FreeLibrary(module)
