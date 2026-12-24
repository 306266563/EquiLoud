"""
Package the module zip.

Stages magisk/ into a build directory, adds the three cross-compiled shared
objects under payload/, then writes a zip with POSIX modes preserved so the
installer of Magisk, KernelSU or APatch sees the shell scripts as executable.

Usage: python build_module.py
"""

import os
import shutil
import stat
import sys
import zipfile

ROOT = os.path.dirname(os.path.abspath(__file__))
MAGISK = os.path.join(ROOT, "magisk")
TARGET = os.path.join(ROOT, "rust", "target")
BUILD = os.path.join(ROOT, "build")
STAGE = os.path.join(BUILD, "stage")

ABIS = [
    ("aarch64-linux-android", "arm64"),
    ("armv7-linux-androideabi", "arm"),
    ("x86_64-linux-android", "x86_64"),
]

EXECUTABLE = {"customize.sh", "post-fs-data.sh", "service.sh", "update.sh",
              "action.sh", "uninstall.sh", "update-binary", "equiloud-ctl.sh"}

REQUIRED = [
    "module.prop",
    "customize.sh",
    "post-fs-data.sh",
    "service.sh",
    "update.sh",
    "action.sh",
    "equiloud-ctl.sh",
    "uninstall.sh",
    "META-INF/com/google/android/update-binary",
    "META-INF/com/google/android/updater-script",
]


def module_version():
    path = os.path.join(MAGISK, "module.prop")
    with open(path, "r", encoding="utf-8") as fh:
        for line in fh:
            if line.startswith("version="):
                return line.split("=", 1)[1].strip()
    raise RuntimeError("version not found in module.prop")


def stage():
    if os.path.isdir(BUILD):
        shutil.rmtree(BUILD)
    os.makedirs(STAGE)

    for entry in os.listdir(MAGISK):
        src = os.path.join(MAGISK, entry)
        dst = os.path.join(STAGE, entry)
        if os.path.isdir(src):
            shutil.copytree(src, dst)
        else:
            shutil.copy2(src, dst)

    sizes = {}
    for target, abi in ABIS:
        src = os.path.join(TARGET, target, "release", "libequiloud.so")
        if not os.path.exists(src):
            raise RuntimeError("missing %s" % src)
        dst_dir = os.path.join(STAGE, "payload", abi)
        os.makedirs(dst_dir, exist_ok=True)
        shutil.copy2(src, os.path.join(dst_dir, "libequiloud.so"))
        sizes[abi] = os.path.getsize(src)
    return sizes


def iter_files(base):
    for dirpath, dirnames, filenames in os.walk(base):
        dirnames.sort()
        for name in sorted(filenames):
            full = os.path.join(dirpath, name)
            rel = os.path.relpath(full, base).replace(os.sep, "/")
            yield full, rel


def write_zip(version):
    out = os.path.join(BUILD, "EquiLoud-%s.zip" % version)
    stamp = (1980, 1, 1, 0, 0, 0)

    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for full, rel in iter_files(STAGE):
            mode = 0o755 if os.path.basename(rel) in EXECUTABLE else 0o644
            info = zipfile.ZipInfo(rel, stamp)
            info.external_attr = (stat.S_IFREG | mode) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            with open(full, "rb") as fh:
                zf.writestr(info, fh.read())
    return out


def verify(path):
    with zipfile.ZipFile(path) as zf:
        bad = zf.testzip()
        if bad is not None:
            raise RuntimeError("corrupt entry: %s" % bad)
        names = set(zf.namelist())
        for name in REQUIRED:
            if name not in names:
                raise RuntimeError("missing %s" % name)
        for abi in ("arm64", "arm", "x86_64"):
            key = "payload/%s/libequiloud.so" % abi
            if key not in names:
                raise RuntimeError("missing %s" % key)
            if zf.read(key)[:4] != b"\x7fELF":
                raise RuntimeError("%s is not an ELF file" % key)
        for name in EXECUTABLE:
            hit = [n for n in names if n == name or n.endswith("/" + name)]
            if not hit:
                continue
            mode = (zf.getinfo(hit[0]).external_attr >> 16) & 0o777
            if mode != 0o755:
                raise RuntimeError("%s mode %o, expected 755" % (hit[0], mode))
        return names


def main():
    version = module_version()
    print("module version: %s" % version)
    sizes = stage()
    for abi, size in sizes.items():
        print("  payload %-8s %d bytes" % (abi, size))
    zip_path = write_zip(version)
    names = verify(zip_path)
    print("  entries %d" % len(names))
    print("  zip     %s (%d bytes)" % (zip_path, os.path.getsize(zip_path)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
