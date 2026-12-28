"""Find PSP storage mounted over USB mode or a Memory Stick card reader."""

from __future__ import annotations

import os
import shutil
import string
import sys
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Device:
    root: Path
    free: int
    total: int

    def as_json(self):
        return {"root": str(self.root), "free": self.free, "total": self.total}


def looks_like_psp(root: Path) -> bool:
    """A formatted PSP medium has a PSP folder; the system writes MEMSTICK.IND too."""
    try:
        psp = root / "PSP"
        return psp.is_dir() and (
            (root / "MEMSTICK.IND").is_file()
            or any((psp / name).is_dir() for name in ("GAME", "SAVEDATA", "SYSTEM", "COMMON"))
        )
    except OSError:
        return False


def candidates() -> list[Path]:
    if sys.platform == "win32":
        import ctypes

        kernel32 = ctypes.windll.kernel32
        # Don't let an empty card reader raise an "insert a disk" dialog.
        previous = ctypes.c_uint()
        kernel32.SetThreadErrorMode(0x0001, ctypes.byref(previous))
        try:
            mask = kernel32.GetLogicalDrives()
            roots = []
            for i, letter in enumerate(string.ascii_uppercase):
                if mask >> i & 1 and letter not in "AB":
                    root = f"{letter}:\\"
                    # Removable (2) or fixed (3); USB mass storage can report either.
                    if kernel32.GetDriveTypeW(root) in (2, 3):
                        roots.append(Path(root))
            return roots
        finally:
            kernel32.SetThreadErrorMode(previous.value, None)
    bases = [Path("/Volumes")] if sys.platform == "darwin" else []
    user = os.environ.get("USER", "")
    bases += [Path("/media") / user, Path("/run/media") / user, Path("/media"), Path("/mnt")]
    roots = []
    for base in bases:
        try:
            roots += [p for p in base.iterdir() if p.is_dir()]
        except OSError:
            continue
    return roots


def find() -> list[Device]:
    found = []
    seen = set()
    for root in candidates():
        if root in seen or not looks_like_psp(root):
            continue
        seen.add(root)
        try:
            usage = shutil.disk_usage(root)
        except OSError:
            continue
        found.append(Device(root, usage.free, usage.total))
    return found
