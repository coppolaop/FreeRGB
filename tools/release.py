"""Version validation and portable packaging (Python 3.11+, standard library)."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SEMVER = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)")


def version_tuple(version):
    if not SEMVER.fullmatch(version):
        raise ValueError("Use uma versão estável SemVer: MAJOR.MINOR.PATCH, sem zeros à esquerda")
    parts = tuple(map(int, version.split(".")))
    if any(part > 65535 for part in parts):
        raise ValueError("Os componentes da versão Windows devem ser <= 65535")
    return parts


def check():
    manifest = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    version = manifest["package"]["version"]
    version_tuple(version)
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    package = next(p for p in lock["package"] if p["name"] == "FreeRGB")
    if package["version"] != version:
        raise ValueError("Cargo.lock e Cargo.toml têm versões diferentes")
    xml = (ROOT / "app.manifest").read_text(encoding="utf-8")
    if f'name="FreeRGB.Desktop" version="{version}.0"' not in xml:
        raise ValueError("app.manifest não corresponde à versão do Cargo.toml")
    return version


def set_version(version):
    version_tuple(version)
    for filename, pattern, replacement in [
        ("Cargo.toml", r'(?m)^version = "[^"]+"', f'version = "{version}"'),
        ("Cargo.lock", r'(name = "FreeRGB"\nversion = ")[^"]+', rf'\g<1>{version}'),
        ("app.manifest", r'(name="FreeRGB.Desktop" version=")[^"]+', rf'\g<1>{version}.0'),
    ]:
        path = ROOT / filename
        content, count = re.subn(pattern, replacement, path.read_text(encoding="utf-8"), count=1)
        if count != 1:
            raise ValueError(f"Não foi possível atualizar {filename}")
        path.write_text(content, encoding="utf-8")
    check()


def check_release(version):
    tags = subprocess.check_output(["git", "tag", "--list", "v*"], cwd=ROOT, text=True).splitlines()
    for tag in tags:
        if SEMVER.fullmatch(tag[1:]) and version_tuple(version) <= version_tuple(tag[1:]):
            raise ValueError(f"A versão {version} deve ser maior que a versão existente {tag}")


def package(version):
    output = ROOT / "dist"
    output.mkdir(exist_ok=True)
    archive = output / f"FreeRGB-v{version}-windows-x64.zip"
    files = {
        "FreeRGB.exe": ROOT / "target/release/FreeRGB.exe",
        "PawnIOLib.dll": ROOT / "target/release/PawnIOLib.dll",
        "README.md": ROOT / "README.md",
        "LICENSE": ROOT / "LICENSE",
        "vendor/pawnio/COPYING": ROOT / "vendor/pawnio/COPYING",
        "vendor/pawnio/README.md": ROOT / "vendor/pawnio/README.md",
    }
    for path in files.values():
        if not path.is_file():
            raise FileNotFoundError(path)
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as bundle:
        for name, path in files.items():
            bundle.write(path, name)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_suffix(".zip.sha256").write_text(f"{digest}  {archive.name}\n", encoding="ascii")
    print(archive)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["check", "set", "check-release", "package"])
    parser.add_argument("version", nargs="?")
    args = parser.parse_args()
    if args.command == "set":
        if args.version is None:
            parser.error("set exige uma versão")
        set_version(args.version)
    version = check()
    if args.command == "check-release":
        check_release(version)
    if args.command == "package":
        package(version)
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            output.write(f"version={version}\ntag=v{version}\n")
    print(f"Versão: {version}")


if __name__ == "__main__":
    main()
